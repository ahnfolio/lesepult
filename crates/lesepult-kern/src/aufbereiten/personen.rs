//! Dieselbe Person in mehreren Einträgen der Abschrift. Von selbst zusammengefasst wird nur, was
//! eindeutig ist; was darüber hinaus dieselbe Person sein könnte, fragt [`super::vergleich`].

use super::PersonOrt;
use super::besitzer::Besitzerbestand;
use super::erschliessen::{belegt, beruf_gleich, partner, voller_name, widerspruch};
use super::fassung::{Aufbereitet, AufbereitetePerson};
use super::haushalt::{ist_taeufling, ist_verstorben};
use super::regelwerk::{Genannt, Gruppenantwort, Hausverweis, Regelwerk};
use super::zaehlung::jahr;
use std::collections::{BTreeMap, HashMap, HashSet};

/// Ein Mensch mit seinen Nennungen in der Abschrift, nach Datum. Jede vergleichbare Nennung
/// gehört zu genau einem, auch wenn sie allein steht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mensch {
    pub nennungen: Vec<PersonOrt>,
    /// Nur nach den Regeln, ohne eine Antwort.
    pub automatisch: bool,
    /// Gewählter gemeinsamer Name zum Suchen: Vorname, Familienname.
    pub suchname: Option<(String, String)>,
    /// Zugeordnete Person der Hausgeschichte.
    pub hausperson: Option<i64>,
    /// Personen der Hausgeschichte, die es ausdrücklich nicht sind.
    pub nicht: Vec<i64>,
    /// Personen der Hausgeschichte, die es sein könnten; nie zugeordnet, nur zum Fragen.
    pub moeglich: Vec<i64>,
}

pub(super) type Nennung<'a> = (&'a Aufbereitet, &'a AufbereitetePerson);

/// Der Name, wie er im Eintrag steht („Mich. Güntter“).
pub fn geschrieben(p: &AufbereitetePerson) -> String {
    format!("{} {}", p.geschrieben.vorname.text, p.geschrieben.name.text)
        .trim()
        .to_owned()
}

/// Ein verstorbenes Kind; wie bei Täuflingen sind zwei davon zwei Kinder.
fn ist_totes_kind((e, p): Nennung) -> bool {
    let b = p.geschrieben.bezeichnung.text.to_lowercase();
    ist_verstorben(&p.geschrieben.rolle)
        && ["kind", "sohn", "söhn", "tochter", "töchter"]
            .iter()
            .any(|k| b.contains(k))
        && p.geschrieben.beruf.text.is_empty()
        && partner(e, p).is_none()
}

/// Eltern, Verstorbene und Personen der Berufslisten, also wer im Haus wohnt, ohne die Kinder.
fn kommt_in_frage(n: Nennung) -> bool {
    n.1.wohnt.im_haus() && !ist_taeufling(&n.1.geschrieben.rolle) && !ist_totes_kind(n)
}

pub(super) fn haus(e: &Aufbereitet) -> Option<(&str, &str)> {
    let z = &e.zaehlung;
    let entschieden = z.sicherheit == super::gemeint::Sicherheit::Klar;
    Some((
        belegt(&e.hausnummer)?,
        entschieden.then(|| z.wert.as_deref().unwrap_or(""))?,
    ))
}

pub fn ist_frau(rolle: &str) -> bool {
    ["mutter", "ehefrau", "witwe", "patin"].contains(&rolle.to_lowercase().as_str())
}

/// Der Beruf; bei Frauen ohne eigenen der des Mannes.
pub(super) fn beruf<'a>((e, p): Nennung<'a>) -> Option<&'a str> {
    belegt(&p.beruf).or_else(|| {
        ist_frau(&p.geschrieben.rolle)
            .then(|| belegt(&partner(e, p)?.beruf))
            .flatten()
    })
}

pub(super) fn jahr_von(n: Nennung) -> Option<i32> {
    jahr(n.0.datum.wert.as_deref())
}

/// Vergleich zweier Nennungen gleichen Namens.
enum Vergleich {
    Gleich,
    /// Etwas fehlt, nichts widerspricht.
    Fehlt,
    Widerspruch,
    /// Anderer Beruf, anderes Haus oder zu lange her.
    Fremd,
}

