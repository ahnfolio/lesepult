//! Kurzschrift-Stellen und Seitenübersicht. Die Sollwerte stammen aus
//! `werkzeuge/kurzschrift.py` und `pruefen.seiten()` (Python, Zeichenstellen in
//! Bytes umgerechnet).

use lesepult_kern::kurzschrift::{KurzStelle, ist_kurz_u, kurz_offen, kurz_stellen, stellen_zahl};
use lesepult_kern::seite::{Seite, SeitenStand};
use lesepult_kern::uebersicht::{SeiteKurz, seite_fehler, seite_kurz, zu_pruefen};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

fn dickert() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/daten/projekte/dickert")
}

fn seite(rel: &str) -> Seite {
    Seite::aus_bytes(&std::fs::read(dickert().join(rel)).unwrap()).unwrap()
}

fn obj(v: Value) -> Map<String, Value> {
    v.as_object().unwrap().clone()
}

fn st(nr: usize, stelle: &str, start: usize, ende: usize, k: Option<usize>) -> KurzStelle {
    KurzStelle {
        nr,
        stelle: stelle.into(),
        start,
        ende,
        k,
    }
}

#[test]
fn kurz_stellen_wie_python() {
    let z = obj(json!({
        "text": "[?Kasp.] ⟨Kind⟩ ⟨?⟩ [?⟨Ehefr⟩]",
        "unsicher": [
            {"stelle": "[?Kasp.]", "grund": "x"},
            {"stelle": "[?⟨Ehefr⟩]", "kurzschrift": {"zeichen": ["a"]}}
        ]
    }));
    let s = kurz_stellen(&z);
    assert_eq!(
        s,
        vec![
            st(0, "⟨Kind⟩", 9, 19, None),
            st(1, "⟨?⟩", 20, 27, None),
            st(2, "[?⟨Ehefr⟩]", 28, 42, Some(1)),
        ]
    );
    // Byte-Stellen schneiden genau die Stelle aus dem Text.
    let t = z["text"].as_str().unwrap();
    for x in &s {
        assert_eq!(&t[x.start..x.ende], x.stelle);
    }
    assert_eq!(stellen_zahl(&z), 1);
    assert_eq!(kurz_offen(&z), 2);
}

#[test]
fn mehrbyte_zeilen_wie_python() {
    // Umlaute (2 Byte), Zeilenumbruch in der Klammer, offene Klammer am Ende,
    // `null` und fremde Einträge in `unsicher`.
    let z = obj(json!({
        "text": "Möß [?ä] ⟨ü⟩ [?Ö\nx] ⟨?⟩ [?",
        "unsicher": [{"grund": "Gabelsberger-Hochstellung"}, null, {"stelle": "⟨a⟩"}]
    }));
    // R94 (im Zweifel Kurzschrift): `[?Ö\nx]` hat keinen Eintrag (`null`), und der
    // Kurzschrift-Eintrag `⟨a⟩` hat weder über den Text noch über seinen Platz eine
    // Stelle; die Zuordnung ist unbekannt, also gilt die Stelle als Kurzschrift (Python
    // ließe sie aus).
    assert_eq!(
        kurz_stellen(&z),
        vec![
            st(0, "[?ä]", 6, 11, Some(0)),
            st(1, "⟨ü⟩", 12, 20, None),
            st(2, "[?Ö\nx]", 21, 28, Some(1)),
            st(3, "⟨?⟩", 29, 36, None),
        ]
    );
    assert_eq!(stellen_zahl(&z), 1);
    assert_eq!(kurz_offen(&z), 3);

    let z = obj(json!({
        "text": "[?a][?b] ⟨x⟩⟨?⟩",
        "unsicher": [{"kurzschrift": false}, {"kurzschrift": "ja"}]
    }));
    assert_eq!(
        kurz_stellen(&z),
        vec![
            st(0, "[?b]", 4, 8, Some(1)),
            st(1, "⟨x⟩", 9, 16, None),
            st(2, "⟨?⟩", 16, 23, None),
        ]
    );
    assert_eq!((stellen_zahl(&z), kurz_offen(&z)), (1, 2));

    let z = obj(json!({"text": "ohne"}));
    assert!(kurz_stellen(&z).is_empty());
    assert_eq!((stellen_zahl(&z), kurz_offen(&z)), (0, 0));

    let z = obj(json!({"text": "[?a] [?b] [?c]", "unsicher": [{"grund": "Kurzschrift"}]}));
    assert_eq!(kurz_stellen(&z), vec![st(0, "[?a]", 0, 4, Some(0))]);
    assert_eq!((stellen_zahl(&z), kurz_offen(&z)), (0, 1));

    let z = obj(json!({"text": "[?⟨ß⟩ ⟨ö⟩]", "unsicher": [{"stelle": "[?⟨ß⟩ ⟨ö⟩]"}]}));
    assert_eq!(kurz_stellen(&z), vec![st(0, "[?⟨ß⟩ ⟨ö⟩]", 0, 20, Some(0))]);
    assert_eq!((stellen_zahl(&z), kurz_offen(&z)), (0, 1));
}

