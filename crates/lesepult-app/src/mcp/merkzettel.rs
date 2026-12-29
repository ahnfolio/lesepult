//! `merkzettel_lesen` und `merkzettel_schreiben`: Was dem Menschen oder der KI beim Abschreiben
//! auffällt. Der Text eines Menschen bleibt immer erhalten; abhaken und löschen kann nur er.
//!
//! Kurzschrift liest nur ein Mensch: Was er zu einer Zeile mit Kurzschrift notiert, könnte ihre
//! Lesung verraten und wird nicht gezeigt.

use std::collections::BTreeMap;

use lesepult_kern::merkzettel::{
    KI, Ort, Zettel, aus_seite, laden, speichern, wortstelle, zusammen,
};
use lesepult_kern::seite::Seite;
use lesepult_kern::zeilenmodell::aus_auszeichnung;
use serde_json::Value;

use super::aufbereiten::satz;
use super::schreiben::hat_kurzschrift;
use super::{Inhalt, Offen, Quellen, als_text, oeffnen, unvollstaendig};
use crate::speicherdienst::Uhr;

pub const TEXT_HOECHSTENS: usize = 2000;
const HOECHSTENS: usize = 200;

type Dateien = BTreeMap<String, Zettel>;
/// Zettel, ihre `staende` und was sich nicht lesen ließ.
type Gelesen = (Dateien, BTreeMap<String, String>, Vec<String>);

fn dateien(o: &Offen) -> Result<Gelesen, String> {
    let g = laden(&o.projekt.daten, o.frist).map_err(|e| e.to_string())?;
    let fehler = g.fehler.iter().map(ToString::to_string).collect();
    let zettel = g.eintraege.into_iter().map(|z| (z.id.clone(), z));
    Ok((zettel.collect(), g.staende, fehler))
}

/// Darf die KI den Zettel sehen? `s` ist seine Seite, wenn sie gelesen ist.
fn sichtbar(z: &Zettel, s: Option<&Seite>) -> bool {
    if z.von_ki() {
        return true;
    }
    let zeile = || {
        let s = s?;
        s.zeile(z.ort.index(s)?)
    };
    !z.text.contains('⟨') && (!z.ort.hat_zeile() || zeile().is_some_and(|z| !hat_kurzschrift(z)))
}

fn zeile(z: &Zettel, s: Option<&Seite>) -> String {
    let mut aus = format!("[{}] ", z.id);
    aus += &match &z.ort.seite {
        None => "Ganzes Projekt".to_owned(),
        Some(rel) => format!("Seite {rel}"),
    };
    if z.ort.hat_zeile() {
        let n = s.and_then(|s| {
            let i = z.ort.index(s)?;
            Ort::zeile("", s, i).n
        });
        aus += &n.map_or(", Zeile nicht mehr da".into(), |n| format!(", Zeile {n}"));
    }
    if !sichtbar(z, s) {
        return aus + ": vorhanden, hier nicht gezeigt (Kurzschrift liest nur ein Mensch)\n";
    }
    if let Some(w) = &z.ort.wort {
        aus += &format!(", „{w}“");
    }
    let von = match (z.von_ki(), &z.vorher) {
        (true, _) => "KI",
        (false, None) => "Mensch",
        (false, Some(_)) => "Mensch, von der KI ergänzt",
    };
    let erledigt = if z.erledigt { ", erledigt" } else { "" };
    aus + &format!(" ({von}{erledigt}): {}\n", z.text.replace('\n', "\n    "))
}

