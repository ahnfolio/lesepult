//! Zusätze (Module) eines Projekts: Trait, Registry und Werkzeug-Filter.
//!
//! Alles Dickert-Spezielle steckt in Zusätzen. Der Kern fragt nie nach dem Projektmuster,
//! sondern nur, welche Zusätze eingeschaltet sind ([`fuer_projekt`]). Die vier Zusätze
//! füllen Task 28 bis 31.

use std::collections::BTreeMap;

use iced::widget::canvas;
use iced::{Color, Element, Task};
use lesepult_kern::auszeichnung::Teil;
use lesepult_kern::export::Exportformat;
use lesepult_kern::nachschlagen::{Ebene, Nachschlag, Schreiber};
use lesepult_kern::seite::Seite;
use lesepult_kern::zeilenmodell::FormatArt;
use lesepult_kern::zusatz::{ProjektZusaetze, ZusatzId};

use crate::app::{Message, Workspace};
use crate::foto::Abbildung;
use crate::inspektor::InspektorReiter;

pub mod bildausschnitte;
pub mod eintraege;
mod eintrag_karte;
pub mod ki_lesung;
pub mod kontext;
pub mod uebernehmen;
pub mod zeichenkatalog;

use kontext::{Kontext, KontextMut};

/// Ebene, auf der ein Zusatz ein Feld in die Seite schreibt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeldEbene {
    Seite,
    Zeile,
    Stelle,
    Eintrag,
}

/// Ein Feld, das ein Zusatz in der Seite führt (bleibt auch erhalten, wenn er aus ist).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Feld {
    pub ebene: FeldEbene,
    pub name: &'static str,
}

/// Ein Werkzeug im Band (Gruppe „Zusätze“, Task 25o).
#[derive(Debug, Clone)]
pub struct Werkzeug {
    /// Symbol (`gestalt::symbole`).
    pub pfad: &'static str,
    pub name: &'static str,
    /// Tooltip.
    pub hinweis: &'static str,
    /// In diesen Workspaces ist das Werkzeug zu sehen.
    pub workspaces: &'static [Workspace],
    pub nachricht: Option<Message>,
}

/// Ein Reiter des Inspektors.
pub struct InspektorTab<'a> {
    pub titel: String,
    /// Aus [`gestalt::symbole`] oder [`gestalt::pfad`].
    pub symbol: &'static str,
    pub inhalt: Element<'a, Message>,
}

/// Ein Formatknopf im Band (Gruppe „Zusätze“) und in der Mini-Leiste.
#[derive(Debug, Clone)]
pub struct Formatknopf {
    pub art: FormatArt,
    /// Symbol im Band (`gestalt::symbole`).
    pub symbol: &'static str,
    /// Wort im Band.
    pub wort: &'static str,
    /// Beschriftung mit Zeichen (die Mini-Leiste zeigt das erste Wort davon).
    pub muster: &'static str,
    pub hinweis: &'static str,
    pub in_minileiste: bool,
}

/// Eine Zahl, die ein Zusatz je Seite beiträgt (Seitenübersicht, Vorschau-Karte), etwa
/// die ungelesenen Kurzschrift-Platzhalter „∿ 3“ des Zusatzes Bildausschnitte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeitenZahl {
    /// Zeichen vor der Zahl.
    pub zeichen: &'static str,
    pub zahl: u32,
    /// Tooltip.
    pub hinweis: &'static str,
}

/// Format, das ein Zusatz einem Textstück der Abschrift-Liste gibt (über die Formate des
/// Kerns gelegt): etwa „aus Kurzschrift gelesen“ kursiv blau, „∿“ violett.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ZeilenStil {
    pub farbe: Option<Color>,
    pub grund: Option<Color>,
    pub kursiv: bool,
}

/// Was ein Zusatz für seinen Beitrag zum Nachschlagen (Task 32) außer dem Kontext sieht:
/// die gelesenen Seiten des Projekts (die offene so, wie sie gerade ist) und die Schreiber
/// aus `schreiber.json`. Nur lesen; läuft in `update`, nie in `view`.
#[derive(Debug, Clone, Copy)]
pub struct NachschlagQuelle<'a> {
    /// (`rel`, Seite) in der Reihenfolge der Seitenübersicht.
    pub bestand: &'a [(&'a str, &'a Seite)],
    pub schreiber: &'a [Schreiber],
}

