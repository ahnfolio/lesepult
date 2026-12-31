//! Spiegelseite (Task 25g; Entwurf `2026-12-06-spiegelseite-textfelder-design.md`,
//! „Spiegelseite“, „Leere Seite – wo klicke ich hin?“, „Festlegungen nach der
//! Gegenlesung“): Neben dem Foto steht jedes Feld und jede Zeile der Abschrift an ihrer
//! Stelle, mit ihrer Formatierung statt Klammern. Ein Klick setzt die Schreibmarke; dort
//! wird getippt wie in einem Textprogramm ([`bearbeiten`], Task 25h).
//!
//! Aufbau:
//! * [`bauen`]: der Satz des Kerns ([`setzen`], gemessen mit [`IcedBreitenmass`]) und je
//!   Teil einer Zeile ein Absatz ([`Absatz`], `Paragraph::with_spans`) in der
//!   Bezugsgröße [`BEZUG`]. Die Stücke kommen aus der Liste ([`abschrift::stuecke`]): so
//!   haben Stellen, Kurzschrift-Platzhalter `∿` und die Formate der Zusätze überall
//!   dasselbe Aussehen. Kurzschrift-Stellen zeigen nur `∿`, nie die Lesung der Maschine.
//!   Zeilen, die das Zeilenmodell nicht darstellen kann, stehen mit Klammern in `MONO`.
//! * [`treffer`]: Punkt ↔ Schreibmarke ohne Fenster (Zeile zurückdrehen, Stauchung
//!   herausrechnen, `hit_test`; Schreibmarke über `grapheme_position`).
//! * [`zeichnen`]: was gezeichnet wird, als Liste ([`zeichnen::Strich`], ohne Fenster
//!   prüfbar), und das Malen in einen Canvas-`Frame`.
//! * [`Spiegelseite`]: das Widget (`iced::advanced::Widget`).
//!
//! **Drehen und Stauchen:** iceds `Renderer::with_transformation` kennt nur Verschieben
//! und gleichmäßiges Skalieren. Die Geometrie-Ebene (`Frame::rotate`,
//! `Frame::scale_nonuniform`) dreht und staucht beliebig; die Zeichen werden dort als
//! Umrisse der Schrift gefüllt (wie iceds `Text::draw_with` für gedrehten Text), aus
//! demselben Absatz, an dem auch der Treffer misst.
//!
//! **Kopplung:** Gekoppelt teilt die Spiegelseite die Ansicht des Fotos (gleicher
//! Ausschnitt, gleicher Zoom; [`OffeneSeite::spiegel_sicht`]); entkoppelt hat sie eine
//! eigene. Die Zeile der Schreibmarke ist die gewählte Zeile aller bisherigen Abläufe
//! (Inspektor, Band, Foto-Markierung, Suche); ein Klick lässt das Foto folgen
//! wie ein Klick in die Liste.

pub mod bearbeiten;
pub mod treffer;
mod widget;
pub mod zeichnen;

pub use widget::{Spiegelseite, befehl_nimmt};

use std::cell::RefCell;
use std::collections::HashMap;

use iced::advanced::text::{Alignment as TextAlignment, Paragraph as _, Shaping, Span, Wrapping};
use iced::alignment::Vertical;
use iced::font::{self, Font};
use iced::widget::text::LineHeight;
use iced::widget::{button, center, container, space, stack};
use iced::{Color, Element, Pixels, Point, Size, Task, Vector};
use lesepult_kern::auszeichnung::zerlegen;
use lesepult_kern::satz::{
    Breitenmass, FeldSatz, TeilSatz, ZeilenSatz, kurzschrift_bereiche, setzen,
};
use lesepult_kern::schreibmarke::{Auswahl, Marke};
use lesepult_kern::seite::Seite;
use lesepult_kern::zeilenmodell::aus_auszeichnung;
use serde_json::Value;

use crate::abschrift::{self, KLEIN, Stueck};
use crate::app::{App, Message};
use crate::foto::FotoAnsicht;
use crate::inspektor::InspektorReiter;
use crate::kopplung::Quelle;
use crate::layout_vorschau::VorschauNachricht;
use crate::projekt::ProjektTab;
use crate::pruefen::OffeneSeite;
use crate::zusaetze::Zusatz;
use gestalt::{stil, t};
use treffer::{Klick, Schwebend};

/// Schriftgröße, in der die Absätze gesetzt und gemessen werden (Bildschirmpunkte);
/// gezeichnet wird skaliert auf die Größe des Feldes.
pub const BEZUG: f32 = 32.0;
/// Zeilenhöhe der Absätze, Anteil an [`BEZUG`].
pub const ZEILENHOEHE: f32 = 1.25;
/// Id des Behälters der Spiegelseite (Lage in Tests).
pub const SPIEGELSEITE: iced::widget::Id = iced::widget::Id::new("spiegelseite");
/// Deckkraft des Fotos hinter der Spiegelseite („Foto durchscheinen“).
pub const DURCHSCHEIN: f32 = 0.25;

