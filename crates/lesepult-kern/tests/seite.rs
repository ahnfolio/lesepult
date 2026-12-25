//! Prüft die Seite als ordnungserhaltendes Dokument mit Ansichten.

use lesepult_kern::fehler::Fehler;
use lesepult_kern::seite::{Seite, SeitenStand, entfernen};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

fn dickert() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/daten/projekte/dickert")
}

fn lies(rel: &str) -> Vec<u8> {
    std::fs::read(dickert().join(rel)).unwrap()
}

fn seite(rel: &str) -> Seite {
    Seite::aus_bytes(&lies(rel)).unwrap()
}

const SEITEN: [&str; 3] = ["VI/SAM_9001.json", "VI/SAM_9002.json", "VII/SAM_9010.json"];

#[test]
fn rundlauf_bytegleich() {
    for rel in SEITEN {
        let b = lies(rel);
        let s = Seite::aus_bytes(&b).unwrap();
        assert_eq!(s.zu_bytes(), b, "{rel}");
    }
}

#[test]
fn unbekanntes_feld_bleibt() {
    let mut s = seite("VI/SAM_9001.json");
    assert_eq!(s.doc()["zukunft"]["werte"][1], json!(2.5));
    s.doc_mut().insert("neu".into(), json!(1));
    let neu = Seite::aus_bytes(&s.zu_bytes()).unwrap();
    assert_eq!(neu.doc()["zukunft"]["flag"], json!(true));
    assert_eq!(neu.doc().keys().next_back().unwrap(), "neu");
}

#[test]
fn entfernen_behaelt_reihenfolge() {
    let mut m = serde_json::Map::new();
    for k in ["a", "b", "c", "d"] {
        m.insert(k.into(), Value::Null);
    }
    assert_eq!(entfernen(&mut m, "b"), Some(Value::Null));
    assert_eq!(entfernen(&mut m, "x"), None);
    assert_eq!(m.keys().collect::<Vec<_>>(), ["a", "c", "d"]);
}

