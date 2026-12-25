//! Neues Projekt aus einem Fotoordner (Nachfolger von `werkzeuge/projekt.py`): je Foto eine
//! Seite mit erkannten Feldern und Zeilen, ohne Text.
//!
//! * [`vorpruefen`] prüft alle Angaben, bevor etwas geschrieben wird.
//! * [`anlegen`] schreibt `projekt.json` und liest die Fotos ein; [`einlesen`] ergänzt in einem
//!   vorhandenen freien Projekt nur die fehlenden Seiten.
//! * **Nie** wird eine vorhandene Seite ersetzt oder ein Foto verändert. Ein Foto, das nicht
//!   geht, steht im [`Bericht`] und hält die anderen nicht auf.
//!
//! Alles hier liest und schreibt Dateien: nie im Oberflächen-Thread aufrufen.

use std::collections::HashSet;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use serde_json::{Value, json};
use unicode_normalization::UnicodeNormalization;

use crate::bilder;
use crate::datei::{FristFehler, lesen, mit_frist_ergebnis};
use crate::format::formatieren;
use crate::layout::{Doppelseiten, Layout, anwenden, layout, zuordnen};
use crate::ort::{self, Projekt};
use crate::seite::Seite;

/// Endungen der Fotos, die Lesepult lesen kann (klein geschrieben).
const FOTOS: [&str; 3] = ["jpg", "jpeg", "png"];
/// Bilder und Scans, die Lesepult nicht lesen kann; der Bericht nennt sie.
const FREMDE_BILDER: [&str; 11] = [
    "heic", "heif", "tif", "tiff", "webp", "bmp", "gif", "pdf", "dng", "cr2", "nef",
];
/// So tief wird im Fotoordner gesucht (Seiten liegen höchstens zwei Ordner tief; tiefer
/// liegende Fotos meldet der Bericht).
const TIEFE: usize = 8;
/// Nach so vielen Fotos, die der Speicherort nicht liefert, hört das Einlesen auf.
const HAENGT_GRENZE: usize = 3;
/// Mindestens so lange darf ein Foto brauchen (Holen, Verkleinern, Zeilen erkennen).
const FOTO_FRIST: Duration = Duration::from_secs(180);

/// Angaben für ein neues Projekt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Auftrag {
    pub name: String,
    pub fotos: PathBuf,
    /// Ordner der Abschriften.
    pub daten: PathBuf,
    pub doppelseiten: Doppelseiten,
    pub diktat: bool,
}

/// Was beim Einlesen herauskam.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Bericht {
    pub angelegt: usize,
    /// Seiten, die es schon gab (unverändert).
    pub vorhanden: usize,
    /// Fotos, in denen keine Schriftzeile gefunden wurde (`rel`); ihre Seiten sind angelegt.
    pub ohne_zeilen: Vec<String>,
    /// „Foto: Grund“.
    pub fehler: Vec<String>,
    /// Bilder in einem Format, das Lesepult nicht lesen kann.
    pub fremd: Vec<String>,
    pub abgebrochen: bool,
}

/// Inhalt eines Fotoordners, Pfade relativ mit `/`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Fotoliste {
    pub fotos: Vec<String>,
    pub fremd: Vec<String>,
    pub fehler: Vec<String>,
}

/// Prüft einen Projektnamen; er muss auch unter Windows als Ordnername taugen.
pub fn name_pruefen(name: &str) -> Result<String, String> {
    let name: String = name.trim().nfc().collect();
    if name.is_empty() {
        return Err("Bitte einen Namen angeben.".into());
    }
    if name.to_lowercase() == "dickert" {
        return Err("„Dickert“ ist schon vergeben – bitte einen anderen Namen angeben.".into());
    }
    if name.contains(['<', '>', ':', '"', '/', '\\', '|', '?', '*'])
        || name.chars().any(char::is_control)
    {
        return Err("Der Name darf keines dieser Zeichen enthalten: < > : \" / \\ | ? *".into());
    }
    if name.starts_with(['.', '~', '_']) || name.ends_with('.') {
        return Err("Der Name darf nicht mit . ~ _ anfangen und nicht mit . enden.".into());
    }
    if name.chars().count() > 80 {
        return Err("Der Name ist zu lang (höchstens 80 Zeichen).".into());
    }
    if !name_geht(&name) {
        return Err(format!(
            "„{name}“ geht unter Windows nicht als Name – bitte einen anderen wählen."
        ));
    }
    Ok(name)
}

