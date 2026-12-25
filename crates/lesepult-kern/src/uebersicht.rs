//! Seitenübersicht: Zahlen je Seite für die Seitenliste.
//!
//! Gespiegelt aus `pruefen.seiten()` (`pruefen.py:56-95`). Reine Lesefunktionen.

use crate::kurzschrift::{kurz_offen, stellen_zahl};
use crate::seite::{Seite, SeitenStand};
use serde_json::Value;
use std::collections::BTreeSet;

/// Eine Zeile der Seitenliste.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeiteKurz {
    /// Relativer Pfad der Datei (mit `/`).
    pub pfad: String,
    /// Ordner der Seite (Python: `band`), leer bei Seiten direkt im Datenordner.
    pub gruppe: String,
    /// Bilddatei (`bild`, sonst Dateiname ohne Endung).
    pub bild: String,
    /// `seite_kopf`.
    pub kopf: String,
    pub stand: SeitenStand,
    /// Offene unsichere Stellen ohne Kurzschrift.
    pub unsicher: u32,
    /// Noch ungelesene Kurzschrift-Stellen.
    pub kurz: u32,
    pub zeilen: u32,
    /// Kleinstes und größtes Jahr der Einträge.
    pub jahre: Option<(String, String)>,
    /// `bearbeitet` (Datum als Text).
    pub bearbeitet: Option<String>,
    /// Gesetzt, wenn die Seite nicht gelesen werden konnte.
    pub fehler: Option<String>,
}

fn gruppe_von(rel: &str) -> String {
    // pruefen.py:58: `rel.split("/")[0] if "/" in rel else ""`
    rel.split_once('/')
        .map_or(String::new(), |(g, _)| g.to_owned())
}

/// Dateiname ohne Endung (Python `Path.stem`).
fn stamm(rel: &str) -> String {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    match name.rfind('.') {
        Some(i) if i > 0 => name[..i].to_owned(),
        _ => name.to_owned(),
    }
}

/// Python `str(datum)[:4]` für ein Datum, das Text oder Zahl sein kann; sonst `None`.
fn jahr(v: &Value) -> Option<String> {
    let t = match v {
        Value::String(s) => s.clone(),
        Value::Number(z) if z.is_f64() => format!("{:?}", z.as_f64()?),
        Value::Number(z) => z.to_string(),
        _ => return None,
    };
    let j: String = t.chars().take(4).collect();
    (!j.is_empty() && j.chars().all(|c| c.is_ascii_digit())).then_some(j)
}

/// Zahlen einer gelesenen Seite, wie `pruefen.seiten()`.
///
/// Abweichung von Python: `band` bleibt der Ordner (Python liest bei Dickert-Projekten
/// `band` aus der Datei; das gehört zum Dickert-Zusatz).
pub fn seite_kurz(rel: &str, s: &Seite) -> SeiteKurz {
    let (mut unsicher, mut kurz) = (0usize, 0usize);
    for i in 0..s.zeilen_anzahl() {
        if let Some(z) = s.zeile(i) {
            unsicher += stellen_zahl(z);
            kurz += kurz_offen(z);
        }
    }
    let jahre: BTreeSet<String> = s
        .doc()
        .get("eintraege")
        .and_then(Value::as_array)
        .map(|l| {
            l.iter()
                .filter_map(|e| e.as_object()?.get("datum").and_then(jahr))
                .collect()
        })
        .unwrap_or_default();
    SeiteKurz {
        pfad: rel.to_owned(),
        gruppe: gruppe_von(rel),
        bild: s
            .text_feld("bild")
            .map_or_else(|| stamm(rel), str::to_owned),
        kopf: s.text_feld("seite_kopf").unwrap_or("").to_owned(),
        stand: s.stand_der_seite(),
        unsicher: unsicher as u32,
        kurz: kurz as u32,
        zeilen: s.zeilen_anzahl() as u32,
        jahre: jahre
            .first()
            .zip(jahre.last())
            .map(|(a, b)| (a.clone(), b.clone())),
        bearbeitet: s.text_feld("bearbeitet").map(str::to_owned),
        fehler: None,
    }
}

/// Eintrag für eine Seite, die nicht gelesen werden konnte (`pruefen.py:63-64`:
/// nur Pfad, Gruppe und Fehler).
pub fn seite_fehler(rel: &str, fehler: &str) -> SeiteKurz {
    SeiteKurz {
        pfad: rel.to_owned(),
        gruppe: gruppe_von(rel),
        bild: String::new(),
        kopf: String::new(),
        stand: SeitenStand::Offen,
        unsicher: 0,
        kurz: 0,
        zeilen: 0,
        jahre: None,
        bearbeitet: None,
        fehler: Some(fehler.to_owned()),
    }
}

/// Zahl für das Zeichen „n zu prüfen“: Summe der unsicheren Stellen aller nicht
/// geprüften Seiten.
pub fn zu_pruefen(liste: &[SeiteKurz]) -> u32 {
    liste
        .iter()
        .filter(|s| s.stand != SeitenStand::Geprueft)
        .map(|s| s.unsicher)
        .sum()
}