/// Für `seite_lesen`: die offenen Zettel der Seite und wie viele für das ganze Projekt gelten.
pub fn zur_seite(o: &Offen, rel: &str, s: &Seite) -> String {
    let (d, _, fehler) = match dateien(o) {
        Ok(d) => d,
        Err(e) => return format!("\nMerkzettel nicht gelesen: {e}\n"),
    };
    let von_hier = aus_seite(rel, s);
    let l: Vec<&Zettel> = zusammen(&d, &von_hier)
        .into_iter()
        .filter(|z| z.offen())
        .collect();
    let mut aus = String::new();
    let hier = |z: &&&Zettel| z.ort.seite.as_deref() == Some(rel);
    if l.iter().any(|z| hier(&z)) {
        aus += "\nMerkzettel zu dieser Seite:\n";
        aus.extend(l.iter().filter(hier).map(|z| zeile(z, Some(s))));
    }
    let projekt = l.iter().filter(|z| z.ort.seite.is_none()).count();
    if projekt > 0 {
        aus += &format!(
            "\nFür das ganze Projekt gelten {projekt} Merkzettel, siehe merkzettel_lesen.\n"
        );
    }
    unvollstaendig(&mut aus, &fehler);
    aus
}

pub fn lesen(q: &Quellen, a: &Value) -> Inhalt {
    let o = oeffnen(q, a)?;
    let nur = a["seite"].as_str().filter(|s| !s.is_empty());
    let auch_erledigte = a["erledigte"].as_bool().unwrap_or(false);
    let (seiten, mut schlecht) = match nur {
        Some(rel) => (vec![(rel.to_owned(), o.seite(a)?.0)], Vec::new()),
        None => o.alle(),
    };
    let seiten: BTreeMap<String, Seite> = seiten.into_iter().collect();
    let (d, _, fehler) = dateien(&o)?;
    schlecht.extend(fehler);
    let aus_seiten: Vec<Zettel> = seiten.iter().flat_map(|(r, s)| aus_seite(r, s)).collect();
    let mut l = zusammen(&d, &aus_seiten);
    l.retain(|z| {
        let hier = nur.is_none() || z.ort.seite.is_none() || z.ort.seite.as_deref() == nur;
        hier && (auch_erledigte || !z.erledigt)
    });
    // Was für alles gilt, zuerst.
    l.sort_by_key(|z| z.ort.seite.clone());
    let mut aus = if l.is_empty() {
        "Keine offenen Merkzettel.\n".to_owned()
    } else {
        String::new()
    };
    for z in l.iter().take(HOECHSTENS) {
        aus += &zeile(z, z.ort.seite.as_ref().and_then(|r| seiten.get(r)));
    }
    if l.len() > HOECHSTENS {
        aus += &format!(
            "… und {} weitere; bitte mit „seite“ fragen.\n",
            l.len() - HOECHSTENS
        );
    }
    unvollstaendig(&mut aus, &schlecht);
    Ok(als_text(aus))
}

/// Text eines Zettels: mehrere Zeilen erlaubt, Kurzschrift nicht.
fn text(v: &Value) -> Result<&str, String> {
    let t = v.as_str().map(str::trim).filter(|t| !t.is_empty());
    let t = t.ok_or("Die Angabe „text“ fehlt.")?;
    if t.chars().count() > TEXT_HOECHSTENS {
        return Err(format!(
            "„text“ hat höchstens {TEXT_HOECHSTENS} Zeichen; nichts geschrieben."
        ));
    }
    if t.contains(['⟨', '⟩', '∿']) {
        return Err("Kurzschrift liest nur ein Mensch; nichts geschrieben.".into());
    }
    Ok(t)
}

