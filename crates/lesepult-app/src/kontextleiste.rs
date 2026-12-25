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

/// Höhe der Mini-Leiste (für ihre Lage über der Zeile).
pub const MINI_HOEHE: f32 = 32.0;

/// Ein Formatknopf des Kerns.
pub struct Knopf {
    pub art: FormatArt,
    pub symbol: &'static str,
    pub wort: &'static str,
    /// Erklärung (Tooltip), ohne Taste (siehe [`kuerzel`]).
    pub tipp: &'static str,
}

const fn k(art: FormatArt, symbol: &'static str, wort: &'static str, tipp: &'static str) -> Knopf {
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
        FormatArt::IchUnsicher => hilfe::ICH_UNSICHER,
        FormatArt::Falsch => hilfe::FALSCH,
        FormatArt::Unterstrichen => hilfe::UNTERSTRICHEN,
        FormatArt::Darueber => hilfe::DARUEBER,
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
        "ich unsicher",
        "Ich bin mir hier unsicher (Prüfer): die Auswahl oder das Wort an der Schreibmarke, am Zeilenende das letzte Wort. Ist die Maschine dort schon unsicher: beide unsicher.",
    ),
    k(
        FormatArt::Falsch,
        symbole::FALSCH_GELESEN,
        "falsch gelesen",
        "Das markierte Wort ist falsch gelesen.",
    ),
];

pub const SCHRIFT: [Knopf; 5] = [
    k(
        FormatArt::Unterstrichen,
        symbole::UNTERSTRICHEN,
        "unterstrichen",
        "Im Original unterstrichen.",
    ),
    k(
        FormatArt::Doppelt,
        symbole::DOPPELT,
        "doppelt",
        "Im Original doppelt unterstrichen.",
    ),
    k(
        FormatArt::Gestrichen,
        symbole::GESTRICHEN,
        "gestrichen",
        "Im Original durchgestrichen.",
    ),
    k(
        FormatArt::Blei,
        symbole::BLEISTIFT,
        "Bleistift",
        "Mit Bleistift ergänzt.",
    ),
    k(
        FormatArt::Rot,
        symbole::ROTE_TINTE,
        "rote Tinte",
        "Mit roter Tinte geschrieben.",
    ),
];

pub const LAGE: [Knopf; 4] = [
    k(
        FormatArt::Darueber,
        symbole::DARUEBER,
        "darüber",
        "Über der Zeile eingefügt.",
    ),
    k(
        FormatArt::Darunter,
        symbole::DARUNTER,
        "darunter",
        "Unter der Zeile eingefügt.",
    ),
    k(
        FormatArt::Umrahmt,
        symbole::UMRAHMT,
        "umrahmt",
        "Im Original umrahmt.",
    ),
    k(
        FormatArt::Kreis,
        symbole::EINGEKREIST,
        "eingekreist",
        "Im Original eingekreist – ohne Auswahl: Kreismarke einfügen.",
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
        (&LESUNG[0], "unsicher"),
        (&LESUNG[1], "falsch"),
        (&SCHRIFT[2], "gestrichen"),
    ]
    .into_iter()
    .map(|(k, wort)| {
        let tipp = bedeutung(k.art).map_or(k.tipp, |b| hilfe::mit_taste(k.tipp, b));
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
