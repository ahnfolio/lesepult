//! Zustand der App, Nachrichten, Tastenkürzel und Verteilung auf die Ansichten.
//!
//! Dateizugriffe laufen nie im Oberflächen-Thread: Öffnen, `ort::python_projekte`,
//! Einstellungen laden und speichern und „Im Ordner zeigen“ sind
//! `Task::perform(task::blockierend(…), …)`; das Ergebnis kommt als eigene Nachricht
//! (`ProjektGeoeffnet`, `PythonProjekteGelesen`, `EinstellungenGeladen`, …) zurück.
//! Seiten liest der Projekt-Tab einzeln im Hintergrund (`SeiteGelesen`, siehe
//! [`crate::projekt`]), Vorschaubilder decodiert `blockierend` (`VorschauGeladen`); eine
//! geöffnete Seite kommt frisch von der Platte (`SeiteGeladen`), ihre Arbeitskopie
//! (`BildGeladen`, fehlt sie: `ArbeitskopieFehlt` → `ArbeitskopieAngelegt`) und der
//! Kontrast (`KontrastGeladen`) ebenso im Hintergrund; `view` liest nie von der Platte.
//! Jedes Ergebnis trägt die Nummer seines Tabs; gehört es zu einem geschlossenen Tab oder
//! einer inzwischen anderen Seite, wird es verworfen. Einzige Ausnahmen sind [`App::mit_einstellungen`],
//! [`App::projekt_laden_sofort`] und [`App::speichern_sofort`] für Tests.
//!
//! Speichern, Notablage, „erst speichern, dann wechseln oder schließen“, Stand und
//! Rückgängig: siehe [`crate::speicherdienst`], [`crate::konflikt`], [`crate::verlauf`].

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use iced::widget::{column, container, mouse_area, space, stack};
use iced::{
    Element, Event, Length, Point, Size, Subscription, Task, Vector, event, keyboard, window,
};
use lesepult_kern::bilder;
use lesepult_kern::datei::{self, FristFehler, mit_frist_ergebnis};
use lesepult_kern::einstellungen::{self, AppEinstellungen, SprachWahl, programmordner_suchen};
use lesepult_kern::fehler::Fehler;
use lesepult_kern::ids;
use lesepult_kern::nachschlagen::{Ebene, Geladen};
use lesepult_kern::notablage::NotablageEintrag;
use lesepult_kern::ort::{self, Projekt};
use lesepult_kern::seite::{Seite, SeitenStand};
use lesepult_kern::speichern::SpeicherFehler;
use lesepult_kern::zeilenmodell::FormatArt;
use lesepult_kern::zusatz::ZusatzId;
use sprache::Sprache;

use crate::abschrift;
use crate::aktualisierung::AktualisierungNachricht;
use crate::anordnung::{AnordnungNachricht, FensterArt};
use crate::aufbereiten::{AufbereitenNachricht, Taste};
use crate::bildspeicher::{Bild, Bildspeicher, Schluessel, VORSCHAU_GROESSE};
use crate::diktat::DiktatNachricht;
use crate::editor::ERST_FERTIG;
use crate::felder_werkzeug::FeldNachricht;
use crate::inspektor::InspektorReiter;
use crate::kopplung::{ListenAusschnitt, Quelle};
use crate::layout_vorschau::VorschauNachricht;
use crate::nachschlagen::NachschlagFeld;
use crate::projekt::{
    HAENGEND_GRENZE, Leser, ProjektTab, VORSCHAU_ZAHL, seite_lesen, standard_leser,
};
use crate::pruefen::{self, LUPE_SCHRITT, NUR_FALSCH, OffeneSeite, RahmenErgebnis};
use crate::seiten::{self, SeitenFilter};
use crate::speicherdienst::{
    Kennung, LaufenderSchreiber, NOTABLAGE_LIEST, NOTFASSUNG_OFFEN, NotablageDienst,
    NotablageSchluessel, Schreiber, TAKT, Uhr, standard_schreiber,
};
use crate::spiegelseite::SpiegelNachricht;
use crate::spiegelseite::bearbeiten::bleibt_offen as spiegel_bleibt_offen;
use crate::task::{Fortgang, blockierend, blockierend_ergebnis, mit_nachzuegler};
use crate::zusaetze::ZusatzNachricht;
use crate::{menueleiste, shell, start};
use gestalt::{pfad, stil};

/// Die Arbeitsbereiche eines Projekts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Workspace {
    Seiten,
    Abschreiben,
    Pruefen,
    /// Abkürzungen auflösen.
    Aufbereiten,
    /// Einträge zu den Zeilen; nur mit dem Zusatz „Einträge“ ([`Workspace::fuer`]).
    Eintragen,
    /// „Fehlende Angaben“: die andere Hälfte von „Eintragen“, im Umschalter kein eigener Punkt.
    Fehlt,
}

impl Workspace {
    /// Die Punkte im Umschalter, in der Reihenfolge der Arbeit.
    pub const ALLE: [Workspace; 5] = [
        Workspace::Seiten,
        Workspace::Abschreiben,
        Workspace::Pruefen,
        Workspace::Aufbereiten,
        Workspace::Eintragen,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Workspace::Seiten => tr!("Seiten", "Pages"),
            Workspace::Abschreiben => tr!("Abschreiben", "Transcribe"),
            Workspace::Pruefen => tr!("Prüfen", "Review"),
            Workspace::Aufbereiten => tr!("Aufbereiten", "Prepare"),
            Workspace::Eintragen | Workspace::Fehlt => tr!("Eintragen", "Add entries"),
        }
    }

    /// Symbol im Umschalter und in den Menüs.
    pub fn pfad(self) -> &'static str {
        match self {
            Workspace::Seiten => pfad::RASTER,
            Workspace::Abschreiben => pfad::STIFT,
            Workspace::Pruefen => pfad::HAKEN,
            Workspace::Aufbereiten => gestalt::symbole::LISTE,
            Workspace::Eintragen | Workspace::Fehlt => gestalt::symbole::EINTRAG_NEU,
        }
    }

    /// Kurze Erklärung (nur als Tooltip).
    pub fn beschreibung(self) -> &'static str {
        match self {
            Workspace::Seiten => tr!("Alle Seiten mit Stand", "All pages with their status"),
            Workspace::Abschreiben => tr!(
                "Foto und Abschrift, Tippen ist der Normalfall",
                "Photo and transcription; just type"
            ),
            Workspace::Pruefen => tr!(
                "Unsichere Stellen der Reihe nach",
                "Unclear passages one after another"
            ),
            Workspace::Aufbereiten => tr!(
                "Abkürzungen auflösen, auch bevor es Einträge gibt",
                "Resolve abbreviations, even before there are entries"
            ),
            Workspace::Eintragen | Workspace::Fehlt => tr!(
                "Personen, Daten und Orte aus der Abschrift in Einträge übernehmen",
                "Turn people, dates and places from the transcription into entries"
            ),
        }
    }

    /// Tastenkürzel („Strg+1“ bzw. „Cmd+1“, aus [`crate::hilfe::KUERZEL`]).
    pub fn kuerzel(self) -> &'static str {
        match self {
            Workspace::Seiten => crate::hilfe::taste(crate::hilfe::SEITEN.t()),
            Workspace::Abschreiben => crate::hilfe::taste(crate::hilfe::ABSCHREIBEN.t()),
            Workspace::Pruefen => crate::hilfe::taste(crate::hilfe::PRUEFEN.t()),
            Workspace::Aufbereiten => crate::hilfe::taste(crate::hilfe::AUFBEREITEN.t()),
            Workspace::Eintragen | Workspace::Fehlt => {
                crate::hilfe::taste(crate::hilfe::EINTRAGEN.t())
            }
        }
    }
}

/// Ein Tab der Anwendungsleiste.
#[derive(Debug)]
pub enum Tab {
    Start,
    Projekt(Box<ProjektTab>),
}

/// Aufgeklappte Menüs im Fenster (unter macOS nur die des Bands und der Fußleiste; die
/// übrigen stehen dort in der Systemleiste).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Menue {
    Workspace,
    Bearbeiten,
    Ansicht,
    Hilfe,
    /// Task 25o: eine Gruppe des Bands, die im schmalen Fenster zusammengeklappt ist.
    Gruppe(crate::band::GruppeArt),
    /// Alle offenen Projekte, wenn die Titelzeile nur den aktiven Tab zeigt.
    Tabs,
    /// „Ansicht: … ▾“ in der Fußleiste.
    AnsichtFuss,
    /// Zoom in der Fußleiste, wenn dort kein Platz für die Knöpfe ist.
    Zoom,
}

/// Eine Meldung unter den Leisten, optional mit einer Aktion („Im Ordner zeigen“,
/// „Erneut versuchen“).
#[derive(Debug, Clone)]
pub struct Meldung {
    pub text: String,
    pub fehler: bool,
    pub aktion: Option<(String, Message)>,
}

/// Modale Dialoge über der Oberfläche.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dialog {
    /// „An die Hausgeschichte übergeben“ für das offene Projekt.
    Uebergabe,
    /// Einstellungen-Fenster (siehe [`crate::einstellungen`]; Zustand in
    /// [`App::einstellungen_fenster`]).
    Einstellungen,
    /// Hilfe › Tastenkürzel (siehe [`crate::hilfe`]).
    Tastenkuerzel,
    /// Konflikt beim Speichern der offenen Seite des Tabs (siehe [`crate::konflikt`]);
    /// `bestaetigen`: die zweite Frage vor „Meine Fassung behalten“.
    Konflikt { tab: u64, bestaetigen: bool },
    /// Vor dem Wechseln oder Schließen ließ sich nicht speichern: „Nicht gespeichert –
    /// trotzdem …?“ mit „Verwerfen und …“ (R41) und dem Fehlertext.
    NichtGespeichert { was: Schliessen, fehler: String },
    /// Beim Start: Notfassungen wiederherstellen oder verwerfen.
    Notablage,
    /// Task 25a: „Zeile n mit Text löschen?“ (`frage`) für die Zeile `zeile` (mit ihrer
    /// `id`, falls sie eine hat) der Seite `rel` im Tab `tab`; `text` ist ihr Text bei der
    /// Frage (hat er sich bis „Löschen“ geändert, wird nichts gelöscht).
    ZeileLoeschen {
        tab: u64,
        rel: String,
        zeile: usize,
        frage: String,
        id: Option<String>,
        text: String,
    },
    /// Task 25d: „Zeilen ins Feld davor übernehmen?“ vor dem Löschen des Feldes `feld`
    /// (mit seiner `id`) der Seite `rel` im Tab `tab`; `ziel` übernimmt die Zeilen, `anzahl`
    /// ist die Zahl der Felder bei der Frage (hat sich etwas geändert, wird nichts gelöscht).
    FeldLoeschen {
        tab: u64,
        rel: String,
        feld: usize,
        ziel: usize,
        id: Option<String>,
        anzahl: usize,
    },
    /// Task 30: „„alt“ in n Zeilen durch „neu“ ersetzen?“ (`frage`) für die Zeilen
    /// `ziele` (`rel`, `n`) aus der Trefferliste des Tabs `tab`.
    Ersetzen {
        tab: u64,
        frage: String,
        alt: String,
        neu: String,
        ziele: Vec<(String, i64)>,
    },
    /// Task 33: Dialog „Exportieren“ (siehe [`crate::export`]).
    Export(Box<crate::export::ExportDialog>),
    /// Sprachmodell für das Diktat laden (siehe [`crate::diktat`]).
    DiktatModell,
    /// Diktat, das nicht auf die Seite kam.
    DiktatRest,
    /// „Eintragsarten“ (siehe [`crate::eintragsarten`]).
    Eintragsarten(Box<crate::eintragsarten::Artenfenster>),
    /// „Alle Merkzettel“ (siehe [`crate::merkzettel`]).
    Merkzettel,
    /// „Von der KI“ (siehe [`crate::ki_liste`]).
    KiListe,
    /// „Neues Projekt“ (siehe [`crate::neu`]).
    NeuesProjekt(Box<crate::neu::NeuDialog>),
    /// Fortschritt der Arbeit in [`App::lauf`].
    Lauf,
    /// Was dabei herauskam.
    Bericht(Box<crate::neu::Bericht>),
    /// „Seite ohne Foto“ (siehe [`crate::ohne_foto`]).
    SeiteOhneFoto(Box<crate::ohne_foto::SeiteDialog>),
    /// „Projekt weitergeben“ (siehe [`crate::weitergabe`]).
    Weitergeben(crate::weitergabe::WeitergebenDialog),
    /// „Projektdatei einlesen“.
    PaketEinlesen(Box<crate::weitergabe::EinlesenDialog>),
    /// Neue Fassung laden und einbauen (siehe [`crate::aktualisierung`]).
    Aktualisierung,
    /// D-C1: Schließen wartet über die Frist auf die Notablage (oder andere
    /// Hintergrundarbeit): „Weiter warten“ oder „Trotzdem schließen“.
    Haengt { was: Schliessen },
}

/// Warum ein Projektordner nicht geöffnet wurde.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OeffnenFehler {
    /// Der Ordner hat innerhalb der Frist nicht geantwortet (Nextcloud hängt).
    Frist,
    /// Den Ordner gibt es nicht (mehr).
    Fehlt,
    /// Kein Projekt (kein Ordner, keine Seiten, kaputte `projekt.json`); Text für die
    /// Meldung.
    Ungueltig(String),
}

/// Ein Absturz der Hintergrundarbeit (`task::blockierend_ergebnis`) ist ein ungültiges
/// Projekt mit dem Absturztext.
impl From<String> for OeffnenFehler {
    fn from(text: String) -> Self {
        OeffnenFehler::Ungueltig(text)
    }
}

/// Ein geprüfter Projektordner: Projekt (mit kanonischem `daten`-Pfad), Seitendateien
/// (`rel`, Pfad), Konfliktkopien.
pub type Geoeffnet = (Projekt, Vec<(String, PathBuf)>, Vec<String>);

