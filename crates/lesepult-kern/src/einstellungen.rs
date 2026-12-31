//! Die eigenen Einstellungen der Rust-App (nicht die `einstellungen.json`
//! der Python-App, die nur gelesen wird, siehe `ort::python_projekte`).

use crate::anordnung::Anordnung;
use crate::speichern::{sperre_benennen, umbenennen_wiederholt};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// Zähler für eindeutige Namen der Zwischendateien.
static ZAEHLER: AtomicU64 = AtomicU64::new(0);

/// Zuletzt geöffnete Projekte, höchstens so viele.
const ZULETZT_MAX: usize = 12;

/// Zustand einer Projektansicht, der beim nächsten Öffnen wiederkommt.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ProjektAnsicht {
    pub seite: Option<String>,
    pub filter: String,
    pub quelltext_offen: bool,
    /// Anteil des Fotos an der Breite von Foto und Abschrift in Promille (Trenner
    /// zwischen beiden); ohne Wert der Standard der App.
    pub foto_promille: Option<u16>,
    /// Foto und Abschrift gekoppelt (Werkzeug „Gekoppelt“); ohne Wert gilt
    /// [`AppEinstellungen::gekoppelt`].
    pub gekoppelt: Option<bool>,
    /// Prüfen zeigt die Spiegelseite (`true`) oder die Zeilenliste; ohne Wert die
    /// Spiegelseite (Task 25g).
    pub spiegelseite: Option<bool>,
    /// „Foto durchscheinen“ zuletzt gewählt (gilt für Seiten mit Text; Seiten ohne Text
    /// zeigen das Foto, bis man es dort ausschaltet).
    pub durchscheinen: Option<bool>,
    /// „Unterlage ausblenden“ (Task 25j): Fläche außerhalb der Seite im Foto überdeckt;
    /// ohne Wert an.
    pub unterlage_ausblenden: Option<bool>,
    /// Das Foto neben dem Text in „Eintragen“; ohne Wert an.
    pub eintragen_foto: Option<bool>,
}

/// Eine neuere Fassung von Lesepult, wie sie im öffentlichen Repository steht.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fassung {
    /// Ohne „v“: `0.3.1`.
    pub version: String,
    /// Seite mit den Hinweisen zum Release.
    pub seite: String,
    /// Datei für dieses System.
    pub url: String,
    pub sha256: String,
    /// Bytes.
    pub groesse: u64,
}

/// Automatische Aktualisierung (`aktualisierung` der App). Tage als `2026-12-25`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Aktualisierung {
    /// Beim Start nachsehen.
    pub suchen: bool,
    /// An diesem Tag wurde zuletzt nachgesehen.
    pub gesucht: Option<String>,
    /// An diesem Tag wurde „Später“ gewählt.
    pub spaeter: Option<String>,
    pub gefunden: Option<Fassung>,
}

impl Default for Aktualisierung {
    fn default() -> Self {
        Aktualisierung {
            suchen: true,
            gesucht: None,
            spaeter: None,
            gefunden: None,
        }
    }
}

/// Gewünschte Sprache der Oberfläche.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SprachWahl {
    /// Deutsch, wenn der Rechner deutsch eingestellt ist, sonst Englisch.
    #[default]
    System,
    Deutsch,
    Englisch,
}

