//! Regeln für `zeilen_schreiben`: leere Zeilen füllen; vorhandenen Text nur auf Wunsch;
//! Kurzschrift nie; alles oder nichts. Dazu Notiz, Lesarten und Grund.

use std::collections::HashSet;

use lesepult_kern::felder::felder;
use lesepult_kern::kurzschrift::{kurz_eintraege, verdeckte_bereiche};
use lesepult_kern::seite::Seite;
use lesepult_kern::unsicher::{personen_nachziehen, quelltext_uebernehmen};
use serde_json::{Map, Value, json};

use super::aufbereiten::satz;
use super::bruchteil;

const NOTIZ_HOECHSTENS: usize = 1000;
const GRUND_WOERTER: usize = 12;
const LESARTEN_HOECHSTENS: usize = 8;

/// Eine Zeile, die eingetragen werden soll.
#[derive(Debug)]
pub struct Neu {
    n: i64,
    text: Option<String>,
    /// `y`, `x0`, `x1` einer neuen Zeile.
    lage: [Option<f64>; 3],
    /// Nummer des Feldes einer neuen Zeile, ab 1.
    feld: Option<usize>,
    notiz: Option<String>,
    unsicher: Vec<Stelle>,
}

/// Angaben zu einer unsicheren Stelle.
#[derive(Debug, Default)]
struct Stelle {
    lesarten: Vec<String>,
    grund: Option<String>,
}

const LAGE: [&str; 3] = ["y", "x0", "x1"];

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
            zeile(z, n).map_err(|e| format!("Zeile {n}: {e} Nichts geschrieben."))
        })
        .collect()
}

fn zeile(z: &Value, n: i64) -> Result<Neu, String> {
    let da = |k: &str| z.get(k).filter(|v| !v.is_null());
    let notiz = da("notiz")
        .map(|v| satz(v, "notiz", NOTIZ_HOECHSTENS).map(str::to_owned))
        .transpose()?;
    let unsicher = match da("unsicher") {
        None => Vec::new(),
        Some(v) => v
            .as_array()
            .ok_or("„unsicher“ ist eine Liste.")?
            .iter()
            .map(stelle)
            .collect::<Result<_, _>>()?,
    };
    let text = match da("text") {
        None if notiz.is_some() || !unsicher.is_empty() => None,
        t => {
            let t = t.and_then(Value::as_str).unwrap_or_default().trim_end();
            text_pruefen(t)?;
            Some(t.to_owned())
        }
    };
    let mut lage = [None; 3];
    for (l, k) in lage.iter_mut().zip(LAGE) {
        *l = bruchteil(z, k)?;
    }
    if let [_, Some(a), Some(b)] = lage
        && a >= b
    {
        return Err("„x0“ liegt links von „x1“.".into());
    }
    let feld = match da("feld") {
        None => None,
        Some(f) => Some(
            f.as_u64()
                .filter(|f| *f > 0)
                .ok_or("„feld“ ist die Nummer eines Feldes, ab 1.")? as usize,
        ),
    };
    Ok(Neu {
        n,
        text,
        lage,
        feld,
        notiz,
        unsicher,
    })
}

fn stelle(v: &Value) -> Result<Stelle, String> {
    let lesarten = match v.get("lesarten").filter(|l| !l.is_null()) {
        None => Vec::new(),
        Some(l) => l
            .as_array()
            .filter(|l| l.len() <= LESARTEN_HOECHSTENS)
            .ok_or(format!(
                "„lesarten“ ist eine Liste mit höchstens {LESARTEN_HOECHSTENS} Lesungen."
            ))?
            .iter()
            .map(|t| satz(t, "lesarten", 200).map(str::to_owned))
            .collect::<Result<_, _>>()?,
    };
    if lesarten.iter().any(|l| l.contains(['[', ']', '{', '}'])) {
        return Err("Lesarten stehen ohne Klammern.".into());
    }
    let grund = v
        .get("grund")
        .filter(|g| !g.is_null())
        .map(|g| satz(g, "grund", 200).map(str::to_owned))
        .transpose()?;
    if grund
        .as_ref()
        .is_some_and(|g| g.split_whitespace().count() > GRUND_WOERTER)
    {
        return Err(format!("„grund“ hat höchstens {GRUND_WOERTER} Wörter."));
    }
    Ok(Stelle { lesarten, grund })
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
    eingetragen: Vec<i64>,
    /// Nur Notiz, Lesarten oder Grund.
    ergaenzt: Vec<i64>,
    belegt: Vec<i64>,
    /// Text blieb gleich oder kam neu, aber Notiz oder Lesarten standen schon da.
    angaben_belegt: Vec<i64>,
    kurzschrift: Vec<i64>,
}

