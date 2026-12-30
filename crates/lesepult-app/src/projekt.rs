//! Ein geöffnetes Projekt als Tab: Seitenliste, Bestand, Laden im Hintergrund.
//!
//! **Laden:** `ProjektGeoeffnet` bringt die Seitendateien; jede Seite wird einzeln im
//! Hintergrund gelesen (`task::blockierend_ergebnis` → `datei::lesen_mit` mit Frist) und
//! kommt als `SeiteGelesen` zurück, so füllt sich die Liste nach und nach. Höchstens
//! [`LESER_ZAHL`] Seiten sind zugleich unterwegs; jede fertige Seite stößt die nächste an.
//!
//! **Drosselung:** Hängt die Nextcloud, bleibt nach jeder Frist ein Thread hängen
//! (`datei::haengende()`). Ab [`HAENGEND_GRENZE`] hängenden Threads startet der Tab keine
//! Leser mehr; alle noch nicht gelesenen Seiten bekommen den Fehler [`NICHT_GELESEN`] und
//! lassen sich mit „erneut versuchen“ (`ErneutLesen`) später lesen.
//!
//! „Erneut versuchen“ bei weiter hängender Nextcloud überschreibt echte Fehler (etwa eine
//! kaputte Seite) nicht; nur ungelesene und hängende Seiten werden [`NICHT_GELESEN`].
//!
//! **Fehler:** Eine nicht lesbare Seite steht als Kachel mit Warnzeichen in der Liste und
//! in `ladefehler`; alles andere bleibt nutzbar. Konfliktkopien der Nextcloud werden nie
//! als Seiten geladen, nur gemeldet.
//!
//! **Vorschauen** laufen über eine eigene kleine Warteschlange: höchstens
//! [`VORSCHAU_ZAHL`] zugleich (siehe `App::vorschauen_starten`).

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use iced::Task;
use lesepult_kern::datei::{self, Lesefehler, SeitenFehler};
use lesepult_kern::format::stand;
use lesepult_kern::ort::Projekt;
use lesepult_kern::seite::Seite;
use lesepult_kern::uebersicht::{SeiteKurz, seite_fehler, seite_kurz};
use lesepult_kern::unsicher;

use crate::app::{Message, Workspace};
use crate::layout_vorschau::{Erkenner, standard_erkenner};
use crate::pruefen::{OffeneSeite, RAHMEN_MIN, RahmenErgebnis, ohne_ziel_text};
use crate::seiten::SeitenFilter;
use crate::task::blockierend_ergebnis;
use crate::zusaetze::kontext::{Kontext, KontextMut};
use crate::zusaetze::{self, Zusatz, ZusatzNachricht};

/// So viele Seiten liest ein Tab zugleich (Dateidienst mit 4 Arbeitern, siehe Entwurf).
pub const LESER_ZAHL: usize = 4;
/// So viele Vorschaubilder werden zugleich geladen (Warteschlange wie [`LESER_ZAHL`]).
pub const VORSCHAU_ZAHL: usize = 4;
/// Ab so vielen hängenden Lese-Threads (`datei::haengende()`) startet kein Leser mehr.
pub const HAENGEND_GRENZE: usize = 8;
/// Fehler der Seiten, die wegen hängender Nextcloud nicht mehr angefragt wurden.
pub const NICHT_GELESEN: sprache::Wort = sprache::Wort::neu(
    "nicht gelesen – der Speicherort antwortet nicht",
    "not read – the storage location is not responding",
);

/// Wie eine Seitendatei gelesen wird. Standard ist `std::fs::read`; Tests setzen hier
/// einen hängenden oder zählenden Leser ein (weitergereicht an `datei::lesen_mit`).
pub type Leser = Arc<dyn Fn(&Path) -> std::io::Result<Vec<u8>> + Send + Sync>;

/// Der Leser `std::fs::read`.
pub fn standard_leser() -> Leser {
    Arc::new(|p: &Path| std::fs::read(p))
}

/// Liest eine Seite mit Frist über `leser` (blockiert bis zur Frist: nur in
/// `task::blockierend`); zweiter Wert ist ihr `stand`. Der Fehler ist der Text für die
/// Kachel.
pub fn seite_lesen(pfad: &Path, frist: Duration, leser: Leser) -> Result<(Seite, String), String> {
    let bytes = datei::lesen_mit(pfad, frist, move |p| leser(p))
        .map_err(|e| SeitenFehler::from(e).to_string())?;
    let seite = Seite::aus_bytes(&bytes).map_err(|e| SeitenFehler::Format(e).to_string())?;
    Ok((seite, stand(&bytes)))
}

