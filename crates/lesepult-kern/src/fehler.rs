//! Fehlerart des Kerns.

/// Fehler beim Lesen, Schreiben und Deuten von Seiten und Projekten.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Fehler {
    /// Die Daten sind kein gültiges JSON.
    #[error("{}", trf!("kein gültiges JSON: {0}", "not valid JSON: {0}", .0))]
    Json(String),
    /// Lesen oder Schreiben einer Datei ist fehlgeschlagen.
    #[error("{}", trf!("Datei-Fehler: {0}", "File error: {0}", .0))]
    Io(String),
    /// Gültiges JSON, aber nicht im erwarteten Aufbau.
    #[error("{}", trf!("ungültige Daten: {0}", "invalid data: {0}", .0))]
    Ungueltig(String),
}

/// Ergebnis mit [`Fehler`].
pub type Ergebnis<T> = Result<T, Fehler>;

impl From<std::io::Error> for Fehler {
    fn from(e: std::io::Error) -> Self {
        Fehler::Io(e.to_string())
    }
}

impl From<serde_json::Error> for Fehler {
    fn from(e: serde_json::Error) -> Self {
        Fehler::Json(e.to_string())
    }
}