/// Ein Absatz der Spiegelseite: der Absatz der Textschicht von iced (cosmic-text). Die
/// App zeichnet mit iceds Renderer, dessen Absätze genau dieser Typ sind.
pub type Absatz = iced::advanced::graphics::text::Paragraph;

pub use gestalt::mass::schriften_laden;

fn absatz_mit(text: &str, groesse: f32, zeilenhoehe: f32) -> Absatz {
    Absatz::with_text(iced::advanced::Text {
        content: text,
        bounds: Size::INFINITE,
        size: Pixels(groesse),
        line_height: LineHeight::Absolute(Pixels(zeilenhoehe)),
        font: stil::SANS,
        align_x: TextAlignment::Left,
        align_y: Vertical::Top,
        shaping: Shaping::Advanced,
        wrapping: Wrapping::None,
    })
}

/// Zeilenhöhe der Absätze in Bezugspunkten.
pub fn zeilenhoehe() -> f32 {
    BEZUG * ZEILENHOEHE
}

/// Breitenmaß für den Satz ([`setzen`]): misst mit einem Absatz der Textschicht
/// (`min_width`) in [`BEZUG`] und skaliert linear auf die Größe; gemerkt je Text.
#[derive(Debug)]
pub struct IcedBreitenmass {
    /// Breite / Höhe des Fotos.
    pub verhaeltnis: f64,
    gemerkt: RefCell<HashMap<String, f32>>,
}

impl IcedBreitenmass {
    pub fn neu(verhaeltnis: f64) -> IcedBreitenmass {
        IcedBreitenmass {
            verhaeltnis,
            gemerkt: RefCell::default(),
        }
    }

    /// Breite von `text` in Bezugspunkten.
    pub fn bezugsbreite(&self, text: &str) -> f32 {
        if let Some(b) = self.gemerkt.borrow().get(text) {
            return *b;
        }
        let b = absatz_mit(text, BEZUG, zeilenhoehe()).min_width();
        self.gemerkt.borrow_mut().insert(text.to_owned(), b);
        b
    }
}

impl Breitenmass for IcedBreitenmass {
    fn breite(&self, text: &str, groesse: f64) -> f64 {
        f64::from(self.bezugsbreite(text)) / f64::from(BEZUG) * groesse / self.verhaeltnis
    }
}

/// Ein Stück Text eines Teils mit seinem Aussehen und den Modellzeichen, für die es steht.
#[derive(Debug, Clone, PartialEq)]
pub struct Lauf {
    pub text: String,
    pub font: Font,
    /// Aussehen wie in der Liste ([`Stueck`]).
    pub stil: Stueck,
    /// Modellzeichen `[von, bis)`.
    pub von: usize,
    pub bis: usize,
    /// Steht für einen ganzen Bereich (Kurzschrift-Stelle als `∿`): Die Marke steht nur
    /// davor oder dahinter.
    pub atomar: bool,
    /// Index der Stelle in `unsicher`, wenn das Stück in einer `[?…]`-Stelle liegt.
    pub stelle: Option<usize>,
}

impl Lauf {
    /// Ein Platzhalter `∿` (Kurzschrift, ungelesen): als Kästchen gezeichnet.
    pub fn kaestchen(&self) -> bool {
        self.text == "∿"
    }

    /// Schriftgröße in Bezugspunkten.
    pub fn groesse(&self) -> f32 {
        if self.stil.klein {
            BEZUG * KLEIN
        } else {
            BEZUG
        }
    }
}

/// Ein gezeigtes Zeichen eines Teils: Byte im Text des Absatzes und die Modellzeichen
/// `[von, bis)`, für die es steht.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Zeichen {
    pub byte: usize,
    pub von: usize,
    pub bis: usize,
}

/// Ein Teil einer Zeile, gesetzt und als Absatz aufgebaut.
#[derive(Debug, Clone)]
pub struct TeilBau {
    pub teil: TeilSatz,
    pub laeufe: Vec<Lauf>,
    /// Gezeigter Text (alle Läufe).
    pub text: String,
    pub zeichen: Vec<Zeichen>,
    pub absatz: Absatz,
    /// Natürliche Breite in Bezugspunkten.
    pub breite: f32,
    /// Grundlinie der Schrift im Absatz (Bezugspunkte von oben).
    pub grundlinie: f32,
}

/// Eine Zeile der Spiegelseite.
#[derive(Debug, Clone)]
pub struct ZeilenBau {
    pub satz: ZeilenSatz,
    pub teile: Vec<TeilBau>,
    /// Kein Text (höchstens Leerzeichen): Schreiblinie.
    pub leer: bool,
    /// Zeilennummer (`n`), wie in der Liste.
    pub nummer: String,
}

