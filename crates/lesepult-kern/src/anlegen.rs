//! Neues Projekt aus einem Fotoordner (Nachfolger von `werkzeuge/projekt.py`): je Foto eine
//! Seite mit erkannten Feldern und Zeilen, ohne Text.
//!
//! * [`vorpruefen`] prüft alle Angaben, bevor etwas geschrieben wird.
//! * [`anlegen`] schreibt `projekt.json` und liest die Fotos ein; [`einlesen`] ergänzt in einem
//!   vorhandenen Projekt nur die fehlenden Seiten.
//! * **Nie** wird eine vorhandene Seite ersetzt oder ein Foto verändert. Ein Foto, das nicht
//!   geht, steht im [`Bericht`] und hält die anderen nicht auf.
//!
//! Alles hier liest und schreibt Dateien: nie im Oberflächen-Thread aufrufen.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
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
use crate::fundort::{Fundort, link_pruefen};
use crate::layout::{Doppelseiten, Layout, anwenden, layout, zuordnen};
use crate::ort::{self, Muster, Projekt};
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
    /// Ein Projekt ohne Fotos entsteht zusammen mit seiner ersten Seite; `fotos` zählt dann
    /// nicht.
    pub erste_seite: Option<NeueSeite>,
}

/// Eine Seite ohne Foto: Das Bild steht zum Beispiel nur auf der Webseite eines Archivs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NeueSeite {
    /// Ordner der Seite, darf leer sein.
    pub buch: String,
    pub seite: String,
    pub fundort: Fundort,
}