/// Nachrichten der Zusätze, je Zusatz eine Gruppe.
#[derive(Debug, Clone)]
pub enum ZusatzNachricht {
    KiLesung(ki_lesung::Nachricht),
    Bildausschnitte(bildausschnitte::Nachricht),
    Zeichenkatalog(zeichenkatalog::Nachricht),
    Eintraege(eintraege::Nachricht),
}

impl ZusatzNachricht {
    /// Der Zusatz, für den die Nachricht bestimmt ist.
    pub fn id(&self) -> ZusatzId {
        match self {
            ZusatzNachricht::KiLesung(_) => ZusatzId::KiLesung,
            ZusatzNachricht::Bildausschnitte(_) => ZusatzId::Bildausschnitte,
            ZusatzNachricht::Zeichenkatalog(_) => ZusatzId::Zeichenkatalog,
            ZusatzNachricht::Eintraege(_) => ZusatzId::Eintraege,
        }
    }

    /// Ändert die Nachricht die offene Seite aus dem Inspektor? Dann übernimmt die App vorher
    /// die offene Zeile (commit-first, wie jede Inspektor-Änderung, Task 27).
    pub fn aendert_seite(&self) -> bool {
        match self {
            ZusatzNachricht::KiLesung(n) => matches!(n, ki_lesung::Nachricht::GrundGeaendert(_)),
            ZusatzNachricht::Zeichenkatalog(n) => matches!(
                n,
                zeichenkatalog::Nachricht::ZeichenGewaehlt(_)
                    | zeichenkatalog::Nachricht::ZeichenEntfernen
            ),
            ZusatzNachricht::Bildausschnitte(n) => n.aendert_seite(),
            ZusatzNachricht::Eintraege(n) => n.aendert_seite(),
        }
    }

    /// Kommt die Änderung aus „Übernehmen als“ in der Spiegelseite? Dann zeigt die App den Reiter
    /// des Zusatzes.
    pub fn uebernimmt(&self) -> bool {
        matches!(
            self,
            ZusatzNachricht::Eintraege(eintraege::Nachricht::Uebernehmen { .. })
        )
    }

    /// Ist die Änderung ein eigener Rückgängig-Schritt (ein Klick, eine Wahl), auch wenn
    /// kurz davor eine Änderung mit derselben Beschreibung lief? Tippen in ein Feld gehört
    /// nicht dazu (es bündelt sich wie überall, `verlauf::BUENDEL`).
    /// Eine Nachricht, die eine Arbeit im Hintergrund zurückschickt (kein Klick des
    /// Nutzers), etwa das gelesene Glossar.
    pub fn hintergrund(&self) -> bool {
        matches!(
            self,
            ZusatzNachricht::Zeichenkatalog(zeichenkatalog::Nachricht::GlossarGeladen(_))
        )
    }

    /// D-I3/F-I1: Bindet das Ergebnis einer Hintergrundarbeit des Zusatzes an seinen Tab
    /// (`Message::ZusatzVon`): es landet nie im gerade aktiven Tab und gilt nicht als
    /// Nutzeraktion (R81).
    pub fn an_tab(tab: u64, task: Task<Message>) -> Task<Message> {
        task.map(move |m| match m {
            Message::Zusatz(n) if n.hintergrund() => Message::ZusatzVon { tab, n },
            m => m,
        })
    }

    pub fn eigener_schritt(&self) -> bool {
        match self {
            ZusatzNachricht::KiLesung(_) => false,
            ZusatzNachricht::Zeichenkatalog(n) => matches!(
                n,
                zeichenkatalog::Nachricht::ZeichenGewaehlt(_)
                    | zeichenkatalog::Nachricht::ZeichenEntfernen
            ),
            ZusatzNachricht::Bildausschnitte(n) => n.aendert_seite(),
            ZusatzNachricht::Eintraege(n) => n.eigener_schritt(),
        }
    }
}