/// Die aufgebaute Seite.
#[derive(Debug, Clone)]
pub struct Bau {
    pub felder: Vec<FeldSatz>,
    pub zeilen: Vec<ZeilenBau>,
    /// Die Seite hat eigene `felder` (sonst ist die ganze Seite ein Feld, ohne Rahmen).
    pub felder_sichtbar: bool,
    /// Eine Seite ohne Foto: Fehlende Lagen sind dort kein Mangel.
    pub ohne_foto: bool,
}

/// Seite ohne Text (alle Zeilen leer oder keine Zeilen).
pub fn ohne_text(s: &Seite) -> bool {
    (0..s.zeilen_anzahl()).all(|i| {
        s.zeile(i)
            .and_then(|z| z.get("text"))
            .and_then(Value::as_str)
            .is_none_or(|t| t.trim().is_empty())
    })
}

/// Absatz aus Läufen in der Bezugsgröße.
fn absatz(laeufe: &[Lauf]) -> Absatz {
    let spans: Vec<Span<'_, (), Font>> = laeufe
        .iter()
        .map(|l| {
            Span::new(l.text.as_str())
                .font(l.font)
                .size(l.groesse())
                .line_height(LineHeight::Absolute(Pixels(zeilenhoehe())))
        })
        .collect();
    Absatz::with_spans(iced::advanced::Text {
        content: spans.as_slice(),
        bounds: Size::INFINITE,
        size: Pixels(BEZUG),
        line_height: LineHeight::Absolute(Pixels(zeilenhoehe())),
        font: stil::SANS,
        align_x: TextAlignment::Left,
        align_y: Vertical::Top,
        shaping: Shaping::Advanced,
        wrapping: Wrapping::None,
    })
}

/// Grundlinie der ersten Zeile des Absatzes (ohne Text: wie eine Zeile der Bezugsgröße).
fn grundlinie(a: &Absatz) -> f32 {
    a.buffer()
        .layout_runs()
        .next()
        .map_or(zeilenhoehe() / 2.0 + BEZUG * 0.35, |r| r.line_y)
}

fn teil_bauen(teil: &TeilSatz, laeufe: Vec<Lauf>) -> TeilBau {
    let mut text = String::new();
    let mut zeichen = Vec::new();
    for l in &laeufe {
        for (i, c) in l.text.chars().enumerate() {
            let (von, bis) = if l.atomar {
                (l.von, l.bis)
            } else {
                (l.von + i, l.von + i + 1)
            };
            zeichen.push(Zeichen {
                byte: text.len(),
                von,
                bis,
            });
            text.push(c);
        }
    }
    let absatz = absatz(&laeufe);
    TeilBau {
        teil: teil.clone(),
        breite: absatz.min_width(),
        grundlinie: grundlinie(&absatz),
        laeufe,
        text,
        zeichen,
        absatz,
    }
}

/// Font eines Stücks: IBM Plex Sans in Gewicht und Lage des Stücks.
fn font_von(s: &Stueck) -> Font {
    Font {
        weight: s.gewicht,
        style: if s.kursiv {
            font::Style::Italic
        } else {
            font::Style::Normal
        },
        ..stil::SANS
    }
}

/// Die Läufe eines Teils aus den Stücken der Liste (ohne die Zeichen `˄`/`˅`, die die
/// Liste vor Eingefügtem zeigt: hier ist es hoch- bzw. tiefgestellt).
fn laeufe_aus(
    seg: &[Stueck],
    teil: &TeilSatz,
    stellen: &[(std::ops::Range<usize>, usize)],
) -> Vec<Lauf> {
    let zaehlen: Vec<&Stueck> = seg.iter().filter(|s| s.zaehlt).collect();
    zaehlen
        .iter()
        .enumerate()
        .map(|(j, s)| {
            let von = s.zeichen;
            let bis = zaehlen.get(j + 1).map_or(teil.bis, |n| n.zeichen).max(von);
            let n = s.text.chars().count();
            Lauf {
                text: s.text.clone(),
                font: font_von(s),
                stil: (*s).clone(),
                von,
                bis,
                atomar: n != bis - von,
                stelle: stellen
                    .iter()
                    .find(|(r, _)| r.contains(&von))
                    .map(|(_, k)| *k),
            }
        })
        .collect()
}

/// Läufe eines Teils einer Quelltext-Zeile: roher Text mit Klammern in `MONO`; jede
/// Kurzschrift ([`kurzschrift_bereiche`], rohe Zeichen) steht als ein atomares `∿`, nie
/// mit der Lesung darin.
fn quelltext_laeufe(zeichen: &[char], t: &TeilSatz, kurz: &[std::ops::Range<usize>]) -> Vec<Lauf> {
    let lauf = |text: String, von: usize, bis: usize, atomar: bool| {
        let mut st = Stueck::neu(text.clone(), von);
        st.farbe = Some(stil::TINTE);
        Lauf {
            text,
            font: stil::MONO,
            stil: st,
            von,
            bis,
            atomar,
            stelle: None,
        }
    };
    let bis = t.bis.min(zeichen.len());
    let mut aus = Vec::new();
    let mut i = t.von.min(bis);
    let mut von = i;
    while i < bis {
        if let Some(r) = kurz.iter().find(|r| r.contains(&i)) {
            if von < i {
                aus.push(lauf(zeichen[von..i].iter().collect(), von, i, false));
            }
            let ende = r.end.min(bis);
            aus.push(lauf("∿".into(), i, ende, ende - i != 1));
            i = ende;
            von = i;
        } else {
            i += 1;
        }
    }
    if von < bis {
        aus.push(lauf(zeichen[von..bis].iter().collect(), von, bis, false));
    }
    aus
}

