//! Prüft die stabilen Zeilen- und Eintrags-ids.

use lesepult_kern::format::formatieren;
use lesepult_kern::ids::{ids_vergeben, neue_id, zeile_nach_id};
use lesepult_kern::seite::Seite;
use serde_json::{Value, json};
use std::path::Path;

fn seite_aus(v: Value) -> Seite {
    Seite::aus_bytes(v.to_string().as_bytes()).unwrap()
}

/// Zählt `<praefix>1`, `<praefix>2`, … (ohne Zufall).
fn zaehler() -> impl FnMut(&str) -> String {
    let mut n = 0;
    move |p: &str| {
        n += 1;
        format!("{p}{n}")
    }
}

fn schluessel(m: &serde_json::Map<String, Value>) -> Vec<&str> {
    m.keys().map(String::as_str).collect()
}

#[test]
fn neue_id_format() {
    for p in ["z-", "e-"] {
        let id = neue_id(p);
        let rest = id.strip_prefix(p).expect("Präfix");
        assert_eq!(rest.len(), 8, "{id}");
        assert!(
            rest.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')),
            "{id}"
        );
    }
    assert_ne!(neue_id("z-"), neue_id("z-"));
}

#[test]
fn ids_nur_fehlende() {
    let mut s = seite_aus(json!({
        "zeilen": [
            {"n": 1, "text": "a", "id": "z-vorhanden"},
            {"n": 2, "text": "b"}
        ],
        "eintraege": [{"art": "Tod"}, {"id": "e-alt", "art": "Taufe"}]
    }));
    let mut g = zaehler();
    assert_eq!(ids_vergeben(&mut s, &mut g), 2);
    assert_eq!(s.ansicht(0).unwrap().id.as_deref(), Some("z-vorhanden"));
    assert_eq!(s.ansicht(1).unwrap().id.as_deref(), Some("z-1"));
    let e = s.eintraege();
    assert_eq!(e[0].id.as_deref(), Some("e-2"));
    assert_eq!(e[1].id.as_deref(), Some("e-alt"));
}

#[test]
fn ids_eindeutig_bei_doppelten() {
    let mut s = seite_aus(json!({
        "zeilen": [
            {"n": 1, "id": "z-gleich", "text": "a"},
            {"n": 2, "id": "z-gleich", "text": "b"}
        ],
        "eintraege": [{"id": "e-x"}, {"id": "e-x"}]
    }));
    // Der erste Vorschlag für eine Zeile ist eine schon vergebene id.
    let mut g = {
        let mut z = zaehler();
        let mut erster = true;
        move |p: &str| {
            if p == "z-" && std::mem::take(&mut erster) {
                "z-gleich".to_string()
            } else {
                z(p)
            }
        }
    };
    let mut ids = Vec::new();
    let n = ids_vergeben(&mut s, &mut g);
    assert_eq!(n, 2);
    ids.push(s.ansicht(0).unwrap().id.unwrap());
    ids.push(s.ansicht(1).unwrap().id.unwrap());
    assert_eq!(ids[0], "z-gleich");
    assert_ne!(ids[1], "z-gleich");
    let e = s.eintraege();
    assert_eq!(e[0].id.as_deref(), Some("e-x"));
    assert_ne!(e[1].id.as_deref(), Some("e-x"));
}

#[test]
fn id_ueberlebt_neunummerieren() {
    let mut s = seite_aus(json!({
        "zeilen": [{"n": 1, "text": "a"}, {"n": 2, "text": "b"}]
    }));
    let mut g = zaehler();
    ids_vergeben(&mut s, &mut g);
    let id_b = s.ansicht(1).unwrap().id.unwrap();
    // Neue Zeile vorn einfügen, alles neu zählen.
    {
        let liste = s.doc_mut()["zeilen"].as_array_mut().unwrap();
        liste.insert(0, json!({"n": 0, "text": "neu"}));
        for (i, z) in liste.iter_mut().enumerate() {
            z["n"] = json!(i + 1);
        }
    }
    assert_eq!(zeile_nach_id(&s, &id_b), Some(2));
    assert_eq!(s.ansicht(2).unwrap().n, 3);
    assert_eq!(zeile_nach_id(&s, "z-gibtsnicht"), None);
    // Die neue Zeile ohne id ist erlaubt; ein zweiter Lauf vergibt nur ihr eine.
    assert_eq!(s.ansicht(0).unwrap().id, None);
    assert_eq!(ids_vergeben(&mut s, &mut g), 1);
    assert_eq!(s.ansicht(2).unwrap().id.as_deref(), Some(id_b.as_str()));
}

