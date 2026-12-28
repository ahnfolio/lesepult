//! Diktat für Lesepult: Mikrofon, lokale Spracherkennung (Parakeet) und gesprochene Befehle.
//!
//! Ohne Oberfläche. Ton und Text verlassen den Rechner nie; aus dem Netz kommt nur auf
//! Wunsch einmalig das Sprachmodell ([`modell`]).

#[macro_use]
extern crate sprache;

pub mod aufnahme;
pub mod befehle;
pub mod dienst;
pub mod erkennung;
pub mod modell;
pub mod namen;
pub mod schnitt;
pub mod wav;
