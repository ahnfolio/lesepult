//! `eintraege_lesen` und `eintraege_schreiben`: Einträge einer Seite (Zusatz „Einträge“) lesen,
//! anlegen und ergänzen. Regeln wie in [`super::schreiben`]: Vorhandenes nur auf Wunsch, geprüfte
//! Seiten und Kurzschrift nie, alles oder nichts. Gelöscht wird nichts.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use lesepult_kern::aufbereiten::geschrieben::ist_kurzschrift;
use lesepult_kern::sammeln::seite_aendern;
use lesepult_kern::seite::{Seite, SeitenStand};
use regex::Regex;
use serde_json::{Map, Value, json};

use super::aufbereiten::satz;
use super::{GEAENDERT, Inhalt, Quellen, als_text, angabe, oeffnen};
use crate::aufbereiten::fragen::datum_lesen;
use crate::speicherdienst::Uhr;
use crate::zusaetze::eintraege::{ARTEN, eintrag_neu};

pub const FELDER: [&str; 5] = ["datum", "hausnummer", "alter", "ursache", "bemerkung"];
pub const PERSON_FELDER: [&str; 8] = [
    "rolle",
    "bezeichnung",
    "vorname",
    "name",
    "beruf",
    "stand",
    "herkunft",
    "geboren",
];
const TEXT_HOECHSTENS: usize = 1000;

type Texte = Vec<(&'static str, String)>;

struct NeuePerson {
    /// Platz einer vorhandenen Person, ab 0; sonst kommt sie dazu.
    platz: Option<usize>,
    felder: Texte,
}

struct Neu {
    /// Platz eines vorhandenen Eintrags, ab 0; sonst wird er angelegt.
    platz: Option<usize>,
    art: Option<&'static str>,
    zeilen: Vec<i64>,
    felder: Texte,
    personen: Vec<NeuePerson>,
}

fn nummern(e: &Map<String, Value>) -> Vec<i64> {
    let l = e.get("zeilen").and_then(Value::as_array);
    l.into_iter().flatten().filter_map(Value::as_i64).collect()
}

/// Steht in dem Feld eine Lesung von Kurzschrift, für die kein Mensch steht?
fn verdeckt(s: &Seite, zeilen: &[i64], wert: &Value) -> bool {
    wert.as_str().is_some_and(|w| ist_kurzschrift(s, zeilen, w))
}

fn leer(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => true,
        Some(Value::String(t)) => t.trim().is_empty(),
        Some(Value::Array(l)) => l.is_empty(),
        _ => false,
    }
}

fn eintraege(s: &Seite) -> &[Value] {
    let l = s.doc().get("eintraege").and_then(Value::as_array);
    l.map_or(&[], Vec::as_slice)
}

pub fn lesen(q: &Quellen, a: &Value) -> Inhalt {
    let (s, stand) = oeffnen(q, a)?.seite(a)?;
    let mut aus = format!(
        "Stand {}, Fassung {stand}\n\n",
        s.stand_der_seite().status()
    );
    for (i, e) in eintraege(&s).iter().enumerate() {
        let Some(e) = e.as_object() else { continue };
        let zeilen = nummern(e);
        let zeigen = |von: &Map<String, Value>, nach: &mut Map<String, Value>, felder: &[&str]| {
            for f in felder {
                match von.get(*f) {
                    v if leer(v) => {}
                    Some(v) if verdeckt(&s, &zeilen, v) => {
                        drop(nach.insert((*f).into(), json!("⟨?⟩")))
                    }
                    Some(v) => drop(nach.insert((*f).into(), v.clone())),
                    None => {}
                }
            }
        };
        let mut z = Map::new();
        zeigen(e, &mut z, &["art", "zeilen"]);
        zeigen(e, &mut z, &FELDER);
        let personen = e.get("personen").and_then(Value::as_array);
        let personen: Vec<Value> = personen
            .into_iter()
            .flatten()
            .zip(1..)
            .filter_map(|(p, n)| {
                let mut m = Map::new();
                m.insert("person".into(), json!(n));
                zeigen(p.as_object()?, &mut m, &PERSON_FELDER);
                Some(Value::Object(m))
            })
            .collect();
        z.insert("personen".into(), Value::Array(personen));
        aus += &format!("{}: {}\n", i + 1, Value::Object(z));
    }
    if eintraege(&s).is_empty() {
        aus += "Die Seite hat noch keine Einträge.\n";
    }
    Ok(als_text(aus))
}

