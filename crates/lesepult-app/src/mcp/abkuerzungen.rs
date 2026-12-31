//! `abkuerzungen_lesen` und `abkuerzungen_festlegen`: was die Abkürzungen der Abschriften heißen,
//! einmal für das ganze Projekt. Die Abschrift behält „Joh.“. Was ein Mensch festgelegt oder
//! abgelehnt hat, bleibt.

use std::collections::{BTreeMap, HashSet};

use lesepult_kern::aufbereiten::abkuerzungen::Festgelegt;
use lesepult_kern::aufbereiten::antworten::{Ablage, laden};
use lesepult_kern::aufbereiten::fassung::berechnen;
use lesepult_kern::aufbereiten::regelwerk::KurzArt;
use lesepult_kern::aufbereiten::vorschlaege::{KiKurz, kurz_vormerken};
use serde_json::Value;

use super::aufbereiten::{GRUND_HOECHSTENS, WERT_HOECHSTENS, satz};
use super::{Inhalt, Offen, Quellen, als_text, angabe, oeffnen, unvollstaendig};
use crate::aufbereiten::abkuerzungen::{KurzZeile, zeilen};
use crate::aufbereiten::vorgabe;
use crate::speicherdienst::Uhr;

/// Höchstens so viele Abkürzungen nennt eine Antwort.
pub const HOECHSTENS: usize = 200;
const BEISPIELE: usize = 3;

struct Lage {
    offen: Offen,
    ablage: Ablage,
    zeilen: Vec<KurzZeile>,
    schlecht: Vec<String>,
}

fn lage(q: &Quellen, a: &Value) -> Result<Lage, String> {
    let offen = oeffnen(q, a)?;
    let (seiten, mut schlecht) = offen.alle();
    let bestand: BTreeMap<_, _> = seiten.into_iter().collect();
    let p = &offen.projekt;
    let ablage = laden(p, vorgabe(p), offen.frist).map_err(|e| e.to_string())?;
    schlecht.extend(ablage.fehler.iter().map(ToString::to_string));
    let zeilen = zeilen(&berechnen(&bestand, &ablage, None, None), &ablage);
    Ok(Lage {
        offen,
        ablage,
        zeilen,
        schlecht,
    })
}

/// Ist noch nicht festgelegt, was sie heißt? Was die KI gesagt hat, zählt hier nicht.
fn unklar(z: &KurzZeile) -> bool {
    z.festgelegt == Festgelegt::Offen
}

fn abgelehnt<'a>(l: &'a Ablage, kurz: &str) -> &'a [String] {
    let nein = l.regeln.abkuerzungen_ki_nein.get(kurz);
    nein.map_or(&[], Vec::as_slice)
}

fn text(z: &KurzZeile, ablage: &Ablage) -> String {
    let wo = match z.art {
        KurzArt::Vorname => " (als Vorname)",
        KurzArt::Beruf => " (als Beruf)",
        KurzArt::Gebaeude => " (als Gebäude)",
        KurzArt::Text => "",
    };
    let mal = match z.anzahl() {
        1 => "1 Stelle".to_owned(),
        n => format!("{n} Stellen"),
    };
    let mut aus = format!("\n{}{wo}, {mal}", z.kurz);
    aus += &match (z.festgelegt, z.bedeutung()) {
        _ if z.keine_abkuerzung() => ": keine Abkürzung\n".into(),
        (Festgelegt::Mitgeliefert, Some(b)) => format!(": {b} (übliche Bedeutung)\n"),
        (_, Some(b)) => format!(": {b} (von einem Menschen festgelegt)\n"),
        _ if unklar(z) => ": offen\n".into(),
        _ => ": je Stelle verschieden\n".into(),
    };
    if unklar(z) {
        if !z.moeglich.is_empty() {
            aus += &format!("  möglich: {}\n", z.moeglich.join(", "));
        }
        if let Some(k) = ablage.regeln.von_ki(&z.kurz) {
            aus += &if k.sicher {
                format!("  von der KI: „{}“, gilt, noch nicht geprüft\n", k.wert)
            } else {
                format!(
                    "  von der KI: „{}“, unsicher, zählt erst nach der Prüfung\n",
                    k.wert
                )
            };
        }
        for w in abgelehnt(ablage, &z.kurz) {
            aus += &format!("  von einem Menschen abgelehnt: „{w}“\n");
        }
    }
    let eintraege = z.stellen.iter().map(|s| {
        let n = s.stelle.zeilen.first().copied().unwrap_or_default();
        (&s.stelle.eintrag.rel, n, &s.stelle.geschrieben)
    });
    let abschrift = z.zeilen.iter().map(|s| (&s.rel, s.zeile, &s.text));
    for (rel, n, was) in eintraege.chain(abschrift).take(BEISPIELE) {
        aus += &format!("  {rel}, Zeile {n}: {was}\n");
    }
    aus
}

