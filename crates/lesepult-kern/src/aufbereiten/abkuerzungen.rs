//! Abkürzungen: was sie heißen, wo sie stehen und wer es festgelegt hat. Einmal festgelegt, gilt
//! eine Bedeutung an allen Stellen; eine einzelne Stelle kann davon abweichen.

use super::PersonOrt;
use super::fassung::Aufbereitet;
use super::gemeint::{Gemeint, Grund, Sicherheit, wie_geschrieben};
use super::geschrieben::{Angabe, Herkunft};
use super::regelwerk::{KurzArt, Regelwerk, mitgeliefert};
use regex::Regex;
use std::collections::BTreeMap;
use std::sync::LazyLock;

/// Ein Wort, mit dem Punkt dahinter. „Joh.Gg.“ sind zwei.
static WORT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[\p{L}\p{N}][\p{L}\p{M}\p{N}'’-]*\.?").unwrap());

fn woerter(text: &str) -> impl Iterator<Item = &str> {
    WORT.find_iter(text).map(|m| m.as_str())
}

/// Kann `kurz` als Abkürzung in einem Text gefunden werden? Dafür muss es ein einzelnes Wort sein.
pub fn ist_wort(kurz: &str) -> bool {
    WORT.find(kurz).is_some_and(|m| m.as_str() == kurz) && kurz.contains(char::is_alphabetic)
}

pub fn enthaelt(text: &str, kurz: &str) -> bool {
    text.contains(kurz) && woerter(text).any(|w| w == kurz)
}

/// Schreibt Abkürzungen in `text` aus; wozu `bedeutung` nichts weiß, bleibt stehen.
pub fn ausschreiben<'a>(text: &str, bedeutung: impl Fn(&str) -> Option<&'a str>) -> String {
    let mut aus = String::with_capacity(text.len());
    let (mut ende, mut ersetzt) = (0, false);
    for m in WORT.find_iter(text) {
        let dazwischen = &text[ende..m.start()];
        if dazwischen.is_empty() && ersetzt {
            aus.push(' ');
        }
        aus.push_str(dazwischen);
        let voll = bedeutung(m.as_str());
        ersetzt = voll.is_some();
        aus.push_str(voll.unwrap_or(m.as_str()));
        ende = m.end();
    }
    aus.push_str(&text[ende..]);
    aus
}

/// Die Bedeutung, wenn es genau eine gibt.
fn eindeutig<'a>(regeln: &'a Regelwerk, art: KurzArt, wort: &str) -> Option<&'a str> {
    match regeln.kurz(art).get(wort)?.as_slice() {
        [eine] => Some(eine),
        _ => None,
    }
}

/// `text`, darin `kurz` als `wert`; übrige Abkürzungen nach den Regeln.
pub fn ausgeschrieben(
    text: &str,
    art: KurzArt,
    kurz: &str,
    wert: &str,
    regeln: &Regelwerk,
) -> String {
    ausschreiben(text, |w| {
        if w == kurz {
            Some(wert)
        } else {
            eindeutig(regeln, art, w)
        }
    })
}

/// Was `kurz` heißt, wenn mit dem ganzen `text` `voll` gemeint ist.
pub fn bedeutung_aus(
    text: &str,
    art: KurzArt,
    kurz: &str,
    voll: &str,
    regeln: &Regelwerk,
) -> Option<String> {
    let m = WORT.find_iter(text).find(|m| m.as_str() == kurz)?;
    let rest = |t: &str| {
        ausschreiben(t, |w| eindeutig(regeln, art, w))
            .trim()
            .to_owned()
    };
    let wert = voll
        .strip_prefix(&rest(&text[..m.start()]))?
        .strip_suffix(&rest(&text[m.end()..]))?
        .trim();
    (!wert.is_empty()).then(|| wert.to_owned())
}

/// Abkürzungen im Text, die nicht genau eine Bedeutung haben, mit den möglichen (keine:
/// unbekannt).
pub fn mehrdeutig(text: &str, art: KurzArt, regeln: &Regelwerk) -> Vec<(String, Vec<String>)> {
    woerter(text)
        .filter_map(|w| match regeln.kurz(art).get(w) {
            Some(b) if b.len() == 1 => None,
            Some(b) => Some((w.to_owned(), b.clone())),
            None => ist_abgekuerzt(w).then(|| (w.to_owned(), Vec::new())),
        })
        .collect()
}

fn ist_abgekuerzt(wort: &str) -> bool {
    wort.ends_with('.') && wort.contains(char::is_alphabetic)
}

fn voll(a: &Angabe, art: KurzArt, regeln: &Regelwerk, g: Gemeint) -> Gemeint {
    let voll = ausschreiben(&a.text, |w| eindeutig(regeln, art, w));
    if voll == a.text {
        return g;
    }
    Gemeint {
        wert: Some(voll),
        grund: Grund::Abkuerzung,
        ..g
    }
}

pub fn vorname(a: &Angabe, regeln: &Regelwerk) -> Gemeint {
    let g = wie_geschrieben(a);
    if g.sicherheit == Sicherheit::Fragen || a.text.is_empty() {
        return g;
    }
    if let Some((kurz, moeglich)) = mehrdeutig(&a.text, KurzArt::Vorname, regeln).first() {
        let grund = if moeglich.is_empty() {
            format!("Abkürzung „{kurz}“ unbekannt")
        } else {
            format!("„{kurz}“ kann {} sein", moeglich.join(" oder "))
        };
        return Gemeint {
            grund: Grund::Offen(grund),
            sicherheit: Sicherheit::Fragen,
            ..g
        };
    }
    voll(a, KurzArt::Vorname, regeln, g)
}

