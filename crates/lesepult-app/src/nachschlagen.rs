//! Inspektor, Reiter „Nachschlagen“ (Task 32): das Nachschlagewerk des Kerns
//! ([`lesepult_kern::nachschlagen`]) auf drei Ebenen.
//!
//! * Oben **„Zum Wort“**: die Einträge zum Wort an der Schreibmarke der Spiegelseite (oder
//!   der Auswahl darin) bzw. zum Wort der gewählten Stelle ([`anfrage`], [`zum_wort`]).
//!   Darunter das Suchfeld und die Ebenen als Abschnitte „Schreiber: <Name>“ (die Schreiber
//!   der offenen Seite), „Projekt“ und „Alle Projekte“ ([`ebenen_sichtbar`]).
//! * **„+ Eintrag“** (Strg/Cmd+L, `Message::NachschlagNeu`) legt einen Entwurf aus der
//!   Auswahl bzw. dem Wort der Stelle an, mit der Fundstelle als Beleg, Ebene „Projekt“
//!   (wählbar). Gespeichert wird mit „Fertig“ oder Enter, im Hintergrund über
//!   `nachschlagen::speichern` (eine Datei je Eintrag, `stand`-Prüfung: ein inzwischen
//!   anderswo geänderter Eintrag wird nie überschrieben, sondern gemeldet mit „Neu laden“).
//! * **Laden** im Hintergrund je Ebene (`task::blockierend`, Frist des Projekts): beim
//!   Öffnen des Projekts die Projekt-Ebene, `schreiber.json` und der Ordner „Alle
//!   Projekte“ (Einstellung `nachschlagewerk`, sonst in der Nextcloud gesucht); die Ebene
//!   eines Schreibers, sobald eine Seite von ihm offen ist. Fehler stehen je Ebene (und je
//!   unlesbarer Datei, R29) im Abschnitt; die anderen Ebenen bleiben nutzbar. Ohne Ordner
//!   für alle Projekte: Hinweis mit „Ordner wählen …“.
//! * **Beiträge der Zusätze** (`Zusatz::nachschlagen`): der Zeichenkatalog liefert die
//!   Glossarzeichen (Projekt), Bildausschnitte die von Menschen gelesenen Wortbilder
//!   (Schreiber). Sie werden nur gelesen, nie gespeichert, und in `update` gerechnet, nie
//!   in `view`.
//! * **Schreiber dieser Seite** im Reiter „Seite“ ([`schreiber_abschnitt`]): Wahl des
//!   Schreibers, „bis Seite …“ legt einen Bereich an, „Neuer Schreiber …“.
//!
//! **Kurzschrift liest nur ein Mensch (R85):** An einer Kurzschrift-Stelle wird die Lesung
//! der Maschine weder gezeigt noch gesucht noch in einen neuen Eintrag übernommen;
//! nachgeschlagen wird dort nur über die Lesung eines Menschen (Regel des Kerns,
//! `menschliche_lesung`) oder ein vom Menschen gewähltes Glossarzeichen (R80).
//!
//! **Bilddateien** eines Eintrags (`bild.datei`) werden nur gelesen, wenn sie innerhalb der
//! Wurzel ihrer Ebene liegen (`nachschlagen::bild_pfad`); sonst steht der Grund da.

use std::collections::BTreeMap;
use std::ops::Range;
use std::path::PathBuf;
use std::time::Duration;

use gestalt::{halbfett, hinweis, info, pfad, stil, symbol};
use iced::widget::image::Handle;
use iced::widget::{
    Column, Row, button, column, container, image, pick_list, row, space, text, text_input,
};
use iced::{Alignment, Element, Length, Rectangle, Task};
use lesepult_kern::auszeichnung::ohne_auszeichnung;
use lesepult_kern::datei::{FristFehler, mit_frist_ergebnis};
use lesepult_kern::einstellungen::AppEinstellungen;
use lesepult_kern::ids::neue_id;
use lesepult_kern::kurzschrift::{ist_kurz_u, kurz_stellen};
use lesepult_kern::nachschlagen::{
    self as kern, Ebene, Geladen, Nachschlag, Schreiber, aus_auswahl, bild_pfad,
    menschliche_lesung, schreiber_der_seite, wurzel,
};
use lesepult_kern::satz::kurzschrift_bereiche;
use lesepult_kern::seite::Seite;
use lesepult_kern::speichern::SpeicherFehler;
use lesepult_kern::unsicher::zeilenmodell_lesen;
use lesepult_kern::zeilenmodell::FormatArt;
use serde_json::{Map, Value, json};

use crate::app::{App, Message, Workspace};
use crate::inspektor::{
    InspektorReiter, abschnitte, aktiver, gewaehlte_zeile, sichtbar, spalte, ueberschrift,
};
use crate::projekt::ProjektTab;
use crate::pruefen::OffeneSeite;
use crate::task::blockierend;
use crate::zusaetze::NachschlagQuelle;
use crate::zusaetze::kontext::Kontext;

/// Hinweis der Ebene „Alle Projekte“ ohne Ordner.
pub const OHNE_ORDNER: sprache::Wort = sprache::Wort::neu(
    "Kein Ordner für alle Projekte",
    "No folder for all projects",
);
/// Knopf dazu.
pub const ORDNER_WAEHLEN: sprache::Wort = sprache::Wort::neu("Ordner wählen …", "Choose folder …");
/// Tooltip dazu.
pub const ORDNER_TIPP: sprache::Wort = sprache::Wort::neu(
    "Einträge für alle Projekte (etwa lateinische Begriffe) liegen in einem gemeinsamen Ordner, meist in der Nextcloud unter Ahnenforschung/Nachschlagewerk",
    "Entries for all projects (Latin terms, for example) are kept in a shared folder, usually in Nextcloud under Ahnenforschung/Nachschlagewerk",
);
/// Meldung, wenn „Fertig“ ohne Stichwort gedrückt wird.
pub const STICHWORT_FEHLT: sprache::Wort =
    sprache::Wort::neu("Erst ein Stichwort eintragen.", "Enter a headword first.");
/// Tooltip, wenn an einer Kurzschrift-Stelle nichts nachgeschlagen werden kann.
pub const KURZ_TIPP: sprache::Wort = sprache::Wort::neu(
    "Kurzschrift liest nur ein Mensch: nachgeschlagen wird erst mit einer Lesung oder einem gewählten Glossarzeichen",
    "Only a person reads shorthand: it is looked up only once there is a reading or a chosen glossary character",
);
/// Abschnitt „Schreiber“, wenn der Seite keiner zugeordnet ist.
pub const KEIN_SCHREIBER: sprache::Wort =
    sprache::Wort::neu("Kein Schreiber zugeordnet", "No scribe assigned");
/// Tooltip dazu.
pub const SCHREIBER_TIPP: sprache::Wort = sprache::Wort::neu(
    "Jeder Schreiber schreibt anders: seine Einträge gelten für die Seiten, die ihm zugeordnet sind (Reiter „Seite“)",
    "Every scribe writes differently: a scribe’s entries apply to the pages assigned to them (“Page” tab)",
);
/// Tooltip „Löschen“ eines Eintrags.
pub const LOESCHEN_TIPP: sprache::Wort = sprache::Wort::neu(
    "Den Eintrag als gelöscht markieren; die Datei bleibt, damit ein anderer Rechner ihn nicht wiederbelebt",
    "Mark the entry as deleted; the file remains so that another computer does not bring it back",
);
/// Tooltip der Ebene in der Karte.
pub const EBENE_TIPP: sprache::Wort = sprache::Wort::neu(
    "Wo der Eintrag gilt: für diesen Schreiber, dieses Projekt oder alle Projekte. Ein gespeicherter Eintrag zieht um (der alte wird als gelöscht markiert).",
    "Where the entry applies: for this scribe, this project or all projects. A saved entry moves (the old one is marked as deleted).",
);
/// Tooltip „bis Seite …“.
pub const BIS_TIPP: sprache::Wort = sprache::Wort::neu(
    "Ordnet dem Schreiber alle Seiten dieses Ordners von hier bis zur gewählten Seite zu",
    "Assigns to the scribe all pages of this folder from here to the chosen page",
);
/// Meldung, wenn die Ebene keinen Ordner hat.
pub const KEINE_WURZEL: sprache::Wort = sprache::Wort::neu(
    "Für diese Ebene gibt es keinen Ordner – der Eintrag ist nicht gespeichert.",
    "There is no folder for this level – the entry is not saved.",
);

/// Ein Feld eines Eintrags in der Karte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NachschlagFeld {
    Stichwort,
    /// Durch Komma getrennt.
    Schreibweisen,
    Art,
    Bedeutung,
    Notiz,
}

/// Die Art eines Eintrags, wie sie angezeigt wird. In der Datei (und auf Deutsch) steht das Wort
/// selbst; auf Englisch werden nur die bekannten Arten übersetzt, freie bleiben, wie sie sind.
fn art_anzeige(art: &str) -> &str {
    match art {
        "ausdruck" => tr!("ausdruck", "expression"),
        "abkuerzung" => tr!("abkuerzung", "abbreviation"),
        "zeichen" => tr!("zeichen", "sign"),
        "wortbild" => tr!("wortbild", "word image"),
        frei => frei,
    }
}

impl NachschlagFeld {
    fn titel(self) -> &'static str {
        match self {
            NachschlagFeld::Stichwort => tr!("Stichwort", "Headword"),
            NachschlagFeld::Schreibweisen => tr!("Schreibweisen", "Spellings"),
            NachschlagFeld::Art => tr!("Art", "Kind"),
            NachschlagFeld::Bedeutung => tr!("Bedeutung", "Meaning"),
            NachschlagFeld::Notiz => tr!("Notiz", "Note"),
        }
    }
}

/// Wie weit eine Ebene geladen ist.
#[derive(Debug, Clone, PartialEq)]
pub enum Ladezustand {
    Laedt,
    Fertig,
    /// Die Ebene ließ sich nicht lesen (Text für die Anzeige).
    Fehler(String),
    /// „Alle Projekte“ ohne Ordner.
    OhneOrdner,
}

/// Eine Ebene mit ihren Einträgen aus Dateien.
#[derive(Debug, Clone)]
pub struct EbenenStand {
    pub ebene: Ebene,
    pub zustand: Ladezustand,
    /// Auch gelöschte (Markierung); gezeigt werden sie nie.
    pub eintraege: Vec<Nachschlag>,
    /// id → `stand` der Datei (Erwartung des nächsten Speicherns).
    pub staende: BTreeMap<String, String>,
    /// Unlesbare Dateien (R29), Text für die Anzeige.
    pub fehler: Vec<String>,
}

impl EbenenStand {
    fn neu(ebene: Ebene, zustand: Ladezustand) -> EbenenStand {
        EbenenStand {
            ebene,
            zustand,
            eintraege: Vec::new(),
            staende: BTreeMap::new(),
            fehler: Vec::new(),
        }
    }
}