fn vergleichen(a: Nennung, b: Nennung, regeln: &Regelwerk) -> Vergleich {
    if a.0.geschrieben.ort == b.0.geschrieben.ort {
        return Vergleich::Fremd;
    }
    let nah = jahr_von(a)
        .zip(jahr_von(b))
        .map(|(x, y)| x.abs_diff(y) <= regeln.abstand_jahre);
    let beruf = beruf(a)
        .zip(beruf(b))
        .map(|(x, y)| beruf_gleich(x, y, regeln));
    let hier = haus(a.0).zip(haus(b.0)).map(|(x, y)| x == y);
    if [nah, beruf, hier].contains(&Some(false)) {
        Vergleich::Fremd
    } else if widerspruch(a, b).is_some() {
        Vergleich::Widerspruch
    } else if [nah, beruf, hier].contains(&None) {
        Vergleich::Fehlt
    } else {
        Vergleich::Gleich
    }
}

/// Alle vergleichbaren Nennungen nach Ort.
pub(super) fn nennungen(alle: &[Aufbereitet]) -> HashMap<&PersonOrt, Nennung<'_>> {
    alle.iter()
        .flat_map(|e| e.personen.iter().map(move |p| (&p.ort, (e, p))))
        .collect()
}

#[derive(Default)]
struct Gruppe<'a> {
    wer: Vec<Nennung<'a>>,
    /// Aus Antworten entstanden.
    von_hand: bool,
}

/// Alles zu einem Namen: von Hand gebildete Gruppen und die übrigen Nennungen.
type Topf<'a> = (Vec<Gruppe<'a>>, Vec<Nennung<'a>>);

/// Nummer der Person, die der Verweis heute meint. Ohne Projektdatei lässt er sich nicht prüfen
/// und bleibt stehen.
pub fn gemeinte_hausperson(p: &Hausverweis, b: Option<&Besitzerbestand>) -> Option<i64> {
    match b {
        Some(b) => b.zu_verweis(p).map(|p| p.id),
        None => Some(p.id),
    }
}

