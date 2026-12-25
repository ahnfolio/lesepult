//! Regeln für `zeilen_schreiben`: leere Zeilen
//! füllen; vorhandenen Text nur auf Wunsch; geprüfte Seiten und Kurzschrift nie; alles oder nichts.

use std::collections::HashSet;

use lesepult_kern::kurzschrift::{kurz_eintraege, verdeckte_bereiche};
use lesepult_kern::seite::{Seite, SeitenStand};
use lesepult_kern::unsicher::{personen_nachziehen, quelltext_uebernehmen};
use serde_json::{Map, Value, json};

/// Eine Zeile, die eingetragen werden soll.
#[derive(Debug)]
pub struct Neu {
    n: i64,
    text: String,
    y: Option<f64>,
}

/// Liest die Angabe „zeilen“.
pub fn angaben(v: &Value) -> Result<Vec<Neu>, String> {
    let l = v
        .as_array()
        .filter(|l| !l.is_empty())
        .ok_or("Die Angabe „zeilen“ fehlt.")?;
    let mut nummern = HashSet::new();
    l.iter()
        .map(|z| {
            let n = z["n"]
                .as_i64()
                .ok_or("Jede Zeile braucht ihre Nummer „n“ als Zahl.")?;
            if !nummern.insert(n) {
                return Err(format!("Zeile {n} steht doppelt da; nichts geschrieben."));
            }
            let text = z["text"].as_str().unwrap_or_default().trim_end();
            text_pruefen(text).map_err(|e| format!("Zeile {n}: {e} Nichts geschrieben."))?;
            let y = match z.get("y") {
                None | Some(Value::Null) => None,
                Some(y) => Some(
                    y.as_f64()
                        .filter(|y| (0.0..=1.0).contains(y))
                        .ok_or_else(|| format!("Zeile {n}: „y“ liegt zwischen 0 und 1."))?,
                ),
            };
            Ok(Neu {
                n,
                text: text.to_owned(),
                y,
            })
        })
        .collect()
}

fn text_pruefen(text: &str) -> Result<(), &'static str> {
    if text.trim().is_empty() {
        Err("Der Text fehlt.")
    } else if text.chars().any(|c| c.is_control() && c != '\t') {
        Err("Der Text muss eine einzige Zeile sein.")
    } else if text.replace("⟨?⟩", "").contains(['⟨', '⟩']) {
        Err("Kurzschrift liest nur ein Mensch, bitte ⟨?⟩ schreiben.")
    } else {
        Ok(())
    }
}

/// Was geschehen ist (Nummern der Zeilen).
#[derive(Debug, Default)]
pub struct Bericht {
    pub eingetragen: Vec<i64>,
    belegt: Vec<i64>,
    kurzschrift: Vec<i64>,
}

impl Bericht {
    pub fn text(&self) -> String {
        let l = |l: &[i64]| l.iter().map(i64::to_string).collect::<Vec<_>>().join(", ");
        let mut aus = if self.eingetragen.is_empty() {
            "Nichts eingetragen.\n".to_owned()
        } else {
            format!("Eingetragen: {}\n", l(&self.eingetragen))
        };
        if !self.belegt.is_empty() {
            aus += &format!("Schon Text: {} (nicht geändert)\n", l(&self.belegt));
        }
        if !self.kurzschrift.is_empty() {
            aus += &format!(
                "Kurzschrift: {} (ändert nur ein Mensch)\n",
                l(&self.kurzschrift)
            );
        }
        aus
    }
}

fn text_von(z: &Map<String, Value>) -> &str {
    z.get("text").and_then(Value::as_str).unwrap_or_default()
}

/// Steht in der Zeile Kurzschrift, gelesen oder nicht?
fn hat_kurzschrift(z: &Map<String, Value>) -> bool {
    text_von(z).contains('⟨')
        || !verdeckte_bereiche(z).is_empty()
        || kurz_eintraege(z).contains(&true)
}

/// Trägt die Zeilen ein. Bei `Err` ist `s` womöglich halb geändert und nicht zu speichern.
pub fn eintragen(s: &mut Seite, neu: &[Neu], ueberschreiben: bool) -> Result<Bericht, String> {
    if s.stand_der_seite() == SeitenStand::Geprueft {
        return Err(
            "Die Seite ist geprüft; die KI ändert sie nicht. Den Stand kann nur ein Mensch in Lesepult zurücksetzen."
                .into(),
        );
    }
    if s.zeilen_anzahl() == 0 {
        if neu.iter().zip(1..).any(|(z, n)| z.n != n) {
            return Err("Die Seite hat noch keine Zeilen; bitte ab 1 der Reihe nach.".into());
        }
        let zeilen = neu
            .iter()
            .map(|z| {
                let mut m = json!({"n": z.n, "text": ""});
                if let Some(y) = z.y {
                    m["y"] = json!(y);
                }
                m
            })
            .collect();
        s.doc_mut().insert("zeilen".into(), Value::Array(zeilen));
    }
    let mut b = Bericht::default();
    for z in neu {
        let i = s
            .index_von_n(z.n)
            .ok_or_else(|| format!("Zeile {} gibt es nicht; nichts geschrieben.", z.n))?;
        let Some(alt) = s.zeile(i) else { continue };
        let vorher = text_von(alt).to_owned();
        if hat_kurzschrift(alt) {
            b.kurzschrift.push(z.n);
            continue;
        }
        if !vorher.trim().is_empty() && !ueberschreiben {
            b.belegt.push(z.n);
            continue;
        }
        // Prüft auch halbe Auszeichnung und legt die Einträge zu `[?…]` an.
        let u = quelltext_uebernehmen(s, i, &vorher, &z.text)
            .map_err(|e| format!("Zeile {}: {e} Nichts geschrieben.", z.n))?;
        // Wie beim Bearbeiten in Lesepult: das geänderte Wort auch bei den Personen.
        if let Some((a, b)) = u.woerter.filter(|_| !vorher.trim().is_empty()) {
            personen_nachziehen(s, z.n, &a, &b);
        }
        if u.geaendert {
            b.eingetragen.push(z.n);
        }
    }
    Ok(b)
}