/// Nummer für jeden neuen Tab (Ergebnisse aus dem Hintergrund finden so ihren Tab, auch
/// wenn inzwischen ein anderer aktiv ist oder derselbe Ordner neu geöffnet wurde).
static NAECHSTER_TAB: AtomicU64 = AtomicU64::new(1);

/// Zustand eines Projekt-Tabs.
pub struct ProjektTab {
    /// Nummer des Tabs (für `SeiteGelesen`, `VorschauGeladen`).
    pub id: u64,
    pub projekt: Projekt,
    pub workspace: Workspace,
    /// Die eingeschalteten Zusätze, gebaut beim Öffnen mit [`zusaetze::fuer_projekt`].
    pub zusaetze: Vec<Box<dyn Zusatz>>,
    /// Was das Band vom Diktat zeigt (gesetzt nach jeder Nachricht).
    pub diktat: crate::diktat::Anzeige,
    /// Gelesene Seiten (auch die nicht lesbaren, mit `fehler`) in der Reihenfolge der
    /// Seitendateien.
    pub seiten: Vec<SeiteKurz>,
    /// Gelesene Seiten (Suchbestand); nie Quelle einer zu bearbeitenden Seite.
    pub bestand: BTreeMap<String, Seite>,
    /// Woran zu erkennen ist, was sich auf der Platte geändert hat.
    pub(crate) platte: crate::nachladen::Platte,
    /// Zählt Änderungen am Bestand ([`ProjektTab::bestand_nr`]).
    bestand_nr: u64,
    pub leiste: crate::seitenleiste::Leiste,
    /// Bereich „Aufbereiten“.
    pub aufbereiten: crate::aufbereiten::Aufbereiten,
    /// Nicht lesbare Seiten: (`rel`, Fehler), in der Reihenfolge der Seitendateien.
    pub ladefehler: Vec<(String, String)>,
    /// Konfliktkopien der Nextcloud (`rel`); nie geladen, nur gemeldet.
    pub konfliktkopien: Vec<String>,
    /// Fortschritt des Lesens (fertig, gesamt); `None`, wenn nichts mehr läuft.
    pub laedt: Option<(usize, usize)>,
    pub filter: SeitenFilter,
    pub seiten_suche: String,
    /// Seite der Vorschau-Karte.
    pub gewaehlt: Option<String>,
    /// Die geöffnete Seite; `None`, solange keine offen ist.
    pub offen: Option<OffeneSeite>,
    /// Die Seite, die gerade frisch von der Platte geladen wird (`SeiteGeladen` für eine
    /// andere Seite wird verworfen).
    pub oeffnet: Option<String>,
    /// Anteil des Fotos an der Breite von Foto und Abschrift (Trenner, 0,25–0,75).
    pub foto_anteil: f32,
    /// Breite der rechten Spalte ([`crate::inspektor`]).
    pub rechte_spalte: f32,
    /// Wo Foto, Text und Reiter stehen (gilt für alle Projekte).
    pub anordnung: lesepult_kern::anordnung::Anordnung,
    /// Foto und Text gekoppelt (Task 23).
    pub gekoppelt: bool,
    /// Felder und Zeilen sind im Foto zu sehen, anfassen lassen sich die Zeilen (Task 25a):
    /// Kästen ziehen, anlegen, teilen. Folgt aus [`ProjektTab::felder_zeigen`] und dem aktiven
    /// Werkzeug ([`ProjektTab::felder_abgleichen`]).
    pub lage: bool,
    /// Wie [`ProjektTab::lage`], anfassen lassen sich die Felder (Task 25d).
    pub felder: bool,
    /// Task 25o: Ansicht › „Felder und Zeilen im Foto zeigen“ (Tasten f und l).
    pub felder_zeigen: bool,
    /// Task 25o: Mit der Anzeige fasst man die Zeilen an (Taste l), sonst die Felder (f).
    pub zeilen_anfassen: bool,
    /// Task 25g: Prüfen zeigt die Spiegelseite (sonst die Zeilenliste); je Projekt
    /// gemerkt, Standard an.
    pub spiegel: bool,
    /// Task 25g: „Foto durchscheinen“ zuletzt gewählt (siehe
    /// [`crate::spiegelseite::durchscheinen_an`]).
    pub durchscheinen: bool,
    /// Task 25j: Ansicht › „Unterlage ausblenden“ (je Projekt gemerkt, Standard an).
    pub unterlage_ausblenden: bool,
    /// Task 27: Werkzeug „Inspektor“ in Abschreiben (in Prüfen steht er immer da).
    pub inspektor_an: bool,
    /// Steht in „Eintragen“ das Foto neben dem Text?
    pub eintragen_foto: bool,
    /// Task 27: „Quelltext“ im Reiter Notiz offen (je Projekt gemerkt).
    pub quelltext_offen: bool,
    /// Task 27: „n zu prüfen“ öffnet diese Seite; nach dem Laden die erste Stelle wählen.
    pub stelle_nach_oeffnen: Option<String>,
    /// Task 30: Suche in der Titelzeile (Eingabe, Ersatz, Trefferliste).
    pub suche: crate::suche::Suche,
    /// Task 30: Ein Treffer führte hierher: nach dem Laden dieser Seite (`rel`) die Zeile
    /// mit der Nummer `n` wählen.
    pub zeile_nach_oeffnen: Option<(String, i64)>,
    /// Task 25o: Ein Eintrag der Suche führte hierher: nach dem Laden dieser Seite zeigen.
    pub eintrag_nach_oeffnen: Option<(String, crate::nachschlagen::EintragTreffer)>,
    /// Task 32: Nachschlagewerk (Ebenen, Karte, Schreiber).
    pub nachschlagen: crate::nachschlagen::Nachschlagen,
    pub merkzettel: crate::merkzettel::Merkzettel,
    pub ki_liste: crate::ki_liste::KiListe,
    /// Die Erkennung „Felder und Zeilen aus dem Foto“ (austauschbar für Tests).
    pub erkenner: Erkenner,
    /// Seiten als Karten mit Vorschaubild statt als Kacheln.
    pub karten: bool,
    /// Warum die Vorschau einer Seite fehlt (`rel` → Text).
    pub vorschau_fehler: BTreeMap<String, String>,
    /// Vorschauen, die wegen hängender Nextcloud nicht angefragt wurden. Kein bleibender
    /// Fehler: „erneut versuchen“ räumt auf, und die nächste Anfrage versucht es wieder.
    pub vorschau_gedrosselt: BTreeSet<String>,
    /// Sichtbarer Ausschnitt der Kartenliste (oben, Höhe, Breite), aus `SeitenGescrollt`.
    pub karten_fenster: Option<(f32, f32, f32)>,
    /// Leser der Seitendateien.
    pub leser: Leser,
    /// Frist je Datei (Einstellung „Allgemein“).
    pub frist: Duration,
    /// `rel` → (Stelle in den Seitendateien, Pfad).
    dateien: HashMap<String, (usize, PathBuf)>,
    warteschlange: VecDeque<String>,
    unterwegs: BTreeSet<String>,
    /// Vorschauen, die gerade im Hintergrund geladen werden.
    pub(crate) vorschau_unterwegs: BTreeSet<String>,
    /// Vorschauen, die länger als die Frist brauchen und von selbst noch kommen.
    pub(crate) vorschau_dauert: BTreeSet<String>,
    /// Vorschauen, die auf einen freien Platz warten.
    pub(crate) vorschau_warteschlange: VecDeque<String>,
    /// Seiten, deren letzter Leseversuch die Frist überschritten hat (hängen).
    haengt: BTreeSet<String>,
    /// `gewaehlt` kam von selbst (erste Seite), nicht vom Nutzer.
    auto_gewaehlt: bool,
}

