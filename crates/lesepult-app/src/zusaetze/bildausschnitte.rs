//! Zusatz „Bildausschnitte“ (Task 31): Ausschnitte aus dem Foto zu Stellen einer Zeile.
//!
//! * **Arten** aus `projekt.json` „zusatz“ › „bildausschnitte“ › „arten“ ([`arten_aus`]);
//!   ohne Angabe (Dickert) nur die Art `kurzschrift` „Kurzschrift-Wortbild“ (Platzhalter
//!   `⟨?⟩`, die KI liest nie). Kurzschrift-Wortbilder stehen wie bisher in
//!   `kurzschrift_rahmen` (bzw. im `kasten` der unsicheren Stelle), andere Arten in
//!   `zeilen[].ausschnitte` (`{id, art, kasten, umriss?, quelle}`).
//! * Reiter mit dem Namen der Art („Kurzschrift“): die Ausschnitte der gewählten Zeile
//!   (K1 …) mit Bild, Rahmen geschätzt/geprüft (Tooltip am Symbol), „passt“, „Anpassen“
//!   (acht Anfasser im Foto, [`crate::rahmen`]), „Neu zeichnen“ (verwirft nur die Form,
//!   danach ⇧+Ziehen oder ⇧+Nachfahren), „Entfernen“; bei Kurzschrift das Feld „Lesung ↵“.
//!   Überfahren hebt den Rahmen im Foto hervor.
//! * Foto-Ebene: Rahmen der gewählten Zeile `BLAU`, geschätzt gestrichelt, geprüft
//!   durchgezogen, Umrisse als Pfad.
//! * Kontextknöpfe „∿ Kurzschrift“ und „aus Kurzschrift“, im Reiter Unsicher „∿ ist
//!   Kurzschrift“, Formate der Zeilenliste, Zahl ungelesener Kurzschrift je Seite.
//!
//! **Projektregel (R84):** Kurzschrift liest nur ein Mensch. Der Zusatz zeigt nie die
//! Lesung einer Maschine an einer Kurzschrift-Stelle (auch nicht als Tooltip) und setzt
//! eine Lesung nur ein, wenn jemand sie getippt hat (`Lesen` nach „Lesung ↵“).

use std::collections::BTreeMap;

use gestalt::{hinweis, info, stil, symbol, symbole};
use iced::widget::canvas::{self, Frame, LineDash, Path, Stroke};
use iced::widget::{Column, Row, button, container, image, mouse_area, space, text, text_input};
use iced::{Alignment, Color, Element, Length, Point, Rectangle, Size, Task};
use lesepult_kern::auszeichnung::{Format, Teil};
use lesepult_kern::ids::neue_id;
use lesepult_kern::kurzschrift::{ist_kurz_u, kurz_offen, kurz_stellen};
use lesepult_kern::nachschlagen::{
    Ebene, Nachschlag, schreiber_der_seite, wortbilder_als_nachschlag_von,
};
use lesepult_kern::seite::Seite;
use lesepult_kern::unsicher::{self, js_fest};
use lesepult_kern::zeilenmodell::FormatArt;
use lesepult_kern::zusatz::ZusatzId;
use serde_json::{Map, Value};

use super::kontext::{Kontext, KontextMut};
use super::{
    Feld, FeldEbene, Formatknopf, InspektorTab, NachschlagQuelle, SeitenZahl, ZeilenStil, Zusatz,
    ZusatzNachricht,
};
use crate::app::Message;
use crate::foto::Abbildung;
use crate::inspektor::{InspektorReiter, gewaehlte_zeile};
use crate::inspektor_unsicher::{eintrag, gezeigte_stelle};
use crate::pruefen::OffeneSeite;
use crate::rahmen;

pub use crate::rahmen::umriss_fertig;

/// Platzhalter für ein ungelesenes Kurzschrift-Wortbild.
pub const PLATZHALTER: &str = "⟨?⟩";
/// Id der Art Kurzschrift-Wortbild.
pub const KURZSCHRIFT: &str = "kurzschrift";
/// Kleinste Breite und Höhe eines Ausschnitts (Bruchteile).
pub const MIN_GROESSE: f64 = 0.004;

/// Tooltip am Symbol eines geschätzten Rahmens.
pub const GESCHAETZT: sprache::Wort = sprache::Wort::neu("Rahmen geschätzt", "Frame estimated");
/// Tooltip am Symbol eines geprüften Rahmens.
pub const GEPRUEFT: sprache::Wort = sprache::Wort::neu("Rahmen geprüft", "Frame checked");
/// Tooltip von „passt“.
pub const PASST_TIPP: sprache::Wort = sprache::Wort::neu(
    "Der Rahmen umfasst genau das Wortbild",
    "The frame encloses exactly the word image",
);
/// Tooltip von „Anpassen“.
pub const ANPASSEN_TIPP: sprache::Wort = sprache::Wort::neu(
    "Acht Anfasser im Foto: Ecken und Kanten ziehen ändert die Größe, die Innenfläche verschiebt",
    "Eight handles in the photo: drag corners and edges to resize, drag the inside to move",
);
/// Tooltip von „Anpassen“ bei freier Form (der Knopf ist dann aus).
pub const ANPASSEN_FREI: sprache::Wort = sprache::Wort::neu(
    "Freie Form: keine Anfasser – mit „Neu zeichnen“ die Form neu nachfahren",
    "Free shape: no handles – use “Redraw” to trace the shape again",
);
/// Tooltip von „Neu zeichnen“.
pub const NEU_ZEICHNEN_TIPP: sprache::Wort = sprache::Wort::neu(
    "Verwirft nur die Form; danach im Foto mit ⇧+Ziehen ein Rechteck oder mit ⇧ gedrückt den Umriss nachfahren. Text und Lesung bleiben",
    "Discards only the shape; then draw a rectangle in the photo with ⇧+drag or trace the outline while holding ⇧. Text and reading stay",
);
/// Tooltip von „Entfernen“.
pub const ENTFERNEN_TIPP: sprache::Wort = sprache::Wort::neu(
    "Löscht den ganzen Ausschnitt (der Text bleibt)",
    "Deletes the whole detail (the text stays)",
);
/// Tooltip, während auf die neue Form gewartet wird.
pub const WARTET_TIPP: sprache::Wort = sprache::Wort::neu(
    "Im Foto mit ⇧+Ziehen ein Rechteck ziehen oder mit ⇧ gedrückt den Umriss nachfahren",
    "Draw a rectangle in the photo with ⇧+drag or trace the outline while holding ⇧",
);
/// Tooltip von „∿ ist Kurzschrift“.
pub const IST_KURZ_TIPP: sprache::Wort = sprache::Wort::neu(
    "Die ganze Stelle ist Kurzschrift: sie wird zum Platzhalter ∿ (liest nur ein Mensch)",
    "The whole passage is shorthand: it becomes the placeholder ∿ (only a person reads it)",
);
/// Tooltip der Platzhalterzahl in der Seitenübersicht.
pub const ZAHL_TIPP: sprache::Wort = sprache::Wort::neu(
    "Kurzschrift noch ungelesen (Platzhalter ∿) – liest nur ein Mensch",
    "Shorthand not read yet (placeholder ∿) – only a person reads it",
);

/// Alle Tooltips (für Tests: nie dauerhaft sichtbar).
pub const TIPPS: &[sprache::Wort] = &[
    GESCHAETZT,
    GEPRUEFT,
    PASST_TIPP,
    ANPASSEN_TIPP,
    ANPASSEN_FREI,
    NEU_ZEICHNEN_TIPP,
    ENTFERNEN_TIPP,
    WARTET_TIPP,
    IST_KURZ_TIPP,
];

/// Symbol eines geschätzten Rahmens (gestrichelt).
const SYMBOL_GESCHAETZT: &str =
    r#"<rect x="4" y="6" width="16" height="12" stroke-dasharray="3 2.5"/>"#;
