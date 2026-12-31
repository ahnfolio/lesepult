//! Symbole der Knöpfe im Band und in der Fußleiste (Task 25o, Entwurf „Variante A“):
//! gezeichnete Pfade im 24er Raster, ein Strich, ohne eigene Farbe – die Farbe kommt aus dem
//! Stil ([`crate::ui::symbol`], [`farbe`]). Ausnahme mit Bedeutung ist nur die rote Tinte
//! (der Aufrufer gibt [`crate::stil::ROT`] mit).

use iced::Color;

use crate::stil;

pub const ICH_UNSICHER: &str = r#"<circle cx="12" cy="12" r="9"/><path d="M9.5 9.5a2.5 2.5 0 1 1 3.5 2.3c-.7.3-1 .8-1 1.5v.7M12 17h.01"/>"#;
pub const FALSCH_GELESEN: &str = r#"<path d="M4 7h10M4 12h7M14 13l6 6M20 13l-6 6"/>"#;
/// Klammern: die Zeile mit Auszeichnung.
pub const QUELLTEXT: &str = r#"<path d="M9 4H5v16h4M15 4h4v16h-4M10 12h4"/>"#;

pub const UNTERSTRICHEN: &str = r#"<path d="M7 4v7a5 5 0 0 0 10 0V4M5 20h14"/>"#;
pub const DOPPELT: &str = r#"<path d="M7 3v6a5 5 0 0 0 10 0V3M5 17h14M5 21h14"/>"#;
pub const GESTRICHEN: &str = r#"<path d="M4 12h16M8 7c0-2 8-2 8 1M16 16c0 2-8 2-8-1"/>"#;
pub const BLEISTIFT: &str = r#"<path d="M4 20l3-1 12-12-2-2L5 17zM15 5l4 4"/>"#;
pub const ROTE_TINTE: &str = r#"<path d="M5 19l2-6 8-8 4 4-8 8zM4 21h8"/>"#;
/// Radiergummi.
pub const FORMAT_ENTFERNEN: &str = r#"<path d="M8 19l-4-4L14 5l6 6-8 8zM9 10l6 6M8 19h12"/>"#;

pub const DARUEBER: &str = r#"<path d="M5 19h14M12 15V5M8 9l4-4 4 4"/>"#;
pub const DARUNTER: &str = r#"<path d="M5 5h14M12 9v10M8 15l4 4 4-4"/>"#;
pub const SPALTE: &str = r#"<path d="M4 12h12M12 8l4 4-4 4M20 5v14"/>"#;
pub const UMRAHMT: &str = r#"<rect x="4" y="6" width="16" height="12" rx="1"/><path d="M8 12h8"/>"#;
pub const EINGEKREIST: &str = r#"<ellipse cx="12" cy="12" rx="9" ry="6"/><path d="M9 12h6"/>"#;

/// Welle „∿“.
pub const WELLE: &str = r#"<path d="M3 13c2-4 4-4 6 0s4 4 6 0 4-4 6 0"/>"#;
/// Welle, durchgestrichen: aufgelöst.
pub const WELLE_GELESEN: &str = r#"<path d="M3 11c2-4 4-4 6 0s4 4 6 0 4-4 6 0M5 19L19 5"/>"#;
/// Fragezeichen im Kasten mit Pfeil: zur nächsten Stelle.
pub const NAECHSTE_STELLE: &str =
    r#"<rect x="3" y="6" width="9" height="12" rx="1"/><path d="M15 12h6M18 9l3 3-3 3"/>"#;
/// Liste mit Plus: ein neuer Eintrag.
pub const EINTRAG_NEU: &str = r#"<path d="M4 6h16M4 11h16M4 16h7M17 14v6M14 17h6"/>"#;

pub const RAHMEN_ZIEHEN: &str =
    r#"<path d="M4 8V4h4M16 4h4v4M20 16v4h-4M8 20H4v-4M10 12h4M12 10v4"/>"#;
