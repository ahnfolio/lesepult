//! Projekte und Ablageorte, gleich wie `werkzeuge/ort.py` der Python-App.
//!
//! Referenz ist die Fassung auf dem Zweig `projekte-diktat` (dort sind die
//! Projekte eingebaut); Zeilenangaben beziehen sich auf diese Datei. Die
//! Rust-App liest die `einstellungen.json` der Python-App nur.

use crate::datei::{FristFehler, mit_frist_ergebnis};
use crate::eintragsarten::Arten;
use crate::fehler::{Ergebnis, Fehler};
use crate::format::{formatieren, stand_datei};
use crate::layout::Doppelseiten;
use crate::speichern::{SpeicherFehler, atomar_schreiben};
use crate::zusatz::{ProjektZusaetze, ZusatzId};
use regex::Regex;
use serde_json::{Map, Value};
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

/// Zusätze eines Dickert-Projekts ohne `projekt.json` (`ZUSAETZE_DICKERT`, ort.py:66).
pub const DICKERT_ZUSAETZE: [&str; 6] = [
    "personen",
    "gedcom",
    "hausgeschichte",
    "kurzschrift",
    "glossar",
    "transkribus",
];

/// Dateien, die in freien Projekten keine Seiten sind (`NICHT_SEITE`, ort.py:67).
/// `teilzeichen_verworfen.json` fehlt dort, daher auch hier.
pub(crate) const NICHT_SEITE: [&str; 3] = ["projekt.json", "glossar.json", "zeichen_eigen.json"];

/// Größte Zahl der Pfadteile einer freien Seite (ort.py:145: `1 <= len(teile) <= 3`).
const MAX_TEILE: usize = 3;

/// `BAND` (ort.py:35).
static BAND: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[IVX]+$").unwrap());
/// `SEITE` (ort.py:34); Konfliktkopien („SAM_1 (conflicted copy …).json“) zählen nicht.
static SEITE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^SAM_\d+\.json$").unwrap());
static ZAHLEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d+").unwrap());

/// Aufbau eines Projekts (`projekt.json` → `muster`, ort.py:109).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Muster {
    /// `<Band>/SAM_xxxx.json`.
    Dickert,
    /// Beliebige Ordner mit `*.json`.
    Frei,
}

/// Ein Projekt (`projekte()` ort.py:79 und `_projektdatei` ort.py:101).
#[derive(Debug, Clone, PartialEq)]
pub struct Projekt {
    pub name: String,
    pub titel: String,
    pub daten: PathBuf,
    pub fotos: Option<PathBuf>,
    pub arbeit: PathBuf,
    pub muster: Muster,
    /// Namen aus `projekt.json` → `zusaetze` (alte Namen und Ids), unverändert.
    pub zusaetze: Vec<String>,
    /// `projekt.json` → `zusatz` (Einstellungen je Zusatz).
    pub zusatz_konfig: Map<String, Value>,
    /// Hinweis zum Laden (z. B. kaputte `projekt.json`), sichtbar zu machen.
    pub warnung: Option<String>,
    /// `projekt.json` → `doppelseiten` (ort.py:170, Ruling R66): "aus", "an", "auto";
    /// fehlt es oder ist es etwas anderes, [`Doppelseiten::Aus`]. Gilt für die Erkennung
    /// der Felder ([`crate::layout::layout`]).
    pub doppelseiten: Doppelseiten,
    /// Welche Arten von Einträgen es gibt (`_eintraege/arten.json`).
    pub arten: Arc<Arten>,
}

impl Projekt {
    /// Arbeitskopien der Fotos (`BILDER`, ort.py:127).
    pub fn bilder(&self) -> PathBuf {
        self.arbeit.join("_bilder")
    }

    /// Vorige Fassungen (`SICHERUNG`, ort.py:130).
    pub fn sicherung(&self) -> PathBuf {
        self.arbeit.join("_sicherung")
    }

    /// `GLOSSAR` (ort.py:131).
    pub fn glossar(&self) -> PathBuf {
        self.daten.join("glossar.json")
    }

    /// Ist der Name in `zusaetze` (`zusatz`, ort.py:136)? Nur der Name, keine Aliase.
    pub fn zusatz(&self, name: &str) -> bool {
        self.zusaetze.iter().any(|z| z == name)
    }

