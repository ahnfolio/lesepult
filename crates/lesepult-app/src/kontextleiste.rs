//! Formatknöpfe des Kerns (Task 25) und die Mini-Leiste.
//!
//! Seit Task 25o stehen die Knöpfe immer im Band ([`crate::band`]); hier sind ihre Tabellen:
//! *Lesung* (ich unsicher, falsch gelesen), *Schrift* (unterstrichen, doppelt, gestrichen,
//! Bleistift, rote Tinte), *Lage im Text* (darüber, darunter, umrahmt, eingekreist).
//! „Zeile n bearbeiten“, „Abbrechen“ und „Fertig“ stehen im Kopf der Liste
//! ([`crate::abschrift`]).
//!
//! Über einer nicht leeren Auswahl schwebt die Mini-Leiste mit unsicher, falsch,
//! gestrichen und den Knöpfen der Zusätze mit `in_minileiste` (∿). Die Liste der
//! Abschrift legt sie über die Zeile ([`crate::abschrift`]).

use iced::widget::{Row, button, container, text};
use iced::{Alignment, Element};
use lesepult_kern::zeilenmodell::FormatArt;

use crate::app::Message;
use crate::editor::{Editor, zusatz_knoepfe};
use crate::hilfe;
use crate::zusaetze::Zusatz;
use crate::zusaetze::kontext::Kontext;
use gestalt::{hinweis, stil, symbole};
use sprache::Wort;

/// Höhe der Mini-Leiste (für ihre Lage über der Zeile).
pub const MINI_HOEHE: f32 = 32.0;

/// Ein Formatknopf des Kerns.
pub struct Knopf {
    pub art: FormatArt,
    pub symbol: &'static str,
    pub wort: Wort,
    /// Erklärung (Tooltip), ohne Taste (siehe [`kuerzel`]).
    pub tipp: Wort,
}

const fn k(art: FormatArt, symbol: &'static str, wort: Wort, tipp: Wort) -> Knopf {
    Knopf {
        art,
        symbol,
        wort,
        tipp,
    }
}

/// Die Bedeutung des Formats in [`hilfe::KUERZEL`], falls es eine Taste hat.
fn bedeutung(art: FormatArt) -> Option<&'static str> {
    Some(match art {
        FormatArt::IchUnsicher => hilfe::ICH_UNSICHER.t(),
        FormatArt::Falsch => hilfe::FALSCH.t(),
        FormatArt::Unterstrichen => hilfe::UNTERSTRICHEN.t(),
        FormatArt::Darueber => hilfe::DARUEBER.t(),
        _ => return None,
    })
}

/// Die Taste des Formats aus [`hilfe::KUERZEL`] (leer: keine).
pub fn kuerzel(art: FormatArt) -> &'static str {
    bedeutung(art).map_or("", hilfe::taste)
}

pub const LESUNG: [Knopf; 2] = [
    k(
        FormatArt::IchUnsicher,
        symbole::ICH_UNSICHER,
        Wort::neu("ich unsicher", "I’m unsure"),
        Wort::neu(
            "Ich bin mir hier unsicher (Prüfer): die Auswahl oder das Wort an der Schreibmarke, am Zeilenende das letzte Wort. Ist die Maschine dort schon unsicher: beide unsicher.",
            "I’m unsure here (reviewer): the selection or the word at the cursor, at the end of the line the last word. If the machine is already unsure there: both unsure.",
        ),
    ),
    k(
        FormatArt::Falsch,
        symbole::FALSCH_GELESEN,
        Wort::neu("falsch gelesen", "misread"),
        Wort::neu(
            "Das markierte Wort ist falsch gelesen.",
            "The selected word is misread.",
        ),
    ),
];