impl std::fmt::Debug for ProjektTab {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProjektTab")
            .field("id", &self.id)
            .field("projekt", &self.projekt.daten)
            .field("workspace", &self.workspace)
            .field("seiten", &self.seiten.len())
            .field("ladefehler", &self.ladefehler)
            .field("konfliktkopien", &self.konfliktkopien)
            .field("laedt", &self.laedt)
            .finish_non_exhaustive()
    }
}

impl ProjektTab {
    /// Neuer Tab im Workspace „Seiten“ ohne Seiten.
    pub fn neu(projekt: Projekt) -> ProjektTab {
        ProjektTab::mit_seiten(
            projekt,
            Vec::new(),
            Vec::new(),
            standard_leser(),
            Duration::from_secs(20),
        )
    }

    /// Neuer Tab im Workspace „Seiten“; alle Seitendateien stehen zum Lesen an
    /// ([`ProjektTab::lesen_starten`]).
    pub fn mit_seiten(
        projekt: Projekt,
        dateien: Vec<(String, PathBuf)>,
        konfliktkopien: Vec<String>,
        leser: Leser,
        frist: Duration,
    ) -> ProjektTab {
        let gesamt = dateien.len();
        let warteschlange = dateien.iter().map(|(r, _)| r.clone()).collect();
        ProjektTab {
            id: NAECHSTER_TAB.fetch_add(1, Ordering::SeqCst),
            workspace: Workspace::Seiten,
            zusaetze: zusaetze::fuer_projekt(&projekt.zusaetze_ein()),
            diktat: Default::default(),
            seiten: Vec::new(),
            bestand: BTreeMap::new(),
            bestand_nr: 0,
            platte: Default::default(),
            leiste: Default::default(),
            aufbereiten: Default::default(),
            ladefehler: Vec::new(),
            konfliktkopien,
            laedt: (gesamt > 0).then_some((0, gesamt)),
            filter: SeitenFilter::Alle,
            seiten_suche: String::new(),
            gewaehlt: None,
            offen: None,
            oeffnet: None,
            foto_anteil: crate::pruefen::FOTO_ANTEIL,
            rechte_spalte: crate::inspektor::BREITE,
            anordnung: Default::default(),
            gekoppelt: true,
            lage: false,
            felder: false,
            felder_zeigen: false,
            zeilen_anfassen: false,
            spiegel: true,
            durchscheinen: false,
            unterlage_ausblenden: true,
            inspektor_an: false,
            eintragen_foto: true,
            quelltext_offen: false,
            stelle_nach_oeffnen: None,
            suche: crate::suche::Suche::default(),
            nachschlagen: Default::default(),
            merkzettel: Default::default(),
            ki_liste: Default::default(),
            zeile_nach_oeffnen: None,
            eintrag_nach_oeffnen: None,
            erkenner: standard_erkenner(),
            karten: false,
            vorschau_fehler: BTreeMap::new(),
            vorschau_gedrosselt: BTreeSet::new(),
            karten_fenster: None,
            leser,
            frist,
            dateien: dateien
                .into_iter()
                .enumerate()
                .map(|(i, (r, p))| (r, (i, p)))
                .collect(),
            warteschlange,
            unterwegs: BTreeSet::new(),
            vorschau_unterwegs: BTreeSet::new(),
            vorschau_dauert: BTreeSet::new(),
            vorschau_warteschlange: VecDeque::new(),
            haengt: BTreeSet::new(),
            auto_gewaehlt: true,
            projekt,
        }
    }