/// Einstellungen der App.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppEinstellungen {
    pub sprache: SprachWahl,
    /// Ordner der Python-App (der mit `pruefen.py`).
    pub programmordner: Option<PathBuf>,
    /// Zuletzt geöffnete Projektordner, neueste zuerst.
    pub zuletzt: Vec<PathBuf>,
    /// Frist für Datei-Zugriffe in Sekunden.
    pub frist_s: u64,
    /// Schriftgröße der Abschrift-Liste (13–20, Standard 14).
    pub schriftgroesse: u16,
    /// Markierungen im Foto.
    pub marken: bool,
    /// Foto und Text gekoppelt.
    pub gekoppelt: bool,
    /// Breite der rechten Spalte in Punkten, wenn sie jemand gezogen hat.
    pub rechte_spalte: Option<u16>,
    /// Wo Foto, Text und Reiter stehen; `None`: Standardanordnung.
    pub anordnung: Option<Anordnung>,
    /// Ordner des Nachschlagewerks für alle Projekte.
    pub nachschlagewerk: Option<PathBuf>,
    pub export: BTreeMap<String, Value>,
    /// Ansicht je Projekt (Schlüssel: Projektname).
    pub ansicht: BTreeMap<String, ProjektAnsicht>,
    /// Fotoordner je Projekt auf diesem Rechner (Schlüssel: kanonischer Datenordner). Geht
    /// vor dem der Python-App.
    pub fotos: BTreeMap<String, PathBuf>,
    /// Projektdatei der Hausgeschichte je Projekt auf diesem Rechner (Schlüssel wie `fotos`).
    pub hausgeschichte: BTreeMap<String, PathBuf>,
    /// Projekte, in denen die KI in der Hausgeschichte nachsehen darf (Schlüssel wie `fotos`).
    pub ki_nachschlagen: BTreeSet<String>,
    /// Projekte, die jede Änderung von selbst an die Hausgeschichte übergeben (Schlüssel wie
    /// `fotos`).
    pub uebergabe_automatisch: BTreeSet<String>,
    pub aktualisierung: Aktualisierung,
}

impl Default for AppEinstellungen {
    fn default() -> Self {
        AppEinstellungen {
            sprache: SprachWahl::System,
            programmordner: None,
            zuletzt: Vec::new(),
            frist_s: 20,
            schriftgroesse: 14,
            marken: true,
            gekoppelt: true,
            rechte_spalte: None,
            anordnung: None,
            nachschlagewerk: None,
            export: BTreeMap::new(),
            ansicht: BTreeMap::new(),
            fotos: BTreeMap::new(),
            hausgeschichte: BTreeMap::new(),
            ki_nachschlagen: BTreeSet::new(),
            uebergabe_automatisch: BTreeSet::new(),
            aktualisierung: Aktualisierung::default(),
        }
    }
}

/// Die Einstellungsdatei ist vorhanden, aber nicht lesbar (wie `EinstellungenKaputt` in
/// `werkzeuge/ort.py`). Die App darf sie dann nicht überschreiben.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EinstellungenFehler {
    /// Nicht lesbar oder kein gültiger Inhalt; Grund für die Meldung.
    #[error("{}", trf!("Einstellungen nicht lesbar: {0}", "Settings not readable: {0}", .0))]
    Kaputt(String),
}

/// Liest die Einstellungen. Fehlt die Datei, gilt der Standard; fehlende Felder ebenso.
///
/// Regel R35: Ist die Datei vorhanden, aber nicht lesbar oder kein gültiger Inhalt, ist
/// das ein Fehler, nie still der Standard (sonst überschriebe das nächste Speichern sie).
pub fn laden(datei: &Path) -> Result<AppEinstellungen, EinstellungenFehler> {
    let bytes = match std::fs::read(datei) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(AppEinstellungen::default());
        }
        Err(e) => return Err(EinstellungenFehler::Kaputt(e.to_string())),
    };
    serde_json::from_slice(&bytes).map_err(|e| EinstellungenFehler::Kaputt(e.to_string()))
}

impl AppEinstellungen {
    /// Schreibt atomar: Zwischendatei im selben Ordner, auf die Platte gebracht
    /// (`sync_all`), dann umbenennen. Ist die Datei gesperrt (Virenscanner), bis zu 25
    /// Versuche wie bei den Seiten; blockiert dann etwa 20 s. Scheitert es, bleibt die alte.
    pub fn speichern(&self, datei: &Path) -> std::io::Result<()> {
        self.speichern_mit(
            datei,
            &mut |von, nach| std::fs::rename(von, nach),
            &mut |d| std::thread::sleep(d),
        )
    }

