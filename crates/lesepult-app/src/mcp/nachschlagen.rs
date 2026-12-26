//! `namen_nachschlagen` und `name_vorschlagen`: Zu einem unsicheren Familiennamen darf die KI
//! nachsehen, wer in der Hausgeschichte in diesem Haus genannt ist, und einen Namen vorschlagen.
//!
//! * Nur wenn ein Mensch es für das Projekt eingeschaltet hat: Die Namen gehen an den Anbieter
//!   der KI.
//! * Nur zu Stellen, die schon als unsicher gespeichert sind, und nur, wo auch die Namenshilfe in
//!   „Prüfen“ gilt; nie bei Kurzschrift.
//! * Der Vorschlag steht als `ki_vorschlag` bei der Stelle. Sie bleibt unsicher, bis ein Mensch in
//!   „Prüfen“ entscheidet.

use std::collections::BTreeMap;
use std::path::PathBuf;

use lesepult_kern::aufbereiten::antworten::laden;
use lesepult_kern::aufbereiten::besitzer::aus_projektdatei;
use lesepult_kern::aufbereiten::fassung::berechnen;
use lesepult_kern::aufbereiten::namenshilfe::{Haushilfe, fuer_stelle};
use lesepult_kern::datei::mit_frist_ergebnis;
use lesepult_kern::einstellungen;
use lesepult_kern::sammeln::seite_aendern;
use lesepult_kern::seite::{Seite, SeitenStand};
use serde_json::{Value, json};

use super::aufbereiten::satz;
use super::{GEAENDERT, Inhalt, Offen, Quellen, als_text, angabe, oeffnen};
use crate::aufbereiten::vorgabe;
use crate::inspektor_unsicher::nach_namen;
use crate::speicherdienst::Uhr;

const KEINE: &str = "In dieser Zeile ist kein unsicherer Name gespeichert, zu dem die Hausgeschichte etwas kennt. Sicher Gelesenes und Kurzschrift werden nicht nachgeschlagen.";

struct Lage {
    offen: Offen,
    seite: Seite,
    stand: String,
    /// Index der Zeile.
    zi: usize,
    /// Je unsichere Stelle (Index in `unsicher`), was die Hausgeschichte kennt.
    hilfen: BTreeMap<usize, Haushilfe>,
}

fn hausdatei(q: &Quellen, o: &Offen) -> Result<PathBuf, String> {
    let e = match &q.einstellungen {
        Some(d) => einstellungen::laden(d).map_err(|e| e.to_string())?,
        None => Default::default(),
    };
    let daten = &o.projekt.daten;
    e.hausgeschichte(daten)
        .filter(|_| e.ki_darf_nachschlagen(daten))
        .cloned()
        .ok_or_else(|| {
            "Nachschlagen ist für dieses Projekt ausgeschaltet. Einschalten kann es nur ein Mensch, in Lesepult unter Einstellungen, Projekt.".into()
        })
}

fn lage(q: &Quellen, a: &Value) -> Result<Lage, String> {
    let offen = oeffnen(q, a)?;
    let datei = hausdatei(q, &offen)?;
    let rel = angabe(a, "seite")?;
    let (seite, stand) = offen.seite(a)?;
    let n = a["zeile"].as_i64().ok_or("Die Angabe „zeile“ fehlt.")?;
    let zi = seite
        .index_von_n(n)
        .ok_or_else(|| format!("Zeile {n} gibt es nicht."))?;
    let haus = mit_frist_ergebnis(offen.frist, move || aus_projektdatei(&datei))
        .map_err(|_| "Der Speicherort der Hausgeschichte antwortet nicht.".to_owned())??;
    let p = &offen.projekt;
    let ablage = laden(p, vorgabe(p), offen.frist).map_err(|e| e.to_string())?;
    let mut bestand: BTreeMap<_, _> = offen.alle().0.into_iter().collect();
    bestand.insert(rel.to_owned(), seite.clone());
    let fassung = berechnen(&bestand, &ablage, Some(&haus), None);
    let stellen = seite.zeile(zi).and_then(|z| z.get("unsicher")?.as_array());
    let hilfen = (0..stellen.map_or(0, Vec::len))
        .filter_map(|k| {
            let h = fuer_stelle(&fassung.eintraege, rel, &seite, zi, k, &haus)?;
            Some((k, h))
        })
        .collect();
    Ok(Lage {
        offen,
        seite,
        stand,
        zi,
        hilfen,
    })
}

pub fn nachschlagen(q: &Quellen, a: &Value) -> Inhalt {
    let l = lage(q, a)?;
    if l.hilfen.is_empty() {
        return Err(KEINE.into());
    }
    let mut aus = String::new();
    for (k, h) in &l.hilfen {
        let stelle = l
            .seite
            .zeile(l.zi)
            .and_then(|z| z.get("unsicher")?.get(k)?["stelle"].as_str());
        let namen: Vec<String> = nach_namen(&h.namen)
            .into_iter()
            .map(|(name, belege)| match belege.join("; ") {
                b if b.is_empty() => name,
                b => format!("{name} ({b})"),
            })
            .collect();
        aus += &format!(
            "Stelle {} „{}“, Haus {}: {}\n",
            k + 1,
            stelle.unwrap_or_default(),
            h.haus,
            namen.join(", ")
        );
    }
    aus += &format!(
        "Fassung {}\n\nBitte noch einmal das Foto ansehen. Passt ein Name zu den Buchstaben, name_vorschlagen benutzen; in die Abschrift kommt er erst, wenn ein Mensch zustimmt. Passt keiner, bleibt die Stelle, wie sie ist.\n",
        l.stand
    );
    Ok(als_text(aus))
}

pub fn vorschlagen(q: &Quellen, a: &Value) -> Inhalt {
    let grund = satz(&a["grund"], "grund", 300)?;
    let name = angabe(a, "name")?;
    let fassung = angabe(a, "fassung")?;
    let l = lage(q, a)?;
    if fassung != l.stand {
        return Err(GEAENDERT.into());
    }
    if l.seite.stand_der_seite() == SeitenStand::Geprueft {
        return Err("Die Seite ist geprüft; die KI ändert sie nicht.".into());
    }
    let k = a["stelle"]
        .as_u64()
        .and_then(|k| usize::try_from(k).ok()?.checked_sub(1))
        .ok_or("„stelle“ ist die Nummer aus namen_nachschlagen.")?;
    let h = l.hilfen.get(&k).ok_or(KEINE)?;
    if !h.namen.iter().any(|n| n.name == name) {
        return Err(format!(
            "„{name}“ ist in Haus {} nicht bekannt; nichts geschrieben.",
            h.haus
        ));
    }
    let mut ergebnis = Err(GEAENDERT.to_owned());
    let (_, neue) = seite_aendern(
        &l.offen.projekt,
        angabe(a, "seite")?,
        l.offen.frist,
        &Uhr::default().stempel(),
        &mut |s| {
            if *s != l.seite {
                return 0;
            }
            let stelle = s
                .zeile_mut(l.zi)
                .and_then(|z| z.get_mut("unsicher")?.get_mut(k)?.as_object_mut());
            let Some(u) = stelle else { return 0 };
            u.insert("ki_vorschlag".into(), json!({"name": name, "grund": grund}));
            ergebnis = Ok(());
            1
        },
    )
    .map_err(|e| format!("Nicht geschrieben: {e}"))?;
    ergebnis?;
    Ok(als_text(format!(
        "Vorgemerkt. In „Prüfen“ steht der Vorschlag bei der unsicheren Stelle; entscheiden wird ein Mensch.\nFassung {neue}\n"
    )))
}