#[derive(Debug, Clone)]
pub enum Message {
    /// Neues Projekt, neue Fotos, Fotoordner (siehe [`crate::neu`]).
    Neu(crate::neu::NeuNachricht),
    /// Seite ohne Foto, ihre Quelle, Foto ergänzen (siehe [`crate::ohne_foto`]).
    OhneFoto(crate::ohne_foto::OhneFotoNachricht),
    /// Projekt als eine Datei (siehe [`crate::weitergabe`]).
    Weitergabe(crate::weitergabe::WeitergabeNachricht),
    /// „Beispiel öffnen“ und die Kopie dazu (siehe `beispiel`).
    BeispielOeffnen,
    BeispielBereit(Result<crate::beispiel::Kopie, String>),
    /// Bereich „Aufbereiten“.
    Aufbereiten(AufbereitenNachricht),
    /// Fenster „Eintragsarten“.
    Eintragsarten(crate::eintragsarten::ArtenNachricht),
    Merkzettel(crate::merkzettel::MerkNachricht),
    KiListe(crate::ki_liste::KiNachricht),
    /// Seitenleiste „Seiten“.
    Leiste(crate::seitenleiste::LeisteNachricht),
    TabWaehlen(usize),
    TabSchliessen(usize),
    AktivenTabSchliessen,
    /// Datei-Ansicht über dem aktiven Projekt ein- und ausblenden.
    DateiAnsicht,
    ZurueckZumProjekt,
    MenueUmschalten(Menue),
    /// Auch Esc: schließt ein Menü, sonst einen Dialog, sonst die Datei-Ansicht.
    MenueSchliessen,
    WorkspaceWaehlen(Workspace),
    MeldungSchliessen,
    /// Ordnerwahl des Systems (rfd), Ergebnis als `OeffnenGewaehlt`.
    Oeffnen,
    OeffnenGewaehlt(Option<PathBuf>),
    ZuletztOeffnen(PathBuf),
    /// Eintrag aus „Zuletzt geöffnet“ entfernen (etwa wenn der Ordner fehlt).
    ZuletztEntfernen(PathBuf),
    /// Ergebnis der Prüfung eines Projektordners im Hintergrund.
    ProjektGeoeffnet(PathBuf, Result<Box<Geoeffnet>, OeffnenFehler>),
    /// Projekte aus `einstellungen.json` der Python-App unter „Zuletzt geöffnet“ übernehmen.
    PythonProjekteUebernehmen,
    /// Ergebnis von `ort::python_projekte` (Programmordner und Projekte mit kanonischem
    /// `daten`, `Ok(None)` = keine Python-App gefunden, `Err` = Frist abgelaufen); mit
    /// `uebernehmen` kommen sie unter „Zuletzt geöffnet“.
    PythonProjekteGelesen {
        uebernehmen: bool,
        ergebnis: Result<Option<(PathBuf, Vec<Projekt>)>, String>,
    },
    /// Einstellungen aus der Datei (im Hintergrund gelesen; `Err` = vorhanden, aber
    /// kaputt, Regel R35); `true` beim ersten Start.
    /// Der dritte Wert ist ein Hinweis zum Laden (etwa: die Suche nach der Python-App
    /// hat die Frist überschritten), der sichtbar gemeldet wird.
    EinstellungenGeladen(Result<Box<AppEinstellungen>, String>, bool, Option<String>),
    EinstellungenGespeichert(Result<(), String>),
    // Task 34: Einstellungen-Fenster (siehe [`crate::einstellungen`]).
    /// Datei › Einstellungen … (macOS: Lesepult › Einstellungen …), Strg/Cmd+,.
    EinstellungenZeigen,
    /// „Schließen“, Klick neben das Fenster.
    EinstellungenSchliessen,
    /// Bereich `i` der Liste links wählen.
    EinstellungenBereich(usize),
    /// „Wählen …“ der Python-App: Ordnerwahl des Systems (Ergebnis
    /// `ProgrammordnerGewaehlt`).
    ProgrammordnerWaehlen,
    /// Der gewählte Ordner der Python-App (`None`: abgebrochen).
    ProgrammordnerGewaehlt(Option<PathBuf>),
    /// Eingabe im Feld der Frist (Sekunden); ungültig wird sie sichtbar abgelehnt.
    FristGeaendert(String),
    /// Schriftgröße der Abschrift (13–20).
    SchriftgroesseGeaendert(u16),
    SpracheGewaehlt(SprachWahl),
    /// Standard „Markierungen im Foto“.
    MarkenStandard(bool),
    /// Standard „Foto und Abschrift gekoppelt“.
    KopplungStandard(bool),
    /// Ordner im Finder (macOS) bzw. Explorer (Windows) zeigen.
    ImOrdnerZeigen(PathBuf),
    OrdnerGezeigt(Result<(), String>),
    /// Das Fenster ist offen (dann lässt sich die macOS-Menüleiste einrichten).
    FensterOffen(window::Id),
    /// Das Fenster soll schließen.
    FensterSchliessen(window::Id),
    /// Strg/Cmd+Z: Rückgängig auf der offenen Seite (Knopf in der Anwendungsleiste).
    Rueckgaengig,
    /// Strg/Cmd+⇧+Z, Strg/Cmd+Y.
    Wiederholen,
    /// Strg/Cmd+S, „jetzt versuchen“: gleich speichern (im Konflikt: Konfliktdialog).
    JetztSpeichern,
    /// Alle 250 ms, solange ein Speichern fällig ist (`iced::time::every`).
    Takt(Instant),
    /// Ergebnis eines Speichervorgangs: Tab, Seite, die geschriebene Revision.
    Gespeichert {
        tab: u64,
        rel: String,
        revision: u64,
        ergebnis: Result<String, SpeicherFehler>,
    },
    /// Konfliktdialog: „Neue Fassung laden“ (meine vorher in `_sicherung`).
    KonfliktNeuLaden,
    /// Konfliktdialog: „Meine Fassung behalten“ (zweimal: fragen, dann tun).
    KonfliktMeineBehalten,
    /// Konfliktdialog: „Später“ (Speichern bleibt pausiert).
    KonfliktSpaeter,
    /// Konfliktdialog des Tabs zeigen (Status „Konflikt“, „Zurück“).
    KonfliktZeigen(u64),
    /// „Neue Fassung laden“: meine Fassung gesichert (Pfad), neue Seite und `stand`.
    KonfliktGeladen {
        tab: u64,
        rel: String,
        revision: u64,
        ergebnis: Result<(PathBuf, Seite, String), String>,
    },
    /// „Meine Fassung behalten“: der `stand` der Platte.
    KonfliktStand {
        tab: u64,
        rel: String,
        ergebnis: Result<String, String>,
    },
    /// Notfassungen beim Start gelesen, dazu die unlesbaren Dateien der Notablage.
    NotablageGelesen(Result<(Vec<NotablageEintrag>, Vec<PathBuf>), String>),
    /// Ein Auftrag der Notablage für (Projekt, `rel`) ist fertig.
    NotablageGeschrieben {
        schluessel: (String, String),
        /// R52: Eine Notfassung einer früheren Sitzung wurde unter diesem Namen
        /// beiseitegelegt (wird nachgelesen).
        beiseite: Option<PathBuf>,
        ergebnis: Result<(), String>,
    },
    /// R52: Eine beiseitegelegte Datei der Notablage ist nachgelesen: `Ok(Some)` lesbar,
    /// `Ok(None)` unlesbar, `Err(None)` nicht mehr da, `Err(Some)` Fehler der Platte.
    NotablageNachgelesen {
        pfad: PathBuf,
        ergebnis: Result<Option<NotablageEintrag>, Option<String>>,
    },
    /// Frist des Lesens der Notablage beim Start (Lesung `nr`); `abgelaufen`, wenn das
    /// Lesen nicht rechtzeitig fertig war.
    NotablageFrist {
        nr: u64,
        abgelaufen: bool,
    },
    /// Unlesbare Datei `i` der Notablage verwerfen (löschen).
    NotablageUnlesbarVerwerfen(usize),
    /// Eine unlesbare Datei der Notablage ist gelöscht (oder nicht: dann bleibt sie
    /// gelistet).
    NotablageUnlesbarGeloescht(PathBuf, Result<(), String>),
    /// Notfassung `i` des Angebots wiederherstellen.
    NotablageWiederherstellen(usize),
    /// Notfassung `i` verwerfen (nur der Eintrag, nie die Seite).
    NotablageVerwerfen(usize),
    /// Das Angebot der Notablage wieder zeigen.
    NotablageZeigen,
    /// Stand der offenen Seite setzen.
    StandSetzen(SeitenStand),
    // Task 33: Dialog „Exportieren“ (siehe [`crate::export`]).
    /// Datei › Exportieren …, Strg/Cmd+E: den Dialog zeigen.
    ExportZeigen,
    /// Umfang wählen.
    ExportUmfang(crate::export::ExportUmfang),
    /// Format wählen (Nummer in [`crate::export::formate`]).
    ExportFormat(usize),
    /// Eine Option an oder aus (bei Wahlen wie „Fließend“: gewählt).
    ExportOption(crate::export::ExportOption, bool),
    /// „Exportieren …“: (nach der Rückfrage zu unlesbaren Seiten) Speichern-Dialog des
    /// Systems; das Ergebnis kommt als `ExportZielGewaehlt`.
    ExportZiel,
    /// Das gewählte Ziel (`None`: abgebrochen, nichts wird geschrieben).
    ExportZielGewaehlt(Option<PathBuf>),
    /// Der Export im Hintergrund ist fertig: Zahl der Seiten oder Fehlertext.
    ExportFertig(Result<usize, String>),
    /// „Abbrechen“.
    ExportSchliessen,
    // Nachrichten späterer Tasks; hier noch ohne Wirkung.
    /// Bearbeiten › Suchen, `/`, Strg/Cmd+⇧F: Fokus ins Suchfeld der Titelzeile
    /// (Task 30, siehe [`crate::suche`]).
    SucheFokus,
    /// Ansicht › Markierungen: Zeilenmarkierung, Marken, Spaltenlinien aus/an.
    MarkenUmschalten,
    /// Ansicht › Einpassen, „Anpassen“: Breite 96 %, oben die erste Zeile.
    FotoEinpassen,
    /// „Foto“ in „Eintragen“: an und aus, je Projekt gemerkt.
    EintragenFoto,
    /// Ansicht › Gekoppelt, Werkzeug „Gekoppelt“: Foto und Abschrift folgen einander
    /// (Standard an, je Projekt gemerkt).
    KopplungUmschalten,
    /// Einstellungen › Projekt: Zusatz „Einträge“ ein oder aus.
    EintraegeSchalten(bool),
    /// `projekt.json` ist geschrieben: die Namen in `zusaetze` danach.
    EintraegeGeschaltet {
        tab: u64,
        ergebnis: Result<Vec<String>, String>,
    },
    /// Hilfe › Tastenkürzel (Task 34, siehe [`crate::hilfe`]).
    TastenkuerzelZeigen,
    /// „Schließen“ des Dialogs „Tastenkürzel“.
    TastenkuerzelSchliessen,
    /// Nachricht eines Zusatzes; geht an den eingeschalteten Zusatz des aktiven
    /// Projekts mit derselben Id (siehe [`ZusatzNachricht::id`]).
    Zusatz(ZusatzNachricht),
    /// Eine Seite ist im Hintergrund gelesen (Seite und `stand`, sonst der Fehlertext).
    /// `tab` ist [`ProjektTab::id`]: das Ergebnis gehört zu genau diesem Tab, auch wenn
    /// inzwischen ein anderer aktiv ist.
    SeiteGelesen {
        tab: u64,
        rel: String,
        ergebnis: Result<(Seite, String), String>,
    },
    /// Filter-Chip der Seitenübersicht.
    SeitenFilter(SeitenFilter),
    /// Suchfeld der Seitenübersicht.
    SeitenSuche(String),
    /// Klick auf eine Kachel: Seite in der Vorschau-Karte.
    SeiteWaehlen(String),
    /// Doppelklick oder „Prüfen“: Seite öffnen (Prüfen, bei leerer Seite Abschreiben).
    SeiteOeffnen(String),
    /// „Kacheln“ (`false`) oder „Karten“ mit Vorschaubild (`true`).
    SeitenKarten(bool),
    /// Vorschaubild im Hintergrund geladen: Schlüssel (Pfad + Änderungszeit) und das
    /// Bild; `None` = unverändert, der Eintrag im Bildspeicher gilt weiter.
    VorschauGeladen {
        tab: u64,
        rel: String,
        ergebnis: Result<(Schluessel, Option<Bild>), String>,
    },
    /// „erneut versuchen“: nur die nicht lesbaren Seiten noch einmal lesen.
    ErneutLesen,
    /// „Foto öffnen“: Originalfoto (sonst die Arbeitskopie) im Programm des Systems.
    FotoOeffnen(String),
    FotoGezeigt(Result<(), String>),
    /// Kartenliste gescrollt: sichtbarer Ausschnitt (oben, Höhe, Breite in Punkten);
    /// Karten, die ins Bild kommen, laden ihre Vorschau.
    SeitenGescrollt {
        oben: f32,
        hoehe: f32,
        breite: f32,
    },
    /// Die geöffnete Seite frisch von der Platte gelesen (Seite und `stand`).
    SeiteGeladen {
        tab: u64,
        rel: String,
        ergebnis: Result<(Seite, String), String>,
    },
    /// Arbeitskopie der offenen Seite decodiert: Schlüssel (Pfad + Änderungszeit) und das
    /// Bild; `None` = schon im Bildspeicher.
    BildGeladen {
        tab: u64,
        rel: String,
        /// Task 25n: die `drehung` der Seite, für die geladen wurde (ein Ergebnis für eine
        /// andere Drehung gilt nicht).
        drehung: u16,
        /// R102: Das Foto ist nicht geprüft (Grund), siehe `OffeneSeite::foto_ungeprueft`.
        ungeprueft: Option<String>,
        ergebnis: Result<(Schluessel, Option<Bild>), String>,
    },
    /// Die Arbeitskopie fehlt: Meldung, dann im Hintergrund aus dem Originalfoto anlegen.
    ArbeitskopieFehlt {
        tab: u64,
        rel: String,
    },
    /// Das Foto der Seite braucht länger als die Frist; es kommt noch (`BildGeladen`,
    /// `ArbeitskopieAngelegt`).
    FotoDauert {
        tab: u64,
        rel: String,
    },
    /// Ebenso das Vorschaubild (`VorschauGeladen` folgt).
    VorschauDauert {
        tab: u64,
        rel: String,
    },
    ArbeitskopieAngelegt {
        tab: u64,
        rel: String,
        ergebnis: Result<(), String>,
    },
    /// Zeile der offenen Seite wählen (ohne Stelle); `None` = keine.
    ZeileWaehlen(Option<usize>),
    /// Mausrad oder Lupe: zoomen um den Feldpunkt `um`.
    FotoZoom {
        faktor: f32,
        um: Point,
    },
    /// Foto verschieben (Ziehen, waagerechtes Rad), in Bildschirmpunkten.
    FotoVerschieben(Vector),
    /// Klick ins Foto (Bild-Bruchteile): Zeile (oder Marke der gewählten Zeile) wählen.
    FotoKlick([f64; 2]),
    /// ⇧+Ziehen: Rahmen `[x0, y0, x1, y1]` in Bild-Bruchteilen (Regel R5).
    FotoRahmen([f64; 4]),
    /// ⇧ halten + Nachfahren: Punkte der freien Form in Bild-Bruchteilen (noch nicht
    /// ausgedünnt); geht wie `FotoRahmen` an die aktuelle Auswahl.
    FotoUmriss(Vec<[f64; 2]>),
    /// Eine Meldung (ohne Fehler), etwa von einem Zusatz.
    Melden(String),
    /// Alt+Klick: Spaltenanfang bei `x` setzen, verschieben oder entfernen.
    FotoSpalte(f64),
    /// Größe des Foto-Feldes (vom Canvas; dann kann eingepasst werden).
    FotoFeld(Size),
    /// „Kontrast“ an/aus.
    KontrastUmschalten,
    KontrastGeladen {
        tab: u64,
        rel: String,
        /// Task 25n: wie bei `BildGeladen`.
        drehung: u16,
        ergebnis: Result<iced::widget::image::Handle, String>,
    },
    /// Ansicht › „Unterlage ausblenden“ (Task 25j): an und aus, je Projekt gemerkt.
    UnterlageUmschalten,
    /// Die Seitenfläche der Seite ist berechnet (Bruchteile des Fotos) oder scheiterte.
    FlaecheBerechnet {
        tab: u64,
        rel: String,
        /// Task 25n: wie bei `BildGeladen` (eine vor dem Drehen berechnete Fläche gilt nicht).
        drehung: u16,
        ergebnis: Result<[f64; 4], String>,
    },
    /// „Erneut versuchen“ nach einem Fehler beim Berechnen der Seitenfläche.
    FlaecheErneut(u64),
    /// ↑: Zeile darüber (ohne Wahl die letzte).
    ZeileHoch,
    /// ↓: Zeile darunter (ohne Wahl die erste).
    ZeileRunter,
    /// n, „n zu prüfen“: nächste unsichere Stelle (ohne Kurzschrift), rundum.
    NaechsteStelle,
    /// N: vorige unsichere Stelle.
    VorigeStelle,
    /// Bild↓/Bild↑, ‹/›: nächste (`1`) bzw. vorige (`-1`) Seite im aktuellen Filter der
    /// Seitenübersicht.
    Blaettern(i32),
    /// Die Abschrift-Liste wurde gescrollt (sichtbarer Ausschnitt), vom Nutzer oder als
    /// Echo eines `scroll_to` der App (siehe [`crate::kopplung`]).
    ListeGescrollt(ListenAusschnitt),
    /// Doppelklick auf ein Wort der Liste: Zeile und Index des ersten Zeichens im
    /// Zeilenmodell; die Zeile wird bearbeitet, das Wort ist gewählt.
    WortDoppelklick {
        zeile: usize,
        zeichen: usize,
    },
    /// Enter: gewählte Zeile bearbeiten (ist schon eine offen: „Fertig“).
    ZeileBearbeiten,
    /// Zeile `i` bearbeiten (Doppelklick, Enter): die Zeile wird zum Eingabefeld, die
    /// Knöpfe des Bands wirken darauf (siehe [`crate::editor`]).
    Bearbeiten(usize),
    /// Aktion des Eingabefelds; Änderungen gehen über das Zeilenmodell.
    EditorAktion(iced::widget::text_editor::Action),
    /// Formatknopf (Band, Mini-Leiste, Strg/Cmd+U, Strg/Cmd+F).
    Formatieren(FormatArt),
    /// „Format entfernen“.
    FormatEntfernen,
    /// Kreismarke `(○)` an der Schreibmarke.
    KreismarkeEinfuegen,
    /// „⇥ Spalte“, Tab im Feld.
    TabEinfuegen,
    /// „Fertig“, Enter im Feld: übernehmen.
    EditorFertig,
    /// „Abbrechen“, Esc: verwerfen.
    EditorAbbrechen,
    /// „Quelltext“: Feld ↔ Auszeichnung mit Klammern.
    QuelltextUmschalten,
    /// Eingabe im Quelltextfeld.
    QuelltextGeaendert(String),
    /// g: Stand der Seite geprüft ↔ in Bearbeitung (pruefen.html:2379).
    StandUmschalten,
    /// +/−: zoomen um die Mitte des Foto-Feldes (wie die Lupen-Knöpfe).
    Lupe(f32),
    /// Größe des Fensters (beim Öffnen und bei jeder Änderung).
    FensterGroesse(Size),
    /// Skalierungsfaktor des Fensters (Retina 2).
    Skalierung(f32),
    /// „Erneut versuchen“ beim Foto: nur das Foto der offenen Seite des Tabs (Id) neu
    /// laden (nie die Seite selbst, die ungespeicherte Änderungen haben kann).
    FotoErneutLaden(u64),
    /// Foto, Text und Reiter anordnen, auskoppeln und in der Größe ändern.
    Anordnung(AnordnungNachricht),
    /// Größe, Lage oder Skalierung eines Fensters.
    Fenster(window::Id, FensterArt),
    /// Regel R41: „Verwerfen und schließen“ (bzw. „… wechseln“) im Dialog „Nicht
    /// gespeichert“; tut es wirklich, ohne zu speichern. Die Notablage bleibt.
    VerwerfenUndSchliessen(Schliessen),
    /// D-I3: Ergebnis einer Hintergrundarbeit eines Zusatzes für den Tab `tab`.
    ZusatzVon {
        tab: u64,
        n: ZusatzNachricht,
    },
    /// D-C1: Im Dialog „Die Notablage antwortet nicht“: weiter warten.
    SchliessenWeiterWarten,
    /// D-C1: Im Dialog „Die Notablage antwortet nicht“: ohne zu warten schließen.
    SchliessenTrotzdem(Schliessen),
    /// „Lesepult beenden“ (⌘Q): wie das Schließen des Fensters (erst speichern).
    Beenden,
    // Task 25a: Zeilen und ihre Lage (siehe [`crate::zeilenlage`]).
    /// Bearbeiten › Zeile › „Zeile darüber“.
    ZeileDarueber,
    /// „Zeile darunter“.
    ZeileDarunter,
    /// „Zeile teilen“ (im Feld Cmd/Strg+⇧+Enter: an der Schreibmarke).
    ZeileTeilen,
    /// „Mit nächster zusammenführen“.
    ZeilenZusammenfuehren,
    /// „Nach oben“ (Alt+↑): Lesereihenfolge tauschen, die Lage bleibt. (`ZeileHoch` ist
    /// seit Task 22 die Wahl der Zeile darüber.)
    ZeileNachOben,
    /// „Nach unten“ (Alt+↓).
    ZeileNachUnten,
    /// „Zeile löschen“ (Entf): leer sofort, mit Text nach Rückfrage.
    ZeileLoeschen,
    /// Taste Entf (am Mac auch ⌫): im Werkzeug „Felder“ dessen „Löschen“ (Task 25n), sonst
    /// [`Message::ZeileLoeschen`].
    Entf,
    /// „Löschen“ in der Rückfrage.
    ZeileLoeschenBestaetigt,
    /// Taste l: Felder und Zeilen im Foto zeigen und die Zeilen anfassen; noch einmal: aus.
    LageUmschalten,
    /// Werkzeug „Lage“: Kasten der Zeile gezogen (ein Ereignis beim Loslassen).
    LageGeaendert {
        zeile: usize,
        kasten: [f64; 4],
    },
    /// Werkzeug „Lage“: Alt+Ziehen auf freier Fläche, neuer Kasten.
    LageNeu([f64; 4]),
    /// Werkzeug „Lage“: Cmd/Strg+Klick in einen Kasten bei `x`.
    LageTeilen {
        zeile: usize,
        x: f64,
    },
    /// Task 25d: Erkennung „Felder und Zeilen aus dem Foto“ mit Vorschau (siehe
    /// [`crate::layout_vorschau`]).
    Vorschau(VorschauNachricht),
    /// Task 25d: Werkzeug „Felder“ (siehe [`crate::felder_werkzeug`]).
    Feld(FeldNachricht),
    /// Task 25g: Spiegelseite (siehe [`crate::spiegelseite`]).
    Spiegel(SpiegelNachricht),
    /// Task 26: Workspace Abschreiben (siehe [`crate::abschreiben`]).
    Abschreiben(crate::abschreiben::AbschreibenNachricht),
    /// Diktat (siehe [`crate::diktat`]).
    Diktat(DiktatNachricht),
    /// Automatische Aktualisierung (siehe [`crate::aktualisierung`]).
    Aktualisierung(AktualisierungNachricht),
    /// Takt: Wurde die offene Seite anderswo geändert (siehe [`crate::nachladen`])?
    PlattePruefen,
    /// Takt: Wurden andere Seiten oder Antworten anderswo geändert?
    ProjektPruefen,
    /// Was sich dabei fand; `None`: nichts oder nicht lesbar.
    ProjektGeprueft {
        tab: u64,
        ergebnis: Option<Box<crate::nachladen::Abgleich>>,
    },
    /// Die offene Seite, wie sie auf der Platte steht; `None`: unverändert oder nicht lesbar.
    PlatteGelesen {
        tab: u64,
        rel: String,
        revision: u64,
        ergebnis: Option<Box<(Seite, String)>>,
    },
    /// Task 27: Inspektor (siehe [`crate::inspektor`]).
    Inspektor(crate::inspektor::InspektorNachricht),
    // Task 29: Dialog „Fundstellen“ (siehe [`crate::fundstellen`]); `usize` ist die Reihe.
    /// Lesart `j` der Reihe übernehmen.
    FundLesart(usize, usize),
    /// Eingabe „andere Lesung“ der Reihe.
    FundEigene(usize, String),
    /// Enter im Feld „andere Lesung“.
    FundEigeneUebernehmen(usize),
    /// „unsicher“ (Prüfer unsicher).
    FundUnsicher(usize),
    /// „lassen“.
    FundLassen(usize),
    /// „Alle lassen“.
    FundAlleLassen,
    /// ⤢: Ausschnitt größer/kleiner.
    FundGross(usize),
    /// Ausschnitt der Reihe im Hintergrund geladen.
    FundAusschnitt(usize, Result<iced::widget::image::Handle, String>),
    /// Änderung einer anderen Seite im Hintergrund: (Zahl der Änderungen, `stand`).
    FundErgebnis(usize, Result<(u32, String), String>),
    /// „Schließen“, Klick neben den Dialog.
    FundSchliessen,
    /// 0,7 s nachdem alles erledigt ist: Dialog `nr` schließen.
    FundFertig(u64),
    /// Eine Seite ist im Hintergrund geändert und gespeichert: Suchbestand auffrischen.
    FundSeite {
        tab: u64,
        rel: String,
        seite: Box<Seite>,
    },
    // Task 30: Suche in der Titelzeile (siehe [`crate::suche`]); `usize` ist der
    // Treffer.
    /// Eingabe im Suchfeld.
    Suche(String),
    /// Enter im Suchfeld: Ergebnisse aus Nachschlagewerk und Seiten.
    SucheAbschicken,
    /// Klick auf einen Treffer: Seite und Zeile öffnen.
    TrefferOeffnen(usize),
    /// Task 25o: Klick auf Eintrag `usize` der Ergebnisse „Im Nachschlagewerk“.
    SucheEintrag(usize),
    /// Klick ins leere Suchfeld: zeigen, was zum Wort an der Schreibmarke bekannt ist.
    SucheWort,
    /// Klick auf Eintrag `usize` „Zum Wort“ unter dem leeren Suchfeld.
    SucheWortEintrag(usize),
    /// „alle n Einträge zeigen …“.
    SucheAlleEintraege,
    /// Task 25o: Klick auf eine Seite in den Ergebnissen.
    SucheSeite(usize),
    /// Task 25o: „alle n Treffer zeigen …“: die Trefferliste samt Ersetzen.
    SucheAlle,
    /// Auswahlkästchen eines Treffers.
    TrefferAuswahl(usize, bool),
    /// „alle“ auswählen bzw. abwählen.
    TrefferAlle(bool),
    /// Feld „ersetzen durch“.
    Ersatz(String),
    /// „in ausgewählten Zeilen ersetzen“: erst die Rückfrage.
    ErsetzenAusgewaehlt,
    /// „Ersetzen“ in der Rückfrage: Feld „Fundstellen“ mit den Zeilen.
    ErsetzenBestaetigt,
    /// „Schließen“ der Trefferliste (auch Esc).
    SucheSchliessen,
    // Task 32: Reiter „Nachschlagen“ (siehe [`crate::nachschlagen`]); `u64` ist der Tab,
    // `String` die id eines Eintrags.
    /// Alle Einträge zeigen: Reiter rechts neben dem Text (in Abschreiben den Inspektor
    /// einblenden), bis er geschlossen wird.
    NachschlagenZeigen,
    NachschlagenZu,
    /// Eine Ebene ist im Hintergrund geladen (Einträge, Stände, Fehler je Datei, R29).
    NachschlagenGeladen(u64, Ebene, Result<Geladen, String>),
    /// Der Ordner „Alle Projekte“ ist gesucht (`None`: keiner).
    NachschlagenOrdner(u64, Result<Option<PathBuf>, String>),
    /// „Ordner wählen …“ für alle Projekte (Ordnerwahl des Systems).
    NachschlagenOrdnerWaehlen,
    NachschlagenOrdnerGewaehlt(Option<PathBuf>),
    /// „Neu laden“, „Erneut versuchen“ einer Ebene.
    NachschlagenNeuLaden(Ebene),
    /// Suchfeld.
    NachschlagenSuche(String),
    /// „+ Eintrag“, Strg/Cmd+L.
    NachschlagNeu,
    /// Einen Eintrag zum Bearbeiten öffnen.
    NachschlagOeffnen(String),
    /// Eingabe in ein Feld der Karte.
    NachschlagFeld(String, NachschlagFeld, String),
    /// Ebene der Karte wählen (ein gespeicherter Eintrag zieht um).
    NachschlagEbene(String, Ebene),
    /// „Fertig“, Enter: speichern.
    NachschlagFertig,
    /// „Abbrechen“: die Karte schließen.
    NachschlagAbbrechen,
    /// „Löschen“ (Markierung).
    NachschlagLoeschen(String),
    /// Ein Eintrag ist gespeichert (neuer `stand`) oder nicht.
    NachschlagGespeichert(String, Result<String, SpeicherFehler>),
    /// Klick auf Beleg `usize` eines Eintrags.
    NachschlagBelegOeffnen(String, usize),
    /// Bilddatei eines Eintrags gelesen.
    NachschlagBild {
        tab: u64,
        id: String,
        ergebnis: Result<Vec<u8>, String>,
    },
    /// `schreiber.json` gelesen: roh und `stand`.
    SchreiberGeladen(u64, Result<(serde_json::Value, String), String>),
    /// Reiter „Seite“: diese Seiten dem Schreiber (id) zuordnen.
    SchreiberZuordnen(Vec<String>, String),
    /// Eingabe „Neuer Schreiber …“.
    SchreiberName(String),
    /// Enter dort: Schreiber anlegen und dieser Seite zuordnen.
    SchreiberNeu,
    /// `schreiber.json` geschrieben (die geschriebene Liste und der neue `stand`).
    SchreiberGespeichert(u64, serde_json::Value, Result<String, SpeicherFehler>),
}

/// Was erst nach dem Speichern geschieht (und was „Verwerfen und …“ ohne Speichern tut).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Schliessen {
    /// Das Fenster (die App).
    Fenster,
    /// Den Projekt-Tab mit dieser Id.
    Tab(u64),
    /// Im Tab `tab` die Seite `rel` öffnen (auch dieselbe, auch „Erneut versuchen“).
    Wechseln { tab: u64, rel: String },
}

/// Regel R40: Meldung, wenn eine Änderung abgelehnt wird, weil gerade eine andere Seite
/// geladen wird.
pub const SEITE_LAEDT: sprache::Wort = sprache::Wort::neu(
    "Die nächste Seite wird gerade geladen – die Änderung ist nicht übernommen.",
    "The next page is still loading – the change has not been applied.",
);

/// Regel R40 (Sicherheitsnetz): Text der Meldung, wenn eine geladene Seite verworfen wird,
/// weil die offene inzwischen ungespeicherte Änderungen hat. Mit „erst speichern, dann
/// wechseln“ sollte das nicht mehr vorkommen.
pub const UNGESPEICHERT: sprache::Wort = sprache::Wort::neu(
    "Diese Seite hat ungespeicherte Änderungen.",
    "This page has unsaved changes.",
);

/// Regel R40 für einen Tab, der nicht aktiv ist: Die Ankunft von `neu` wurde verworfen,
/// weil `alt` im Tab `titel` ungespeicherte Änderungen hat. Nennt Tab und beide Seiten,
/// damit klar ist, welcher Tab gemeint ist.
pub fn verworfen_text(titel: &str, alt: &str, neu: &str) -> String {
    trf!(
        "{UNGESPEICHERT} Tab „{titel}“, Seite „{alt}“ – „{neu}“ wurde nicht geöffnet.",
        "{UNGESPEICHERT} Tab “{titel}”, page “{alt}” – “{neu}” was not opened."
    )
}

/// Reihenfolge der Speicheraufträge der Einstellungen: Jeder Auftrag bekommt eine
/// Nummer; geschrieben wird einer zur Zeit, und nur der neueste (ein älterer, der später
/// läuft, wird übersprungen).
#[derive(Debug, Clone, Default)]
struct Speicherfolge {
    zaehler: Arc<AtomicU64>,
    schloss: Arc<Mutex<()>>,
}