    /// Wie [`AppEinstellungen::speichern`], mit austauschbarem Umbenennen und Warten (Tests).
    pub fn speichern_mit(
        &self,
        datei: &Path,
        umbenennen: &mut dyn FnMut(&Path, &Path) -> std::io::Result<()>,
        warten: &mut dyn FnMut(Duration),
    ) -> std::io::Result<()> {
        let ordner = match datei.parent() {
            Some(o) if !o.as_os_str().is_empty() => o,
            _ => Path::new("."),
        };
        std::fs::create_dir_all(ordner)?;
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)? + "\n";
        // Prozess und Zähler: Zwei Speicherungen gleichzeitig (auch aus Threads) teilen sich
        // nie eine Zwischendatei.
        let nr = ZAEHLER.fetch_add(1, Ordering::Relaxed);
        let zwischen = ordner.join(format!(
            "~lesepult-einstellungen-{}-{nr}.tmp",
            std::process::id()
        ));
        let ergebnis = (|| {
            let mut f = std::fs::File::create(&zwischen)?;
            std::io::Write::write_all(&mut f, text.as_bytes())?;
            f.sync_all()?;
            drop(f);
            umbenennen_wiederholt(&zwischen, datei, umbenennen, warten).map_err(sperre_benennen)
        })();
        if ergebnis.is_err() {
            let _ = std::fs::remove_file(&zwischen);
        }
        ergebnis
    }

    /// Der gemerkte Fotoordner des Projekts mit dem Datenordner `daten`.
    pub fn fotoordner(&self, daten: &Path) -> Option<&PathBuf> {
        self.fotos.get(&*daten.to_string_lossy())
    }

    pub fn fotoordner_merken(&mut self, daten: &Path, fotos: PathBuf) {
        self.fotos
            .insert(daten.to_string_lossy().into_owned(), fotos);
    }

    pub fn hausgeschichte(&self, daten: &Path) -> Option<&PathBuf> {
        self.hausgeschichte.get(&*daten.to_string_lossy())
    }

    /// Darf die KI zu unsicheren Namen dieses Projekts in der Hausgeschichte nachsehen?
    pub fn ki_darf_nachschlagen(&self, daten: &Path) -> bool {
        self.ki_nachschlagen.contains(&*daten.to_string_lossy())
    }

    pub fn ki_nachschlagen_merken(&mut self, daten: &Path, an: bool) {
        let daten = daten.to_string_lossy().into_owned();
        if an {
            self.ki_nachschlagen.insert(daten);
        } else {
            self.ki_nachschlagen.remove(&daten);
        }
    }

    /// Übergibt das Projekt jede Änderung von selbst an die Hausgeschichte?
    pub fn uebergibt_automatisch(&self, daten: &Path) -> bool {
        self.uebergabe_automatisch
            .contains(&*daten.to_string_lossy())
    }

    pub fn uebergabe_automatisch_merken(&mut self, daten: &Path, an: bool) {
        let daten = daten.to_string_lossy().into_owned();
        if an {
            self.uebergabe_automatisch.insert(daten);
        } else {
            self.uebergabe_automatisch.remove(&daten);
        }
    }

    /// Merkt die Projektdatei der Hausgeschichte; `None` vergisst sie.
    pub fn hausgeschichte_merken(&mut self, daten: &Path, datei: Option<PathBuf>) {
        let daten = daten.to_string_lossy().into_owned();
        match datei {
            Some(d) => self.hausgeschichte.insert(daten, d),
            // Die Erlaubnis galt dieser Datei.
            None => {
                self.ki_nachschlagen.remove(&daten);
                self.uebergabe_automatisch.remove(&daten);
                self.hausgeschichte.remove(&daten)
            }
        };
    }

    /// Datenordner aller Projekte, die Lesepult auf diesem Rechner kennt.
    pub fn bekannte(&self) -> Vec<PathBuf> {
        let mut alle = self.zuletzt.clone();
        alle.extend(self.fotos.keys().map(PathBuf::from));
        alle
    }

    /// Merkt ein Projekt als zuletzt geöffnet: vorn, ohne Doppelte, höchstens 12.
    pub fn zuletzt_merken(&mut self, p: &Path) {
        self.zuletzt.retain(|x| x != p);
        self.zuletzt.insert(0, p.to_path_buf());
        self.zuletzt.truncate(ZULETZT_MAX);
    }
}

/// Sucht den Ordner der Python-App unter dem Heimordner; erkannt an `pruefen.py`.
pub fn programmordner_suchen(heim: &Path) -> Option<PathBuf> {
    [
        "Developer/Ahnenforschung/transcription-desk",
        "Documents/transcription-desk",
        "Dokumente/transcription-desk",
    ]
    .iter()
    .map(|rel| heim.join(rel))
    .find(|k| k.join("pruefen.py").is_file())
}