/// Symbol eines geprüften Rahmens (durchgezogen mit Haken).
const SYMBOL_GEPRUEFT: &str =
    r#"<rect x="4" y="6" width="16" height="12"/><path d="m8.5 12 2.5 2.5 4.5-5"/>"#;

// ---------- Reine Funktionen: Anfasser ----------

/// Was im Foto gegriffen ist: die Innenfläche oder ein Anfasser (Himmelsrichtung:
/// N oben, O rechts, S unten, W links).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Griff {
    Innen,
    N,
    NO,
    O,
    SO,
    S,
    SW,
    W,
    NW,
}

impl From<rahmen::Griff> for Griff {
    fn from(g: rahmen::Griff) -> Griff {
        match g {
            rahmen::Griff::Innen => Griff::Innen,
            rahmen::Griff::Oben => Griff::N,
            rahmen::Griff::ObenRechts => Griff::NO,
            rahmen::Griff::Rechts => Griff::O,
            rahmen::Griff::UntenRechts => Griff::SO,
            rahmen::Griff::Unten => Griff::S,
            rahmen::Griff::UntenLinks => Griff::SW,
            rahmen::Griff::Links => Griff::W,
            rahmen::Griff::ObenLinks => Griff::NW,
        }
    }
}

impl From<Griff> for rahmen::Griff {
    fn from(g: Griff) -> rahmen::Griff {
        match g {
            Griff::Innen => rahmen::Griff::Innen,
            Griff::N => rahmen::Griff::Oben,
            Griff::NO => rahmen::Griff::ObenRechts,
            Griff::O => rahmen::Griff::Rechts,
            Griff::SO => rahmen::Griff::UntenRechts,
            Griff::S => rahmen::Griff::Unten,
            Griff::SW => rahmen::Griff::UntenLinks,
            Griff::W => rahmen::Griff::Links,
            Griff::NW => rahmen::Griff::ObenLinks,
        }
    }
}

/// Griff am `punkt` (Bruchteile) eines Rahmens; `toleranz` ist die halbe Anfassergröße in
/// Bruchteilen. Ecken vor Kanten vor Innenfläche, außerhalb `None` ([`rahmen::griff_bei`]).
pub fn griff_bei(kasten: [f64; 4], punkt: [f64; 2], toleranz: f64) -> Option<Griff> {
    rahmen::griff_bei(kasten, punkt, [toleranz, toleranz]).map(Griff::from)
}

/// Der Rahmen `kasten`, am `griff` um (`dx`, `dy`) gezogen: Ecken und Kanten ändern die
/// Größe (nicht kleiner als [`MIN_GROESSE`], in [0, 1] gehalten, 4 Stellen), die
/// Innenfläche verschiebt ohne Größenänderung ([`rahmen::gezogen_min`]).
pub fn ziehen(kasten: [f64; 4], griff: Griff, dx: f64, dy: f64) -> [f64; 4] {
    rahmen::gezogen_min(kasten, griff.into(), [dx, dy], MIN_GROESSE)
}

// ---------- Arten ----------

/// Eine Art von Bildausschnitt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Art {
    pub id: String,
    pub name: String,
    pub platzhalter: Option<String>,
    /// Die KI liest Ausschnitte dieser Art nie (bei Kurzschrift immer).
    pub ki_liest_nie: bool,
}

impl Art {
    /// Die Art des Dickert-Projekts: Kurzschrift-Wortbild.
    pub fn kurzschrift() -> Art {
        Art {
            id: KURZSCHRIFT.into(),
            name: tr!("Kurzschrift-Wortbild", "Shorthand word image").into(),
            platzhalter: Some(PLATZHALTER.into()),
            ki_liest_nie: true,
        }
    }

    pub fn ist_kurzschrift(&self) -> bool {
        self.id == KURZSCHRIFT
    }

    /// Name des Reiters: „Kurzschrift“ für Kurzschrift-Wortbilder, sonst der Name der Art
    /// (ohne Namen die id mit großem Anfangsbuchstaben: „siegel“ → „Siegel“).
    pub fn reiter_name(&self) -> String {
        if self.ist_kurzschrift() {
            return tr!("Kurzschrift", "Shorthand").into();
        }
        if !self.name.is_empty() {
            return self.name.clone();
        }
        let mut c = self.id.chars();
        c.next()
            .map_or_else(String::new, |a| a.to_uppercase().chain(c).collect())
    }
}

/// Die Arten aus `projekt.json` → `zusatz` (`konfig`): „bildausschnitte“ › „arten“, je Art
/// ein Objekt `{id, name?, platzhalter?, ki_liest_nie?}` oder nur die id. Fehlt die Angabe
/// (oder ist sie leer), gilt [`Art::kurzschrift`]. Kurzschrift liest die KI nie, auch wenn
/// die Datei anderes sagt.
pub fn arten_aus(konfig: &Map<String, Value>) -> Vec<Art> {
    let liste = konfig
        .get("bildausschnitte")
        .and_then(|b| b.get("arten"))
        .and_then(Value::as_array);
    let mut arten: Vec<Art> = Vec::new();
    for a in liste.into_iter().flatten() {
        let (id, o) = match a {
            Value::String(id) => (id.clone(), None),
            Value::Object(o) => match o.get("id").and_then(Value::as_str) {
                Some(id) => (id.to_owned(), Some(o)),
                None => continue,
            },
            _ => continue,
        };
        if id.is_empty() || arten.iter().any(|a| a.id == id) {
            continue;
        }
        let feld = |s: &str| {
            o.and_then(|o| o.get(s))
                .and_then(Value::as_str)
                .map(str::to_owned)
        };
        let kurz = id == KURZSCHRIFT;
        arten.push(Art {
            name: feld("name").unwrap_or_else(|| {
                if kurz {
                    Art::kurzschrift().name
                } else {
                    String::new()
                }
            }),
            platzhalter: feld("platzhalter").or_else(|| kurz.then(|| PLATZHALTER.to_owned())),
            ki_liest_nie: kurz
                || o.and_then(|o| o.get("ki_liest_nie"))
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
            id,
        });
    }
    if arten.is_empty() {
        arten.push(Art::kurzschrift());
    }
    arten
}

// ---------- Ausschnitte einer Zeile ----------

/// Wo ein Ausschnitt in der Zeile steht.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ort {
    /// Kurzschrift-Wortbild `nr` (zählt wie `kurz_stellen`).
    Wortbild(usize),
    /// Eintrag `i` in `zeilen[].ausschnitte`.
    Ausschnitt(usize),
}

/// Ein Ausschnitt der Zeile, wie der Reiter ihn zeigt. Die Nachrichten zählen die
/// Ausschnitte in der Reihenfolge von [`ausschnitte`].
#[derive(Debug, Clone, PartialEq)]
pub struct Ausschnitt {
    pub ort: Ort,
    /// Index der Art in den Arten des Zusatzes.
    pub art: usize,
    /// Beschriftung („K2“, „A1“).
    pub marke: String,
    /// Wortlaut der Kurzschrift-Stelle (`⟨?⟩`, `⟨Kind⟩`, `[?…]`); sonst leer.
    pub stelle: String,
    /// Kurzschrift noch ungelesen (`⟨?⟩` oder unsichere Stelle).
    pub ungelesen: bool,
    /// Es gibt einen Rahmen-Eintrag (auch ohne Form, nach „Neu zeichnen“).
    pub rahmen: bool,
    pub kasten: Option<[f64; 4]>,
    pub umriss: Option<Vec<[f64; 2]>>,
    /// „auto“ (geschätzt) oder „pruefer“ (geprüft).
    pub quelle: String,
    /// Der Rahmen ist der `kasten` der unsicheren Stelle.
    pub eigen: bool,
    /// Vermutung der Abschrift, nur wenn ein Mensch sie eingetragen hat (`maschine:
    /// false`); eine Lesung der Maschine erscheint nie (R84).
    pub vermutung: Option<String>,
}