#[test]
fn stand_regeln() {
    let mk = |t: &str| Seite::aus_bytes(format!(r#"{{"zeilen": [], {t}}}"#).as_bytes()).unwrap();
    assert_eq!(
        mk(r#""geprueft": true"#).stand_der_seite(),
        SeitenStand::Geprueft
    );
    // `geprueft` gewinnt gegen `status`.
    assert_eq!(
        mk(r#""geprueft": true, "status": "bearbeitung""#).stand_der_seite(),
        SeitenStand::Geprueft
    );
    assert_eq!(
        mk(r#""status": "bearbeitung""#).stand_der_seite(),
        SeitenStand::Bearbeitung
    );
    // `status: "geprueft"` allein zählt wie in Python nicht.
    assert_eq!(
        mk(r#""status": "geprueft""#).stand_der_seite(),
        SeitenStand::Offen
    );
    assert_eq!(
        mk(r#""status": "unsinn""#).stand_der_seite(),
        SeitenStand::Offen
    );
    assert_eq!(mk(r#""x": 1"#).stand_der_seite(), SeitenStand::Offen);
    assert_eq!(
        seite("VI/SAM_9002.json").stand_der_seite(),
        SeitenStand::Geprueft
    );
    assert_eq!(
        seite("VII/SAM_9010.json").stand_der_seite(),
        SeitenStand::Bearbeitung
    );
    assert_eq!(
        seite("VI/SAM_9001.json").stand_der_seite(),
        SeitenStand::Offen
    );
    assert_eq!(SeitenStand::Offen.name(), "nicht begonnen");
    assert_eq!(SeitenStand::Bearbeitung.name(), "in Bearbeitung");
    assert_eq!(SeitenStand::Geprueft.name(), "geprüft");
}

#[test]
fn stand_setzen_wie_stand_setzen_in_js() {
    let mut s = seite("VI/SAM_9001.json");
    s.stand_setzen(SeitenStand::Geprueft);
    assert_eq!(s.doc()["status"], json!("geprueft"));
    assert_eq!(s.doc()["geprueft"], json!(true));
    s.stand_setzen(SeitenStand::Bearbeitung);
    assert_eq!(s.doc()["status"], json!("bearbeitung"));
    assert_eq!(s.doc()["geprueft"], json!(false));
    s.stand_setzen(SeitenStand::Offen);
    assert_eq!(s.doc()["status"], json!("offen"));
    assert_eq!(s.stand_der_seite(), SeitenStand::Offen);
}

#[test]
fn als_bearbeitet_setzt_status_und_datum() {
    let mut s = seite("VI/SAM_9001.json");
    assert!(s.als_bearbeitet("2026-12-02"));
    assert_eq!(s.stand_der_seite(), SeitenStand::Bearbeitung);
    assert_eq!(s.doc()["bearbeitet"], json!("2026-12-02"));
    // Zweite Änderung: Stand bleibt, Datum wird neu gesetzt.
    assert!(!s.als_bearbeitet("2026-12-03"));
    assert_eq!(s.doc()["bearbeitet"], json!("2026-12-03"));
    // Geprüfte Seite bleibt geprüft.
    let mut g = seite("VI/SAM_9002.json");
    assert!(!g.als_bearbeitet("2026-12-03"));
    assert_eq!(g.stand_der_seite(), SeitenStand::Geprueft);
    assert_eq!(g.doc()["bearbeitet"], json!("2026-12-03"));
}

#[test]
fn ansicht_liest_unsicher_und_rahmen() {
    let s = seite("VI/SAM_9001.json");
    assert_eq!(s.zeilen_anzahl(), 12);
    assert_eq!(s.index_von_n(4), Some(3));
    assert_eq!(s.index_von_n(99), None);
    assert!(s.ansicht(12).is_none());

    let z1 = s.ansicht(1).unwrap();
    assert_eq!(z1.n, 2);
    assert_eq!(z1.y, Some(0.195));
    assert_eq!(z1.spalten, Some(vec![Some(0.1), Some(0.42), Some(0.7)]));
    assert_eq!(z1.grundlinie.as_ref().unwrap().len(), 3);
    assert!(z1.unsicher.is_empty() && z1.rahmen.is_empty());

    let z2 = s.ansicht(2).unwrap();
    assert_eq!(z2.unsicher.len(), 1);
    let u = &z2.unsicher[0];
    assert_eq!(u.stelle, "[?unehel.]");
    assert_eq!(u.x, Some(0.08));
    assert_eq!(u.lesarten, ["unehel.", "ehel."]);
    assert_eq!(u.zeichen.as_deref(), Some("kreismarke"));
    assert!(u.maschine && !u.pruefer && !u.falsch);
    assert_eq!(
        z2.fremdlesungen,
        [(
            "Transkribus Beispiel".to_string(),
            "unehel. Kind der ledig Anna Muster".to_string()
        )]
    );

    let z3 = s.ansicht(3).unwrap();
    assert_eq!(z3.unsicher.len(), 2);
    let a = &z3.unsicher[0];
    assert!(a.pruefer && !a.maschine);
    assert_eq!(a.zeichen, None);
    let b = &z3.unsicher[1];
    assert!(b.maschine && b.falsch);
    assert_eq!(b.bisher.as_deref(), Some("Ehemann"));
    assert_eq!(b.kasten, Some([0.5, 0.3, 0.58, 0.35]));
    assert_eq!(b.umriss.as_ref().unwrap()[2], [0.58, 0.35]);

    assert_eq!(z3.rahmen.len(), 2);
    assert_eq!(z3.rahmen[0].nr, 0);
    assert_eq!(z3.rahmen[0].stelle, "⟨Kd⟩");
    assert_eq!(z3.rahmen[0].kasten, [0.3, 0.3, 0.36, 0.35]);
    assert!(!z3.rahmen[0].geprueft && z3.rahmen[0].umriss.is_none());
    assert_eq!(z3.rahmen[1].nr, 1);
    assert!(z3.rahmen[1].geprueft);
    assert_eq!(z3.rahmen[1].umriss.as_ref().unwrap().len(), 4);

    let z4 = s.ansicht(4).unwrap();
    assert_eq!(z4.notiz.as_deref(), Some("Zeile darunter beschnitten"));
    assert_eq!(s.ansicht(5).unwrap().seite_teil.as_deref(), Some("links"));
    assert_eq!(s.ansicht(5).unwrap().unsicher[0].stelle, "[?]");
    assert!(s.ansicht(5).unwrap().unsicher[0].lesarten.is_empty());

    // Pruefer-Stelle ohne Maschine in Band VII.
    let g = seite("VII/SAM_9010.json");
    let u = &g.ansicht(1).unwrap().unsicher[0];
    assert!(u.pruefer && !u.maschine);
}

#[test]
fn eintraege_ansicht() {
    let s = seite("VI/SAM_9001.json");
    let e = s.eintraege();
    assert_eq!(e.len(), 3);
    assert_eq!(e[1].index, 1);
    assert_eq!(e[1].nr, "2");
    assert_eq!(e[1].art, "Taufe");
    assert_eq!(e[1].zeilen, [4]);
    assert_eq!(e[1].datum.as_deref(), Some("1878-01"));
    assert_eq!(e[1].hausnummer.as_deref(), Some("7"));
    assert_eq!(e[1].alter, None);
    assert_eq!(e[1].bemerkung.as_deref(), Some("Name unsicher"));
    assert_eq!(e[1].personen.len(), 2);
    assert_eq!(e[1].personen[0]["vorname"], json!("Georg"));
    assert_eq!(e[2].zeilen, [1, 2]);
    assert!(e[2].personen.is_empty());
}

#[test]
fn text_feld_und_zeile() {
    let mut s = seite("VI/SAM_9001.json");
    assert_eq!(s.text_feld("seite_kopf"), Some("Taufen Januar 1878"));
    assert_eq!(s.text_feld("drehung"), None);
    assert_eq!(s.text_feld("gibt_es_nicht"), None);
    assert_eq!(s.zeile(0).unwrap()["text"], json!("__1878.__"));
    s.zeile_mut(0)
        .unwrap()
        .insert("text".into(), json!("__1879.__"));
    assert_eq!(s.ansicht(0).unwrap().text, "__1879.__");
}

#[test]
fn kein_objekt_ist_fehler() {
    assert!(matches!(Seite::aus_bytes(b"[]"), Err(Fehler::Ungueltig(_))));
    assert!(matches!(Seite::aus_bytes(b"{}"), Err(Fehler::Ungueltig(_))));
    assert!(matches!(
        Seite::aus_bytes(br#"{"zeilen": 3}"#),
        Err(Fehler::Ungueltig(_))
    ));
    assert!(matches!(Seite::aus_bytes(b"{nein"), Err(Fehler::Json(_))));
}