    /// Eingeschaltete Zusätze der Rust-App; Ids und Aliase, Unbekanntes wird übergangen.
    pub fn zusaetze_ein(&self) -> ProjektZusaetze {
        ProjektZusaetze {
            ein: self
                .zusaetze
                .iter()
                .flat_map(|n| ZusatzId::aus_name(n))
                .collect(),
            konfig: self.zusatz_konfig.clone(),
        }
    }
}

fn nicht_leer(j: &Value, schluessel: &str) -> Option<String> {
    j.get(schluessel)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(String::from)
}

/// `Path(x).expanduser()` mit dem übergebenen Heimordner.
pub(crate) fn expanduser(s: &str, heim: &Path) -> PathBuf {
    if s == "~" {
        heim.to_path_buf()
    } else if let Some(r) = s.strip_prefix("~/").or_else(|| s.strip_prefix("~\\")) {
        heim.join(r)
    } else {
        PathBuf::from(s)
    }
}

/// Prüfung „ist das ein Ordner?“, austauschbar für Tests mit hängender Nextcloud.
pub type OrdnerPruefung = Arc<dyn Fn(&Path) -> bool + Send + Sync>;

/// Standardfrist der Nextcloud-Suche in Sekunden (wie die Datei-Frist der App).
const SUCHE_FRIST_S: u64 = 20;

/// `nextcloud_wurzeln` (ort.py:51): `~/Nextcloud*`, dann `~/Library/CloudStorage/Nextcloud*`,
/// je nach Namen sortiert, nur Ordner.
fn nextcloud_wurzeln(heim: &Path, ist_ordner: &dyn Fn(&Path) -> bool) -> Vec<PathBuf> {
    let glob = |ordner: PathBuf| {
        let mut v: Vec<PathBuf> = std::fs::read_dir(ordner)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("Nextcloud"))
            .map(|e| e.path())
            .collect();
        v.sort();
        v
    };
    let mut k = glob(heim.to_path_buf());
    k.extend(glob(heim.join("Library").join("CloudStorage")));
    k.into_iter().filter(|p| ist_ordner(p)).collect()
}

/// Sucht in der Nextcloud, mit Frist. Hängt sie, ist nichts gefunden und weitere
/// Suchen entfallen (`gesperrt`), damit der Start nicht mehrfach wartet.
struct Suche {
    heim: PathBuf,
    frist: Duration,
    ist_ordner: OrdnerPruefung,
    gesperrt: Cell<bool>,
}

impl Suche {
    /// `_ort` (ort.py:57), zweiter Teil: erster vorhandener Unterordner `rel` der Wurzeln.
    fn finden(&self, rel: &[&str]) -> Option<PathBuf> {
        if self.gesperrt.get() {
            return None;
        }
        let heim = self.heim.clone();
        let ist_ordner = Arc::clone(&self.ist_ordner);
        let rel: Vec<String> = rel.iter().map(|t| t.to_string()).collect();
        match mit_frist_ergebnis(self.frist, move || {
            nextcloud_wurzeln(&heim, &*ist_ordner)
                .into_iter()
                .find_map(|w| {
                    let k = rel.iter().fold(w, |p, t| p.join(t));
                    ist_ordner(&k).then_some(k)
                })
        }) {
            Ok(r) => r,
            Err(FristFehler::Abgelaufen) => {
                self.gesperrt.set(true);
                None
            }
            Err(FristFehler::Abgestuerzt) => None,
        }
    }
}

/// Sucht den Unterordner `rel` in der Nextcloud unter `heim` (`~/Nextcloud*`,
/// `~/Library/CloudStorage/Nextcloud*`), mit Frist. `Ok(None)`, wenn es ihn nicht gibt;
/// `Err(Abgelaufen)`, wenn die Nextcloud nicht antwortet (das ist kein „nicht da“).
/// Blockiert bis zur Frist, nie im Oberflächen-Thread.
pub fn nextcloud_unterordner(
    heim: &Path,
    rel: &[&str],
    frist: Duration,
) -> Result<Option<PathBuf>, FristFehler> {
    nextcloud_unterordner_mit(heim, rel, frist, Arc::new(|p: &Path| p.is_dir()))
}

