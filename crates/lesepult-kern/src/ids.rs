//! Stabile Kennungen für Zeilen (`z-…`), Einträge (`e-…`), Felder (`f-…`), Personen (`p-…`) und
//! Zeilen der Listen in einem Eintrag (`l-…`).
//!
//! Zeilen und Einträge werden sonst nur über ihre Stelle in der Liste
//! angesprochen; Zeilen nennen ihr Feld über dessen id (`feld`, `felder.rs`).
//! Die `id` bleibt beim Einfügen, Löschen und Neunummerieren anderer Zeilen
//! gleich. Regel: ids nur in einer Seite vergeben, die ohnehin
//! gespeichert wird; sonst entsteht eine Änderung ohne Grund.

use crate::seite::Seite;
use serde_json::{Map, Value};
use sha1::{Digest, Sha1};
use std::collections::HashSet;

/// Neue Kennung: Präfix (`"z-"`, `"e-"` oder `"f-"`) und 8 Hex-Zeichen (klein).
pub fn neue_id(praefix: &str) -> String {
    let u = uuid::Uuid::new_v4().simple().to_string();
    format!("{praefix}{}", &u[..8])
}

/// Erzeuger für [`ids_vergeben`] beim Öffnen der Seite `rel`. Geschrieben werden diese ids erst mit
/// dem nächsten Speichern; bis dahin ergibt dieselbe Datei bei jedem Öffnen dieselben, damit ein
/// Merkzettel seine Zeile wiederfindet.
pub fn feste_ids(rel: &str, s: &Seite) -> impl FnMut(&str) -> String + use<> {
    let mit_ids = (0..s.zeilen_anzahl()).any(|i| s.zeile(i).and_then(id_von).is_some());
    let mut h = Sha1::new();
    h.update(rel.as_bytes());
    // Hat die Seite schon ids, darf keine von einer gelöschten Zeile wiederkommen.
    if mit_ids {
        h.update(Value::Object(s.doc().clone()).to_string().as_bytes());
    }
    let mut nr = 0u64;
    move |praefix| {
        nr += 1;
        let h = h.clone().chain_update(nr.to_le_bytes()).finalize();
        let hex: String = h.iter().take(4).map(|b| format!("{b:02x}")).collect();
        format!("{praefix}{hex}")
    }
}

/// Gültige id eines Objekts: nicht leerer Text.
fn id_von(o: &Map<String, Value>) -> Option<&str> {
    o.get("id")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
}

/// Alle Objekte, die eine id tragen sollen, mit ihrem Präfix: erst die
/// Zeilen, dann die Einträge, dann die Felder, jeweils in Listenreihenfolge.
fn objekte_mit_praefix(s: &mut Seite) -> Vec<(&'static str, &mut Map<String, Value>)> {
    let mut aus = Vec::new();
    let (mut zeilen, mut eintraege, mut felder) = (None, None, None);
    for (schluessel, wert) in s.doc_mut().iter_mut() {
        match schluessel.as_str() {
            "zeilen" => zeilen = wert.as_array_mut(),
            "eintraege" => eintraege = wert.as_array_mut(),
            "felder" => felder = wert.as_array_mut(),
            _ => {}
        }
    }
    for (liste, praefix) in [(zeilen, "z-"), (eintraege, "e-"), (felder, "f-")] {
        if let Some(liste) = liste {
            aus.extend(
                liste
                    .iter_mut()
                    .filter_map(Value::as_object_mut)
                    .map(|o| (praefix, o)),
            );
        }
    }
    aus
}

/// Vergibt fehlende ids an Zeilen, Einträge, Felder, Personen und Listenzeilen und gibt ihre Zahl zurück.
///
/// - Vorhandene ids bleiben. Kommt eine id in der Seite mehrfach vor (etwa
///   durch einen Kopierfehler), behält die erste ihre id, die übrigen
///   bekommen eine neue.
/// - Die neue id steht als **erster** Schlüssel des Objekts; die übrigen
///   Schlüssel und alle Werte bleiben unverändert. Ersetzt wird nur ein
///   doppelter oder nicht-textlicher Wert (an seiner Stelle).
/// - `erzeuger` liefert zu einem Präfix einen Vorschlag (in der App
///   [`neue_id`]); ein schon vergebener Vorschlag wird verworfen.
/// - Eine Seite, die schon alle ids hat, bleibt unverändert (Rückgabe 0).
pub fn ids_vergeben(s: &mut Seite, erzeuger: &mut dyn FnMut(&str) -> String) -> usize {
    vergeben(objekte_mit_praefix(s), erzeuger) + vergeben(teile_mit_praefix(s), erzeuger)
}

/// Die Personen der Einträge und die Zeilen ihrer Listen.
fn teile_mit_praefix(s: &mut Seite) -> Vec<(&'static str, &mut Map<String, Value>)> {
    let mut aus = Vec::new();
    let eintraege = s.doc_mut().get_mut("eintraege");
    let eintraege = eintraege.and_then(Value::as_array_mut);
    for e in (eintraege.into_iter().flatten()).filter_map(Value::as_object_mut) {
        for (schluessel, wert) in e.iter_mut() {
            match (schluessel.as_str(), wert) {
                ("personen", Value::Array(l)) => {
                    aus.extend(
                        l.iter_mut()
                            .filter_map(Value::as_object_mut)
                            .map(|p| ("p-", p)),
                    );
                }
                ("listen", Value::Object(l)) => aus.extend(
                    l.values_mut()
                        .filter_map(Value::as_array_mut)
                        .flatten()
                        .filter_map(Value::as_object_mut)
                        .map(|z| ("l-", z)),
                ),
                _ => {}
            }
        }
    }
    aus
}

/// Wie [`ids_vergeben`], aber nur für die Einträge.
pub fn eintrag_ids_vergeben(s: &mut Seite, erzeuger: &mut dyn FnMut(&str) -> String) -> usize {
    let mut objekte = objekte_mit_praefix(s);
    objekte.retain(|(praefix, _)| *praefix == "e-");
    vergeben(objekte, erzeuger)
}

fn vergeben(
    mut objekte: Vec<(&'static str, &mut Map<String, Value>)>,
    erzeuger: &mut dyn FnMut(&str) -> String,
) -> usize {
    // Alle vorhandenen ids sind belegt, auch die später zu ersetzenden.
    let mut belegt: HashSet<String> = objekte
        .iter()
        .filter_map(|(_, o)| id_von(o).map(str::to_owned))
        .collect();
    let mut behalten: HashSet<String> = HashSet::new();
    let mut vergeben = 0;
    for (praefix, o) in &mut objekte {
        if let Some(id) = id_von(o)
            && behalten.insert(id.to_owned())
        {
            continue;
        }
        let neu = loop {
            let kandidat = erzeuger(praefix);
            if !kandidat.is_empty() && belegt.insert(kandidat.clone()) {
                break kandidat;
            }
        };
        behalten.insert(neu.clone());
        if o.contains_key("id") {
            o.insert("id".into(), Value::String(neu));
        } else {
            o.shift_insert(0, "id".into(), Value::String(neu));
        }
        vergeben += 1;
    }
    vergeben
}

/// Index der Zeile mit der Kennung `id`.
pub fn zeile_nach_id(s: &Seite, id: &str) -> Option<usize> {
    (0..s.zeilen_anzahl()).find(|&i| s.zeile(i).and_then(id_von) == Some(id))
}
