//! Deutsch und Englisch nebeneinander: Jeder sichtbare Text steht mit seiner Übersetzung an
//! Ort und Stelle im Code. Fehlt eine, baut das Programm nicht.
//!
//! * [`tr!`]: fester Text, `tr!("Speichern", "Save")`.
//! * [`trf!`]: wie `format!`, `trf!("Zeile {n}", "Line {n}")`; beide bekommen dieselben Werte.
//! * [`Wort`]: Text in einer Konstante, gelesen mit [`Wort::t`].
//!
//! Deutsch bleibt, was in Dateien steht oder verglichen wird (etwa `"Prüfer"` in einer Seite).
//! Ohne [`setzen`] gilt Deutsch, so in den Tests und in der Schnittstelle für die KI.

use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sprache {
    #[default]
    Deutsch,
    Englisch,
}

impl Sprache {
    /// Sprache zu einer Kennung des Systems (`de-DE`, `de_AT.UTF-8`, `en-US`): Deutsch für
    /// Deutsch, sonst Englisch.
    pub fn aus_kennung(kennung: &str) -> Sprache {
        let k = kennung.split(['-', '_', '.', '@']).next().unwrap_or("");
        if k.eq_ignore_ascii_case("de") {
            Sprache::Deutsch
        } else {
            Sprache::Englisch
        }
    }
}

static ENGLISCH: AtomicBool = AtomicBool::new(false);

/// Stellt die Sprache des ganzen Programms um.
pub fn setzen(s: Sprache) {
    ENGLISCH.store(s == Sprache::Englisch, Ordering::Relaxed);
}

pub fn aktuell() -> Sprache {
    if englisch() {
        Sprache::Englisch
    } else {
        Sprache::Deutsch
    }
}

pub fn englisch() -> bool {
    ENGLISCH.load(Ordering::Relaxed)
}

/// Fester Text in beiden Sprachen, für Konstanten.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wort {
    pub de: &'static str,
    pub en: &'static str,
}

impl Wort {
    pub const fn neu(de: &'static str, en: &'static str) -> Wort {
        Wort { de, en }
    }

    /// In beiden Sprachen derselbe Text.
    pub const fn gleich(text: &'static str) -> Wort {
        Wort { de: text, en: text }
    }

    /// Der Text in der eingestellten Sprache.
    pub fn t(self) -> &'static str {
        if englisch() { self.en } else { self.de }
    }
}

impl std::fmt::Display for Wort {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.t())
    }
}

/// Fester Text in der eingestellten Sprache (`&'static str`).
#[macro_export]
macro_rules! tr {
    ($de:expr, $en:expr $(,)?) => {
        if $crate::englisch() { $en } else { $de }
    };
}

/// Wie `format!`, mit dem Muster in beiden Sprachen.
#[macro_export]
macro_rules! trf {
    ($de:literal, $en:literal $(, $($werte:tt)*)?) => {
        if $crate::englisch() {
            format!($en $(, $($werte)*)?)
        } else {
            format!($de $(, $($werte)*)?)
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kennungen() {
        for k in ["de", "de-DE", "de_AT.UTF-8", "DE-ch"] {
            assert_eq!(Sprache::aus_kennung(k), Sprache::Deutsch, "{k}");
        }
        for k in ["en-US", "fr_FR", "C", "", "den"] {
            assert_eq!(Sprache::aus_kennung(k), Sprache::Englisch, "{k}");
        }
    }

    // Ein Test für beides: Die Sprache gilt für das ganze Programm.
    #[test]
    fn umstellen() {
        const W: Wort = Wort::neu("Seite", "Page");
        let n = 3;
        assert_eq!(aktuell(), Sprache::Deutsch);
        assert_eq!((W.t(), tr!("ja", "yes")), ("Seite", "ja"));
        setzen(Sprache::Englisch);
        assert_eq!((W.t(), tr!("ja", "yes")), ("Page", "yes"));
        assert_eq!(trf!("Zeile {n} von {}", "Line {n} of {}", 4), "Line 3 of 4");
        assert_eq!(W.to_string(), "Page");
        setzen(Sprache::Deutsch);
    }
}