/// Wie [`nextcloud_unterordner`], mit eigener Ordnerprüfung (für Tests mit hängender Nextcloud).
pub fn nextcloud_unterordner_mit(
    heim: &Path,
    rel: &[&str],
    frist: Duration,
    ist_ordner: OrdnerPruefung,
) -> Result<Option<PathBuf>, FristFehler> {
    let suche = Suche {
        heim: heim.to_path_buf(),
        frist,
        ist_ordner,
        gesperrt: Cell::new(false),
    };
    let gefunden = suche.finden(rel);
    if suche.gesperrt.get() {
        return Err(FristFehler::Abgelaufen);
    }
    Ok(gefunden)
}

/// `_ort` (ort.py:57): Eintrag der Einstellungen oder Suche in der Nextcloud.
fn ort(e: &Value, schluessel: &str, rel: &[&str], suche: &Suche) -> Option<PathBuf> {
    if let Some(s) = nicht_leer(e, schluessel) {
        return Some(expanduser(&s, &suche.heim));
    }
    suche.finden(rel)
}

/// `_arbeitsordner` (ort.py:70).
fn arbeitsordner(name: &str, e: &Value, programmordner: &Path, heim: &Path) -> PathBuf {
    if let Some(s) = nicht_leer(e, "arbeit") {
        return expanduser(&s, heim);
    }
    if name == "Dickert" {
        return programmordner.to_path_buf();
    }
    let kurz: String = name
        .to_lowercase()
        .chars()
        .map(|c| {
            if matches!(c, 'a'..='z' | 'ä' | 'ö' | 'ü' | 'ß' | '0'..='9') {
                c
            } else {
                '-'
            }
        })
        .collect();
    programmordner.join("_projekte").join(kurz)
}

/// Alle Projekte der Python-App (`projekte()`, ort.py:79), aus
/// `<programmordner>/einstellungen.json` (fehlt oder kaputt: leere Einstellungen).
///
/// Die alten Schlüssel `daten`/`fotos`/`arbeit`, gar kein Eintrag oder ein Fund der
/// Selbstsuche in der Nextcloud ergeben „Dickert“, danach folgen die `projekte`. Fehlt `daten` bei Dickert, wird in der
/// Nextcloud unter `Ahnenforschung/Dickert-Abschrift` gesucht (mit Frist, Standard 20 s),
/// sonst gilt der Programmordner (ort.py:91). Ein freies Projekt ohne `daten` bekommt
/// den Platzhalter `<programmordner>/_projekte/daten` (ort.py:94).
/// Blockiert den aufrufenden Thread bis zu 20 s (Nextcloud-Suche); nie im
/// Oberflächen-Thread aufrufen. Eine kaputte `projekt.json` ergibt `warnung` und für
/// Projekte außer „Dickert“ das freie Muster (Abweichung von Python, Regel R13).
pub fn python_projekte(programmordner: &Path, heim: &Path) -> Vec<Projekt> {
    python_projekte_mit_frist(
        programmordner,
        heim,
        Duration::from_secs(SUCHE_FRIST_S),
        Arc::new(|p: &Path| p.is_dir()),
    )
}

