//! `aufbereiten_fragen` und `aufbereiten_vorschlagen`: Die KI sieht, was in „Eintragen“ unter
//! „Fehlende Angaben“ offen ist, und schlägt etwas vor. Beantwortet wird nur in der App. Kurzschrift kommt nicht vor, und
//! nichts hier stammt aus der Hausgeschichte.

use std::collections::{BTreeMap, HashSet};

use lesepult_kern::aufbereiten::antworten::{Ablage, GemeintFeld, laden};
use lesepult_kern::aufbereiten::fassung::berechnen;
use lesepult_kern::aufbereiten::hausnummer::normalisieren;
use lesepult_kern::aufbereiten::vorschlaege::{Vorschlag, vormerken};
use lesepult_kern::aufbereiten::{EintragOrt, KEINE_PERSON};
use lesepult_kern::sammeln::eintrag_ids_sichern;
use lesepult_kern::seite::Seite;
use serde_json::Value;

use super::{Inhalt, Offen, Quellen, als_text, angabe, oeffnen, unvollstaendig};
use crate::aufbereiten::aenderung::{abdruck, vorlaeufig};
use crate::aufbereiten::fragen::{
    Punkt, PunktArt, Stelle, Tabelle, Wahl, Zeile, datum_lesen, ki_feld, tabelle,
};
use crate::aufbereiten::vorgabe;
use crate::speicherdienst::Uhr;

/// Höchstens so viele Fragen nennt eine Antwort.
pub const FRAGEN_HOECHSTENS: usize = 200;
pub(super) const WERT_HOECHSTENS: usize = 80;
pub(super) const GRUND_HOECHSTENS: usize = 300;

struct Lage {
    offen: Offen,
    bestand: BTreeMap<String, Seite>,
    ablage: Ablage,
    tabelle: Tabelle,
    schlecht: Vec<String>,
}

fn lage(q: &Quellen, a: &Value) -> Result<Lage, String> {
    let offen = oeffnen(q, a)?;
    let (seiten, mut schlecht) = offen.alle();
    let bestand: BTreeMap<_, _> = seiten.into_iter().collect();
    let p = &offen.projekt;
    let ablage = laden(p, vorgabe(p), offen.frist).map_err(|e| e.to_string())?;
    schlecht.extend(ablage.fehler.iter().map(ToString::to_string));
    let tabelle = tabelle(berechnen(&bestand, &ablage, None, None), &ablage, &[]);
    Ok(Lage {
        offen,
        bestand,
        ablage,
        tabelle,
        schlecht,
    })
}

/// Eine Frage an einer Stelle, zu der die KI etwas vorschlagen kann.
struct Platz<'a> {
    zeile: &'a Zeile,
    /// Die Frage der Regeln.
    punkt: &'a Punkt,
    stelle: &'a Stelle,
    feld: GemeintFeld,
    /// Was die KI hier schon eingetragen hat, und ob es gilt.
    vorgeschlagen: Option<(&'a str, bool)>,
}

fn feldname(f: GemeintFeld) -> String {
    serde_json::to_value(f)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

impl Platz<'_> {
    /// Damit nennt die KI die Stelle: „V/SAM_9002.json#e-1#0:vorname“.
    fn name(&self) -> String {
        let o = &self.stelle.eintrag;
        let person = self.stelle.person.as_ref();
        let person = person.map_or(String::new(), |p| format!("#{}", p.platz));
        format!("{}#{}{person}:{}", o.rel, o.id, feldname(self.feld))
    }

    fn person(&self) -> Option<(usize, String)> {
        let p = self.stelle.person.as_ref()?;
        Some((p.platz, p.rolle.clone()))
    }
}