pub struct App {
    pub tabs: Vec<Tab>,
    pub aktiv: usize,
    pub einstellungen: AppEinstellungen,
    /// Datei der Einstellungen; `None` = nichts wird gespeichert.
    pub einstellungen_datei: Option<PathBuf>,
    pub meldung: Option<Meldung>,
    pub menue: Option<Menue>,
    /// Datei-Ansicht über einem Projekt-Tab.
    pub datei_offen: bool,
    pub dialog: Option<Dialog>,
    /// Heimordner für die Suche nach der Python-App und der Nextcloud. In Tests der
    /// Ordner der Einstellungsdatei (unter `tempfile`), nie der echte.
    pub heim: Option<PathBuf>,
    /// Sprache des Rechners. In Tests immer Deutsch.
    pub systemsprache: Sprache,
    /// Arbeitsordner (`_bilder`, `_sicherung`) für Projekte, die die Python-App nicht kennt:
    /// `<arbeit_wurzel>/<Ordnername>`.
    pub arbeit_wurzel: PathBuf,
    /// Projekte der Python-App (zuletzt gelesen, `daten` kanonisch); liefern Name, Fotos
    /// und Arbeitsordner.
    pub python: Vec<Projekt>,
    /// Regel R35: Die Einstellungsdatei ist vorhanden, aber kaputt. Dann gelten Vorgaben
    /// im Speicher, für die ganze Sitzung wird nichts gespeichert, und eine bleibende
    /// Meldung mit „Im Ordner zeigen“ steht unter den Leisten.
    pub einstellungen_fehler: Option<String>,
    /// Sind die Einstellungen gelesen? Vorher wird nie gespeichert (sonst überschriebe
    /// ein früher Speicherauftrag eine Datei, die noch gar nicht geprüft ist).
    einstellungen_bereit: bool,
    speicherfolge: Speicherfolge,
    /// Leser der Seitendateien für neue Projekt-Tabs (Tests setzen einen hängenden ein).
    pub leser: Leser,
    /// Vorschaubilder und Arbeitskopien (LRU), für alle Tabs gemeinsam.
    pub bilder: Bildspeicher,
    /// Während [`App::projekt_laden_sofort`]: keine Leser im Hintergrund starten.
    im_vordergrund: bool,
    /// Größe des Fensters (`FensterGroesse`); schätzt den sichtbaren Teil der Kartenliste.
    pub fenster: Option<Size>,
    /// Skalierungsfaktor des Fensters (`Skalierung`), Standard 1.
    pub skalierung: f32,
    /// Die Fenster der App und was gerade gezogen wird.
    pub(crate) lage: crate::anordnung::Lage,
    /// Uhr (in Tests fest gestellt).
    pub uhr: Uhr,
    /// So lange werden Änderungen gesammelt, bevor sie an die Hausgeschichte gehen.
    pub uebergabe_ruhe: Duration,
    /// Wie Seiten geschrieben werden (Tests setzen Sperre und Fehler ein).
    pub schreiber: Schreiber,
    /// Notablage `<Ordner der Einstellungen>/notablage/`; ohne Einstellungsdatei keine.
    pub notablage: Option<NotablageDienst>,
    /// Bekannte Notfassungen: beim Start gelesen, dazu jede nach „Verwerfen und …“ (R45).
    /// Angeboten beim Start und beim Öffnen ihrer Seite.
    pub notablage_angebot: Vec<NotablageEintrag>,
    /// Unlesbare Dateien der Notablage (im Dialog mit „Verwerfen“).
    pub notablage_unlesbar: Vec<PathBuf>,
    /// Was nach dem Speichern geschehen soll (Seite wechseln, Tab, Fenster schließen).
    pub warten: Option<Schliessen>,
    /// Eine Notfassung, die gerade wiederhergestellt wird (bis ihre Seite geladen ist).
    /// Schlüssel (Projekt, `rel`) der Notfassung, die gerade wiederhergestellt wird (bis
    /// ihre Seite geladen ist). Das Angebot bleibt bis zum Anwenden in
    /// `notablage_angebot` (R50).
    pub(crate) wiederherstellen: Option<NotablageSchluessel>,
    /// Welche Notfassung der Seite wiederhergestellt wird (R52: es kann mehrere geben).
    pub(crate) wiederherstellen_kennung: Option<Kennung>,
    /// Frist der Wache des Lesens beim Start in ms; folgt den Einstellungen, sobald sie
    /// geladen sind (Klein b, Runde 4).
    pub(crate) notablage_frist: Arc<AtomicU64>,
    /// R49: Laufende Schreiber, unabhängig von Tab und Seite.
    pub(crate) laufende: Vec<LaufenderSchreiber>,
    /// Automatische Aktualisierung.
    pub aktualisierung: crate::aktualisierung::Zustand,
    /// Dialoge, die warten, bis der offene geschlossen ist (Klein a, Runde 2).
    pub(crate) dialoge_danach: Vec<Dialog>,
    /// R50: Die Notablage wird beim Start gerade gelesen; bis dahin sind Änderungen an
    /// offenen Seiten gesperrt.
    pub(crate) notablage_liest: bool,
    /// Zählt die Lesungen der Notablage (für ihre Frist).
    pub(crate) notablage_lesung: u64,
    /// Fenster oder Tab schließen, sobald die Notablage fertig ist (R46) und keine andere
    /// Hintergrundarbeit mehr aussteht (D-I2, [`App::schliessen_ausstehend`]).
    pub(crate) nach_notablage: Option<Schliessen>,
    /// D-C1: Seit wann ein Schließen wartet (nach der Frist, im Takt geprüft, der Dialog
    /// „Die Notablage antwortet nicht“).
    pub(crate) schliessen_seit: Option<Instant>,
    /// D-I4: Schreiber anderer Seiten (Fundstellen, Zuschnitt), wie [`App::laufende`].
    pub(crate) fremde_schreiber: Vec<crate::speicherdienst::FremderSchreiber>,
    /// Zählt jede Meldung (`melden`): Hat eine Nachricht selbst gemeldet, behält ihre
    /// Meldung das letzte Wort (siehe [`App::aenderungen_nachbearbeiten`]).
    pub(crate) meldung_nr: u64,
    /// Task 29: das Feld „Fundstellen“ (nicht modal, R81; sichtbar im Tab, zu dem es
    /// gehört).
    pub fundstellen: Option<crate::fundstellen::FundstellenDialog>,
    /// Projekt, dessen Bereich „Aufbereiten“ zuletzt zu sehen war.
    pub(crate) aufbereiten_sichtbar: Option<u64>,
    /// Task 29: die letzte Nutzeraktion war im Feld „Fundstellen“ (dann schließt Esc es).
    pub(crate) fund_fokus: bool,
    /// Task 29: die eine laufende Änderung einer anderen Seite aus dem Dialog.
    pub(crate) fund_laeuft: Option<crate::fundstellen::Laufend>,
    /// Task 29: Änderungen anderer Seiten, die auf ihren Lauf warten.
    pub(crate) fund_warteschlange: std::collections::VecDeque<crate::fundstellen::Auftrag>,
    /// Task 29: Zähler der Dialoge.
    pub(crate) fund_nr: u64,
    /// Task 33: ein Export, der auf das Speichern wartet oder läuft.
    pub export: crate::export::ExportLauf,
    /// Task 34: Zustand des Einstellungen-Fensters (Bereich, Eingabe der Frist).
    pub einstellungen_fenster: crate::einstellungen::Fenster,
    /// Diktat: Mikrofon, Sprachmodell, noch nicht eingesetzter Text.
    pub(crate) diktat: crate::diktat::Diktat,
    /// Mehr als ein Besitzer: Ein Blick auf die Platte läuft noch, auch über die Frist hinaus
    /// ([`Message::PlattePruefen`]).
    pub(crate) platte_liest: std::sync::Arc<()>,
    /// Ebenso für den Blick auf das ganze Projekt ([`Message::ProjektPruefen`]).
    pub(crate) projekt_liest: std::sync::Arc<()>,
    /// Einlesen, Packen oder Auspacken im Hintergrund, höchstens eins zugleich.
    pub lauf: Option<crate::neu::Lauf>,
    /// Laufende Nummer für Prüfungen und Läufe: Ergebnisse zu einer anderen gelten nicht.
    pub(crate) lauf_nr: u64,
    /// Neu angelegte Seite (Datenordner, `rel`), die aufgeht, sobald sie gelesen ist.
    pub(crate) oeffnen_sobald: Option<(PathBuf, String)>,
    /// Die letzte Prüfung eines Fotoordners.
    pub(crate) ordner_nr: u64,
}

/// Einstellungsdatei und Arbeitsordner der App auf diesem Rechner.
pub fn ablageorte() -> (Option<PathBuf>, PathBuf) {
    let datei = dirs::config_dir().map(|d| d.join("Lesepult").join("einstellungen.json"));
    let arbeit = dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("Lesepult")
        .join("arbeit");
    (datei, arbeit)
}

impl App {
    /// Start der App: Standard-Einstellungen sofort, die Datei wird im Hintergrund
    /// gelesen (`EinstellungenGeladen`).
    pub fn neu() -> (App, Task<Message>) {
        let (datei, arbeit) = ablageorte();
        let mut app = App::leer(
            AppEinstellungen::default(),
            datei.clone(),
            dirs::home_dir(),
            arbeit,
        );
        app.systemsprache = Sprache::aus_kennung(&sys_locale::get_locale().unwrap_or_default());
        app.sprache_anwenden();
        let heim = app.heim.clone();
        let notablage = app.notablage_lesen();
        let task = match datei {
            Some(datei) => {
                app.einstellungen_bereit = false;
                app.aktualisierung.beim_start = true;
                app.aktualisierung.ort = Some(crate::aktualisierung::einbau::ort);
                Task::perform(
                    blockierend(move || einstellungen_laden(&datei, heim.as_deref())),
                    |ergebnis| match ergebnis {
                        Ok((e, erster, hinweis)) => {
                            Message::EinstellungenGeladen(e.map(Box::new), erster, hinweis)
                        }
                        // Abgestürzt: wie eine kaputte Datei behandeln, nie überschreiben.
                        Err(text) => Message::EinstellungenGeladen(Err(text), false, None),
                    },
                )
            }
            None => Task::none(),
        };
        (app, Task::batch([task, notablage]))
    }