/// Wie [`python_projekte`], aber mit eigener Frist und Ordnerprüfung für die
/// Nextcloud-Suche. Läuft die Suche über die Frist, gilt der Ordner als nicht
/// gefunden (der Thread zählt in `datei::haengende`), und die Suche entfällt danach.
pub fn python_projekte_mit_frist(
    programmordner: &Path,
    heim: &Path,
    frist: Duration,
    ist_ordner: OrdnerPruefung,
) -> Vec<Projekt> {
    let suche = Suche {
        heim: heim.to_path_buf(),
        frist,
        ist_ordner,
        gesperrt: Cell::new(false),
    };
    let e: Value = std::fs::read(programmordner.join("einstellungen.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| Value::Object(Map::new()));
    let eintraege: Vec<&Value> = e
        .get("projekte")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|p| p.is_object() && nicht_leer(p, "name").is_some())
        .collect();
    let ist_dickert = |p: &Value| nicht_leer(p, "name").as_deref() == Some("Dickert");
    let eigener = eintraege.iter().any(|p| ist_dickert(p));
    let mut liste: Vec<(String, Value)> = Vec::new();
    // Dickert auch dann, wenn schon freie Projekte eingetragen sind und nur die Selbstsuche es
    // findet (der Normalfall; „Neues Projekt“ der Python-App trägt Dickert nicht ein).
    if nicht_leer(&e, "daten").is_some()
        || nicht_leer(&e, "fotos").is_some()
        || eintraege.is_empty()
        || (!eigener
            && suche
                .finden(&["Ahnenforschung", "Dickert-Abschrift"])
                .is_some())
    {
        liste.push(("Dickert".into(), e.clone()));
    }
    // Ein eigener Eintrag „Dickert“ steht vorn.
    let ohne_alten = liste.is_empty();
    for p in eintraege.iter().filter(|p| ohne_alten && ist_dickert(p)) {
        liste.push(("Dickert".into(), (*p).clone()));
    }
    for p in eintraege.iter().filter(|p| !ist_dickert(p)) {
        liste.push((nicht_leer(p, "name").unwrap_or_default(), (*p).clone()));
    }
    liste
        .into_iter()
        .map(|(name, p)| {
            let (daten, fotos) = if name == "Dickert" {
                let daten = ort(
                    &p,
                    "daten",
                    &["Ahnenforschung", "Dickert-Abschrift"],
                    &suche,
                )
                .unwrap_or_else(|| programmordner.to_path_buf());
                let fotos = ort(
                    &p,
                    "fotos",
                    &["Ahnenforschung", "Hausnummernabschrift Dickert"],
                    &suche,
                );
                (daten, fotos)
            } else {
                let daten = nicht_leer(&p, "daten")
                    .map(|s| expanduser(&s, heim))
                    .unwrap_or_else(|| programmordner.join("_projekte").join("daten"));
                (daten, nicht_leer(&p, "fotos").map(|s| expanduser(&s, heim)))
            };
            let arbeit = arbeitsordner(&name, &p, programmordner, heim);
            // Abweichung von Python (Regel R13): Eine kaputte `projekt.json` wird nie still
            // zu „Dickert“. Nur das Projekt „Dickert“ bleibt Dickert; jedes andere gilt als
            // frei, ohne Zusätze. Der Grund steht in `warnung`.
            let (j, warnung) = match projekt_json(&daten) {
                Ok(j) => (j, None),
                Err(e) if name == "Dickert" => (Value::Object(Map::new()), Some(meldung(e))),
                Err(e) => (
                    serde_json::json!({"muster": "frei", "zusaetze": []}),
                    Some(meldung(e)),
                ),
            };
            let mut projekt =
                projekt_lesen(&name, standardmuster(&name), &daten, fotos, &arbeit, &j);
            projekt.warnung = warnung;
            projekt
        })
        .collect()
}

/// Meldung eines Fehlers ohne Vorspann der Fehlerart.
fn meldung(e: Fehler) -> String {
    match e {
        Fehler::Ungueltig(m) => m,
        a => a.to_string(),
    }
}

/// `projekt.json` streng lesen: fehlt sie, ist das ein leeres Objekt (Standardwerte);
/// ist sie vorhanden, aber kein lesbares JSON-Objekt, ein Fehler.
fn projekt_json(daten: &Path) -> Ergebnis<Value> {
    let nicht_lesbar = |grund: String| {
        Fehler::Ungueltig(trf!(
            "projekt.json nicht lesbar: {grund}",
            "projekt.json not readable: {grund}"
        ))
    };
    match std::fs::read(daten.join("projekt.json")) {
        Ok(b) => match serde_json::from_slice::<Value>(&b) {
            Ok(v) if v.is_object() => Ok(v),
            Ok(_) => Err(nicht_lesbar(
                tr!("kein JSON-Objekt", "not a JSON object").into(),
            )),
            Err(e) => Err(nicht_lesbar(e.to_string())),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Value::Object(Map::new())),
        Err(e) => Err(nicht_lesbar(e.to_string())),
    }
}

/// Schaltet den Zusatz „Einträge“ in `projekt.json` ein oder aus und liefert die Namen in
/// `zusaetze` danach. Alles andere in der Datei bleibt, auch die Einträge in den Seiten. Hat jemand
/// die Datei inzwischen geändert, kommt [`SpeicherFehler::Konflikt`]. `zeit` ist `JJJJMMTT-HHMMSS`.
pub fn eintraege_schalten(
    p: &Projekt,
    an: bool,
    zeit: &str,
) -> Result<Vec<String>, SpeicherFehler> {
    let ziel = p.daten.join("projekt.json");
    let stand = stand_datei(&ziel)?;
    let mut j = projekt_json(&p.daten).map_err(|e| SpeicherFehler::Io(e.to_string()))?;
    let mut namen: Vec<Value> = match j.get("zusaetze").and_then(Value::as_array) {
        Some(a) => a.clone(),
        None => p.zusaetze.iter().map(|z| Value::from(z.as_str())).collect(),
    };
    namen.retain(|n| {
        n.as_str()
            .is_none_or(|n| !ZusatzId::aus_name(n).contains(&ZusatzId::Eintraege))
    });
    if an {
        namen.push(ZusatzId::Eintraege.id().into());
    }
    let danach = namen
        .iter()
        .filter_map(Value::as_str)
        .map(String::from)
        .collect();
    j["zusaetze"] = Value::Array(namen);
    atomar_schreiben(
        &ziel,
        &p.daten.join("_sicherung"),
        &formatieren(&j),
        Some(&stand),
        zeit,
        &mut |von, nach| std::fs::rename(von, nach),
        &mut |d| std::thread::sleep(d),
    )?;
    Ok(danach)
}

/// Muster eines Projekts der Python-App, wenn `projekt.json` fehlt oder keins nennt
/// (`_projektdatei`): nur „Dickert“ ist Dickert, jedes andere Projekt ist frei.
fn standardmuster(name: &str) -> Muster {
    if name == "Dickert" {
        Muster::Dickert
    } else {
        Muster::Frei
    }
}

/// `_projektdatei`: Projekt aus dem Inhalt von `projekt.json` `j`; nennt sie kein gültiges
/// Muster (oder ist `j` leer), gilt `standard`. Ohne `zusaetze` hat Dickert die alten, ein
/// freies Projekt keine.
fn projekt_lesen(
    name: &str,
    standard: Muster,
    daten: &Path,
    fotos: Option<PathBuf>,
    arbeit: &Path,
    j: &Value,
) -> Projekt {
    let muster = match j.get("muster").and_then(Value::as_str) {
        Some("frei") => Muster::Frei,
        Some("dickert") => Muster::Dickert,
        _ => standard,
    };
    let zusaetze = match j.get("zusaetze").and_then(Value::as_array) {
        Some(a) => a
            .iter()
            .filter_map(Value::as_str)
            .map(String::from)
            .collect(),
        None if muster == Muster::Dickert => {
            DICKERT_ZUSAETZE.iter().map(|s| s.to_string()).collect()
        }
        None => Vec::new(),
    };
    Projekt {
        name: name.to_string(),
        titel: nicht_leer(j, "titel").unwrap_or_else(|| name.to_string()),
        daten: daten.to_path_buf(),
        fotos,
        arbeit: arbeit.to_path_buf(),
        muster,
        zusaetze,
        zusatz_konfig: j
            .get("zusatz")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default(),
        warnung: None,
        doppelseiten: j
            .get("doppelseiten")
            .and_then(Value::as_str)
            .map_or(Doppelseiten::Aus, Doppelseiten::aus_text),
        arten: Arc::new(Arten::laden(daten)),
    }
}

/// Projekt aus einem Datenordner, den die Python-App nicht kennt. Der Name ist der
/// Ordnername. Fehlt `projekt.json`, gelten die Standardwerte (Dickert): So öffnet sich die
/// Dickert-Abschrift auch ohne Python-App, und ein versehentlich gewählter Ordner voller
/// fremder JSON-Dateien wird nicht zum Projekt. Kennt die Python-App das Projekt, gilt
/// [`projekt_mit_namen`].
///
/// **Abweichung von Python:** Ist `projekt.json` vorhanden, aber kein lesbares
/// JSON-Objekt, ist das ein Fehler (`Fehler::Ungueltig`). Python fiele still auf
/// Dickert zurück und würde das Projekt dadurch falsch deuten, womöglich beim
/// Schreiben beschädigen; hier soll der Mensch die Datei erst reparieren.
pub fn projekt_aus_ordner(daten: &Path, fotos: Option<&Path>, arbeit: &Path) -> Ergebnis<Projekt> {
    let name = daten
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Projekt".into());
    let j = projekt_json(daten)?;
    Ok(projekt_lesen(
        &name,
        Muster::Dickert,
        daten,
        fotos.map(Path::to_path_buf),
        arbeit,
        &j,
    ))
}

/// Projekt `name` der Python-App aus seinem Datenordner; sonst wie [`projekt_aus_ordner`].
/// Fehlt `projekt.json`, entscheidet wie dort der Name: „Dickert“ ist Dickert, jedes andere
/// Projekt frei.
pub fn projekt_mit_namen(
    name: &str,
    daten: &Path,
    fotos: Option<&Path>,
    arbeit: &Path,
) -> Ergebnis<Projekt> {
    let j = projekt_json(daten)?;
    Ok(projekt_lesen(
        name,
        standardmuster(name),
        daten,
        fotos.map(Path::to_path_buf),
        arbeit,
        &j,
    ))
}

/// Ist der Dateiname `n` schon am Namen eine Konfliktkopie (R47)?
/// * Nextcloud: „… (conflicted copy …)“, „… (Konflikt …)“ und die ältere Form
///   `<Name>_conflict-JJJJMMTT-HHMMSS`;
/// * Dropbox: „… (Anna Muster's conflicted copy …)“, deutsch „… (Konfliktkopie …)“;
/// * Syncthing: `<Name>.sync-conflict-JJJJMMTT-HHMMSS-<Gerät>.<Endung>`.
///
/// OneDrive-Kopien erkennt erst [`ist_konflikt_mit`] (sie brauchen das Original daneben).
/// iCloud-Kopien „Name 2.json“ zählen nicht: Sie sind von einer Seite, die so heißt,
/// nicht zu unterscheiden.
pub fn ist_konflikt(n: &str) -> bool {
    n.contains("(conflicted copy")
        || n.contains("(Konflikt")
        || alte_konfliktform(n)
        || DROPBOX_KONFLIKT.is_match(n)
        || SYNCTHING_KONFLIKT.is_match(n)
}

/// Ist der Dateiname `n` eine Konfliktkopie? Wie [`ist_konflikt`], dazu OneDrive:
/// `<Name>-<RECHNERNAME>.<Endung>` (Groß- und Kleinschreibung gleich), aber nur, wenn
/// `rechner` bekannt und nicht leer ist **und** das Original `<Name>.<Endung>` im selben
/// Ordner liegt (`gibt_es`, Regel R54); sonst bleibt die Datei eine Seite.
pub fn ist_konflikt_mit(n: &str, rechner: Option<&str>, gibt_es: impl Fn(&str) -> bool) -> bool {
    ist_konflikt(n)
        || rechner
            .and_then(|r| onedrive_original(n, r))
            .is_some_and(|o| gibt_es(&o))
}

/// Ist `rel` (Pfad im Projekt, mit `/`) eine Konfliktkopie? [`ist_konflikt_mit`] mit dem
/// Namen dieses Rechners und dem Ordner der Datei.
fn ist_konflikt_in(p: &Projekt, rel: &str) -> bool {
    let (ordner, n) = rel.rsplit_once('/').unwrap_or(("", rel));
    ist_konflikt_mit(n, rechnername(), |o| p.daten.join(ordner).join(o).is_file())
}

/// Dropbox: Klammer mit „conflicted copy“ darin („(Anna's conflicted copy 2026-12-01)“).
static DROPBOX_KONFLIKT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\([^()]*conflicted copy[^()]*\)").unwrap());

/// Syncthing: `.sync-conflict-JJJJMMTT-HHMMSS`.
static SYNCTHING_KONFLIKT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.sync-conflict-\d{8}-\d{6}").unwrap());

/// OneDrive hängt den Rechnernamen an den Namen ohne Endung: `SAM_9001-RECHNER.json`.
/// Gibt den Namen des Originals zurück (`SAM_9001.json`), sonst `None`.
pub fn onedrive_original(n: &str, rechner: &str) -> Option<String> {
    if rechner.is_empty() {
        return None;
    }
    let (stamm, endung) = match n.rsplit_once('.') {
        Some((s, e)) => (s, Some(e)),
        None => (n, None),
    };
    let anhang: Vec<char> = format!("-{rechner}").chars().collect();
    let zeichen: Vec<char> = stamm.chars().collect();
    if zeichen.len() <= anhang.len() {
        return None;
    }
    let (vorne, hinten) = zeichen.split_at(zeichen.len() - anhang.len());
    let gleich = hinten
        .iter()
        .zip(&anhang)
        .all(|(a, b)| a.to_lowercase().eq(b.to_lowercase()));
    if !gleich {
        return None;
    }
    let vorne: String = vorne.iter().collect();
    Some(match endung {
        Some(e) => format!("{vorne}.{e}"),
        None => vorne,
    })
}

/// Name dieses Rechners für die OneDrive-Kopien: `COMPUTERNAME` (Windows), sonst
/// `HOSTNAME`, sonst unbekannt (dann zählen keine OneDrive-Kopien).
pub fn rechnername() -> Option<&'static str> {
    static NAME: LazyLock<Option<String>> = LazyLock::new(|| {
        ["COMPUTERNAME", "HOSTNAME"]
            .iter()
            .filter_map(|v| std::env::var(v).ok())
            .map(|n| n.trim().to_string())
            .find(|n| !n.is_empty())
    });
    NAME.as_deref()
}