/// Geht `name` auf allen Systemen als Datei- oder Ordnername? (Windows ist am strengsten; ein
/// „/“ im Finder steht auf der Platte als „:“.)
pub(crate) fn name_geht(name: &str) -> bool {
    if name.is_empty()
        || name.contains(['<', '>', ':', '"', '/', '\\', '|', '?', '*'])
        || name.chars().any(char::is_control)
        || name.ends_with(['.', ' '])
    {
        return false;
    }
    let stamm = name.split('.').next().unwrap_or("").trim().to_uppercase();
    let nummer = |vor: &str| {
        stamm
            .strip_prefix(vor)
            .is_some_and(|r| r.len() == 1 && r.chars().all(|c| c.is_ascii_digit()))
    };
    !(["CON", "PRN", "AUX", "NUL"].contains(&stamm.as_str()) || nummer("COM") || nummer("LPT"))
}

/// Vorschlag für den Ordner der Abschriften: „<Name> – Abschrift“ neben dem Fotoordner.
pub fn ablage_vorschlag(name: &str, fotos: &Path) -> PathBuf {
    fotos
        .parent()
        .unwrap_or(fotos)
        .join(format!("{} – Abschrift", name.trim()))
}

/// Alle Fotos unter `ordner`, Ordner für Ordner natürlich sortiert („A 2“ vor „A 10“).
/// Verstecktes wird übergangen, Verknüpfungen auf Ordner werden nicht betreten.
pub fn fotos_finden(ordner: &Path) -> Result<Fotoliste, String> {
    fn gehen(ordner: &Path, vor: &str, tiefe: usize, aus: &mut Fotoliste) -> std::io::Result<()> {
        for e in std::fs::read_dir(ordner)? {
            let e = e?;
            let name = e.file_name();
            let Some(name) = name.to_str() else {
                aus.fehler.push(format!(
                    "{}: Der Dateiname enthält unlesbare Zeichen.",
                    e.path().display()
                ));
                continue;
            };
            if name.starts_with('.') || name.starts_with("~lesepult") {
                continue;
            }
            let rel = format!("{vor}{name}");
            let pfad = e.path();
            if e.file_type()?.is_dir() {
                let ergebnis = if tiefe < TIEFE {
                    gehen(&pfad, &format!("{rel}/"), tiefe + 1, aus)
                } else {
                    Err(std::io::Error::other("zu tief verschachtelt"))
                };
                if let Err(f) = ergebnis {
                    aus.fehler.push(format!("{rel}: {f}"));
                }
                continue;
            }
            let endung = Path::new(name)
                .extension()
                .map(|x| x.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            if FOTOS.contains(&endung.as_str()) && pfad.is_file() {
                aus.fotos.push(rel);
            } else if FREMDE_BILDER.contains(&endung.as_str()) {
                aus.fremd.push(rel);
            }
        }
        Ok(())
    }
    let mut aus = Fotoliste::default();
    gehen(ordner, "", 0, &mut aus).map_err(|e| format!("Fotoordner {}: {e}", ordner.display()))?;
    aus.fotos.sort_by_cached_key(|r| ort::natuerlicher_pfad(r));
    aus.fremd.sort();
    Ok(aus)
}

fn gleicher_ordner(a: &Path, b: &Path) -> bool {
    match (dunce::canonicalize(a), dunce::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// Name des Ordners, klein geschrieben: Er bestimmt Arbeitsordner und Notablage.
fn ordnername(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().nfc().collect::<String>().to_lowercase())
        .unwrap_or_default()
}

/// Gibt es den Ordner nicht mehr, den darüber aber schon? (Fehlt auch der, ist vielleicht nur
/// ein Laufwerk nicht da.)
fn geloescht(ordner: &Path) -> bool {
    !ordner.exists() && ordner.parent().is_some_and(Path::exists)
}

/// Hat ein anderes bekanntes Projekt denselben Ordnernamen? Dann teilten sich beide
/// Arbeitskopien und Sicherungen.
pub fn ordnername_belegt<'a>(
    daten: &Path,
    bekannt: impl IntoIterator<Item = &'a PathBuf>,
) -> Option<&'a PathBuf> {
    bekannt
        .into_iter()
        .find(|b| ordnername(b) == ordnername(daten) && !gleicher_ordner(b, daten) && !geloescht(b))
}