pub fn lesen(q: &Quellen, a: &Value) -> Inhalt {
    let grenze = a["hoechstens"]
        .as_u64()
        .map_or(50, |n| n.clamp(1, HOECHSTENS as u64) as usize);
    let l = lage(q, a)?;
    let alle = a["alle"].as_bool().unwrap_or(false);
    let gezeigt: Vec<_> = l.zeilen.iter().filter(|z| alle || unklar(z)).collect();
    let was = if alle { "" } else { "offene " };
    let mut aus = match gezeigt.len() {
        0 => format!("Keine {was}Abkürzung.\n"),
        n if n > grenze => format!("Die häufigsten {grenze} von {n} Abkürzungen:\n"),
        1 => format!("1 {was}Abkürzung:\n"),
        n => format!("{n} {was}Abkürzungen:\n"),
    };
    for z in gezeigt.into_iter().take(grenze) {
        aus += &text(z, &l.ablage);
    }
    unvollstaendig(&mut aus, &l.schlecht);
    Ok(als_text(aus))
}

pub fn festlegen(q: &Quellen, a: &Value) -> Inhalt {
    let liste = a["abkuerzungen"]
        .as_array()
        .filter(|l| !l.is_empty())
        .ok_or("Die Angabe „abkuerzungen“ fehlt.")?;
    let l = lage(q, a)?;
    let mut neu: Vec<KiKurz> = Vec::new();
    let mut schon = HashSet::new();
    for v in liste {
        let kurz = angabe(v, "kurz")?;
        let fehler = |e: String| format!("{kurz}: {e} Nichts geschrieben.");
        let mut hier = l.zeilen.iter().filter(|z| z.kurz == kurz).peekable();
        if hier.peek().is_none() {
            return Err(fehler(
                "Diese Abkürzung steht in keiner Abschrift. Die vorhandenen nennt abkuerzungen_lesen."
                    .into(),
            ));
        }
        if !hier.any(unklar) {
            return Err(fehler("Was sie heißt, steht schon fest.".into()));
        }
        if !schon.insert(kurz) {
            return Err(fehler("Sie steht doppelt da.".into()));
        }
        let wert = satz(&v["wert"], "wert", WERT_HOECHSTENS).map_err(fehler)?;
        if wert.contains(['[', ']', '{', '}']) {
            return Err(fehler("Der Wert ist das reine Wort, ohne Klammern.".into()));
        }
        if wert == kurz {
            return Err(fehler(
                "Dass etwas keine Abkürzung ist, legt ein Mensch fest.".into(),
            ));
        }
        let grund = satz(&v["grund"], "grund", GRUND_HOECHSTENS).map_err(fehler)?;
        if abgelehnt(&l.ablage, kurz).iter().any(|w| w == wert) {
            return Err(fehler(format!("„{wert}“ hat ein Mensch schon abgelehnt.")));
        }
        neu.push(KiKurz {
            kurz: kurz.to_owned(),
            wert: wert.to_owned(),
            grund: grund.to_owned(),
            sicher: v["unsicher"] != true,
            programm: q.programm.get().cloned(),
            rest: Default::default(),
        });
    }
    let o = &l.offen;
    kurz_vormerken(&o.projekt, &neu, o.frist, &Uhr::default().stempel())
        .map_err(|e| format!("{e}. Nichts geschrieben."))?;
    let unsicher = neu.iter().filter(|k| !k.sicher).count();
    Ok(als_text(format!(
        "Festgelegt: {}, davon unsicher: {unsicher}. Sicheres gilt gleich im ganzen Projekt und trägt „KI, ungeprüft“; Unsicheres zählt erst, wenn ein Mensch es geprüft hat. Die Abschrift bleibt, wie sie ist.\n",
        neu.len()
    )))
}