    /// Task 25o: Sind Felder und Zeilen im Foto zu sehen? Ein aktives Werkzeug der Gruppe
    /// „Felder und Zeilen“ blendet sie ein; ohne Werkzeug gilt das Häkchen in „Ansicht“. Läuft
    /// nach jeder Nachricht.
    pub(crate) fn felder_abgleichen(&mut self) {
        let werkzeug = self
            .offen
            .as_ref()
            .is_some_and(crate::felder_werkzeug::werkzeug_aktiv);
        let vorher = self.felder || self.lage;
        self.lage = self.felder_zeigen && self.zeilen_anfassen && !werkzeug;
        self.felder = werkzeug || (self.felder_zeigen && !self.lage);
        if vorher
            && !(self.felder || self.lage)
            && let Some(o) = self.offen.as_mut()
        {
            o.feld_menue = None;
            o.feld_auswahl = None;
        }
    }

    /// Übernimmt andere Namen in `zusaetze`. Wer schon an war, behält seinen Zustand; nur neue
    /// Zusätze starten.
    pub(crate) fn zusaetze_setzen(&mut self, namen: Vec<String>) -> Task<Message> {
        self.projekt.zusaetze = namen;
        let mut alt = std::mem::take(&mut self.zusaetze);
        let neu = zusaetze::fuer_projekt(&self.projekt.zusaetze_ein());
        let mut starten = Vec::new();
        for mut z in neu {
            match alt.iter().position(|a| a.id() == z.id()) {
                Some(i) => self.zusaetze.push(alt.swap_remove(i)),
                None => {
                    let k = Kontext {
                        projekt: &self.projekt,
                        seite: self.offen.as_ref(),
                        workspace: self.workspace,
                    };
                    starten.push(ZusatzNachricht::an_tab(self.id, z.start(&k, self.frist)));
                    self.zusaetze.push(z);
                }
            }
        }
        if !Workspace::gibt_es(self, self.workspace) {
            self.workspace = Workspace::Seiten;
        }
        Task::batch(starten)
    }

    /// Startet die Hintergrundarbeit der eingeschalteten Zusätze (`Zusatz::start`), etwa das
    /// Lesen von `glossar.json`; läuft beim Öffnen des Projekts.
    pub fn zusaetze_starten(&mut self) -> Task<Message> {
        let ProjektTab {
            projekt,
            zusaetze,
            offen,
            workspace,
            frist,
            id,
            ..
        } = self;
        let k = Kontext {
            projekt,
            seite: offen.as_ref(),
            workspace: *workspace,
        };
        let tab = *id;
        Task::batch(
            zusaetze
                .iter_mut()
                .map(|z| ZusatzNachricht::an_tab(tab, z.start(&k, *frist))),
        )
    }