/// Baut die Seite auf: Satz und je Teil einer Zeile die Läufe und den Absatz.
/// `verhaeltnis` = Breite / Höhe des Fotos.
pub fn bauen(seite: &Seite, verhaeltnis: f64, zusaetze: &[Box<dyn Zusatz>]) -> Bau {
    bauen_mit(seite, &IcedBreitenmass::neu(verhaeltnis), zusaetze, None)
}

/// Wie [`bauen`], mit dem Breitenmaß `mass` (es merkt sich gemessene Texte). Mit `alt =
/// (bau, i)` werden alle Zeilen außer `i` aus `bau` übernommen, deren Satz gleich
/// geblieben ist (Tippen in der offenen Zeile `i` baut nur sie neu, Task 25h); dafür muss
/// die Seite sonst dieselbe sein wie beim Bau von `bau`.
pub fn bauen_mit(
    seite: &Seite,
    mass: &IcedBreitenmass,
    zusaetze: &[Box<dyn Zusatz>],
    alt: Option<(&Bau, usize)>,
) -> Bau {
    let satz = setzen(seite, mass.verhaeltnis, mass);
    let alt = alt.filter(|(b, _)| b.zeilen.len() == satz.zeilen.len() && b.felder == satz.felder);
    let zeilen = satz
        .zeilen
        .iter()
        .enumerate()
        .map(|(j, zs)| match alt {
            Some((b, i)) if zs.zeile != i && b.zeilen[j].satz == *zs => b.zeilen[j].clone(),
            _ => zeile_bauen(seite, zs, zusaetze),
        })
        .collect();
    Bau {
        felder: satz.felder,
        zeilen,
        felder_sichtbar: seite
            .doc()
            .get("felder")
            .and_then(Value::as_array)
            .is_some_and(|l| !l.is_empty()),
        ohne_foto: lesepult_kern::bilder::ohne_foto(seite),
    }
}

/// Eine Zeile aus ihrem Satz aufbauen.
fn zeile_bauen(seite: &Seite, zs: &ZeilenSatz, zusaetze: &[Box<dyn Zusatz>]) -> ZeilenBau {
    let z = seite.ansicht(zs.zeile);
    let text = z.as_ref().map_or("", |z| z.text.as_str());
    let teile = if zs.quelltext {
        let zeichen: Vec<char> = text.chars().collect();
        let kurz = seite
            .zeile(zs.zeile)
            .map(kurzschrift_bereiche)
            .unwrap_or_default();
        zs.teile
            .iter()
            .map(|t| teil_bauen(t, quelltext_laeufe(&zeichen, t, &kurz)))
            .collect()
    } else {
        let segmente = match &z {
            Some(z) => abschrift::stuecke(z, &zerlegen(text), zusaetze),
            None => Vec::new(),
        };
        let stellen: Vec<(std::ops::Range<usize>, usize)> = aus_auszeichnung(text)
            .map(|m| {
                m.stellen()
                    .into_iter()
                    .filter_map(|s| Some((s.bereich, s.herkunft?)))
                    .collect()
            })
            .unwrap_or_default();
        zs.teile
            .iter()
            .enumerate()
            .map(|(j, t)| {
                let seg = segmente.get(j).map_or(&[][..], Vec::as_slice);
                teil_bauen(t, laeufe_aus(seg, t, &stellen))
            })
            .collect()
    };
    ZeilenBau {
        satz: zs.clone(),
        teile,
        leer: text.trim().is_empty(),
        nummer: z.map_or_else(|| (zs.zeile + 1).to_string(), |z| z.n.to_string()),
    }
}

// ---------- Zustand der App ----------

/// Die Schreibmarke der Spiegelseite (Zustand der App; die Seite ändert sich dadurch
/// nicht).
#[derive(Debug, Clone, PartialEq)]
pub struct Schreibmarke {
    /// Markierter Bereich; ohne Markierung `anker == marke`.
    pub auswahl: Auswahl,
    /// Schwebende Marke in freier Fläche eines Feldes: Die Zeile entsteht erst mit dem
    /// ersten getippten Zeichen (Task 25h).
    pub schwebend: Option<Schwebend>,
}