pub const ZUSCHNITT: &str = r#"<path d="M7 3v14h14M3 7h14v14"/>"#;
pub const ERKENNEN: &str =
    r#"<rect x="4" y="4" width="16" height="16" rx="2"/><path d="M7 9h10M7 13h7M7 17h9"/>"#;
pub const NACHZEICHNEN: &str = r#"<path d="M3 16c4-2 8-2 12-1s5 1 6 0"/><circle cx="3" cy="16" r="1.4"/><circle cx="21" cy="15" r="1.4"/>"#;
pub const LOESCHEN: &str = r#"<path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13"/>"#;
pub const DREHEN: &str = r#"<path d="M20 12a8 8 0 1 1-2.3-5.7M20 4v5h-5"/>"#;

pub const SPIEGELSEITE: &str = r#"<rect x="3" y="4" width="8" height="16" rx="1"/><rect x="13" y="4" width="8" height="16" rx="1"/><path d="M15 8h4M15 11h4M15 14h3"/>"#;
/// Merkzettel mit umgeknickter Ecke.
pub const ZETTEL: &str = r#"<path d="M4 4h16v10l-6 6H4z"/><path d="M20 14h-6v6M8 9h8"/>"#;
/// Sechs Punkte: hier anfassen und ziehen.
pub const GRIFF: &str =
    r#"<path stroke-width="3.4" d="M9 6h.01M9 12h.01M9 18h.01M15 6h.01M15 12h.01M15 18h.01"/>"#;
pub const LISTE: &str = r#"<path d="M8 6h12M8 12h12M8 18h12M4 6h.01M4 12h.01M4 18h.01"/>"#;
pub const FOTO: &str = r#"<rect x="3" y="5" width="18" height="14" rx="2"/><circle cx="8.5" cy="10" r="1.5"/><path d="M4 17l5-4 3 2 4-4 5 5"/>"#;
pub const DURCHSCHEINEN: &str = r#"<rect x="3" y="5" width="12" height="14" rx="1"/><rect x="9" y="3" width="12" height="14" rx="1" stroke-dasharray="2 2"/>"#;
pub const FELDER: &str = r#"<rect x="3" y="4" width="18" height="5" rx="1"/><rect x="3" y="11" width="8" height="9" rx="1"/><rect x="13" y="11" width="8" height="9" rx="1"/>"#;
/// Fenster mit rechter Spalte.
pub const RECHTE_SPALTE: &str =
    r#"<rect x="3" y="4" width="18" height="16" rx="1"/><path d="M15 4v16M17.5 8h1M17.5 11h1"/>"#;
/// Halb gefüllter Kreis.
pub const KONTRAST: &str =
    r#"<circle cx="12" cy="12" r="8"/><path d="M12 4v16M14.5 6v12M17 8v8"/>"#;
pub const BUCH: &str =
    r#"<path d="M4 5a2 2 0 0 1 2-2h13v16H6a2 2 0 0 0-2 2z"/><path d="M4 21V5M9 7h6"/>"#;

pub const LUPE: &str = r#"<circle cx="10.5" cy="10.5" r="6"/><path d="M15 15l5 5"/>"#;

/// Farbe eines Symbols: gedrückt `BLAU_DUNKEL`, sonst `TEXT2`, aus blass (wie die Schrift
/// ausgeschalteter Knöpfe in [`crate::stil::flach`]).
pub fn farbe(an: bool, gedrueckt: bool) -> Color {
    match (an, gedrueckt) {
        (_, true) => stil::BLAU_DUNKEL,
        (true, false) => stil::TEXT2,
        // 40 % Tinte auf hellem Grund, deckend (ein Symbol kennt keine Durchsicht)
        (false, false) => stil::rgb(0xA2A6A4),
    }
}

/// Kontrast zweier deckender Farben nach WCAG (1 bis 21).
pub fn kontrast(a: Color, b: Color) -> f32 {
    let hell = |c: Color| {
        let k = |v: f32| {
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * k(c.r) + 0.7152 * k(c.g) + 0.0722 * k(c.b)
    };
    let (x, y) = (hell(a), hell(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}