pub const SCHRIFT: [Knopf; 5] = [
    k(
        FormatArt::Unterstrichen,
        symbole::UNTERSTRICHEN,
        Wort::neu("unterstrichen", "underlined"),
        Wort::neu("Im Original unterstrichen.", "Underlined in the original."),
    ),
    k(
        FormatArt::Doppelt,
        symbole::DOPPELT,
        Wort::neu("doppelt", "double"),
        Wort::neu(
            "Im Original doppelt unterstrichen.",
            "Double-underlined in the original.",
        ),
    ),
    k(
        FormatArt::Gestrichen,
        symbole::GESTRICHEN,
        Wort::neu("gestrichen", "struck out"),
        Wort::neu(
            "Im Original durchgestrichen.",
            "Struck out in the original.",
        ),
    ),
    k(
        FormatArt::Blei,
        symbole::BLEISTIFT,
        Wort::neu("Bleistift", "pencil"),
        Wort::neu("Mit Bleistift ergänzt.", "Added in pencil."),
    ),
    k(
        FormatArt::Rot,
        symbole::ROTE_TINTE,
        Wort::neu("rote Tinte", "red ink"),
        Wort::neu("Mit roter Tinte geschrieben.", "Written in red ink."),
    ),
];

pub const LAGE: [Knopf; 4] = [
    k(
        FormatArt::Darueber,
        symbole::DARUEBER,
        Wort::neu("darüber", "above"),
        Wort::neu("Über der Zeile eingefügt.", "Inserted above the line."),
    ),
    k(
        FormatArt::Darunter,
        symbole::DARUNTER,
        Wort::neu("darunter", "below"),
        Wort::neu("Unter der Zeile eingefügt.", "Inserted below the line."),
    ),
    k(
        FormatArt::Umrahmt,
        symbole::UMRAHMT,
        Wort::neu("umrahmt", "framed"),
        Wort::neu("Im Original umrahmt.", "Framed in the original."),
    ),
    k(
        FormatArt::Kreis,
        symbole::EINGEKREIST,
        Wort::neu("eingekreist", "circled"),
        Wort::neu(
            "Im Original eingekreist – ohne Auswahl: Kreismarke einfügen.",
            "Circled in the original – without a selection: insert a circle mark.",
        ),
    ),
];

/// Ein Knopf der Mini-Leiste: gedrückt `flach_aktiv`.
fn knopf<'a>(
    beschriftung: &'a str,
    tipp: &'a str,
    art: FormatArt,
    gedrueckt: bool,
) -> Element<'a, Message> {
    hinweis(
        button(text(beschriftung).size(13))
            .padding([4, 8])
            .style(if gedrueckt {
                stil::flach_aktiv
            } else {
                stil::flach
            })
            .on_press(Message::Formatieren(art)),
        tipp,
    )
}

/// Die Mini-Leiste über einer nicht leeren Auswahl (sonst `None`, auch im Quelltext):
/// unsicher, falsch, gestrichen und die Knöpfe der Zusätze mit `in_minileiste` (mit dem
/// ersten Wort ihres Musters beschriftet, etwa „∿“).
pub fn minileiste<'a>(
    editor: &'a Editor,
    zusaetze: &'a [Box<dyn Zusatz>],
    k: &Kontext<'_>,
) -> Option<Element<'a, Message>> {
    let (von, bis) = editor.auswahl();
    if editor.quelltext || von == bis {
        return None;
    }
    let gedrueckt = editor.gedrueckt();
    let mut knoepfe: Vec<Element<'a, Message>> = [
        (&LESUNG[0], tr!("unsicher", "unsure")),
        (&LESUNG[1], tr!("falsch", "misread")),
        (&SCHRIFT[2], tr!("gestrichen", "struck out")),
    ]
    .into_iter()
    .map(|(k, wort)| {
        let tipp = bedeutung(k.art).map_or(k.tipp.t(), |b| hilfe::mit_taste(k.tipp.t(), b));
        knopf(wort, tipp, k.art, gedrueckt.contains(&k.art))
    })
    .collect();
    for b in zusatz_knoepfe(zusaetze, k)
        .into_iter()
        .filter(|b| b.in_minileiste)
    {
        let kurz = b.muster.split_whitespace().next().unwrap_or(b.muster);
        knoepfe.push(knopf(kurz, b.hinweis, b.art, gedrueckt.contains(&b.art)));
    }
    Some(
        container(
            Row::with_children(knoepfe)
                .spacing(2)
                .align_y(Alignment::Center),
        )
        .padding(2)
        .height(MINI_HOEHE)
        .style(stil::menue)
        .into(),
    )
}