/// Prüft alle Angaben, ohne etwas zu schreiben. `bekannt`: Datenordner der Projekte, die
/// Lesepult auf diesem Rechner kennt. Ein zweiter Lauf mit denselben Angaben ist erlaubt.
pub fn vorpruefen(a: &Auftrag, bekannt: &[PathBuf]) -> Result<Fotoliste, String> {
    let name = name_pruefen(&a.name)?;
    if a.fotos.as_os_str().is_empty() {
        return Err("Bitte einen Fotoordner wählen.".into());
    }
    if !a.fotos.is_dir() {
        return Err(format!("Fotoordner nicht gefunden: {}", a.fotos.display()));
    }
    if !a.daten.is_absolute() {
        return Err("Bitte einen Ordner für die Abschriften wählen.".into());
    }
    if let Some(b) = ordnername_belegt(&a.daten, bekannt) {
        return Err(format!(
            "Ein Projekt mit diesem Ordnernamen gibt es schon ({}). Bitte einen anderen Namen wählen.",
            b.display()
        ));
    }
    if a.daten.exists() {
        if !a.daten.is_dir() {
            return Err(format!("„{}“ ist kein Ordner.", a.daten.display()));
        }
        if a.daten.join("projekt.json").exists() {
            let p = ort::projekt_aus_ordner(&a.daten, None, Path::new(""))
                .map_err(|e| e.to_string())?;
            if p.titel != name || p.muster != ort::Muster::Frei {
                return Err(format!(
                    "In „{}“ liegt schon das Projekt „{}“. Bitte einen anderen Ordner wählen.",
                    a.daten.display(),
                    p.titel
                ));
            }
        } else if std::fs::read_dir(&a.daten)
            .map_err(|e| format!("{}: {e}", a.daten.display()))?
            .flatten()
            .any(|e| {
                let n = e.file_name().to_string_lossy().to_lowercase();
                !n.starts_with('.') && !n.starts_with('~') && n != "desktop.ini"
            })
        {
            return Err(format!(
                "Der Ordner „{}“ ist nicht leer. Bitte einen neuen oder leeren Ordner für die Abschriften wählen.",
                a.daten.display()
            ));
        }
    }
    let liste = fotos_finden(&a.fotos)?;
    if liste.fotos.is_empty() {
        return Err(if liste.fremd.is_empty() {
            format!(
                "In „{}“ sind keine Fotos (JPG oder PNG).",
                a.fotos.display()
            )
        } else {
            format!(
                "In „{}“ sind nur Bilder, die Lesepult nicht lesen kann ({}). Bitte als JPG speichern.",
                a.fotos.display(),
                einige(&liste.fremd, 3)
            )
        });
    }
    Ok(liste)
}

/// „a, b, c und 4 weitere“.
pub fn einige(l: &[String], hoechstens: usize) -> String {
    let mut t = l
        .iter()
        .take(hoechstens)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    if l.len() > hoechstens {
        t.push_str(&format!(" und {} weitere", l.len() - hoechstens));
    }
    t
}

/// Legt das Projekt an (erst [`vorpruefen`]) und liest die Fotos ein. `arbeit` ist der
/// Arbeitsordner auf diesem Rechner. Entsteht keine Seite, bleibt nichts zurück.
pub fn anlegen(
    a: &Auftrag,
    liste: &Fotoliste,
    arbeit: &Path,
    frist: Duration,
    abbrechen: &AtomicBool,
    fortschritt: &mut dyn FnMut(usize, usize),
) -> Result<Bericht, String> {
    let name = name_pruefen(&a.name)?;
    let daten_neu = !a.daten.exists();
    std::fs::create_dir_all(&a.daten).map_err(|e| format!("{}: {e}", a.daten.display()))?;
    let datei = a.daten.join("projekt.json");
    let zusaetze: &[&str] = if a.diktat { &["diktat"] } else { &[] };
    let inhalt = formatieren(&json!({
        "titel": name,
        "muster": "frei",
        "zusaetze": zusaetze,
        "doppelseiten": a.doppelseiten.als_text(),
    }));
    // Schon da (zweiter Lauf, anderer Rechner): Ihre Angaben gelten.
    let datei_neu = neu_schreiben(&datei, inhalt.as_bytes())?;
    let p = ort::projekt_aus_ordner(&a.daten, Some(&a.fotos), arbeit).map_err(|e| e.to_string())?;
    let bericht = einlesen(&p, liste, frist, abbrechen, fortschritt);
    if bericht.angelegt + bericht.vorhanden == 0 {
        if datei_neu {
            let _ = std::fs::remove_file(&datei);
        }
        if daten_neu {
            leere_ordner_entfernen(&a.daten);
        }
    }
    Ok(bericht)
}

/// Entfernt `ordner` samt leerer Unterordner; alles mit Inhalt bleibt.
fn leere_ordner_entfernen(ordner: &Path) {
    for e in std::fs::read_dir(ordner).into_iter().flatten().flatten() {
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            leere_ordner_entfernen(&e.path());
        }
    }
    let _ = std::fs::remove_dir(ordner);
}