/// Alle offenen Stellen, zu denen die KI etwas vorschlagen kann.
fn plaetze(t: &Tabelle) -> Vec<Platz<'_>> {
    let mut aus = Vec::new();
    for z in &t.zeilen {
        for p in z.punkte.iter().filter(|p| p.offen || p.ki.is_some()) {
            let punkt = p.ki.as_ref().map_or(p, |k| &k.sonst);
            let Some(feld) = ki_feld(&punkt.art) else {
                continue;
            };
            let stellen = t.stellen.get(&p.schluessel).into_iter().flatten();
            for stelle in stellen.filter(|s| s.eintrag == z.ort) {
                // Hat diese Stelle ihren eigenen Vorschlag, steht sie schon dort.
                let eigener = z.punkte.iter().any(|x| {
                    x.ki.as_ref().is_some_and(|k| {
                        k.vorschlag.feld == feld
                            && k.vorschlag.person.as_ref().map(|p| p.0)
                                == stelle.person.as_ref().map(|p| p.platz)
                    })
                });
                if p.ki.is_none() && eigener {
                    continue;
                }
                aus.push(Platz {
                    zeile: z,
                    punkt,
                    stelle,
                    feld,
                    vorgeschlagen: p.ki.as_ref().map(|k| (k.vorschlag.wert.as_str(), k.gilt)),
                });
            }
        }
    }
    aus
}

/// Wie viele offene Fragen Kurzschrift, Unlesbares und die Zählung der Häuser betreffen.
fn nur_fuer_menschen(t: &Tabelle, dabei: &dyn Fn(&str) -> bool) -> (usize, usize, usize) {
    let (mut kurz, mut unlesbar) = (0, 0);
    let mut zaehlungen = HashSet::new();
    let zeilen = t.zeilen.iter().filter(|z| dabei(&z.ort.rel));
    for p in zeilen.flat_map(|z| &z.punkte).filter(|p| p.offen) {
        match p.art {
            PunktArt::Lesung => kurz += 1,
            PunktArt::Unlesbar => unlesbar += 1,
            PunktArt::Zaehlung { .. } => drop(zaehlungen.insert(&p.schluessel)),
            _ => {}
        }
    }
    (kurz, unlesbar, zaehlungen.len())
}

pub fn fragen(q: &Quellen, a: &Value) -> Inhalt {
    let grenze = a["hoechstens"]
        .as_u64()
        .map_or(50, |n| n.clamp(1, FRAGEN_HOECHSTENS as u64) as usize);
    let l = lage(q, a)?;
    if let Some(s) = a["seite"].as_str().filter(|s| !l.bestand.contains_key(*s)) {
        return Err(format!("Keine lesbare Seite „{s}“ in diesem Projekt."));
    }
    let dabei = |rel: &str| {
        a["seite"].as_str().is_none_or(|s| s == rel)
            && a["band"]
                .as_str()
                .is_none_or(|b| rel.rsplit_once('/').map_or("", |(o, _)| o) == b)
    };
    let mut alle = plaetze(&l.tabelle);
    alle.retain(|p| dabei(&p.zeile.ort.rel));
    let mut aus = match alle.len() {
        0 => "Keine offene Frage, zu der du etwas vorschlagen kannst.\n".into(),
        n if n > grenze => format!("Die ersten {grenze} von {n} Fragen, es gibt mehr:\n"),
        1 => "1 offene Frage:\n".into(),
        n => format!("{n} offene Fragen:\n"),
    };
    for p in alle.iter().take(grenze) {
        aus += &frage_text(p, &l.ablage);
    }
    let (kurz, unlesbar, zaehlung) = nur_fuer_menschen(&l.tabelle, &dabei);
    match kurz {
        0 => {}
        1 => aus += "\n1 Frage zu Kurzschrift, die liest nur ein Mensch.\n",
        n => aus += &format!("\n{n} Fragen zu Kurzschrift, die liest nur ein Mensch.\n"),
    }
    match unlesbar {
        0 => {}
        1 => aus += "\nAn 1 Eintrag ist etwas nicht lesbar, das klärt ein Mensch in „Prüfen“.\n",
        n => {
            aus += &format!(
                "\nAn {n} Einträgen ist etwas nicht lesbar, das klärt ein Mensch in „Prüfen“.\n"
            );
        }
    }
    if zaehlung > 0 {
        aus += "\nDie Zählung der Häuser klärt ein Mensch in der App.\n";
    }
    unvollstaendig(&mut aus, &l.schlecht);
    Ok(als_text(aus))
}

