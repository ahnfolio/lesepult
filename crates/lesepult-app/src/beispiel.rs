//! „Beispiel öffnen“: das erfundene Dorf Haselbronn als Projekt zum Ausprobieren.
//!
//! Das Beispiel steckt im Programm. Gearbeitet wird immer in einer Kopie, die ein gewöhnliches
//! Projekt ist. Gibt es sie schon, wird sie geöffnet und nie überschrieben. Daneben liegt das
//! passende Projekt der Hausgeschichte, damit auch das Nachschlagen von Namen geht.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use iced::Task;
use lesepult_kern::anlegen::ordnername_belegt;
use lesepult_kern::einstellungen::AppEinstellungen;
use lesepult_kern::paket;

use crate::app::{App, Message, kanonisch};

/// Gebaut mit `werkzeuge/beispiel/bauen.py`.
const PROJEKT: &[u8] = include_bytes!("../beispiel/Haselbronn.lesepult");
const HAUSGESCHICHTE: &[u8] = include_bytes!("../beispiel/Haselbronn.hausgeschichte.zip");
/// Titel des Projekts und Ordner der Kopie.
const TITEL: &str = "Beispiel Haselbronn";
const FOTOS: &str = "Fotos";
const HAUS_DATEI: &str = "Haselbronn.hausgeschichte";

/// Die Kopie, in der gearbeitet wird.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kopie {
    pub daten: PathBuf,
    pub fotos: PathBuf,
    /// Projektdatei der Hausgeschichte, die dazu passt.
    pub haus: Option<PathBuf>,
}

/// `Dokumente/Lesepult`. Tests haben einen eigenen Heimordner; dort nie in die echten Dokumente.
pub fn ablage(heim: Option<&Path>) -> PathBuf {
    echter_ordner(heim, dirs::document_dir)
        .unwrap_or_else(|| heim.unwrap_or(Path::new("")).to_path_buf())
        .join("Lesepult")
}

fn echter_ordner(heim: Option<&Path>, ordner: fn() -> Option<PathBuf>) -> Option<PathBuf> {
    let echt = dirs::home_dir();
    (echt.is_some() && echt.as_deref() == heim)
        .then(ordner)
        .flatten()
}

/// Wo die Kopie liegen kann, der erste mögliche Ordner gilt: `Dokumente/Lesepult`, sonst der
/// Datenordner des Systems (macOS kann den Zugriff auf „Dokumente“ verweigern).
fn ablagen(heim: Option<&Path>) -> Vec<PathBuf> {
    if heim.is_none() {
        return Vec::new();
    }
    let daten = echter_ordner(heim, dirs::data_local_dir);
    std::iter::once(ablage(heim))
        .chain(daten.map(|d| d.join("Lesepult")))
        .collect()
}

/// Die Kopie von früher, mit allen Änderungen.
pub fn finden(heim: Option<&Path>) -> Option<Kopie> {
    ablagen(heim).iter().find_map(|a| finden_in(a))
}

/// Beim Auspacken wird gezählt, wenn ein Name schon vergeben ist („Beispiel Haselbronn 2“).
fn finden_in(ablage: &Path) -> Option<Kopie> {
    let unterordner = |o: &Path| {
        let mut alle: Vec<PathBuf> = (std::fs::read_dir(o).into_iter().flatten().flatten())
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        alle.sort();
        alle
    };
    let name = |p: &Path| {
        p.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    };
    unterordner(ablage)
        .into_iter()
        .filter(|p| {
            name(p)
                .strip_prefix(TITEL)
                .is_some_and(|r| r.is_empty() || r.trim_start().parse::<u32>().is_ok())
        })
        .find_map(|ziel| {
            let daten = unterordner(&ziel)
                .into_iter()
                .find(|d| name(d) != FOTOS && d.join("projekt.json").is_file())?;
            Some(kopie_bei(&daten))
        })
}

fn kopie_bei(daten: &Path) -> Kopie {
    let daten = kanonisch(daten);
    let ziel = daten.parent().unwrap_or(&daten);
    // „Beispiel öffnen“ der Hausgeschichte legt ihre Kopie in den Ordner daneben: Wer beide
    // Programme benutzt, arbeitet mit einer Datei.
    let deren = ziel
        .parent()
        .map(|ablage| ablage.with_file_name("Hausgeschichte"))
        .map(|o| o.join(format!("{TITEL}.hausgeschichte")));
    let haus = [deren, Some(ziel.join(HAUS_DATEI))]
        .into_iter()
        .flatten()
        .find(|p| p.is_file());
    Kopie {
        fotos: ziel.join(FOTOS),
        haus,
        daten,
    }
}