/// Nachrichten der Spiegelseite.
#[derive(Debug, Clone, PartialEq)]
pub enum SpiegelNachricht {
    /// Klick (mit ⇧: Markierung bis hierher).
    Klick {
        klick: Klick,
        erweitern: bool,
    },
    /// Ziehen mit gedrückter Taste: die Marke ist hier, der Anker bleibt.
    Ziehen(Marke),
    /// Doppelklick: das Wort an dieser Stelle markieren.
    Doppelklick(Marke),
    /// Der Zeiger steht über dieser Zeile (ihr Kasten wird im Foto hervorgehoben).
    Hover(Option<usize>),
    /// Cmd/Strg+Mausrad: zoomen um den Punkt `um` der Spiegelseite.
    Zoom {
        faktor: f32,
        um: Point,
    },
    /// Mausrad: verschieben (Bildschirmpunkte).
    Verschieben(Vector),
    /// Größe der Spiegelseite (vom Widget gemeldet).
    Feld(Size),
    /// Umschalter „Spiegelseite“ / „Liste“.
    Umschalten,
    /// Umschalter „Foto durchscheinen“.
    Durchscheinen,
    // Task 25h: Bearbeiten (siehe [`bearbeiten`]).
    /// Text an der Schreibmarke (Taste, Eingabemethode).
    Tippen(String),
    /// ⌫
    Ruecktaste,
    /// Entf
    Entf,
    /// Enter
    Enter,
    /// ←/→/Pos1/Ende, mit ⇧ markierend.
    Bewegen {
        wohin: bearbeiten::Wohin,
        erweitern: bool,
    },
    /// ↑/↓: das Ziel rechnet das Widget aus der Geometrie des Satzes.
    Gehe {
        marke: Marke,
        erweitern: bool,
    },
    /// Cmd/Strg+A: das Feld der Schreibmarke markieren.
    AllesWaehlen,
    Kopieren,
    Ausschneiden,
    /// Einfügen: der Text der Zwischenablage (`None`: erst lesen).
    Einfuegen(Option<String>),
    /// Ein Format aus dem Kontextmenü (wie die Knöpfe im Band).
    Format(lesepult_kern::zeilenmodell::FormatArt),
    /// Takt: ist die Tipp-Pause um, wird die offene Zeile übernommen.
    Pause(std::time::Instant),
    /// Rechtsklick bei `ort` (Punkt der Spiegelseite), getroffene Stelle `marke`.
    Kontextmenue {
        ort: Point,
        marke: Option<Marke>,
    },
    MenueZu,
    /// „Übernehmen als …“, mit Ziel: dieses wählen.
    UebernehmenAls(Option<crate::zusaetze::uebernehmen::Ziel>),
    /// Dieselbe Auswahl über die Taste, unter der Schreibmarke bei `Point`.
    UebernehmenBei(Point),
    /// Ein Tastendruck in der offenen Auswahl.
    UebernehmenTaste(crate::zusaetze::uebernehmen::Griff),
    /// „Text ab hier eine Zeile tiefer“.
    TextTiefer,
    /// „Text ab hier eine Zeile höher“.
    TextHoeher,
    /// „Zeile im Quelltext bearbeiten“ (Bearbeitungsleiste aus Task 25).
    ImQuelltext,
    /// Ein Klick außerhalb der Spiegelseite (den kein Bedienelement nahm): kein Fokus mehr.
    FokusWeg,
    /// Die offene Zeile, die nicht mehr übernommen werden kann, verwerfen (nur auf
    /// ausdrücklichen Wunsch, aus der Meldung).
    Verwerfen {
        tab: u64,
        rel: String,
    },
}

/// Zeigt die Spiegelseite das Foto blass hinter dem Text? Was auf dieser Seite gewählt
/// wurde; sonst an, solange die Seite keinen Text hat; sonst wie zuletzt im Projekt
/// gewählt.
pub fn durchscheinen_an(tab: &ProjektTab, o: &OffeneSeite) -> bool {
    o.durchscheinen
        .unwrap_or_else(|| ohne_text(&o.seite) || tab.durchscheinen)
}