fn frage_text(p: &Platz, ablage: &Ablage) -> String {
    let s = p.stelle;
    let zeilen: Vec<String> = s.zeilen.iter().map(i64::to_string).collect();
    let wort = if zeilen.len() == 1 { "Zeile" } else { "Zeilen" };
    let rolle = s
        .person
        .as_ref()
        .filter(|p| p.platz < KEINE_PERSON)
        .map_or(String::new(), |p| format!(" ({})", p.rolle));
    let mut aus = format!(
        "\n{}\n  {}, {wort} {}: {}\n  geschrieben: „{}“{rolle}\n  Frage: {}\n",
        p.name(),
        s.titel,
        zeilen.join(", "),
        p.zeile.geschrieben.join("; "),
        s.geschrieben,
        p.punkt.text,
    );
    let moeglich: Vec<&str> = p
        .punkt
        .knoepfe
        .iter()
        .filter_map(|k| match &k.wahl {
            Wahl::Wert(w) | Wahl::Haus { haus: w, .. } => Some(w.as_str()),
            _ => None,
        })
        .collect();
    if !moeglich.is_empty() {
        aus += &format!("  nach den Regeln möglich: {}\n", moeglich.join(", "));
    }
    if let Some((w, gilt)) = p.vorgeschlagen {
        aus += &if gilt {
            format!("  von der KI eingetragen: „{w}“, gilt, noch nicht geprüft\n")
        } else {
            format!("  schon vorgeschlagen: „{w}“, unsicher, zählt erst nach der Prüfung\n")
        };
    }
    for w in abgelehnt(p, ablage) {
        aus += &format!("  von einem Menschen abgelehnt: „{w}“\n");
    }
    aus
}

fn abgelehnt<'a>(p: &Platz, ablage: &'a Ablage) -> Vec<&'a str> {
    let (ort, person) = (&p.stelle.eintrag, p.person());
    ablage
        .seiten
        .get(&ort.rel)
        .into_iter()
        .flat_map(|s| &s.vorschlaege_abgelehnt)
        .filter(|v| v.eintrag == ort.id && v.person == person && v.feld == p.feld)
        .map(|v| v.wert.as_str())
        .collect()
}

/// Ein Satz ohne Auszeichnung: Unsicheres und Kurzschrift gehören nicht in einen Vorschlag.
pub(super) fn satz<'a>(v: &'a Value, name: &str, hoechstens: usize) -> Result<&'a str, String> {
    let t = v.as_str().unwrap_or_default().trim();
    if t.is_empty() {
        Err(format!("„{name}“ braucht einen Text."))
    } else if t.chars().count() > hoechstens {
        Err(format!("„{name}“ ist länger als {hoechstens} Zeichen."))
    } else if t.contains(char::is_control) {
        Err(format!("„{name}“ muss eine einzige Zeile sein."))
    } else if t.contains(['⟨', '⟩', '∿']) {
        Err("Kurzschrift liest nur ein Mensch.".into())
    } else {
        Ok(t)
    }
}

fn wert(feld: GemeintFeld, w: &str) -> Result<String, String> {
    match feld {
        GemeintFeld::Hausnummer => normalisieren(w).ok_or(format!("„{w}“ ist keine Hausnummer.")),
        GemeintFeld::Datum => datum_lesen(w).ok_or(format!(
            "„{w}“ ist kein Datum; richtig wäre „1809-05-30“ oder „1809“."
        )),
        GemeintFeld::Wohnt if !["ja", "nein"].contains(&w) => {
            Err("Hier geht nur „ja“ oder „nein“.".into())
        }
        _ if w.contains(['[', ']', '{', '}']) => {
            Err("Der Wert ist der reine Name, ohne Klammern.".into())
        }
        _ => Ok(w.to_owned()),
    }
}