#[test]
fn ids_erster_schluessel() {
    let mut s = seite_aus(json!({
        "zeilen": [{"n": 1, "text": "a", "zzz": 1, "unsicher": []}],
        "eintraege": [{"art": "Tod", "datum": "1878", "personen": []}]
    }));
    let mut g = zaehler();
    ids_vergeben(&mut s, &mut g);
    assert_eq!(
        schluessel(s.zeile(0).unwrap()),
        ["id", "n", "text", "zzz", "unsicher"]
    );
    let e = s.doc()["eintraege"][0].as_object().unwrap();
    assert_eq!(schluessel(e), ["id", "art", "datum", "personen"]);
}

#[test]
fn vollstaendige_seite_bleibt_bytegleich() {
    let mut s = seite_aus(json!({
        "foto": "x.jpg",
        "zeilen": [{"id": "z-1", "n": 1, "text": "a"}],
        "eintraege": [{"id": "e-1", "art": "Tod"}],
        "unbekannt": {"b": 1, "a": 2}
    }));
    let vorher = formatieren(&Value::Object(s.doc().clone()));
    assert_eq!(ids_vergeben(&mut s, &mut zaehler()), 0);
    assert_eq!(formatieren(&Value::Object(s.doc().clone())), vorher);
    assert_eq!(s.zu_bytes(), vorher.as_bytes());
}

#[test]
fn echte_testseite_nur_ids_kommen_hinzu() {
    let p =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/daten/projekte/dickert/VI/SAM_9001.json");
    let mut s = Seite::aus_bytes(&std::fs::read(p).unwrap()).unwrap();
    let vorher = s.clone();
    let n = ids_vergeben(&mut s, &mut zaehler());
    assert!(n > 0);
    for i in 0..s.zeilen_anzahl() {
        let mut z = s.zeile(i).unwrap().clone();
        z.shift_remove("id");
        assert_eq!(&z, vorher.zeile(i).unwrap());
    }
    // Zweiter Lauf ändert nichts mehr.
    let bytes = s.zu_bytes();
    assert_eq!(ids_vergeben(&mut s, &mut zaehler()), 0);
    assert_eq!(s.zu_bytes(), bytes);
}

#[test]
fn personen_und_listenzeilen() {
    let mut s = seite_aus(json!({"zeilen": [], "eintraege": [
        {"id": "e-1", "personen": [{"rolle": "Besitzer"}, {"id": "p-9", "rolle": "Besitzer"}],
         "listen": {"l-g": [{"werte": {}}, {"id": "l-9", "werte": {}}]}}]}));
    let mut n = zaehler();
    assert_eq!(ids_vergeben(&mut s, &mut n), 2);
    let e = &s.doc()["eintraege"][0];
    assert!(e["personen"][0]["id"].as_str().unwrap().starts_with("p-"));
    assert_eq!(e["personen"][1]["id"], "p-9");
    assert!(
        e["listen"]["l-g"][0]["id"]
            .as_str()
            .unwrap()
            .starts_with("l-")
    );
    assert_eq!(e["listen"]["l-g"][1]["id"], "l-9");
    assert_eq!(ids_vergeben(&mut s, &mut n), 0);
}

/// Dieselbe Datei ergibt bei jedem Öffnen dieselben ids; ein Merkzettel findet seine Zeile auch
/// in der Datei ohne ids, aber nie eine andere Zeile.
#[test]
fn feste_ids_beim_oeffnen() {
    use lesepult_kern::ids::feste_ids;
    use lesepult_kern::merkzettel::Ort;
    let roh = br#"{"zeilen": [{"n": 1, "text": "a"}, {"n": 2, "text": "b"}]}"#;
    let datei = Seite::aus_bytes(roh).unwrap();
    let oeffnen = |s: &Seite, rel: &str| {
        let mut s = s.clone();
        let mut e = feste_ids(rel, &s);
        ids_vergeben(&mut s, &mut e);
        s
    };
    let eins = oeffnen(&datei, "S1.json");
    assert_eq!(eins.doc(), oeffnen(&datei, "S1.json").doc());
    assert_ne!(eins.doc(), oeffnen(&datei, "S2.json").doc());
    let ort = Ort::zeile("S1.json", &eins, 1);
    assert_eq!((ort.index(&eins), ort.index(&datei)), (Some(1), Some(1)));
    // Die Zeile ist weg, eine neue ohne id steht an ihrer Stelle.
    let mut neu = eins.clone();
    let zeilen = neu.doc_mut()["zeilen"].as_array_mut().unwrap();
    zeilen[1] = serde_json::json!({"n": 2, "text": "c"});
    assert_eq!(ort.index(&oeffnen(&neu, "S1.json")), None);
}