/// `_conflict-` gefolgt von 8 Ziffern, `-` und 6 Ziffern (ältere Nextcloud-Fassungen).
fn alte_konfliktform(n: &str) -> bool {
    n.match_indices("_conflict-").any(|(i, m)| {
        let rest = &n.as_bytes()[i + m.len()..];
        rest.len() >= 15
            && rest[..8].iter().all(u8::is_ascii_digit)
            && rest[8] == b'-'
            && rest[9..15].iter().all(u8::is_ascii_digit)
    })
}

/// Wie `ist_seite`, aber ohne die Prüfung auf Konfliktkopien (für `konfliktkopien`).
fn seite_ohne_konflikt(p: &Projekt, rel: &str) -> bool {
    let teile: Vec<&str> = rel.split('/').collect();
    match p.muster {
        Muster::Dickert => {
            teile.len() == 2 && BAND.is_match(teile[0]) && teile[1].ends_with(".json")
        }
        Muster::Frei => {
            if !(1..=MAX_TEILE).contains(&teile.len()) {
                return false;
            }
            if teile
                .iter()
                .any(|t| t.starts_with('_') || t.starts_with('.'))
                || teile[teile.len() - 1].starts_with('~')
            {
                return false;
            }
            let n = teile[teile.len() - 1];
            n.ends_with(".json") && !NICHT_SEITE.contains(&n)
        }
    }
}