impl Ausschnitt {
    /// Die gelesene Lesung (nur bei gelesener Kurzschrift, ohne `⟨⟩`).
    pub fn lesung(&self) -> Option<String> {
        (!self.ungelesen && !self.stelle.is_empty()).then(|| self.stelle.replace(['⟨', '⟩'], ""))
    }

    /// Rechteck, das sich mit Anfassern anpassen lässt (keine freie Form).
    pub fn rechteck(&self) -> Option<[f64; 4]> {
        self.kasten.filter(|_| self.umriss.is_none())
    }
}

fn kasten_aus(v: Option<&Value>) -> Option<[f64; 4]> {
    let w: Vec<f64> = v?.as_array()?.iter().filter_map(Value::as_f64).collect();
    (w.len() == 4).then(|| [w[0], w[1], w[2], w[3]])
}

fn umriss_aus(v: Option<&Value>) -> Option<Vec<[f64; 2]>> {
    let p: Vec<[f64; 2]> = v?
        .as_array()?
        .iter()
        .filter_map(|q| {
            let q = q.as_array()?;
            Some([q.first()?.as_f64()?, q.get(1)?.as_f64()?])
        })
        .collect();
    (!p.is_empty()).then_some(p)
}

/// Die Ausschnitte der Zeile `z`: erst die Kurzschrift-Wortbilder (wenn die Art
/// Kurzschrift eingeschaltet ist), dann die Einträge in `ausschnitte` der übrigen Arten.
pub fn ausschnitte(z: &Map<String, Value>, arten: &[Art]) -> Vec<Ausschnitt> {
    let mut aus = Vec::new();
    if let Some(a) = arten.iter().position(Art::ist_kurzschrift) {
        let uns = z.get("unsicher").and_then(Value::as_array);
        for st in kurz_stellen(z) {
            let r = unsicher::wortbild_rahmen(z, st.nr);
            let u =
                st.k.and_then(|k| uns.and_then(|l| l.get(k)))
                    .and_then(Value::as_object);
            // R84: nur die Vermutung eines Menschen (`maschine: false`), nie die der Maschine.
            let vermutung = u
                .filter(|u| u.get("maschine") == Some(&Value::Bool(false)))
                .and_then(|u| u.get("lesarten")?.as_array())
                .map(|l| {
                    l.iter()
                        .filter_map(Value::as_str)
                        .filter(|s| !s.is_empty())
                        .collect::<Vec<_>>()
                        .join(" / ")
                })
                .filter(|s| !s.is_empty());
            aus.push(Ausschnitt {
                ort: Ort::Wortbild(st.nr),
                art: a,
                marke: format!("K{}", st.nr + 1),
                ungelesen: st.k.is_some() || st.stelle == PLATZHALTER,
                stelle: st.stelle,
                rahmen: r.is_some(),
                kasten: r.as_ref().and_then(|r| r.kasten),
                umriss: r.as_ref().and_then(|r| r.umriss.clone()),
                quelle: r
                    .as_ref()
                    .map_or_else(|| "auto".into(), |r| r.quelle.clone()),
                eigen: r.as_ref().is_some_and(|r| r.eigen),
                vermutung,
            });
        }
    }
    let liste = z.get("ausschnitte").and_then(Value::as_array);
    let mut je_art: BTreeMap<usize, usize> = BTreeMap::new();
    for (i, e) in liste.into_iter().flatten().enumerate() {
        let Some(e) = e.as_object() else { continue };
        let art_id = e.get("art").and_then(Value::as_str).unwrap_or("");
        let Some(a) = arten
            .iter()
            .position(|a| a.id == art_id && !a.ist_kurzschrift())
        else {
            continue;
        };
        let j = je_art.entry(a).or_default();
        *j += 1;
        aus.push(Ausschnitt {
            ort: Ort::Ausschnitt(i),
            art: a,
            marke: format!("A{j}"),
            stelle: String::new(),
            ungelesen: false,
            rahmen: true,
            kasten: kasten_aus(e.get("kasten")),
            umriss: umriss_aus(e.get("umriss")),
            quelle: e
                .get("quelle")
                .and_then(Value::as_str)
                .unwrap_or("auto")
                .into(),
            eigen: false,
            vermutung: None,
        });
    }
    aus
}

// ---------- Nachrichten ----------

/// Nachrichten des Zusatzes; `usize` zählt die Ausschnitte der gewählten Zeile wie
/// [`ausschnitte`].
#[derive(Debug, Clone, PartialEq)]
pub enum Nachricht {
    /// „passt“: der geschätzte Rahmen gilt als geprüft.
    Passt(usize),
    /// „Anpassen“: Anfasser im Foto an/aus (nur Rechtecke).
    Anpassen(usize),
    /// Zug an einem Anfasser: Weg seit dem Druck (Bruchteile). Ändert die Seite erst bei
    /// [`Nachricht::ZiehenEnde`].
    Ziehen {
        k: usize,
        griff: Griff,
        dx: f64,
        dy: f64,
    },
    /// Losgelassen: der gezogene Rahmen wird übernommen (ein Rückgängig-Schritt).
    ZiehenEnde,
    /// „Neu zeichnen“ (ohne Rahmen „einrahmen“): die Form fällt weg, danach ⇧+Ziehen oder
    /// ⇧+Nachfahren.
    NeuZeichnen(usize),
    /// „Entfernen“: der ganze Ausschnitt fällt weg.
    Entfernen(usize),
    /// Eingabe im Feld „Lesung ↵“.
    Lesung(usize, String),
    /// ↵ im Feld „Lesung“: die getippte Lesung eintragen (nie eine Lesung der Maschine).
    Lesen(usize),
    /// Maus über einem Ausschnitt des Reiters (hebt den Rahmen im Foto hervor).
    Ueber(Option<usize>),
    /// ⇧+Ziehen hat ein Rechteck für den wartenden Ausschnitt geliefert.
    Rahmen([f64; 4]),
    /// ⇧+Nachfahren hat eine freie Form geliefert (Punkte, noch nicht ausgedünnt).
    Umriss(Vec<[f64; 2]>),
    /// „∿ ist Kurzschrift“ (Reiter Unsicher): die gezeigte Stelle wird `⟨?⟩`.
    IstKurzschrift,
    /// Neuer Ausschnitt der Art mit dieser id (nicht Kurzschrift): danach ⇧+Ziehen.
    Neu(String),
}

impl Nachricht {
    /// Ändert die Nachricht die Seite? (siehe `ZusatzNachricht::aendert_seite`)
    pub fn aendert_seite(&self) -> bool {
        matches!(
            self,
            Nachricht::Passt(_)
                | Nachricht::ZiehenEnde
                | Nachricht::NeuZeichnen(_)
                | Nachricht::Entfernen(_)
                | Nachricht::Lesen(_)
                | Nachricht::Rahmen(_)
                | Nachricht::Umriss(_)
                | Nachricht::IstKurzschrift
        )
    }
}

fn nachricht(n: Nachricht) -> Message {
    Message::Zusatz(ZusatzNachricht::Bildausschnitte(n))
}

fn melden(t: impl Into<String>) -> Task<Message> {
    Task::done(Message::Melden(t.into()))
}

// ---------- Zusatz ----------

/// Worauf ⇧+Ziehen / ⇧+Nachfahren gerade wartet.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Ziel {
    /// Neue Form für den Ausschnitt `k`.
    Form(usize),
    /// Neuer Ausschnitt der Art mit diesem Index.
    Neu(usize),
}

/// Zug an einem Anfasser: Ausschnitt und Rechteck jetzt.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Zug {
    k: usize,
    jetzt: [f64; 4],
}

