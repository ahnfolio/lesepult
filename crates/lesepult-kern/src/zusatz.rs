//! Zusätze (Module) eines Projekts: ihre Ids und die Aliase der Python-App.
//!
//! Die Python-App kennt nur die alten Namen in `projekt.json` → `zusaetze`
//! (`ZUSAETZE_DICKERT`, `werkzeuge/ort.py:66` auf dem Zweig `projekte-diktat`).
//! Die Rust-App liest sowohl diese Namen als auch ihre eigenen Ids und
//! schreibt `zusaetze` in Stufe A nie um.

use serde_json::{Map, Value};
use std::collections::BTreeSet;

/// Ein Zusatz der Rust-App.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ZusatzId {
    KiLesung,
    Bildausschnitte,
    Zeichenkatalog,
    Eintraege,
    Hausgeschichte,
    Diktat,
    AbschriftImport,
}

impl ZusatzId {
    /// Alle Zusätze in fester Reihenfolge.
    pub const ALLE: [ZusatzId; 7] = [
        ZusatzId::KiLesung,
        ZusatzId::Bildausschnitte,
        ZusatzId::Zeichenkatalog,
        ZusatzId::Eintraege,
        ZusatzId::Hausgeschichte,
        ZusatzId::Diktat,
        ZusatzId::AbschriftImport,
    ];

    /// Die Id, wie sie in `projekt.json` stehen darf.
    pub fn id(self) -> &'static str {
        match self {
            ZusatzId::KiLesung => "ki-lesung",
            ZusatzId::Bildausschnitte => "bildausschnitte",
            ZusatzId::Zeichenkatalog => "zeichenkatalog",
            ZusatzId::Eintraege => "eintraege",
            ZusatzId::Hausgeschichte => "hausgeschichte",
            ZusatzId::Diktat => "diktat",
            ZusatzId::AbschriftImport => "abschrift-import",
        }
    }

    /// Die Zusätze, die ein Name einschaltet: eine Id oder ein Alias der
    /// Python-App. Unbekannte Namen ergeben eine leere Liste.
    pub fn aus_name(name: &str) -> Vec<ZusatzId> {
        use ZusatzId::*;
        match name {
            "ki-lesung" | "transkribus" => vec![KiLesung],
            "bildausschnitte" => vec![Bildausschnitte],
            "zeichenkatalog" => vec![Zeichenkatalog],
            "eintraege" | "personen" | "gedcom" => vec![Eintraege],
            "hausgeschichte" => vec![Hausgeschichte],
            "diktat" => vec![Diktat],
            "abschrift-import" => vec![AbschriftImport],
            "kurzschrift" => vec![Bildausschnitte, Zeichenkatalog],
            "glossar" => vec![Zeichenkatalog, KiLesung],
            _ => Vec::new(),
        }
    }
}

/// Eingeschaltete Zusätze eines Projekts samt ihrer Einstellungen.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ProjektZusaetze {
    pub ein: BTreeSet<ZusatzId>,
    /// `projekt.json` → `zusatz` (je Zusatz-Id ein Objekt); leer, wenn es fehlt.
    pub konfig: Map<String, Value>,
}
