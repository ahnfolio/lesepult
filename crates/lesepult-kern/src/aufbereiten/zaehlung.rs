//! Zu welcher Zählung der Häuser eine Nummer gehört.

use super::besitzer::Besitzerbestand;
use super::gemeint::{Gemeint, Grund, Sicherheit};
use super::geschrieben::{GeschriebenerEintrag, NummerArt};
use super::hausnummer::zahl;
use super::regelwerk::Regelwerk;
use std::collections::BTreeMap;

/// So viele Nummern müssen mindestens verglichen sein.
const MINDESTENS: usize = 10;

pub(super) fn jahr(datum: Option<&str>) -> Option<i32> {
    datum?.get(..4)?.parse().ok()
}

/// Einträge, für die gemeinsam entschieden wird: Ordner, Jahrzehnt und Schreibmittel.
pub fn gruppe(e: &GeschriebenerEintrag) -> String {
    let ordner = e.ort.rel.rsplit_once('/').map_or("", |(o, _)| o);
    let zehnt =
        jahr(Some(&e.datum.text)).map_or_else(|| "ohne Jahr".into(), |j| (j / 10 * 10).to_string());
    let art = match e.nummer_art {
        NummerArt::Bleistift => "bleistift",
        NummerArt::Eingekreist => "eingekreist",
        NummerArt::Tinte | NummerArt::Unbekannt => "tinte",
    };
    format!("{ordner}/{zehnt}/{art}")
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Zaehlungsurteil {
    pub vorschlag: Option<String>,
    /// Zählung → Nummern, bei denen ein Familienname passt.
    pub treffer: Vec<(String, usize)>,
    /// Nummern, die sich vergleichen ließen.
    pub geprueft: usize,
}

/// Ist die Nummer in allen Zählungen dasselbe Haus?
fn ueberall_gleich(nummer: &str, regeln: &Regelwerk) -> bool {
    let hoechste = nummer.split('/').filter_map(zahl).max();
    regeln
        .gleich_bis
        .zip(hoechste)
        .is_some_and(|(bis, n)| n <= bis)
}

/// Vergleicht (Hausnummer, Familienname) der Bewohner mit den Besitzern. Vorgeschlagen wird eine
/// Zählung nur, wenn genug Nummern verglichen sind und sie doppelt so oft passt wie jede andere.
pub fn urteil(
    paare: &[(String, String)],
    b: Option<&Besitzerbestand>,
    regeln: &Regelwerk,
) -> Zaehlungsurteil {
    let Some(b) = b else {
        return Zaehlungsurteil::default();
    };
    let mut haeuser: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (nummer, name) in paare {
        if !ueberall_gleich(nummer, regeln) {
            haeuser.entry(nummer).or_default().push(name);
        }
    }
    haeuser.retain(|nr, _| {
        regeln
            .zaehlungen
            .iter()
            .any(|z| !b.namen(&z.name, nr).is_empty())
    });
    let mut treffer: Vec<(String, usize)> = regeln
        .zaehlungen
        .iter()
        .map(|z| {
            let zahl = haeuser
                .iter()
                .filter(|(nr, namen)| namen.iter().any(|n| b.passt(&z.name, nr, n)))
                .count();
            (z.name.clone(), zahl)
        })
        .collect();
    treffer.sort_by_key(|t| std::cmp::Reverse(t.1));
    let erste = treffer.first().map_or(0, |t| t.1);
    let zweite = treffer.get(1).map_or(0, |t| t.1);
    let deutlich = haeuser.len() >= MINDESTENS && erste > 0 && erste >= 2 * zweite;
    Zaehlungsurteil {
        vorschlag: deutlich.then(|| treffer[0].0.clone()),
        geprueft: haeuser.len(),
        treffer,
    }
}

pub fn zaehlung(
    e: &GeschriebenerEintrag,
    haus: &Gemeint,
    urteil: Option<&Zaehlungsurteil>,
    regeln: &Regelwerk,
) -> Gemeint {
    let Some(nummer) = haus.wert.as_deref() else {
        return Gemeint::klar("", Grund::WieGeschrieben);
    };
    let erste = regeln.zaehlungen.first().map_or("", |z| z.name.as_str());
    if regeln.zaehlungen.len() <= 1 {
        return Gemeint::klar(erste, Grund::WieGeschrieben);
    }
    if ueberall_gleich(nummer, regeln) {
        let j = jahr(Some(&e.datum.text));
        let passt = regeln.zaehlungen.iter().find(|z| {
            j.is_some_and(|j| z.von.is_none_or(|v| v <= j) && z.bis.is_none_or(|b| j <= b))
        });
        return Gemeint::klar(
            passt.map_or(erste, |z| z.name.as_str()),
            Grund::WieGeschrieben,
        );
    }
    let vermutet = |g| Gemeint {
        vermutet: true,
        ..g
    };
    if let Some(z) = regeln.zaehlung_je_gruppe.get(&gruppe(e)) {
        return vermutet(Gemeint::klar(z, Grund::Nutzer));
    }
    match urteil.and_then(|u| Some((u, u.vorschlag.as_deref()?))) {
        Some((u, z)) => vermutet(Gemeint {
            sicherheit: Sicherheit::Fragen,
            ..Gemeint::klar(
                z,
                Grund::Vermutung {
                    text: format!(
                        "Namen passen bei {} von {} Häusern",
                        u.treffer[0].1, u.geprueft
                    ),
                    orte: Vec::new(),
                },
            )
        }),
        None => Gemeint::fragen("", Grund::Offen("Zählung offen".into())),
    }
}