pub fn schreiben(q: &Quellen, a: &Value) -> Inhalt {
    let text = text(&a["text"])?;
    let da = |k: &str| a.get(k).filter(|v| !v.is_null());
    let o = oeffnen(q, a)?;
    let (d, staende, _) = dateien(&o)?;
    let uhr = Uhr::default();
    let (z, s) = match da("zettel") {
        Some(id) => {
            if ["seite", "zeile", "wort"].iter().any(|k| da(k).is_some()) {
                return Err(
                    "Ein vorhandener Zettel bleibt, wo er ist: nur „zettel“ und „text“ angeben."
                        .into(),
                );
            }
            let id = id.as_str().unwrap_or_default();
            let (mut z, s) = vorhanden(&o, &d, id)?;
            if !sichtbar(&z, s.as_ref()) {
                return Err(
                    "Diesen Zettel zeigt Lesepult der KI nicht; nichts geschrieben.".into(),
                );
            }
            if z.erledigt {
                return Err("Der Zettel ist erledigt; nichts geschrieben.".into());
            }
            z.ki_schreibt(text)
                .map_err(|e| format!("{e} Nichts geschrieben."))?;
            if d.get(id) == Some(&z) {
                return Ok(als_text("Nichts geändert.\n".into()));
            }
            z.geaendert = uhr.heute();
            (z, s)
        }
        None => {
            let (ort, s) = neuer_ort(&o, a)?;
            let aus = match (&ort.seite, &s) {
                (Some(rel), Some(s)) => aus_seite(rel, s),
                _ => Vec::new(),
            };
            let gleich = |z: &&&Zettel| z.text == text && z.ort == ort;
            if let Some(z) = zusammen(&d, &aus).iter().find(gleich) {
                return Err(format!("Den Zettel gibt es schon: {}", z.id));
            }
            (Zettel::neu(text, ort, KI, &uhr.heute()), s)
        }
    };
    let erwartet = staende.get(&z.id).map(String::as_str);
    speichern(&o.projekt.daten, &z, erwartet, &uhr.stempel())
        .map_err(|e| format!("Nicht geschrieben: {e}"))?;
    Ok(als_text(format!("Gespeichert: {}", zeile(&z, s.as_ref()))))
}

/// Der Zettel `id` mit seiner Seite; auch einer, der noch in der Seite steht.
fn vorhanden(o: &Offen, d: &Dateien, id: &str) -> Result<(Zettel, Option<Seite>), String> {
    let fehlt = || format!("Kein Merkzettel „{id}“; merkzettel_lesen nennt sie.");
    if let Some(z) = d.get(id) {
        if z.geloescht {
            return Err(fehlt());
        }
        let s = match &z.ort.seite {
            Some(rel) => o.seite(&serde_json::json!({"seite": rel})).ok(),
            None => None,
        };
        return Ok((z.clone(), s.map(|(s, _)| s)));
    }
    let (seiten, _) = o.alle();
    seiten
        .into_iter()
        .find_map(|(rel, s)| {
            let z = aus_seite(&rel, &s).into_iter().find(|z| z.id == id)?;
            Some((z, Some(s)))
        })
        .ok_or_else(fehlt)
}

/// Wohin ein neuer Zettel gehört: ohne „seite“ zum ganzen Projekt.
fn neuer_ort(o: &Offen, a: &Value) -> Result<(Ort, Option<Seite>), String> {
    let da = |k: &str| a.get(k).filter(|v| !v.is_null());
    if da("seite").is_none() {
        if da("zeile").is_some() || da("wort").is_some() {
            return Err("„zeile“ und „wort“ brauchen „seite“; nichts geschrieben.".into());
        }
        return Ok((Ort::default(), None));
    }
    let rel = a["seite"].as_str().unwrap_or_default();
    let (s, _) = o.seite(a)?;
    let Some(n) = da("zeile") else {
        if da("wort").is_some() {
            return Err("„wort“ braucht „zeile“; nichts geschrieben.".into());
        }
        return Ok((Ort::seite(rel), Some(s)));
    };
    let i = n.as_i64().and_then(|n| s.index_von_n(n));
    let z = i.and_then(|i| Some((i, s.zeile(i)?)));
    let (i, z) = z.ok_or_else(|| format!("Zeile {n} gibt es nicht; nichts geschrieben."))?;
    if hat_kurzschrift(z) {
        return Err(
            "In der Zeile steht Kurzschrift; dort schreibt nur ein Mensch Merkzettel.".into(),
        );
    }
    let mut ort = Ort::zeile(rel, &s, i);
    if let Some(w) = da("wort") {
        let w = satz(w, "wort", 100)?;
        let roh = z.get("text").and_then(Value::as_str).unwrap_or_default();
        let klar = aus_auszeichnung(roh).map_or_else(|_| roh.to_owned(), |m| m.klartext());
        let r = wortstelle(&klar, w, 0)
            .ok_or_else(|| format!("„{w}“ steht nicht in Zeile {n}; nichts geschrieben."))?;
        (ort.wort, ort.ab) = (Some(w.to_owned()), Some(r.start));
    }
    Ok((ort, Some(s)))
}
