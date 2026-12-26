//! Bereich „Aufbereiten“: aus den Einträgen der Abschrift eine bereinigte Fassung für die
//! Ortsgeschichte. Die Abschrift ändert sich dabei nie; gespeichert werden nur Antworten von
//! Menschen, in eigenen Dateien daneben (FORMAT.md, „Aufbereitung“).

use serde::{Deserialize, Serialize};

pub mod abkuerzungen;
pub mod antworten;
pub mod besitzer;
pub mod erschliessen;
pub mod fassung;
pub mod gemeint;
pub mod geschrieben;
pub mod haushalt;
pub mod hausnummer;
pub mod hauspersonen;
pub mod kennungen;
pub mod namen;
pub mod namenshilfe;
pub mod personen;
pub mod regelwerk;
pub mod uebergabe;
pub mod vergleich;
pub mod vorschlaege;
pub mod zaehlung;

/// Ein Eintrag im Projekt. Die `id` ist nur je Seite eindeutig.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct EintragOrt {
    /// Seite, relativ zum Abschriftordner (`V/SAM_9001.json`).
    pub rel: String,
    pub id: String,
}

/// Eine Person in einem Eintrag.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PersonOrt {
    pub eintrag: EintragOrt,
    /// Stelle in `personen[]`.
    pub platz: usize,
    pub rolle: String,
}