/// Was beim Einlesen herauskam.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Bericht {
    pub angelegt: usize,
    /// Die angelegten Seiten (`rel`).
    pub seiten: Vec<String>,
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
        return Err(tr!("Bitte einen Namen angeben.", "Please enter a name.").into());
    }
    if name.to_lowercase() == "dickert" {
        return Err(tr!(
            "„Dickert“ ist schon vergeben – bitte einen anderen Namen angeben.",
            "“Dickert” is already taken – please enter another name."
        )
        .into());
    }
    if name.contains(['<', '>', ':', '"', '/', '\\', '|', '?', '*'])
        || name.chars().any(char::is_control)
    {
        return Err(tr!(
            "Der Name darf keines dieser Zeichen enthalten: < > : \" / \\ | ? *",
            "The name must not contain any of these characters: < > : \" / \\ | ? *"
        )
        .into());
    }
    if name.starts_with(['.', '~', '_']) || name.ends_with('.') {
        return Err(tr!(
            "Der Name darf nicht mit . ~ _ anfangen und nicht mit . enden.",
            "The name must not start with . ~ _ or end with a dot."
        )
        .into());
    }
    if name.chars().count() > 80 {
        return Err(tr!(
            "Der Name ist zu lang (höchstens 80 Zeichen).",
            "The name is too long (80 characters at most)."
        )
        .into());
    }
    if !name_geht(&name) {
        return Err(trf!(
            "„{name}“ geht unter Windows nicht als Name – bitte einen anderen wählen.",
            "“{name}” does not work as a name on Windows – please choose another."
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
        .join(trf!("{} – Abschrift", "{} – transcription", name.trim()))
}

/// Alle Fotos unter `ordner`, Ordner für Ordner natürlich sortiert („A 2“ vor „A 10“).
/// Verstecktes wird übergangen, Verknüpfungen auf Ordner werden nicht betreten.
pub fn fotos_finden(ordner: &Path) -> Result<Fotoliste, String> {
    fn gehen(ordner: &Path, vor: &str, tiefe: usize, aus: &mut Fotoliste) -> std::io::Result<()> {
        for e in std::fs::read_dir(ordner)? {
            let e = e?;
            let name = e.file_name();
            let Some(name) = name.to_str() else {
                aus.fehler.push(trf!(
                    "{}: Der Dateiname enthält unlesbare Zeichen.",
                    "{}: the file name contains unreadable characters.",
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
                    Err(std::io::Error::other(tr!(
                        "zu tief verschachtelt",
                        "nested too deeply"
                    )))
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
    gehen(ordner, "", 0, &mut aus).map_err(|e| {
        trf!(
            "Fotoordner {}: {e}",
            "Photo folder {}: {e}",
            ordner.display()
        )
    })?;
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
    if let Some(s) = &a.erste_seite {
        neue_seite_pruefen(s)?;
    } else if a.fotos.as_os_str().is_empty() {
        return Err(tr!(
            "Bitte einen Fotoordner wählen.",
            "Please choose a photo folder."
        )
        .into());
    } else if !a.fotos.is_dir() {
        return Err(trf!(
            "Fotoordner nicht gefunden: {}",
            "Photo folder not found: {}",
            a.fotos.display()
        ));
    }
    if !a.daten.is_absolute() {
        return Err(tr!(
            "Bitte einen Ordner für die Abschriften wählen.",
            "Please choose a folder for the transcriptions."
        )
        .into());
    }
    if let Some(b) = ordnername_belegt(&a.daten, bekannt) {
        return Err(trf!(
            "Ein Projekt mit diesem Ordnernamen gibt es schon ({}). Bitte einen anderen Namen wählen.",
            "A project with this folder name already exists ({}). Please choose another name.",
            b.display()
        ));
    }
    if a.daten.exists() {
        if !a.daten.is_dir() {
            return Err(trf!(
                "„{}“ ist kein Ordner.",
                "“{}” is not a folder.",
                a.daten.display()
            ));
        }
        if a.daten.join("projekt.json").exists() {
            let p = ort::projekt_aus_ordner(&a.daten, None, Path::new(""))
                .map_err(|e| e.to_string())?;
            if p.titel != name || p.muster != ort::Muster::Frei {
                return Err(trf!(
                    "In „{}“ liegt schon das Projekt „{}“. Bitte einen anderen Ordner wählen.",
                    "“{}” already contains the project “{}”. Please choose another folder.",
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
            return Err(trf!(
                "Der Ordner „{}“ ist nicht leer. Bitte einen neuen oder leeren Ordner für die Abschriften wählen.",
                "The folder “{}” is not empty. Please choose a new or empty folder for the transcriptions.",
                a.daten.display()
            ));
        }
    }
    if a.erste_seite.is_some() {
        return Ok(Fotoliste::default());
    }
    let liste = fotos_finden(&a.fotos)?;
    if liste.fotos.is_empty() {
        return Err(if liste.fremd.is_empty() {
            trf!(
                "In „{}“ sind keine Fotos (JPG oder PNG).",
                "There are no photos (JPG or PNG) in “{}”.",
                a.fotos.display()
            )
        } else {
            trf!(
                "In „{}“ sind nur Bilder, die Lesepult nicht lesen kann ({}). Bitte als JPG speichern.",
                "“{}” only contains images Lesepult cannot read ({}). Please save them as JPG.",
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
        t.push_str(&trf!(
            " und {} weitere",
            " and {} more",
            l.len() - hoechstens
        ));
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
    let inhalt = formatieren(&json!({
        "titel": name,
        "muster": "frei",
        // Lesepult braucht „diktat“ nicht mehr, ältere Fassungen und die Python-App schon.
        "zusaetze": ["diktat", "eintraege"],
        "doppelseiten": a.doppelseiten.als_text(),
    }));
    // Schon da (zweiter Lauf, anderer Rechner): Ihre Angaben gelten.
    let datei_neu = neu_schreiben(&datei, inhalt.as_bytes())?;
    let fotos = a.erste_seite.is_none().then_some(a.fotos.as_path());
    let p = ort::projekt_aus_ordner(&a.daten, fotos, arbeit).map_err(|e| e.to_string())?;
    let bericht = match &a.erste_seite {
        None => einlesen(&p, liste, frist, abbrechen, fortschritt),
        Some(s) => {
            let mut b = Bericht::default();
            match seite_ohne_foto(&p, s) {
                Ok((rel, neu)) => {
                    b.angelegt = usize::from(neu);
                    b.vorhanden = usize::from(!neu);
                    b.seiten.push(rel);
                }
                Err(e) => b.fehler.push(e),
            }
            b
        }
    };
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
    let ordner = ziel
        .parent()
        .ok_or(tr!("Zielpfad ohne Ordner", "Target path without folder"))?;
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

/// Wo die Seite zu einem Foto hingehört.
struct Ziel {
    rel: String,
    /// Angaben des Bandes (`ordner`, `unterordner`), nur beim Muster Dickert.
    band: Option<(Value, Value)>,
}

/// Ordnet Fotos ihre Seiten zu. Beim Muster Dickert liegen die Seiten nach Bänden; welcher
/// Fotoordner zu welchem Band gehört, sagen die vorhandenen Seiten. Geraten wird nicht.
enum Ziele {
    Frei,
    Dickert {
        /// Vorhandene Seiten: Name des Fotos (ohne Endung) → `rel`.
        seiten: HashMap<String, String>,
        /// Fotos, deren Name mehrmals vorkommt.
        doppelt: HashSet<String>,
        /// Fotoordner → je Band eine seiner Seiten.
        baende: HashMap<String, BTreeMap<String, String>>,
        daten: PathBuf,
        frist: Duration,
    },
}

/// Name eines Fotos ohne Ordner und Endung.
fn stamm(foto: &str) -> &str {
    let name = foto.rsplit('/').next().unwrap_or(foto);
    name.rsplit_once('.').map_or(name, |(s, _)| s)
}

fn fotoordner(foto: &str) -> &str {
    foto.rsplit_once('/').map_or("", |(o, _)| o)
}

impl Ziele {
    fn neu(p: &Projekt, alle: &Fotoliste, frist: Duration) -> Result<Ziele, String> {
        if p.muster == Muster::Frei {
            return Ok(Ziele::Frei);
        }
        let seiten: HashMap<String, String> = ort::seitendateien(p)
            .map_err(|e| e.to_string())?
            .into_iter()
            .map(|(rel, _)| (stamm(&rel).to_owned(), rel))
            .collect();
        let (mut gesehen, mut doppelt) = (HashSet::new(), HashSet::new());
        let mut baende: HashMap<String, BTreeMap<String, String>> = HashMap::new();
        for foto in &alle.fotos {
            let name = stamm(foto);
            if !gesehen.insert(name.to_owned()) {
                doppelt.insert(name.to_owned());
            }
            if let Some(rel) = seiten.get(name) {
                baende
                    .entry(fotoordner(foto).to_owned())
                    .or_default()
                    .entry(fotoordner(rel).to_owned())
                    .or_insert_with(|| rel.clone());
            }
        }
        Ok(Ziele::Dickert {
            seiten,
            doppelt,
            baende,
            daten: p.daten.clone(),
            frist,
        })
    }

    fn ziel(&self, foto: &str) -> Result<Ziel, String> {
        let Ziele::Dickert {
            seiten,
            doppelt,
            baende,
            daten,
            frist,
        } = self
        else {
            return Ok(Ziel {
                rel: seite_zu(foto),
                band: None,
            });
        };
        let name = stamm(foto);
        if doppelt.contains(name) {
            return Err(tr!(
                "Ein anderes Foto heißt genauso.",
                "Another photo has the same name."
            )
            .into());
        }
        if let Some(rel) = seiten.get(name) {
            return Ok(Ziel {
                rel: rel.clone(),
                band: None,
            });
        }
        let nummer = name.strip_prefix("SAM_").unwrap_or_default();
        if nummer.is_empty() || !nummer.bytes().all(|b| b.is_ascii_digit()) {
            return Err(tr!(
                "In diesem Projekt heißen die Fotos SAM_ und eine Zahl.",
                "In this project, photos are named SAM_ and a number."
            )
            .into());
        }
        // `foto_finden` sucht genau diese beiden Endungen.
        if !(foto.ends_with(".JPG") || foto.ends_with(".jpg")) {
            return Err(tr!(
                "In diesem Projekt enden die Fotos auf .JPG oder .jpg.",
                "In this project, photo names end in .JPG or .jpg."
            )
            .into());
        }
        let baende = baende.get(fotoordner(foto));
        let (band, nachbar) = match baende.map(|b| (b.len(), b.iter().next())) {
            Some((1, Some(b))) => b,
            Some(_) => {
                return Err(tr!(
                    "Aus diesem Fotoordner kommen mehrere Bände.",
                    "Several volumes come from this photo folder."
                )
                .into());
            }
            None => {
                return Err(tr!(
                    "Der Band ist nicht bekannt: Zu diesem Fotoordner gibt es noch keine Seite.",
                    "The volume is unknown: there is no page for this photo folder yet."
                )
                .into());
            }
        };
        let doc: Value = lesen(&daten.join(nachbar), *frist)
            .map_err(|e| e.to_string())
            .and_then(|b| serde_json::from_slice(&b).map_err(|e| e.to_string()))
            .map_err(|e| {
                trf!(
                    "{nachbar} ist nicht lesbar: {e}",
                    "{nachbar} is not readable: {e}"
                )
            })?;
        Ok(Ziel {
            rel: format!("{band}/{name}.json"),
            band: Some((doc["ordner"].clone(), doc["unterordner"].clone())),
        })
    }
}

/// Die Fotos ohne Seite, in der Reihenfolge der Liste, und Fotos, aus denen keine Seite werden
/// kann („Foto: Grund“). Liest nur.
pub fn ohne_seite(
    p: &Projekt,
    alle: &Fotoliste,
    frist: Duration,
) -> Result<(Vec<String>, Vec<String>), String> {
    let ziele = Ziele::neu(p, alle, frist)?;
    let vorhanden: HashSet<String> = ort::seitendateien(p)
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|(rel, _)| rel.to_lowercase())
        .collect();
    let (mut offen, mut gruende) = (Vec::new(), Vec::new());
    for foto in &alle.fotos {
        match ziele.ziel(foto) {
            Ok(z) if vorhanden.contains(&z.rel.to_lowercase()) => {}
            Ok(_) => offen.push(foto.clone()),
            Err(e) => gruende.push(format!("{foto}: {e}")),
        }
    }
    Ok((offen, gruende))
}

/// Legt in `p` für jedes Foto aus `liste` ohne Seite eine an. Mehrere Fotos laufen zugleich;
/// `fortschritt` bekommt (fertig, gesamt).
pub fn einlesen(
    p: &Projekt,
    liste: &Fotoliste,
    frist: Duration,
    abbrechen: &AtomicBool,
    fortschritt: &mut dyn FnMut(usize, usize),
) -> Bericht {
    einlesen_auswahl(p, liste, None, frist, abbrechen, fortschritt)
}

/// Wie [`einlesen`], nur für die Fotos in `nur`; `liste` nennt trotzdem alle.
pub fn einlesen_auswahl(
    p: &Projekt,
    liste: &Fotoliste,
    nur: Option<&BTreeSet<String>>,
    frist: Duration,
    abbrechen: &AtomicBool,
    fortschritt: &mut dyn FnMut(usize, usize),
) -> Bericht {
    let mut bericht = Bericht {
        fremd: liste.fremd.clone(),
        fehler: liste.fehler.clone(),
        ..Default::default()
    };
    let ziele = match Ziele::neu(p, liste, frist) {
        Ok(z) => z,
        Err(e) => {
            bericht.fehler.push(e);
            return bericht;
        }
    };
    let mut offen: Vec<(&String, Ziel)> = Vec::new();
    let mut belegt: HashSet<String> = HashSet::new();
    let mut ohne_antwort = false;
    for foto in &liste.fotos {
        if nur.is_some_and(|n| !n.contains(foto)) {
            continue;
        }
        if abbrechen.load(Ordering::Relaxed) {
            bericht.abgebrochen = true;
            break;
        }
        let ziel = match ziele.ziel(foto) {
            Ok(z) => z,
            Err(e) => {
                bericht.fehler.push(format!("{foto}: {e}"));
                continue;
            }
        };
        let rel = ziel.rel.clone();
        // `Projekt.json` wäre auf Mac und Windows dieselbe Datei wie `projekt.json`.
        if !ort::ist_seite(p, &rel) || ort::NICHT_SEITE.contains(&rel.to_lowercase().as_str()) {
            bericht.fehler.push(trf!(
                "{foto}: Aus diesem Namen oder Ordner wird keine Seite (höchstens zwei Ordner tief, kein _ am Anfang, keine Konfliktkopie).", "{foto}: this name or folder cannot become a page (at most two folders deep, no _ at the start, no conflicting copy)."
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
            bericht.fehler.push(trf!(
                "{foto}: Der Name enthält etwas, das unter Windows nicht geht (etwa / : ? * oder einen Punkt am Ende). Bitte umbenennen.", "{foto}: the name contains something that does not work on Windows (such as / : ? * or a dot at the end). Please rename it."
            ));
            continue;
        } else if belegt.insert(rel.to_lowercase()) {
            offen.push((foto, ziel));
            continue;
        }
        bericht.fehler.push(trf!(
            "{foto}: Ein anderes Foto heißt genauso (nur die Endung ist anders).",
            "{foto}: another photo has the same name (only the extension differs)."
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
                    let Some((foto, ziel)) = offen.get(i) else {
                        break;
                    };
                    let r = seite_anlegen(p, foto, ziel, frist.max(FOTO_FRIST), haengt);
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
                bericht.seiten.push(offen[i].1.rel.clone());
                if zeilen == 0 {
                    bericht.ohne_zeilen.push(offen[i].0.clone());
                }
            }
            Err(e) => bericht.fehler.push(format!("{}: {e}", offen[i].0)),
        }
    }
    if rest > 0 {
        if abbrechen.load(Ordering::Relaxed) {
            bericht.abgebrochen = true;
        } else {
            bericht.fehler.push(trf!(
                "Der Speicherort antwortet nicht – {rest} Fotos nicht eingelesen.",
                "The storage location is not responding – {rest} photos not imported."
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
    ziel: &Ziel,
    frist: Duration,
    haengt: &AtomicUsize,
) -> Result<Stand, String> {
    let rel = &ziel.rel;
    let foto = nfc(foto);
    let bild = foto.rsplit('/').next().unwrap_or(&foto);
    let arbeitskopie = format!("_bilder/{}.jpg", rel.trim_end_matches(".json"));
    let doc = match &ziel.band {
        None => json!({"bild": bild, "foto": foto, "arbeitskopie": arbeitskopie, "zeilen": []}),
        Some((ordner, unterordner)) => json!({
            "schema": 1,
            "bild": bild,
            "ordner": ordner,
            "unterordner": unterordner,
            "band": fotoordner(rel),
            "arbeitskopie": arbeitskopie,
            "drehung": 0,
            "zeilen": [],
            "eintraege": [],
            "summen": [],
            "fragen": [],
        }),
    };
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
            tr!(
                "Der Speicherort liefert das Foto nicht.",
                "The storage location does not deliver the photo."
            )
            .to_string()
        }
        FristFehler::Abgestuerzt => tr!(
            "Die Erkennung der Zeilen ist abgestürzt.",
            "Detecting the lines crashed."
        )
        .into(),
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
    Ok(if neu_schreiben(&p.daten.join(rel), &seite.zu_bytes())? {
        Stand::Angelegt { zeilen }
    } else {
        Stand::Vorhanden
    })
}

// ---------- Seiten ohne Foto ----------

/// Buch und Seite als Pfad der Seitendatei. Ein „/“ im Buch meint nur bei vorhandenen Ordnern
/// einen Unterordner (`ordner`), sonst wäre etwa „KB 12/3“ unbemerkt zwei Ordner tief.
fn rel_bilden(s: &NeueSeite, ordner: impl Fn(&str) -> bool) -> Result<String, String> {
    let (buch, seite) = (nfc(s.buch.trim()), nfc(s.seite.trim()));
    if seite.is_empty() {
        return Err(tr!(
            "Bitte angeben, welche Seite es ist, zum Beispiel 013.",
            "Please say which page it is, for example 013."
        )
        .into());
    }
    let mut teile: Vec<&str> = if buch.is_empty() {
        Vec::new()
    } else if ordner(&buch) {
        buch.split('/').collect()
    } else {
        vec![&buch]
    };
    teile.push(&seite);
    for t in &teile {
        if !name_geht(t) || t.starts_with(['.', '~', '_', ' ']) || t.chars().count() > 80 {
            return Err(trf!(
                "„{t}“ geht nicht als Name: höchstens 80 Zeichen, nicht mit . ~ _ am Anfang, ohne Punkt am Ende und ohne < > : \" / \\ | ? *",
                "“{t}” does not work as a name: 80 characters at most, not starting with . ~ _, no dot at the end and none of < > : \" / \\ | ? *"
            ));
        }
    }
    Ok(format!("{}.json", teile.join("/")))
}

fn neue_seite_pruefen(s: &NeueSeite) -> Result<(), String> {
    let rel = rel_bilden(s, |_| false)?;
    if ort::NICHT_SEITE.contains(&rel.to_lowercase().as_str()) || ort::ist_konflikt(&rel) {
        return Err(name_vergeben(&s.seite));
    }
    if !s.fundort.link.trim().is_empty() {
        link_pruefen(&s.fundort.link)?;
    }
    Ok(())
}

fn name_vergeben(seite: &str) -> String {
    trf!(
        "„{}“ geht hier nicht als Name einer Seite. Bitte einen anderen wählen.",
        "“{}” does not work as the name of a page here. Please choose another.",
        seite.trim()
    )
}

/// Pfad der Seite im Projekt; gibt es sie in anderer Schreibweise schon (auf Mac und Windows
/// dieselbe Datei), deren Pfad. Liest nur.
fn rel_im_projekt(p: &Projekt, s: &NeueSeite) -> Result<(String, bool), String> {
    if p.muster != Muster::Frei {
        return Err(tr!(
            "In diesem Projekt gehört zu jeder Seite ein Foto.",
            "In this project every page belongs to a photo."
        )
        .into());
    }
    let rel = rel_bilden(s, |b| p.daten.join(b).is_dir())?;
    if !ort::ist_seite(p, &rel) || ort::NICHT_SEITE.contains(&rel.to_lowercase().as_str()) {
        return Err(name_vergeben(&s.seite));
    }
    let klein = |r: &str| nfc(r).to_lowercase();
    let da = ort::seitendateien(p)
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|(r, _)| r)
        .find(|r| klein(r) == klein(&rel));
    Ok(match da {
        Some(r) => (r, true),
        None => (rel, false),
    })
}

/// Legt eine Seite ohne Foto an und gibt ihren Pfad im Projekt zurück; `false`: Es gab sie schon,
/// sie bleibt unverändert.
pub fn seite_ohne_foto(p: &Projekt, s: &NeueSeite) -> Result<(String, bool), String> {
    let mut fundort = s.fundort.clone();
    fundort.archiv = fundort.archiv.trim().to_owned();
    fundort.signatur = fundort.signatur.trim().to_owned();
    fundort.link = match fundort.link.trim() {
        "" => String::new(),
        l => link_pruefen(l)?,
    };
    let (rel, da) = rel_im_projekt(p, s)?;
    if da {
        return Ok((rel, false));
    }
    let mut seite = Seite::aus_bytes(br#"{"zeilen": []}"#).map_err(|e| e.to_string())?;
    fundort.setzen(&mut seite);
    seite.doc_mut().insert("status".into(), json!("offen"));
    let neu = neu_schreiben(&p.daten.join(&rel), &seite.zu_bytes())?;
    Ok((rel, neu))
}

/// Die nächste Seite nach `name`: die letzte Zahl darin eins höher, mit so vielen Stellen wie
/// bisher („013“ → „014“, „Blatt 9r“ → „Blatt 10r“). Ohne Zahl leer.
pub fn naechste_nummer(name: &str) -> String {
    let ziffer = |c: char| c.is_ascii_digit();
    let Some(ende) = name.rfind(ziffer).map(|i| i + 1) else {
        return String::new();
    };
    let anfang = name[..ende].rfind(|c| !ziffer(c)).map_or(0, |i| {
        i + name[i..].chars().next().map_or(1, char::len_utf8)
    });
    let zahl = &name[anfang..ende];
    match zahl.parse::<u64>().ok().and_then(|n| n.checked_add(1)) {
        Some(n) => format!(
            "{}{n:0breite$}{}",
            &name[..anfang],
            &name[ende..],
            breite = zahl.len()
        ),
        None => String::new(),
    }
}

/// Kopiert das Foto `quelle` für die Seite `rel` (bisher ohne Foto) in den Fotoordner, unter dem
/// Namen der Seite – so legt „Neue Fotos einlesen“ keine zweite an –, und baut die Arbeitskopie.
/// Gibt den Pfad im Fotoordner zurück; in die Seite kommt er mit [`foto_eintragen`]. Ein anderes
/// Foto gleichen Namens wird nie ersetzt; geht etwas nicht, bleibt keine Kopie zurück.
pub fn foto_ergaenzen(p: &Projekt, rel: &str, quelle: &Path) -> Result<String, String> {
    let fotos = p.fotos.as_deref().filter(|f| f.is_dir()).ok_or(tr!(
        "Fotoordner nicht gefunden – in den Projekteinstellungen festlegen",
        "Photo folder not found – set it in the project settings"
    ))?;
    let endung = quelle
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .filter(|e| FOTOS.contains(&e.as_str()))
        .ok_or(tr!(
            "Nur JPG und PNG gehen. Bitte das Bild erst so speichern.",
            "Only JPG and PNG work. Please save the image as one of these first."
        ))?;
    let stamm = rel.trim_end_matches(".json");
    let foto = format!("{stamm}.{endung}");
    let schon_da = trf!(
        "Im Fotoordner liegt schon ein anderes Foto für diese Seite: {}",
        "The photo folder already has another photo for this page: {}",
        foto
    );
    let bytes = std::fs::read(quelle).map_err(|e| format!("{}: {e}", quelle.display()))?;
    for e in FOTOS {
        let da = fotos.join(format!("{stamm}.{e}"));
        if da.is_file() && std::fs::read(&da).ok().as_ref() != Some(&bytes) {
            return Err(schon_da);
        }
    }
    let ziel = fotos.join(&foto);
    let neu = neu_schreiben(&ziel, &bytes)?;
    if !neu && std::fs::read(&ziel).ok().as_ref() != Some(&bytes) {
        return Err(schon_da);
    }
    let mut probe = Seite::aus_bytes(br#"{"zeilen": []}"#).map_err(|e| e.to_string())?;
    foto_eintragen(&mut probe, rel, &foto);
    if let Err(e) = bilder::arbeitskopie_anlegen(p, &probe) {
        if neu {
            let _ = std::fs::remove_file(&ziel);
        }
        return Err(e);
    }
    Ok(foto)
}

/// Trägt das Foto aus [`foto_ergaenzen`] in die Seite `rel` ein; der Text bleibt.
pub fn foto_eintragen(s: &mut Seite, rel: &str, foto: &str) {
    let bild = foto.rsplit('/').next().unwrap_or(foto);
    let kopie = format!("_bilder/{}.jpg", rel.trim_end_matches(".json"));
    let d = s.doc_mut();
    d.insert("bild".into(), json!(bild));
    d.insert("foto".into(), json!(foto));
    d.insert("arbeitskopie".into(), json!(kopie));
}