/// Liest die Textfelder `namen` aus `v`; `ausser` sind die übrigen erlaubten Angaben.
fn texte(v: &Value, namen: &[&'static str], ausser: &[&str]) -> Result<Texte, String> {
    static UNSICHER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[\?[^\[\]]*\]").unwrap());
    let v = v.as_object().ok_or("Hier gehört ein Objekt hin.")?;
    if let Some(k) = v
        .keys()
        .find(|k| !namen.contains(&k.as_str()) && !ausser.contains(&k.as_str()))
    {
        return Err(format!("„{k}“ gibt es hier nicht."));
    }
    let mut aus = Vec::new();
    for f in namen {
        if v.get(*f).is_none_or(Value::is_null) {
            continue;
        }
        let t = satz(&v[*f], f, TEXT_HOECHSTENS)?;
        let unsicher = PERSON_FELDER.contains(f);
        let rest = if unsicher {
            UNSICHER.replace_all(t, "")
        } else {
            t.into()
        };
        if rest.contains(['[', ']', '{', '}']) {
            return Err(if unsicher {
                format!("„{f}“: Unsicheres bitte als [?Wort] schreiben, anderes ohne Klammern.")
            } else {
                format!("„{f}“ steht ohne Klammern; Unsicheres hier weglassen.")
            });
        }
        if *f == "datum" && datum_lesen(t).as_deref() != Some(t) {
            return Err(format!(
                "„{t}“ ist kein Datum; richtig wäre „1809-05-30“, „1809-05“ oder „1809“."
            ));
        }
        aus.push((*f, t.to_owned()));
    }
    Ok(aus)
}

/// Eine Nummer ab 1 als Platz ab 0.
fn platz(v: &Value, name: &str) -> Result<Option<usize>, String> {
    match v.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(n) => match n.as_u64() {
            Some(n) if n > 0 => Ok(Some(n as usize - 1)),
            _ => Err(format!("„{name}“ ist eine Nummer ab 1.")),
        },
    }
}

fn neuer_eintrag(v: &Value) -> Result<Neu, String> {
    let felder = texte(v, &FELDER, &["eintrag", "art", "zeilen", "personen"])?;
    let platz_e = platz(v, "eintrag")?;
    let art = match v.get("art").filter(|a| !a.is_null()) {
        None if platz_e.is_none() => return Err("„art“ fehlt.".into()),
        None => None,
        Some(a) => Some(
            *ARTEN
                .iter()
                .find(|x| a.as_str() == Some(x))
                .ok_or_else(|| format!("„art“ ist eine von: {}.", ARTEN.join(", ")))?,
        ),
    };
    let zeilen = match v.get("zeilen").filter(|z| !z.is_null()) {
        None if platz_e.is_none() => return Err("„zeilen“ fehlt.".into()),
        None => Vec::new(),
        Some(z) => {
            let l: Option<BTreeSet<i64>> = z
                .as_array()
                .and_then(|l| l.iter().map(Value::as_i64).collect());
            l.filter(|l| !l.is_empty())
                .ok_or("„zeilen“ nennt die Nummern der Zeilen.")?
                .into_iter()
                .collect()
        }
    };
    let mut personen = Vec::new();
    for (p, n) in v["personen"].as_array().into_iter().flatten().zip(1..) {
        let fehler = |e: String| format!("{n}. Person: {e}");
        let felder = texte(p, &PERSON_FELDER, &["person"]).map_err(fehler)?;
        let platz_p = platz(p, "person").map_err(fehler)?;
        if platz_p.is_some() && platz_e.is_none() {
            return Err(fehler(
                "„person“ gibt es nur bei vorhandenen Einträgen.".into(),
            ));
        }
        if platz_p.is_none() && !felder.iter().any(|(f, _)| *f == "rolle") {
            return Err(fehler("„rolle“ fehlt.".into()));
        }
        personen.push(NeuePerson {
            platz: platz_p,
            felder,
        });
    }
    if !v["personen"].is_array() && !v["personen"].is_null() {
        return Err("„personen“ ist eine Liste.".into());
    }
    if art.is_none() && zeilen.is_empty() && felder.is_empty() && personen.is_empty() {
        return Err("Es steht nichts zum Eintragen da.".into());
    }
    Ok(Neu {
        platz: platz_e,
        art,
        zeilen,
        felder,
        personen,
    })
}

#[derive(Default)]
struct Bericht {
    geaendert: BTreeSet<usize>,
    neu: Vec<usize>,
    belegt: Vec<String>,
    kurzschrift: Vec<String>,
}