/// Bildausschnitte.
#[derive(Debug)]
pub struct Bildausschnitte {
    arten: Vec<Art>,
    /// Seite (`rel`) und Zeile, zu der der Zustand unten gehört; eine andere Zeile beginnt
    /// leer.
    zeile: Option<(String, usize)>,
    ziel: Option<Ziel>,
    anpassen: Option<usize>,
    zug: Option<Zug>,
    ueber: Option<usize>,
    lesung: BTreeMap<usize, String>,
}

impl Default for Bildausschnitte {
    fn default() -> Self {
        Bildausschnitte::mit_arten(vec![Art::kurzschrift()])
    }
}

impl Bildausschnitte {
    /// Mit den Arten aus `projekt.json` → `zusatz` ([`arten_aus`]).
    pub fn mit_konfig(konfig: &Map<String, Value>) -> Bildausschnitte {
        Bildausschnitte::mit_arten(arten_aus(konfig))
    }

    pub fn mit_arten(arten: Vec<Art>) -> Bildausschnitte {
        Bildausschnitte {
            arten,
            zeile: None,
            ziel: None,
            anpassen: None,
            zug: None,
            ueber: None,
            lesung: BTreeMap::new(),
        }
    }

    pub fn arten(&self) -> &[Art] {
        &self.arten
    }

    fn kurzschrift(&self) -> bool {
        self.arten.iter().any(Art::ist_kurzschrift)
    }

    /// Titel des Reiters: Name der einzigen Art, sonst „Ausschnitte“.
    pub fn reiter_titel(&self) -> String {
        match self.arten.as_slice() {
            [a] => a.reiter_name(),
            _ => tr!("Ausschnitte", "Details").into(),
        }
    }

    /// Gilt der Zustand für die gewählte Zeile der offenen Seite?
    fn gilt(&self, o: &OffeneSeite) -> Option<usize> {
        let zi = gewaehlte_zeile(o)?;
        self.zeile
            .as_ref()
            .is_some_and(|(rel, z)| *rel == o.rel && *z == zi)
            .then_some(zi)
    }

    /// Zustand an die gewählte Zeile binden (eine andere Zeile beginnt leer).
    fn binden(&mut self, o: &OffeneSeite) -> Option<usize> {
        let zi = gewaehlte_zeile(o)?;
        if self.gilt(o).is_none() {
            *self = Bildausschnitte::mit_arten(std::mem::take(&mut self.arten));
            self.zeile = Some((o.rel.clone(), zi));
        }
        Some(zi)
    }

    fn liste(&self, o: &OffeneSeite, zi: usize) -> Vec<Ausschnitt> {
        o.seite
            .zeile(zi)
            .map(|z| ausschnitte(z, &self.arten))
            .unwrap_or_default()
    }

    /// Der Ausschnitt, dessen Rahmen gerade Anfasser hat (mit dem gezogenen Rechteck).
    fn angepasst(&self, o: &OffeneSeite) -> Option<(usize, [f64; 4])> {
        let zi = self.gilt(o)?;
        let k = self.anpassen?;
        let kasten = self.liste(o, zi).get(k)?.rechteck()?;
        let jetzt = self.zug.filter(|z| z.k == k).map_or(kasten, |z| z.jetzt);
        Some((k, jetzt))
    }

    /// Wartet der Zusatz auf eine Form (⇧+Ziehen, ⇧+Nachfahren) für die gewählte Zeile?
    pub fn wartet(&self, o: &OffeneSeite) -> bool {
        self.gilt(o).is_some() && self.ziel.is_some()
    }
}

/// Ändert die Seite über den zentralen Weg (ein Rückgängig-Schritt `text`), nur wenn `f`
/// auf einer Kopie etwas ändert; sonst bleibt alles, wie es ist (auch kein Schritt).
fn aendern(k: &mut KontextMut<'_>, text: &str, f: impl FnOnce(&mut Seite) -> bool) -> bool {
    let Some(vorher) = k.seite().map(|o| o.seite.clone()) else {
        return false;
    };
    let mut probe = vorher.clone();
    if !f(&mut probe) || probe == vorher {
        return false;
    }
    k.seite_aendern_als(text, |s| *s = probe)
}

/// `ausschnitte[i]` der Zeile `zi` (ein Objekt).
fn ausschnitt_mut(s: &mut Seite, zi: usize, i: usize) -> Option<&mut Map<String, Value>> {
    s.zeile_mut(zi)?
        .get_mut("ausschnitte")?
        .as_array_mut()?
        .get_mut(i)?
        .as_object_mut()
}

fn kasten_wert(k: [f64; 4]) -> Value {
    Value::Array(k.iter().map(|&v| Value::from(js_fest(v, 4))).collect())
}

fn umriss_wert(p: &[[f64; 2]]) -> Value {
    Value::Array(
        p.iter()
            .map(|q| Value::Array(vec![Value::from(q[0]), Value::from(q[1])]))
            .collect(),
    )
}

/// Neue Form (Rechteck, mit `umriss` freie Form) für den Ausschnitt; gilt als geprüft.
fn form_setzen(
    s: &mut Seite,
    zi: usize,
    ort: Ort,
    kasten: [f64; 4],
    umriss: Option<Vec<[f64; 2]>>,
) -> bool {
    match ort {
        Ort::Wortbild(nr) => unsicher::rahmen_setzen(s, zi, nr, kasten, umriss, "pruefer"),
        Ort::Ausschnitt(i) => {
            let Some(e) = ausschnitt_mut(s, zi, i) else {
                return false;
            };
            e.insert("kasten".into(), kasten_wert(kasten));
            match umriss {
                Some(p) => {
                    e.insert("umriss".into(), umriss_wert(&p));
                }
                None => {
                    e.shift_remove("umriss");
                }
            }
            e.insert("quelle".into(), Value::String("pruefer".into()));
            true
        }
    }
}

/// Seitenverhältnis (Höhe / Breite) des Fotos der offenen Seite (ohne Foto 1).
fn seitenverhaeltnis(o: &OffeneSeite) -> f64 {
    match o.bild.as_ref() {
        Some((_, w, h)) if *w > 0 => f64::from(*h) / f64::from(*w),
        _ => 1.0,
    }
}

impl Bildausschnitte {
    fn ausschnitt_text(&self, a: &Ausschnitt) -> String {
        if self.arten.get(a.art).is_some_and(Art::ist_kurzschrift) {
            trf!("Wortbild {}", "Word image {}", a.marke)
        } else {
            trf!("Ausschnitt {}", "Detail {}", a.marke)
        }
    }

    fn passt(k: &mut KontextMut<'_>, zi: usize, a: &Ausschnitt) {
        if a.kasten.is_none() || a.quelle != "auto" {
            return;
        }
        let ort = a.ort;
        aendern(k, tr!("Rahmen geprüft", "Frame checked"), |s| match ort {
            Ort::Wortbild(nr) => unsicher::rahmen_bestaetigen(s, zi, nr),
            Ort::Ausschnitt(i) => ausschnitt_mut(s, zi, i).is_some_and(|e| {
                e.insert("quelle".into(), Value::String("pruefer".into()));
                true
            }),
        });
    }

    fn lesen(&mut self, k: &mut KontextMut<'_>, zi: usize, nr: usize, i: usize) -> Task<Message> {
        let getippt = self.lesung.get(&i).cloned().unwrap_or_default();
        let Some(vorher) = k.seite().map(|o| o.seite.clone()) else {
            return Task::none();
        };
        let mut probe = vorher.clone();
        // Nur, was ein Mensch getippt hat (R84); `wortbild_lesen` ruft nie eine Maschine.
        if let Err(e) = unsicher::wortbild_lesen(&mut probe, zi, nr, &getippt) {
            return melden(e);
        }
        if probe == vorher {
            return Task::none();
        }
        if !k.seite_aendern_als(&trf!("Lesung K{}", "Reading K{}", nr + 1), |s| *s = probe) {
            return Task::none();
        }
        self.lesung.remove(&i);
        let lesung = getippt.trim().replace(['⟨', '⟩'], "");
        melden(trf!(
            "K{} als „{lesung}“ gelesen",
            "K{} read as “{lesung}”",
            nr + 1
        ))
    }