/// Ist `rel` eine Abschrift dieses Projekts (`ist_seite`, ort.py:140)?
///
/// Dickert: `<Band>/SAM_<Ziffern>.json`. Frei: eine `*.json` mit höchstens drei Pfadteilen
/// (also zwei Ordnern), nicht `projekt.json`, `glossar.json`, `zeichen_eigen.json`, nicht
/// `~…`, kein Pfadteil mit `_` oder `.` am Anfang, keine Konfliktkopie.
pub fn ist_seite(p: &Projekt, rel: &str) -> bool {
    let rel = rel.replace('\\', "/");
    match p.muster {
        Muster::Dickert => {
            let t: Vec<&str> = rel.split('/').collect();
            t.len() == 2 && BAND.is_match(t[0]) && SEITE.is_match(t[1])
        }
        Muster::Frei => seite_ohne_konflikt(p, &rel) && !ist_konflikt_in(p, &rel),
    }
}

/// Teil eines Sortierschlüssels (`_natuerlich`, ort.py:153): Zahlen vor Text, Zahlen nach
/// Wert (ohne führende Nullen: erst Länge, dann Ziffern), Text ohne Groß/Klein.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Teil {
    Zahl(usize, String),
    Text(String),
}

fn natuerlich(s: &str) -> Vec<Teil> {
    // Python: re.split(r"(\d+)", s) liefert Text und Zahlen abwechselnd, beginnend mit Text
    // (auch leer); ein leerer Text ist (1, 0, "").
    let mut v = Vec::new();
    let mut ende = 0;
    for m in ZAHLEN.find_iter(s) {
        v.push(Teil::Text(s[ende..m.start()].to_lowercase()));
        let z = m.as_str().trim_start_matches('0');
        v.push(Teil::Zahl(z.len(), z.to_string()));
        ende = m.end();
    }
    v.push(Teil::Text(s[ende..].to_lowercase()));
    v
}