pub(super) fn zusammenfassen(
    alle: &[Aufbereitet],
    regeln: &Regelwerk,
    besitzer: Option<&Besitzerbestand>,
) -> Vec<Mensch> {
    let ort = nennungen(alle);
    let gueltig = |g: &Genannt| {
        ort.get(&g.ort)
            .copied()
            .filter(|n| geschrieben(n.1) == g.geschrieben)
    };
    let getrennt = getrennte(regeln, &ort);
    let verboten = |g: &Gruppe, n: Nennung| {
        g.wer
            .iter()
            .any(|w| getrennt.contains(&(&w.1.ort, &n.1.ort)))
    };

    // Von Hand zusammengefasst; wer derselben Person der Hausgeschichte zugeordnet ist, auch.
    let mut haende: Vec<Vec<Nennung>> = Vec::new();
    let mut je_hausperson: BTreeMap<i64, Vec<Nennung>> = BTreeMap::new();
    for g in &regeln.gruppen {
        match g {
            Gruppenantwort::Zusammen { wer, .. } => {
                haende.push(wer.iter().filter_map(gueltig).collect());
            }
            Gruppenantwort::Zugeordnet { wer, person } => {
                if let Some(id) = gemeinte_hausperson(person, besitzer) {
                    let da = je_hausperson.entry(id).or_default();
                    da.extend(wer.iter().filter_map(gueltig));
                }
            }
            _ => {}
        }
    }
    haende.extend(je_hausperson.into_values());
    let mut gruppen: Vec<Gruppe> = Vec::new();
    for l in haende {
        let mut neu = Gruppe {
            wer: Vec::new(),
            von_hand: true,
        };
        for n in l {
            if neu.wer.iter().any(|w| w.1.ort == n.1.ort) {
                continue;
            }
            let alt = gruppen
                .iter()
                .position(|g| g.wer.iter().any(|w| w.1.ort == n.1.ort));
            let dazu = match alt {
                Some(i) if gruppen[i].wer.iter().any(|w| verboten(&neu, *w)) => continue,
                Some(i) => gruppen.swap_remove(i).wer,
                None if verboten(&neu, n) => continue,
                None => vec![n],
            };
            neu.wer.extend(dazu);
        }
        if !neu.wer.is_empty() {
            gruppen.push(neu);
        }
    }
    let vergeben: HashSet<&PersonOrt> = gruppen
        .iter()
        .flat_map(|g| g.wer.iter().map(|n| &n.1.ort))
        .collect();

    // Gleicher Name: alles Weitere vergleicht nur innerhalb davon.
    let mut toepfe: BTreeMap<(&str, &str), Topf> = BTreeMap::new();
    let mut fertig: Vec<Gruppe> = Vec::new();
    for g in gruppen {
        match g.wer.iter().find_map(|n| voller_name(n.1)) {
            Some(n) => toepfe.entry(n).or_default().0.push(g),
            None => fertig.push(g),
        }
    }
    for n in alle
        .iter()
        .flat_map(|e| e.personen.iter().map(move |p| (e, p)))
    {
        if let Some(name) =
            voller_name(n.1).filter(|_| kommt_in_frage(n) && !vergeben.contains(&n.1.ort))
        {
            toepfe.entry(name).or_default().1.push(n);
        }
    }
    for (_, (mut gruppen, mut wer)) in toepfe {
        // Erst, was vollständig ist, dann der Rest, jeweils nach Datum.
        wer.sort_by_key(|&(e, p)| {
            let ganz = beruf((e, p)).is_some() && haus(e).is_some() && jahr_von((e, p)).is_some();
            (!ganz, e.datum.wert.as_deref(), &p.ort)
        });
        for n in wer {
            let mut passt = Vec::new();
            let mut zweifel = false;
            for (i, g) in gruppen.iter().enumerate() {
                if verboten(g, n) {
                    continue;
                }
                let v: Vec<Vergleich> = g.wer.iter().map(|w| vergleichen(*w, n, regeln)).collect();
                let hat = |f: fn(&Vergleich) -> bool| v.iter().any(f);
                let gegen = hat(|v| matches!(v, Vergleich::Widerspruch));
                if !gegen && hat(|v| matches!(v, Vergleich::Gleich)) {
                    passt.push(i);
                } else {
                    zweifel |= gegen || hat(|v| matches!(v, Vergleich::Fehlt));
                }
            }
            match passt.as_slice() {
                [i] if !zweifel => gruppen[*i].wer.push(n),
                _ => gruppen.push(Gruppe {
                    wer: vec![n],
                    von_hand: false,
                }),
            }
        }
        fertig.append(&mut gruppen);
    }
    for g in &mut fertig {
        g.wer
            .sort_by_key(|(e, p)| (e.datum.wert.as_deref(), &p.ort));
    }
    fertig.sort_by_key(|g| {
        let (e, p) = g.wer[0];
        (e.datum.wert.as_deref(), &p.ort)
    });

    let mut menschen: Vec<Mensch> = fertig
        .iter()
        .map(|g| Mensch {
            nennungen: g.wer.iter().map(|n| n.1.ort.clone()).collect(),
            automatisch: !g.von_hand,
            suchname: None,
            hausperson: None,
            nicht: Vec::new(),
            moeglich: Vec::new(),
        })
        .collect();
    let bei: HashMap<&PersonOrt, usize> = fertig
        .iter()
        .enumerate()
        .flat_map(|(i, g)| g.wer.iter().map(move |n| (&n.1.ort, i)))
        .collect();
    for g in &regeln.gruppen {
        let (Gruppenantwort::Zusammen { wer, .. }
        | Gruppenantwort::Zugeordnet { wer, .. }
        | Gruppenantwort::NichtZugeordnet { wer, .. }) = g
        else {
            continue;
        };
        let wem: HashSet<usize> = wer
            .iter()
            .filter_map(gueltig)
            .filter_map(|n| bei.get(&n.1.ort).copied())
            .collect();
        for i in wem {
            let m = &mut menschen[i];
            match g {
                Gruppenantwort::Zusammen {
                    vorname: Some(v),
                    name: Some(n),
                    ..
                } => m.suchname = Some((v.clone(), n.clone())),
                Gruppenantwort::Zugeordnet { person, .. } => {
                    m.hausperson = gemeinte_hausperson(person, besitzer).or(m.hausperson);
                }
                Gruppenantwort::NichtZugeordnet { person, .. } => {
                    let id = gemeinte_hausperson(person, besitzer);
                    m.nicht.extend(id.filter(|id| !m.nicht.contains(id)));
                }
                _ => {}
            }
        }
    }
    menschen
}

/// Paare, die jemand für verschieden erklärt hat, in beiden Richtungen.
pub(super) fn getrennte<'a>(
    regeln: &'a Regelwerk,
    ort: &HashMap<&PersonOrt, Nennung>,
) -> HashSet<(&'a PersonOrt, &'a PersonOrt)> {
    let mut aus = HashSet::new();
    for g in &regeln.gruppen {
        let Gruppenantwort::Getrennt(listen) = g else {
            continue;
        };
        let listen: Vec<Vec<&PersonOrt>> = listen
            .iter()
            .map(|l| {
                l.iter()
                    .filter(|g| {
                        ort.get(&g.ort)
                            .is_some_and(|n| geschrieben(n.1) == g.geschrieben)
                    })
                    .map(|g| &g.ort)
                    .collect()
            })
            .collect();
        for (i, a) in listen.iter().enumerate() {
            for b in &listen[i + 1..] {
                for (x, y) in a.iter().flat_map(|x| b.iter().map(move |y| (*x, *y))) {
                    aus.extend([(x, y), (y, x)]);
                }
            }
        }
    }
    aus
}
