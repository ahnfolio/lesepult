//! Abkürzungen aus der Abschrift, auch ohne Einträge, und was die KI dazu sagt. Erfundene Daten.

mod aufbereiten_hilfe;

use aufbereiten_hilfe::*;
use lesepult_kern::aufbereiten::abkuerzungen::{Abkuerzung, Festgelegt, zeilen_mit};
use lesepult_kern::aufbereiten::antworten::Ablage;
use lesepult_kern::aufbereiten::fassung::{Fassung, berechnen};
use lesepult_kern::aufbereiten::regelwerk::{KurzArt, Regelwerk};
use lesepult_kern::aufbereiten::vorschlaege::KiKurz;
use lesepult_kern::seite::Seite;
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn seite(zeilen: &[&str], eintraege: Value) -> BTreeMap<String, Seite> {
    let zeilen: Vec<Value> = (zeilen.iter().enumerate())
        .map(|(i, t)| json!({"n": i + 1, "text": t}))
        .collect();
    let doc = json!({"zeilen": zeilen, "eintraege": eintraege});
    let s = Seite::aus_bytes(doc.to_string().as_bytes()).unwrap();
    BTreeMap::from([(SEITE.to_owned(), s)])
}

fn rechnen(b: &BTreeMap<String, Seite>, a: &Ablage) -> Fassung {
    berechnen(b, a, None, None)
}

fn kurz<'a>(f: &'a Fassung, k: &str) -> Option<&'a Abkuerzung> {
    f.abkuerzungen.iter().find(|a| a.kurz == k)
}

#[test]
fn stehen_auch_ohne_eintraege_da() {
    let b = seite(
        &[
            "Joh. Muster, Häck. in Haselbronn.",
            "\tHäck. zu Haselbronn\tden 3. Mai",
            "Er kam nach Haus. Dann gieng er ins Haus",
            "[?Xyl. Anders], Kfm. aus Musterstadt",
        ],
        json!([]),
    );
    let f = rechnen(&b, &ablage());
    let da: Vec<_> = (f.abkuerzungen.iter())
        .map(|a| (a.kurz.as_str(), a.art, a.festgelegt, a.zeilen.len()))
        .collect();
    assert_eq!(
        da,
        [
            ("Joh.", KurzArt::Vorname, Festgelegt::Offen, 1),
            ("Häck.", KurzArt::Text, Festgelegt::Offen, 2),
            ("Kfm.", KurzArt::Text, Festgelegt::Offen, 1),
        ],
        "keine Satzenden, nichts Unsicheres"
    );
    assert_eq!(
        kurz(&f, "Häck.").unwrap().zeilen[1].text,
        "Häck. zu Haselbronn"
    );
    assert_eq!(f.fragen, [], "gefragt wird nur nach Einträgen");
    assert_eq!(zeilen_mit(&b, "Haus.").len(), 1);
}

#[test]
fn kurzschrift_bleibt_verdeckt() {
    let b = seite(&["⟨Gehm.⟩ und mehr"], json!([]));
    assert_eq!(rechnen(&b, &ablage()).abkuerzungen, []);
}

#[test]
fn vorher_festgelegt_gilt_in_spaeteren_eintraegen() {
    let mut a = ablage();
    a.regeln
        .abkuerzungen_text
        .insert("Hsgg.".into(), vec!["Hans Georg".into()]);
    a.regeln
        .abkuerzungen_text
        .insert("Joh.".into(), vec!["Johann".into()]);
    let mut e = taufe("1808", "1", "Joh. Hsgg.", "Muster", "");
    e["zeilen"] = json!([1]);
    let b = seite(&["Joh. Hsgg. Muster", "Joh. Anders"], json!([e]));
    let f = rechnen(&b, &a);
    let p = &f.eintraege[0].personen[0];
    assert_eq!(p.vorname.wert.as_deref(), Some("Johann Hans Georg"));
    assert_eq!(p.geschrieben.vorname.text, "Joh. Hsgg.");
    // Die Zeile des Eintrags zählt nicht doppelt.
    let j = kurz(&f, "Joh.").unwrap();
    assert_eq!(
        (j.art, j.stellen.len(), j.zeilen.len()),
        (KurzArt::Text, 1, 1)
    );
    assert_eq!(f.fragen, []);
    // Nur für Vornamen festgelegt geht vor.
    a.regeln
        .abkuerzungen
        .insert("Joh.".into(), vec!["Johannes".into()]);
    let f = rechnen(&b, &a);
    let p = &f.eintraege[0].personen[0];
    assert_eq!(p.vorname.wert.as_deref(), Some("Johannes Hans Georg"));
}

#[test]
fn ki_gilt_bis_ein_mensch_etwas_anderes_sagt() {
    let ki = |sicher| KiKurz {
        kurz: "Joh.".into(),
        wert: "Johann".into(),
        grund: "Seite 1 schreibt ihn aus".into(),
        sicher,
        programm: None,
        rest: Default::default(),
    };
    let b = seite(
        &["Joh. Muster"],
        json!([taufe("1808", "1", "Joh.", "Muster", "")]),
    );
    let mut a = ablage();
    let vorname = |a: &Ablage| {
        let f = rechnen(&b, a);
        let v = f.eintraege[0].personen[0].vorname.clone();
        (v.wert.unwrap(), v.grund.von_ki(), f.fragen.len())
    };
    a.regeln.ki.insert("Joh.".into(), ki(false));
    assert_eq!(
        vorname(&a),
        ("Joh.".into(), false, 1),
        "unsicher zählt nicht"
    );
    a.regeln.ki.insert("Joh.".into(), ki(true));
    assert_eq!(vorname(&a), ("Johann".into(), true, 0));
    assert!(rechnen(&b, &a).eintraege[0].ki.is_some());
    let mut nein = a.clone();
    nein.regeln
        .abkuerzungen_ki_nein
        .insert("Joh.".into(), vec!["Johann".into()]);
    assert_eq!(vorname(&nein), ("Joh.".into(), false, 1));
    a.regeln
        .abkuerzungen
        .insert("Joh.".into(), vec!["Johannes".into()]);
    assert_eq!(vorname(&a), ("Johannes".into(), false, 0));
    let datei = serde_json::to_value(&a.regeln).unwrap();
    assert!(datei.get("ki").is_none());
}

#[test]
fn uebliche_woerter_sind_mitgeliefert() {
    let r = Regelwerk::vorgabe();
    let heisst = |k: &str| r.bedeutungen(KurzArt::Text, k).cloned().unwrap_or_default();
    assert_eq!(heisst("u."), ["und"]);
    assert_eq!(heisst("S."), ["Sohn", "Seite"], "mehrdeutig: nachfragen");
    assert!(heisst("Häck.").is_empty());
}