    /// Startet Leser, bis [`LESER_ZAHL`] Seiten unterwegs sind. Hängen schon
    /// [`HAENGEND_GRENZE`] Threads, wird nichts mehr gestartet und der Rest der
    /// Warteschlange als [`NICHT_GELESEN`] gemeldet. Jede Seite kommt als
    /// `SeiteGelesen` zurück.
    pub fn lesen_starten(&mut self) -> Task<Message> {
        let mut tasks = Vec::new();
        while self.unterwegs.len() < LESER_ZAHL {
            let Some((rel, pfad)) = self.naechste() else {
                break;
            };
            self.unterwegs.insert(rel.clone());
            let (leser, frist, tab) = (self.leser.clone(), self.frist, self.id);
            tasks.push(Task::perform(
                blockierend_ergebnis(move || seite_lesen(&pfad, frist, leser)),
                move |ergebnis| Message::SeiteGelesen {
                    tab,
                    rel: rel.clone(),
                    ergebnis,
                },
            ));
        }
        Task::batch(tasks)
    }

    /// Nächste Seite der Warteschlange mit Pfad, oder `None` (leer oder gedrosselt).
    /// Gemeinsam für das Lesen im Hintergrund und `App::projekt_laden_sofort`.
    pub(crate) fn naechste(&mut self) -> Option<(String, PathBuf)> {
        if self.warteschlange.is_empty() {
            return None;
        }
        if datei::haengende() >= HAENGEND_GRENZE {
            self.drosseln();
            return None;
        }
        while let Some(rel) = self.warteschlange.pop_front() {
            if let Some((_, pfad)) = self.dateien.get(&rel) {
                return Some((rel, pfad.clone()));
            }
        }
        None
    }

    /// Meldet alle wartenden Seiten als [`NICHT_GELESEN`], ohne sie anzufragen. Eine
    /// Seite mit echtem Fehler (etwa kaputt) behält ihn; nur ungelesene und hängende Seiten
    /// werden [`NICHT_GELESEN`].
    fn drosseln(&mut self) {
        let rest: Vec<String> = self.warteschlange.drain(..).collect();
        for rel in rest {
            let echt = !self.haengt.contains(&rel)
                && self
                    .ladefehler
                    .iter()
                    .any(|(r, t)| *r == rel && t != NICHT_GELESEN.t());
            if !echt {
                self.fehler_eintragen(&rel, NICHT_GELESEN.t().to_string());
            }
            self.fortschritt();
        }
    }

    /// Text, den eine Seite bekommt, deren Lesen die Frist überschritt.
    fn frist_text(&self, rel: &str) -> Option<String> {
        let (_, pfad) = self.dateien.get(rel)?;
        Some(SeitenFehler::from(Lesefehler::Frist(pfad.clone(), self.frist)).to_string())
    }

    /// Pfad der Seitendatei.
    pub fn pfad(&self, rel: &str) -> Option<PathBuf> {
        self.dateien.get(rel).map(|(_, p)| p.clone())
    }

    /// Alle bekannten Seiten, auch noch nicht gelesene.
    pub(crate) fn dateien(&self) -> impl Iterator<Item = &str> {
        self.dateien.keys().map(String::as_str)
    }

    /// Jede Änderung am Bestand gibt eine neue Nummer.
    pub fn bestand_nr(&self) -> u64 {
        self.bestand_nr
    }

    pub(crate) fn bestand_setzen(&mut self, rel: String, seite: Seite) {
        self.bestand.insert(rel, seite);
        self.bestand_nr += 1;
    }

    /// Zahl der Vorschauen, die gerade geladen werden.
    pub fn vorschauen_unterwegs(&self) -> usize {
        self.vorschau_unterwegs.len()
    }

    /// Zahl der Vorschauen, die auf einen freien Platz warten.
    pub fn vorschauen_wartend(&self) -> usize {
        self.vorschau_warteschlange.len()
    }