/// Der Eintrag, der gerade bearbeitet wird.
#[derive(Debug, Clone, PartialEq)]
pub struct Karte {
    pub ebene: Ebene,
    pub entwurf: Nachschlag,
    /// Noch nie gespeichert (auf dieser Ebene).
    pub neu: bool,
    /// Ungespeicherte Änderungen.
    pub geaendert: bool,
    /// Eingabe „Schreibweisen“ (durch Komma getrennt).
    pub schreibweisen: String,
    /// Wird gerade gespeichert.
    pub speichert: bool,
    /// Warum das letzte Speichern nicht ging.
    pub fehler: Option<String>,
    /// Umzug: der alte Eintrag (Ebene, Fassung) wird nach dem Speichern als gelöscht markiert.
    pub verschieben: Option<(Ebene, Nachschlag)>,
}

impl Karte {
    fn von(ebene: Ebene, entwurf: Nachschlag, neu: bool) -> Karte {
        Karte {
            schreibweisen: entwurf.schreibweisen.join(", "),
            ebene,
            entwurf,
            neu,
            geaendert: neu,
            speichert: false,
            fehler: None,
            verschieben: None,
        }
    }
}

/// Ein Speichervorgang im Hintergrund.
#[derive(Debug, Clone)]
struct Vorgang {
    ebene: Ebene,
    eintrag: Nachschlag,
    /// Danach diesen Eintrag (alte Ebene) als gelöscht markieren (Umzug).
    danach: Option<(Ebene, Nachschlag)>,
}

/// Wann die Beiträge der Zusätze neu zu rechnen sind.
type Schluessel = (usize, Option<(String, u64)>, Option<String>);

/// Zustand des Nachschlagens eines Projekt-Tabs.
#[derive(Debug, Default)]
pub struct Nachschlagen {
    /// Das Laden ist gestartet.
    pub aktiv: bool,
    pub ebenen: Vec<EbenenStand>,
    /// Ordner „Alle Projekte“ (sobald gefunden).
    pub alle_wurzel: Option<PathBuf>,
    /// Schreiber aus `schreiber.json`.
    pub schreiber: Vec<Schreiber>,
    schreiber_roh: Value,
    /// `stand` von `schreiber.json` (`""` ohne Datei); `None`, solange nicht gelesen.
    schreiber_stand: Option<String>,
    pub schreiber_fehler: Option<String>,
    schreiber_speichert: bool,
    /// Eingabe „Neuer Schreiber …“.
    pub schreiber_name: String,
    /// Suchfeld.
    pub suche: String,
    pub karte: Option<Karte>,
    unterwegs: BTreeMap<String, Vorgang>,
    /// Beiträge der Zusätze je Ebene.
    pub beitraege: Vec<(Ebene, Vec<Nachschlag>)>,
    schluessel: Option<Schluessel>,
    /// Der Reiter ist offen; der Reiter davor kommt beim Schließen zurück.
    zeigen: Option<InspektorReiter>,
    /// Alle Einträge je Ebene (Dateien ohne gelöschte, dann die Beiträge).
    gesamt: Vec<(Ebene, Vec<Nachschlag>)>,
    /// Bilddateien der Einträge (id → Bild oder warum es fehlt).
    pub bilder: BTreeMap<String, Result<Handle, String>>,
}

impl Nachschlagen {
    /// Ist der Reiter „Nachschlagen“ gerade da?
    pub fn zu_sehen(&self) -> bool {
        self.zeigen.is_some() || self.karte.is_some()
    }

    /// D-C2/D-I2: Was im Nachschlagen noch nicht geschrieben ist (für das Warten beim
    /// Schließen); `None`, wenn nichts.
    pub fn ausstehend(&self) -> Option<String> {
        if let Some(v) = self.unterwegs.values().next() {
            return Some(trf!(
                "Eintrag „{}“ wird gespeichert",
                "Saving entry “{}”",
                v.eintrag.stichwort
            ));
        }
        if self.schreiber_speichert {
            return Some(tr!("Schreiber werden gespeichert", "Saving scribes").into());
        }
        self.karte.as_ref().filter(|k| k.geaendert).map(|k| {
            trf!(
                "Eintrag „{}“ ist nicht gespeichert",
                "Entry “{}” is not saved",
                k.entwurf.stichwort
            )
        })
    }

    /// D-C2: Der offene Eintrag ist geändert, sein Speichern scheiterte (Schließen bricht ab).
    pub fn gescheitert(&self) -> bool {
        self.karte
            .as_ref()
            .is_some_and(|k| k.geaendert && !k.speichert && k.fehler.is_some())
    }

    /// D-C2: Der offene Eintrag ist geändert und noch nicht unterwegs: `Some(true)` mit
    /// Stichwort (er lässt sich speichern), `Some(false)` ohne.
    pub fn karte_ungespeichert(&self) -> Option<bool> {
        self.karte
            .as_ref()
            .filter(|k| k.geaendert && !k.speichert)
            .map(|k| !k.entwurf.stichwort.trim().is_empty())
    }
    /// Die Ebene, wenn sie geladen wird oder ist.
    pub fn ebene(&self, e: &Ebene) -> Option<&EbenenStand> {
        self.ebenen.iter().find(|s| s.ebene == *e)
    }

    fn ebene_mut(&mut self, e: &Ebene) -> Option<&mut EbenenStand> {
        self.ebenen.iter_mut().find(|s| s.ebene == *e)
    }

    /// Ebene setzen (anlegen, wenn es sie nicht gibt).
    fn setzen(&mut self, s: EbenenStand) {
        match self.ebene_mut(&s.ebene) {
            Some(alt) => *alt = s,
            None => self.ebenen.push(s),
        }
    }

    /// Ein Eintrag aus einer Datei (nicht gelöscht) mit seiner Ebene.
    fn eintrag(&self, id: &str) -> Option<(Ebene, Nachschlag)> {
        self.ebenen.iter().find_map(|s| {
            s.eintraege
                .iter()
                .find(|n| n.id == id && !n.geloescht)
                .map(|n| (s.ebene.clone(), n.clone()))
        })
    }

    /// Die Beiträge der Zusätze sind neu zu rechnen (etwa nach einer Nachricht eines
    /// Zusatzes).
    pub(crate) fn veraltet(&mut self) {
        self.schluessel = None;
    }

    /// Baut [`Nachschlagen::gesamt`] neu.
    fn ordnen(&mut self) {
        let mut g: Vec<(Ebene, Vec<Nachschlag>)> = self
            .ebenen
            .iter()
            .map(|s| {
                (
                    s.ebene.clone(),
                    s.eintraege
                        .iter()
                        .filter(|n| !n.geloescht)
                        .cloned()
                        .collect(),
                )
            })
            .collect();
        for (e, l) in &self.beitraege {
            match g.iter_mut().find(|(x, _)| x == e) {
                Some((_, v)) => v.extend(l.iter().cloned()),
                None => g.push((e.clone(), l.clone())),
            }
        }
        self.gesamt = g;
    }
}

/// Titel einer Ebene: „Schreiber: Anna Muster“, „Projekt“, „Alle Projekte“.
pub fn titel(e: &Ebene, schreiber: &[Schreiber]) -> String {
    match e {
        Ebene::Alle => tr!("Alle Projekte", "All projects").into(),
        Ebene::Projekt => tr!("Projekt", "Project").into(),
        Ebene::Schreiber(id) if id.is_empty() => tr!("Schreiber", "Scribe").into(),
        Ebene::Schreiber(id) => {
            let name = schreiber
                .iter()
                .find(|s| s.id == *id)
                .map(|s| s.name.as_str())
                .filter(|n| !n.is_empty())
                .unwrap_or(id);
            trf!("Schreiber: {name}", "Scribe: {name}")
        }
    }
}

/// Die Schreiber der offenen Seite (ids).
pub fn seiten_schreiber(tab: &ProjektTab) -> Vec<String> {
    tab.offen
        .as_ref()
        .map(|o| schreiber_der_seite(&tab.nachschlagen.schreiber, &o.rel, &o.seite))
        .unwrap_or_default()
}

/// Die Ebenen im Reiter mit Titel: die Schreiber der offenen Seite (ohne Schreiber einer,
/// `Ebene::Schreiber("")`), „Projekt“, „Alle Projekte“.
pub fn ebenen_sichtbar(tab: &ProjektTab) -> Vec<(Ebene, String)> {
    let ns = &tab.nachschlagen;
    let mut ids = seiten_schreiber(tab);
    if ids.is_empty() {
        ids.push(String::new());
    }
    ids.into_iter()
        .map(Ebene::Schreiber)
        .chain([Ebene::Projekt, Ebene::Alle])
        .map(|e| {
            let t = titel(&e, &ns.schreiber);
            (e, t)
        })
        .collect()
}

/// Die Einträge einer Ebene (aus Dateien ohne gelöschte, dazu die Beiträge der Zusätze).
pub fn eintraege_der_ebene(tab: &ProjektTab, e: &Ebene) -> Vec<Nachschlag> {
    tab.nachschlagen
        .gesamt
        .iter()
        .filter(|(x, _)| x == e)
        .flat_map(|(_, l)| l.iter().cloned())
        .collect()
}

/// Was „Zum Wort“ nachschlägt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Anfrage {
    /// Das Wort (ohne Auszeichnung). An einer Kurzschrift-Stelle nur die Lesung eines
    /// Menschen, sonst `None`.
    pub wort: Option<String>,
    /// Ein vom Menschen gewähltes Glossarzeichen der Stelle (id).
    pub zeichen: Option<String>,
    /// Das Wort berührt eine Kurzschrift-Stelle.
    pub kurzschrift: bool,
    /// Index der Zeile.
    pub zeile: usize,
}

/// Das Wort an der Schreibmarke (oder die Auswahl in einer Zeile) der Spiegelseite bzw. das
/// Wort der gewählten Stelle; `None`, wenn es keins gibt. R85: Kurzschrift-Stellen geben nur
/// die Lesung eines Menschen und ein gewähltes Glossarzeichen her.
pub fn anfrage(tab: &ProjektTab) -> Option<Anfrage> {
    let o = tab.offen.as_ref()?;
    let s = crate::spiegelseite::bearbeiten::anzeige(o);
    if let (Some(i), Some(k)) = (gewaehlte_zeile(o), o.stelle) {
        let z = s.zeile(i)?;
        let u = z.get("unsicher")?.as_array()?.get(k)?.as_object()?;
        let zeichen = zeichen_von(u);
        if ist_kurz_u(u) || lesepult_kern::kurzschrift::ist_kurz_eintrag(z, k) {
            return Some(Anfrage {
                wort: None,
                zeichen,
                kurzschrift: true,
                zeile: i,
            });
        }
        let wort = u
            .get("stelle")
            .and_then(Value::as_str)
            .map(ohne_auszeichnung)
            .and_then(|w| schlicht_wort(&w));
        return Some(Anfrage {
            wort,
            zeichen,
            kurzschrift: false,
            zeile: i,
        });
    }
    let sm = o.schreibmarke.as_ref().filter(|m| m.schwebend.is_none())?;
    let (a, b) = (sm.auswahl.anker, sm.auswahl.marke);
    let (v, h) = (a.min(b), a.max(b));
    let (zeile, von, bis) = if v != h && v.zeile == h.zeile {
        (v.zeile, v.pos, h.pos)
    } else {
        let w = crate::spiegelseite::wort_um(&s, b);
        let (x, y) = (w.anker.min(w.marke), w.anker.max(w.marke));
        (x.zeile, x.pos, y.pos)
    };
    if von == bis {
        return None;
    }
    Some(wort_im_bereich(s.zeile(zeile)?, zeile, von..bis))
}