    fn form_empfangen(
        &mut self,
        k: &mut KontextMut<'_>,
        zi: usize,
        liste: &[Ausschnitt],
        kasten: [f64; 4],
        umriss: Option<Vec<[f64; 2]>>,
    ) -> Task<Message> {
        let frei = umriss.is_some();
        match self.ziel.take() {
            Some(Ziel::Form(i)) => {
                let Some(a) = liste.get(i) else {
                    return Task::none();
                };
                let ort = a.ort;
                if !aendern(k, tr!("Rahmen neu zeichnen", "Redraw frame"), |s| {
                    form_setzen(s, zi, ort, kasten, umriss)
                }) {
                    return Task::none();
                }
                if frei {
                    melden(trf!(
                        "Umriss für {} gespeichert",
                        "Outline for {} saved",
                        a.marke
                    ))
                } else {
                    melden(trf!("{} eingerahmt", "{} framed", self.ausschnitt_text(a)))
                }
            }
            Some(Ziel::Neu(art)) => {
                let Some(id) = self.arten.get(art).map(|a| a.id.clone()) else {
                    return Task::none();
                };
                aendern(k, tr!("Ausschnitt anlegen", "Create detail"), |s| {
                    let Some(z) = s.zeile_mut(zi) else {
                        return false;
                    };
                    if !matches!(z.get("ausschnitte"), None | Some(Value::Array(_))) {
                        return false;
                    }
                    let mut e = Map::new();
                    e.insert("id".into(), Value::String(neue_id("a-")));
                    e.insert("art".into(), Value::String(id));
                    e.insert("kasten".into(), kasten_wert(kasten));
                    if let Some(p) = &umriss {
                        e.insert("umriss".into(), umriss_wert(p));
                    }
                    e.insert("quelle".into(), Value::String("pruefer".into()));
                    if let Value::Array(l) = z
                        .entry("ausschnitte")
                        .or_insert_with(|| Value::Array(Vec::new()))
                    {
                        l.push(Value::Object(e));
                    }
                    true
                });
                Task::none()
            }
            None => Task::none(),
        }
    }

    fn ist_kurzschrift(&mut self, k: &mut KontextMut<'_>) -> Task<Message> {
        if !self.kurzschrift() {
            return Task::none();
        }
        let Some((zi, ki)) = k.seite().and_then(gezeigte_stelle) else {
            return Task::none();
        };
        if k.seite()
            .and_then(|o| eintrag(o, zi, ki))
            .is_none_or(ist_kurz_u)
        {
            return Task::none();
        }
        let Some(mut probe) = k.seite().map(|o| o.seite.clone()) else {
            return Task::none();
        };
        if let Err(e) = unsicher::ist_kurzschrift(&mut probe, zi, ki) {
            return melden(e);
        }
        k.seite_aendern_als(tr!("∿ ist Kurzschrift", "∿ is shorthand"), |s| {
            *s = probe
        });
        Task::none()
    }
}

impl Zusatz for Bildausschnitte {
    fn id(&self) -> ZusatzId {
        ZusatzId::Bildausschnitte
    }

    /// Task 32: die von Menschen gelesenen Kurzschrift-Wortbilder (Adapter des Kerns,
    /// `wortbilder_als_nachschlag`, Regel R32) auf der Ebene des Schreibers ihrer Seite; ein
    /// Wortbild auf Seiten verschiedener Schreiber steht bei jedem mit seinen Belegen.
    /// Seiten ohne Schreiber sammeln sich unter `Ebene::Schreiber("")`. Nur mit der Art
    /// Kurzschrift.
    fn nachschlagen(
        &self,
        _k: &Kontext<'_>,
        q: &NachschlagQuelle<'_>,
    ) -> Vec<(Ebene, Vec<Nachschlag>)> {
        if !self.kurzschrift() {
            return Vec::new();
        }
        let seiten: BTreeMap<&str, &Seite> = q.bestand.iter().copied().collect();
        let mut aus: Vec<(Ebene, Vec<Nachschlag>)> = Vec::new();
        for n in wortbilder_als_nachschlag_von(q.bestand.iter().copied()) {
            let mut je: Vec<(String, Vec<Value>)> = Vec::new();
            for b in &n.belege {
                let rel = b.get("seite").and_then(Value::as_str).unwrap_or("");
                let ids = seiten
                    .get(rel)
                    .map(|s| schreiber_der_seite(q.schreiber, rel, s))
                    .unwrap_or_default();
                let ids = if ids.is_empty() {
                    vec![String::new()]
                } else {
                    ids
                };
                for id in ids {
                    match je.iter_mut().find(|(i, _)| *i == id) {
                        Some((_, l)) => l.push(b.clone()),
                        None => je.push((id, vec![b.clone()])),
                    }
                }
            }
            for (id, belege) in je {
                let mut e = n.clone();
                e.bild = belege
                    .first()
                    .map(|b| serde_json::json!({"kennzeichen": b}));
                e.belege = belege;
                let ebene = Ebene::Schreiber(id);
                match aus.iter_mut().find(|(x, _)| *x == ebene) {
                    Some((_, l)) => l.push(e),
                    None => aus.push((ebene, vec![e])),
                }
            }
        }
        aus
    }