impl Bericht {
    pub fn geaendert(&self) -> bool {
        !self.eingetragen.is_empty() || !self.ergaenzt.is_empty()
    }

    pub fn text(&self) -> String {
        let l = |l: &[i64]| l.iter().map(i64::to_string).collect::<Vec<_>>().join(", ");
        let mut aus = String::new();
        if !self.eingetragen.is_empty() {
            aus += &format!("Eingetragen: {}\n", l(&self.eingetragen));
        }
        if !self.ergaenzt.is_empty() {
            aus += &format!("Notiz oder Lesarten ergänzt: {}\n", l(&self.ergaenzt));
        }
        if aus.is_empty() {
            aus += "Nichts eingetragen.\n";
        }
        if !self.belegt.is_empty() {
            aus += &format!("Schon Text: {} (nicht geändert)\n", l(&self.belegt));
        }
        if !self.angaben_belegt.is_empty() {
            aus += &format!(
                "Notiz oder Lesarten schon da: {} (nicht geändert)\n",
                l(&self.angaben_belegt)
            );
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
pub fn hat_kurzschrift(z: &Map<String, Value>) -> bool {
    text_von(z).contains('⟨')
        || !verdeckte_bereiche(z).is_empty()
        || kurz_eintraege(z).contains(&true)
}

/// Legt auf einer Seite ohne Zeilen leere an.
fn zeilen_anlegen(s: &mut Seite, neu: &[Neu]) -> Result<(), String> {
    if neu.iter().zip(1..).any(|(z, n)| z.n != n) {
        return Err("Die Seite hat noch keine Zeilen; bitte ab 1 der Reihe nach.".into());
    }
    let ids: Vec<Option<String>> = if s.doc().contains_key("felder") {
        felder(s).into_iter().map(|f| f.id).collect()
    } else {
        Vec::new()
    };
    // Eine Doppelseite ohne eigene Felder hat zwei: links und rechts.
    let haelften = ids.is_empty() && felder(s).len() == 2;
    let anzahl = if haelften { 2 } else { ids.len() };
    let mut bisher = 0;
    let mut zeilen = Vec::new();
    for z in neu {
        let mut m = Map::new();
        m.insert("n".into(), json!(z.n));
        for (l, k) in z.lage.iter().zip(LAGE) {
            if let Some(l) = l {
                m.insert(k.into(), json!(l));
            }
        }
        let feld = match z.feld {
            None if anzahl > 1 => {
                return Err(format!(
                    "Zeile {}: Die Seite hat {} Felder, bitte „feld“ angeben. Nichts geschrieben.",
                    z.n, anzahl
                ));
            }
            None | Some(1) if anzahl == 0 => None,
            f => {
                let f = f.unwrap_or(1);
                if f < bisher {
                    return Err(format!(
                        "Zeile {}: Die Zeilen stehen Feld für Feld nacheinander. Nichts geschrieben.",
                        z.n
                    ));
                }
                bisher = f;
                if f > anzahl {
                    return Err(format!(
                        "Zeile {}: Feld {f} gibt es nicht. Nichts geschrieben.",
                        z.n
                    ));
                }
                if haelften {
                    Some(("seite_teil", ["links", "rechts"][f - 1].to_owned()))
                } else {
                    let id = ids[f - 1].clone().ok_or(
                        "Die Felder haben noch keine Kennung; bitte erst felder_schreiben. Nichts geschrieben.",
                    )?;
                    Some(("feld", id))
                }
            }
        };
        if let Some((k, wert)) = feld {
            m.insert(k.into(), json!(wert));
        }
        m.insert("text".into(), json!(""));
        zeilen.push(Value::Object(m));
    }
    s.doc_mut().insert("zeilen".into(), Value::Array(zeilen));
    Ok(())
}

/// Trägt die Zeilen ein. Bei `Err` ist `s` womöglich halb geändert und nicht zu speichern.
pub fn eintragen(s: &mut Seite, neu: &[Neu], ueberschreiben: bool) -> Result<Bericht, String> {
    if s.zeilen_anzahl() == 0 {
        if let Some(z) = neu.iter().find(|z| z.text.is_none()) {
            return Err(format!(
                "Zeile {}: Der Text fehlt. Nichts geschrieben.",
                z.n
            ));
        }
        zeilen_anlegen(s, neu)?;
    } else if let Some(z) = neu
        .iter()
        .find(|z| z.feld.is_some() || z.lage[1..].iter().any(Option::is_some))
    {
        return Err(format!(
            "Zeile {}: „feld“, „x0“ und „x1“ gehen hier nur auf einer Seite ohne Zeilen; die Lage ändert zeilen_ordnen. Nichts geschrieben.",
            z.n
        ));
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
        let mut eingetragen = false;
        if let Some(text) = &z.text {
            if !vorher.trim().is_empty() && !ueberschreiben {
                b.belegt.push(z.n);
                continue;
            }
            // Prüft auch halbe Auszeichnung und legt die Einträge zu `[?…]` an.
            let u = quelltext_uebernehmen(s, i, &vorher, text)
                .map_err(|e| format!("Zeile {}: {e} Nichts geschrieben.", z.n))?;
            // Wie beim Bearbeiten in Lesepult: das geänderte Wort auch bei den Personen.
            if let Some((a, b)) = u.woerter.filter(|_| !vorher.trim().is_empty()) {
                personen_nachziehen(s, z.n, &a, &b);
            }
            eingetragen = u.geaendert;
        }
        let (ja, belegt) = angaben_setzen(s, i, z, ueberschreiben)
            .map_err(|e| format!("Zeile {}: {e} Nichts geschrieben.", z.n))?;
        if eingetragen {
            b.eingetragen.push(z.n);
        } else if ja {
            b.ergaenzt.push(z.n);
        }
        if belegt {
            b.angaben_belegt.push(z.n);
        }
    }
    Ok(b)
}

/// Notiz, Lesarten und Grund der Zeile `i`. Ergebnis: etwas geändert, etwas war schon da.
fn angaben_setzen(
    s: &mut Seite,
    i: usize,
    neu: &Neu,
    ueberschreiben: bool,
) -> Result<(bool, bool), String> {
    let Some(z) = s.zeile_mut(i) else {
        return Ok((false, false));
    };
    let (mut ja, mut belegt) = (false, false);
    let mut setzen = |m: &mut Map<String, Value>, k: &str, wert: Value| {
        let frei = match m.get(k) {
            None | Some(Value::Null) => true,
            Some(Value::String(t)) => t.trim().is_empty(),
            Some(Value::Array(l)) => l.is_empty(),
            _ => false,
        };
        if m.get(k) == Some(&wert) {
        } else if frei || ueberschreiben {
            m.insert(k.into(), wert);
            ja = true;
        } else {
            belegt = true;
        }
    };
    if let Some(n) = &neu.notiz {
        setzen(z, "notiz", json!(n));
    }
    if !neu.unsicher.is_empty() {
        // Nach `quelltext_uebernehmen` steht zu jeder Stelle genau ein Eintrag, der Reihe nach.
        let zahl = text_von(z).matches("[?").count();
        let l = z.get_mut("unsicher").and_then(Value::as_array_mut);
        let l = l.filter(|l| l.len() == zahl && zahl == neu.unsicher.len());
        let l = l.ok_or_else(|| {
            format!(
                "Zu „unsicher“ gehören {zahl} Angaben, je [?…] im Text eine, in dieser Reihenfolge."
            )
        })?;
        for (u, n) in l.iter_mut().zip(&neu.unsicher) {
            let Some(u) = u.as_object_mut() else { continue };
            if !n.lesarten.is_empty() {
                // `[?Wort]` legt „Wort“ schon als einzige Lesart an; das ist keine eigene Angabe.
                let erste = u
                    .get("stelle")
                    .and_then(Value::as_str)
                    .and_then(|t| t.strip_prefix("[?")?.strip_suffix(']'))
                    .map(|t| json!([t]));
                if erste.is_some() && u.get("lesarten") == erste.as_ref() {
                    u.insert("lesarten".into(), json!([]));
                }
                setzen(u, "lesarten", json!(n.lesarten));
            }
            if let Some(g) = &n.grund {
                setzen(u, "grund", json!(g));
            }
        }
    }
    Ok((ja, belegt))
}