#[test]
fn ist_kurz_u_regeln() {
    // Python-Wahrheitswert: nicht-leeres Objekt ist wahr, leeres Objekt/Liste/Text nicht.
    assert!(ist_kurz_u(&obj(json!({"kurzschrift": {"zeichen": []}}))));
    assert!(!ist_kurz_u(&obj(json!({"kurzschrift": {}}))));
    assert!(!ist_kurz_u(&obj(json!({"kurzschrift": ""}))));
    assert!(!ist_kurz_u(&obj(json!({"kurzschrift": 0}))));
    assert!(ist_kurz_u(&obj(json!({"kurzschrift": {"zeichen": ["a"]}}))));
    assert!(ist_kurz_u(&obj(json!({"kurzschrift": true}))));
    assert!(!ist_kurz_u(&obj(json!({"kurzschrift": false}))));
    assert!(!ist_kurz_u(&obj(
        json!({"kurzschrift": null, "stelle": "[?a]"})
    )));
    assert!(ist_kurz_u(&obj(json!({"stelle": "[?⟨a⟩]"}))));
    assert!(ist_kurz_u(&obj(json!({"grund": "wohl Gabelsberger"}))));
    assert!(ist_kurz_u(&obj(json!({"grund": "Kurzschrift"}))));
    assert!(!ist_kurz_u(&obj(json!({"grund": "kurzschrift"}))));
    assert!(!ist_kurz_u(&obj(json!({}))));
}

#[test]
fn zahlen_der_testseite() {
    let k = seite_kurz("VI/SAM_9001.json", &seite("VI/SAM_9001.json"));
    assert_eq!(k.pfad, "VI/SAM_9001.json");
    assert_eq!(k.gruppe, "VI");
    assert_eq!(k.bild, "SAM_9001.JPG");
    assert_eq!(k.kopf, "Taufen Januar 1878");
    assert_eq!(k.stand, SeitenStand::Offen);
    assert_eq!(k.unsicher, 3);
    // Python: ⟨?⟩ dreimal plus die Kurzschrift-Stelle mit Rahmen/Zeichen = 4
    // (der Entwurf der Aufgabe nannte 3).
    assert_eq!(k.kurz, 4);
    assert_eq!(k.zeilen, 12);
    assert_eq!(k.jahre, Some(("1878".into(), "1878".into())));
    assert_eq!(k.bearbeitet, None);
    assert_eq!(k.fehler, None);

    let k = seite_kurz("VI/SAM_9002.json", &seite("VI/SAM_9002.json"));
    assert_eq!(
        (k.stand, k.unsicher, k.kurz, k.zeilen),
        (SeitenStand::Geprueft, 0, 0, 5)
    );
    assert_eq!(k.bearbeitet.as_deref(), Some("2026-11-30"));

    let k = seite_kurz("VII/SAM_9010.json", &seite("VII/SAM_9010.json"));
    assert_eq!(
        (k.gruppe.as_str(), k.stand, k.unsicher, k.kurz, k.zeilen),
        ("VII", SeitenStand::Bearbeitung, 1, 0, 3)
    );
}

#[test]
fn jahre_gruppe_und_bild_ohne_felder() {
    let s = Seite::aus_bytes(
        json!({"zeilen": [], "eintraege": [
            {"datum": "1879-02-01"}, {"datum": 1877}, {"datum": "abc"},
            {"datum": null}, {"datum": ""}, {}, {"datum": "1878"}
        ]})
        .to_string()
        .as_bytes(),
    )
    .unwrap();
    let k = seite_kurz("Ordner/Foto 3.json", &s);
    assert_eq!(k.jahre, Some(("1877".into(), "1879".into())));
    assert_eq!(k.gruppe, "Ordner");
    assert_eq!(k.bild, "Foto 3"); // Python: `j.get("bild", f.stem)`
    assert_eq!(k.kopf, "");
    let k = seite_kurz("Foto.json", &s);
    assert_eq!(k.gruppe, "");
}

#[test]
fn kaputte_seite_mit_fehler() {
    let k = seite_fehler("VI/SAM_9003.json", "Datei kaputt");
    assert_eq!(k.pfad, "VI/SAM_9003.json");
    assert_eq!(k.gruppe, "VI");
    assert_eq!(k.fehler.as_deref(), Some("Datei kaputt"));
    assert_eq!(k.stand, SeitenStand::Offen);
    assert_eq!((k.unsicher, k.kurz, k.zeilen), (0, 0, 0));
    assert_eq!(k.jahre, None);
}

fn kurz(pfad: &str, stand: SeitenStand, unsicher: u32) -> SeiteKurz {
    SeiteKurz {
        stand,
        unsicher,
        ..seite_fehler(pfad, "")
    }
}

#[test]
fn badge_ohne_gepruefte() {
    let l = vec![
        kurz("a", SeitenStand::Offen, 3),
        kurz("b", SeitenStand::Geprueft, 5),
        kurz("c", SeitenStand::Bearbeitung, 2),
    ];
    assert_eq!(zu_pruefen(&l), 5);
    assert_eq!(zu_pruefen(&[]), 0);
}