/// Sortierschlüssel eines Pfads (`/`): Ordner für Ordner natürlich, dann die Datei
/// (ort.py:173–174).
pub(crate) fn natuerlicher_pfad(rel: &str) -> impl Ord + use<> {
    let (ordner, datei) = rel.rsplit_once('/').unwrap_or(("", rel));
    let o: Vec<Vec<Teil>> = if ordner.is_empty() {
        Vec::new()
    } else {
        ordner.split('/').map(natuerlich).collect()
    };
    (o, natuerlich(datei))
}

fn json_dateien_frei(
    wurzel: &Path,
    vor: &str,
    tiefe: usize,
    aus: &mut Vec<(String, PathBuf)>,
) -> std::io::Result<()> {
    for e in std::fs::read_dir(wurzel)? {
        let e = e?;
        let n = e.file_name().to_string_lossy().into_owned();
        let rel = if vor.is_empty() {
            n.clone()
        } else {
            format!("{vor}/{n}")
        };
        let pfad = e.path();
        if pfad.is_dir() {
            // Nur absteigen, wo noch eine Seite liegen kann (Ergebnis wie `rglob`).
            if tiefe + 1 < MAX_TEILE && !n.starts_with('_') && !n.starts_with('.') {
                json_dateien_frei(&pfad, &rel, tiefe + 1, aus)?;
            }
        } else if n.ends_with(".json") {
            aus.push((rel, pfad));
        }
    }
    Ok(())
}