/// Ein Zusatz. Außer `id`, `name` und `update` haben alle Methoden eine leere
/// Standardumsetzung.
///
/// Die Ansichten (`inspektor`, `inspektor_abschnitt`, `einstellungen`, `ansicht`) leben so
/// lange wie der Kontext (`'a`): Ein Zusatz darf in ihnen aus Projekt und Seite borgen.
pub trait Zusatz: std::fmt::Debug {
    fn id(&self) -> ZusatzId;
    fn name(&self) -> &'static str;
    fn felder(&self) -> &'static [Feld] {
        &[]
    }
    fn werkzeuge(&self, _k: &Kontext<'_>) -> Vec<Werkzeug> {
        vec![]
    }
    fn inspektor<'a>(&'a self, _k: &Kontext<'a>) -> Option<InspektorTab<'a>> {
        None
    }
    fn inspektor_abschnitt<'a>(
        &'a self,
        _reiter: InspektorReiter,
        _k: &Kontext<'a>,
    ) -> Option<Element<'a, Message>> {
        None
    }
    /// „Übernehmen als“ im Kontextmenü der Spiegelseite: wohin der markierte Text kann.
    fn uebernehmen<'a>(
        &'a self,
        _k: &Kontext<'a>,
        _ziel: Option<&uebernehmen::Ziel>,
    ) -> Option<Element<'a, Message>> {
        None
    }
    /// Was die Taste `griff` in dieser Auswahl tut.
    fn uebernehmen_taste(
        &self,
        _k: &Kontext<'_>,
        _ziel: Option<&uebernehmen::Ziel>,
        _griff: uebernehmen::Griff,
    ) -> Option<Message> {
        None
    }
    fn kontextknoepfe(&self, _k: &Kontext<'_>) -> Vec<Formatknopf> {
        vec![]
    }
    fn einstellungen<'a>(&'a self, _k: &Kontext<'a>) -> Option<Element<'a, Message>> {
        None
    }
    fn ansicht<'a>(&'a self, _k: &Kontext<'a>) -> Option<Element<'a, Message>> {
        None
    }
    /// Zahlen je Seite für die Seitenübersicht (reine Rechnung auf der gelesenen Seite,
    /// läuft in `view`, also ohne Dateizugriff).
    fn seiten_zahlen(&self, _seite: &Seite) -> Vec<SeitenZahl> {
        vec![]
    }
    /// Format eines Textstücks der Abschrift-Liste (reine Rechnung, läuft in `view`).
    /// `None` = der Zusatz gibt dem Stück nichts. Der Kern zeigt die Platzhalter `∿`
    /// immer; nur ihr Aussehen kommt von hier.
    fn zeilen_format(&self, _teil: &Teil) -> Option<ZeilenStil> {
        None
    }
    /// Zeichnet die Ebene des Zusatzes über das Foto (nach Zeilenmarkierung und Marken).
    /// `abbildung` rechnet Bild-Bruchteile und Bildpunkte in Feldpunkte um.
    fn foto_ebene(&self, _k: &Kontext<'_>, _frame: &mut canvas::Frame, _abbildung: &Abbildung) {}
    /// ⇧+Ziehen im Foto (Regel R5): Der Rahmen `[x0, y0, x1, y1]` (Bild-Bruchteile,
    /// geordnet, auf 0–1 geklemmt) geht zuerst an die Zusätze. Hat ein Zusatz gerade eine
    /// Bildausschnitt-Auswahl (etwa „Wortbild einrahmen“), nimmt er ihn und gibt
    /// `Some(Task)` zurück; `None` heißt „nicht genommen“, dann bekommt die gewählte
    /// unsichere Stelle den Kasten (Kern). Task 31 setzt das für Bildausschnitte um.
    fn foto_rahmen(&mut self, _k: &mut KontextMut<'_>, _rahmen: [f64; 4]) -> Option<Task<Message>> {
        None
    }
    /// ⇧ halten + Nachfahren im Foto: die nachgefahrenen Punkte (Bild-Bruchteile, noch nicht
    /// ausgedünnt). Wie [`Zusatz::foto_rahmen`]: `Some(Task)` = genommen.
    fn foto_umriss(
        &mut self,
        _k: &mut KontextMut<'_>,
        _punkte: &[[f64; 2]],
    ) -> Option<Task<Message>> {
        None
    }
    /// Ein Rahmen, den der Zusatz gerade mit Anfassern anpassen lässt (Bild-Bruchteile);
    /// das Foto zeigt die acht Anfasser und meldet einen Zug daran über
    /// [`Zusatz::foto_ziehen`] und [`Zusatz::foto_ziehen_ende`].
    fn foto_anpassen(&self, _k: &Kontext<'_>) -> Option<[f64; 4]> {
        None
    }
    /// Nachricht für einen Zug am Rahmen aus [`Zusatz::foto_anpassen`]: `griff` und der
    /// Weg seit dem Druck (Bruchteile).
    fn foto_ziehen(&self, _griff: crate::rahmen::Griff, _weg: [f64; 2]) -> Option<Message> {
        None
    }
    /// Nachricht beim Loslassen nach einem Zug ([`Zusatz::foto_ziehen`]).
    fn foto_ziehen_ende(&self) -> Option<Message> {
        None
    }
    /// Was dieser Zusatz mit ⇧+Ziehen einrahmen kann („ein Wortbild“); steht in der
    /// Meldung, wenn ⇧+Ziehen kein Ziel hat. `None` = nichts.
    fn foto_rahmen_ziel(&self) -> Option<&'static str> {
        None
    }
    /// Läuft einmal, wenn das Projekt geöffnet ist: Hintergrundarbeit des Zusatzes (etwa
    /// eine Datei des Projekts lesen, über `task::blockierend` mit der Frist `frist`).
    fn start(&mut self, _k: &Kontext<'_>, _frist: std::time::Duration) -> Task<Message> {
        Task::none()
    }
    fn update(&mut self, n: ZusatzNachricht, k: &mut KontextMut<'_>) -> Task<Message>;
    fn exportformate(&self) -> Vec<Box<dyn Exportformat>> {
        vec![]
    }
    /// Einträge, die der Zusatz zum Nachschlagen beiträgt (nur lesen, nie gespeichert),
    /// je Ebene. Eine Schreiber-Ebene mit leerer id (`Ebene::Schreiber("")`) heißt: Seiten
    /// ohne zugeordneten Schreiber.
    fn nachschlagen(
        &self,
        _k: &Kontext<'_>,
        _q: &NachschlagQuelle<'_>,
    ) -> Vec<(Ebene, Vec<Nachschlag>)> {
        vec![]
    }
    fn nach_wortaenderung(&mut self, _k: &mut KontextMut<'_>, _alt: &str, _neu: &str) {}
    fn nach_neunummerierung(&mut self, _k: &mut KontextMut<'_>, _zuordnung: &BTreeMap<i64, i64>) {}
}

/// Alle Zusätze in fester Reihenfolge: KI-Lesung, Bildausschnitte, Zeichenkatalog, Einträge,
/// Diktat.
pub fn alle() -> Vec<Box<dyn Zusatz>> {
    vec![
        Box::new(ki_lesung::KiLesung::default()),
        Box::new(bildausschnitte::Bildausschnitte::default()),
        Box::new(zeichenkatalog::Zeichenkatalog::default()),
        Box::new(eintraege::Eintraege::default()),
        Box::new(crate::diktat::DiktatZusatz),
    ]
}

/// Die eingeschalteten Zusätze eines Projekts, in der Reihenfolge von [`alle`]. Das Diktat ist
/// immer dabei, auch wenn „diktat“ nicht in `projekt.json` steht.
/// Bildausschnitte bekommen die Arten aus `projekt.json` „zusatz“ › „bildausschnitte“.
pub fn fuer_projekt(p: &ProjektZusaetze) -> Vec<Box<dyn Zusatz>> {
    alle()
        .into_iter()
        .filter(|z| z.id() == ZusatzId::Diktat || p.ein.contains(&z.id()))
        .map(|z| -> Box<dyn Zusatz> {
            if z.id() == ZusatzId::Bildausschnitte {
                Box::new(bildausschnitte::Bildausschnitte::mit_konfig(&p.konfig))
            } else {
                z
            }
        })
        .collect()
}

/// Die Werkzeuge der übergebenen (eingeschalteten) Zusätze, die im aktuellen Workspace
/// zu sehen sind.
pub fn werkzeuge_fuer(zusaetze: &[Box<dyn Zusatz>], k: &Kontext<'_>) -> Vec<Werkzeug> {
    zusaetze
        .iter()
        .flat_map(|z| z.werkzeuge(k))
        .filter(|w| w.workspaces.contains(&k.workspace))
        .collect()
}