fn zeichen_von(u: &Map<String, Value>) -> Option<String> {
    u.get("zeichen")
        .and_then(Value::as_str)
        .filter(|z| !z.is_empty())
        .map(str::to_owned)
}

/// Leerraum zusammengezogen; `None`, wenn nichts bleibt.
fn schlicht_wort(s: &str) -> Option<String> {
    let w = s.split_whitespace().collect::<Vec<_>>().join(" ");
    (!w.is_empty()).then_some(w)
}

/// Das Wort im Bereich `bereich` (Modellzeichen) der Zeile `z`, Kurzschrift nach R85: eine
/// Stelle der Maschine (`[?…]` als Kurzschrift), `∿` und jedes `⟨…⟩` ohne menschliches
/// Signal tragen nichts bei; eine von Menschen gelesene Stelle ihre Lesung.
fn wort_im_bereich(z: &Map<String, Value>, zeile: usize, bereich: Range<usize>) -> Anfrage {
    let Ok(m) = zeilenmodell_lesen(z) else {
        return quelltext_wort(z, zeile, bereich);
    };
    let k: Vec<char> = m.klartext().chars().collect();
    let mut kurz: Vec<Range<usize>> = kurzschrift_bereiche(z);
    for (r, arten) in m.bereiche() {
        if arten.contains(&FormatArt::AusKurzschrift) || arten.contains(&FormatArt::Kurzschrift) {
            kurz.push(r);
        }
    }
    let stellen = kurz_stellen(z);
    let unsicher = z.get("unsicher").and_then(Value::as_array);
    let (mut aus, mut kurzschrift, mut zeichen) = (String::new(), false, None);
    let mut p = bereich.start;
    while p < bereich.end.min(k.len()) {
        if let Some(r) = kurz.iter().find(|r| r.contains(&p)).cloned() {
            kurzschrift = true;
            let b = m.index_zu_text_byte(r.start);
            if let Some(st) = stellen.iter().find(|st| st.start <= b && b < st.ende) {
                if let Some(l) = menschliche_lesung(z, &stellen, st) {
                    aus.push_str(&l);
                }
                if let Some(u) =
                    st.k.and_then(|k| unsicher?.get(k))
                        .and_then(Value::as_object)
                {
                    zeichen = zeichen.or_else(|| zeichen_von(u));
                }
            }
            p = r.end.max(p + 1);
            continue;
        }
        match k[p] {
            '\t' => aus.push(' '),
            '○' => {}
            c => aus.push(c),
        }
        p += 1;
    }
    Anfrage {
        wort: schlicht_wort(&aus),
        zeichen,
        kurzschrift,
        zeile,
    }
}

/// Wie [`wort_im_bereich`] für eine Quelltext-Zeile (das Modell lehnt sie ab; `bereich`
/// zählt rohe Zeichen). R85: Kurzschrift-Stellen der Maschine (`kurzschrift_bereiche`, auch
/// `[?X]` mit `"kurzschrift": true` oder Kurzschrift im `grund`) samt `[?` und `]`, jedes
/// `⟨…⟩` und `∿` tragen nichts bei; das Glossarzeichen einer berührten Stelle zählt.
fn quelltext_wort(z: &Map<String, Value>, zeile: usize, bereich: Range<usize>) -> Anfrage {
    let roh: Vec<char> = z
        .get("text")
        .and_then(Value::as_str)
        .unwrap_or("")
        .chars()
        .collect();
    // Stellen der Maschine samt Klammern, mit dem Index ihres `unsicher`-Eintrags.
    let unsicher = z.get("unsicher").and_then(Value::as_array);
    let mut gesperrt = vec![false; roh.len()];
    let mut stellen: Vec<(Range<usize>, Option<usize>)> = Vec::new();
    let (mut i, mut k) = (0, 0);
    while i + 1 < roh.len() {
        if roh[i] == '[' && roh[i + 1] == '?' {
            let Some(ende) = roh[i + 2..]
                .iter()
                .position(|&c| c == ']')
                .map(|p| i + 2 + p)
            else {
                break;
            };
            stellen.push((i..ende + 1, Some(k)));
            k += 1;
            i = ende + 1;
        } else {
            i += 1;
        }
    }
    let kurz: Vec<Range<usize>> = kurzschrift_bereiche(z);
    let mut zeichen = None;
    let mut kurzschrift = false;
    for (r, k) in &stellen {
        if kurz.iter().any(|b| b.start >= r.start && b.end <= r.end) {
            for g in &mut gesperrt[r.clone()] {
                *g = true;
            }
            if r.start < bereich.end && bereich.start < r.end {
                kurzschrift = true;
                if let Some(u) = k.and_then(|k| unsicher?.get(k)).and_then(Value::as_object) {
                    zeichen = zeichen.or_else(|| zeichen_von(u));
                }
            }
        }
    }
    // `⟨…⟩` (auch ohne Schluss bis zum Ende der Zeile) und `∿`.
    let mut in_kurz = false;
    for (j, c) in roh.iter().enumerate() {
        match c {
            '⟨' => in_kurz = true,
            '∿' => gesperrt[j] = true,
            _ => {}
        }
        if in_kurz {
            gesperrt[j] = true;
        }
        if *c == '⟩' {
            in_kurz = false;
        }
    }
    let mut aus = String::new();
    for j in bereich.start..bereich.end.min(roh.len()) {
        if gesperrt[j] {
            kurzschrift = true;
        } else {
            aus.push(roh[j]);
        }
    }
    Anfrage {
        wort: schlicht_wort(&ohne_auszeichnung(&aus)),
        zeichen,
        kurzschrift,
        zeile,
    }
}

/// Die Einträge „Zum Wort“ in den sichtbaren Ebenen: Treffer zum Wort (Schreiber, Projekt,
/// Alle; Kern `nachschlagen`), dann die Glossarzeichen zum gewählten Zeichen.
pub fn zum_wort(tab: &ProjektTab) -> Vec<(Ebene, Nachschlag)> {
    let Some(f) = anfrage(tab) else {
        return Vec::new();
    };
    let sichtbar: Vec<Ebene> = ebenen_sichtbar(tab).into_iter().map(|(e, _)| e).collect();
    let gesamt = &tab.nachschlagen.gesamt;
    let mut aus: Vec<(Ebene, Nachschlag)> = match &f.wort {
        Some(w) => kern::nachschlagen(gesamt, w)
            .into_iter()
            .filter(|(e, _)| sichtbar.contains(e))
            .map(|(e, n)| (e.clone(), n.clone()))
            .collect(),
        None => Vec::new(),
    };
    if let Some(z) = &f.zeichen {
        for (e, l) in gesamt.iter().filter(|(e, _)| sichtbar.contains(e)) {
            for n in l {
                if n.rest.get("glossar").and_then(Value::as_str) == Some(z.as_str())
                    && !aus.iter().any(|(x, m)| x == e && m.id == n.id)
                {
                    aus.push((e.clone(), n.clone()));
                }
            }
        }
    }
    aus
}

/// Eine wählbare Ebene in der Karte.
#[derive(Debug, Clone, PartialEq)]
pub struct EbenenWahl {
    pub ebene: Ebene,
    pub titel: String,
}

impl std::fmt::Display for EbenenWahl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.titel)
    }
}

/// Die Ebenen, auf denen ein Eintrag gespeichert werden kann.
fn wahlen(tab: &ProjektTab) -> Vec<EbenenWahl> {
    let ns = &tab.nachschlagen;
    let mut aus: Vec<Ebene> = ns
        .schreiber
        .iter()
        .filter(|s| kern::id_gueltig(&s.id))
        .map(|s| Ebene::Schreiber(s.id.clone()))
        .collect();
    aus.push(Ebene::Projekt);
    if ns.alle_wurzel.is_some() {
        aus.push(Ebene::Alle);
    }
    aus.into_iter()
        .map(|e| EbenenWahl {
            titel: titel(&e, &ns.schreiber),
            ebene: e,
        })
        .collect()
}

// ---------- Ansicht ----------

fn klein_text<'a>(s: impl text::IntoFragment<'a>) -> text::Text<'a> {
    text(s).size(12).style(stil::gedaempft)
}

/// Inhalt des Reiters „Nachschlagen“.
pub fn ansicht<'a>(tab: &'a ProjektTab, o: &'a OffeneSeite) -> Element<'a, Message> {
    let ns = &tab.nachschlagen;
    // Eine offene Karte wird erst mit „Fertig“ oder „Abbrechen“ geschlossen.
    let zu = ns.karte.is_none().then(|| {
        hinweis(
            button(symbol(pfad::KREUZ, 14.0, stil::TEXT2))
                .padding([5, 7])
                .style(stil::flach)
                .on_press(Message::NachschlagenZu),
            tr!("Schließen", "Close"),
        )
    });
    let mut c = spalte().push(
        row![
            halbfett(tr!("Nachschlagen", "Reference"), 14),
            space::horizontal(),
            hinweis(
                button(text(tr!("+ Eintrag", "+ Entry")).size(13).font(stil::SANS_HALBFETT))
                    .padding([4, 10])
                    .style(stil::knopf)
                    .on_press(Message::NachschlagNeu),
                crate::hilfe::mit_taste(
                    tr!("Neuer Eintrag aus der Auswahl oder dem Wort der Stelle, mit der Fundstelle als Beleg", "New entry from the selection or the word of the passage, with this place as evidence"),
                    crate::hilfe::EINTRAG.t(),
                ),
            ),
        ]
        .push(zu)
        .spacing(4)
        .align_y(Alignment::Center),
    );
    if let Some(k) = &ns.karte {
        c = c.push(karte_ansicht(tab, k));
    }
    c = c.push(zum_wort_ansicht(tab, o));
    c = c.push(
        text_input(tr!("Suchen", "Search"), &ns.suche)
            .size(13)
            .padding([5, 8])
            .style(stil::feld)
            .on_input(Message::NachschlagenSuche),
    );
    for (e, t) in ebenen_sichtbar(tab) {
        c = c.push(ebene_ansicht(tab, o, e, t));
    }
    for a in abschnitte(tab, o, InspektorReiter::Nachschlagen) {
        c = c.push(a);
    }
    c.into()
}