    /// App für Tests: liest die gegebene Einstellungsdatei sofort (die einzige Ausnahme
    /// von „nie im Oberflächen-Thread lesen“) und sucht nichts anderswo. Heimordner und
    /// Arbeitsordner liegen neben der Datei. Eine kaputte Datei setzt
    /// `einstellungen_fehler` (Regel R35).
    pub fn mit_einstellungen(datei: Option<PathBuf>) -> App {
        let (einstellungen, fehler) = match datei.as_deref().map(einstellungen::laden) {
            None => (AppEinstellungen::default(), None),
            Some(Ok(e)) => (e, None),
            Some(Err(e)) => (
                AppEinstellungen::default(),
                Some(kaputt_text(&e.to_string())),
            ),
        };
        let neben = datei
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_path_buf);
        let arbeit = neben
            .clone()
            .unwrap_or_else(std::env::temp_dir)
            .join("arbeit");
        let mut app = App::leer(einstellungen, datei, neben, arbeit);
        app.einstellungen_fehler = fehler;
        app
    }

    fn leer(
        einstellungen: AppEinstellungen,
        einstellungen_datei: Option<PathBuf>,
        heim: Option<PathBuf>,
        arbeit_wurzel: PathBuf,
    ) -> App {
        let notablage = einstellungen_datei
            .as_deref()
            .and_then(Path::parent)
            .map(|o| NotablageDienst::neu(o.join("notablage")));
        App {
            tabs: vec![Tab::Start],
            aktiv: 0,
            einstellungen,
            einstellungen_datei,
            meldung: None,
            menue: None,
            datei_offen: false,
            dialog: None,
            heim,
            systemsprache: Sprache::Deutsch,
            arbeit_wurzel,
            python: Vec::new(),
            einstellungen_fehler: None,
            einstellungen_bereit: true,
            speicherfolge: Speicherfolge::default(),
            leser: standard_leser(),
            bilder: Bildspeicher::default(),
            im_vordergrund: false,
            fenster: None,
            skalierung: 1.0,
            lage: Default::default(),
            uhr: Uhr::default(),
            uebergabe_ruhe: crate::aufbereiten::uebergeben::RUHE,
            schreiber: standard_schreiber(),
            notablage,
            notablage_angebot: Vec::new(),
            notablage_unlesbar: Vec::new(),
            warten: None,
            wiederherstellen: None,
            wiederherstellen_kennung: None,
            notablage_frist: Arc::default(),
            laufende: Vec::new(),
            dialoge_danach: Vec::new(),
            notablage_liest: false,
            notablage_lesung: 0,
            nach_notablage: None,
            schliessen_seit: None,
            fremde_schreiber: Vec::new(),
            meldung_nr: 0,
            fundstellen: None,
            aufbereiten_sichtbar: None,
            fund_fokus: false,
            fund_laeuft: None,
            fund_warteschlange: std::collections::VecDeque::new(),
            fund_nr: 0,
            export: Default::default(),
            einstellungen_fenster: Default::default(),
            diktat: Default::default(),
            aktualisierung: Default::default(),
            platte_liest: Default::default(),
            projekt_liest: Default::default(),
            lauf: None,
            lauf_nr: 0,
            oeffnen_sobald: None,
            ordner_nr: 0,
        }
    }

    /// Fenstertitel: „<Projekt> – Lesepult“ bzw. „Lesepult“.
    pub fn titel(&self) -> String {
        match self.projekt() {
            Some(p) => format!("{} – Lesepult", p.anzeigename()),
            None => "Lesepult".into(),
        }
    }

    pub fn projekt(&self) -> Option<&ProjektTab> {
        match self.tabs.get(self.aktiv) {
            Some(Tab::Projekt(p)) => Some(p),
            _ => None,
        }
    }

    pub fn projekt_mut(&mut self) -> Option<&mut ProjektTab> {
        match self.tabs.get_mut(self.aktiv) {
            Some(Tab::Projekt(p)) => Some(p),
            _ => None,
        }
    }

    /// Ist die Datei-Ansicht zu sehen (Start-Tab oder „Datei“ über einem Projekt)?
    pub fn datei_ansicht_sichtbar(&self) -> bool {
        self.datei_offen || self.projekt().is_none()
    }

    /// Anzeigename eines zuletzt geöffneten Ordners: der Name in der Python-App, sonst
    /// der Ordnername.
    pub fn zuletzt_name<'a>(&'a self, ordner: &'a Path) -> std::borrow::Cow<'a, str> {
        match self.python.iter().find(|p| p.daten == ordner) {
            Some(p) => p.name.as_str().into(),
            None => ordner
                .file_name()
                .map(|n| n.to_string_lossy())
                .unwrap_or_else(|| ordner.to_string_lossy()),
        }
    }

    pub(crate) fn melden(
        &mut self,
        text: impl Into<String>,
        fehler: bool,
        aktion: Option<(&str, Message)>,
    ) {
        self.meldung_nr += 1;
        self.meldung = Some(Meldung {
            text: text.into(),
            fehler,
            aktion: aktion.map(|(t, m)| (t.to_string(), m)),
        });
    }

    pub(crate) fn frist(&self) -> Duration {
        Duration::from_secs(self.einstellungen.frist_s.max(1))
    }

    pub fn update(&mut self, m: Message) -> Task<Message> {
        // Änderungen von außerhalb `update` (Tests) zuerst, damit etwa `Takt` sie sieht.
        let vorher = self.aenderungen_nachbearbeiten(true);
        let nr = self.meldung_nr;
        // Task 26: In Abschreiben folgt das Foto der Zeile der Schreibmarke, wenn eine Taste
        // sie wechselt (nach einem Mausklick steht die Zeile schon dort).
        let stand = self.abschreiben_stand();
        let folgt = matches!(&m, Message::Spiegel(n) if !crate::spiegelseite::bearbeiten::maus(n))
            || matches!(m, Message::Diktat(_));
        let ort = self.werkzeug_ort();
        let task = self.verarbeiten(m);
        let diktat = self.diktat_abgleichen();
        // M1: Ein scharfes Werkzeug im Foto überlebt das Verlassen von Modus, Seite und Tab
        // nicht (sonst löschte ein späterer Klick ins Foto).
        if let Some((tab, rel, _)) = ort.as_ref()
            && ort != self.werkzeug_ort()
            && let Some(o) = self.seite_von(*tab).filter(|o| o.rel == *rel)
        {
            crate::felder_werkzeug::werkzeug_ablegen(o);
        }
        // Task 25o: Felder und Zeilen im Foto folgen Werkzeug und Häkchen.
        for t in &mut self.tabs {
            if let Tab::Projekt(p) = t {
                p.felder_abgleichen();
            }
        }
        // Task 25h: Die Schreibmarke der Spiegelseite folgt der gewählten Zeile.
        self.spiegel_abgleichen();
        // Task 27: der Quelltext im Inspektor folgt der gewählten Zeile.
        self.inspektor_abgleichen();
        // Task 32: Ebenen der Schreiber der offenen Seite, Beiträge der Zusätze.
        let nachschlagen = self.nachschlagen_abgleichen();
        self.ki_liste_abgleichen();
        let merkzettel = self.merkzettel_abgleichen();
        let fenster = self.fenster_abgleichen();
        let folgen = if folgt && stand.is_some() && stand != self.abschreiben_stand() {
            self.ansicht_geaendert(Quelle::Auswahl)
        } else {
            Task::none()
        };
        self.dialog_nachruecken();
        // Jede Änderung dieser Nachricht: Stand, Speicherzeitpunkt, Notablage.
        let nach = self.aenderungen_nachbearbeiten(self.meldung_nr == nr);
        // Task 29: Dialog „Fundstellen“: offene Seite speichern, Ausschnitte laden.
        let fund = self.fund_folgen();
        // D-I4: eine wartende Änderung einer anderen Seite, deren Seite gerade gespeichert
        // wurde, läuft jetzt.
        let fund_weiter = self.fund_weiter_wenn_frei();
        // D-I2: ein wartendes Schließen geht weiter, sobald nichts mehr aussteht.
        let schliessen = self.schliessen_weiter();
        let paket = self.paket_weiter();
        let aufbereiten = self.aufbereiten_abgleichen();
        let task = verbinden([
            vorher,
            paket,
            task,
            diktat,
            folgen,
            nach,
            fund,
            nachschlagen,
            merkzettel,
            fenster,
            fund_weiter,
            schliessen,
            aufbereiten,
        ]);
        let p = self.projekt();
        menueleiste::zustand(
            p.and_then(|p| p.rueckgaengig_text()),
            p.and_then(|p| p.wiederholen_text()),
            p.is_some(),
        );
        task
    }

    /// In „Aufbereiten“ ist keine Seite zu sehen: Ihre Tasten beantworten dort
    /// Fragen oder tun nichts, damit sich keine Seite ungesehen ändert.
    fn in_aufbereiten(&self, m: Message) -> Option<Message> {
        let hier = self.projekt().is_some_and(|p| p.workspace.ist_liste());
        let taste = |t| Some(Message::Aufbereiten(AufbereitenNachricht::Taste(t)));
        match m {
            // Bei offenem Dialog oder in der Datei-Ansicht antwortet keine Taste.
            Message::Aufbereiten(AufbereitenNachricht::Taste(_))
                if !hier || self.dialog.is_some() || self.datei_offen =>
            {
                None
            }
            m if !hier => Some(m),
            Message::ZeileHoch
            | Message::ZeileRunter
            | Message::NaechsteStelle
            | Message::Rueckgaengig
            | Message::Wiederholen
                if self.dialog.is_some() || self.datei_offen =>
            {
                None
            }
            Message::ZeileHoch => taste(Taste::Hoch),
            Message::ZeileRunter => taste(Taste::Runter),
            Message::NaechsteStelle => taste(Taste::Nein),
            Message::VorigeStelle
            | Message::StandUmschalten
            | Message::Entf
            | Message::ZeileBearbeiten
            | Message::ZeileNachOben
            | Message::ZeileNachUnten
            | Message::ZeileDarueber
            | Message::ZeileDarunter
            | Message::ZeileTeilen
            | Message::ZeilenZusammenfuehren
            | Message::ZeileLoeschen
            | Message::Blaettern(_)
            | Message::Lupe(_)
            | Message::FotoEinpassen
            | Message::MarkenUmschalten
            | Message::LageUmschalten
            | Message::Formatieren(_)
            | Message::NachschlagNeu
            | Message::Abschreiben(_)
            | Message::Diktat(DiktatNachricht::Umschalten)
            | Message::Vorschau(VorschauNachricht::Erkennen)
            | Message::Feld(FeldNachricht::Umschalten | FeldNachricht::RahmenModus) => None,
            m => Some(m),
        }
    }

    /// In „Eintragen“ steht die Abschrift fest: Was sie ändern würde, geht nur in „Abschreiben“
    /// und „Prüfen“.
    fn text_steht_fest(&self, m: &Message) -> bool {
        use SpiegelNachricht as S;
        let hier = self
            .projekt()
            .is_some_and(|p| p.workspace == Workspace::Eintragen);
        hier && !self.datei_offen
            && self.dialog.is_none()
            && matches!(
                m,
                Message::Spiegel(
                    S::Tippen(_)
                        | S::Ruecktaste
                        | S::Entf
                        | S::Enter
                        | S::Ausschneiden
                        | S::Einfuegen(_)
                        | S::Format(_)
                        | S::TextTiefer
                        | S::TextHoeher
                        | S::ImQuelltext
                ) | Message::StandUmschalten
                    | Message::Entf
                    | Message::ZeileBearbeiten
                    | Message::WortDoppelklick { .. }
                    | Message::ZeileNachOben
                    | Message::ZeileNachUnten
                    | Message::ZeileDarueber
                    | Message::ZeileDarunter
                    | Message::ZeileTeilen
                    | Message::ZeilenZusammenfuehren
                    | Message::ZeileLoeschen
                    | Message::LageUmschalten
                    | Message::Formatieren(_)
                    | Message::FormatEntfernen
                    | Message::TabEinfuegen
                    | Message::FotoSpalte(_)
                    | Message::Abschreiben(_)
                    | Message::Diktat(DiktatNachricht::Umschalten)
                    | Message::Vorschau(VorschauNachricht::Erkennen)
                    | Message::Feld(FeldNachricht::Umschalten | FeldNachricht::RahmenModus)
            )
    }

    fn verarbeiten(&mut self, m: Message) -> Task<Message> {
        let menue_war_offen = self.menue.is_some();
        // Nur Nutzeraktionen schließen ein offenes Menü, keine Ergebnisse aus dem
        // Hintergrund.
        let hintergrund = matches!(
            m,
            Message::ProjektGeoeffnet(..)
                | Message::PythonProjekteGelesen { .. }
                | Message::EinstellungenGeladen(..)
                | Message::EinstellungenGespeichert(_)
                | Message::OrdnerGezeigt(_)
                | Message::FensterOffen(_)
                | Message::Fenster(..)
                | Message::Anordnung(
                    AnordnungNachricht::FensterMerken | AnordnungNachricht::ZugAussen { .. },
                )
                | Message::SeiteGelesen { .. }
                | Message::VorschauGeladen { .. }
                | Message::FotoGezeigt(_)
                | Message::SeiteGeladen { .. }
                | Message::BildGeladen { .. }
                | Message::ArbeitskopieFehlt { .. }
                | Message::ArbeitskopieAngelegt { .. }
                | Message::FotoDauert { .. }
                | Message::VorschauDauert { .. }
                | Message::KontrastGeladen { .. }
                | Message::FlaecheBerechnet { .. }
                | Message::FotoFeld(_)
                | Message::SeitenGescrollt { .. }
                | Message::ListeGescrollt(_)
                | Message::FensterGroesse(_)
                | Message::Skalierung(_)
                | Message::Takt(_)
                | Message::Gespeichert { .. }
                | Message::KonfliktGeladen { .. }
                | Message::KonfliktStand { .. }
                | Message::NotablageGelesen(_)
                | Message::NotablageGeschrieben { .. }
                | Message::NotablageNachgelesen { .. }
                | Message::NotablageUnlesbarGeloescht(..)
                | Message::NotablageFrist { .. }
                | Message::ZusatzVon { .. }
                | Message::Vorschau(VorschauNachricht::Erkannt { .. })
                | Message::Feld(FeldNachricht::RahmenErkannt { .. })
                | Message::Feld(FeldNachricht::ZuschnittFolgendeFertig { .. })
                | Message::FundAusschnitt(..)
                | Message::FundErgebnis(..)
                | Message::FundFertig(_)
                | Message::FundSeite { .. }
                | Message::NachschlagenGeladen(..)
                | Message::NachschlagenOrdner(..)
                | Message::NachschlagenOrdnerGewaehlt(_)
                | Message::ProgrammordnerGewaehlt(_)
                | Message::NachschlagGespeichert(..)
                | Message::NachschlagBild { .. }
                | Message::SchreiberGeladen(..)
                | Message::SchreiberGespeichert(..)
                | Message::ExportFertig(_)
                | Message::PlattePruefen
                | Message::ProjektPruefen
                | Message::ProjektGeprueft { .. }
                | Message::PlatteGelesen { .. }
                | Message::Diktat(
                    DiktatNachricht::Befehle(..)
                        | DiktatNachricht::Dienst(..)
                        | DiktatNachricht::Fortschritt(_)
                        | DiktatNachricht::Geladen(_)
                )
                // E-M2: die Tipp-Pause der Spiegelseite ist keine Nutzeraktion (sonst
                // schlössen Menüs alle 250 ms).
                // Task 25o: ebenso die gemeldete Größe und das Überfahren.
                | Message::Spiegel(
                    SpiegelNachricht::Pause(_)
                        | SpiegelNachricht::Feld(_)
                        | SpiegelNachricht::Hover(_)
                )
        ) || match &m {
            Message::Neu(n) => n.hintergrund(),
            Message::OhneFoto(n) => n.hintergrund(),
            Message::Aktualisierung(n) => n.hintergrund(),
            Message::Weitergabe(n) => n.hintergrund(),
            Message::BeispielBereit(_) => true,
            Message::Aufbereiten(n) => n.hintergrund(),
            Message::Eintragsarten(n) => n.hintergrund(),
            Message::Merkzettel(n) => n.hintergrund(),
            _ => false,
        };
        if !hintergrund && !matches!(m, Message::MenueUmschalten(_)) {
            self.menue = None;
        }
        // Task 29 (R81): Esc schließt das Feld „Fundstellen“ nur, wenn die letzte Aktion dort
        // war.
        let fund_fokus = self.fund_fokus;
        if !hintergrund {
            self.fund_fokus = crate::fundstellen::im_feld(&m);
        }
        // Task 25h: Jede andere Aktion (Zeilen, Felder, Stand, Rückgängig, Speichern,
        // Zusätze …) übernimmt vorher die offene Zeile der Spiegelseite. Geht das nicht,
        // bleibt der Text im Modell (Meldung); die Aktion selbst prüft die Sperre.
        if !hintergrund && !spiegel_bleibt_offen(&m) {
            self.spiegel_uebernehmen();
        }
        // Task 25o: Schrift und Lesung sind andere Werkzeuge: Rahmen ziehen, Nachzeichnen und
        // Löschen enden (ein Zuschnitt in Arbeit und das Drehen haben eigene Knöpfe).
        if matches!(
            m,
            Message::Formatieren(_)
                | Message::FormatEntfernen
                | Message::TabEinfuegen
                | Message::Abschreiben(_)
        ) && let Some(o) = self.offen_mut()
        {
            o.rahmen_modus = false;
            o.nachzeichnen = false;
            o.loeschen_modus = false;
        }
        let Some(m) = self.in_aufbereiten(m) else {
            return Task::none();
        };
        if self.text_steht_fest(&m) {
            self.melden(TEXT_STEHT_FEST.t(), false, None);
            return Task::none();
        }
        match m {
            Message::TabWaehlen(i) => {
                if i < self.tabs.len() {
                    self.aktiv = i;
                    self.datei_offen = false;
                }
            }
            Message::TabSchliessen(i) => return self.tab_schliessen_nach_speichern(i),
            Message::AktivenTabSchliessen => {
                return self.tab_schliessen_nach_speichern(self.aktiv);
            }
            Message::VerwerfenUndSchliessen(was) => return self.verwerfen_und(was),
            Message::ZusatzVon { tab, n } => {
                // D-I3/F-I1: nur der Tab, der es angefordert hat; keine Nutzeraktion.
                let Some(t) = self.tab_mit_id(tab) else {
                    return Task::none();
                };
                let (task, _) = t.zusatz_nachricht(n);
                t.nachschlagen.veraltet();
                return task;
            }
            Message::SchliessenWeiterWarten => return self.schliessen_weiter_warten(),
            Message::SchliessenTrotzdem(was) => return self.schliessen_trotzdem(was),
            Message::DateiAnsicht => {
                if self.projekt().is_some() {
                    self.datei_offen = !self.datei_offen;
                }
            }
            Message::ZurueckZumProjekt => self.datei_offen = false,
            Message::MenueUmschalten(menue) => {
                self.menue = (self.menue != Some(menue)).then_some(menue);
            }
            Message::MenueSchliessen => {
                if menue_war_offen {
                    // nur das Menü
                } else if self.lage.menue_zu() {
                    // Menü am Namen eines Bereichs
                } else if fund_fokus && self.fundstellen.is_some() {
                    self.fund_schliessen();
                } else if self.dialog == Some(Dialog::Lauf) {
                    self.lauf_esc();
                } else if self.dialog.is_some() {
                    self.dialog = None;
                } else if self.suche_esc() {
                    // Trefferliste der Suche (Task 30)
                } else if self.datei_offen {
                    self.datei_offen = false;
                } else if self.felder_esc() {
                    // Kontextmenü eines Feldes bzw. Vorschau der Erkennung (Task 25d)
                } else if self.spiegel_esc() {
                    // Kontextmenü, Lesarten bzw. Schreibmarke der Spiegelseite (Task 25h)
                } else if self.editor().is_some() {
                    // Esc im Feld ohne Fokus: verwerfen wie im Feld
                    return self.editor_nachricht(Message::EditorAbbrechen);
                } else if let Some(o) = self.navigierbar() {
                    // sonst die Wahl der Zeile aufheben (`waehle(null)`, pruefen.html:2366)
                    o.zeile_waehlen(None);
                }
            }
            Message::WorkspaceWaehlen(ws) => {
                // Nach „Seiten“ erst die Zeile im Feld übernehmen; geht das nicht, bleibt
                // der Workspace (Meldung steht).
                if self.projekt().is_some_and(|p| !Workspace::gibt_es(p, ws)) {
                    return Task::none();
                }
                if !ws.mit_seite() && !self.editor_uebernehmen() {
                    return Task::none();
                }
                if ws.mit_seite() && !self.modus_wechsel(ws) {
                    return Task::none();
                }
                self.datei_offen = false;
                if let Some(p) = self.projekt_mut() {
                    p.workspace = ws;
                    let tab = p.id;
                    if ws.ist_liste() {
                        p.aufbereiten.zeigen(ws);
                        return self.aufbereiten_oeffnen(tab);
                    }
                    if ws == Workspace::Eintragen
                        && let Some(o) = p.offen.as_mut()
                    {
                        o.inspektor = InspektorReiter::Zusatz(ZusatzId::Eintraege);
                    }
                    // Task 26: Abschreiben hat die Schreibmarke immer.
                    return self.abschreiben_start(tab);
                }
            }
            Message::MeldungSchliessen => self.meldung = None,
            Message::Diktat(n) => return self.diktat_nachricht(n),
            Message::Aktualisierung(n) => return self.aktualisierung_nachricht(n),
            Message::Eintragsarten(n) => return self.arten_nachricht(n),
            Message::Merkzettel(n) => return self.merkzettel_nachricht(n),
            Message::KiListe(n) => return self.ki_liste_nachricht(n),
            Message::Neu(n) => return self.neu_nachricht(n),
            Message::OhneFoto(n) => return self.ohne_foto_nachricht(n),
            Message::Weitergabe(n) => return self.weitergabe_nachricht(n),
            Message::BeispielOeffnen => return self.beispiel_oeffnen(),
            Message::BeispielBereit(k) => return self.beispiel_bereit(k),
            Message::Aufbereiten(n) => return self.aufbereiten_nachricht(n),
            Message::Leiste(n) => return self.leiste_nachricht(n),
            Message::PlattePruefen => return self.platte_pruefen(),
            Message::ProjektPruefen => return self.projekt_pruefen(),
            Message::ProjektGeprueft { tab, ergebnis } => {
                return self.projekt_geprueft(tab, ergebnis);
            }
            Message::PlatteGelesen {
                tab,
                rel,
                revision,
                ergebnis,
            } => return self.platte_gelesen(tab, rel, revision, ergebnis),
            m @ (Message::FundLesart(..)
            | Message::FundEigene(..)
            | Message::FundEigeneUebernehmen(_)
            | Message::FundUnsicher(_)
            | Message::FundLassen(_)
            | Message::FundAlleLassen
            | Message::FundGross(_)
            | Message::FundAusschnitt(..)
            | Message::FundErgebnis(..)
            | Message::FundSchliessen
            | Message::FundFertig(_)
            | Message::FundSeite { .. }) => {
                // Task 33: Ein Export wartet auch auf die Änderungen anderer Seiten.
                let t = self.fund_nachricht(m);
                return Task::batch([t, self.export_weiter()]);
            }
            m @ (Message::SucheFokus
            | Message::Suche(_)
            | Message::SucheAbschicken
            | Message::TrefferOeffnen(_)
            | Message::SucheEintrag(_)
            | Message::SucheWort
            | Message::SucheWortEintrag(_)
            | Message::SucheAlleEintraege
            | Message::SucheSeite(_)
            | Message::SucheAlle
            | Message::TrefferAuswahl(..)
            | Message::TrefferAlle(_)
            | Message::Ersatz(_)
            | Message::ErsetzenAusgewaehlt
            | Message::ErsetzenBestaetigt
            | Message::SucheSchliessen) => return self.suche_nachricht(m),
            Message::Oeffnen => return self.ordner_waehlen(),
            Message::OeffnenGewaehlt(None) => {}
            Message::OeffnenGewaehlt(Some(ordner)) | Message::ZuletztOeffnen(ordner) => {
                return self.oeffnen(ordner);
            }
            Message::ZuletztEntfernen(ordner) => {
                self.einstellungen.zuletzt.retain(|p| *p != ordner);
                self.einstellungen.fotos.remove(&*ordner.to_string_lossy());
                self.meldung = None;
                return self.einstellungen_speichern();
            }
            Message::ProjektGeoeffnet(ordner, ergebnis) => {
                return self.geoeffnet(ordner, ergebnis);
            }
            Message::PythonProjekteUebernehmen => return self.python_lesen(true),
            Message::PythonProjekteGelesen {
                uebernehmen,
                ergebnis,
            } => return self.python_gelesen(uebernehmen, ergebnis),
            Message::EinstellungenGeladen(Ok(e), erster_start, hinweis) => {
                let task = self.einstellungen_geladen(*e, erster_start);
                self.sprache_anwenden();
                if let Some(text) = hinweis {
                    self.melden(
                        text,
                        true,
                        Some((
                            tr!("Einstellungen", "Settings"),
                            Message::EinstellungenZeigen,
                        )),
                    );
                }
                return task;
            }
            Message::EinstellungenGeladen(Err(e), _, _) => {
                // Vorgaben bleiben im Speicher, gespeichert wird nie (R35).
                self.einstellungen_fehler = Some(kaputt_text(&e));
                self.einstellungen_bereit = true;
            }
            Message::EinstellungenGespeichert(Ok(())) => {}
            Message::EinstellungenGespeichert(Err(e)) => {
                self.melden(
                    trf!(
                        "Einstellungen nicht gespeichert: {e}",
                        "Settings not saved: {e}"
                    ),
                    true,
                    None,
                );
            }
            m @ (Message::EinstellungenZeigen
            | Message::EinstellungenSchliessen
            | Message::EinstellungenBereich(_)
            | Message::ProgrammordnerWaehlen
            | Message::ProgrammordnerGewaehlt(_)
            | Message::FristGeaendert(_)
            | Message::SchriftgroesseGeaendert(_)
            | Message::SpracheGewaehlt(_)
            | Message::MarkenStandard(_)
            | Message::KopplungStandard(_)
            | Message::EintraegeSchalten(_)
            | Message::EintraegeGeschaltet { .. }
            | Message::TastenkuerzelZeigen
            | Message::TastenkuerzelSchliessen) => return self.einstellungen_nachricht(m),
            Message::ImOrdnerZeigen(ordner) => {
                return Task::perform(
                    blockierend_ergebnis(move || ordner_zeigen(&ordner)),
                    Message::OrdnerGezeigt,
                );
            }
            Message::OrdnerGezeigt(Ok(())) => {}
            Message::OrdnerGezeigt(Err(e)) => {
                self.melden(
                    trf!("Ordner nicht geöffnet: {e}", "Folder not opened: {e}"),
                    true,
                    None,
                );
            }
            Message::FensterOffen(id) => {
                menueleiste::einrichten();
                return self.fenster_offen(id);
            }
            Message::Fenster(id, art) => return self.fenster_ereignis(id, art),
            Message::Anordnung(n) => return self.anordnung_nachricht(n),
            Message::FensterSchliessen(id) if !self.ist_hauptfenster(id) => {
                return self.eigenes_schliessen(id);
            }
            // Erst speichern und auf das Ergebnis warten (R38 neu).
            Message::FensterSchliessen(_) | Message::Beenden => {
                self.einbau_absagen();
                return self.nach_speichern(Schliessen::Fenster);
            }
            // Die Seite ändert sich erst mit „Fertig“; vorher kein Rückgängig, das die Zeile
            // unter dem Feld ändern könnte.
            Message::Rueckgaengig | Message::Wiederholen if self.editor().is_some() => {
                self.melden(ERST_FERTIG.t(), false, None);
            }
            m @ (Message::Rueckgaengig | Message::Wiederholen)
                if self.projekt().is_some_and(|p| p.workspace.ist_liste()) =>
            {
                self.aufbereiten_verlauf(matches!(m, Message::Rueckgaengig));
            }
            Message::Rueckgaengig => return self.verlauf_mit_foto(true),
            Message::Wiederholen => return self.verlauf_mit_foto(false),
            // Task 25n: Entf im Werkzeug „Felder“ löscht das gewählte Feld bzw. die gewählte
            // Zeile im Foto (mit Text: „ohne Lage“), sonst die gewählte Zeile wie bisher.
            Message::Entf => {
                return if self.projekt().is_some_and(|t| t.felder) {
                    self.feld_nachricht(FeldNachricht::Entfernen)
                } else {
                    self.zeilen_nachricht(Message::ZeileLoeschen)
                };
            }
            Message::JetztSpeichern => return self.jetzt_speichern(),
            // Task 33: Ein Export, der auf das Speichern wartet, geht danach weiter.
            Message::Takt(jetzt) => {
                let t = self.takt(jetzt);
                return Task::batch([t, self.export_weiter()]);
            }
            Message::Gespeichert {
                tab,
                rel,
                revision,
                ergebnis,
            } => {
                let t = self.gespeichert(tab, rel, revision, ergebnis);
                return Task::batch([t, self.export_weiter()]);
            }
            Message::KonfliktNeuLaden => return self.konflikt_neu_laden(),
            Message::KonfliktMeineBehalten => return self.konflikt_meine_behalten(),
            Message::KonfliktSpaeter => {
                if matches!(self.dialog, Some(Dialog::Konflikt { .. })) {
                    self.dialog = None;
                }
            }
            Message::KonfliktZeigen(tab) => self.konflikt_zeigen(tab),
            Message::KonfliktGeladen {
                tab,
                rel,
                revision,
                ergebnis,
            } => return self.konflikt_geladen(tab, rel, revision, ergebnis),
            Message::KonfliktStand { tab, rel, ergebnis } => {
                return self.konflikt_stand(tab, rel, ergebnis);
            }
            Message::NotablageGelesen(ergebnis) => self.notablage_gelesen(ergebnis),
            Message::NotablageGeschrieben {
                schluessel,
                beiseite,
                ergebnis,
            } => return self.notablage_geschrieben(schluessel, beiseite, ergebnis),
            Message::NotablageNachgelesen { pfad, ergebnis } => {
                self.notablage_nachgelesen(pfad, ergebnis);
            }
            Message::NotablageFrist { nr, abgelaufen } => self.notablage_frist(nr, abgelaufen),
            Message::NotablageUnlesbarVerwerfen(i) => return self.notablage_unlesbar_verwerfen(i),
            Message::NotablageUnlesbarGeloescht(_, Ok(())) => {}
            Message::NotablageUnlesbarGeloescht(pfad, Err(e)) => {
                // Klein a (Runde 5): nicht gelöscht, also bleibt sie gelistet.
                if !self.notablage_unlesbar.contains(&pfad) {
                    self.notablage_unlesbar.push(pfad);
                }
                self.melden(
                    trf!(
                        "Notfassung nicht gelöscht: {e}",
                        "Emergency copy not deleted: {e}"
                    ),
                    true,
                    None,
                );
            }
            Message::NotablageWiederherstellen(i) => return self.notablage_wiederherstellen(i),
            Message::NotablageVerwerfen(i) => return self.notablage_verwerfen(i),
            Message::NotablageZeigen => {
                if !self.notablage_angebot.is_empty() {
                    self.dialog = Some(Dialog::Notablage);
                }
            }
            Message::StandSetzen(st) => self.stand_setzen(Some(st)),
            m @ (Message::ExportZeigen
            | Message::ExportUmfang(_)
            | Message::ExportFormat(_)
            | Message::ExportOption(..)
            | Message::ExportZiel
            | Message::ExportZielGewaehlt(_)
            | Message::ExportFertig(_)
            | Message::ExportSchliessen) => return self.export_nachricht(m),
            m @ (Message::NachschlagenZeigen
            | Message::NachschlagenZu
            | Message::NachschlagenGeladen(..)
            | Message::NachschlagenOrdner(..)
            | Message::NachschlagenOrdnerWaehlen
            | Message::NachschlagenOrdnerGewaehlt(_)
            | Message::NachschlagenNeuLaden(_)
            | Message::NachschlagenSuche(_)
            | Message::NachschlagNeu
            | Message::NachschlagOeffnen(_)
            | Message::NachschlagFeld(..)
            | Message::NachschlagEbene(..)
            | Message::NachschlagFertig
            | Message::NachschlagAbbrechen
            | Message::NachschlagLoeschen(_)
            | Message::NachschlagGespeichert(..)
            | Message::NachschlagBelegOeffnen(..)
            | Message::NachschlagBild { .. }
            | Message::SchreiberGeladen(..)
            | Message::SchreiberZuordnen(..)
            | Message::SchreiberName(_)
            | Message::SchreiberNeu
            | Message::SchreiberGespeichert(..)) => return self.nachschlagen_verarbeiten(m),
            Message::MarkenUmschalten => {
                if let Some(o) = self.offen_mut() {
                    o.marken = !o.marken;
                    let text = if o.marken {
                        tr!("Markierungen eingeblendet", "Markers shown")
                    } else {
                        tr!(
                            "Markierungen ausgeblendet (Ansicht › Markierungen zeigt sie wieder)",
                            "Markers hidden (View › Markers shows them again)"
                        )
                    };
                    self.melden(text, false, None);
                }
            }
            Message::FotoEinpassen => {
                if let Some(o) = self.offen_mut() {
                    o.einpassen();
                    return self.ansicht_geaendert(Quelle::Foto);
                }
            }
            Message::KopplungUmschalten => return self.kopplung_umschalten(),
            Message::Zusatz(n) => {
                // Änderungen aus dem Inspektor wie überall dort: erst die offene Zeile
                // übernehmen (commit-first); eine Wahl ist ein eigener Rückgängig-Schritt.
                let wahl = n.eigener_schritt();
                let aendert = n.aendert_seite() && self.navigierbar().is_some();
                if n.uebernimmt()
                    && let Some(o) = self.navigierbar()
                {
                    o.spiegel.menue = None;
                    o.inspektor = crate::inspektor::InspektorReiter::Zusatz(n.id());
                }
                if aendert {
                    if self.inspektor_bereit().is_none() {
                        return Task::none();
                    }
                    if wahl && let Some(o) = self.navigierbar() {
                        o.schritt_abschliessen();
                    }
                }
                let Some(tab) = self.projekt_mut() else {
                    return Task::none();
                };
                let laedt = tab.oeffnet.is_some();
                let (task, abgelehnt) = tab.zusatz_nachricht(n);
                // Task 32: die Beiträge der Zusätze zum Nachschlagen neu rechnen.
                tab.nachschlagen.veraltet();
                if aendert
                    && wahl
                    && let Some(o) = self.navigierbar()
                {
                    o.schritt_abschliessen();
                }
                if abgelehnt && laedt {
                    self.melden(SEITE_LAEDT.t(), false, None);
                } else if abgelehnt {
                    self.notfassung_melden();
                }
                return task;
            }
            Message::SeiteGelesen { tab, rel, ergebnis } => {
                return self.seite_gelesen(tab, rel, ergebnis);
            }
            Message::SeitenFilter(f) => {
                let Some(t) = self.projekt_mut() else {
                    return Task::none();
                };
                t.filter = f;
                let id = t.id;
                return self.karten_vorschauen(id);
            }
            Message::SeitenSuche(q) => {
                let Some(t) = self.projekt_mut() else {
                    return Task::none();
                };
                t.seiten_suche = q;
                let id = t.id;
                return self.karten_vorschauen(id);
            }
            Message::SeitenKarten(an) => {
                let Some(t) = self.projekt_mut() else {
                    return Task::none();
                };
                t.karten = an;
                let id = t.id;
                return self.karten_vorschauen(id);
            }
            Message::SeiteWaehlen(rel) => {
                let Some(t) = self.projekt_mut() else {
                    return Task::none();
                };
                t.waehlen(&rel);
                let id = t.id;
                self.bilder.vorschau_auffrischen(id, &rel);
                return self.vorschau_vorn(id, rel);
            }
            Message::SeiteOeffnen(rel) => {
                // Erst speichern, dann wechseln (auch dieselbe Seite, „Erneut versuchen“).
                if let Some(t) = self.projekt() {
                    let tab = t.id;
                    return self.nach_speichern(Schliessen::Wechseln { tab, rel });
                }
            }
            Message::SeitenGescrollt {
                oben,
                hoehe,
                breite,
            } => {
                let Some(t) = self.projekt_mut() else {
                    return Task::none();
                };
                t.karten_fenster = Some((oben, hoehe, breite));
                let id = t.id;
                return self.karten_vorschauen(id);
            }
            Message::SeiteGeladen { tab, rel, ergebnis } => {
                return self.seite_geladen(tab, rel, ergebnis);
            }
            Message::BildGeladen {
                tab,
                rel,
                drehung,
                ungeprueft,
                ergebnis,
            } => {
                if !self.drehung_gilt(tab, &rel, drehung) {
                    return self.fotos_fortsetzen();
                }
                if ergebnis.is_ok()
                    && let Some(o) = self.offen_von(tab, &rel)
                {
                    o.foto_ungeprueft = ungeprueft;
                }
                let task = self.bild_geladen(tab, rel, ergebnis);
                return Task::batch([task, self.fotos_fortsetzen()]);
            }
            Message::ArbeitskopieFehlt { tab, rel } => {
                return self.arbeitskopie_anlegen(tab, rel);
            }
            Message::ArbeitskopieAngelegt { tab, rel, ergebnis } => {
                let task = self.arbeitskopie_angelegt(tab, rel, ergebnis);
                return Task::batch([task, self.fotos_fortsetzen()]);
            }
            Message::ZeileWaehlen(i) => {
                // Eine andere Zeile wählen verlässt die bearbeitete: übernehmen.
                if self.editor().is_some_and(|e| Some(e.zeile) != i) && !self.editor_uebernehmen() {
                    return Task::none();
                }
                if let Some(o) = self.offen_mut() {
                    o.zeile_waehlen(i);
                    return self.ansicht_geaendert(Quelle::Auswahl);
                }
            }
            Message::FotoZoom { faktor, um } => {
                if let Some(o) = self.offen_mut() {
                    o.ansicht.zoomen(faktor, um);
                    return self.ansicht_geaendert(Quelle::Foto);
                }
            }
            Message::FotoVerschieben(v) => {
                if let Some(o) = self.offen_mut() {
                    o.ansicht.verschieben(v);
                    return self.ansicht_geaendert(Quelle::Foto);
                }
            }
            Message::FotoKlick(p) => {
                if self.editor().is_some() && !self.editor_uebernehmen() {
                    return Task::none();
                }
                if let Some(o) = self.offen_mut() {
                    o.klick(p);
                }
            }
            Message::FotoRahmen(rahmen) => return self.foto_rahmen(rahmen),
            Message::FotoUmriss(punkte) => return self.foto_umriss(punkte),
            Message::Melden(text) => self.melden(text, false, None),
            Message::FotoSpalte(x) => {
                if self.laedt_sperrt() || !self.lage_frei() {
                    return Task::none();
                }
                if let Some(o) = self.offen_mut() {
                    let text = o.spalte(x);
                    self.melden(text, false, None);
                }
            }
            Message::FotoFeld(groesse) => {
                if let Some(o) = self.offen_mut() {
                    o.feld = Some(groesse);
                    if o.einpassen_offen {
                        o.einpassen();
                    }
                }
            }
            Message::KontrastUmschalten => return self.kontrast_umschalten(),
            Message::KontrastGeladen {
                tab,
                rel,
                drehung,
                ergebnis,
            } => {
                if !self.drehung_gilt(tab, &rel, drehung) {
                    return Task::none();
                }
                let Some(o) = self.offen_von(tab, &rel) else {
                    return Task::none();
                };
                match ergebnis {
                    Ok(bild) => o.kontrast_bild = Some(bild),
                    Err(e) => {
                        o.kontrast = false;
                        self.melden(
                            trf!("Kontrast nicht möglich: {e}", "Contrast not possible: {e}"),
                            true,
                            None,
                        );
                    }
                }
            }
            Message::UnterlageUmschalten => return self.unterlage_umschalten(),
            Message::FlaecheBerechnet {
                tab,
                rel,
                drehung,
                ergebnis,
            } => {
                if !self.drehung_gilt(tab, &rel, drehung) {
                    return Task::none();
                }
                return self.flaeche_berechnet(tab, rel, ergebnis);
            }
            Message::FlaecheErneut(tab) => {
                let Some(rel) = self
                    .tab_mit_id(tab)
                    .and_then(|t| t.offen.as_ref())
                    .map(|o| o.rel.clone())
                else {
                    return Task::none();
                };
                self.meldung = None;
                return self.flaeche_anfordern(tab, rel);
            }
            Message::VorschauGeladen { tab, rel, ergebnis } => {
                let task = self.vorschau_geladen(tab, rel, ergebnis);
                return Task::batch([task, self.fotos_fortsetzen()]);
            }
            Message::VorschauDauert { tab, rel } => {
                if let Some(t) = self.tab_mit_id(tab) {
                    // macht einen Platz frei; mehr als `HAENGEND_GRENZE` sammeln sich nicht an
                    t.vorschau_unterwegs.remove(&rel);
                    t.vorschau_dauert.insert(rel);
                }
                return self.vorschauen_starten(tab);
            }
            Message::FotoDauert { tab, rel } => {
                if let Some(o) = self.offen_von(tab, &rel)
                    && o.bild.is_none()
                {
                    o.bildfehler = Some(FOTO_DAUERT.t().into());
                    self.melden(
                        FOTO_DAUERT.t(),
                        false,
                        Some((
                            tr!("Erneut versuchen", "Try again"),
                            Message::FotoErneutLaden(tab),
                        )),
                    );
                }
            }
            Message::ErneutLesen => {
                let vordergrund = self.im_vordergrund;
                let Some(t) = self.projekt_mut() else {
                    return Task::none();
                };
                t.erneut_anstellen();
                // Gedrosselte Vorschauen sind kein bleibender Fehler: neu versuchen.
                t.vorschau_gedrosselt.clear();
                if !vordergrund {
                    let (id, gewaehlt) = (t.id, t.gewaehlt.clone());
                    let mut tasks = vec![t.lesen_starten(), self.karten_vorschauen(id)];
                    if let Some(rel) = gewaehlt {
                        tasks.push(self.vorschau_anfordern(id, rel));
                    }
                    return Task::batch(tasks);
                }
            }
            Message::ZeileHoch => return self.navigieren(OffeneSeite::zeile_hoch),
            Message::ZeileRunter => return self.navigieren(OffeneSeite::zeile_runter),
            Message::NaechsteStelle => return self.navigieren(|o| o.stelle_springen(true)),
            Message::VorigeStelle => return self.navigieren(|o| o.stelle_springen(false)),
            Message::Blaettern(d) => return self.blaettern(d),
            Message::ListeGescrollt(a) => {
                if let Some(o) = self.offen_mut()
                    && let Some(quelle) = o.liste_gescrollt(a)
                {
                    return self.ansicht_geaendert(quelle);
                }
            }
            Message::ZeileBearbeiten => {
                if self.editor().is_some() {
                    return self.editor_nachricht(Message::EditorFertig);
                }
                if let Some(i) = self.navigierbar().and_then(|o| o.auswahl) {
                    return self.editor_nachricht(Message::Bearbeiten(i));
                }
            }
            m @ (Message::WortDoppelklick { .. } | Message::Bearbeiten(_)) => {
                let task = self.editor_nachricht(m);
                return Task::batch([task, self.ansicht_geaendert(Quelle::Auswahl)]);
            }
            m @ (Message::EditorAktion(_)
            | Message::Formatieren(_)
            | Message::FormatEntfernen
            | Message::KreismarkeEinfuegen
            | Message::TabEinfuegen
            | Message::EditorFertig
            | Message::EditorAbbrechen
            | Message::QuelltextUmschalten
            | Message::QuelltextGeaendert(_)) => return self.editor_nachricht(m),
            Message::StandUmschalten => self.stand_setzen(None),
            Message::EintragenFoto => return self.eintragen_foto_umschalten(),
            Message::Lupe(faktor) => {
                if let Some(o) = self.offen_mut()
                    && o.bild.is_some()
                    && let Some(f) = o.feld
                {
                    o.ansicht
                        .zoomen(faktor, Point::new(f.width / 2.0, f.height / 2.0));
                    return self.ansicht_geaendert(Quelle::Foto);
                }
            }
            Message::FensterGroesse(groesse) => return self.fenster_geaendert(groesse),
            Message::Skalierung(f) => {
                if f > 0.0 && f.is_finite() {
                    self.skalierung = f;
                }
            }
            Message::FotoErneutLaden(tab) => {
                let Some(t) = self.tab_mit_id(tab) else {
                    return Task::none();
                };
                let Some(rel) = t.offen.as_ref().map(|o| o.rel.clone()) else {
                    return Task::none();
                };
                self.meldung = None;
                bilder::originale_erneut_versuchen();
                return self.bild_anfordern(tab, rel, true);
            }
            Message::FotoOeffnen(rel) => return self.foto_oeffnen(&rel),
            m @ (Message::ZeileDarueber
            | Message::ZeileDarunter
            | Message::ZeileTeilen
            | Message::ZeilenZusammenfuehren
            | Message::ZeileNachOben
            | Message::ZeileNachUnten
            | Message::ZeileLoeschen
            | Message::ZeileLoeschenBestaetigt
            | Message::LageUmschalten
            | Message::LageGeaendert { .. }
            | Message::LageNeu(_)
            | Message::LageTeilen { .. }) => return self.zeilen_nachricht(m),
            Message::Vorschau(m) => return self.vorschau_nachricht(m),
            Message::Feld(m) => return self.feld_nachricht(m),
            Message::Spiegel(m) => return self.spiegel_nachricht(m),
            Message::Abschreiben(m) => return self.abschreiben_nachricht(m),
            Message::Inspektor(m) => return self.inspektor_nachricht(m),
            Message::FotoGezeigt(Ok(())) => {}
            Message::FotoGezeigt(Err(e)) => {
                self.melden(
                    trf!("Foto nicht geöffnet: {e}", "Photo not opened: {e}"),
                    true,
                    None,
                );
            }
        }
        Task::none()
    }

    /// Wo ein Werkzeug im Foto gilt: Tab, Seite, Modus.
    fn werkzeug_ort(&self) -> Option<(u64, String, Workspace)> {
        let t = self.projekt()?;
        Some((t.id, t.offen.as_ref()?.rel.clone(), t.workspace))
    }

    /// Task 25o: Vor dem Wechsel zwischen Abschreiben und Prüfen: Nichts geht dabei auf, und
    /// die Schreibmarke bleibt. Eine Zeile im Feld der Liste wird übernommen (`false`: das ging
    /// nicht, die Meldung steht); auf der Spiegelseite läuft das Tippen weiter – nur wenn sie
    /// danach nicht zu sehen ist (Prüfen mit Liste), wird das Getippte wie in einer Tipp-Pause
    /// übernommen. Das Angebot „Fundstellen“ kommt beim Verlassen der Zeile, nicht hier.
    pub(crate) fn modus_wechsel(&mut self, ws: Workspace) -> bool {
        let Some((tab, alt, spiegel)) = self.projekt().map(|t| (t.id, t.workspace, t.spiegel))
        else {
            return true;
        };
        if alt == ws {
            return true;
        }
        if self.editor().is_some() {
            let vorher = self.fundstellen.is_some();
            if !self.editor_uebernehmen() {
                return false;
            }
            if !vorher && self.fundstellen.is_some() {
                self.fund_schliessen();
            }
        }
        if ws == Workspace::Pruefen && !spiegel && !self.spiegel_pause_uebernehmen_in(tab) {
            return false;
        }
        if let Some(o) = self.seite_von(tab) {
            o.spiegel.menue = None;
            o.feld_menue = None;
        }
        true
    }

    /// Tab `i` schließen, vorher seine Seite speichern (der Start-Tab bleibt).
    fn tab_schliessen_nach_speichern(&mut self, i: usize) -> Task<Message> {
        match self.tabs.get(i) {
            Some(Tab::Projekt(p)) => {
                let id = p.id;
                self.nach_speichern(Schliessen::Tab(id))
            }
            _ => Task::none(),
        }
    }

    /// Regel R40: Lädt im aktiven Tab gerade eine andere Seite (`oeffnet`), wird keine
    /// Änderung an der offenen angenommen; Meldung [`SEITE_LAEDT`], `true`. Ebenso (R45),
    /// solange über eine Notfassung der offenen Seite nicht entschieden ist; Meldung
    /// [`NOTFASSUNG_OFFEN`] mit „Zeigen“.
    pub(crate) fn laedt_sperrt(&mut self) -> bool {
        let laedt = self.projekt().is_some_and(|t| t.oeffnet.is_some());
        if laedt {
            self.melden(SEITE_LAEDT.t(), false, None);
            return true;
        }
        let notfassung = self
            .projekt()
            .and_then(|t| t.offen.as_ref())
            .is_some_and(|o| o.gesperrt());
        if notfassung {
            self.notfassung_melden();
        }
        notfassung
    }

    /// Meldung [`NOTFASSUNG_OFFEN`] mit „Zeigen“ (Dialog der Notablage); wird die
    /// Notablage noch gelesen, [`NOTABLAGE_LIEST`].
    pub(crate) fn notfassung_melden(&mut self) {
        if self.notablage_liest {
            self.melden(NOTABLAGE_LIEST.t(), false, None);
            return;
        }
        self.melden(
            NOTFASSUNG_OFFEN.t(),
            false,
            Some((tr!("Zeigen", "Show"), Message::NotablageZeigen)),
        );
    }

    /// Die offene Seite, wenn die Abschrift zu sehen ist (Prüfen oder Abschreiben, keine
    /// Datei-Ansicht, kein Dialog): nur dann wirken die Tasten der Liste
    /// (pruefen.html:2367-2368).
    pub(crate) fn navigierbar(&mut self) -> Option<&mut OffeneSeite> {
        if self.datei_offen || self.dialog.is_some() {
            return None;
        }
        let t = self.projekt_mut()?;
        if !t.workspace.mit_seite() {
            return None;
        }
        t.offen.as_mut()
    }

    /// Wahl in der Liste ändern (Tastatur, „n zu prüfen“) und die gewählte Zeile im
    /// sichtbaren Ausschnitt halten.
    pub(crate) fn navigieren(&mut self, f: impl FnOnce(&mut OffeneSeite)) -> Task<Message> {
        // Wer die bearbeitete Zeile verlässt, übernimmt sie (wie `inPlace`); nur, wenn
        // überhaupt navigiert wird (nicht aus „Seiten“, Datei, Dialog).
        if self.navigierbar().is_none() || !self.editor_uebernehmen() {
            return Task::none();
        }
        match self.navigierbar() {
            Some(o) => {
                f(o);
                let liste = o.sichtbar_halten();
                Task::batch([liste, self.ansicht_geaendert(Quelle::Auswahl)])
            }
            None => Task::none(),
        }
    }

    /// Die Ansicht der offenen Seite hat sich geändert; `quelle` sagt, wodurch. Die eine
    /// Stelle der Kopplung (siehe [`crate::kopplung`]):
    /// * [`Quelle::Foto`]: gekoppelt scrollt die Liste mit (`scroll_to`, Echo erwartet).
    /// * [`Quelle::Liste`]: gekoppelt folgt das Foto (direkt, ohne Task).
    /// * [`Quelle::Auswahl`]: die gewählte Zeile springt im Foto (`zuZeile`), auch
    ///   entkoppelt. Gekoppelt folgt die Liste dem Sprung (R43; [`crate::kopplung::liste_ziel`]
    ///   hält die Auswahl sichtbar, das Echo ist Kopplung). Ohne Sprung bleibt die Liste
    ///   (ein Klick in die Liste lässt sie nicht unter dem Zeiger wegspringen).
    /// * [`Quelle::Kopplung`]: nichts (keine Gegenkopplung).
    ///
    /// Was hier am Foto oder an der Liste geändert wird, löst nie wieder diese Funktion
    /// aus: Das Foto meldet seine Ansicht nicht zurück, und das Echo der Liste ist
    /// [`Quelle::Kopplung`].
    pub(crate) fn ansicht_geaendert(&mut self, quelle: Quelle) -> Task<Message> {
        let Some(t) = self.projekt_mut() else {
            return Task::none();
        };
        let gekoppelt = t.gekoppelt;
        let Some(o) = t.offen.as_mut() else {
            return Task::none();
        };
        match quelle {
            Quelle::Foto if gekoppelt => o.liste_folgt_foto(),
            Quelle::Liste if gekoppelt => {
                o.foto_folgt_liste();
                Task::none()
            }
            Quelle::Auswahl => {
                if o.zu_zeile() && gekoppelt {
                    o.liste_folgt_foto()
                } else {
                    Task::none()
                }
            }
            _ => Task::none(),
        }
    }

    /// Werkzeug „Gekoppelt“: umschalten und je Projekt in den Einstellungen merken (über
    /// das gewöhnliche Speichern, R35: eine kaputte Datei bleibt unberührt). Beim
    /// Einschalten folgt die Liste gleich dem Foto.
    fn kopplung_umschalten(&mut self) -> Task<Message> {
        let Some(t) = self.projekt_mut() else {
            return Task::none();
        };
        t.gekoppelt = !t.gekoppelt;
        let (name, an) = (t.projekt.name.clone(), t.gekoppelt);
        // Entkoppelt beginnt die Spiegelseite mit dem Ausschnitt des Fotos.
        if !an && let Some(o) = t.offen.as_mut() {
            o.spiegel_ansicht = o.ansicht;
        }
        self.einstellungen
            .ansicht
            .entry(name)
            .or_default()
            .gekoppelt = Some(an);
        self.melden(
            if an {
                tr!(
                    "Foto und Abschrift gekoppelt",
                    "Photo and transcription linked"
                )
            } else {
                tr!(
                    "Foto und Abschrift entkoppelt (Ansicht › Gekoppelt koppelt sie wieder)",
                    "Photo and transcription unlinked (View › Linked links them again)"
                )
            },
            false,
            None,
        );
        let folgen = if an {
            self.ansicht_geaendert(Quelle::Foto)
        } else {
            Task::none()
        };
        Task::batch([folgen, self.einstellungen_speichern()])
    }

    /// Bild↑/Bild↓: vorige/nächste Seite im Filter der Seitenübersicht
    /// ([`abschrift::blaetter_liste`]); geöffnet wird über `SeiteOeffnen` (erst speichern).
    fn blaettern(&mut self, d: i32) -> Task<Message> {
        if self.navigierbar().is_none() {
            return Task::none();
        }
        let Some(t) = self.projekt() else {
            return Task::none();
        };
        let Some(o) = &t.offen else {
            return Task::none();
        };
        // Task 26: Wer in Abschreiben blättert, bleibt dort (`seite_oeffnen`).
        match abschrift::blaettern_ziel(&abschrift::blaetter_liste(t), &o.rel, d) {
            Some(rel) => self.verarbeiten(Message::SeiteOeffnen(rel)),
            None => Task::none(),
        }
    }

    /// Neue Fenstergröße: Die Kartenliste jedes Tabs bekommt den neuen sichtbaren Teil
    /// (Höhe und Breite geschätzt, der Abstand von oben bleibt), und der aktive Tab lädt
    /// die Vorschauen, die jetzt zu sehen sind (Task-21-Durchsicht a).
    fn fenster_geaendert(&mut self, groesse: Size) -> Task<Message> {
        self.fenster = Some(groesse);
        let (hoehe, breite) = karten_ausschnitt(groesse);
        let spalte =
            crate::inspektor::breite_im_fenster(self.einstellungen.rechte_spalte, groesse.width);
        for t in &mut self.tabs {
            if let Tab::Projekt(p) = t {
                p.rechte_spalte = spalte;
            }
            if let Tab::Projekt(p) = t
                && let Some((oben, _, _)) = p.karten_fenster
            {
                p.karten_fenster = Some((oben, hoehe, breite));
            }
        }
        match self.projekt() {
            Some(t) => {
                let id = t.id;
                self.karten_vorschauen(id)
            }
            None => Task::none(),
        }
    }

    pub(crate) fn tab_mit_id(&mut self, id: u64) -> Option<&mut ProjektTab> {
        self.tabs.iter_mut().find_map(|t| match t {
            Tab::Projekt(p) if p.id == id => Some(p.as_mut()),
            _ => None,
        })
    }

    /// Übernimmt eine gelesene Seite in ihren Tab und startet den nächsten Leser; ist
    /// alles gelesen, kommen die Vorschauen (gewählte Seite, sichtbare Karten).
    fn seite_gelesen(
        &mut self,
        tab: u64,
        rel: String,
        ergebnis: Result<(Seite, String), String>,
    ) -> Task<Message> {
        let vordergrund = self.im_vordergrund;
        let Some(t) = self.tab_mit_id(tab) else {
            return Task::none(); // Tab inzwischen geschlossen
        };
        t.gelesen(rel, ergebnis);
        if vordergrund {
            return Task::none();
        }
        let weiter = t.lesen_starten();
        let laedt = t.laedt.is_some();
        let gewaehlt = t.gewaehlt.clone();
        let weiter = Task::batch([weiter, self.seite_zeigen_weiter()]);
        if laedt {
            return weiter;
        }
        let mut tasks = vec![weiter, self.karten_vorschauen(tab)];
        if let Some(rel) = gewaehlt {
            tasks.push(self.vorschau_anfordern(tab, rel));
        }
        Task::batch(tasks)
    }

    /// Stellt die Vorschau einer gelesenen Seite hinten in die Warteschlange (nicht
    /// doppelt) und startet, was Platz hat ([`App::vorschauen_starten`]).
    pub(crate) fn vorschau_anfordern(&mut self, tab: u64, rel: String) -> Task<Message> {
        if let Some(t) = self.tab_mit_id(tab)
            && !t.vorschau_unterwegs.contains(&rel)
            && !t.vorschau_dauert.contains(&rel)
            && !t.vorschau_warteschlange.contains(&rel)
        {
            t.vorschau_warteschlange.push_back(rel);
        }
        self.vorschauen_starten(tab)
    }

    /// Wie [`App::vorschau_anfordern`], aber vorn in die Warteschlange (die Wahl des
    /// Nutzers geht vor).
    fn vorschau_vorn(&mut self, tab: u64, rel: String) -> Task<Message> {
        if let Some(t) = self.tab_mit_id(tab)
            && !t.vorschau_unterwegs.contains(&rel)
            && !t.vorschau_dauert.contains(&rel)
        {
            t.vorschau_warteschlange.retain(|r| *r != rel);
            t.vorschau_warteschlange.push_front(rel);
        }
        self.vorschauen_starten(tab)
    }

    /// Startet Vorschauen aus der Warteschlange, bis [`VORSCHAU_ZAHL`] unterwegs sind;
    /// jede fertige stößt die nächste an (`vorschau_geladen`). Jede lädt im Hintergrund
    /// mit Frist: Arbeitskopie (fehlt sie, wird sie wie in `pruefen.bild` angelegt),
    /// Änderungszeit, decodieren und verkleinern; ist sie schon im Speicher, vergleicht
    /// der Hintergrund nur die Änderungszeit. Dauert eine länger als die Frist, macht sie
    /// Platz und kommt später von selbst (`VorschauDauert`). Hängt die Nextcloud, werden die
    /// wartenden als gedrosselt vermerkt (kein bleibender Fehler) und erst angefragt, wenn
    /// wieder etwas ankommt ([`App::fotos_fortsetzen`]).
    fn vorschauen_starten(&mut self, tab: u64) -> Task<Message> {
        if self.im_vordergrund {
            return Task::none();
        }
        let mut tasks = Vec::new();
        while let Some(t) = self.tab_mit_id(tab) {
            if t.vorschau_unterwegs.len() >= VORSCHAU_ZAHL {
                break;
            }
            let Some(rel) = t.vorschau_warteschlange.pop_front() else {
                break;
            };
            let Some(seite) = t.bestand.get(&rel).cloned() else {
                continue;
            };
            if bilder::ohne_foto(&seite) {
                continue;
            }
            if datei::haengende() >= HAENGEND_GRENZE {
                t.vorschau_gedrosselt.insert(rel);
                let rest: Vec<String> = t.vorschau_warteschlange.drain(..).collect();
                t.vorschau_gedrosselt.extend(rest);
                break;
            }
            t.vorschau_unterwegs.insert(rel.clone());
            let (projekt, frist) = (t.projekt.clone(), t.frist);
            let bekannt = self.bilder.bekannt(tab, &rel);
            tasks.push(Task::run(
                mit_nachzuegler(frist, move || {
                    vorschau_laden(&projekt, &seite, bekannt, frist)
                }),
                move |f| {
                    let rel = rel.clone();
                    match f {
                        Fortgang::Dauert => Message::VorschauDauert { tab, rel },
                        Fortgang::Fertig(ergebnis) => {
                            Message::VorschauGeladen { tab, rel, ergebnis }
                        }
                    }
                },
            ));
        }
        Task::batch(tasks)
    }

    /// Ein Foto ist angekommen (oder gescheitert), also ist wieder Platz: gedrosselte
    /// Vorschauen und ein gedrosseltes Foto der offenen Seite noch einmal anfordern, in jedem
    /// offenen Projekt (die Grenze zählt hängende Zugriffe aller Projekte zusammen).
    fn fotos_fortsetzen(&mut self) -> Task<Message> {
        let tabs: Vec<u64> = self
            .tabs
            .iter()
            .filter_map(|t| match t {
                Tab::Projekt(p) => Some(p.id),
                _ => None,
            })
            .collect();
        Task::batch(tabs.into_iter().map(|tab| self.fotos_fortsetzen_in(tab)))
    }

    fn fotos_fortsetzen_in(&mut self, tab: u64) -> Task<Message> {
        if datei::haengende() >= HAENGEND_GRENZE {
            return Task::none();
        }
        let Some(t) = self.tab_mit_id(tab) else {
            return Task::none();
        };
        let warten = std::mem::take(&mut t.vorschau_gedrosselt);
        t.vorschau_warteschlange.extend(warten);
        let foto = t
            .offen
            .as_mut()
            .filter(|o| o.bild.is_none() && o.bildfehler.as_deref() == Some(FOTO_GEDROSSELT.t()))
            .map(|o| {
                o.bildfehler = None; // nur einmal: der nächste Nachzügler fordert es nicht noch einmal an
                o.rel.clone()
            });
        let mut tasks = vec![self.vorschauen_starten(tab)];
        if let Some(rel) = foto {
            tasks.push(self.bild_anfordern(tab, rel, true));
        }
        Task::batch(tasks)
    }

    fn vorschau_geladen(
        &mut self,
        tab: u64,
        rel: String,
        ergebnis: Result<(Schluessel, Option<Bild>), String>,
    ) -> Task<Message> {
        let Some(t) = self.tab_mit_id(tab) else {
            return Task::none();
        };
        t.vorschau_unterwegs.remove(&rel);
        t.vorschau_dauert.remove(&rel);
        t.vorschau_gedrosselt.remove(&rel);
        let mut nochmal = None;
        match ergebnis {
            Ok((schluessel, bild)) => {
                t.vorschau_fehler.remove(&rel);
                let unveraendert = bild.is_none();
                self.bilder.vorschau_merken(tab, &rel, schluessel, bild);
                if unveraendert && self.bilder.vorschau(tab, &rel).is_none() {
                    // inzwischen aus dem Speicher gefallen: neu decodieren
                    nochmal = Some(rel);
                }
            }
            Err(e) => {
                t.vorschau_fehler.insert(rel, e);
            }
        }
        match nochmal {
            Some(rel) => self.vorschau_vorn(tab, rel),
            None => self.vorschauen_starten(tab),
        }
    }

    /// Im Kartenmodus die Vorschauen der sichtbaren Karten, die noch fehlen: die Karten
    /// im gescrollten Ausschnitt ([`seiten::karten_fenster`]), vor dem ersten Scrollen im
    /// Ausschnitt, den die Fenstergröße ergibt ([`karten_ausschnitt`]); ohne bekannte
    /// Fenstergröße die ersten [`KARTEN_VORSCHAUEN`].
    pub(crate) fn karten_vorschauen(&mut self, tab: u64) -> Task<Message> {
        let Some(t) = self.tabs.iter().find_map(|t| match t {
            Tab::Projekt(p) if p.id == tab => Some(p),
            _ => None,
        }) else {
            return Task::none();
        };
        if !t.karten {
            return Task::none();
        }
        let sichtbar = seiten::sichtbare(t);
        let fenster = match (t.karten_fenster, self.fenster) {
            (Some((oben, hoehe, breite)), _) => {
                seiten::karten_fenster(oben, hoehe, breite, sichtbar.len())
            }
            // Vor dem ersten Scrollen: der Ausschnitt aus der Fenstergröße.
            (None, Some(f)) => {
                let (hoehe, breite) = karten_ausschnitt(f);
                seiten::karten_fenster(0.0, hoehe, breite, sichtbar.len())
            }
            (None, None) => 0..sichtbar.len().min(KARTEN_VORSCHAUEN),
        };
        let fehlen: Vec<String> = sichtbar[fenster]
            .iter()
            .filter(|k| t.bestand.contains_key(&k.pfad))
            .filter(|k| {
                self.bilder.vorschau(tab, &k.pfad).is_none()
                    && !t.vorschau_fehler.contains_key(&k.pfad)
            })
            .map(|k| k.pfad.clone())
            .collect();
        Task::batch(
            fehlen
                .into_iter()
                .map(|rel| self.vorschau_anfordern(tab, rel))
                .collect::<Vec<_>>(),
        )
    }

    /// „Foto öffnen“: sucht das Originalfoto (sonst die Arbeitskopie) im Hintergrund und
    /// öffnet es mit dem Programm des Systems, beides zusammen unter der Frist (auch
    /// `open` kann an einer hängenden Nextcloud-Datei hängen).
    fn foto_oeffnen(&mut self, rel: &str) -> Task<Message> {
        let Some(t) = self.projekt() else {
            return Task::none();
        };
        let Some(seite) = t.bestand.get(rel).cloned() else {
            return Task::none();
        };
        let (projekt, frist) = (t.projekt.clone(), t.frist);
        Task::perform(
            blockierend_ergebnis(move || {
                mit_frist_ergebnis(frist, move || {
                    let datei = bilder::foto_finden(&projekt, &seite).or_else(|fehler| {
                        bilder::arbeitskopie_pfad(&projekt, &seite)
                            .filter(|p| p.is_file())
                            .ok_or(fehler)
                    })?;
                    ordner_zeigen(&datei)
                })
                .map_err(|_| {
                    trf!(
                        "Das Foto kommt nicht (nach {} s) – der Speicherort antwortet nicht.", "The photo is not arriving (after {} s) – the storage location is not responding.",
                        frist.as_secs()
                    )
                })?
            }),
            Message::FotoGezeigt,
        )
    }

    /// Die offene Seite des aktiven Tabs.
    fn offen_mut(&mut self) -> Option<&mut OffeneSeite> {
        self.projekt_mut()?.offen.as_mut()
    }

    /// Die offene Seite `rel` im Tab `tab` (für Ergebnisse aus dem Hintergrund: sonst
    /// `None`, das Ergebnis ist veraltet).
    fn offen_von(&mut self, tab: u64, rel: &str) -> Option<&mut OffeneSeite> {
        self.tab_mit_id(tab)?
            .offen
            .as_mut()
            .filter(|o| o.rel == rel)
    }

    /// Lädt die Seite `rel` des aktiven Tabs frisch von der Platte (mit Frist, im
    /// Hintergrund; nie aus dem Bestand). Ergebnis `SeiteGeladen`.
    /// Gespeichert ist vorher (über [`App::nach_speichern`]).
    pub(crate) fn seite_laden(&mut self, rel: String) -> Task<Message> {
        let Some(t) = self.projekt_mut() else {
            return Task::none();
        };
        let Some(pfad) = t.pfad(&rel) else {
            return Task::none();
        };
        t.oeffnet = Some(rel.clone());
        let (tab, frist, leser) = (t.id, t.frist, t.leser.clone());
        Task::perform(
            blockierend_ergebnis(move || seite_lesen(&pfad, frist, leser)),
            move |ergebnis| Message::SeiteGeladen {
                tab,
                rel: rel.clone(),
                ergebnis,
            },
        )
    }

    fn seite_geladen(
        &mut self,
        tab: u64,
        rel: String,
        ergebnis: Result<(Seite, String), String>,
    ) -> Task<Message> {
        // Task 34: Markierungen wie in den Einstellungen, solange der Tab noch keine Wahl hat.
        let marken_standard = self.einstellungen.marken;
        let schrift = crate::einstellungen::schrift(&self.einstellungen);
        let Some(t) = self.tab_mit_id(tab) else {
            return Task::none(); // Tab inzwischen geschlossen
        };
        if t.oeffnet.as_deref() != Some(rel.as_str()) {
            return Task::none(); // inzwischen eine andere Seite gewählt
        }
        t.oeffnet = None;
        // R40 (Sicherheitsnetz): Ist die offene Seite inzwischen geändert, wird die Ankunft
        // verworfen. Mit „erst speichern, dann wechseln“ kommt das nicht mehr vor. Gehört sie
        // zu einem Tab, der nicht aktiv ist, nennt die Meldung Tab und Seiten.
        if let Some(alt) = t.offen.as_ref().filter(|o| o.geaendert) {
            let (alt, titel) = (alt.rel.clone(), t.anzeigename().to_string());
            let aktiv = matches!(self.tabs.get(self.aktiv), Some(Tab::Projekt(p)) if p.id == tab);
            let text = if aktiv {
                UNGESPEICHERT.t().to_string()
            } else {
                verworfen_text(&titel, &alt, &rel)
            };
            self.melden(text, true, None);
            return Task::none();
        }
        match ergebnis {
            Ok((mut seite, stand)) => {
                // R27: ids gleich nach dem Laden (im Speicher), damit `zeile_nach_id`
                // verlässlich ist; geschrieben werden sie nur mit dem Speichern.
                let mut erzeuger = ids::feste_ids(&rel, &seite);
                ids::ids_vergeben(&mut seite, &mut erzeuger);
                let mut neu = OffeneSeite::neu(rel.clone(), seite, Some(stand));
                neu.marken = marken_standard;
                neu.schrift = schrift;
                // Dasselbe Feld, dieselben Ansichtswünsche wie bei der vorigen Seite.
                if let Some(alt) = &t.offen {
                    neu.feld = alt.feld;
                    neu.marken = alt.marken;
                    neu.inspektor = alt.inspektor;
                    neu.liste_hoehe = alt.liste_hoehe;
                }
                neu.unterlage = t.unterlage_ausblenden;
                // Task 27: „n zu prüfen“ führte hierher: gleich die erste Stelle.
                if t.stelle_nach_oeffnen.as_deref() == Some(rel.as_str()) {
                    neu.stelle_springen(true);
                }
                t.stelle_nach_oeffnen = None;
                // Task 30: ein Treffer der Suche führte hierher: seine Zeile.
                let zeile = t
                    .zeile_nach_oeffnen
                    .take()
                    .filter(|(r, _)| *r == rel)
                    .and_then(|(_, n)| crate::suche::zeile_mit_n(&neu.seite, n));
                let mut oben = abschrift::nach_oben(&mut neu);
                if let Some(i) = zeile {
                    neu.zeile_waehlen(Some(i));
                    oben = Task::batch([oben, neu.sichtbar_halten()]);
                }
                t.offen = Some(neu);
                // R50: erst die Notfassung prüfen, dann eine Wiederherstellung anwenden.
                self.notfassung_pruefen(tab, &rel);
                self.wiederherstellen_anwenden(tab, &rel);
                // Task 26: In Abschreiben steht die Schreibmarke gleich da.
                let start = self.abschreiben_start(tab);
                // Task 25o: ein Eintrag der Suche führte hierher.
                let eintrag = match self
                    .tab_mit_id(tab)
                    .and_then(|t| t.eintrag_nach_oeffnen.take())
                {
                    Some((r, e)) if r == rel && self.projekt().map(|t| t.id) == Some(tab) => {
                        self.nachschlag_zeigen(e)
                    }
                    _ => Task::none(),
                };
                Task::batch([self.bild_anfordern(tab, rel, true), oben, start, eintrag])
            }
            Err(e) => {
                if self.wiederherstellen.as_ref().is_some_and(|w| w.1 == rel) {
                    self.wiederherstellen = None; // bleibt in der Notablage
                    self.wiederherstellen_kennung = None;
                }
                self.melden(
                    trf!(
                        "„{rel}“ lässt sich nicht öffnen: {e}",
                        "“{rel}” cannot be opened: {e}"
                    ),
                    true,
                    Some((
                        tr!("Erneut versuchen", "Try again"),
                        Message::SeiteOeffnen(rel),
                    )),
                );
                Task::none()
            }
        }
    }

    /// Lädt die Arbeitskopie der offenen Seite im Hintergrund (mit Frist): Ist sie mit
    /// ihrer Änderungszeit schon im Bildspeicher (`mit_speicher`), wird nicht decodiert;
    /// sonst höchstens [`ARBEITSKOPIE_SEITE`] Pixel. Fehlt die Datei: `ArbeitskopieFehlt`.
    pub(crate) fn bild_anfordern(
        &mut self,
        tab: u64,
        rel: String,
        mit_speicher: bool,
    ) -> Task<Message> {
        let bekannt = if mit_speicher {
            self.bilder.arbeitskopie_schluessel()
        } else {
            Vec::new()
        };
        let Some(t) = self.tab_mit_id(tab) else {
            return Task::none();
        };
        let Some(seite) = t
            .offen
            .as_ref()
            .filter(|o| o.rel == rel)
            .map(|o| o.seite.clone())
        else {
            return Task::none();
        };
        if bilder::ohne_foto(&seite) {
            return Task::none();
        }
        if datei::haengende() >= HAENGEND_GRENZE {
            if let Some(o) = t.offen.as_mut() {
                o.bildfehler = Some(FOTO_GEDROSSELT.t().into());
            }
            self.melden(
                FOTO_GEDROSSELT.t(),
                true,
                Some((
                    tr!("Erneut versuchen", "Try again"),
                    Message::FotoErneutLaden(tab),
                )),
            );
            return Task::none();
        }
        let (projekt, frist) = (t.projekt.clone(), t.frist);
        let drehung = lesepult_kern::felder::drehung(&seite);
        Task::run(
            mit_nachzuegler(frist, move || {
                arbeitskopie_laden(&projekt, &seite, bekannt, frist)
            }),
            move |f| match f {
                Fortgang::Dauert => Message::FotoDauert {
                    tab,
                    rel: rel.clone(),
                },
                Fortgang::Fertig(Ok(None)) => Message::ArbeitskopieFehlt {
                    tab,
                    rel: rel.clone(),
                },
                Fortgang::Fertig(Ok(Some((schluessel, bild, ungeprueft)))) => {
                    Message::BildGeladen {
                        tab,
                        rel: rel.clone(),
                        drehung,
                        ungeprueft,
                        ergebnis: Ok((schluessel, bild)),
                    }
                }
                Fortgang::Fertig(Err(e)) => Message::BildGeladen {
                    tab,
                    rel: rel.clone(),
                    drehung,
                    ungeprueft: None,
                    ergebnis: Err(e),
                },
            },
        )
    }

    /// Task 25n: Gilt ein Ergebnis im Hintergrund, das für die Drehung `drehung` der Seite
    /// `rel` gerechnet wurde, noch (die Seite ist dort offen und so gedreht)?
    fn drehung_gilt(&mut self, tab: u64, rel: &str, drehung: u16) -> bool {
        self.offen_von(tab, rel)
            .is_some_and(|o| lesepult_kern::felder::drehung(&o.seite) == drehung)
    }

    fn bild_geladen(
        &mut self,
        tab: u64,
        rel: String,
        ergebnis: Result<(Schluessel, Option<Bild>), String>,
    ) -> Task<Message> {
        if self.offen_von(tab, &rel).is_none() {
            return Task::none();
        }
        let bild = match ergebnis {
            Ok((schluessel, Some(bild))) => {
                self.bilder.arbeitskopie_merken(schluessel, bild.clone());
                bild
            }
            Ok((schluessel, None)) => match self.bilder.arbeitskopie_auffrischen(&schluessel) {
                Some(b) => b.clone(),
                // inzwischen aus dem Speicher gefallen: neu decodieren
                None => return self.bild_anfordern(tab, rel, false),
            },
            Err(e) => {
                if let Some(o) = self.offen_von(tab, &rel) {
                    o.bildfehler = Some(e.clone());
                }
                self.melden(
                    e,
                    true,
                    Some((
                        tr!("Erneut versuchen", "Try again"),
                        Message::FotoErneutLaden(tab),
                    )),
                );
                return Task::none();
            }
        };
        if let Some(o) = self.offen_von(tab, &rel) {
            o.bild = Some((bild.bild, bild.breite, bild.hoehe));
            o.bildfehler = None;
            o.kontrast_bild = None;
            if o.einpassen_offen || o.feld.is_some() {
                o.einpassen();
            }
            let kontrast = o.kontrast;
            let flaeche = self.flaeche_anfordern(tab, rel.clone());
            if kontrast {
                return Task::batch([flaeche, self.kontrast_anfordern(tab, rel)]);
            }
            return flaeche;
        }
        Task::none()
    }

    /// Berechnet die Seitenfläche der offenen Seite im Hintergrund (Kern
    /// `bilder::seitenflaeche_der_seite`, mit Frist). Bis sie da ist, zeigt das Foto alles.
    fn flaeche_anfordern(&mut self, tab: u64, rel: String) -> Task<Message> {
        let Some(t) = self.tab_mit_id(tab) else {
            return Task::none();
        };
        let Some(seite) = t
            .offen
            .as_ref()
            .filter(|o| o.rel == rel)
            .map(|o| o.seite.clone())
        else {
            return Task::none();
        };
        let (projekt, frist) = (t.projekt.clone(), t.frist);
        let drehung = lesepult_kern::felder::drehung(&seite);
        Task::perform(
            blockierend_ergebnis(move || {
                mit_frist_ergebnis(frist, move || {
                    bilder::seitenflaeche_der_seite(&projekt, &seite)
                })
                .map_err(|f| match f {
                    FristFehler::Abgelaufen => trf!(
                        "Die Seitenfläche kam nicht (nach {} s) – der Speicherort antwortet nicht.", "The page area did not arrive (after {} s) – the storage location is not responding.",
                        frist.as_secs()
                    ),
                    FristFehler::Abgestuerzt => {
                        tr!("Das Bestimmen der Seitenfläche ist abgestürzt.", "Finding the page area crashed.").into()
                    }
                })?
            }),
            move |ergebnis| Message::FlaecheBerechnet {
                tab,
                rel: rel.clone(),
                drehung,
                ergebnis,
            },
        )
    }

    fn flaeche_berechnet(
        &mut self,
        tab: u64,
        rel: String,
        ergebnis: Result<[f64; 4], String>,
    ) -> Task<Message> {
        let Some(o) = self.offen_von(tab, &rel) else {
            return Task::none();
        };
        match ergebnis {
            Ok(k) => {
                o.flaeche = Some(k);
                // Ist die Ansicht noch die selbst eingepasste, folgt sie der Seite.
                if o.unterlage && o.eingepasst == Some(o.ansicht) {
                    o.einpassen();
                    return self.ansicht_geaendert(Quelle::Foto);
                }
            }
            Err(e) => {
                o.flaeche = None;
                self.melden(
                    trf!(
                        "Die Seite lässt sich im Foto nicht freistellen: {e}",
                        "The page cannot be isolated in the photo: {e}"
                    ),
                    true,
                    Some((
                        tr!("Erneut versuchen", "Try again"),
                        Message::FlaecheErneut(tab),
                    )),
                );
            }
        }
        Task::none()
    }

    /// Ansicht › „Unterlage ausblenden“: umschalten und je Projekt merken. Fehlt die
    /// Seitenfläche noch, wird sie jetzt berechnet.
    fn unterlage_umschalten(&mut self) -> Task<Message> {
        let Some(t) = self.projekt_mut() else {
            return Task::none();
        };
        t.unterlage_ausblenden = !t.unterlage_ausblenden;
        let (name, an, tab) = (t.projekt.name.clone(), t.unterlage_ausblenden, t.id);
        let mut rechnen = Task::none();
        if let Some(o) = t.offen.as_mut() {
            o.unterlage = an;
            if an && o.flaeche.is_none() && o.bild.is_some() {
                let rel = o.rel.clone();
                rechnen = self.flaeche_anfordern(tab, rel);
            }
        }
        self.einstellungen
            .ansicht
            .entry(name)
            .or_default()
            .unterlage_ausblenden = Some(an);
        let speichern = self.einstellungen_speichern();
        Task::batch([rechnen, speichern])
    }

    fn eintragen_foto_umschalten(&mut self) -> Task<Message> {
        let Some(t) = self.projekt_mut() else {
            return Task::none();
        };
        t.eintragen_foto = !t.eintragen_foto;
        let (name, an) = (t.projekt.name.clone(), t.eintragen_foto);
        // Der Platz für den Text ist jetzt ein anderer.
        if let Some(o) = t.offen.as_mut() {
            o.einpassen_offen = true;
        }
        self.einstellungen
            .ansicht
            .entry(name)
            .or_default()
            .eintragen_foto = Some(an);
        self.einstellungen_speichern()
    }

    /// Die Arbeitskopie fehlt: sichtbare Meldung, dann im Hintergrund aus dem
    /// Originalfoto anlegen (Kern `bilder::arbeitskopie_anlegen`: EXIF, Drehung, 1800 px).
    fn arbeitskopie_anlegen(&mut self, tab: u64, rel: String) -> Task<Message> {
        let Some(seite) = self.offen_von(tab, &rel).map(|o| o.seite.clone()) else {
            return Task::none();
        };
        let Some(t) = self.tab_mit_id(tab) else {
            return Task::none();
        };
        let (projekt, frist) = (t.projekt.clone(), t.frist);
        self.melden(ARBEITSKOPIE_FEHLT.t(), false, None);
        Task::run(
            mit_nachzuegler(frist, move || {
                bilder::arbeitskopie_ergaenzen(&projekt, &seite).map(|_| ())
            }),
            move |f| {
                let rel = rel.clone();
                match f {
                    Fortgang::Dauert => Message::FotoDauert { tab, rel },
                    Fortgang::Fertig(ergebnis) => {
                        Message::ArbeitskopieAngelegt { tab, rel, ergebnis }
                    }
                }
            },
        )
    }

    fn arbeitskopie_angelegt(
        &mut self,
        tab: u64,
        rel: String,
        ergebnis: Result<(), String>,
    ) -> Task<Message> {
        let projekt = match self.tab_mit_id(tab) {
            Some(t) => t.projekt.clone(),
            None => return Task::none(),
        };
        let Some(o) = self.offen_von(tab, &rel) else {
            return Task::none();
        };
        match ergebnis {
            Ok(()) => {
                // Das Foto ist da: nichts mehr zu melden.
                if (self.meldung.as_ref()).is_some_and(|m| m.text == ARBEITSKOPIE_FEHLT.t()) {
                    self.meldung = None;
                }
                self.bild_anfordern(tab, rel, true)
            }
            Err(e) => {
                let wo = bilder::arbeitskopie_pfad(&projekt, &o.seite)
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| rel.clone());
                let text = trf!(
                    "Arbeitskopie fehlt: {wo} – {e}",
                    "Working copy missing: {wo} – {e}"
                );
                o.bildfehler = Some(text.clone());
                self.melden(
                    text,
                    true,
                    Some((
                        tr!("Erneut versuchen", "Try again"),
                        Message::FotoErneutLaden(tab),
                    )),
                );
                Task::none()
            }
        }
    }

    /// ⇧+Ziehen (Regel R5, siehe [`ProjektTab::foto_rahmen`]) und die Meldung dazu.
    fn foto_rahmen(&mut self, rahmen: [f64; 4]) -> Task<Message> {
        if self.laedt_sperrt() || !self.lage_frei() {
            return Task::none();
        }
        let Some(t) = self.projekt_mut() else {
            return Task::none();
        };
        if t.offen.is_none() {
            return Task::none();
        }
        let ergebnis = t.foto_rahmen(rahmen);
        self.rahmen_ergebnis(ergebnis)
    }

    /// ⇧ + Nachfahren (wie [`App::foto_rahmen`], siehe [`ProjektTab::foto_umriss`]).
    fn foto_umriss(&mut self, punkte: Vec<[f64; 2]>) -> Task<Message> {
        if self.laedt_sperrt() || !self.lage_frei() {
            return Task::none();
        }
        let Some(t) = self.projekt_mut() else {
            return Task::none();
        };
        if t.offen.is_none() {
            return Task::none();
        }
        let ergebnis = t.foto_umriss(&punkte);
        self.rahmen_ergebnis(ergebnis)
    }

    /// Meldung zum Ergebnis von ⇧+Ziehen bzw. ⇧+Nachfahren.
    fn rahmen_ergebnis(&mut self, ergebnis: RahmenErgebnis) -> Task<Message> {
        match ergebnis {
            RahmenErgebnis::Zusatz(task) => return task,
            RahmenErgebnis::Kasten(k) => self.melden(
                trf!(
                    "Zeichen für Stelle {} eingerahmt",
                    "Character for passage {} framed",
                    k + 1
                ),
                false,
                None,
            ),
            RahmenErgebnis::ZuKlein => {}
            RahmenErgebnis::NichtFalsch => self.melden(NUR_FALSCH.t(), false, None),
            RahmenErgebnis::OhneZiel(text) => self.melden(text, false, None),
        }
        Task::none()
    }

    /// „Kontrast“: an und aus; beim ersten Einschalten wird das Bild mit Kontrast im
    /// Hintergrund gerechnet.
    fn kontrast_umschalten(&mut self) -> Task<Message> {
        let Some(t) = self.projekt_mut() else {
            return Task::none();
        };
        let tab = t.id;
        let Some(o) = t.offen.as_mut() else {
            return Task::none();
        };
        o.kontrast = !o.kontrast;
        if o.kontrast && o.kontrast_bild.is_none() && o.bild.is_some() {
            let rel = o.rel.clone();
            return self.kontrast_anfordern(tab, rel);
        }
        Task::none()
    }

    fn kontrast_anfordern(&mut self, tab: u64, rel: String) -> Task<Message> {
        let Some(t) = self.tab_mit_id(tab) else {
            return Task::none();
        };
        let Some(seite) = t
            .offen
            .as_ref()
            .filter(|o| o.rel == rel)
            .map(|o| o.seite.clone())
        else {
            return Task::none();
        };
        let (projekt, frist) = (t.projekt.clone(), t.frist);
        let drehung = lesepult_kern::felder::drehung(&seite);
        Task::perform(
            blockierend_ergebnis(move || {
                mit_frist_ergebnis(frist, move || {
                    let bild =
                        bilder::arbeitskopie_zeigen(&projekt, &seite, frist / 2, |pfad, _| {
                            bilder::bild_laden_hoechstens(pfad, ARBEITSKOPIE_SEITE)
                        })?;
                    let k = bilder::kontrast(&bild);
                    let (w, h) = (k.width(), k.height());
                    Ok(iced::widget::image::Handle::from_rgba(w, h, k.into_raw()))
                })
                .map_err(|f| kontrast_fehler(f, frist.as_secs()))?
            }),
            move |ergebnis| Message::KontrastGeladen {
                tab,
                rel: rel.clone(),
                drehung,
                ergebnis,
            },
        )
    }

    /// Schließt Tab `i` (nie den Start-Tab); danach ist der Tab links davon aktiv.
    /// Gespeichert ist vorher (über [`App::nach_speichern`]) oder verworfen (R41).
    pub(crate) fn tab_schliessen(&mut self, i: usize) {
        if i == 0 || i >= self.tabs.len() {
            return;
        }
        if let Tab::Projekt(p) = self.tabs.remove(i) {
            self.bilder.tab_vergessen(p.id);
        }
        if self.aktiv == i {
            self.aktiv -= 1;
            self.datei_offen = false;
        } else if self.aktiv > i {
            self.aktiv -= 1;
        }
    }

    /// Ordnerwahl des Systems; der Dialog läuft als Task, das Ergebnis kommt als
    /// `OeffnenGewaehlt` (so lässt sich alles Weitere ohne Dialog testen).
    fn ordner_waehlen(&self) -> Task<Message> {
        let start = self
            .einstellungen
            .zuletzt
            .first()
            .and_then(|p| p.parent())
            .map(Path::to_path_buf);
        Task::perform(
            async move {
                let mut dialog = rfd::AsyncFileDialog::new()
                    .set_title(tr!("Projektordner öffnen", "Open project folder"));
                if let Some(start) = start {
                    dialog = dialog.set_directory(start);
                }
                dialog.pick_folder().await.map(|h| h.path().to_path_buf())
            },
            Message::OeffnenGewaehlt,
        )
    }

    /// Prüft den Ordner im Hintergrund (mit Frist); Ergebnis `ProjektGeoeffnet`. Die
    /// Identität des Projekts ist der kanonische `daten`-Pfad (Regel R36); er wird dort
    /// berechnet. Hier nur der Vergleich ohne Dateizugriff mit dem gegebenen Pfad.
    pub(crate) fn oeffnen(&mut self, ordner: PathBuf) -> Task<Message> {
        if let Some(i) = self
            .tabs
            .iter()
            .position(|t| matches!(t, Tab::Projekt(p) if p.projekt.daten == ordner))
        {
            self.aktiv = i;
            self.datei_offen = false;
            return Task::none();
        }
        let python = self.python.clone();
        let arbeit_wurzel = self.arbeit_wurzel.clone();
        let frist = self.frist();
        let o = ordner.clone();
        let fotos = self.einstellungen.fotos.clone();
        Task::perform(
            blockierend_ergebnis(move || {
                projekt_pruefen(o, python, fotos, arbeit_wurzel, None, frist)
            }),
            move |ergebnis| Message::ProjektGeoeffnet(ordner.clone(), ergebnis),
        )
    }

    fn geoeffnet(
        &mut self,
        ordner: PathBuf,
        ergebnis: Result<Box<Geoeffnet>, OeffnenFehler>,
    ) -> Task<Message> {
        match ergebnis.map(|g| *g) {
            Ok((projekt, seiten, konfliktkopien)) => {
                // Vergleich und Liste über den kanonischen Pfad (R36).
                let kanonisch = projekt.daten.clone();
                let mut lesen = Task::none();
                if let Some(i) = self
                    .tabs
                    .iter()
                    .position(|t| matches!(t, Tab::Projekt(p) if p.projekt.daten == kanonisch))
                {
                    self.aktiv = i;
                } else {
                    let mut tab = ProjektTab::mit_seiten(
                        projekt,
                        seiten,
                        konfliktkopien,
                        self.leser.clone(),
                        self.frist(),
                    );
                    let gemerkt = self.einstellungen.ansicht.get(&tab.projekt.name);
                    tab.gekoppelt = gemerkt
                        .and_then(|a| a.gekoppelt)
                        .unwrap_or(self.einstellungen.gekoppelt);
                    tab.spiegel = gemerkt.and_then(|a| a.spiegelseite).unwrap_or(true);
                    tab.quelltext_offen = gemerkt.is_some_and(|a| a.quelltext_offen);
                    tab.durchscheinen = gemerkt.and_then(|a| a.durchscheinen).unwrap_or(false);
                    tab.unterlage_ausblenden =
                        gemerkt.and_then(|a| a.unterlage_ausblenden).unwrap_or(true);
                    tab.eintragen_foto = gemerkt.and_then(|a| a.eintragen_foto).unwrap_or(true);
                    if let Some(p) = gemerkt.and_then(|a| a.foto_promille) {
                        tab.foto_anteil = pruefen::teiler_anteil_aus(p);
                    }
                    tab.anordnung = self.anordnung();
                    tab.rechte_spalte = crate::inspektor::breite_im_fenster(
                        self.einstellungen.rechte_spalte,
                        self.fenster_breite(),
                    );
                    if !self.im_vordergrund {
                        lesen = tab.lesen_starten();
                    }
                    // Task 32: Nachschlagewerk im Hintergrund laden (`projekt_laden_sofort`
                    // verwirft die Aufgaben; dort lädt es erst „Nachschlagen“).
                    let nachschlagen = if self.im_vordergrund {
                        Task::none()
                    } else {
                        crate::nachschlagen::starten(
                            &mut tab,
                            &self.einstellungen,
                            self.heim.clone(),
                        )
                    };
                    // Wer ohne Hintergrund lädt (Tests), sieht die Zettel beim ersten Nachsehen.
                    let merkzettel = crate::merkzettel::laden(&tab);
                    lesen = Task::batch([lesen, tab.zusaetze_starten(), nachschlagen, merkzettel]);
                    self.tabs.push(Tab::Projekt(Box::new(tab)));
                    self.aktiv = self.tabs.len() - 1;
                }
                self.datei_offen = false;
                self.meldung = None;
                // ein älterer, nicht kanonischer Eintrag desselben Ordners verschwindet
                self.einstellungen.zuletzt.retain(|p| *p != ordner);
                self.einstellungen.zuletzt_merken(&kanonisch);
                let wieder = self.wiederherstellen_weiter();
                Task::batch([lesen, self.einstellungen_speichern(), wieder])
            }
            Err(OeffnenFehler::Frist) => {
                self.melden(
                    trf!(
                        "„{}“ antwortet nicht (nach {} s) – der Speicherort reagiert nicht.", "“{}” is not responding (after {} s) – the storage location does not react.",
                        ordner.display(),
                        self.frist().as_secs()
                    ),
                    true,
                    Some((tr!("Erneut versuchen", "Try again"), Message::ZuletztOeffnen(ordner))),
                );
                Task::none()
            }
            Err(OeffnenFehler::Fehlt) => {
                let in_liste = self.einstellungen.zuletzt.contains(&ordner);
                self.melden(
                    trf!(
                        "„{}“ gibt es nicht mehr.",
                        "“{}” no longer exists.",
                        ordner.display()
                    ),
                    true,
                    in_liste.then(|| {
                        (
                            tr!("Aus der Liste entfernen", "Remove from list"),
                            Message::ZuletztEntfernen(ordner),
                        )
                    }),
                );
                Task::none()
            }
            Err(OeffnenFehler::Ungueltig(text)) => {
                self.melden(
                    text,
                    true,
                    Some((
                        tr!("Im Ordner zeigen", "Show in folder"),
                        Message::ImOrdnerZeigen(ordner),
                    )),
                );
                Task::none()
            }
        }
    }

    /// Nur für Tests: öffnet `daten` (Arbeitsordner `arbeit`) mit denselben Kern-Aufrufen
    /// wie [`Message::ProjektGeoeffnet`] und `SeiteGelesen`, aber synchron in diesem
    /// Thread; die Ergebnisse gehen als Nachrichten durch `update`. Es startet kein Leser
    /// im Hintergrund, und die Tasks (etwa das Speichern der Einstellungen) laufen nicht.
    pub fn projekt_laden_sofort(&mut self, daten: &Path, arbeit: &Path) {
        let ergebnis = projekt_pruefen(
            daten.to_path_buf(),
            self.python.clone(),
            self.einstellungen.fotos.clone(),
            self.arbeit_wurzel.clone(),
            Some(arbeit.to_path_buf()),
            self.frist(),
        );
        let ok = ergebnis.is_ok();
        self.im_vordergrund = true;
        let _ = self.update(Message::ProjektGeoeffnet(daten.to_path_buf(), ergebnis));
        if ok && let Some(t) = self.projekt_mut() {
            let (id, frist, leser) = (t.id, t.frist, t.leser.clone());
            while let Some((rel, pfad)) = self.projekt_mut().and_then(|t| t.naechste()) {
                let ergebnis = seite_lesen(&pfad, frist, leser.clone());
                let _ = self.update(Message::SeiteGelesen {
                    tab: id,
                    rel,
                    ergebnis,
                });
            }
        }
        self.im_vordergrund = false;
    }

    /// Liest die Projekte der Python-App im Hintergrund (Programmordner aus den
    /// Einstellungen, sonst gesucht unter dem Heimordner), ganz mit Frist: die
    /// Nextcloud-Suche hat ihre eigene Frist, das Ganze höchstens das Doppelte. `daten`
    /// wird kanonisch (R36).
    pub(crate) fn python_lesen(&self, uebernehmen: bool) -> Task<Message> {
        let ordner = self.einstellungen.programmordner.clone();
        let heim = self.heim.clone();
        let frist = self.frist();
        Task::perform(
            blockierend_ergebnis(move || {
                let ergebnis = mit_frist_ergebnis(frist * 2, move || {
                    let heim = heim?;
                    let ordner = ordner.or_else(|| programmordner_suchen(&heim))?;
                    let mut projekte = ort::python_projekte_mit_frist(
                        &ordner,
                        &heim,
                        frist,
                        Arc::new(|p: &Path| p.is_dir()),
                    );
                    for p in &mut projekte {
                        p.daten = kanonisch(&p.daten);
                    }
                    Some((ordner, projekte))
                });
                match ergebnis {
                    Ok(r) => Ok(r),
                    Err(FristFehler::Abgelaufen) => Err(trf!(
                        "Die Python-App antwortet nicht (nach {} s) – der Speicherort reagiert nicht.",
                        "The Python app is not responding (after {} s) – the storage location does not react.",
                        (frist * 2).as_secs()
                    )),
                    Err(FristFehler::Abgestuerzt) => Err(tr!(
                        "Lesen der Python-App ist abgestürzt.",
                        "Reading the Python app crashed."
                    )
                    .into()),
                }
            }),
            move |ergebnis| Message::PythonProjekteGelesen {
                uebernehmen,
                ergebnis,
            },
        )
    }

    fn python_gelesen(
        &mut self,
        uebernehmen: bool,
        ergebnis: Result<Option<(PathBuf, Vec<Projekt>)>, String>,
    ) -> Task<Message> {
        let ergebnis = match ergebnis {
            Ok(e) => e,
            Err(text) => {
                self.melden(
                    text,
                    true,
                    uebernehmen.then_some((
                        tr!("Erneut versuchen", "Try again"),
                        Message::PythonProjekteUebernehmen,
                    )),
                );
                return Task::none();
            }
        };
        let Some((ordner, projekte)) = ergebnis else {
            if uebernehmen {
                self.melden(
                    tr!("Die Python-App wurde nicht gefunden. Den Programmordner in den Einstellungen wählen.", "The Python app was not found. Choose its program folder in the settings."),
                    true,
                    Some((tr!("Einstellungen", "Settings"), Message::EinstellungenZeigen)),
                );
            }
            return Task::none();
        };
        let neu_gefunden = self.einstellungen.programmordner.as_ref() != Some(&ordner);
        self.einstellungen.programmordner = Some(ordner);
        if uebernehmen {
            for p in projekte.iter().rev() {
                self.einstellungen.zuletzt_merken(&p.daten);
            }
            let warnungen: Vec<String> = projekte
                .iter()
                .filter_map(|p| p.warnung.as_ref().map(|w| format!("{}: {w}", p.name)))
                .collect();
            let zahl = match projekte.len() {
                1 => tr!("1 Projekt", "1 project").to_string(),
                n => trf!("{n} Projekte", "{n} projects"),
            };
            if warnungen.is_empty() {
                self.melden(
                    trf!(
                        "{zahl} aus der Python-App übernommen.",
                        "{zahl} imported from the Python app."
                    ),
                    false,
                    None,
                );
            } else {
                self.melden(
                    trf!(
                        "{zahl} aus der Python-App übernommen. {}",
                        "{zahl} imported from the Python app. {}",
                        warnungen.join(" · ")
                    ),
                    true,
                    None,
                );
            }
        }
        self.python = projekte;
        if uebernehmen || neu_gefunden {
            self.einstellungen_speichern()
        } else {
            Task::none()
        }
    }

    fn einstellungen_geladen(
        &mut self,
        geladen: AppEinstellungen,
        erster_start: bool,
    ) -> Task<Message> {
        // Was vor dem Laden schon geöffnet wurde, bleibt vorn in der Liste.
        self.einstellungen_bereit = true;
        let vorher = std::mem::replace(&mut self.einstellungen, geladen);
        // Das Lesen der Notablage begann vielleicht mit der Standardfrist.
        self.notablage_frist_setzen();
        for p in vorher.zuletzt.iter().rev() {
            self.einstellungen.zuletzt_merken(p);
        }
        let mut tasks = Vec::new();
        if !vorher.zuletzt.is_empty() {
            tasks.push(self.einstellungen_speichern());
        }
        // Beim ersten Start die Projekte der Python-App übernehmen, sonst nur ihre Namen,
        // Fotos und Arbeitsordner auffrischen.
        if self.einstellungen.programmordner.is_some() {
            tasks.push(self.python_lesen(erster_start));
        }
        tasks.push(self.aktualisierung_beim_start());
        Task::batch(tasks)
    }

    /// Speichert die Einstellungen im Hintergrund. Nichts geschieht ohne Datei, vor dem
    /// Laden und bei kaputter Datei (R35). Aufträge laufen nacheinander, und nur der
    /// neueste schreibt ([`Speicherfolge`]).
    pub(crate) fn einstellungen_speichern(&self) -> Task<Message> {
        if self.einstellungen_fehler.is_some() || !self.einstellungen_bereit {
            return Task::none();
        }
        let Some(datei) = self.einstellungen_datei.clone() else {
            return Task::none();
        };
        let e = self.einstellungen.clone();
        let folge = self.speicherfolge.clone();
        let nr = folge.zaehler.fetch_add(1, Ordering::SeqCst) + 1;
        Task::perform(
            blockierend_ergebnis(move || {
                let _nur_einer = folge.schloss.lock().unwrap_or_else(|e| e.into_inner());
                if folge.zaehler.load(Ordering::SeqCst) != nr {
                    return Ok(()); // ein neuerer Auftrag schreibt
                }
                e.speichern(&datei).map_err(|e| e.to_string())
            }),
            Message::EinstellungenGespeichert,
        )
    }

    pub fn abo(&self) -> Subscription<Message> {
        Subscription::batch([
            event::listen_with(taste),
            event::listen_with(fenster_ereignis),
            if self.lage.ungemerkt() {
                iced::time::every(std::time::Duration::from_secs(1))
                    .map(|_| Message::Anordnung(AnordnungNachricht::FensterMerken))
            } else {
                Subscription::none()
            },
            window::open_events().map(Message::FensterOffen),
            window::close_requests().map(Message::FensterSchliessen),
            menueleiste::abo(),
            if self.speichern_wartet() || self.schliessen_seit.is_some() {
                iced::time::every(TAKT).map(Message::Takt)
            } else {
                Subscription::none()
            },
            if self.platte_pruefbar().is_some() {
                iced::time::every(crate::nachladen::TAKT).map(|_| Message::PlattePruefen)
            } else {
                Subscription::none()
            },
            if self.projekt_pruefbar().is_some() {
                iced::time::every(crate::nachladen::TAKT_PROJEKT).map(|_| Message::ProjektPruefen)
            } else {
                Subscription::none()
            },
            // Task 25h: Tipp-Pause der offenen Zeile der Spiegelseite.
            if self.spiegel_tippt() {
                iced::time::every(crate::spiegelseite::bearbeiten::TAKT)
                    .map(|t| Message::Spiegel(SpiegelNachricht::Pause(t)))
            } else {
                Subscription::none()
            },
        ])
    }

    pub fn view(&self) -> Element<'_, Message> {
        let mut spalte = column![crate::titel::ansicht(self)];
        if let Some(p) = self.projekt()
            && !self.datei_offen
        {
            // Task 25o: Das Band ist immer da (auch beim Tippen und mit aktivem Werkzeug), so
            // springt darunter nichts und die Spiegelseite behält ihren Zustand.
            spalte = spalte.push(crate::band::ansicht(
                p,
                crate::seitenleiste::offen(p, self.fenster_breite()),
            ));
        }
        if let Some(fehler) = &self.einstellungen_fehler {
            spalte = spalte.push(shell::einstellungen_kaputt(
                fehler,
                self.einstellungen_datei
                    .as_deref()
                    .and_then(Path::parent)
                    .map(Path::to_path_buf),
            ));
        }
        // Task 25h: Mit offener Seite in Prüfen/Abschreiben liegt die Meldung über dem Inhalt
        // (Foto und Spiegelseite springen nicht, wenn sie kommt oder geht); sonst steht sie
        // darüber. Beide Plätze gibt es immer (der Baum der Ansicht bleibt gleich).
        let ueber_inhalt = matches!(
            self.tabs.get(self.aktiv),
            Some(Tab::Projekt(p)) if !self.datei_offen
                && p.workspace.mit_seite()
                && p.offen.is_some()
        );
        let meldung = || -> Element<'_, Message> {
            match &self.meldung {
                Some(m) => shell::meldung(m),
                None => space().height(0).into(),
            }
        };
        spalte = spalte.push(if ueber_inhalt {
            space().height(0).into()
        } else {
            meldung()
        });
        let inhalt: Element<'_, Message> = match self.tabs.get(self.aktiv) {
            Some(Tab::Projekt(p)) if !self.datei_offen => {
                crate::seitenleiste::mit_leiste(p, self.fenster_breite(), shell::workspace(self, p))
            }
            _ => start::datei_ansicht(self),
        };
        let oben: Element<'_, Message> = if ueber_inhalt {
            meldung()
        } else {
            space().height(0).into()
        };
        spalte = spalte.push(stack![
            container(inhalt).width(Length::Fill).height(Length::Fill),
            oben,
            // Task 30: Trefferliste der Suche (nicht modal).
            crate::suche::ansicht(self),
            // Task 29: Feld „Fundstellen“ (nicht modal).
            crate::fundstellen::ansicht(self),
        ]);
        let mut ebenen = vec![
            container(spalte)
                .style(stil::grund)
                .width(Length::Fill)
                .height(Length::Fill)
                .into(),
        ];
        // Task 25o: Ergebnisse von „Suchen und nachschlagen“ unter dem Suchfeld.
        if let Some(ergebnisse) = crate::suche::ergebnisse(self) {
            ebenen.push(ergebnisse);
        }
        if let Some(menue) = self.menue {
            ebenen.push(
                mouse_area(space().width(Length::Fill).height(Length::Fill))
                    .on_press(Message::MenueSchliessen)
                    .into(),
            );
            ebenen.push(shell::menue_overlay(self, menue));
        }
        if let Some(d) = &self.dialog {
            ebenen.push(shell::dialog(self, d));
        }
        stack(ebenen).into()
    }
}