/// Alle JSON-Kandidaten des Projekts, sortiert wie `seitendateien` (ort.py:157).
fn kandidaten(p: &Projekt) -> Ergebnis<Vec<(String, PathBuf)>> {
    if !p.daten.is_dir() {
        return Ok(Vec::new());
    }
    let mut v = Vec::new();
    match p.muster {
        Muster::Dickert => {
            // Bänden und Dateien nach Namen (ort.py:162–166).
            let mut baende: Vec<(String, PathBuf)> = Vec::new();
            for e in std::fs::read_dir(&p.daten)? {
                let e = e?;
                let n = e.file_name().to_string_lossy().into_owned();
                if e.path().is_dir() && BAND.is_match(&n) {
                    baende.push((n, e.path()));
                }
            }
            baende.sort();
            for (band, pfad) in baende {
                let mut dateien: Vec<(String, PathBuf)> = Vec::new();
                for e in std::fs::read_dir(&pfad)? {
                    let e = e?;
                    let n = e.file_name().to_string_lossy().into_owned();
                    if n.ends_with(".json") {
                        dateien.push((n, e.path()));
                    }
                }
                dateien.sort();
                v.extend(dateien.into_iter().map(|(n, f)| (format!("{band}/{n}"), f)));
            }
        }
        Muster::Frei => {
            json_dateien_frei(&p.daten, "", 0, &mut v)?;
            // Ordner für Ordner natürlich, dann Datei natürlich (ort.py:173–174);
            // bei Gleichstand nach dem Pfad, damit die Reihenfolge feststeht.
            v.sort_by(|a, b| {
                natuerlicher_pfad(&a.0)
                    .cmp(&natuerlicher_pfad(&b.0))
                    .then_with(|| a.0.cmp(&b.0))
            });
        }
    }
    Ok(v)
}

/// Alle Abschriften als (relativer Pfad mit `/`, Pfad), sortiert (`seitendateien`, ort.py:157).
/// Dickert: Band, dann Name (nach Zeichenfolge, `VI` vor `VII`). Frei: Ordner, dann
/// Datei, jeweils natürlich (`Foto 2` vor `Foto 10`). Fehlt der Datenordner, ist die Liste leer.
pub fn seitendateien(p: &Projekt) -> Ergebnis<Vec<(String, PathBuf)>> {
    Ok(kandidaten(p)?
        .into_iter()
        .filter(|(rel, _)| ist_seite(p, rel))
        .collect())
}

/// Konfliktkopien von Seiten ([`ist_konflikt`]: Nextcloud, Dropbox, Syncthing, OneDrive).
/// Sie zählen nicht als Seiten; die App kann sie anzeigen. Gleiche Reihenfolge wie
/// `seitendateien`. Ein unlesbarer Ordner ergibt eine leere Liste.
pub fn konfliktkopien(p: &Projekt) -> Vec<String> {
    kandidaten(p)
        .unwrap_or_default()
        .into_iter()
        .map(|(rel, _)| rel)
        .filter(|rel| ist_konflikt_in(p, rel) && seite_ohne_konflikt(p, rel))
        .collect()
}