fn zum_wort_ansicht<'a>(tab: &'a ProjektTab, o: &'a OffeneSeite) -> Element<'a, Message> {
    let Some(f) = anfrage(tab) else {
        return column![
            ueberschrift(tr!("Zum Wort", "For the word")),
            klein_text(tr!(
                "Kein Wort an der Schreibmarke",
                "No word at the cursor"
            ))
        ]
        .spacing(4)
        .into();
    };
    let titel = match (&f.wort, f.kurzschrift) {
        (Some(w), _) => trf!("Zum Wort „{w}“", "For the word “{w}”"),
        (None, true) => tr!("Zum Wort: Kurzschrift ∿", "For the word: shorthand ∿").into(),
        (None, false) => tr!("Zum Wort", "For the word").into(),
    };
    let mut kopf = Row::new().spacing(6).align_y(Alignment::Center).push(
        text(titel)
            .size(12)
            .font(stil::SANS_HALBFETT)
            .color(stil::GEDAEMPFT),
    );
    if f.kurzschrift {
        kopf = kopf.push(info(KURZ_TIPP.t()));
    }
    let mut c = Column::new().spacing(6).push(kopf);
    let treffer = zum_wort(tab);
    if treffer.is_empty() {
        c = c.push(klein_text(tr!("Nichts gefunden", "Nothing found")));
    }
    for (e, n) in treffer {
        let t = titel_kurz(&e, &tab.nachschlagen.schreiber);
        c = c.push(eintrag_ansicht(tab, o, n, Some(t)));
    }
    container(c)
        .padding([8, 10])
        .width(Length::Fill)
        .style(stil::hinweis_band)
        .into()
}

/// Kurzer Name der Ebene für die Treffer „Zum Wort“.
fn titel_kurz(e: &Ebene, schreiber: &[Schreiber]) -> String {
    match e {
        Ebene::Schreiber(_) => titel(e, schreiber).replace(tr!("Schreiber: ", "Scribe: "), ""),
        _ => titel(e, schreiber),
    }
}

fn ebene_ansicht<'a>(
    tab: &'a ProjektTab,
    o: &'a OffeneSeite,
    e: Ebene,
    t: String,
) -> Element<'a, Message> {
    let ns = &tab.nachschlagen;
    let ohne_schreiber = e == Ebene::Schreiber(String::new());
    let mut kopf = Row::new()
        .spacing(6)
        .align_y(Alignment::Center)
        .push(ueberschrift_owned(t));
    if matches!(e, Ebene::Schreiber(_)) {
        kopf = kopf.push(info(SCHREIBER_TIPP.t()));
    }
    let mut c = Column::new().spacing(6);
    let zustand = if ohne_schreiber {
        Some(&Ladezustand::Fertig)
    } else {
        ns.ebene(&e).map(|s| &s.zustand)
    };
    match zustand {
        None | Some(Ladezustand::Laedt) => {
            c = c
                .push(kopf)
                .push(klein_text(tr!("wird geladen …", "loading …")));
        }
        Some(Ladezustand::OhneOrdner) => {
            c = c.push(kopf).push(
                row![
                    text(OHNE_ORDNER.t()).size(13).style(stil::bernstein),
                    info(ORDNER_TIPP.t()),
                    space::horizontal(),
                    button(text(ORDNER_WAEHLEN.t()).size(13))
                        .padding([4, 10])
                        .style(stil::knopf)
                        .on_press(Message::NachschlagenOrdnerWaehlen),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            );
        }
        Some(Ladezustand::Fehler(f)) => {
            c = c.push(kopf).push(
                Column::new()
                    .spacing(4)
                    .push(text(f.as_str()).size(13).color(stil::FEHLER_TEXT))
                    .push(
                        button(text(tr!("Erneut versuchen", "Try again")).size(13))
                            .padding([4, 10])
                            .style(stil::knopf)
                            .on_press(Message::NachschlagenNeuLaden(e.clone())),
                    ),
            );
        }
        Some(Ladezustand::Fertig) => {
            let q = ns.suche.trim().to_lowercase();
            let alle: Vec<Nachschlag> = eintraege_der_ebene(tab, &e);
            let n = alle.len();
            let liste: Vec<Nachschlag> = alle
                .into_iter()
                .filter(|n| q.is_empty() || passt(n, &q))
                .collect();
            c = c.push(kopf.push(klein_text(n.to_string())));
            if ohne_schreiber && liste.is_empty() && q.is_empty() {
                c = c.push(klein_text(KEIN_SCHREIBER.t()));
            } else if liste.is_empty() {
                c = c.push(klein_text(if q.is_empty() {
                    tr!("Keine Einträge", "No entries")
                } else {
                    tr!("Nichts gefunden", "Nothing found")
                }));
            }
            for n in liste {
                c = c.push(eintrag_ansicht(tab, o, n, None));
            }
            if let Some(s) = ns.ebene(&e) {
                for f in &s.fehler {
                    c = c.push(text(f.as_str()).size(12).style(stil::bernstein));
                }
            }
        }
    }
    c.into()
}

fn ueberschrift_owned<'a>(t: String) -> Element<'a, Message> {
    text(t)
        .size(12)
        .font(stil::SANS_HALBFETT)
        .color(stil::GEDAEMPFT)
        .into()
}

/// Passt der Eintrag zur Suche (klein geschrieben)?
fn passt(n: &Nachschlag, q: &str) -> bool {
    std::iter::once(&n.stichwort)
        .chain(&n.schreibweisen)
        .chain([&n.bedeutung, &n.notiz])
        .any(|s| s.to_lowercase().contains(q))
}

/// Ein Treffer der Suche „Suchen und nachschlagen“ (Task 25o).
#[derive(Debug, Clone, PartialEq)]
pub struct EintragTreffer {
    pub id: String,
    pub stichwort: String,
    /// „Beispiel – Familienname, Zellingen“.
    pub titel: String,
    /// „Projekt · 3 Belege“.
    pub wo: String,
}

/// Die Einträge der sichtbaren Ebenen zu `q` (dieselbe Suche wie im Reiter; Beiträge der
/// Zusätze tragen nie eine Lesung der Maschine, R85). Zuerst die, deren Stichwort passt.
pub fn suchen(tab: &ProjektTab, q: &str) -> Vec<EintragTreffer> {
    let q = q.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let mut aus: Vec<(bool, EintragTreffer)> = Vec::new();
    for (e, ebene) in ebenen_sichtbar(tab) {
        for n in eintraege_der_ebene(tab, &e).iter().filter(|n| passt(n, &q)) {
            let spaeter = !n.stichwort.to_lowercase().contains(&q);
            aus.push((spaeter, treffer(n, &ebene)));
        }
    }
    aus.sort_by_key(|(spaeter, _)| *spaeter);
    aus.into_iter().map(|(_, t)| t).collect()
}

/// [`zum_wort`] als Treffer für die Suchzeile.
pub fn wort_treffer(tab: &ProjektTab) -> Vec<EintragTreffer> {
    let schreiber = &tab.nachschlagen.schreiber;
    zum_wort(tab)
        .iter()
        .map(|(e, n)| treffer(n, &titel_kurz(e, schreiber)))
        .collect()
}

fn treffer(n: &Nachschlag, ebene: &str) -> EintragTreffer {
    let stichwort = if n.stichwort.is_empty() {
        tr!("(ohne Stichwort)", "(no headword)")
    } else {
        n.stichwort.as_str()
    };
    let dazu = [n.bedeutung.as_str(), art_anzeige(&n.art)]
        .into_iter()
        .find(|s| !s.is_empty());
    let belege = match n.belege.len() {
        0 => String::new(),
        1 => tr!(" · 1 Beleg", " · 1 example").into(),
        b => trf!(" · {b} Belege", " · {b} examples"),
    };
    EintragTreffer {
        id: n.id.clone(),
        stichwort: n.stichwort.clone(),
        titel: match dazu {
            Some(d) => format!("{stichwort} – {d}"),
            None => stichwort.to_owned(),
        },
        wo: format!("{ebene}{belege}"),
    }
}

/// Text eines Belegs: „VI/SAM_9001 · Z. 3“.
fn beleg_text(b: &Value) -> String {
    let seite = b
        .get("seite")
        .and_then(Value::as_str)
        .unwrap_or("?")
        .trim_end_matches(".json");
    match b.get("zeile").and_then(Value::as_i64) {
        Some(z) => format!("{seite} · Z. {z}"),
        None => seite.to_owned(),
    }
}

/// Ein Eintrag: Stichwort, Art, Bedeutung, Bild, Belege. `ebene`: Name der Ebene (in
/// „Zum Wort“).
fn eintrag_ansicht<'a>(
    tab: &'a ProjektTab,
    o: &'a OffeneSeite,
    n: Nachschlag,
    ebene: Option<String>,
) -> Element<'a, Message> {
    let ns = &tab.nachschlagen;
    let bearbeitbar = ns.eintrag(&n.id).is_some();
    let stichwort = if n.stichwort.is_empty() {
        tr!("(ohne Stichwort)", "(no headword)").to_owned()
    } else {
        n.stichwort.clone()
    };
    let mut kopf = Row::new().spacing(6).align_y(Alignment::Center).push(
        button(text(stichwort).size(13).font(stil::SANS_HALBFETT))
            .padding([2, 4])
            .style(stil::flach)
            .on_press_maybe(bearbeitbar.then(|| Message::NachschlagOeffnen(n.id.clone()))),
    );
    if !n.art.is_empty() {
        kopf = kopf.push(klein_text(art_anzeige(&n.art).to_owned()));
    }
    if let Some(e) = ebene {
        kopf = kopf.push(space::horizontal()).push(klein_text(e));
    }
    let mut c = Column::new().spacing(2).push(kopf);
    if !n.bedeutung.is_empty() {
        c = c.push(text(n.bedeutung.clone()).size(13));
    }
    match ns.bilder.get(&n.id) {
        Some(Ok(h)) => {
            c = c.push(image(h.clone()).height(34));
        }
        Some(Err(f)) => {
            c = c.push(text(f.as_str()).size(12).style(stil::bernstein));
        }
        None => {
            if let Some(b) = n
                .bild
                .as_ref()
                .and_then(|b| b.get("kennzeichen"))
                .and_then(|k| kennzeichen_bild(o, k))
            {
                c = c.push(b);
            }
        }
    }
    if !n.belege.is_empty() {
        let mut belege = Row::new().spacing(4);
        for (i, b) in n.belege.iter().enumerate() {
            belege = belege.push(
                button(text(beleg_text(b)).size(12))
                    .padding([1, 6])
                    .style(stil::flach)
                    .on_press(Message::NachschlagBelegOeffnen(n.id.clone(), i)),
            );
        }
        c = c.push(belege.wrap());
    }
    container(c).padding([4, 6]).width(Length::Fill).into()
}