/// Tastenkürzel (über `event::listen_with`). Nur, wenn kein Feld den Tastendruck genommen
/// hat. Strg (Windows, Linux) bzw. Cmd (macOS) + 1/2/3 Workspaces, +O Öffnen, +E
/// Exportieren, +L Eintrag, +W Projekt schließen, +Z Rückgängig, +⇧Z/+Y Wiederholen,
/// +⇧F Suchen, +F im Zeileneditor „falsch gelesen“ (Regel R34), +U dort unterstrichen
/// (beide auch, wenn das Feld den Fokus gerade nicht hat), +S Speichern,
/// +, Einstellungen; Esc schließt Menüs, Dialoge und die Datei-Ansicht, sonst hebt es die
/// Wahl der Zeile auf. Kürzel, die die macOS-Menüleiste selbst kennt, gehören dann ihr.
///
/// Ohne Strg/Cmd/Alt die Tasten der Abschrift (pruefen.html:2363-2384): ↑/↓ Zeile,
/// Bild↑/Bild↓ Seite im Filter, n/N nächste/vorige Stelle, Enter bearbeiten,
/// g Stand umschalten, s Seitenübersicht (Workspace Seiten), m Markierungen,
/// 0 einpassen, +/=/− zoomen, / Suchen (Task 30), f und l Felder und Zeilen im Foto
/// (Task 25o), r Rahmen ziehen, Entf Zeile löschen;
/// Alt+↑/↓ verschiebt die Zeile (Task 25a).
///
/// Jede hier belegte Taste steht in [`crate::hilfe::KUERZEL`] (Hilfe › Tastenkürzel, und
/// die Tooltips nehmen ihre Taste von dort); der Test `tastenkuerzel_vollstaendig` prüft
/// das an dieser Funktion.
pub fn taste(ereignis: Event, status: event::Status, _fenster: window::Id) -> Option<Message> {
    if status == event::Status::Captured {
        return None;
    }
    let Event::Keyboard(keyboard::Event::KeyPressed {
        key,
        modified_key,
        modifiers,
        repeat,
        ..
    }) = ereignis
    else {
        return None;
    };
    let schlicht = !(modifiers.command() || modifiers.control() || modifiers.alt());
    match key.as_ref() {
        keyboard::Key::Named(keyboard::key::Named::Escape) => Some(Message::MenueSchliessen),
        // Task 25a: Alt+↑/↓ verschiebt die gewählte Zeile. Das Feld (text_editor) fängt die
        // Pfeile selbst ab; die Suche der Seitenübersicht (text_input) nicht – dort gibt es
        // keine offene Seite, der Befehl tut nichts (`navigierbar`). Die Felder der Suche in
        // der Titelzeile (Task 30) fangen Pfeile, Bild↑/↓, Enter und Entf selbst ab,
        // solange sie den Fokus haben (`suche::tasten_fangen`).
        keyboard::Key::Named(
            benannt @ (keyboard::key::Named::ArrowUp | keyboard::key::Named::ArrowDown),
        ) if modifiers.alt() && !modifiers.command() && !modifiers.control() => {
            Some(if benannt == keyboard::key::Named::ArrowUp {
                Message::ZeileNachOben
            } else {
                Message::ZeileNachUnten
            })
        }
        keyboard::Key::Named(benannt) if schlicht => {
            use keyboard::key::Named;
            Some(match benannt {
                Named::ArrowUp => Message::ZeileHoch,
                Named::ArrowDown => Message::ZeileRunter,
                Named::ArrowRight => {
                    Message::Aufbereiten(AufbereitenNachricht::Taste(Taste::Weiter))
                }
                Named::PageUp => Message::Blaettern(-1),
                Named::PageDown => Message::Blaettern(1),
                Named::Enter => Message::ZeileBearbeiten,
                // Gehalten schaltete es sonst dauernd um.
                Named::F2 if !repeat => Message::Diktat(DiktatNachricht::Umschalten),
                // Entf (am Mac auch ⌫): gewählte Zeile löschen.
                Named::Delete | Named::Backspace => Message::Entf,
                _ => return None,
            })
        }
        // Ohne Strg/Cmd/Alt: Buchstaben nach `key` und Umschalt (⇧N ist „N“; die
        // Feststelltaste ändert nichts, auch wenn sie den Buchstaben groß meldet), Ziffern
        // und Zeichen nach `modified_key` (auf der deutschen Tastatur ist ⇧7 „/“).
        keyboard::Key::Character(k) if schlicht => {
            Some(match zeichen(k, &modified_key, modifiers).as_deref() {
                Some(c) => match c {
                    "n" => Message::NaechsteStelle,
                    "N" => Message::VorigeStelle,
                    "g" => Message::StandUmschalten,
                    "s" => Message::WorkspaceWaehlen(Workspace::Seiten),
                    "m" => Message::MarkenUmschalten,
                    "0" => Message::FotoEinpassen,
                    "+" | "=" => Message::Lupe(LUPE_SCHRITT),
                    "-" => Message::Lupe(1.0 / LUPE_SCHRITT),
                    "/" => Message::SucheFokus,
                    "l" => Message::LageUmschalten,
                    "f" => Message::Feld(FeldNachricht::Umschalten),
                    // Task 25m: Werkzeug „Rahmen ziehen“.
                    "r" => Message::Feld(FeldNachricht::RahmenModus),
                    "y" if sprache::englisch() => {
                        Message::Aufbereiten(AufbereitenNachricht::Taste(Taste::Ja))
                    }
                    "j" => Message::Aufbereiten(AufbereitenNachricht::Taste(Taste::Ja)),
                    _ => return None,
                },
                _ => return None,
            })
        }
        keyboard::Key::Character(c) if modifiers.command() => {
            let c = c.to_lowercase();
            if menueleiste::hat_kuerzel(&c, modifiers.shift()) {
                return None;
            }
            Some(match c.as_str() {
                "1" => Message::WorkspaceWaehlen(Workspace::Seiten),
                "2" => Message::WorkspaceWaehlen(Workspace::Abschreiben),
                "3" => Message::WorkspaceWaehlen(Workspace::Pruefen),
                "4" => Message::WorkspaceWaehlen(Workspace::Aufbereiten),
                "5" => Message::WorkspaceWaehlen(Workspace::Eintragen),
                "o" => Message::Oeffnen,
                "e" => Message::ExportZeigen,
                "l" => Message::NachschlagNeu,
                "w" => Message::AktivenTabSchliessen,
                "f" if modifiers.shift() => Message::SucheFokus,
                // Regel R34: im Zeileneditor „falsch gelesen“ (wirkt nur dort).
                "f" => Message::Formatieren(FormatArt::Falsch),
                "u" if !modifiers.shift() => Message::Formatieren(FormatArt::Unterstrichen),
                // Task 25o: „ich unsicher“ wie der Knopf im Band.
                "i" if !modifiers.shift() => {
                    Message::Abschreiben(crate::abschreiben::AbschreibenNachricht::Unsicher)
                }
                // Task 25h: hochgestellt (darüber eingefügt), wie im Textprogramm.
                "=" | "+" if modifiers.shift() => Message::Formatieren(FormatArt::Darueber),
                "z" if modifiers.shift() => Message::Wiederholen,
                "z" => Message::Rueckgaengig,
                "y" => Message::Wiederholen,
                "s" => Message::JetztSpeichern,
                "," => Message::EinstellungenZeigen,
                _ => return None,
            })
        }
        _ => None,
    }
}

