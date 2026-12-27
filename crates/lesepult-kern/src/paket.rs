//! „Weitergeben als eine Datei“: ein ganzes Projekt als `<Titel>.lesepult` (ein ZIP).
//!
//! Aufbau (`format: 1`): `Abschrift/…` ist der Datenordner, `Fotos/…` die Originalfotos der
//! Seiten (auf Wunsch), `lesepult.json` nennt Titel, Ordnername und Zahlen und wird zuletzt
//! geschrieben. Arbeitskopien und Sicherungen gehören zum Rechner und fehlen.
//!
//! * [`packen`] schreibt über eine Zwischendatei: Entweder ist die Datei vollständig oder es
//!   gibt sie nicht. Nur fehlende Fotos sind erlaubt; der Bericht nennt sie. Eine
//!   beschädigte Seite oder ein Name, der nicht überall geht, verhindert die Datei.
//! * [`auspacken`] legt immer einen neuen Ordner an, überschreibt nie etwas und schreibt nie
//!   außerhalb davon.
//!
//! Alles hier liest und schreibt Dateien: nie im Oberflächen-Thread aufrufen.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::{Value, json};
use unicode_normalization::UnicodeNormalization;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::anlegen::{name_geht, name_pruefen};
use crate::bilder;
use crate::datei::{lesen, mit_frist_ergebnis};
use crate::format::formatieren;
use crate::ort::{Muster, Projekt, ist_seite};
use crate::seite::Seite;
use crate::speichern::{sperre_benennen, umbenennen_wiederholt};

/// Dateiendung ohne Punkt.
pub const ENDUNG: &str = "lesepult";
/// Fehlertext nach „Abbrechen“.
pub const ABGEBROCHEN: &str = "abgebrochen";
const FORMAT: u64 = 1;
const VERZEICHNIS: &str = "lesepult.json";
const ABSCHRIFT: &str = "Abschrift/";
const FOTOS: &str = "Fotos/";
const TIEFE: usize = 16;
/// Mindestens so lange darf ein Foto brauchen.
const FOTO_FRIST: Duration = Duration::from_secs(120);

/// Was [`packen`] geschrieben hat.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Gepackt {
    pub seiten: usize,
    pub fotos: usize,
    /// „Seite: Grund“ für jedes Foto, das fehlt.
    pub fotos_fehlen: Vec<String>,
}

/// Inhalt einer Projektdatei laut `lesepult.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inhalt {
    pub titel: String,
    /// Name des Datenordners, geprüft (ein einzelner Name).
    pub ordner: String,
    pub seiten: usize,
    pub fotos: usize,
    /// Fotos, die beim Packen beiliegen sollten und fehlten.
    pub fotos_fehlen: usize,
}

/// Wohin [`auspacken`] das Projekt gelegt hat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ausgepackt {
    pub inhalt: Inhalt,
    /// Datenordner (kanonisch).
    pub daten: PathBuf,
    pub fotos: Option<PathBuf>,
}

/// Dateien unter `ordner` (Name im Paket ohne Vorsatz, Pfad), ohne Verstecktes,
/// Zwischendateien und die Ordner in `ohne`.
fn dateien(ordner: &Path, ohne: &[PathBuf]) -> Result<Vec<(String, PathBuf)>, String> {
    fn gehen(
        ordner: &Path,
        vor: &str,
        tiefe: usize,
        ohne: &[PathBuf],
        aus: &mut Vec<(String, PathBuf)>,
    ) -> Result<(), String> {
        let fehler = |e: std::io::Error| format!("{}: {e}", ordner.display());
        if tiefe > TIEFE {
            return Err(trf!(
                "{}: zu tief verschachtelt",
                "{}: nested too deeply",
                ordner.display()
            ));
        }
        for e in std::fs::read_dir(ordner).map_err(fehler)? {
            let e = e.map_err(fehler)?;
            let (name, pfad) = (e.file_name(), e.path());
            let name = name.to_str().ok_or_else(|| {
                trf!(
                    "{}: unlesbarer Dateiname",
                    "{}: unreadable file name",
                    pfad.display()
                )
            })?;
            let klein = name.to_lowercase();
            if name.starts_with('.')
                || name.starts_with("~lesepult")
                || (name.starts_with('~') && !pfad.is_dir())
                || ["desktop.ini", "thumbs.db"].contains(&klein.as_str())
                || klein.ends_with(".lesepult")
            {
                continue;
            }
            if pfad.is_dir() {
                if !ohne.contains(&pfad) && !["_bilder", "_sicherung"].contains(&name) {
                    gehen(&pfad, &format!("{vor}{name}/"), tiefe + 1, ohne, aus)?;
                }
            } else {
                aus.push((format!("{vor}{name}"), pfad));
            }
        }
        Ok(())
    }
    let mut aus = Vec::new();
    gehen(ordner, "", 0, ohne, &mut aus)?;
    aus.sort();
    Ok(aus)
}

