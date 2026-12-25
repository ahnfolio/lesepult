//! Stil, Schriften und Bauteile ohne Lesepult-Bezug.

pub mod bauteile;
pub mod pfad;
pub mod stil;
pub mod symbole;
pub mod ui;

pub use bauteile::{
    dialog, einstellungen, hinweis, hinweis_mit_titel, info, logo, tab_knopf, tab_knopf_warnung,
    werkzeug,
};
pub use ui::{abstand, halbfett, klein, linie, mono, symbol, t, trenner};