    /// Übernimmt das Ergebnis einer gelesenen Seite. Unbekannte Seiten (etwa aus einem
    /// früheren Lauf) werden übergangen.
    pub fn gelesen(&mut self, rel: String, ergebnis: Result<(Seite, String), String>) {
        if !self.dateien.contains_key(&rel) {
            return;
        }
        self.unterwegs.remove(&rel);
        match ergebnis {
            Ok((seite, _stand)) => {
                self.haengt.remove(&rel);
                let kurz = seite_kurz(&rel, &seite);
                self.ladefehler.retain(|(r, _)| *r != rel);
                self.bestand_setzen(rel.clone(), seite);
                self.einsetzen(kurz);
                if self.auto_gewaehlt {
                    self.gewaehlt = self
                        .seiten
                        .iter()
                        .find(|k| self.bestand.contains_key(&k.pfad))
                        .map(|k| k.pfad.clone());
                }
            }
            Err(text) => {
                if self.frist_text(&rel).as_deref() == Some(text.as_str()) {
                    self.haengt.insert(rel.clone());
                } else {
                    self.haengt.remove(&rel);
                }
                self.fehler_eintragen(&rel, text);
            }
        }
        self.fortschritt();
    }

    fn stelle(&self, rel: &str) -> usize {
        self.dateien.get(rel).map_or(usize::MAX, |d| d.0)
    }

    fn fehler_eintragen(&mut self, rel: &str, text: String) {
        self.bestand.remove(rel);
        self.bestand_nr += 1;
        self.einsetzen(seite_fehler(rel, &text));
        match self.ladefehler.iter_mut().find(|(r, _)| r == rel) {
            Some(e) => e.1 = text,
            None => {
                let i = self
                    .ladefehler
                    .partition_point(|(r, _)| self.stelle(r) < self.stelle(rel));
                self.ladefehler.insert(i, (rel.to_string(), text));
            }
        }
    }

    /// Setzt den Eintrag an seine Stelle in `seiten` (oder ersetzt ihn).
    fn einsetzen(&mut self, kurz: SeiteKurz) {
        let ziel = self.stelle(&kurz.pfad);
        match self
            .seiten
            .binary_search_by_key(&ziel, |k| self.stelle(&k.pfad))
        {
            Ok(i) => self.seiten[i] = kurz,
            Err(i) => self.seiten.insert(i, kurz),
        }
    }

    fn fortschritt(&mut self) {
        if let Some((fertig, gesamt)) = &mut self.laedt {
            *fertig += 1;
            if *fertig >= *gesamt && self.warteschlange.is_empty() && self.unterwegs.is_empty() {
                self.laedt = None;
            }
        }
    }

    /// Neue Seitendateien (nach „Neue Fotos einlesen“): Unbekannte werden angestellt, alles
    /// Bekannte bleibt; danach [`ProjektTab::lesen_starten`].
    pub fn dateien_ergaenzen(&mut self, dateien: Vec<(String, PathBuf)>) {
        let neu: Vec<String> = dateien
            .iter()
            .map(|(r, _)| r.clone())
            .filter(|r| !self.dateien.contains_key(r))
            .collect();
        if neu.is_empty() {
            return;
        }
        // Fehlt eine bekannte Seite in der neuen Liste (gelöscht), bleibt sie am Ende stehen.
        let mut alt = std::mem::take(&mut self.dateien);
        for (i, (r, p)) in dateien.into_iter().enumerate() {
            alt.remove(&r);
            self.dateien.insert(r, (i, p));
        }
        let mut rest: Vec<_> = alt.into_iter().collect();
        rest.sort_by_key(|(_, (i, _))| *i);
        for (r, (_, p)) in rest {
            let i = self.dateien.len();
            self.dateien.insert(r, (i, p));
        }
        let mut seiten = std::mem::take(&mut self.seiten);
        seiten.sort_by_key(|k| self.stelle(&k.pfad));
        self.seiten = seiten;
        self.laedt = Some(match self.laedt {
            Some((f, g)) => (f, g + neu.len()),
            None => (0, neu.len()),
        });
        self.warteschlange.extend(neu);
    }

    /// „erneut versuchen“: stellt nur die nicht lesbaren Seiten wieder an (nicht die, die
    /// gerade gelesen werden); danach [`ProjektTab::lesen_starten`].
    pub fn erneut_anstellen(&mut self) {
        let neu: Vec<String> = self
            .ladefehler
            .iter()
            .map(|(r, _)| r.clone())
            .filter(|r| !self.unterwegs.contains(r) && !self.warteschlange.contains(r))
            .collect();
        if neu.is_empty() {
            return;
        }
        self.laedt = Some(match self.laedt {
            Some((f, g)) => (f, g + neu.len()),
            None => (0, neu.len()),
        });
        self.warteschlange.extend(neu);
    }