/// Findet Originalfotos: frei über das Feld `foto`, bei Dickert über ein einmal gelesenes
/// Verzeichnis (sonst würde der Fotoordner für jede Seite durchsucht).
struct Fotosuche {
    namen: HashMap<String, Vec<PathBuf>>,
}

impl Fotosuche {
    fn neu(p: &Projekt) -> Fotosuche {
        fn gehen(ordner: &Path, tiefe: usize, aus: &mut HashMap<String, Vec<PathBuf>>) {
            for e in std::fs::read_dir(ordner).into_iter().flatten().flatten() {
                match e.file_type() {
                    Ok(t) if t.is_dir() && tiefe < TIEFE => gehen(&e.path(), tiefe + 1, aus),
                    Ok(t) if !t.is_dir() => aus
                        .entry(e.file_name().to_string_lossy().into_owned())
                        .or_default()
                        .push(e.path()),
                    _ => {}
                }
            }
        }
        let mut namen = HashMap::new();
        if p.muster == Muster::Dickert
            && let Some(f) = &p.fotos
        {
            gehen(f, 0, &mut namen);
        }
        Fotosuche { namen }
    }

    /// (Name im Paket ohne Vorsatz, Pfad).
    fn foto(&self, p: &Projekt, s: &Seite) -> Result<(String, PathBuf), String> {
        let wurzel = p
            .fotos
            .as_deref()
            .ok_or(tr!("kein Fotoordner gewählt", "no photo folder chosen"))?;
        if p.muster == Muster::Frei {
            let pfad = bilder::foto_finden(p, s)?;
            let rel = s.doc().get("foto").and_then(Value::as_str);
            let rel = rel.unwrap_or_default().replace('\\', "/");
            let teile: Vec<&str> = rel
                .split('/')
                .filter(|t| !t.is_empty() && *t != ".")
                .collect();
            return Ok((teile.join("/"), pfad));
        }
        let name = bilder::dickert_name(s).ok_or(tr!(
            "die Seite nennt kein Foto",
            "the page does not name a photo"
        ))?;
        let treffer = ["JPG", "jpg"]
            .iter()
            .find_map(|e| self.namen.get(&format!("{name}.{e}")))
            .ok_or_else(|| trf!("Foto fehlt: {name}", "Photo missing: {name}"))?;
        let [pfad] = treffer.as_slice() else {
            return Err(trf!(
                "{name}: {} Treffer im Fotoordner",
                "{name}: {} matches in the photo folder",
                treffer.len()
            ));
        };
        let rel = pfad.strip_prefix(wurzel).map_err(|e| e.to_string())?;
        let teile: Vec<_> = rel.iter().map(|t| t.to_string_lossy()).collect();
        Ok((teile.join("/"), pfad.clone()))
    }
}

/// Schreibt das Projekt nach `ziel`; `fortschritt` bekommt (fertig, gesamt) Dateien.
/// Scheitert eine Abschrift, entsteht keine Datei.
pub fn packen(
    p: &Projekt,
    ziel: &Path,
    mit_fotos: bool,
    frist: Duration,
    abbrechen: &AtomicBool,
    fortschritt: &mut dyn FnMut(usize, usize),
) -> Result<Gepackt, String> {
    let ordner = ziel
        .parent()
        .ok_or(tr!("Zielpfad ohne Ordner", "Target path without folder"))?;
    let zwischen = ordner.join(format!("~lesepult-{}.tmp", uuid::Uuid::new_v4().simple()));
    let ergebnis =
        packen_nach(p, &zwischen, mit_fotos, frist, abbrechen, fortschritt).and_then(|g| {
            umbenennen_wiederholt(
                &zwischen,
                ziel,
                &mut |a, b| std::fs::rename(a, b),
                &mut std::thread::sleep,
            )
            .map_err(|e| format!("{}: {}", ziel.display(), sperre_benennen(e)))?;
            Ok(g)
        });
    if ergebnis.is_err() {
        let _ = std::fs::remove_file(&zwischen);
    }
    ergebnis
}

/// Mac und Windows unterscheiden Groß und Klein nicht, der Mac auch zerlegte Umlaute nicht.
fn gefaltet(name: &str) -> String {
    name.nfc().collect::<String>().to_lowercase()
}