/// Das Zeichen eines Tastendrucks ohne Strg/Cmd/Alt (für [`taste`]): ein Buchstabe klein,
/// mit Umschalt groß – nach `key` und `modifiers`, nie nach der Feststelltaste; sonst das
/// Zeichen mit Umschalt (`modified_key`).
fn zeichen(
    key: &str,
    modified_key: &keyboard::Key,
    modifiers: keyboard::Modifiers,
) -> Option<String> {
    if !key.is_empty() && key.chars().all(char::is_alphabetic) {
        return Some(if modifiers.shift() {
            key.to_uppercase()
        } else {
            key.to_lowercase()
        });
    }
    match modified_key.as_ref() {
        keyboard::Key::Character(c) => Some(c.to_string()),
        _ => None,
    }
}

/// Wie `Task::batch`, aber ohne leere Aufgaben: Bleibt nichts übrig, ist das Ergebnis
/// `Task::none()` (ein `batch` aus lauter leeren Aufgaben sähe sonst wie Arbeit aus).
fn verbinden(tasks: impl IntoIterator<Item = Task<Message>>) -> Task<Message> {
    let mut echte: Vec<Task<Message>> = tasks.into_iter().filter(|t| t.units() > 0).collect();
    match echte.len() {
        0 => Task::none(),
        1 => echte.pop().unwrap_or_else(Task::none),
        _ => Task::batch(echte),
    }
}

