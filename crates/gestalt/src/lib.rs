//! Stil, Schriften und Bauteile ohne Bezug auf Lesepult oder Hausgeschichte.
//!
//! Beide Apps haben dieses Crate wortgleich in ihrem Repository (`crates/gestalt`). Wer hier
//! etwas ändert, übernimmt es auch dort, damit sie gleich aussehen.

#[macro_use]
extern crate sprache;

pub mod bauteile;
pub mod mass;
pub mod menue;
pub mod pfad;
pub mod start;
pub mod stil;
pub mod symbole;
pub mod titelzeile;
pub mod ui;

pub use bauteile::{
    dialog, einstellungen, einstellungs_schalter, einstellungs_titel, einstellungs_zeile, hinweis,
    hinweis_mit_titel, info, logo, tab_knopf, tab_knopf_warnung, werkzeug,
};
pub use ui::{abstand, halbfett, klein, linie, mono, symbol, t, trenner};