impl Bericht {
    fn text(&self) -> String {
        let l = |l: &mut dyn Iterator<Item = &usize>| {
            l.map(|i| (i + 1).to_string())
                .collect::<Vec<_>>()
                .join(", ")
        };
        let mut aus = String::new();
        if !self.neu.is_empty() {
            aus += &format!("Neu: {}\n", l(&mut self.neu.iter()));
        }
        if !self.geaendert.is_empty() {
            aus += &format!("Ergänzt: {}\n", l(&mut self.geaendert.iter()));
        }
        if aus.is_empty() {
            aus += "Nichts eingetragen.\n";
        }
        if !self.belegt.is_empty() {
            aus += &format!(
                "Schon ausgefüllt: {} (nicht geändert)\n",
                self.belegt.join(", ")
            );
        }
        if !self.kurzschrift.is_empty() {
            aus += &format!(
                "Kurzschrift: {} (ändert nur ein Mensch)\n",
                self.kurzschrift.join(", ")
            );
        }
        aus
    }
}

/// Setzt ein Feld, wenn es leer ist oder ersetzt werden darf.
fn setzen(
    m: &mut Map<String, Value>,
    feld: &str,
    wert: Value,
    ueberschreiben: bool,
    gesperrt: bool,
    wo: String,
    b: &mut Bericht,
) -> bool {
    if m.get(feld) == Some(&wert) {
        return false;
    }
    if gesperrt {
        b.kurzschrift.push(wo);
        return false;
    }
    if !leer(m.get(feld)) && !ueberschreiben {
        b.belegt.push(wo);
        return false;
    }
    m.insert(feld.into(), wert);
    true
}

/// Trägt ein. Bei `Err` ist `s` womöglich halb geändert und nicht zu speichern.
fn eintragen(s: &mut Seite, neu: &[Neu], ueberschreiben: bool) -> Result<Bericht, String> {
    if s.stand_der_seite() == SeitenStand::Geprueft {
        return Err("Die Seite ist geprüft; die KI ändert sie nicht. Den Stand kann nur ein Mensch in Lesepult zurücksetzen. Nichts geschrieben.".into());
    }
    let nicht = |i: usize, e: String| format!("{}. Angabe: {e} Nichts geschrieben.", i + 1);
    let mut b = Bericht::default();
    for (i, x) in neu.iter().enumerate() {
        if let Some(n) = x.zeilen.iter().find(|n| s.index_von_n(**n).is_none()) {
            return Err(nicht(i, format!("Zeile {n} gibt es nicht.")));
        }
        let alt = x.platz.and_then(|k| eintraege(s).get(k)?.as_object());
        // Auch die bisherigen Zeilen zählen: Womöglich bleiben sie, oder das Wort stammt von dort.
        let mut zeilen: Vec<Vec<i64>> = alt.map(nummern).into_iter().collect();
        if alt.is_none() || !x.zeilen.is_empty() {
            zeilen.push(x.zeilen.clone());
        }
        let mut werte = x
            .felder
            .iter()
            .chain(x.personen.iter().flat_map(|p| &p.felder));
        if werte.any(|(_, w)| zeilen.iter().any(|z| ist_kurzschrift(s, z, w))) {
            return Err(nicht(i, "Kurzschrift liest nur ein Mensch.".into()));
        }
    }
    // Erst die vorhandenen: Neue verschieben die Nummern.
    for (i, x) in neu.iter().enumerate() {
        let Some(platz) = x.platz else { continue };
        let vorher = s.clone();
        let alt = eintraege(&vorher)
            .get(platz)
            .and_then(Value::as_object)
            .ok_or_else(|| nicht(i, format!("Eintrag {} gibt es nicht.", platz + 1)))?;
        let zeilen = nummern(alt);
        let kurz = |v: Option<&Value>| v.is_some_and(|v| verdeckt(&vorher, &zeilen, v));
        let person_alt = |k: usize| alt.get("personen")?.as_array()?.get(k)?.as_object();
        // An den Zeilen hängt, was als Kurzschrift gilt: Ist etwas verdeckt, bleiben sie.
        let personen_alt = alt.get("personen").and_then(Value::as_array);
        let etwas_kurz = FELDER.iter().any(|f| kurz(alt.get(*f)))
            || personen_alt
                .into_iter()
                .flatten()
                .any(|p| PERSON_FELDER.iter().any(|f| kurz(p.get(*f))));
        let nr = platz + 1;
        let liste = s.doc_mut().get_mut("eintraege");
        let e = liste
            .and_then(|l| l.get_mut(platz)?.as_object_mut())
            .ok_or_else(|| nicht(i, format!("Eintrag {nr} gibt es nicht.")))?;
        let mut ja = false;
        if let Some(art) = x.art {
            let wo = format!("{nr} art");
            ja |= setzen(e, "art", json!(art), ueberschreiben, false, wo, &mut b);
        }
        if !x.zeilen.is_empty() {
            let (wert, wo) = (json!(x.zeilen), format!("{nr} zeilen"));
            ja |= setzen(e, "zeilen", wert, ueberschreiben, etwas_kurz, wo, &mut b);
        }
        for (f, w) in &x.felder {
            let (wo, zu) = (format!("{nr} {f}"), kurz(alt.get(*f)));
            ja |= setzen(e, f, json!(w), ueberschreiben, zu, wo, &mut b);
        }
        for p in &x.personen {
            if p.platz.is_none() {
                let l = e.entry("personen").or_insert_with(|| json!([]));
                if l.is_null() {
                    *l = json!([]);
                }
                l.as_array_mut()
                    .ok_or_else(|| nicht(i, "Die Personen dort sind keine Liste.".into()))?
                    .push(person(p));
                ja = true;
                continue;
            }
            let k = p.platz.unwrap_or_default();
            let m = e
                .get_mut("personen")
                .and_then(|l| l.get_mut(k)?.as_object_mut())
                .filter(|_| person_alt(k).is_some())
                .ok_or_else(|| nicht(i, format!("Person {} gibt es dort nicht.", k + 1)))?;
            for (f, w) in &p.felder {
                let zu = kurz(person_alt(k).and_then(|m| m.get(*f)));
                let wo = format!("{nr} Person {} {f}", k + 1);
                ja |= setzen(m, f, json!(w), ueberschreiben, zu, wo, &mut b);
            }
        }
        if ja {
            b.geaendert.insert(platz);
        }
    }
    for (i, x) in neu.iter().enumerate().filter(|(_, x)| x.platz.is_none()) {
        let platz = x
            .zeilen
            .first()
            .and_then(|n| s.index_von_n(*n))
            .and_then(|zi| eintrag_neu(s, zi))
            .ok_or_else(|| nicht(i, "Der Eintrag ließ sich nicht anlegen.".into()))?;
        let liste = s.doc_mut().get_mut("eintraege");
        let Some(e) = liste.and_then(|l| l.get_mut(platz)?.as_object_mut()) else {
            continue;
        };
        e.insert("art".into(), json!(x.art));
        e.insert("zeilen".into(), json!(x.zeilen));
        for (f, w) in &x.felder {
            e.insert((*f).into(), json!(w));
        }
        e.insert("personen".into(), x.personen.iter().map(person).collect());
        for n in b.neu.iter_mut().filter(|n| **n >= platz) {
            *n += 1;
        }
        b.geaendert = b
            .geaendert
            .iter()
            .map(|n| n + usize::from(*n >= platz))
            .collect();
        b.neu.push(platz);
    }
    b.neu.sort_unstable();
    Ok(b)
}