fn packen_nach(
    p: &Projekt,
    datei: &Path,
    mit_fotos: bool,
    frist: Duration,
    abbrechen: &AtomicBool,
    fortschritt: &mut dyn FnMut(usize, usize),
) -> Result<Gepackt, String> {
    let schreibfehler = |e: &dyn std::fmt::Display| {
        trf!("Schreiben nicht möglich: {e}", "Writing not possible: {e}")
    };
    let projekt = p.clone();
    let (liste, suche) = mit_frist_ergebnis(frist.max(FOTO_FRIST), move || {
        let mut ohne = vec![projekt.arbeit.clone()];
        ohne.extend(projekt.fotos.clone());
        let liste = dateien(&projekt.daten, &ohne)?;
        let suche = mit_fotos.then(|| Fotosuche::neu(&projekt));
        Ok::<_, String>((liste, suche))
    })
    .map_err(|_| {
        tr!(
            "Der Speicherort antwortet nicht.",
            "The storage location is not responding."
        )
        .to_string()
    })??;

    let mut zip = ZipWriter::new(BufWriter::new(
        File::create(datei).map_err(|e| schreibfehler(&e))?,
    ));
    let text = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    // Fotos sind schon verdichtet.
    let roh = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let mut legen = |name: &str, bytes: &[u8], o: SimpleFileOptions| {
        zip.start_file(name, o).map_err(|e| schreibfehler(&e))?;
        zip.write_all(bytes).map_err(|e| schreibfehler(&e))
    };

    let mut g = Gepackt::default();
    let mut gesamt = liste.len();
    let mut fertig = 0;
    let mut seiten: Vec<(String, Seite)> = Vec::new();
    let mut namen: HashSet<String> = HashSet::new();
    for (rel, pfad) in &liste {
        if abbrechen.load(Ordering::Relaxed) {
            return Err(ABGEBROCHEN.into());
        }
        if !rel.split('/').all(name_geht) {
            return Err(trf!(
                "Der Name „{rel}“ geht nicht auf allen Rechnern (etwa wegen / : ? * oder eines Punkts am Ende). Bitte die Datei umbenennen.",
                "The name “{rel}” does not work on all computers (for example because of / : ? * or a dot at the end). Please rename the file."
            ));
        }
        if !namen.insert(gefaltet(rel)) {
            return Err(trf!(
                "„{rel}“ gibt es zweimal, nur anders groß oder klein geschrieben. Bitte eine umbenennen.",
                "“{rel}” exists twice, differing only in upper and lower case. Please rename one of them."
            ));
        }
        let bytes = lesen(pfad, frist).map_err(|e| e.to_string())?;
        legen(&format!("{ABSCHRIFT}{rel}"), &bytes, text)?;
        if ist_seite(p, rel) {
            g.seiten += 1;
            let s = Seite::aus_bytes(&bytes).map_err(|e| {
                trf!(
                    "Die Seite „{rel}“ ist beschädigt: {e}",
                    "The page “{rel}” is damaged: {e}"
                )
            })?;
            if mit_fotos && !bilder::ohne_foto(&s) {
                seiten.push((rel.clone(), s));
            }
        }
        fertig += 1;
        fortschritt(fertig, gesamt + seiten.len());
    }
    if g.seiten == 0 {
        return Err(tr!("Das Projekt hat keine Seiten.", "The project has no pages.").into());
    }
    if !liste.iter().any(|(r, _)| r == "projekt.json") {
        let inhalt = json!({
            "titel": p.titel,
            "muster": if p.muster == Muster::Frei { "frei" } else { "dickert" },
            "zusaetze": p.zusaetze,
            "doppelseiten": p.doppelseiten.als_text(),
        });
        legen(
            &format!("{ABSCHRIFT}projekt.json"),
            formatieren(&inhalt).as_bytes(),
            text,
        )?;
    }
    gesamt += seiten.len();
    if let Some(suche) = suche {
        let mut drin: HashSet<String> = HashSet::new();
        let mut fotonamen: HashSet<String> = HashSet::new();
        let mut ohne_antwort = 0;
        for (rel, s) in &seiten {
            if abbrechen.load(Ordering::Relaxed) {
                return Err(ABGEBROCHEN.into());
            }
            let ergebnis = suche.foto(p, s).and_then(|(name, pfad)| {
                if drin.contains(&name) {
                    return Ok(None);
                }
                if !name.split('/').all(name_geht) || !fotonamen.insert(gefaltet(&name)) {
                    return Err(trf!(
                        "Der Name „{name}“ geht nicht auf allen Rechnern.",
                        "The name “{name}” does not work on all computers."
                    ));
                }
                // Hängt der Speicherort, nicht für jedes Foto wieder warten.
                if ohne_antwort >= 3 {
                    return Err(tr!(
                        "Der Speicherort antwortet nicht.",
                        "The storage location is not responding."
                    )
                    .into());
                }
                let bytes = lesen(&pfad, frist.max(FOTO_FRIST)).map_err(|e| {
                    ohne_antwort += usize::from(matches!(e, crate::datei::Lesefehler::Frist(..)));
                    e.to_string()
                })?;
                Ok(Some((name, bytes)))
            });
            match ergebnis {
                Ok(Some((name, bytes))) => {
                    legen(&format!("{FOTOS}{name}"), &bytes, roh)?;
                    drin.insert(name);
                }
                Ok(None) => {}
                Err(e) => g.fotos_fehlen.push(format!("{rel}: {e}")),
            }
            fertig += 1;
            fortschritt(fertig, gesamt);
        }
        g.fotos = drin.len();
    }
    let verzeichnis = json!({
        "format": FORMAT,
        "titel": p.titel,
        "ordner": p.daten.file_name().map(|n| n.to_string_lossy()),
        "seiten": g.seiten,
        "fotos": g.fotos,
        "fotos_fehlen": g.fotos_fehlen.len(),
    });
    legen(VERZEICHNIS, formatieren(&verzeichnis).as_bytes(), text)?;
    let aus = zip.finish().map_err(|e| schreibfehler(&e))?;
    aus.into_inner()
        .map_err(|e| schreibfehler(&e))?
        .sync_all()
        .map_err(|e| schreibfehler(&e))?;
    Ok(g)
}

