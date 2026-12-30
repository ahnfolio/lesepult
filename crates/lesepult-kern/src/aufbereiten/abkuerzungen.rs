//! Abkürzungen: was sie heißen, wo sie stehen und wer es festgelegt hat. Einmal festgelegt, gilt
//! eine Bedeutung an allen Stellen; eine einzelne Stelle kann davon abweichen.

use super::PersonOrt;
use super::antworten::GemeintFeld;
use super::fassung::Aufbereitet;
use super::gemeint::{Gemeint, Grund, Sicherheit, wie_geschrieben};
use super::geschrieben::{Angabe, Herkunft};
use super::regelwerk::{KurzArt, Regelwerk};
use crate::auszeichnung::ohne_auszeichnung;
use crate::kurzschrift::text_verdeckt;
use crate::seite::Seite;
use regex::Regex;
use std::collections::{BTreeMap, HashMap, HashSet};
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
    match regeln.bedeutungen(art, wort).map(Vec::as_slice) {
        Some([eine]) => Some(eine),
        _ => regeln.ki_gilt(art, wort).map(|k| k.wert.as_str()),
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
        .filter(|w| eindeutig(regeln, art, w).is_none())
        .filter_map(|w| match regeln.bedeutungen(art, w) {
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
    let ki = woerter(&a.text).find_map(|w| regeln.ki_gilt(art, w));
    let grund = match ki {
        Some(k) => Grund::Ki {
            text: k.grund.clone(),
            statt: Box::new(Grund::Offen(format!("Abkürzung „{}“ offen", k.kurz))),
        },
        None => Grund::Abkuerzung,
    };
    Gemeint {
        wert: Some(voll),
        grund,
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
    /// Welche Angabe es ist.
    pub feld: GemeintFeld,
    /// Die ganze Angabe („Joh. Gg.“).
    pub geschrieben: String,
    /// Nur an dieser Stelle festgelegt: was hier gemeint ist.
    pub hier: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KurzZeilenstelle {
    pub rel: String,
    /// Nummer der Zeile.
    pub zeile: i64,
    /// Die Zeile, bei Spalten nur die mit der Abkürzung.
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Abkuerzung {
    pub art: KurzArt,
    pub kurz: String,
    /// Was sie heißt; mehrere oder keine: noch nicht festgelegt.
    pub heisst: Vec<String>,
    pub festgelegt: Festgelegt,
    /// Angaben in Einträgen.
    pub stellen: Vec<KurzStelle>,
    /// Zeilen der Abschrift, deren Einträge sie nicht enthalten.
    pub zeilen: Vec<KurzZeilenstelle>,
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

fn stelle(ort: &PersonOrt, art: KurzArt, a: &Angabe, g: &Gemeint) -> KurzStelle {
    KurzStelle {
        ort: ort.clone(),
        feld: art.feld(),
        geschrieben: a.text.clone(),
        hier: (g.grund == Grund::Nutzer).then(|| g.wert.clone().unwrap_or_else(|| a.text.clone())),
    }
}

/// Alle Stellen mit `kurz`, auch wenn es noch keine Abkürzung ist.
pub fn stellen_mit(eintraege: &[Aufbereitet], art: KurzArt, kurz: &str) -> Vec<KurzStelle> {
    angaben(eintraege.iter())
        .filter(|(x, _, a, _)| (*x == art || art == KurzArt::Text) && enthaelt(&a.text, kurz))
        .map(|(art, ort, a, g)| stelle(ort, art, a, g))
        .collect()
}

/// Die Abschrift aller Seiten in Stücken: je Zeile und Spalte eines, ohne Auszeichnung,
/// Kurzschrift und unsichere Stellen.
fn stuecke<'a>(
    bestand: impl Iterator<Item = (&'a String, &'a Seite)>,
) -> Vec<(&'a str, i64, String)> {
    static OFFEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[\?[^\]]*\]|⟨[^⟩]*⟩").unwrap());
    let mut aus = Vec::new();
    for (rel, s) in bestand {
        for z in (0..s.zeilen_anzahl()).filter_map(|i| s.zeile(i)) {
            let Some(n) = z.get("n").and_then(serde_json::Value::as_i64) else {
                continue;
            };
            let text = text_verdeckt(z);
            for spalte in OFFEN.replace_all(&text, "…").split('\t') {
                let t = ohne_auszeichnung(spalte);
                if !t.is_empty() {
                    aus.push((rel.as_str(), n, t));
                }
            }
        }
    }
    aus
}

/// Sieht das Wort `m` in `text` nach einer Abkürzung aus und nicht nach einem Satzende?
fn mitten_im_satz(text: &str, m: &regex::Match<'_>) -> bool {
    if !ist_abgekuerzt(m.as_str()) || m.as_str().starts_with(|c: char| c.is_numeric()) {
        return false;
    }
    match text[m.end()..].trim_start().chars().next() {
        None => false,
        Some(c) if c.is_uppercase() => m.as_str().chars().count() <= 7,
        Some(c) => c.is_alphanumeric() || ",;:)&".contains(c),
    }
}

/// Alle Zeilen der Abschrift, in denen `kurz` steht.
pub fn zeilen_mit(bestand: &BTreeMap<String, Seite>, kurz: &str) -> Vec<KurzZeilenstelle> {
    let mut aus: Vec<KurzZeilenstelle> = Vec::new();
    for (rel, zeile, text) in stuecke(bestand.iter()) {
        let schon = aus.last().is_some_and(|z| z.rel == rel && z.zeile == zeile);
        if !schon && enthaelt(&text, kurz) {
            aus.push(KurzZeilenstelle {
                rel: rel.to_owned(),
                zeile,
                text,
            });
        }
    }
    aus
}

/// Alle Abkürzungen, die in Einträgen oder in der Abschrift `bestand` vorkommen, und alle im
/// Projekt festgelegten.
pub fn sammeln<'a>(
    eintraege: impl Iterator<Item = &'a Aufbereitet> + Clone,
    bestand: impl Iterator<Item = (&'a String, &'a Seite)>,
    regeln: &Regelwerk,
) -> Vec<Abkuerzung> {
    type Orte = (Vec<KurzStelle>, Vec<KurzZeilenstelle>);
    let mut funde: BTreeMap<(KurzArt, String), Orte> = BTreeMap::new();
    let zeilen: HashMap<_, _> = (eintraege.clone())
        .map(|e| (&e.geschrieben.ort, &e.geschrieben.zeilen))
        .collect();
    // Zeilen, zu denen es das Wort schon in einem Eintrag gibt.
    let mut belegt: HashSet<(&str, i64, &str)> = HashSet::new();
    for (art, ort, a, g) in angaben(eintraege) {
        for w in woerter(&a.text) {
            if regeln.bedeutungen(art, w).is_none() && !ist_abgekuerzt(w) {
                continue;
            }
            for n in zeilen.get(&ort.eintrag).into_iter().copied().flatten() {
                belegt.insert((&ort.eintrag.rel, *n, w));
            }
            let v = &mut funde
                .entry((regeln.quelle(art, w), w.to_owned()))
                .or_default()
                .0;
            // „Joh. Joh.“ ist eine Stelle.
            if v.last()
                .is_none_or(|s| s.ort != *ort || s.feld != art.feld())
            {
                v.push(stelle(ort, art, a, g));
            }
        }
    }

    let stuecke = stuecke(bestand);
    // Was auch ohne Punkt vorkommt, ist ein ganzes Wort am Ende eines Satzes.
    let ganz: HashSet<String> = (stuecke.iter())
        .flat_map(|(_, _, t)| woerter(t))
        .filter(|w| !w.ends_with('.'))
        .map(str::to_lowercase)
        .collect();
    let unbekannt: HashSet<&str> = (stuecke.iter())
        .flat_map(|(_, _, t)| {
            WORT.find_iter(t)
                .filter(|m| mitten_im_satz(t, m))
                .map(|m| m.as_str())
        })
        .filter(|w| !ganz.contains(&w.trim_end_matches('.').to_lowercase()))
        .collect();
    let art_im_text = |w: &str, funde: &BTreeMap<(KurzArt, String), Orte>| {
        let geregelt = |a: &KurzArt| regeln.eigene(*a, w);
        let bekannt = |a: &KurzArt| regeln.kurz(*a).contains_key(w);
        let gefunden = |a: &KurzArt| funde.contains_key(&(*a, w.to_owned()));
        let alle = || KurzArt::ALLE.into_iter();
        (alle().find(geregelt))
            .or_else(|| alle().find(bekannt))
            .or_else(|| alle().find(gefunden))
            .or_else(|| unbekannt.contains(w).then_some(KurzArt::Text))
    };
    for (rel, n, text) in &stuecke {
        for w in woerter(text) {
            if belegt.contains(&(*rel, *n, w)) {
                continue;
            }
            let Some(art) = art_im_text(w, &funde) else {
                continue;
            };
            let v = &mut funde.entry((art, w.to_owned())).or_default().1;
            if v.last().is_none_or(|z| z.rel != *rel || z.zeile != *n) {
                v.push(KurzZeilenstelle {
                    rel: (*rel).to_owned(),
                    zeile: *n,
                    text: text.clone(),
                });
            }
        }
    }

    for art in KurzArt::ALLE {
        for kurz in regeln.kurz(art).keys() {
            if regeln.eigene(art, kurz) {
                funde.entry((art, kurz.clone())).or_default();
            }
        }
    }
    funde
        .into_iter()
        .map(|((art, kurz), (stellen, zeilen))| {
            let heisst = regeln.kurz(art).get(&kurz).cloned().unwrap_or_default();
            let festgelegt = if heisst.len() != 1 {
                if zeilen.is_empty() && stellen.iter().all(|s| s.hier.is_some()) {
                    Festgelegt::Einzeln
                } else {
                    Festgelegt::Offen
                }
            } else if regeln.eigene(art, &kurz) {
                Festgelegt::Projekt
            } else {
                Festgelegt::Mitgeliefert
            };
            Abkuerzung {
                art,
                kurz,
                heisst,
                festgelegt,
                stellen,
                zeilen,
            }
        })
        .collect()
}