/// Liest die Einstellungen (läuft in `blockierend`). Fehlt der Programmordner, wird er
/// unter dem Heimordner gesucht, höchstens so lange wie die Frist der Einstellungen
/// (Standard 20 s): Hängt die Nextcloud, geht das Laden ohne Programmordner weiter, und
/// der dritte Wert ist der Hinweis dafür. `true`, wenn es die Datei noch nicht gab
/// (erster Start). Eine kaputte Datei ist `Err` (R35).
fn einstellungen_laden(
    datei: &Path,
    heim: Option<&Path>,
) -> (Result<AppEinstellungen, String>, bool, Option<String>) {
    einstellungen_laden_mit(datei, heim, programmordner_suchen)
}

/// [`einstellungen_laden`] mit austauschbarer Suche (für Tests mit hängender Nextcloud).
fn einstellungen_laden_mit(
    datei: &Path,
    heim: Option<&Path>,
    suche: impl FnOnce(&Path) -> Option<PathBuf> + Send + 'static,
) -> (Result<AppEinstellungen, String>, bool, Option<String>) {
    let erster_start = !datei.exists();
    let mut hinweis = None;
    let ergebnis = einstellungen::laden(datei)
        .map(|mut e| {
            if e.programmordner.is_none()
                && let Some(heim) = heim
            {
                let heim = heim.to_path_buf();
                let frist = Duration::from_secs(e.frist_s.max(1));
                match mit_frist_ergebnis(frist, move || suche(&heim)) {
                    Ok(ordner) => e.programmordner = ordner,
                    Err(fehler) => {
                        hinweis = Some(match fehler {
                            FristFehler::Abgelaufen => trf!(
                                "Die Python-App wurde nicht gefunden: Die Suche antwortet nicht (nach {} s), der Speicherort reagiert nicht. Den Programmordner in den Einstellungen wählen.", "The Python app was not found: the search is not responding (after {} s), the storage location does not react. Choose its program folder in the settings.",
                                frist.as_secs()
                            ),
                            FristFehler::Abgestuerzt => tr!("Die Suche nach der Python-App ist abgestürzt. Den Programmordner in den Einstellungen wählen.", "The search for the Python app crashed. Choose its program folder in the settings.").into(),
                        });
                    }
                }
            }
            e
        })
        .map_err(|e| e.to_string());
    (ergebnis, erster_start, hinweis)
}