    fn name(&self) -> &'static str {
        tr!("Bildausschnitte", "Image details")
    }

    /// Seite „Bildausschnitte“ im Einstellungen-Fenster: die Arten dieses Projekts (nur
    /// Anzeige; sie stehen in `projekt.json`, das in Stufe A die Python-App liest).
    fn einstellungen<'a>(&'a self, _k: &Kontext<'a>) -> Option<Element<'a, Message>> {
        let liste = self.arten.iter().fold(Column::new().spacing(8), |c, art| {
            let mut zeile = Row::new()
                .spacing(10)
                .align_y(Alignment::Center)
                .push(text(art.reiter_name()).size(14).font(stil::SANS_HALBFETT))
                .push(hinweis(
                    text(art.id.as_str())
                        .size(12)
                        .font(stil::MONO)
                        .style(stil::gedaempft),
                    tr!(
                        "Kennung der Art in den Seiten",
                        "Identifier of the kind in the pages"
                    ),
                ));
            if art.name != art.reiter_name() && !art.name.is_empty() {
                zeile = zeile.push(text(art.name.as_str()).size(13));
            }
            if let Some(p) = &art.platzhalter {
                zeile = zeile.push(hinweis(
                    text(p.as_str()).size(13).font(stil::MONO),
                    tr!(
                        "Platzhalter in der Abschrift, bis jemand die Stelle liest",
                        "Placeholder in the transcription until someone reads the passage"
                    ),
                ));
            }
            if art.ki_liest_nie {
                zeile = zeile.push(hinweis(
                    text(tr!("KI liest nie", "AI never reads"))
                        .size(12)
                        .style(stil::gedaempft),
                    tr!(
                        "Ausschnitte dieser Art liest nur ein Mensch",
                        "Details of this kind are read only by a person"
                    ),
                ));
            }
            c.push(
                container(zeile)
                    .padding([6, 10])
                    .width(Length::Fill)
                    .style(stil::karte),
            )
        });
        Some(
            Column::new()
                .spacing(12)
                .push(
                    Row::new()
                        .spacing(8)
                        .align_y(Alignment::Center)
                        .push(text(tr!("Arten", "Kinds")).size(15).font(stil::SANS_HALBFETT))
                        .push(info(
                            tr!("Arten von Bildausschnitten in diesem Projekt (projekt.json „zusatz“ › „bildausschnitte“ › „arten“). Nur Anzeige, solange die Python-App projekt.json liest.", "Kinds of image details in this project (projekt.json “zusatz” › “bildausschnitte” › “arten”). Display only, as long as the Python app reads projekt.json."),
                        )),
                )
                .push(liste)
                .into(),
        )
    }

    fn felder(&self) -> &'static [Feld] {
        &[
            Feld {
                ebene: FeldEbene::Zeile,
                name: "kurzschrift_rahmen",
            },
            Feld {
                ebene: FeldEbene::Zeile,
                name: "aufgeloest",
            },
            Feld {
                ebene: FeldEbene::Zeile,
                name: "ausschnitte",
            },
        ]
    }

    /// „∿ n“: noch ungelesene Kurzschrift der Seite, wie `kurz` der Python-App
    /// (`pruefen.py:64-65`): jeder Platzhalter `⟨?⟩` und jede unsichere
    /// Kurzschrift-Stelle. Nur mit der Art Kurzschrift.
    fn seiten_zahlen(&self, seite: &Seite) -> Vec<SeitenZahl> {
        if !self.kurzschrift() {
            return vec![];
        }
        let zahl: usize = (0..seite.zeilen_anzahl())
            .filter_map(|i| seite.zeile(i))
            .map(kurz_offen)
            .sum();
        if zahl == 0 {
            return vec![];
        }
        vec![SeitenZahl {
            zeichen: "∿",
            zahl: zahl as u32,
            hinweis: ZAHL_TIPP.t(),
        }]
    }

    /// Abschrift-Liste: ungelesene Kurzschrift `∿` violett, aus Kurzschrift Gelesenes
    /// (`⟨Lesung⟩`, von einem Menschen getippt) kursiv blau (Klassen `ks-zeichen` und
    /// `aufl` in pruefen.html:77, 188).
    fn zeilen_format(&self, teil: &Teil) -> Option<ZeilenStil> {
        let Teil::Text { formate, .. } = teil else {
            return None;
        };
        if formate.contains(&Format::KurzOffen) {
            Some(ZeilenStil {
                farbe: Some(stil::VIOLETT),
                ..ZeilenStil::default()
            })
        } else if formate.contains(&Format::AusKurzschrift) {
            Some(ZeilenStil {
                farbe: Some(stil::BLAU),
                kursiv: true,
                ..ZeilenStil::default()
            })
        } else {
            None
        }
    }

    /// Reiter mit dem Namen der Art: die Ausschnitte der gewählten Zeile.
    fn inspektor<'a>(&'a self, k: &Kontext<'a>) -> Option<InspektorTab<'a>> {
        let o = k.seite?;
        let zi = gewaehlte_zeile(o)?;
        let liste = self.liste(o, zi);
        let gilt = self.gilt(o).is_some();
        let mut c = Column::new().spacing(8).width(Length::Fill);
        if liste.is_empty() {
            c = c.push(
                text(tr!(
                    "Keine Ausschnitte in dieser Zeile",
                    "No details in this line"
                ))
                .size(13)
                .style(stil::text2),
            );
        }
        for (i, a) in liste.into_iter().enumerate() {
            c = c.push(self.reihe(o, i, a, gilt));
        }
        // Andere Arten: neuen Ausschnitt anlegen (⇧+Ziehen danach).
        for (j, art) in self.arten.iter().enumerate() {
            if art.ist_kurzschrift() {
                continue;
            }
            let wartet = gilt && self.ziel == Some(Ziel::Neu(j));
            let titel = if wartet {
                tr!("jetzt ⇧ im Foto …", "now ⇧ in the photo …").to_owned()
            } else {
                format!("+ {}", art.reiter_name())
            };
            c = c.push(hinweis(
                button(text(titel).size(12))
                    .padding([3, 8])
                    .style(if wartet {
                        stil::flach_aktiv
                    } else {
                        stil::knopf
                    })
                    .on_press(nachricht(Nachricht::Neu(art.id.clone()))),
                WARTET_TIPP.t(),
            ));
        }
        Some(InspektorTab {
            titel: self.reiter_titel(),
            symbol: if self.kurzschrift() {
                symbole::WELLE
            } else {
                symbole::UMRAHMT
            },
            inhalt: c.into(),
        })
    }

    /// Reiter Unsicher: „∿ ist Kurzschrift“ für eine Stelle, die (noch) keine Kurzschrift
    /// ist.
    fn inspektor_abschnitt<'a>(
        &'a self,
        reiter: InspektorReiter,
        k: &Kontext<'a>,
    ) -> Option<Element<'a, Message>> {
        if reiter != InspektorReiter::Unsicher || !self.kurzschrift() {
            return None;
        }
        let o = k.seite?;
        let (zi, ki) = gezeigte_stelle(o)?;
        if ist_kurz_u(eintrag(o, zi, ki)?) {
            return None;
        }
        Some(hinweis(
            button(text(tr!("∿ ist Kurzschrift", "∿ is shorthand")).size(12))
                .padding([3, 8])
                .style(stil::knopf)
                .on_press(nachricht(Nachricht::IstKurzschrift)),
            IST_KURZ_TIPP.t(),
        ))
    }

    /// Knöpfe beim Bearbeiten einer Zeile (Task 25, wie `#editleiste`,
    /// pruefen.html:358-359): „∿ Kurzschrift“ (auch in der Mini-Leiste) ersetzt die Auswahl
    /// durch den Platzhalter `⟨?⟩`, nie durch eine Lesung; „aus Kurzschrift“ kennzeichnet,
    /// was ein Mensch aus Kurzschrift gelesen und eingetippt hat. Nur mit der Art
    /// Kurzschrift.
    fn kontextknoepfe(&self, _k: &Kontext<'_>) -> Vec<Formatknopf> {
        if !self.kurzschrift() {
            return vec![];
        }
        vec![
            Formatknopf {
                art: FormatArt::Kurzschrift,
                symbol: symbole::WELLE,
                wort: tr!("Kurzschrift", "Shorthand"),
                muster: tr!("∿ Kurzschrift", "∿ Shorthand"),
                hinweis: tr!(
                    "Markiertes ist Kurzschrift (noch nicht gelesen) – wird zum Platzhalter ∿; liegt es in einer unsicheren Stelle, wird diese geteilt",
                    "The selection is shorthand (not read yet) – becomes the placeholder ∿; if it lies in an unclear passage, that passage is split"
                ),
                in_minileiste: true,
            },
            Formatknopf {
                art: FormatArt::AusKurzschrift,
                symbol: symbole::WELLE_GELESEN,
                wort: tr!("aus Kurzschrift", "from shorthand"),
                muster: tr!("aus Kurzschrift", "from shorthand"),
                hinweis: tr!(
                    "Aus Kurzschrift gelesen (die Lesung eines Menschen steht da)",
                    "Read from shorthand (a person’s reading is given)"
                ),
                in_minileiste: false,
            },
        ]
    }

    /// Rahmen der gewählten Zeile: geschätzt gestrichelt, geprüft durchgezogen (`BLAU`),
    /// Umrisse als Pfad; der überfahrene hervorgehoben, der angepasste mit Anfassern.
    fn foto_ebene(&self, k: &Kontext<'_>, frame: &mut canvas::Frame, a: &Abbildung) {
        let Some(o) = k.seite else { return };
        let Some(zi) = gewaehlte_zeile(o) else {
            return;
        };
        let gilt = self.gilt(o).is_some();
        let pt = |x: f64, y: f64| {
            let (fx, fy) = a.bruch_zu_feld(x, y);
            Point::new(fx, fy)
        };
        let angepasst = self.angepasst(o);
        for (i, aus) in self.liste(o, zi).into_iter().enumerate() {
            let Some(kasten) = aus.kasten else { continue };
            if angepasst.is_some_and(|(j, _)| j == i) {
                continue;
            }
            let hervor = gilt && self.ueber == Some(i);
            rahmen_zeichnen(frame, &aus, kasten, &pt, hervor);
        }
        if let Some((_, kasten)) = angepasst {
            rahmen::zeichnen(frame, kasten, &pt, stil::BLAU, true);
        }
    }

    fn foto_rahmen(&mut self, k: &mut KontextMut<'_>, rahmen: [f64; 4]) -> Option<Task<Message>> {
        let o = k.seite()?;
        self.wartet(o)
            .then(|| Task::done(nachricht(Nachricht::Rahmen(rahmen))))
    }

    fn foto_umriss(
        &mut self,
        k: &mut KontextMut<'_>,
        punkte: &[[f64; 2]],
    ) -> Option<Task<Message>> {
        let o = k.seite()?;
        self.wartet(o)
            .then(|| Task::done(nachricht(Nachricht::Umriss(punkte.to_vec()))))
    }

    fn foto_anpassen(&self, k: &Kontext<'_>) -> Option<[f64; 4]> {
        self.angepasst(k.seite?).map(|(_, kasten)| kasten)
    }

    fn foto_ziehen(&self, griff: rahmen::Griff, weg: [f64; 2]) -> Option<Message> {
        Some(nachricht(Nachricht::Ziehen {
            k: self.anpassen?,
            griff: griff.into(),
            dx: weg[0],
            dy: weg[1],
        }))
    }

    fn foto_ziehen_ende(&self) -> Option<Message> {
        self.anpassen.map(|_| nachricht(Nachricht::ZiehenEnde))
    }

    /// ⇧+Ziehen kann ein Wortbild einrahmen („einrahmen“ / „Neu zeichnen“ im Reiter).
    fn foto_rahmen_ziel(&self) -> Option<&'static str> {
        Some(if self.kurzschrift() {
            tr!("ein Wortbild", "a word image")
        } else {
            tr!("einen Ausschnitt", "a detail")
        })
    }

    fn update(&mut self, n: ZusatzNachricht, k: &mut KontextMut<'_>) -> Task<Message> {
        let ZusatzNachricht::Bildausschnitte(n) = n else {
            return Task::none();
        };
        if !k.workspace.mit_seite() {
            return Task::none();
        }
        if n == Nachricht::IstKurzschrift {
            return self.ist_kurzschrift(k);
        }
        let Some(zi) = k.seite().and_then(|o| self.binden(o)) else {
            return Task::none();
        };
        // R102: Rahmen nie aus einem ungeprüften Foto setzen oder bestätigen
        if matches!(
            n,
            Nachricht::Passt(_)
                | Nachricht::Anpassen(_)
                | Nachricht::Ziehen { .. }
                | Nachricht::ZiehenEnde
                | Nachricht::NeuZeichnen(_)
                | Nachricht::Rahmen(_)
                | Nachricht::Umriss(_)
        ) && k.seite().is_some_and(|o| o.foto_ungeprueft.is_some())
        {
            self.zug = None;
            return melden(crate::felder_werkzeug::FOTO_UNGEPRUEFT.t());
        }
        let liste = k.seite().map(|o| self.liste(o, zi)).unwrap_or_default();
        match n {
            Nachricht::Ueber(i) => self.ueber = i,
            Nachricht::Lesung(i, t) => {
                self.lesung.insert(i, t);
            }
            Nachricht::Lesen(i) => {
                if let Some(Ort::Wortbild(nr)) = liste.get(i).map(|a| a.ort) {
                    return self.lesen(k, zi, nr, i);
                }
            }
            Nachricht::Passt(i) => {
                if let Some(a) = liste.get(i) {
                    Bildausschnitte::passt(k, zi, a);
                }
            }
            Nachricht::Anpassen(i) => {
                let rechteck = liste.get(i).and_then(Ausschnitt::rechteck).is_some();
                self.zug = None;
                self.anpassen = if self.anpassen == Some(i) || !rechteck {
                    None
                } else {
                    self.ziel = None;
                    Some(i)
                };
            }
            Nachricht::Ziehen {
                k: i,
                griff,
                dx,
                dy,
            } => {
                if self.anpassen == Some(i)
                    && let Some(kasten) = liste.get(i).and_then(Ausschnitt::rechteck)
                {
                    self.zug = Some(Zug {
                        k: i,
                        jetzt: ziehen(kasten, griff, dx, dy),
                    });
                }
            }
            Nachricht::ZiehenEnde => {
                let Some(z) = self.zug.take() else {
                    return Task::none();
                };
                if let Some(a) = liste.get(z.k)
                    && a.rechteck().is_some_and(|alt| alt != z.jetzt)
                {
                    let ort = a.ort;
                    aendern(k, tr!("Rahmen anpassen", "Adjust frame"), |s| {
                        form_setzen(s, zi, ort, z.jetzt, None)
                    });
                }
            }
            Nachricht::NeuZeichnen(i) => {
                let Some(a) = liste.get(i) else {
                    return Task::none();
                };
                if a.kasten.is_some() {
                    let ort = a.ort;
                    aendern(k, tr!("Form verwerfen", "Discard shape"), |s| match ort {
                        Ort::Wortbild(nr) => unsicher::wortbild_form_verwerfen(s, zi, nr),
                        Ort::Ausschnitt(j) => ausschnitt_mut(s, zi, j).is_some_and(|e| {
                            let kasten = e.shift_remove("kasten").is_some();
                            e.shift_remove("umriss").is_some() || kasten
                        }),
                    });
                }
                self.anpassen = None;
                self.zug = None;
                self.ziel = Some(Ziel::Form(i));
            }
            Nachricht::Entfernen(i) => {
                let Some(a) = liste.get(i) else {
                    return Task::none();
                };
                let ort = a.ort;
                aendern(
                    k,
                    tr!("Ausschnitt entfernen", "Remove detail"),
                    |s| match ort {
                        Ort::Wortbild(nr) => unsicher::wortbild_entfernen(s, zi, nr),
                        Ort::Ausschnitt(j) => {
                            let Some(z) = s.zeile_mut(zi) else {
                                return false;
                            };
                            let Some(l) = z.get_mut("ausschnitte").and_then(Value::as_array_mut)
                            else {
                                return false;
                            };
                            if j >= l.len() {
                                return false;
                            }
                            l.remove(j);
                            if l.is_empty() {
                                z.shift_remove("ausschnitte");
                            }
                            true
                        }
                    },
                );
                // Die Zählung der Ausschnitte kann sich verschoben haben.
                self.ziel = None;
                self.anpassen = None;
                self.zug = None;
                self.ueber = None;
                self.lesung.clear();
            }
            Nachricht::Rahmen(r) => {
                return self.form_empfangen(k, zi, &liste, r, None);
            }
            Nachricht::Umriss(p) => {
                let verh = k.seite().map_or(1.0, seitenverhaeltnis);
                let Some((kasten, umriss)) = umriss_fertig(&p, verh) else {
                    return Task::none();
                };
                return self.form_empfangen(k, zi, &liste, kasten, Some(umriss));
            }
            Nachricht::Neu(id) => {
                if let Some(j) = self
                    .arten
                    .iter()
                    .position(|a| a.id == id && !a.ist_kurzschrift())
                {
                    self.anpassen = None;
                    self.zug = None;
                    self.ziel = Some(Ziel::Neu(j));
                }
            }
            Nachricht::IstKurzschrift => {}
        }
        Task::none()
    }
}