/// Das Wortbild eines Kennzeichens (`{"seite", "zeile", "nr"}`) als Ausschnitt aus dem Foto,
/// wenn es auf der offenen Seite liegt und einen Rahmen hat (sonst nichts; kein Lesen).
fn kennzeichen_bild<'a>(o: &OffeneSeite, k: &Value) -> Option<Element<'a, Message>> {
    if k.get("seite").and_then(Value::as_str) != Some(o.rel.as_str()) {
        return None;
    }
    let n = k.get("zeile").and_then(Value::as_i64)?;
    let nr = usize::try_from(k.get("nr").and_then(Value::as_u64)?).ok()?;
    let zi = crate::suche::zeile_mit_n(&o.seite, n)?;
    let kasten = lesepult_kern::unsicher::wortbild_rahmen(o.seite.zeile(zi)?, nr)?.kasten?;
    let (h, breite, hoehe) = o.bild.as_ref()?;
    let px = |v: f64, g: u32| (v.clamp(0.0, 1.0) * f64::from(g)).round() as u32;
    let (x0, y0) = (px(kasten[0], *breite), px(kasten[1], *hoehe));
    let (x1, y1) = (px(kasten[2], *breite), px(kasten[3], *hoehe));
    let (w, hh) = (x1.saturating_sub(x0).max(1), y1.saturating_sub(y0).max(1));
    let anzeige_h = 34.0_f32;
    let anzeige_w = (anzeige_h * w as f32 / hh as f32).clamp(12.0, 160.0);
    Some(
        container(
            image(h.clone())
                .crop(Rectangle {
                    x: x0,
                    y: y0,
                    width: w,
                    height: hh,
                })
                .width(anzeige_w)
                .height(anzeige_h),
        )
        .style(stil::karte)
        .into(),
    )
}

/// Die Karte des bearbeiteten Eintrags.
fn karte_ansicht<'a>(tab: &'a ProjektTab, k: &'a Karte) -> Element<'a, Message> {
    let id = k.entwurf.id.clone();
    let optionen = wahlen(tab);
    let gewaehlt = optionen.iter().find(|w| w.ebene == k.ebene).cloned();
    let i = id.clone();
    let mut c = Column::new().spacing(6).push(
        row![
            halbfett(
                if k.neu {
                    tr!("Neuer Eintrag", "New entry")
                } else {
                    tr!("Eintrag", "Entry")
                },
                13
            ),
            space::horizontal(),
            pick_list(optionen, gewaehlt, move |w: EbenenWahl| {
                Message::NachschlagEbene(i.clone(), w.ebene)
            })
            .text_size(13)
            .padding([3, 6])
            .style(stil::auswahl),
            info(EBENE_TIPP.t()),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    );
    for f in [
        NachschlagFeld::Stichwort,
        NachschlagFeld::Schreibweisen,
        NachschlagFeld::Art,
        NachschlagFeld::Bedeutung,
        NachschlagFeld::Notiz,
    ] {
        let wert = match f {
            NachschlagFeld::Stichwort => k.entwurf.stichwort.as_str(),
            NachschlagFeld::Schreibweisen => k.schreibweisen.as_str(),
            NachschlagFeld::Art => k.entwurf.art.as_str(),
            NachschlagFeld::Bedeutung => k.entwurf.bedeutung.as_str(),
            NachschlagFeld::Notiz => k.entwurf.notiz.as_str(),
        };
        let i = id.clone();
        c = c.push(
            text_input(f.titel(), wert)
                .size(13)
                .padding([5, 8])
                .style(stil::feld)
                .on_input(move |s| Message::NachschlagFeld(i.clone(), f, s))
                .on_submit(Message::NachschlagFertig),
        );
    }
    if !k.entwurf.belege.is_empty() {
        let n = k.entwurf.belege.len();
        c = c.push(klein_text(if n == 1 {
            tr!("1 Beleg", "1 example").to_owned()
        } else {
            trf!("{n} Belege", "{n} examples")
        }));
    }
    if let Some(f) = &k.fehler {
        c = c.push(text(f.as_str()).size(12).color(stil::FEHLER_TEXT));
    }
    let mut knoepfe = row![
        button(text(tr!("Fertig", "Done")).size(13))
            .padding([4, 12])
            .style(stil::knopf_primaer)
            .on_press_maybe((!k.speichert).then_some(Message::NachschlagFertig)),
        button(text(tr!("Abbrechen", "Cancel")).size(13))
            .padding([4, 12])
            .style(stil::knopf)
            .on_press(Message::NachschlagAbbrechen),
    ]
    .spacing(6);
    if !k.neu {
        knoepfe = knoepfe.push(space::horizontal()).push(hinweis(
            button(text(tr!("Löschen", "Delete")).size(13))
                .padding([4, 12])
                .style(stil::knopf)
                .on_press(Message::NachschlagLoeschen(id)),
            LOESCHEN_TIPP.t(),
        ));
    }
    c = c.push(knoepfe);
    container(c)
        .padding(10)
        .width(Length::Fill)
        .style(stil::karte)
        .into()
}

/// Ein Schreiber in der Wahl.
#[derive(Debug, Clone, PartialEq)]
pub struct SchreiberWahl {
    pub id: String,
    pub name: String,
}

impl std::fmt::Display for SchreiberWahl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.name.is_empty() {
            &self.id
        } else {
            &self.name
        })
    }
}

/// Eine Seite in „bis Seite …“.
#[derive(Debug, Clone, PartialEq)]
pub struct SeitenWahl {
    /// Die Seiten von der offenen bis zu dieser (`rel`).
    pub rels: Vec<String>,
    pub titel: String,
}

impl std::fmt::Display for SeitenWahl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.titel)
    }
}

fn ordner_von(rel: &str) -> &str {
    rel.rsplit_once('/').map_or("", |(o, _)| o)
}