/// Schreibt eine neue Datei; gibt es sie schon, bleibt sie, und das Ergebnis ist `false`.
fn neu_schreiben(ziel: &Path, bytes: &[u8]) -> Result<bool, String> {
    let fehler = |e: std::io::Error| format!("{}: {e}", ziel.display());
    let ordner = ziel.parent().ok_or("Zielpfad ohne Ordner")?;
    std::fs::create_dir_all(ordner).map_err(fehler)?;
    let zwischen = ordner.join(format!("~lesepult-{}.tmp", uuid::Uuid::new_v4().simple()));
    let ergebnis = (|| {
        let mut f = std::fs::File::create(&zwischen)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        // Ein harter Link ersetzt nie eine vorhandene Datei (anders als Umbenennen).
        match std::fs::hard_link(&zwischen, ziel) {
            Err(e) if e.kind() != ErrorKind::AlreadyExists => {
                // Dateisystem ohne harte Links
                let mut f = std::fs::File::options()
                    .write(true)
                    .create_new(true)
                    .open(ziel)?;
                f.write_all(bytes)
                    .and_then(|()| f.sync_all())
                    .inspect_err(|_| {
                        let _ = std::fs::remove_file(ziel);
                    })
            }
            r => r,
        }
    })();
    let _ = std::fs::remove_file(&zwischen);
    match ergebnis {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == ErrorKind::AlreadyExists => Ok(false),
        Err(e) => Err(fehler(e)),
    }
}

fn nfc(s: &str) -> String {
    s.nfc().collect()
}

/// `rel` der Seite zu einem Foto.
fn seite_zu(foto: &str) -> String {
    let foto = nfc(foto);
    format!("{}.json", foto.rsplit_once('.').map_or(&*foto, |(s, _)| s))
}

/// Legt im freien Projekt `p` für jedes Foto aus `liste` ohne Seite eine an. Mehrere Fotos
/// laufen zugleich; `fortschritt` bekommt (fertig, gesamt).
pub fn einlesen(
    p: &Projekt,
    liste: &Fotoliste,
    frist: Duration,
    abbrechen: &AtomicBool,
    fortschritt: &mut dyn FnMut(usize, usize),
) -> Bericht {
    let mut bericht = Bericht {
        fremd: liste.fremd.clone(),
        fehler: liste.fehler.clone(),
        ..Default::default()
    };
    let mut offen: Vec<&String> = Vec::new();
    let mut belegt: HashSet<String> = HashSet::new();
    let mut ohne_antwort = false;
    for foto in &liste.fotos {
        if abbrechen.load(Ordering::Relaxed) {
            bericht.abgebrochen = true;
            break;
        }
        let rel = seite_zu(foto);
        // `Projekt.json` wäre auf Mac und Windows dieselbe Datei wie `projekt.json`.
        if !ort::ist_seite(p, &rel) || ort::NICHT_SEITE.contains(&rel.to_lowercase().as_str()) {
            bericht.fehler.push(format!(
                "{foto}: Aus diesem Namen oder Ordner wird keine Seite (höchstens zwei Ordner tief, kein _ am Anfang, keine Konfliktkopie)."
            ));
            continue;
        }
        let pfad = p.daten.join(&rel);
        if pfad.exists() {
            // Unlesbar zählt als vorhanden: nie anfassen.
            let gehoert = if ohne_antwort {
                None
            } else {
                match lesen(&pfad, frist) {
                    Ok(b) => serde_json::from_slice::<Value>(&b)
                        .ok()
                        .and_then(|j| j.get("foto")?.as_str().map(nfc)),
                    Err(e) => {
                        ohne_antwort = matches!(e, crate::datei::Lesefehler::Frist(..));
                        None
                    }
                }
            };
            if gehoert.is_none_or(|f| f == nfc(foto)) {
                bericht.vorhanden += 1;
                belegt.insert(rel.to_lowercase());
                continue;
            }
        } else if !foto.split('/').all(name_geht) {
            bericht.fehler.push(format!(
                "{foto}: Der Name enthält etwas, das unter Windows nicht geht (etwa / : ? * oder einen Punkt am Ende). Bitte umbenennen."
            ));
            continue;
        } else if belegt.insert(rel.to_lowercase()) {
            offen.push(foto);
            continue;
        }
        bericht.fehler.push(format!(
            "{foto}: Ein anderes Foto heißt genauso (nur die Endung ist anders)."
        ));
    }

    let gesamt = offen.len();
    fortschritt(0, gesamt);
    let naechstes = AtomicUsize::new(0);
    let haengt = AtomicUsize::new(0);
    let ergebnisse: Mutex<Vec<(usize, Result<Stand, String>)>> = Mutex::default();
    let arbeiter = std::thread::available_parallelism()
        .map_or(1, |n| n.get() / 2)
        .clamp(1, 4);
    let (sender, fertig) = std::sync::mpsc::channel::<()>();
    std::thread::scope(|s| {
        for _ in 0..arbeiter {
            let sender = sender.clone();
            let (offen, naechstes, haengt, ergebnisse) = (&offen, &naechstes, &haengt, &ergebnisse);
            s.spawn(move || {
                while !abbrechen.load(Ordering::Relaxed)
                    && haengt.load(Ordering::Relaxed) < HAENGT_GRENZE
                {
                    let i = naechstes.fetch_add(1, Ordering::Relaxed);
                    let Some(foto) = offen.get(i) else { break };
                    let r = seite_anlegen(p, foto, frist.max(FOTO_FRIST), haengt);
                    ergebnisse
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .push((i, r));
                    let _ = sender.send(());
                }
            });
        }
        drop(sender);
        for (n, ()) in fertig.iter().enumerate() {
            fortschritt(n + 1, gesamt);
        }
    });
    let mut ergebnisse = ergebnisse.into_inner().unwrap_or_else(|e| e.into_inner());
    ergebnisse.sort_by_key(|(i, _)| *i);
    let rest = gesamt - ergebnisse.len();
    for (i, r) in ergebnisse {
        match r {
            Ok(Stand::Vorhanden) => bericht.vorhanden += 1,
            Ok(Stand::Angelegt { zeilen }) => {
                bericht.angelegt += 1;
                if zeilen == 0 {
                    bericht.ohne_zeilen.push(offen[i].clone());
                }
            }
            Err(e) => bericht.fehler.push(format!("{}: {e}", offen[i])),
        }
    }
    if rest > 0 {
        if abbrechen.load(Ordering::Relaxed) {
            bericht.abgebrochen = true;
        } else {
            bericht.fehler.push(format!(
                "Der Speicherort antwortet nicht – {rest} Fotos nicht eingelesen."
            ));
        }
    }
    bericht
}