/// Findet die Kopie oder legt sie an. `belegt`: Ist der Name des Datenordners auf diesem
/// Rechner vergeben? Blockiert.
pub fn kopie(heim: Option<&Path>, belegt: &dyn Fn(&Path) -> bool) -> Result<Kopie, String> {
    if let Some(k) = finden(heim) {
        return Ok(k);
    }
    let mut grund = tr!("Es gibt keinen Ordner dafür.", "There is no folder for it.").to_owned();
    for a in ablagen(heim) {
        match anlegen(&a, belegt) {
            Ok(k) => return Ok(k),
            Err(e) => grund = e,
        }
    }
    Err(trf!(
        "Das Beispiel ließ sich nicht anlegen. {grund}",
        "The example could not be created. {grund}"
    ))
}

fn anlegen(ablage: &Path, belegt: &dyn Fn(&Path) -> bool) -> Result<Kopie, String> {
    let fehler = |e: std::io::Error| format!("{}: {e}", ablage.display());
    std::fs::create_dir_all(ablage).map_err(fehler)?;
    let datei = ablage.join(format!("~beispiel-{}.lesepult", std::process::id()));
    let a = std::fs::write(&datei, PROJEKT)
        .map_err(fehler)
        .and_then(|()| {
            paket::auspacken(
                &datei,
                ablage,
                &|n| belegt(&ablage.join("?").join(n)),
                &AtomicBool::new(false),
                &mut |_, _| {},
            )
        });
    let _ = std::fs::remove_file(&datei);
    let daten = a?.daten;
    // Ohne diese Datei fehlt nur das Nachschlagen von Namen.
    if let Some(ziel) = daten.parent()
        && let Ok(b) = hausgeschichte()
    {
        let _ = std::fs::write(ziel.join(HAUS_DATEI), b);
    }
    Ok(kopie_bei(&daten))
}

fn hausgeschichte() -> Result<Vec<u8>, String> {
    let mut zip =
        zip::ZipArchive::new(std::io::Cursor::new(HAUSGESCHICHTE)).map_err(|e| e.to_string())?;
    let mut b = Vec::new();
    zip.by_index(0)
        .map_err(|e| e.to_string())?
        .read_to_end(&mut b)
        .map_err(|e| e.to_string())?;
    Ok(b)
}

/// Prüft wie „Projektdatei einlesen“, ob ein Ordnername frei ist: Er bestimmt auch den
/// Arbeitsordner.
pub(crate) fn name_belegt(arbeit: &Path, bekannt: &[PathBuf], daten: &Path) -> bool {
    daten.file_name().is_some_and(|n| arbeit.join(n).exists())
        || ordnername_belegt(daten, bekannt).is_some()
}

/// Fotos und Hausgeschichte der Kopie; eine selbst gewählte Hausgeschichte bleibt.
fn merken(e: &mut AppEinstellungen, k: &Kopie) {
    e.fotoordner_merken(&k.daten, k.fotos.clone());
    let mitgeliefert = k.daten.with_file_name(HAUS_DATEI);
    let offen = e
        .hausgeschichte(&k.daten)
        .is_none_or(|h| *h == mitgeliefert || !h.exists());
    if offen && k.haus.is_some() {
        e.hausgeschichte_merken(&k.daten, k.haus.clone());
    }
}

impl App {
    pub(crate) fn beispiel_oeffnen(&mut self) -> Task<Message> {
        let heim = self.heim.clone();
        let bekannt = self.bekannte_projekte();
        let arbeit = self.arbeit_wurzel.clone();
        self.lauf_starten(
            tr!("Das Beispiel wird angelegt", "Creating the example").into(),
            tr!("Dateien", "files"),
            move |_, _| kopie(heim.as_deref(), &|d| name_belegt(&arbeit, &bekannt, d)),
            Message::BeispielBereit,
        )
    }

    pub(crate) fn beispiel_bereit(&mut self, k: Result<Kopie, String>) -> Task<Message> {
        self.lauf_fertig();
        match k {
            Ok(k) => {
                merken(&mut self.einstellungen, &k);
                Task::batch([self.einstellungen_speichern(), self.oeffnen(k.daten)])
            }
            Err(e) => {
                self.melden(e, true, None);
                Task::none()
            }
        }
    }
}