type Archiv = ZipArchive<BufReader<File>>;

fn oeffnen(datei: &Path) -> Result<(Archiv, Inhalt), String> {
    let kein = || {
        tr!(
            "Das ist keine Projektdatei von Lesepult, oder sie ist unvollständig.",
            "This is not a Lesepult project file, or it is incomplete."
        )
        .to_string()
    };
    let f = File::open(datei).map_err(|e| format!("{}: {e}", datei.display()))?;
    let mut zip = ZipArchive::new(BufReader::new(f)).map_err(|_| kein())?;
    let mut text = String::new();
    zip.by_name(VERZEICHNIS)
        .map_err(|_| kein())?
        .take(1 << 20)
        .read_to_string(&mut text)
        .map_err(|_| kein())?;
    let j: Value = serde_json::from_str(&text).map_err(|_| kein())?;
    match j["format"].as_u64() {
        Some(FORMAT) => {}
        Some(n) if n > FORMAT => {
            return Err(
                tr!("Die Projektdatei ist von einer neueren Fassung von Lesepult. Bitte Lesepult aktualisieren.", "The project file was made by a newer version of Lesepult. Please update Lesepult.")
                    .into(),
            );
        }
        _ => return Err(kein()),
    }
    let zahl = |n: &str| j[n].as_u64().unwrap_or(0) as usize;
    let titel = j["titel"].as_str().unwrap_or("Projekt").trim().to_string();
    let ordner = als_ordnername(j["ordner"].as_str().unwrap_or(&titel));
    Ok((
        zip,
        Inhalt {
            titel,
            ordner,
            seiten: zahl("seiten"),
            fotos: zahl("fotos"),
            fotos_fehlen: zahl("fotos_fehlen"),
        },
    ))
}

/// Macht aus einem beliebigen Text einen Ordnernamen, der überall geht.
fn als_ordnername(t: &str) -> String {
    let t: String = t
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '-',
            c if c.is_control() => '-',
            c => c,
        })
        .take(80)
        .collect();
    let t = t
        .trim_start_matches(['.', '~', '_', ' '])
        .trim_end_matches(['.', ' ']);
    // „Dickert“ ist nur als Name eines neuen Projekts gesperrt.
    if t == "Dickert" {
        return t.into();
    }
    name_pruefen(t).unwrap_or_else(|_| "Projekt".into())
}

/// Liest, was in der Projektdatei steckt.
pub fn ansehen(datei: &Path) -> Result<Inhalt, String> {
    oeffnen(datei).map(|(_, i)| i)
}

/// Pfad eines Eintrags unter der Wurzel; `None`, wenn er nach außen führt oder auf einem der
/// Systeme kein Dateiname ist.
fn eintrag_pfad(name: &str) -> Option<PathBuf> {
    let mut aus = PathBuf::new();
    for teil in name.split('/') {
        if teil.is_empty()
            || teil == "."
            || teil == ".."
            || teil.contains(['\\', ':'])
            || teil.chars().any(char::is_control)
        {
            return None;
        }
        aus.push(teil);
    }
    Some(aus)
}