enum Stand {
    Angelegt {
        zeilen: usize,
    },
    /// Inzwischen angelegt (etwa über die Nextcloud); unverändert.
    Vorhanden,
}

/// Arbeitskopie bauen, Zeilen erkennen, Seite schreiben (nur, wenn es sie nicht gibt).
fn seite_anlegen(
    p: &Projekt,
    foto: &str,
    frist: Duration,
    haengt: &AtomicUsize,
) -> Result<Stand, String> {
    let rel = seite_zu(foto);
    let foto = nfc(foto);
    let bild = foto.rsplit('/').next().unwrap_or(&foto);
    let doc = json!({
        "bild": bild,
        "foto": foto,
        "arbeitskopie": format!("_bilder/{}.jpg", rel.trim_end_matches(".json")),
        "zeilen": [],
    });
    let mut seite = Seite::aus_bytes(doc.to_string().as_bytes()).map_err(|e| e.to_string())?;
    let (projekt, s) = (p.clone(), seite.clone());
    let l = mit_frist_ergebnis(frist, move || -> Result<Layout, String> {
        // Immer neu: Eine Kopie gleichen Namens kann von einem früheren Projekt sein.
        let kopie = bilder::arbeitskopie_anlegen(&projekt, &s)?;
        let grau = image::DynamicImage::ImageRgba8(bilder::bild_laden(&kopie)?).into_luma8();
        Ok(layout(&grau, projekt.doppelseiten))
    })
    .map_err(|e| match e {
        FristFehler::Abgelaufen => {
            haengt.fetch_add(1, Ordering::Relaxed);
            "Der Speicherort liefert das Foto nicht.".to_string()
        }
        FristFehler::Abgestuerzt => "Die Erkennung der Zeilen ist abgestürzt.".into(),
    })??;
    let (_, paare) = zuordnen(&seite, &l);
    anwenden(&mut seite, &l, &paare);
    let doc = seite.doc_mut();
    if l.doppelseite {
        doc.insert("doppelseite".into(), json!(true));
        if let Some(b) = l.bund {
            doc.insert("bund".into(), json!((b * 1e4).round() / 1e4));
        }
    }
    doc.insert("status".into(), json!("offen"));
    let zeilen = seite.zeilen_anzahl();
    Ok(if neu_schreiben(&p.daten.join(&rel), &seite.zu_bytes())? {
        Stand::Angelegt { zeilen }
    } else {
        Stand::Vorhanden
    })
}