/// Das Wort um die Marke `m` (Zeichen ohne Leerraum und Tab), für den Doppelklick; ohne
/// Wort dort die Marke selbst.
pub fn wort_um(s: &Seite, m: Marke) -> Auswahl {
    let text = s
        .zeile(m.zeile)
        .and_then(|z| z.get("text"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let zeichen: Vec<char> = match aus_auszeichnung(text) {
        Ok(modell) => modell.klartext().chars().collect(),
        Err(_) => text.chars().collect(),
    };
    let wort = |i: usize| zeichen.get(i).is_some_and(|c| !c.is_whitespace());
    let pos = m.pos.min(zeichen.len());
    let start = if wort(pos) {
        pos
    } else if pos > 0 && wort(pos - 1) {
        pos - 1
    } else {
        return Auswahl { anker: m, marke: m };
    };
    let mut von = start;
    while von > 0 && wort(von - 1) {
        von -= 1;
    }
    let mut bis = start;
    while wort(bis) {
        bis += 1;
    }
    Auswahl {
        anker: Marke {
            zeile: m.zeile,
            pos: von,
        },
        marke: Marke {
            zeile: m.zeile,
            pos: bis,
        },
    }
}

impl OffeneSeite {
    /// Schreibmarke und Hover auf die Seite klemmen (nach Rückgängig, Neu laden): Gibt es
    /// ihre Zeile nicht mehr, fallen sie weg.
    pub fn spiegel_klemmen(&mut self) {
        let n = self.seite.zeilen_anzahl();
        // R81: Nach neuem Laden oder Rückgängig beginnt eine neue Sitzung.
        self.spiegel.sitzung = None;
        // Task 25h: die offene Zeile folgt ihrer Zeile über die id (R55); fehlt sie, bleibt
        // der Text im Modell, Übernehmen lehnt ab.
        if let Some(oz) = self.spiegel.zeile.as_mut() {
            let alt = oz.zeile;
            if let Some(sw) = oz.neu.as_mut() {
                oz.zeile = oz.zeile.min(n);
                sw.marke.zeile = oz.zeile;
            } else {
                let seite = &self.seite;
                let gefunden = match &oz.id {
                    Some(id) => (0..n).find(|&i| {
                        seite
                            .zeile(i)
                            .and_then(|z| z.get("id"))
                            .and_then(Value::as_str)
                            == Some(id.as_str())
                    }),
                    None => (oz.zeile < n).then_some(oz.zeile),
                };
                match gefunden {
                    Some(i) => oz.zeile = i,
                    None => oz.verwaist = true,
                }
            }
            if !oz.verwaist
                && let Some(s) = self.schreibmarke.as_mut()
                && s.auswahl.marke.zeile == alt
            {
                let m = Marke {
                    zeile: oz.zeile,
                    pos: s.auswahl.marke.pos.min(oz.modell.len()),
                };
                s.auswahl = Auswahl { anker: m, marke: m };
            }
        }
        let offen = self
            .spiegel
            .zeile
            .as_ref()
            .filter(|z| !z.verwaist)
            .map(|z| z.zeile);
        let grenze = |i: usize| i >= n && Some(i) != offen;
        if self.schreibmarke.as_ref().is_some_and(|s| {
            s.schwebend.is_none()
                && (grenze(s.auswahl.anker.zeile) || grenze(s.auswahl.marke.zeile))
        }) {
            self.schreibmarke = None;
        }
        if self.spiegel_hover.is_some_and(|i| i >= n) {
            self.spiegel_hover = None;
        }
    }

    /// Die Auswahl, die die Spiegelseite zeigt: die Schreibmarke, wenn sie in der
    /// gewählten Zeile steht (oder schwebt), sonst der Anfang der gewählten Zeile.
    pub fn spiegel_auswahl(&self) -> Option<Auswahl> {
        match (&self.schreibmarke, self.auswahl) {
            (Some(s), _) if s.schwebend.is_some() || self.spiegel.zeile.is_some() => {
                Some(s.auswahl)
            }
            (Some(s), Some(i)) if s.auswahl.marke.zeile == i => Some(s.auswahl),
            (_, Some(i)) => {
                let m = Marke { zeile: i, pos: 0 };
                Some(Auswahl { anker: m, marke: m })
            }
            _ => None,
        }
    }
}

impl App {
    /// Nachrichten der Spiegelseite (siehe Moduldoku).
    pub(crate) fn spiegel_nachricht(&mut self, n: SpiegelNachricht) -> Task<Message> {
        // Klick, Ziehen, Rechtsklick in die Spiegelseite: sie hat den Tastaturfokus.
        if matches!(
            n,
            SpiegelNachricht::Klick { .. }
                | SpiegelNachricht::Ziehen(_)
                | SpiegelNachricht::Doppelklick(_)
                | SpiegelNachricht::Kontextmenue { .. }
        ) && let Some(o) = self.projekt_mut().and_then(|t| t.offen.as_mut())
        {
            o.spiegel.fokus = true;
        }
        match n {
            SpiegelNachricht::Klick { klick, erweitern } => {
                // Ein Klick verlässt eine im Feld bearbeitete Zeile: übernehmen.
                if self.editor().is_some() && !self.editor_uebernehmen() {
                    return Task::none();
                }
                let Some(tab) = self
                    .navigierbar()
                    .map(|o| {
                        o.spiegel.menue = None;
                    })
                    .and(self.projekt().map(|t| t.id))
                else {
                    return Task::none();
                };
                match klick {
                    Klick::Marke { marke, stelle } => {
                        // Die Marke steht nie in einem Kurzschrift-Platzhalter.
                        let (anker, marke) = match self.navigierbar() {
                            Some(o) => {
                                let anker = match &o.schreibmarke {
                                    Some(s) if erweitern && s.schwebend.is_none() => {
                                        s.auswahl.anker
                                    }
                                    _ => marke,
                                };
                                let hin = erweitern.then_some(marke > anker);
                                let s = bearbeiten::anzeige(o);
                                let marke = Marke {
                                    zeile: marke.zeile,
                                    pos: bearbeiten::einrasten(
                                        &bearbeiten::platzhalter(&s, marke.zeile),
                                        marke.pos,
                                        hin,
                                    ),
                                };
                                (if erweitern { anker } else { marke }, marke)
                            }
                            None => return Task::none(),
                        };
                        // Verlässt die Marke die offene Zeile, wird sie übernommen.
                        if !self.spiegel_waehlen(tab, Auswahl { anker, marke }) {
                            return Task::none();
                        }
                        if let Some(o) = self.navigierbar() {
                            o.stelle = stelle;
                            // Ihre Lesarten stehen rechts in der Spalte.
                            if stelle.is_some() {
                                o.inspektor = InspektorReiter::Unsicher;
                            }
                        }
                        // Gekoppelt ist die Spiegelseite das Foto: die Zeile steht schon,
                        // wo geklickt wurde, nichts verschiebt sich (sonst träfe der
                        // zweite Klick eines Doppelklicks anderen Text). Entkoppelt folgt
                        // das Foto der Zeile.
                        if self.projekt().is_some_and(|t| t.gekoppelt) {
                            return Task::none();
                        }
                        return self.ansicht_geaendert(Quelle::Auswahl);
                    }
                    Klick::Schwebend(s) => {
                        if !self.spiegel_uebernehmen_in(tab) {
                            return Task::none();
                        }
                        let Some(o) = self.navigierbar() else {
                            return Task::none();
                        };
                        o.schreibmarke = Some(Schreibmarke {
                            auswahl: Auswahl {
                                anker: s.marke,
                                marke: s.marke,
                            },
                            schwebend: Some(s),
                        });
                        o.auswahl = None;
                        o.stelle = None;
                    }
                }
            }
            SpiegelNachricht::Ziehen(m) => {
                let Some(tab) = self
                    .navigierbar()
                    .map(|_| ())
                    .and(self.projekt().map(|t| t.id))
                else {
                    return Task::none();
                };
                let Some(o) = self.navigierbar() else {
                    return Task::none();
                };
                let anker = match &o.schreibmarke {
                    Some(s) if s.schwebend.is_none() => s.auswahl.anker,
                    _ => m,
                };
                let s = bearbeiten::anzeige(o);
                let m = Marke {
                    zeile: m.zeile,
                    pos: bearbeiten::einrasten(
                        &bearbeiten::platzhalter(&s, m.zeile),
                        m.pos,
                        Some(m > anker),
                    ),
                };
                drop(s);
                self.spiegel_waehlen(tab, Auswahl { anker, marke: m });
            }
            SpiegelNachricht::Doppelklick(m) => {
                let Some(tab) = self
                    .navigierbar()
                    .map(|_| ())
                    .and(self.projekt().map(|t| t.id))
                else {
                    return Task::none();
                };
                let Some(o) = self.navigierbar() else {
                    return Task::none();
                };
                let a = wort_um(&bearbeiten::anzeige(o), m);
                self.spiegel_waehlen(tab, a);
            }
            SpiegelNachricht::Hover(i) => {
                if let Some(o) = self.projekt_mut().and_then(|t| t.offen.as_mut()) {
                    // Eine schwebend angelegte Zeile gibt es nur in der Anzeige.
                    let neu = o
                        .spiegel
                        .zeile
                        .as_ref()
                        .filter(|z| z.neu.is_some())
                        .map(|z| z.zeile);
                    let i = match (i, neu) {
                        (Some(i), Some(j)) if i == j => None,
                        (Some(i), Some(j)) if i > j => Some(i - 1),
                        (i, _) => i,
                    };
                    o.spiegel_hover = i.filter(|&i| i < o.seite.zeilen_anzahl());
                }
            }
            SpiegelNachricht::Zoom { faktor, um } => {
                return self.spiegel_bewegen(|a| a.zoomen(faktor, um));
            }
            SpiegelNachricht::Verschieben(v) => {
                return self.spiegel_bewegen(|a| a.verschieben(v));
            }
            SpiegelNachricht::Feld(g) => {
                if let Some(t) = self.projekt_mut()
                    && let foto = crate::anordnung::foto_zu_sehen(t)
                    && let Some(o) = t.offen.as_mut()
                {
                    o.spiegel_feld = Some(g);
                    // Ohne Foto gibt es kein Foto-Feld: Hier passt sich die Seite selbst ein.
                    if !foto {
                        o.feld = Some(g);
                        if o.einpassen_offen || o.eingepasst == Some(o.ansicht) {
                            o.einpassen();
                        }
                    }
                }
            }
            SpiegelNachricht::Umschalten => return self.spiegel_umschalten(),
            SpiegelNachricht::Durchscheinen => {
                let Some(t) = self.projekt_mut() else {
                    return Task::none();
                };
                let Some(o) = t.offen.as_ref() else {
                    return Task::none();
                };
                let an = !durchscheinen_an(t, o);
                t.durchscheinen = an;
                if let Some(o) = t.offen.as_mut() {
                    o.durchscheinen = Some(an);
                }
                let name = t.projekt.name.clone();
                self.einstellungen
                    .ansicht
                    .entry(name)
                    .or_default()
                    .durchscheinen = Some(an);
                return self.einstellungen_speichern();
            }
            n => return self.spiegel_bearbeiten(n),
        }
        Task::none()
    }

    /// Zoomen oder Verschieben auf der Spiegelseite: gekoppelt bewegt sich das Foto mit
    /// (dieselbe Ansicht), entkoppelt nur die Spiegelseite.
    fn spiegel_bewegen(&mut self, f: impl FnOnce(&mut FotoAnsicht)) -> Task<Message> {
        let Some(t) = self.projekt_mut() else {
            return Task::none();
        };
        let gekoppelt = t.gekoppelt;
        let Some(o) = t.offen.as_mut() else {
            return Task::none();
        };
        // Es stünde sonst neben dem Text, zu dem es gehört.
        o.spiegel.menue = None;
        f(o.spiegel_sicht_mut(gekoppelt));
        if gekoppelt {
            self.ansicht_geaendert(Quelle::Foto)
        } else {
            Task::none()
        }
    }

    /// Umschalter „Spiegelseite“ / „Liste“, je Projekt gemerkt. Zurück in der Liste folgt
    /// sie dem Foto (gekoppelt) wie nach dem Öffnen.
    fn spiegel_umschalten(&mut self) -> Task<Message> {
        let Some(t) = self.projekt_mut() else {
            return Task::none();
        };
        t.spiegel = !t.spiegel;
        let (name, an) = (t.projekt.name.clone(), t.spiegel);
        if !an && let Some(o) = t.offen.as_mut() {
            // Die Liste entsteht neu (oben); ausstehende Ziele gelten nicht mehr.
            o.liste_oben = 0.0;
            o.liste_hoehe = None;
            o.liste_erwartet.clear();
        }
        self.einstellungen
            .ansicht
            .entry(name)
            .or_default()
            .spiegelseite = Some(an);
        let folgen = if an {
            Task::none()
        } else {
            self.ansicht_geaendert(Quelle::Foto)
        };
        Task::batch([folgen, self.einstellungen_speichern()])
    }
}

// ---------- Ansicht ----------

/// Größe des Fotos (ohne Foto ein gedachtes Blatt 1000 × 1414).
pub(crate) fn bildgroesse(o: &OffeneSeite) -> Size {
    o.bildgroesse()
        .filter(|g| g.width > 0.0 && g.height > 0.0)
        .unwrap_or(Size::new(1000.0, 1414.0))
}

/// Die Spiegelseite der offenen Seite (rechts neben dem Foto); auf einer Seite ganz ohne
/// Felder und Zeilen mit dem Weg zur Erkennung.
pub fn ansicht<'a>(tab: &'a ProjektTab, o: &'a OffeneSeite) -> Element<'a, Message> {
    let seite: Element<'a, Message> = Element::new(Spiegelseite {
        offen: o,
        zusaetze: &tab.zusaetze,
        sicht: o.spiegel_sicht(tab.gekoppelt),
        durchscheinen: durchscheinen_an(tab, o),
        zettel: crate::merkzettel::marken(tab, o, &bearbeiten::anzeige(o)),
        skalierung: 1.0,
    });
    let leer = o.seite.zeilen_anzahl() == 0
        && o.spiegel.zeile.is_none()
        && o.seite
            .doc()
            .get("felder")
            .and_then(Value::as_array)
            .is_none_or(Vec::is_empty);
    // Immer derselbe Stapel (die Spiegelseite behält so ihren Zustand, etwa den Fokus):
    // Hinweis auf leerer Seite, Kontextmenü.
    let hinweis: Element<'a, Message> = if leer && !o.ohne_foto() {
        // Nur der Knopf; die Erklärung steht im Tooltip (Erklärungen nur als Tooltip).
        let karte = container(gestalt::hinweis(
            button(t(tr!("Felder und Zeilen aus dem Foto …", "Regions and lines from the photo …")).size(13))
                .padding([6, 12])
                .style(stil::knopf)
                .on_press(Message::Vorschau(VorschauNachricht::Erkennen)),
            tr!("Noch keine Felder und Zeilen. Die Erkennung findet sie im Foto; danach in eine \
             Zeile klicken und schreiben.", "No regions and lines yet. Detection finds them in the photo; then click into a line and write."),
        ))
        .padding([12, 16])
        .style(stil::karte);
        center(karte).into()
    } else {
        space().into()
    };
    let menue = bearbeiten::kontextmenue(tab, o).unwrap_or_else(|| space().into());
    container(stack![seite, hinweis, menue])
        .id(SPIEGELSEITE)
        .into()
}

/// Farbe des Textes eines Laufs (ohne eigene Farbe Tinte).
pub fn farbe(l: &Lauf) -> Color {
    l.stil.farbe.unwrap_or(stil::TINTE)
}