    /// Doppelklick oder „Prüfen“: Workspace Prüfen, bei einer Seite ohne Text
    /// Abschreiben (ebenso, wenn schon Abschreiben ist). Die Seite selbst lädt die App danach frisch von der Platte (nie aus
    /// dem Bestand, `SeiteGeladen`). `false` bei einer nicht gelesenen Seite.
    pub fn seite_oeffnen(&mut self, rel: &str) -> bool {
        let Some(seite) = self.bestand.get(rel) else {
            return false;
        };
        // Task 26: Wer in Abschreiben ist (Bild↑/↓), bleibt dort, auch über den
        // aufgeschobenen Wechsel nach dem Speichern hinweg.
        self.workspace = if self.workspace == Workspace::Eintragen {
            Workspace::Eintragen
        } else if seite_leer(seite) || self.workspace == Workspace::Abschreiben {
            Workspace::Abschreiben
        } else {
            Workspace::Pruefen
        };
        self.waehlen(rel);
        true
    }

    /// Task 30: Seitendateien, die die Suche nicht durchsucht: nicht lesbar oder noch
    /// nicht gelesen (weder im Suchbestand noch offen).
    pub fn nicht_durchsucht(&self) -> usize {
        let offen = self.offen.as_ref().map(|o| o.rel.as_str());
        self.dateien
            .keys()
            .filter(|r| !self.bestand.contains_key(*r) && Some(r.as_str()) != offen)
            .count()
    }

    /// Wahl des Nutzers für die Vorschau-Karte.
    pub fn waehlen(&mut self, rel: &str) {
        self.gewaehlt = Some(rel.to_string());
        self.auto_gewaehlt = false;
    }

    /// Reicht die Nachricht an den eingeschalteten Zusatz mit derselben Id; ist er nicht
    /// eingeschaltet, geschieht nichts. Lädt gerade eine andere Seite (`oeffnet`), darf
    /// der Zusatz die offene nicht ändern (R40), ebenso nicht, solange über ihre Notfassung
    /// nicht entschieden ist (R45); das zweite Ergebnis sagt, ob er es versucht hat.
    pub fn zusatz_nachricht(&mut self, n: ZusatzNachricht) -> (Task<Message>, bool) {
        let (workspace, tab) = (self.workspace, self.id);
        let ProjektTab {
            projekt,
            zusaetze,
            offen,
            oeffnet,
            ..
        } = self;
        let Some(z) = zusaetze.iter_mut().find(|z| z.id() == n.id()) else {
            return (Task::none(), false);
        };
        let notfassung = offen.as_ref().is_some_and(|o| o.gesperrt());
        let mut k = KontextMut::neu(projekt, offen.as_mut(), workspace);
        if oeffnet.is_some() || notfassung {
            k.sperren();
        }
        let task = ZusatzNachricht::an_tab(tab, z.update(n, &mut k));
        (task, k.abgelehnt())
    }

    /// ⇧+Ziehen im Foto (Regel R5): ein zu kleiner Rahmen ([`RAHMEN_MIN`]) geht an
    /// niemanden; sonst zuerst die Zusätze (`Zusatz::foto_rahmen`; der erste,
    /// der ihn nimmt, bekommt ihn), sonst die gewählte unsichere Stelle, wenn sie falsch
    /// gelesen ist (`unsicher::kasten_setzen` über [`OffeneSeite::aendern`], also mit
    /// `geaendert`). Ohne Ziel die Meldung „Erst eine unsichere Stelle wählen …“.
    pub fn foto_rahmen(&mut self, rahmen: [f64; 4]) -> RahmenErgebnis {
        // Zu kleine Rahmen (ein Klick mit ⇧) gehen an niemanden, auch nicht an einen
        // Zusatz (Task-21-Durchsicht c).
        if rahmen[2] - rahmen[0] <= RAHMEN_MIN || rahmen[3] - rahmen[1] <= RAHMEN_MIN {
            return RahmenErgebnis::ZuKlein;
        }
        self.form_verteilen(rahmen, None, |z, k| z.foto_rahmen(k, rahmen))
    }

    /// ⇧ halten + Nachfahren im Foto: wie [`ProjektTab::foto_rahmen`], die Zusätze bekommen
    /// die Punkte; ohne Zusatz bekommt die gewählte, falsch gelesene Stelle den
    /// umschließenden `kasten` und den ausgedünnten `umriss`
    /// ([`crate::rahmen::umriss_fertig`]). Zu wenige Punkte oder eine zu kleine Form gehen
    /// an niemanden.
    pub fn foto_umriss(&mut self, punkte: &[[f64; 2]]) -> RahmenErgebnis {
        let verh = self
            .offen
            .as_ref()
            .and_then(|o| o.bild.as_ref())
            .filter(|(_, w, _)| *w > 0)
            .map_or(1.0, |(_, w, h)| f64::from(*h) / f64::from(*w));
        let Some((kasten, umriss)) = crate::rahmen::umriss_fertig(punkte, verh) else {
            return RahmenErgebnis::ZuKlein;
        };
        self.form_verteilen(kasten, Some(umriss), |z, k| z.foto_umriss(k, punkte))
    }