/// Abschnitt „Schreiber dieser Seite“ im Reiter „Seite“.
pub fn schreiber_abschnitt<'a>(tab: &'a ProjektTab, o: &'a OffeneSeite) -> Element<'a, Message> {
    let ns = &tab.nachschlagen;
    let mut c = Column::new().spacing(4).push(
        row![
            ueberschrift(tr!("Schreiber dieser Seite", "Scribe of this page")),
            info(SCHREIBER_TIPP.t())
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    );
    if let Some(f) = &ns.schreiber_fehler {
        return c
            .push(text(f.as_str()).size(13).color(stil::FEHLER_TEXT))
            .push(
                button(text(tr!("Erneut versuchen", "Try again")).size(13))
                    .padding([4, 10])
                    .style(stil::knopf)
                    .on_press(Message::NachschlagenNeuLaden(Ebene::Projekt)),
            )
            .into();
    }
    if ns.schreiber_stand.is_none() {
        return c
            .push(klein_text(tr!("wird geladen …", "loading …")))
            .into();
    }
    let rel = o.rel.clone();
    let optionen: Vec<SchreiberWahl> = ns
        .schreiber
        .iter()
        .map(|s| SchreiberWahl {
            id: s.id.clone(),
            name: s.name.clone(),
        })
        .collect();
    let jetzt = seiten_schreiber(tab).into_iter().next();
    let gewaehlt = jetzt
        .as_ref()
        .and_then(|id| optionen.iter().find(|w| w.id == *id).cloned());
    let r = rel.clone();
    let mut zeile = Row::new().spacing(6).align_y(Alignment::Center).push(
        pick_list(optionen, gewaehlt, move |w: SchreiberWahl| {
            Message::SchreiberZuordnen(vec![r.clone()], w.id)
        })
        .placeholder(tr!("Schreiber wählen", "Choose scribe"))
        .text_size(13)
        .padding([3, 6])
        .style(stil::auswahl),
    );
    if let Some(id) = jetzt {
        let ordner = ordner_von(&rel);
        let im_ordner: Vec<&str> = tab
            .seiten
            .iter()
            .map(|k| k.pfad.as_str())
            .filter(|p| ordner_von(p) == ordner)
            .collect();
        let ab = im_ordner.iter().position(|p| *p == rel).unwrap_or(0);
        let spaeter: Vec<SeitenWahl> = (ab + 1..im_ordner.len())
            .map(|j| SeitenWahl {
                rels: im_ordner[ab..=j].iter().map(|s| s.to_string()).collect(),
                titel: im_ordner[j]
                    .rsplit('/')
                    .next()
                    .unwrap_or("")
                    .trim_end_matches(".json")
                    .to_owned(),
            })
            .collect();
        if !spaeter.is_empty() {
            zeile = zeile.push(hinweis(
                pick_list(spaeter, None::<SeitenWahl>, move |w: SeitenWahl| {
                    Message::SchreiberZuordnen(w.rels, id.clone())
                })
                .placeholder(tr!("bis Seite …", "to page …"))
                .text_size(13)
                .padding([3, 6])
                .style(stil::auswahl),
                BIS_TIPP.t(),
            ));
        }
    }
    c = c.push(zeile).push(
        text_input(tr!("Neuer Schreiber …", "New scribe …"), &ns.schreiber_name)
            .size(13)
            .padding([5, 8])
            .style(stil::feld)
            .on_input(Message::SchreiberName)
            .on_submit(Message::SchreiberNeu),
    );
    c.into()
}

// ---------- Laden und Speichern im Hintergrund ----------

fn laden_task(tab: u64, ebene: Ebene, w: PathBuf, frist: Duration) -> Task<Message> {
    Task::perform(
        blockierend(move || kern::laden(&w, frist).map_err(|e| e.to_string())),
        move |r: Result<Result<Geladen, String>, String>| {
            Message::NachschlagenGeladen(tab, ebene, r.and_then(|x| x))
        },
    )
}

fn alle_task(
    tab: u64,
    e: AppEinstellungen,
    heim: Option<PathBuf>,
    frist: Duration,
) -> Task<Message> {
    Task::perform(
        blockierend(move || match heim {
            Some(h) => kern::standard_wurzel_alle(&e, &h, frist).map_err(|f| f.to_string()),
            None => Ok(e.nachschlagewerk.clone()),
        }),
        move |r: Result<Result<Option<PathBuf>, String>, String>| {
            Message::NachschlagenOrdner(tab, r.and_then(|x| x))
        },
    )
}

fn schreiber_task(tab: u64, daten: PathBuf, frist: Duration) -> Task<Message> {
    Task::perform(
        blockierend(move || kern::schreiber_roh_laden(&daten, frist).map_err(|e| e.to_string())),
        move |r: Result<Result<(Value, String), String>, String>| {
            Message::SchreiberGeladen(tab, r.and_then(|x| x))
        },
    )
}

/// Frist abgelaufen oder abgestürzt als Speicherfehler.
pub(crate) fn frist_fehler(f: FristFehler, frist: Duration) -> SpeicherFehler {
    match f {
        FristFehler::Abgelaufen => SpeicherFehler::Io(trf!(
            "Der Speicherort antwortet nicht (nach {} s) – vielleicht ist trotzdem gespeichert; bitte neu laden.",
            "The storage location is not responding (after {} s) – it may have been saved anyway; please reload.",
            frist.as_secs()
        )),
        FristFehler::Abgestuerzt => {
            SpeicherFehler::Io(tr!("Speichern ist abgestürzt.", "Saving crashed.").into())
        }
    }
}

fn speichern_task(
    w: PathBuf,
    n: Nachschlag,
    erwartet: Option<String>,
    zeit: String,
    frist: Duration,
) -> Task<Message> {
    let id = n.id.clone();
    Task::perform(
        blockierend(move || {
            mit_frist_ergebnis(frist, move || {
                kern::speichern(&w, &n, erwartet.as_deref(), &zeit)
            })
            .unwrap_or_else(|f| Err(frist_fehler(f, frist)))
        }),
        move |r| {
            Message::NachschlagGespeichert(id, r.unwrap_or_else(|e| Err(SpeicherFehler::Io(e))))
        },
    )
}

fn bild_task(tab: u64, id: String, p: PathBuf, frist: Duration) -> Task<Message> {
    Task::perform(
        blockierend(move || lesepult_kern::datei::lesen(&p, frist).map_err(|e| e.to_string())),
        move |r: Result<Result<Vec<u8>, String>, String>| Message::NachschlagBild {
            tab,
            id,
            ergebnis: r.and_then(|x| x),
        },
    )
}

/// Startet das Laden (einmal je Tab, beim Öffnen des Projekts): Projekt-Ebene,
/// `schreiber.json` und der Ordner „Alle Projekte“.
pub fn starten(t: &mut ProjektTab, e: &AppEinstellungen, heim: Option<PathBuf>) -> Task<Message> {
    if t.nachschlagen.aktiv {
        return Task::none();
    }
    t.nachschlagen.aktiv = true;
    let (tab, frist, daten) = (t.id, t.frist, t.projekt.daten.clone());
    let mut tasks = Vec::new();
    if let Some(w) = wurzel(&Ebene::Projekt, &daten, None) {
        t.nachschlagen
            .setzen(EbenenStand::neu(Ebene::Projekt, Ladezustand::Laedt));
        tasks.push(laden_task(tab, Ebene::Projekt, w, frist));
    }
    tasks.push(schreiber_task(tab, daten, frist));
    t.nachschlagen
        .setzen(EbenenStand::neu(Ebene::Alle, Ladezustand::Laedt));
    if heim.is_none() && e.nachschlagewerk.is_none() {
        t.nachschlagen
            .setzen(EbenenStand::neu(Ebene::Alle, Ladezustand::OhneOrdner));
    } else {
        tasks.push(alle_task(tab, e.clone(), heim, frist));
    }
    Task::batch(tasks)
}

/// Den Reiter zeigen; die Ergebnisse unter dem Suchfeld gehen zu.
fn reiter_zeigen(t: &mut ProjektTab) {
    t.suche.wort = false;
    if let Some(o) = t.offen.as_mut() {
        if o.inspektor != InspektorReiter::Nachschlagen || t.nachschlagen.zeigen.is_none() {
            t.nachschlagen.zeigen = Some(o.inspektor);
        }
        o.inspektor = InspektorReiter::Nachschlagen;
    }
}

impl App {
    /// Lädt die Einträge, falls noch nicht geschehen.
    pub(crate) fn nachschlagen_starten(&mut self) -> Task<Message> {
        let (e, heim) = (self.einstellungen.clone(), self.heim.clone());
        self.projekt_mut()
            .map_or_else(Task::none, |t| starten(t, &e, heim))
    }

    fn ns_tab(&mut self, tab: u64) -> Option<&mut ProjektTab> {
        self.tabs.iter_mut().find_map(|t| match t {
            crate::app::Tab::Projekt(p) if p.id == tab => Some(p.as_mut()),
            _ => None,
        })
    }

    /// Nachrichten des Nachschlagens.
    pub(crate) fn nachschlagen_verarbeiten(&mut self, m: Message) -> Task<Message> {
        match m {
            Message::NachschlagenZeigen => {
                let (e, heim) = (self.einstellungen.clone(), self.heim.clone());
                let Some(t) = self.projekt_mut() else {
                    return Task::none();
                };
                if t.workspace == Workspace::Abschreiben {
                    t.inspektor_an = true;
                }
                reiter_zeigen(t);
                starten(t, &e, heim)
            }
            Message::NachschlagenZu => {
                if let Some(t) = self.projekt_mut() {
                    let davor = t.nachschlagen.zeigen.take();
                    t.nachschlagen.suche.clear();
                    if let (Some(o), Some(davor)) = (t.offen.as_mut(), davor) {
                        o.inspektor = davor;
                    }
                }
                Task::none()
            }
            Message::NachschlagenGeladen(tab, ebene, r) => self.geladen(tab, ebene, r),
            Message::NachschlagenOrdner(tab, r) => {
                let Some(t) = self.ns_tab(tab) else {
                    return Task::none();
                };
                match r {
                    Ok(Some(w)) => {
                        t.nachschlagen.alle_wurzel = Some(w.clone());
                        t.nachschlagen
                            .setzen(EbenenStand::neu(Ebene::Alle, Ladezustand::Laedt));
                        return laden_task(tab, Ebene::Alle, w, t.frist);
                    }
                    Ok(None) => {
                        t.nachschlagen.alle_wurzel = None;
                        t.nachschlagen
                            .setzen(EbenenStand::neu(Ebene::Alle, Ladezustand::OhneOrdner));
                    }
                    Err(f) => {
                        t.nachschlagen
                            .setzen(EbenenStand::neu(Ebene::Alle, Ladezustand::Fehler(f)));
                    }
                }
                t.nachschlagen.ordnen();
                Task::none()
            }
            Message::SchreiberGeladen(tab, r) => {
                if let Some(t) = self.ns_tab(tab) {
                    let ns = &mut t.nachschlagen;
                    match r.and_then(|(roh, st)| Ok((kern::schreiber_aus_roh(&roh)?, roh, st))) {
                        Ok((liste, roh, st)) => {
                            ns.schreiber = liste;
                            ns.schreiber_roh = roh;
                            ns.schreiber_stand = Some(st);
                            ns.schreiber_fehler = None;
                        }
                        Err(f) => {
                            ns.schreiber_fehler = Some(format!("schreiber.json: {f}"));
                        }
                    }
                    ns.veraltet();
                }
                Task::none()
            }
            Message::NachschlagBild { tab, id, ergebnis } => {
                if let Some(t) = self.ns_tab(tab) {
                    t.nachschlagen
                        .bilder
                        .insert(id, ergebnis.map(Handle::from_bytes));
                }
                Task::none()
            }
            Message::NachschlagenSuche(s) => {
                if let Some(t) = self.projekt_mut() {
                    t.nachschlagen.suche = s;
                }
                Task::none()
            }
            Message::NachschlagNeu => self.nachschlag_neu(),
            Message::NachschlagOeffnen(id) => {
                let vorher = self.karte_sichern();
                let Some(t) = self.projekt_mut() else {
                    return vorher;
                };
                if let Some((e, n)) = t.nachschlagen.eintrag(&id) {
                    t.nachschlagen.karte = Some(Karte::von(e, n, false));
                }
                vorher
            }
            Message::NachschlagFeld(id, f, wert) => {
                if let Some(k) = self
                    .projekt_mut()
                    .and_then(|t| t.nachschlagen.karte.as_mut())
                    .filter(|k| k.entwurf.id == id && !k.speichert)
                {
                    let n = &mut k.entwurf;
                    match f {
                        NachschlagFeld::Stichwort => n.stichwort = wert,
                        NachschlagFeld::Art => n.art = wert,
                        NachschlagFeld::Bedeutung => n.bedeutung = wert,
                        NachschlagFeld::Notiz => n.notiz = wert,
                        NachschlagFeld::Schreibweisen => {
                            n.schreibweisen = wert
                                .split(',')
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .map(str::to_owned)
                                .collect();
                            k.schreibweisen = wert;
                        }
                    }
                    k.geaendert = true;
                    k.fehler = None;
                }
                Task::none()
            }
            Message::NachschlagEbene(id, ziel) => {
                self.ebene_waehlen(id, ziel);
                Task::none()
            }
            Message::NachschlagFertig => self.nachschlag_fertig(),
            Message::NachschlagAbbrechen => {
                if let Some(t) = self.projekt_mut() {
                    t.nachschlagen.karte = None;
                }
                Task::none()
            }
            Message::NachschlagLoeschen(id) => self.nachschlag_loeschen(id),
            Message::NachschlagGespeichert(id, r) => self.nachschlag_gespeichert(id, r),
            Message::NachschlagBelegOeffnen(id, i) => self.beleg_oeffnen(&id, i),
            Message::NachschlagenNeuLaden(e) => self.neu_laden(e),
            Message::NachschlagenOrdnerWaehlen => Task::perform(
                async {
                    rfd::AsyncFileDialog::new()
                        .set_title(tr!(
                            "Ordner für alle Projekte wählen",
                            "Choose folder for all projects"
                        ))
                        .pick_folder()
                        .await
                        .map(|h| h.path().to_path_buf())
                },
                Message::NachschlagenOrdnerGewaehlt,
            ),
            Message::NachschlagenOrdnerGewaehlt(None) => Task::none(),
            Message::NachschlagenOrdnerGewaehlt(Some(p)) => {
                self.einstellungen.nachschlagewerk = Some(p.clone());
                let speichern = self.einstellungen_speichern();
                let mut tasks = vec![speichern];
                for t in &mut self.tabs {
                    if let crate::app::Tab::Projekt(t) = t
                        && t.nachschlagen.aktiv
                    {
                        t.nachschlagen.alle_wurzel = Some(p.clone());
                        t.nachschlagen
                            .setzen(EbenenStand::neu(Ebene::Alle, Ladezustand::Laedt));
                        tasks.push(laden_task(t.id, Ebene::Alle, p.clone(), t.frist));
                    }
                }
                Task::batch(tasks)
            }
            Message::SchreiberZuordnen(rels, id) => self.schreiber_zuordnen(rels, id, None),
            Message::SchreiberName(s) => {
                if let Some(t) = self.projekt_mut() {
                    t.nachschlagen.schreiber_name = s;
                }
                Task::none()
            }
            Message::SchreiberNeu => {
                let Some(t) = self.projekt() else {
                    return Task::none();
                };
                let name = t.nachschlagen.schreiber_name.trim().to_owned();
                let Some(rel) = t.offen.as_ref().map(|o| o.rel.clone()) else {
                    return Task::none();
                };
                if name.is_empty() {
                    return Task::none();
                }
                let vergeben: Vec<String> = t
                    .nachschlagen
                    .schreiber
                    .iter()
                    .map(|s| s.id.clone())
                    .collect();
                let id = kern::schreiber_id(&name, &vergeben);
                let task = self.schreiber_zuordnen(vec![rel], id, Some(name));
                if let Some(t) = self.projekt_mut() {
                    t.nachschlagen.schreiber_name.clear();
                }
                task
            }
            Message::SchreiberGespeichert(tab, roh, r) => {
                let Some(t) = self.ns_tab(tab) else {
                    return Task::none();
                };
                let ns = &mut t.nachschlagen;
                ns.schreiber_speichert = false;
                match r {
                    Ok(st) => {
                        if let Ok(l) = kern::schreiber_aus_roh(&roh) {
                            ns.schreiber = l;
                        }
                        ns.schreiber_roh = roh;
                        ns.schreiber_stand = Some(st);
                        ns.veraltet();
                    }
                    Err(f) => self.melden(
                        trf!("Schreiber nicht gespeichert: {f}", "Scribe not saved: {f}"),
                        true,
                        Some((
                            tr!("Neu laden", "Reload"),
                            Message::NachschlagenNeuLaden(Ebene::Projekt),
                        )),
                    ),
                }
                Task::none()
            }
            _ => Task::none(),
        }
    }

    /// Task 25o: ein Treffer der Suche, im Reiter „Nachschlagen“ gezeigt. Ein eigener Eintrag
    /// öffnet sich in der Karte; einen Beitrag eines Zusatzes (nur lesen) zeigt die Suche dort.
    pub(crate) fn nachschlag_zeigen(&mut self, treffer: EintragTreffer) -> Task<Message> {
        let zeigen = self.nachschlagen_verarbeiten(Message::NachschlagenZeigen);
        let eigen = self
            .projekt()
            .is_some_and(|t| t.nachschlagen.eintrag(&treffer.id).is_some());
        let oeffnen = if eigen {
            self.nachschlagen_verarbeiten(Message::NachschlagOeffnen(treffer.id))
        } else {
            if let Some(t) = self.projekt_mut() {
                t.nachschlagen.suche = treffer.stichwort;
            }
            Task::none()
        };
        Task::batch([zeigen, oeffnen])
    }

    /// Eine Ebene ist geladen: Einträge, Stände und Fehler je Datei übernehmen; Bilddateien
    /// (nur innerhalb der Wurzel) im Hintergrund lesen.
    fn geladen(&mut self, tab: u64, ebene: Ebene, r: Result<Geladen, String>) -> Task<Message> {
        let Some(t) = self.ns_tab(tab) else {
            return Task::none();
        };
        let (frist, daten) = (t.frist, t.projekt.daten.clone());
        let ns = &mut t.nachschlagen;
        let mut tasks = Vec::new();
        match r {
            Ok(g) => {
                if let Some(w) = wurzel(&ebene, &daten, ns.alle_wurzel.as_deref()) {
                    for n in g.eintraege.iter().filter(|n| !n.geloescht) {
                        match bild_pfad(&w, n) {
                            Ok(Some(p)) => tasks.push(bild_task(tab, n.id.clone(), p, frist)),
                            Ok(None) => {}
                            Err(f) => {
                                ns.bilder.insert(n.id.clone(), Err(f));
                            }
                        }
                    }
                }
                ns.setzen(EbenenStand {
                    ebene,
                    zustand: Ladezustand::Fertig,
                    eintraege: g.eintraege,
                    staende: g.staende,
                    fehler: g.fehler.iter().map(ToString::to_string).collect(),
                });
            }
            Err(f) => ns.setzen(EbenenStand::neu(ebene, Ladezustand::Fehler(f))),
        }
        ns.ordnen();
        Task::batch(tasks)
    }

    /// Nach jeder Nachricht (aktiver Tab): die Ebenen der Schreiber der offenen Seite laden;
    /// die Beiträge der Zusätze neu rechnen, wenn der Reiter zu sehen ist und sich Seiten,
    /// die offene Seite oder die Schreiber geändert haben.
    pub(crate) fn nachschlagen_abgleichen(&mut self) -> Task<Message> {
        let Some(t) = self.projekt_mut() else {
            return Task::none();
        };
        if !t.nachschlagen.aktiv || t.offen.is_none() {
            return Task::none();
        }
        let (tab, frist, daten) = (t.id, t.frist, t.projekt.daten.clone());
        let mut tasks = Vec::new();
        if t.nachschlagen.schreiber_stand.is_some() {
            for id in seiten_schreiber(t) {
                let e = Ebene::Schreiber(id.clone());
                if t.nachschlagen.ebene(&e).is_some() {
                    continue;
                }
                match wurzel(&e, &daten, None) {
                    Some(w) => {
                        t.nachschlagen
                            .setzen(EbenenStand::neu(e.clone(), Ladezustand::Laedt));
                        tasks.push(laden_task(tab, e, w, frist));
                    }
                    None => t.nachschlagen.setzen(EbenenStand::neu(
                        e,
                        Ladezustand::Fehler(trf!(
                            "Ungültige Schreiber-id „{id}“",
                            "Invalid scribe id “{id}”"
                        )),
                    )),
                }
            }
        }
        if t.suche.wort || (sichtbar(t) && aktiver(t) == Some(InspektorReiter::Nachschlagen)) {
            beitraege_rechnen(t);
        }
        Task::batch(tasks)
    }

    /// Sichert die offene Karte, wenn sie Änderungen hat (vor einer neuen).
    fn karte_sichern(&mut self) -> Task<Message> {
        let offen = self
            .projekt()
            .and_then(|t| t.nachschlagen.karte.as_ref())
            .is_some_and(|k| k.geaendert && !k.speichert && !k.entwurf.stichwort.trim().is_empty());
        if offen {
            self.nachschlag_fertig()
        } else {
            Task::none()
        }
    }

    /// „+ Eintrag“, Strg/Cmd+L: Entwurf aus der Auswahl bzw. dem Wort der Stelle, mit der
    /// Fundstelle als Beleg, Ebene Projekt. R85: von Kurzschrift nur die Lesung eines
    /// Menschen.
    fn nachschlag_neu(&mut self) -> Task<Message> {
        let vorher = self.karte_sichern();
        let (e, heim, heute) = (
            self.einstellungen.clone(),
            self.heim.clone(),
            self.uhr.heute(),
        );
        let Some(t) = self.projekt_mut() else {
            return vorher;
        };
        if t.offen.is_none() {
            return vorher;
        }
        let laden = starten(t, &e, heim);
        if t.workspace == Workspace::Abschreiben {
            t.inspektor_an = true;
        }
        let f = anfrage(t);
        reiter_zeigen(t);
        let Some(o) = t.offen.as_mut() else {
            return vorher;
        };
        let kennzeichen = f.as_ref().and_then(|f| {
            let n = o.seite.zeile(f.zeile)?.get("n")?.as_i64()?;
            Some(json!({"seite": o.rel, "zeile": n}))
        });
        let wort = f.and_then(|f| f.wort).unwrap_or_default();
        let mut n = aus_auswahl(&wort, kennzeichen, &Ebene::Projekt);
        n.geaendert = heute;
        t.nachschlagen.karte = Some(Karte::von(Ebene::Projekt, n, true));
        Task::batch([vorher, laden])
    }

    /// Ebene der Karte bzw. eines Eintrags wählen: ein Entwurf wechselt nur die Ebene, ein
    /// gespeicherter Eintrag zieht um (neue Datei, der alte wird danach als gelöscht
    /// markiert).
    fn ebene_waehlen(&mut self, id: String, ziel: Ebene) {
        let Some(t) = self.projekt_mut() else {
            return;
        };
        let ns = &mut t.nachschlagen;
        if let Some(k) = ns.karte.as_mut().filter(|k| k.entwurf.id == id) {
            if k.ebene == ziel || k.speichert {
                return;
            }
            if k.neu {
                k.ebene = ziel.clone();
                k.entwurf.von = match &ziel {
                    Ebene::Schreiber(s) => s.clone(),
                    _ => String::new(),
                };
                k.geaendert = true;
                return;
            }
        }
        let Some((alt_ebene, alt)) = ns.eintrag(&id) else {
            return;
        };
        if alt_ebene == ziel {
            return;
        }
        let mut neu = ns
            .karte
            .as_ref()
            .filter(|k| k.entwurf.id == id)
            .map_or_else(|| alt.clone(), |k| k.entwurf.clone());
        neu.id = neue_id("n-");
        let mut k = Karte::von(ziel, neu, true);
        k.verschieben = Some((alt_ebene, alt));
        ns.karte = Some(k);
    }

    /// „Fertig“, Enter: die Karte im Hintergrund speichern.
    fn nachschlag_fertig(&mut self) -> Task<Message> {
        match self.projekt().map(|t| t.id) {
            Some(tab) => self.nachschlag_fertig_in(tab),
            None => Task::none(),
        }
    }

    /// „Fertig“ für den Eintrag im Tab `tab` (auch beim Schließen eines anderen Tabs, D-C2).
    pub(crate) fn nachschlag_fertig_in(&mut self, tab: u64) -> Task<Message> {
        let (zeit, heute) = (self.uhr.stempel(), self.uhr.heute());
        let Some(t) = self.tab_mit_id(tab) else {
            return Task::none();
        };
        let (frist, daten) = (t.frist, t.projekt.daten.clone());
        let ns = &mut t.nachschlagen;
        let alle = ns.alle_wurzel.clone();
        let Some(k) = ns.karte.as_mut() else {
            return Task::none();
        };
        if k.speichert {
            return Task::none();
        }
        if k.entwurf.stichwort.trim().is_empty() {
            self.melden(STICHWORT_FEHLT.t(), false, None);
            return Task::none();
        }
        if !k.neu && !k.geaendert {
            ns.karte = None;
            return Task::none();
        }
        let Some(w) = wurzel(&k.ebene, &daten, alle.as_deref()) else {
            k.fehler = Some(KEINE_WURZEL.t().into());
            self.melden(KEINE_WURZEL.t(), true, None);
            return Task::none();
        };
        k.entwurf.stichwort = k.entwurf.stichwort.trim().to_owned();
        k.entwurf.geaendert = heute;
        k.speichert = true;
        k.fehler = None;
        let n = k.entwurf.clone();
        let ebene = k.ebene.clone();
        let danach = k.verschieben.clone();
        let erwartet = if k.neu {
            None
        } else {
            ns.ebene(&ebene).and_then(|s| s.staende.get(&n.id).cloned())
        };
        ns.unterwegs.insert(
            n.id.clone(),
            Vorgang {
                ebene,
                eintrag: n.clone(),
                danach,
            },
        );
        speichern_task(w, n, erwartet, zeit, frist)
    }

    /// „Löschen“: den Eintrag als gelöscht markieren (die Datei bleibt).
    fn nachschlag_loeschen(&mut self, id: String) -> Task<Message> {
        let (zeit, heute) = (self.uhr.stempel(), self.uhr.heute());
        let Some(t) = self.projekt_mut() else {
            return Task::none();
        };
        let (frist, daten) = (t.frist, t.projekt.daten.clone());
        let ns = &mut t.nachschlagen;
        let Some((ebene, mut n)) = ns.eintrag(&id) else {
            return Task::none();
        };
        if ns.unterwegs.contains_key(&id) {
            return Task::none();
        }
        let Some(w) = wurzel(&ebene, &daten, ns.alle_wurzel.as_deref()) else {
            return Task::none();
        };
        if ns.karte.as_ref().is_some_and(|k| k.entwurf.id == id) {
            ns.karte = None;
        }
        n.geloescht = true;
        n.geaendert = heute;
        let erwartet = ns.ebene(&ebene).and_then(|s| s.staende.get(&id).cloned());
        ns.unterwegs.insert(
            id,
            Vorgang {
                ebene,
                eintrag: n.clone(),
                danach: None,
            },
        );
        speichern_task(w, n, erwartet, zeit, frist)
    }

    /// Ergebnis eines Speicherns: Eintrag und `stand` übernehmen (bei einem Umzug danach
    /// den alten Eintrag als gelöscht markieren) oder den Fehler melden; im Konflikt bleibt
    /// die eigene Fassung in der Karte und nichts wird überschrieben.
    fn nachschlag_gespeichert(
        &mut self,
        id: String,
        r: Result<String, SpeicherFehler>,
    ) -> Task<Message> {
        let (zeit, heute) = (self.uhr.stempel(), self.uhr.heute());
        let Some(t) = self.tabs.iter_mut().find_map(|t| match t {
            crate::app::Tab::Projekt(p) if p.nachschlagen.unterwegs.contains_key(&id) => {
                Some(p.as_mut())
            }
            _ => None,
        }) else {
            return Task::none();
        };
        let (tab, frist, daten) = (t.id, t.frist, t.projekt.daten.clone());
        let ns = &mut t.nachschlagen;
        let Some(v) = ns.unterwegs.remove(&id) else {
            return Task::none();
        };
        match r {
            Ok(stand) => {
                // Eine Ebene, die noch nie geladen war (etwa ein anderer Schreiber), wird
                // jetzt ganz geladen; sonst stünde dort nur der neue Eintrag.
                let mut laden = Task::none();
                if ns.ebene(&v.ebene).is_none() {
                    ns.setzen(EbenenStand::neu(v.ebene.clone(), Ladezustand::Laedt));
                    if let Some(w) = wurzel(&v.ebene, &daten, ns.alle_wurzel.as_deref()) {
                        laden = laden_task(tab, v.ebene.clone(), w, frist);
                    }
                }
                if let Some(s) = ns.ebene_mut(&v.ebene) {
                    match s.eintraege.iter_mut().find(|n| n.id == id) {
                        Some(n) => *n = v.eintrag.clone(),
                        None => s.eintraege.push(v.eintrag.clone()),
                    }
                    s.staende.insert(id.clone(), stand);
                }
                if let Some(k) = ns.karte.as_mut().filter(|k| k.entwurf.id == id) {
                    if k.entwurf == v.eintrag {
                        ns.karte = None;
                    } else {
                        k.neu = false;
                        k.speichert = false;
                        k.verschieben = None;
                    }
                }
                ns.ordnen();
                if let Some((alt_ebene, mut alt)) = v.danach
                    && let Some(w) = wurzel(&alt_ebene, &daten, ns.alle_wurzel.as_deref())
                {
                    alt.geloescht = true;
                    alt.geaendert = heute;
                    let erwartet = ns
                        .ebene(&alt_ebene)
                        .and_then(|s| s.staende.get(&alt.id).cloned());
                    ns.unterwegs.insert(
                        alt.id.clone(),
                        Vorgang {
                            ebene: alt_ebene,
                            eintrag: alt.clone(),
                            danach: None,
                        },
                    );
                    return Task::batch([laden, speichern_task(w, alt, erwartet, zeit, frist)]);
                }
                laden
            }
            Err(f) => {
                if let Some(k) = ns.karte.as_mut().filter(|k| k.entwurf.id == id) {
                    k.speichert = false;
                    k.fehler = Some(f.to_string());
                }
                let wort = if v.eintrag.stichwort.is_empty() {
                    id.clone()
                } else {
                    v.eintrag.stichwort.clone()
                };
                self.melden(
                    trf!(
                        "Eintrag „{wort}“ nicht gespeichert: {f}",
                        "Entry “{wort}” not saved: {f}"
                    ),
                    true,
                    Some((
                        tr!("Neu laden", "Reload"),
                        Message::NachschlagenNeuLaden(v.ebene),
                    )),
                );
                Task::none()
            }
        }
    }

    /// „Neu laden“ / „Erneut versuchen“ einer Ebene (Projekt: auch `schreiber.json`; Alle:
    /// auch den Ordner neu suchen).
    fn neu_laden(&mut self, e: Ebene) -> Task<Message> {
        let (einst, heim) = (self.einstellungen.clone(), self.heim.clone());
        let Some(t) = self.projekt_mut() else {
            return Task::none();
        };
        let (tab, frist, daten) = (t.id, t.frist, t.projekt.daten.clone());
        let ns = &mut t.nachschlagen;
        ns.aktiv = true;
        match &e {
            Ebene::Alle => {
                ns.setzen(EbenenStand::neu(Ebene::Alle, Ladezustand::Laedt));
                if heim.is_none() && einst.nachschlagewerk.is_none() {
                    ns.setzen(EbenenStand::neu(Ebene::Alle, Ladezustand::OhneOrdner));
                    return Task::none();
                }
                alle_task(tab, einst, heim, frist)
            }
            _ => {
                let Some(w) = wurzel(&e, &daten, None) else {
                    return Task::none();
                };
                ns.setzen(EbenenStand::neu(e.clone(), Ladezustand::Laedt));
                let mut tasks = vec![laden_task(tab, e.clone(), w, frist)];
                if e == Ebene::Projekt {
                    ns.schreiber_fehler = None;
                    tasks.push(schreiber_task(tab, daten, frist));
                }
                Task::batch(tasks)
            }
        }
    }

    /// Klick auf einen Beleg: Seite und Zeile öffnen.
    fn beleg_oeffnen(&mut self, id: &str, i: usize) -> Task<Message> {
        let Some(t) = self.projekt() else {
            return Task::none();
        };
        let beleg = t
            .nachschlagen
            .gesamt
            .iter()
            .flat_map(|(_, l)| l)
            .find(|n| n.id == id)
            .and_then(|n| n.belege.get(i))
            .cloned();
        let Some(b) = beleg else {
            return Task::none();
        };
        let rel = b
            .get("seite")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let n = b.get("zeile").and_then(Value::as_i64).unwrap_or(0);
        let bekannt = t.seiten.iter().any(|k| k.pfad == rel)
            || t.offen.as_ref().is_some_and(|o| o.rel == rel);
        if !bekannt {
            self.melden(
                trf!(
                    "Die Seite „{rel}“ gibt es in diesem Projekt nicht.",
                    "There is no page “{rel}” in this project."
                ),
                false,
                None,
            );
            return Task::none();
        }
        self.zeile_oeffnen(rel, n)
    }

    /// Ordnet Seiten einem Schreiber zu und schreibt `schreiber.json` im Hintergrund.
    fn schreiber_zuordnen(
        &mut self,
        rels: Vec<String>,
        id: String,
        name: Option<String>,
    ) -> Task<Message> {
        let zeit = self.uhr.stempel();
        let Some(t) = self.projekt_mut() else {
            return Task::none();
        };
        let (tab, frist, daten) = (t.id, t.frist, t.projekt.daten.clone());
        let ns = &mut t.nachschlagen;
        let Some(stand) = ns.schreiber_stand.clone() else {
            return Task::none();
        };
        if ns.schreiber_speichert {
            self.melden(
                tr!(
                    "Die Schreiber werden gerade gespeichert – gleich noch einmal versuchen.",
                    "The scribes are being saved – please try again in a moment."
                ),
                false,
                None,
            );
            return Task::none();
        }
        let name = name
            .or_else(|| {
                ns.schreiber
                    .iter()
                    .find(|s| s.id == id)
                    .map(|s| s.name.clone())
            })
            .unwrap_or_else(|| id.clone());
        let mut roh = ns.schreiber_roh.clone();
        if !kern::schreiber_zuordnen(&mut roh, &rels, &id, &name) {
            return Task::none();
        }
        ns.schreiber_speichert = true;
        let schreiben = roh.clone();
        Task::perform(
            blockierend(move || {
                mit_frist_ergebnis(frist, move || {
                    kern::schreiber_speichern(&daten, &schreiben, &stand, &zeit)
                })
                .unwrap_or_else(|f| Err(frist_fehler(f, frist)))
            }),
            move |r| {
                Message::SchreiberGespeichert(
                    tab,
                    roh,
                    r.unwrap_or_else(|e| Err(SpeicherFehler::Io(e))),
                )
            },
        )
    }
}

/// Rechnet die Beiträge der Zusätze neu, wenn sich Seiten, die offene Seite oder die
/// Schreiber geändert haben (ohne Dateizugriff, auf dem Suchbestand).
fn beitraege_rechnen(t: &mut ProjektTab) {
    let Some(o) = t.offen.as_ref() else {
        return;
    };
    let schluessel: Schluessel = (
        t.bestand.len(),
        Some((o.rel.clone(), o.revision)),
        t.nachschlagen.schreiber_stand.clone(),
    );
    if t.nachschlagen.schluessel.as_ref() == Some(&schluessel) {
        return;
    }
    let mut bestand: Vec<(&str, &Seite)> = t
        .seiten
        .iter()
        .filter_map(|k| {
            if k.pfad == o.rel {
                Some((k.pfad.as_str(), &o.seite))
            } else {
                t.bestand.get(&k.pfad).map(|s| (k.pfad.as_str(), s))
            }
        })
        .collect();
    if !bestand.iter().any(|(r, _)| *r == o.rel) {
        bestand.insert(0, (o.rel.as_str(), &o.seite));
    }
    let k = Kontext {
        projekt: &t.projekt,
        seite: Some(o),
        workspace: t.workspace,
    };
    let q = NachschlagQuelle {
        bestand: &bestand,
        schreiber: &t.nachschlagen.schreiber,
    };
    let mut beitraege: Vec<(Ebene, Vec<Nachschlag>)> = Vec::new();
    for (e, l) in t.zusaetze.iter().flat_map(|z| z.nachschlagen(&k, &q)) {
        match beitraege.iter_mut().find(|(x, _)| *x == e) {
            Some((_, v)) => v.extend(l),
            None => beitraege.push((e, l)),
        }
    }
    t.nachschlagen.beitraege = beitraege;
    t.nachschlagen.schluessel = Some(schluessel);
    t.nachschlagen.ordnen();
}