/// Eine unbekannte Abkürzung bleibt stehen und gilt trotzdem: Auch „Häck.“ und „Häck.“ sind
/// derselbe Beruf.
pub fn beruf(a: &Angabe, regeln: &Regelwerk) -> Gemeint {
    stehen_lassen(a, KurzArt::Beruf, regeln)
}

/// Bezeichnung eines Gebäudes, Abkürzungen wie beim Beruf.
pub fn gebaeude(a: &Angabe, regeln: &Regelwerk) -> Gemeint {
    stehen_lassen(a, KurzArt::Gebaeude, regeln)
}

fn stehen_lassen(a: &Angabe, art: KurzArt, regeln: &Regelwerk) -> Gemeint {
    let g = wie_geschrieben(a);
    if g.sicherheit == Sicherheit::Fragen {
        return g;
    }
    voll(a, art, regeln, g)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Festgelegt {
    /// Mindestens eine Stelle ist offen.
    Offen,
    /// Ohne gemeinsame Bedeutung, aber jede Stelle hat ihre eigene Antwort.
    Einzeln,
    /// In diesem Projekt festgelegt.
    Projekt,
    Mitgeliefert,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KurzStelle {
    pub ort: PersonOrt,
    /// Die ganze Angabe („Joh. Gg.“).
    pub geschrieben: String,
    /// Nur an dieser Stelle festgelegt: was hier gemeint ist.
    pub hier: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Abkuerzung {
    pub art: KurzArt,
    pub kurz: String,
    /// Was sie heißt; mehrere oder keine: noch nicht festgelegt.
    pub heisst: Vec<String>,
    pub festgelegt: Festgelegt,
    pub stellen: Vec<KurzStelle>,
}

/// Alle Angaben, in denen Abkürzungen gelten, mit dem, was gemeint ist. Was unsicher gelesen ist,
/// wird erst in „Prüfen“ geklärt.
fn angaben<'a>(
    eintraege: impl Iterator<Item = &'a Aufbereitet>,
) -> impl Iterator<Item = (KurzArt, &'a PersonOrt, &'a Angabe, &'a Gemeint)> {
    eintraege
        .flat_map(|e| {
            let personen = e.personen.iter().flat_map(|p| {
                [
                    (KurzArt::Vorname, &p.ort, &p.geschrieben.vorname, &p.vorname),
                    (KurzArt::Beruf, &p.ort, &p.geschrieben.beruf, &p.beruf),
                ]
            });
            let gebaeude = e.geschrieben.gebaeude.iter().zip(&e.gebaeude);
            personen.chain(gebaeude.map(|((ort, a), g)| (KurzArt::Gebaeude, ort, a, g)))
        })
        .filter(|(_, _, a, g)| {
            let da = matches!(
                a.herkunft,
                Herkunft::Geschrieben | Herkunft::AusZeileDarueber
            );
            da && !a.unsicher && g.alte_antwort.is_none()
        })
}

fn stelle(ort: &PersonOrt, a: &Angabe, g: &Gemeint) -> KurzStelle {
    KurzStelle {
        ort: ort.clone(),
        geschrieben: a.text.clone(),
        hier: (g.grund == Grund::Nutzer).then(|| g.wert.clone().unwrap_or_else(|| a.text.clone())),
    }
}

/// Alle Stellen mit `kurz`, auch wenn es noch keine Abkürzung ist.
pub fn stellen_mit(eintraege: &[Aufbereitet], art: KurzArt, kurz: &str) -> Vec<KurzStelle> {
    angaben(eintraege.iter())
        .filter(|(x, _, a, _)| *x == art && enthaelt(&a.text, kurz))
        .map(|(_, ort, a, g)| stelle(ort, a, g))
        .collect()
}

/// Alle Abkürzungen, die vorkommen, und alle im Projekt festgelegten.
pub fn sammeln<'a>(
    eintraege: impl Iterator<Item = &'a Aufbereitet>,
    regeln: &Regelwerk,
) -> Vec<Abkuerzung> {
    let mut stellen: BTreeMap<(KurzArt, &str), Vec<KurzStelle>> = BTreeMap::new();
    for (art, ort, a, g) in angaben(eintraege) {
        for w in woerter(&a.text) {
            if !regeln.kurz(art).contains_key(w) && !ist_abgekuerzt(w) {
                continue;
            }
            let v = stellen.entry((art, w)).or_default();
            // „Joh. Joh.“ ist eine Stelle.
            if v.last().is_none_or(|s| s.ort != *ort) {
                v.push(stelle(ort, a, g));
            }
        }
    }
    let eigen = |art, kurz: &str, b: &[String]| b.len() == 1 && !mitgeliefert(art, kurz).eq(b);
    for art in KurzArt::ALLE {
        for (kurz, b) in regeln.kurz(art) {
            if eigen(art, kurz, b) {
                stellen.entry((art, kurz)).or_default();
            }
        }
    }
    stellen
        .into_iter()
        .map(|((art, kurz), stellen)| {
            let heisst = regeln.kurz(art).get(kurz).cloned().unwrap_or_default();
            let festgelegt = if heisst.len() != 1 {
                if stellen.iter().all(|s| s.hier.is_some()) {
                    Festgelegt::Einzeln
                } else {
                    Festgelegt::Offen
                }
            } else if eigen(art, kurz, &heisst) {
                Festgelegt::Projekt
            } else {
                Festgelegt::Mitgeliefert
            };
            Abkuerzung {
                art,
                kurz: kurz.to_owned(),
                heisst,
                festgelegt,
                stellen,
            }
        })
        .collect()
}