    /// Eine Form aus dem Foto an die Auswahl (Regel R5): zuerst die Zusätze (`zusatz`), dann
    /// die gewählte unsichere Stelle (nur falsch gelesen).
    fn form_verteilen(
        &mut self,
        rahmen: [f64; 4],
        umriss: Option<Vec<[f64; 2]>>,
        mut zusatz: impl FnMut(
            &mut Box<dyn crate::zusaetze::Zusatz>,
            &mut KontextMut<'_>,
        ) -> Option<Task<Message>>,
    ) -> RahmenErgebnis {
        let workspace = self.workspace;
        let ProjektTab {
            projekt,
            zusaetze,
            offen,
            ..
        } = self;
        for z in zusaetze.iter_mut() {
            let mut k = KontextMut::neu(projekt, offen.as_mut(), workspace);
            if let Some(task) = zusatz(z, &mut k) {
                return RahmenErgebnis::Zusatz(task);
            }
        }
        let ohne = || {
            RahmenErgebnis::OhneZiel(ohne_ziel_text(
                zusaetze.iter().find_map(|z| z.foto_rahmen_ziel()),
            ))
        };
        let Some(o) = offen.as_mut() else {
            return ohne();
        };
        let gewaehlt = o.auswahl.zip(o.stelle).and_then(|(i, k)| {
            let u = o
                .seite
                .zeile(i)?
                .get("unsicher")?
                .as_array()?
                .get(k)?
                .as_object()?;
            Some((i, k, unsicher::vermerk_von(u).falsch))
        });
        let Some((i, k, falsch)) = gewaehlt else {
            return ohne();
        };
        if !falsch {
            return RahmenErgebnis::NichtFalsch;
        }
        o.aendern_als("Kasten", |s| {
            unsicher::kasten_setzen(s, i, k, rahmen, umriss)
        });
        RahmenErgebnis::Kasten(k)
    }

    /// Name im Tab und im Fenstertitel (`titel` aus `projekt.json`, sonst der Name).
    pub fn anzeigename(&self) -> &str {
        &self.projekt.titel
    }

    /// Braucht die offene Seite Aufmerksamkeit (Speicherfehler, Hängen, Konflikt)? Dann
    /// trägt der Tab ein Warnzeichen.
    pub fn warnung(&self) -> bool {
        self.offen.as_ref().is_some_and(|o| o.speicher.warnung())
    }

    /// Text für „Rückgängig: …“ der offenen Seite; `None` = nichts rückgängig zu machen.
    pub fn rueckgaengig_text(&self) -> Option<&str> {
        if self.workspace.ist_liste() {
            return self.aufbereiten.rueckgaengig_text();
        }
        self.offen.as_ref()?.verlauf.rueckgaengig_text()
    }

    /// Text für „Wiederholen: …“; `None` = nichts zu wiederholen.
    pub fn wiederholen_text(&self) -> Option<&str> {
        if self.workspace.ist_liste() {
            return self.aufbereiten.wiederholen_text();
        }
        self.offen.as_ref()?.verlauf.wiederholen_text()
    }

    /// Nach erfolgreichem Speichern: Übersicht und Suchbestand mit der geschriebenen
    /// Fassung auffrischen (wie pruefen.html:1045-1047).
    pub fn uebersicht_auffrischen(&mut self, rel: &str, seite: &Seite) {
        if !self.dateien.contains_key(rel) {
            return;
        }
        self.ladefehler.retain(|(r, _)| r != rel);
        self.bestand_setzen(rel.to_string(), seite.clone());
        self.einsetzen(seite_kurz(rel, seite));
    }

    /// Schlüssel der Notablage für dieses Projekt: der kanonische `daten`-Pfad (R36).
    pub fn notablage_name(&self) -> String {
        self.projekt.daten.to_string_lossy().into_owned()
    }
}

/// Hat die Seite keinen Text (keine Zeilen oder nur leere)? Dann beginnt man mit
/// Abschreiben statt Prüfen.
pub fn seite_leer(s: &Seite) -> bool {
    (0..s.zeilen_anzahl()).all(|i| {
        s.zeile(i)
            .and_then(|z| z.get("text"))
            .and_then(|t| t.as_str())
            .is_none_or(|t| t.trim().is_empty())
    })
}