/// Legt das Projekt aus `datei` in einen neuen Ordner unter `ablage`: `<Titel>/<Ordner>` und
/// `<Titel>/Fotos`. `belegt` sagt, ob ein Ordnername der Abschrift auf diesem Rechner schon
/// vergeben ist; dann wird gezählt („Tagebuch 2“).
pub fn auspacken(
    datei: &Path,
    ablage: &Path,
    belegt: &dyn Fn(&str) -> bool,
    abbrechen: &AtomicBool,
    fortschritt: &mut dyn FnMut(usize, usize),
) -> Result<Ausgepackt, String> {
    let (mut zip, inhalt) = oeffnen(datei)?;
    let gezaehlt = |basis: &str, frei: &dyn Fn(&str) -> bool| {
        std::iter::once(basis.to_string())
            .chain((2..).map(|n| format!("{basis} {n}")))
            .find(|n| frei(n))
            .expect("eine Zahl ist frei")
    };
    let mut daten_name = gezaehlt(&inhalt.ordner, &|n| !belegt(n));
    if daten_name.to_lowercase() == "fotos" {
        daten_name = gezaehlt("Abschrift", &|n| !belegt(n));
    }
    let fehler = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    std::fs::create_dir_all(ablage).map_err(|e| fehler(ablage, e))?;
    let ziel = ablage.join(gezaehlt(&als_ordnername(&inhalt.titel), &|n| {
        std::fs::symlink_metadata(ablage.join(n)).is_err()
    }));
    let zwischen = ablage.join(format!("~lesepult-{}.tmp", uuid::Uuid::new_v4().simple()));
    let ergebnis = (|| {
        let gesamt = zip.len();
        let (mut seiten_da, mut fotos_da) = (false, false);
        for i in 0..gesamt {
            if abbrechen.load(Ordering::Relaxed) {
                return Err(ABGEBROCHEN.to_string());
            }
            let mut e = zip.by_index(i).map_err(|e| {
                trf!(
                    "Die Projektdatei ist beschädigt: {e}",
                    "The project file is damaged: {e}"
                )
            })?;
            let name = e
                .name()
                .map_err(|e| {
                    trf!(
                        "Die Projektdatei ist beschädigt: {e}",
                        "The project file is damaged: {e}"
                    )
                })?
                .into_owned();
            if e.is_dir() || name == VERZEICHNIS {
                continue;
            }
            let (wurzel, rel) = if let Some(r) = name.strip_prefix(ABSCHRIFT) {
                seiten_da = true;
                (daten_name.as_str(), r)
            } else if let Some(r) = name.strip_prefix(FOTOS) {
                fotos_da = true;
                ("Fotos", r)
            } else {
                return Err(trf!(
                    "Unbekannter Inhalt in der Projektdatei: {name}",
                    "Unknown content in the project file: {name}"
                ));
            };
            let rel = eintrag_pfad(rel).ok_or_else(|| {
                trf!(
                    "Unzulässiger Name in der Projektdatei: {name}",
                    "Name not allowed in the project file: {name}"
                )
            })?;
            let pfad = zwischen.join(wurzel).join(rel);
            if let Some(o) = pfad.parent() {
                std::fs::create_dir_all(o).map_err(|e| fehler(o, e))?;
            }
            let mut aus = File::options()
                .write(true)
                .create_new(true)
                .open(&pfad)
                .map_err(|e| fehler(&pfad, e))?;
            std::io::copy(&mut e, &mut aus)
                .and_then(|_| aus.sync_all())
                .map_err(|e| format!("{name}: {e}"))?;
            fortschritt(i + 1, gesamt);
        }
        if !seiten_da {
            return Err(tr!(
                "In der Projektdatei sind keine Abschriften.",
                "There are no transcriptions in the project file."
            )
            .into());
        }
        umbenennen_wiederholt(
            &zwischen,
            &ziel,
            &mut |a, b| std::fs::rename(a, b),
            &mut std::thread::sleep,
        )
        .map_err(|e| fehler(&ziel, sperre_benennen(e)))?;
        Ok(fotos_da)
    })();
    let fotos_da = ergebnis.inspect_err(|_| {
        let _ = std::fs::remove_dir_all(&zwischen);
    })?;
    let ziel = dunce::canonicalize(&ziel).unwrap_or(ziel);
    Ok(Ausgepackt {
        inhalt,
        daten: ziel.join(daten_name),
        fotos: fotos_da.then(|| ziel.join("Fotos")),
    })
}