pub fn vorschlagen(q: &Quellen, a: &Value) -> Inhalt {
    let liste = a["vorschlaege"]
        .as_array()
        .filter(|l| !l.is_empty())
        .ok_or("Die Angabe „vorschlaege“ fehlt.")?;
    let l = lage(q, a)?;
    let alle = plaetze(&l.tabelle);
    let mut neu: Vec<(EintragOrt, Vorschlag)> = Vec::new();
    let mut schon = HashSet::new();
    for v in liste {
        let name = angabe(v, "stelle")?;
        let fehler = |e: String| format!("{name}: {e} Nichts geschrieben.");
        let p = alle.iter().find(|p| p.name() == name).ok_or_else(|| {
            fehler("Dort ist nichts offen, wozu du etwas vorschlagen kannst. Die Stellen nennt aufbereiten_fragen.".into())
        })?;
        if !schon.insert(name) {
            return Err(fehler("Die Stelle steht doppelt da.".into()));
        }
        if v["geschrieben"].as_str() != Some(&p.stelle.geschrieben) {
            return Err(fehler(format!(
                "„geschrieben“ passt nicht, dort steht „{}“.",
                p.stelle.geschrieben
            )));
        }
        let w = satz(&v["wert"], "wert", WERT_HOECHSTENS)
            .and_then(|w| wert(p.feld, w))
            .map_err(fehler)?;
        let grund = satz(&v["grund"], "grund", GRUND_HOECHSTENS).map_err(fehler)?;
        if abgelehnt(p, &l.ablage).contains(&w.as_str()) {
            return Err(fehler(format!("„{w}“ hat ein Mensch schon abgelehnt.")));
        }
        let ort = p.stelle.eintrag.clone();
        neu.push((
            ort.clone(),
            Vorschlag {
                eintrag: ort.id,
                person: p.person(),
                feld: p.feld,
                wert: w,
                grund: grund.to_owned(),
                geschrieben: p.stelle.geschrieben.clone(),
                sicher: v["unsicher"] != true,
                programm: q.programm.get().cloned(),
                rest: Default::default(),
            },
        ));
    }
    let zeit = Uhr::default().stempel();
    let mut je_seite: BTreeMap<String, Vec<Vorschlag>> = BTreeMap::new();
    for (ort, v) in neu {
        je_seite.entry(ort.rel).or_default().push(v);
    }
    // Erst alle ids, dann die Vorschläge: Scheitert eine Seite, steht noch nirgends etwas.
    for (rel, liste) in &mut je_seite {
        ids_einsetzen(&l, rel, liste, &zeit)?;
    }
    let zahl: usize = je_seite.values().map(Vec::len).sum();
    let unsicher = je_seite.values().flatten().filter(|v| !v.sicher).count();
    let mut fertig = Vec::new();
    for (rel, liste) in je_seite {
        vormerken(&l.offen.projekt, &rel, liste, l.offen.frist, &zeit).map_err(|e| {
            let schon = if fertig.is_empty() {
                "Nichts geschrieben".to_owned()
            } else {
                format!("Nur geschrieben: {}", fertig.join(", "))
            };
            format!("„{rel}“: {e}. {schon}.")
        })?;
        fertig.push(rel);
    }
    Ok(als_text(format!(
        "Eingetragen: {zahl}, davon unsicher: {unsicher}. Sicheres gilt gleich und trägt „KI, ungeprüft“; Unsicheres zählt erst, wenn ein Mensch es geprüft hat.\n"
    )))
}

/// Gibt Einträgen ohne id eine und setzt sie in die Vorschläge ein.
fn ids_einsetzen(l: &Lage, rel: &str, liste: &mut [Vorschlag], zeit: &str) -> Result<(), String> {
    if !liste.iter().any(|v| vorlaeufig(&v.eintrag).is_some()) {
        return Ok(());
    }
    let nicht = |e: String| format!("„{rel}“: {e}. Nichts geschrieben.");
    let o = &l.offen;
    eintrag_ids_sichern(&o.projekt, rel, o.frist, zeit).map_err(|e| nicht(e.to_string()))?;
    let (seite, _) = lesepult_kern::datei::seite_lesen(&o.projekt.daten.join(rel), o.frist)
        .map_err(|e| nicht(e.to_string()))?;
    let vorher = l.bestand.get(rel);
    for v in liste {
        let Some(i) = vorlaeufig(&v.eintrag) else {
            continue;
        };
        // Steht dort inzwischen ein anderer Eintrag, gehört der Vorschlag nicht zu ihm.
        let gleich = vorher.is_some_and(|s| abdruck(s, i) == abdruck(&seite, i));
        let id = seite
            .eintraege()
            .into_iter()
            .find(|e| e.index == i)
            .and_then(|e| e.id)
            .filter(|_| gleich);
        v.eintrag = id.ok_or_else(|| nicht("Die Seite wurde inzwischen geändert".into()))?;
    }
    Ok(())
}
