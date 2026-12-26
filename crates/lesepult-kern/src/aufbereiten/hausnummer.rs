//! Einheitliche Schreibweise der Hausnummern, dieselbe wie in der Ortsgeschichte
//! (`house-history`, `kern::hausnummer`): Nur gleich geschriebene Nummern treffen dort
//! dasselbe Haus.

use super::gemeint::{Gemeint, Grund, Sicherheit, wie_geschrieben};
use super::geschrieben::Angabe;
use regex::Regex;
use std::sync::LazyLock;

static MUSTER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^(?P<nr>\d+)\s*(?:(?P<bruch>1/2|½|1/3|⅓|2/3|⅔|1/4|¼|3/4|¾)|(?P<b>[a-z]))?(?P<weitere>(?:\s*(?:/|u\.)\s*\d+)*)(?:\s*/)?$",
    )
    .unwrap()
});
static WEITERE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d+").unwrap());
static VORSATZ: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:N[°º]|Nr\.?|No\.?|H(?:aus)?\.?\s*N[ro°]\.?)\s*").unwrap()
});

/// „101“, „101 ½“, „109 a“, „43/44“; `None`, wenn der Text keine Hausnummer ist.
pub fn normalisieren(text: &str) -> Option<String> {
    let text = VORSATZ.replace(text.trim(), "");
    let t = MUSTER.captures(&text)?;
    let erste: u32 = t["nr"].parse().ok()?;
    let mut nr = t["nr"].to_owned();
    if let Some(b) = t.name("bruch") {
        nr.push(' ');
        nr.push_str(match b.as_str() {
            "1/2" => "½",
            "1/3" => "⅓",
            "2/3" => "⅔",
            "1/4" => "¼",
            "3/4" => "¾",
            b => b,
        });
    } else if let Some(b) = t.name("b") {
        nr.push(' ');
        nr.push_str(b.as_str());
    }
    // Weitere Nummern nur für Nachbarhäuser: aufsteigend, höchstens 5 weiter; „186/7“ ist
    // „186/187“. Anderes ist eine Plan- oder Besitznummer („1/246“).
    let mut vorige = erste;
    for w in WEITERE.find_iter(&t["weitere"]) {
        let vorher = vorige.to_string();
        let vorn = vorher.len().saturating_sub(w.len());
        let voll: u32 = format!("{}{}", &vorher[..vorn], w.as_str()).parse().ok()?;
        if voll <= vorige || voll - erste > 5 {
            return None;
        }
        nr.push('/');
        nr.push_str(&voll.to_string());
        vorige = voll;
    }
    Some(nr)
}

/// Die Zahl am Anfang einer normalisierten Nummer.
pub fn zahl(nummer: &str) -> Option<u32> {
    let ende = nummer
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(nummer.len());
    nummer[..ende].parse().ok()
}

pub fn hausnummer(a: &Angabe) -> Gemeint {
    let g = wie_geschrieben(a);
    if g.sicherheit == Sicherheit::Fragen || a.text.is_empty() {
        return g;
    }
    match normalisieren(&a.text) {
        Some(nr) => Gemeint {
            wert: Some(nr),
            ..g
        },
        None => Gemeint {
            grund: Grund::Offen("keine Hausnummer".into()),
            sicherheit: Sicherheit::Fragen,
            ..g
        },
    }
}
