//! Kern von Lesepult ohne Oberfläche.

#[macro_use]
extern crate sprache;

pub mod anlegen;
pub mod anordnung;
pub mod aufbereiten;
pub mod auszeichnung;
pub mod bilder;
pub mod datei;
pub mod einstellungen;
pub mod eintragsarten;
pub mod einzeldateien;
pub mod export;
pub mod fehler;
pub mod felder;
pub mod format;
pub mod fundort;
pub mod ids;
pub mod kurzschrift;
pub mod layout;
pub mod merkzettel;
pub mod nachschlagen;
pub mod netz;
pub mod notablage;
pub mod ort;
pub mod paket;
pub mod sammeln;
pub mod satz;
pub mod schreibmarke;
pub mod seite;
pub mod speichern;
pub mod uebersicht;
pub mod unsicher;
pub mod zeilen_bearbeiten;
pub mod zeilenmodell;
pub mod zusatz;

/// Version des Pakets.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    #[test]
    fn version_gesetzt() {
        assert!(!crate::VERSION.is_empty());
    }
}