fn person(p: &NeuePerson) -> Value {
    let felder = p.felder.iter().map(|(f, w)| ((*f).to_owned(), json!(w)));
    Value::Object(felder.collect())
}

pub fn schreiben(q: &Quellen, a: &Value) -> Inhalt {
    let liste = a["eintraege"]
        .as_array()
        .filter(|l| !l.is_empty())
        .ok_or("Die Angabe „eintraege“ fehlt.")?;
    let mut schon = BTreeSet::new();
    let mut neu = Vec::new();
    for (v, n) in liste.iter().zip(1..) {
        let nicht = |e: String| format!("{n}. Angabe: {e} Nichts geschrieben.");
        let e = neuer_eintrag(v).map_err(nicht)?;
        if e.platz.is_some_and(|p| !schon.insert(p)) {
            return Err(nicht("Der Eintrag steht doppelt da.".into()));
        }
        neu.push(e);
    }
    let ueberschreiben = a["ueberschreiben"].as_bool().unwrap_or(false);
    let fassung = angabe(a, "fassung")?;
    let o = oeffnen(q, a)?;
    let (gelesen, stand) = o.seite(a)?;
    if fassung != stand {
        return Err(GEAENDERT.into());
    }
    let uhr = Uhr::default();
    let mut ergebnis = Err(GEAENDERT.to_owned());
    let (_, neue) = seite_aendern(
        &o.projekt,
        angabe(a, "seite")?,
        o.frist,
        &uhr.stempel(),
        &mut |s| {
            // Zwischen Prüfen und Schreiben geändert: Die Nummern könnten anderes meinen.
            if *s != gelesen {
                return 0;
            }
            ergebnis = eintragen(s, &neu, ueberschreiben);
            let zahl = ergebnis
                .as_ref()
                .map_or(0, |b| b.neu.len() + b.geaendert.len());
            if zahl > 0 {
                s.als_bearbeitet(&uhr.heute());
            }
            zahl as u32
        },
    )
    .map_err(|e| format!("Nicht geschrieben: {e}"))?;
    Ok(als_text(format!("{}Fassung {neue}\n", ergebnis?.text())))
}