/// Text, wenn das Bild mit Kontrast nicht kommt: Frist abgelaufen (Nextcloud hängt) und
/// Absturz der Rechnung sind verschieden (Task-21-Durchsicht e).
pub fn kontrast_fehler(fehler: FristFehler, frist_s: u64) -> String {
    match fehler {
        FristFehler::Abgelaufen => {
            trf!(
                "Das Foto kommt nicht (nach {frist_s} s) – der Speicherort antwortet nicht.",
                "The photo is not arriving (after {frist_s} s) – the storage location is not responding."
            )
        }
        FristFehler::Abgestuerzt => tr!(
            "Das Rechnen des Kontrasts ist abgestürzt.",
            "Computing the contrast crashed."
        )
        .into(),
    }
}

/// Beim Tippen in „Eintragen“.
pub const TEXT_STEHT_FEST: sprache::Wort = sprache::Wort::neu(
    "In „Eintragen“ bleibt der Text, wie er ist. Ändern kannst du ihn in „Abschreiben“ und „Prüfen“.",
    "In “Add entries” the text stays as it is. You can change it in “Transcribe” and “Review”.",
);

/// Höhe von Titelzeile und Moduszeile in „Seiten“ samt Linien.
const LEISTEN_HOEHE: f32 = shell::LEISTE_HOEHE + crate::band::HOEHE_SEITEN + 2.0;
/// Breite der Vorschau-Karte rechts neben der Kartenliste (`seiten::ansicht`).
const VORSCHAU_SPALTE: f32 = 340.0;

/// Sichtbarer Teil der Kartenliste (Höhe, Breite), geschätzt aus der Fenstergröße.
fn karten_ausschnitt(fenster: Size) -> (f32, f32) {
    (
        (fenster.height - LEISTEN_HOEHE).max(0.0),
        if fenster.width < seiten::OHNE_VORSCHAU {
            fenster.width
        } else {
            (fenster.width - VORSCHAU_SPALTE).max(0.0)
        },
    )
}

/// Fensterereignisse: Größe beim Öffnen und bei Änderung, Lage, Skalierungsfaktor.
fn fenster_ereignis(ereignis: Event, _status: event::Status, id: window::Id) -> Option<Message> {
    let art = match ereignis {
        Event::Window(window::Event::Opened { size, .. } | window::Event::Resized(size)) => {
            FensterArt::Groesse(size)
        }
        Event::Window(window::Event::Rescaled(f)) => FensterArt::Skalierung(f),
        Event::Window(window::Event::Moved(p)) => FensterArt::Ort(p),
        _ => return None,
    };
    Some(Message::Fenster(id, art))
}

/// Text der bleibenden Meldung zu kaputten Einstellungen (R35).
fn kaputt_text(fehler: &str) -> String {
    trf!(
        "{fehler}. Lesepult speichert keine Einstellungen, bis die Datei repariert ist.",
        "{fehler}. Lesepult does not save any settings until the file is repaired."
    )
}

/// Kanonischer Pfad (Regel R36), bei Fehler der gegebene. Dateizugriff: nur in
/// `blockierend`. `dunce` statt `std`: Unter Windows liefert `std` die Form `\\?\C:\…`,
/// die der Explorer nicht öffnet und die niemand lesen will; wie `Path.resolve()` in Python.
pub(crate) fn kanonisch(p: &Path) -> PathBuf {
    dunce::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

const ARBEITSKOPIE_FEHLT: sprache::Wort = sprache::Wort::neu(
    "Arbeitskopie fehlt – sie wird aus dem Originalfoto angelegt …",
    "Working copy missing – creating it from the original photo …",
);

/// Im Kartenmodus werden vor dem ersten Scrollen die Vorschauen der ersten so vielen
/// sichtbaren Karten geladen; danach die im gescrollten Ausschnitt.
const KARTEN_VORSCHAUEN: usize = 24;

/// Längste Seite, die die Foto-Ansicht decodiert (wie die Arbeitskopie, ort.py:288).
const ARBEITSKOPIE_SEITE: u32 = 1800;

/// Schlüssel, Bild (`None`: schon im Bildspeicher) und, wenn die Kopie ungeprüft ist, der
/// Grund (R102).
type GeladeneKopie = (Schluessel, Option<Bild>, Option<String>);

/// Steht statt des Fotos, wenn es länger als die Frist braucht.
pub const FOTO_DAUERT: sprache::Wort = sprache::Wort::neu(
    "Das Foto wird noch geholt – der Speicherort ist langsam. Es erscheint dann von selbst.",
    "The photo is still being fetched – the storage location is slow. It will appear by itself.",
);
/// Steht statt des Fotos, solange zu viele Zugriffe hängen ([`HAENGEND_GRENZE`]).
const FOTO_GEDROSSELT: sprache::Wort = sprache::Wort::neu(
    "Das Foto kommt nicht: der Speicherort antwortet nicht",
    "The photo is not arriving: the storage location is not responding",
);

/// Arbeitskopie der Seite für die Foto-Ansicht (läuft in [`mit_nachzuegler`], also mit Frist):
/// `Ok(None)`, wenn die Datei fehlt; ist sie mit ihrer Änderungszeit unter `bekannt`
/// (schon im Bildspeicher), kein Decodieren (`Some((Schlüssel, None))`); sonst decodiert,
/// höchstens [`ARBEITSKOPIE_SEITE`] Pixel (nie das Original).
fn arbeitskopie_laden(
    projekt: &Projekt,
    seite: &Seite,
    bekannt: Vec<Schluessel>,
    frist: Duration,
) -> Result<Option<GeladeneKopie>, String> {
    // Task 25n: die Kopie passend zur Drehung der Seite, gelesen unter ihrer Sperre
    bilder::arbeitskopie_zeigen(projekt, seite, frist / 2, |pfad, ungeprueft| {
        let ungeprueft = ungeprueft.map(str::to_owned);
        if !pfad.is_file() {
            return Ok(None);
        }
        let mtime = std::fs::metadata(pfad).and_then(|m| m.modified()).ok();
        let schluessel = Schluessel {
            pfad: pfad.to_path_buf(),
            mtime,
        };
        if bekannt.contains(&schluessel) {
            return Ok(Some((schluessel, None, ungeprueft)));
        }
        let bild = bilder::bild_laden_hoechstens(&schluessel.pfad, ARBEITSKOPIE_SEITE)?;
        let (breite, hoehe) = (bild.width(), bild.height());
        let bild = iced::widget::image::Handle::from_rgba(breite, hoehe, bild.into_raw());
        Ok(Some((
            schluessel,
            Some(Bild {
                bild,
                breite,
                hoehe,
            }),
            ungeprueft,
        )))
    })
}

/// Vorschau einer Seite (läuft in `blockierend`, mit Frist): Arbeitskopie (fehlt sie,
/// wird sie aus dem Originalfoto angelegt, wie `pruefen.bild`), Änderungszeit; stimmt der
/// Schlüssel mit `bekannt` überein, kein Decodieren (`None`), sonst verkleinert auf
/// [`VORSCHAU_GROESSE`]. Die Arbeitskopie ist schon aufrecht (EXIF beim Anlegen).
fn vorschau_laden(
    projekt: &Projekt,
    seite: &Seite,
    bekannt: Option<Schluessel>,
    frist: Duration,
) -> Result<(Schluessel, Option<Bild>), String> {
    bilder::arbeitskopie_pfad(projekt, seite).ok_or_else(|| bilder::keine_kopie(seite))?;
    bilder::arbeitskopie_ergaenzen(projekt, seite)?;
    bilder::arbeitskopie_zeigen(projekt, seite, frist / 2, |pfad, _| {
        let mtime = std::fs::metadata(pfad).and_then(|m| m.modified()).ok();
        let schluessel = Schluessel {
            pfad: pfad.to_path_buf(),
            mtime,
        };
        if bekannt.as_ref() == Some(&schluessel) {
            return Ok((schluessel, None));
        }
        let gross = bilder::bild_laden(&schluessel.pfad)?;
        let klein = bilder::vorschau(&gross, VORSCHAU_GROESSE);
        let (breite, hoehe) = (klein.width(), klein.height());
        let bild = iced::widget::image::Handle::from_rgba(breite, hoehe, klein.into_raw());
        Ok((
            schluessel,
            Some(Bild {
                bild,
                breite,
                hoehe,
            }),
        ))
    })
}

/// Prüft einen Projektordner (läuft in `blockierend`, mit Frist): kanonischer Pfad
/// (R36), Projekt aus dem Ordner, Seitendateien und Konfliktkopien. Kennt die Python-App
/// das Projekt (gleicher kanonischer Pfad), gelten ihr Name, ihre Fotos und ihr
/// Arbeitsordner, sonst `<arbeit_wurzel>/<Ordnername>`; ein in Lesepult gewählter Fotoordner
/// (`fotos`, Schlüssel: kanonischer Datenordner) geht vor; `arbeit` (nur Tests) geht vor.
/// Ein fehlender Ordner, eine kaputte `projekt.json` und ein Ordner ohne Seiten sind
/// Fehler.
pub(crate) fn projekt_pruefen(
    gegeben: PathBuf,
    python: Vec<Projekt>,
    fotos: BTreeMap<String, PathBuf>,
    arbeit_wurzel: PathBuf,
    arbeit: Option<PathBuf>,
    frist: Duration,
) -> Result<Box<Geoeffnet>, OeffnenFehler> {
    let ergebnis = mit_frist_ergebnis(frist, move || -> Result<Geoeffnet, OeffnenFehler> {
        if !gegeben.exists() {
            return Err(OeffnenFehler::Fehlt);
        }
        let daten = kanonisch(&gegeben);
        if !daten.is_dir() {
            return Err(OeffnenFehler::Ungueltig(trf!(
                "„{}“ ist kein Ordner.",
                "“{}” is not a folder.",
                gegeben.display()
            )));
        }
        let bekannt = python.into_iter().find(|p| p.daten == daten);
        let arbeit = match (arbeit, &bekannt) {
            (Some(a), _) => a,
            (None, Some(p)) => p.arbeit.clone(),
            (None, None) => arbeit_wurzel.join(
                daten
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "projekt".into()),
            ),
        };
        let ungueltig = |e: Fehler| OeffnenFehler::Ungueltig(fehler_text(e));
        let gewaehlt = fotos.get(&*daten.to_string_lossy()).map(PathBuf::as_path);
        let projekt = match bekannt {
            Some(b) => {
                ort::projekt_mit_namen(&b.name, &daten, gewaehlt.or(b.fotos.as_deref()), &arbeit)
            }
            None => ort::projekt_aus_ordner(&daten, gewaehlt, &arbeit),
        }
        .map_err(ungueltig)?;
        let seiten = ort::seitendateien(&projekt).map_err(ungueltig)?;
        if seiten.is_empty() {
            return Err(OeffnenFehler::Ungueltig(trf!(
                "In „{}“ liegen keine Seiten. Ein Projekt ist der Ordner mit den Abschriften (.json).",
                "There are no pages in “{}”. A project is the folder that holds the transcriptions (.json).",
                gegeben.display()
            )));
        }
        let konfliktkopien = ort::konfliktkopien(&projekt);
        Ok((projekt, seiten, konfliktkopien))
    });
    match ergebnis {
        Ok(r) => r.map(Box::new),
        Err(FristFehler::Abgelaufen) => Err(OeffnenFehler::Frist),
        Err(FristFehler::Abgestuerzt) => Err(OeffnenFehler::Ungueltig(
            tr!("Öffnen ist abgestürzt.", "Opening crashed.").into(),
        )),
    }
}

/// Fehlertext ohne Vorspann der Fehlerart („projekt.json nicht lesbar: …“).
fn fehler_text(e: Fehler) -> String {
    match e {
        Fehler::Ungueltig(t) => t,
        e => e.to_string(),
    }
}

/// Zeigt den Ordner im Dateimanager, eine Adresse im Browser (läuft in `blockierend`).
pub(crate) fn ordner_zeigen(ordner: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let programm = "open";
    #[cfg(target_os = "windows")]
    let programm = "explorer";
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let programm = "xdg-open";
    let status = std::process::Command::new(programm)
        .arg(ordner)
        .status()
        .map_err(|e| e.to_string())?;
    // Der Explorer meldet auch bei Erfolg einen Fehlercode.
    if status.success() || cfg!(target_os = "windows") {
        Ok(())
    } else {
        Err(trf!(
            "{programm} endete mit {status}",
            "{programm} ended with {status}"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn haengende_suche_laedt_ohne_programmordner_mit_hinweis() {
        let dir = tempfile::tempdir().unwrap();
        let datei = dir.path().join("einstellungen.json");
        AppEinstellungen {
            frist_s: 1,
            ..AppEinstellungen::default()
        }
        .speichern(&datei)
        .unwrap();
        let start = std::time::Instant::now();
        let (e, erster, hinweis) = einstellungen_laden_mit(&datei, Some(dir.path()), |_| {
            std::thread::sleep(Duration::from_secs(4));
            Some(PathBuf::from("zu-spaet"))
        });
        assert!(
            start.elapsed() < Duration::from_secs(3),
            "wartet nicht ewig"
        );
        assert!(!erster);
        assert_eq!(e.unwrap().programmordner, None);
        assert!(hinweis.unwrap().contains("antwortet nicht"));
    }

    #[test]
    fn schnelle_suche_ohne_hinweis() {
        let dir = tempfile::tempdir().unwrap();
        let datei = dir.path().join("einstellungen.json");
        let (e, erster, hinweis) = einstellungen_laden_mit(&datei, Some(dir.path()), |_| {
            Some(PathBuf::from("programm"))
        });
        assert!(erster);
        assert_eq!(e.unwrap().programmordner, Some(PathBuf::from("programm")));
        assert_eq!(hinweis, None);
    }
}
