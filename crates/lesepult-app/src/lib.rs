//! Oberfläche von Lesepult (iced).
//!
//! Dateizugriffe laufen nie im Oberflächen-Thread, sondern über [`task::blockierend`];
//! ihr Ergebnis kommt als eigene Nachricht zurück (siehe [`task`]).

#[macro_use]
extern crate sprache;

/// Das Tastenkürzel („Strg+O“ bzw. „Cmd+O“) in beiden Sprachen; nur für
/// [`hilfe::KUERZEL`] (Tooltips holen ihre Taste von dort).
macro_rules! kuerzel {
    ($taste:literal) => {
        kuerzel!($taste, $taste)
    };
    ($taste:literal, $en:literal) => {
        if cfg!(target_os = "macos") {
            sprache::Wort::neu(concat!("Cmd+", $taste), concat!("Cmd+", $en))
        } else {
            sprache::Wort::neu(concat!("Strg+", $taste), concat!("Ctrl+", $en))
        }
    };
}

pub mod abschreiben;
pub mod abschrift;
pub mod aktualisierung;
pub mod anordnung;
pub mod app;
pub mod aufbereiten;
pub mod band;
pub mod beispiel;
pub mod bildspeicher;
pub mod diktat;
pub mod editor;
pub mod einstellungen;
pub mod eintragsarten;
pub mod export;
pub mod felder_werkzeug;
pub mod foto;
pub mod fundstellen;
pub mod fussleiste;
pub mod hilfe;
pub mod inspektor;
pub mod inspektor_seite;
pub mod inspektor_unsicher;
pub mod inspektor_zeile;
pub mod ki_liste;
pub mod konflikt;
pub mod kontextleiste;
pub mod kopplung;
pub mod layout_vorschau;
pub mod mcp;
pub mod menueleiste;
pub mod merkzettel;
pub mod nachladen;
pub mod nachschlagen;
pub mod neu;
pub mod ohne_foto;
pub mod projekt;
pub mod pruefen;
pub mod rahmen;
pub mod seiten;
pub mod seitenleiste;
pub mod shell;
pub mod speicherdienst;
pub mod spiegelseite;
pub mod start;
pub mod suche;
pub mod task;
pub mod titel;
pub mod verlauf;
pub mod weitergabe;
pub mod zeilenlage;
pub mod zusaetze;