// ---------- Ansicht ----------

impl Bildausschnitte {
    /// Eine Reihe des Reiters.
    fn reihe<'a>(
        &'a self,
        o: &'a OffeneSeite,
        i: usize,
        a: Ausschnitt,
        gilt: bool,
    ) -> Element<'a, Message> {
        let kurz = self.arten.get(a.art).is_some_and(Art::ist_kurzschrift);
        let mut kopf = Row::new()
            .spacing(8)
            .align_y(Alignment::Center)
            .push(text(a.marke.clone()).size(13).font(stil::SANS_HALBFETT));
        kopf = kopf.push(match (&o.bild, a.kasten) {
            (Some((h, w, hh)), Some(k)) => bild_ausschnitt(h, *w, *hh, k),
            _ => text(if a.rahmen {
                tr!("ohne Form", "no shape")
            } else {
                tr!("kein Rahmen", "no frame")
            })
            .size(12)
            .style(stil::gedaempft)
            .into(),
        });
        if kurz {
            // Ungelesenes (auch jede Stelle der Maschine) nur als ∿, nie eine Lesung.
            kopf = kopf.push(match a.lesung() {
                Some(l) => text(l)
                    .size(13)
                    .font(iced::Font {
                        style: iced::font::Style::Italic,
                        ..stil::MONO
                    })
                    .color(stil::BLAU),
                None => text("∿").size(13).font(stil::MONO).color(stil::VIOLETT),
            });
        }
        kopf = kopf.push(space::horizontal());
        if a.kasten.is_some() {
            let (pfad, tipp) = if a.quelle == "auto" {
                (SYMBOL_GESCHAETZT, GESCHAETZT.t())
            } else {
                (SYMBOL_GEPRUEFT, GEPRUEFT.t())
            };
            kopf = kopf.push(hinweis(symbol(pfad, 16.0, stil::BLAU), tipp));
        }

        let knopf = |t: &'a str, n: Option<Nachricht>, aktiv: bool| {
            button(text(t).size(12))
                .padding([3, 8])
                .style(if aktiv {
                    stil::flach_aktiv
                } else {
                    stil::knopf
                })
                .on_press_maybe(n.map(nachricht))
        };
        let foto_da = o.foto_ungeprueft.is_none();
        let gesperrt = |tipp: &'static str| {
            if foto_da {
                tipp
            } else {
                crate::felder_werkzeug::FOTO_UNGEPRUEFT.t()
            }
        };
        let mut knoepfe = Row::new().spacing(6).align_y(Alignment::Center);
        if a.kasten.is_some() && a.quelle == "auto" && !a.eigen {
            knoepfe = knoepfe.push(hinweis(
                knopf(
                    tr!("passt", "fits"),
                    foto_da.then_some(Nachricht::Passt(i)),
                    false,
                ),
                gesperrt(PASST_TIPP.t()),
            ));
        }
        if a.kasten.is_some() {
            let frei = a.umriss.is_some();
            let an = gilt && self.anpassen == Some(i);
            knoepfe = knoepfe.push(hinweis(
                knopf(
                    tr!("Anpassen", "Adjust"),
                    (!frei && foto_da).then_some(Nachricht::Anpassen(i)),
                    an,
                ),
                gesperrt(if frei {
                    ANPASSEN_FREI.t()
                } else {
                    ANPASSEN_TIPP.t()
                }),
            ));
        }
        let wartet = gilt && self.ziel == Some(Ziel::Form(i));
        let neu_titel = if wartet {
            tr!("jetzt ⇧ im Foto …", "now ⇧ in the photo …")
        } else if a.kasten.is_some() {
            tr!("Neu zeichnen", "Redraw")
        } else {
            tr!("einrahmen", "frame")
        };
        knoepfe = knoepfe.push(hinweis(
            knopf(
                neu_titel,
                foto_da.then_some(Nachricht::NeuZeichnen(i)),
                wartet,
            ),
            gesperrt(if wartet {
                WARTET_TIPP.t()
            } else {
                NEU_ZEICHNEN_TIPP.t()
            }),
        ));
        if a.rahmen {
            knoepfe = knoepfe.push(hinweis(
                knopf(
                    tr!("Entfernen", "Remove"),
                    Some(Nachricht::Entfernen(i)),
                    false,
                ),
                ENTFERNEN_TIPP.t(),
            ));
        }

        let mut c = Column::new().spacing(6).push(kopf).push(knoepfe.wrap());
        if kurz && matches!(a.ort, Ort::Wortbild(_)) {
            let wert = if gilt {
                self.lesung.get(&i).map_or("", String::as_str)
            } else {
                ""
            };
            let platz = if a.ungelesen {
                tr!("Lesung ↵", "Reading ↵")
            } else {
                tr!("andere Lesung ↵", "other reading ↵")
            };
            let feld = text_input(platz, wert)
                .size(13)
                .padding([4, 8])
                .style(stil::feld)
                .on_input(move |t| nachricht(Nachricht::Lesung(i, t)))
                .on_submit(nachricht(Nachricht::Lesen(i)));
            let mut zeile = Row::new().spacing(6).align_y(Alignment::Center).push(feld);
            // Vermutung der Abschrift nur als Tooltip und nur von einem Menschen (R84).
            if let Some(v) = a.vermutung {
                zeile = zeile.push(info(trf!(
                    "Vermutung der Abschrift: {v}",
                    "Guess of the transcription: {v}"
                )));
            }
            c = c.push(zeile);
        }
        let hervor = gilt && self.ueber == Some(i);
        mouse_area(
            container(c)
                .padding([6, 8])
                .width(Length::Fill)
                .style(stil::auswahl_karte(hervor)),
        )
        .on_enter(nachricht(Nachricht::Ueber(Some(i))))
        .on_exit(nachricht(Nachricht::Ueber(None)))
        .into()
    }
}

/// Das Wortbild aus dem Foto (Ausschnitt des geladenen Bildes, ohne neue Bilddaten).
fn bild_ausschnitt<'a>(
    h: &iced::widget::image::Handle,
    breite: u32,
    hoehe: u32,
    k: [f64; 4],
) -> Element<'a, Message> {
    let px = |v: f64, g: u32| (v.clamp(0.0, 1.0) * f64::from(g)).round() as u32;
    let (x0, y0) = (px(k[0], breite), px(k[1], hoehe));
    let (x1, y1) = (px(k[2], breite), px(k[3], hoehe));
    let (w, hh) = (x1.saturating_sub(x0).max(1), y1.saturating_sub(y0).max(1));
    let anzeige_h = 34.0_f32;
    let anzeige_w = (anzeige_h * w as f32 / hh as f32).clamp(12.0, 160.0);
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
    .into()
}

/// Ein Rahmen im Foto: Rechteck oder Umriss, `BLAU`, geschätzt gestrichelt.
fn rahmen_zeichnen(
    frame: &mut Frame,
    a: &Ausschnitt,
    kasten: [f64; 4],
    pt: &impl Fn(f64, f64) -> Point,
    hervor: bool,
) {
    let form = match &a.umriss {
        Some(p) if p.len() > 1 => Path::new(|b| {
            b.move_to(pt(p[0][0], p[0][1]));
            for q in &p[1..] {
                b.line_to(pt(q[0], q[1]));
            }
            b.close();
        }),
        _ => {
            let (lo, ru) = (pt(kasten[0], kasten[1]), pt(kasten[2], kasten[3]));
            Path::rectangle(lo, Size::new(ru.x - lo.x, ru.y - lo.y))
        }
    };
    if hervor {
        frame.fill(
            &form,
            Color {
                a: 0.35,
                ..stil::HELLBLAU
            },
        );
    }
    let breite = if hervor { 3.0 } else { 1.5 };
    let strich = Stroke::default().with_color(stil::BLAU).with_width(breite);
    let strich = if a.quelle == "auto" {
        Stroke {
            line_dash: LineDash {
                segments: &[5.0, 3.0],
                offset: 0,
            },
            ..strich
        }
    } else {
        strich
    };
    frame.stroke(&form, strich);
}
