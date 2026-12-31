//! Prüft Antworten und Regelwerk des Bereichs „Aufbereiten“: Ablage neben der Abschrift,
//! Konflikte, ids an Einträgen. Nur erfundene Daten in `tempfile`-Ordnern.

use lesepult_kern::aufbereiten::antworten::{
    Antwort, AntwortArt, GemeintFeld, SeitenAntworten, laden, regeln_lesen, regeln_speichern,
    seite_lesen, seite_speichern,
};
use lesepult_kern::aufbereiten::regelwerk::{Genannt, Gruppenantwort, Regelwerk};
use lesepult_kern::aufbereiten::vorschlaege::{self, Abgelehnt, Vorschlag};
use lesepult_kern::aufbereiten::{EintragOrt, PersonOrt};
use lesepult_kern::format::formatieren;
use lesepult_kern::ort::{Projekt, projekt_aus_ordner, seitendateien};
use lesepult_kern::sammeln::eintrag_ids_sichern;
use lesepult_kern::speichern::SpeicherFehler;
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::time::Duration;
use tempfile::TempDir;

const ZEIT: &str = "20261225-150000";
const FRIST: Duration = Duration::from_secs(5);
const S1: &str = "V/SAM_9001.json";
const S2: &str = "V/SAM_9002.json";

fn projekt() -> (TempDir, Projekt) {
    let t = tempfile::tempdir().unwrap();
    let daten = t.path().join("Abschrift");
    fs::create_dir_all(daten.join("V")).unwrap();
    let p = projekt_aus_ordner(&daten, None, &t.path().join("arbeit")).unwrap();
    (t, p)
}

fn schreiben(p: &Projekt, rel: &str, v: &Value) {
    let ziel = p.daten.join(rel);
    fs::create_dir_all(ziel.parent().unwrap()).unwrap();
    fs::write(ziel, formatieren(v)).unwrap();
}

fn antwort(wert: &str) -> Antwort {
    Antwort {
        eintrag: "e-00000001".into(),
        person: Some((0, "Vater".into())),
        feld: GemeintFeld::Vorname,
        wert: wert.into(),
        art: AntwortArt::Bestaetigt,
        geschrieben: "Joh.".into(),
        namenshilfe: false,
        rest: Default::default(),
    }
}

fn mit(wert: &str) -> SeitenAntworten {
    SeitenAntworten {
        antworten: vec![antwort(wert)],
        ..Default::default()
    }
}

fn antwortdatei(p: &Projekt, rel: &str) -> std::path::PathBuf {
    p.daten.join("_aufbereitung/seiten").join(rel)
}

fn lade(p: &Projekt) -> lesepult_kern::aufbereiten::antworten::Ablage {
    laden(p, Regelwerk::vorgabe(), FRIST).unwrap()
}

fn dateien(ordner: &Path) -> usize {
    fs::read_dir(ordner).map_or(0, |d| d.count())
}

#[test]
fn antworten_hin_und_zurueck() {
    let (_t, p) = projekt();
    let leer = lade(&p);
    assert!(leer.seiten.is_empty() && leer.fehler.is_empty());
    assert_eq!(leer.regeln, Regelwerk::vorgabe());
    assert!(
        !p.daten.join("_aufbereitung").exists(),
        "Laden legt nichts an"
    );

    // Unbekannte Felder einer neueren Fassung bleiben, an der Antwort und an der Datei.
    let roh = json!({
        "antworten": [{
            "eintrag": "e-00000001", "person": [0, "Vater"], "feld": "vorname",
            "wert": "Johann", "art": "bestaetigt", "geschrieben": "Joh.", "neu": {"b": 1, "a": 2}
        }],
        "spaeter": [1, 2]
    });
    schreiben(&p, &format!("_aufbereitung/seiten/{S1}"), &roh);
    let vorher = fs::read(antwortdatei(&p, S1)).unwrap();
    let a = lade(&p);
    assert_eq!(a.seiten[S1].antworten[0].wert, "Johann");
    seite_speichern(
        &p,
        S1,
        &a.seiten[S1],
        a.staende.get(S1).map(String::as_str),
        ZEIT,
    )
    .unwrap();
    assert_eq!(fs::read(antwortdatei(&p, S1)).unwrap(), vorher);

    // Regelwerk, auch mit Gruppen.
    let mut r = Regelwerk::vorgabe_zellingen();
    let ort = |rel: &str| Genannt {
        ort: PersonOrt {
            eintrag: EintragOrt {
                rel: rel.into(),
                id: "e-00000001".into(),
            },
            platz: 0,
            rolle: "Vater".into(),
        },
        geschrieben: "Joh. Muster".into(),
    };
    r.familiennamen.insert("Mustter".into(), "Muster".into());
    r.gruppen
        .push(Gruppenantwort::Getrennt(vec![vec![ort(S1)], vec![ort(S2)]]));
    r.rest.insert("spaeter".into(), json!(true));
    let st = regeln_speichern(&p, &r, None, ZEIT).unwrap();
    let a = lade(&p);
    assert_eq!(a.regeln, r);
    assert_eq!(a.regeln_stand.as_deref(), Some(st.as_str()));
}

#[test]
fn veralteter_stand_ist_konflikt() {
    let (_t, p) = projekt();
    let alt = seite_speichern(&p, S1, &mit("Johann"), None, ZEIT).unwrap();
    // Der andere Rechner antwortet zuerst.
    let neu = seite_speichern(&p, S1, &mit("Johannes"), Some(&alt), ZEIT).unwrap();
    let vorher = fs::read(antwortdatei(&p, S1)).unwrap();
    for erwartet in [Some(alt.as_str()), None] {
        let e = seite_speichern(&p, S1, &mit("Jonas"), erwartet, ZEIT).unwrap_err();
        assert_eq!(e, SpeicherFehler::Konflikt { jetzt: neu.clone() });
    }
    assert_eq!(fs::read(antwortdatei(&p, S1)).unwrap(), vorher);
    // Die vorige Fassung liegt in der Sicherung.
    assert_eq!(dateien(&p.daten.join("_aufbereitung/_sicherung/V")), 1);
    // Dasselbe für das Regelwerk.
    regeln_speichern(&p, &Regelwerk::vorgabe(), None, ZEIT).unwrap();
    assert!(regeln_speichern(&p, &Regelwerk::vorgabe(), None, ZEIT).is_err());
}

#[test]
fn kaputte_datei_laesst_andere_nutzbar() {
    let (_t, p) = projekt();
    seite_speichern(&p, S1, &mit("Johann"), None, ZEIT).unwrap();
    fs::write(antwortdatei(&p, S2), "{kaputt").unwrap();
    // Eine Antwort, die diese Fassung nicht versteht, ginge beim Speichern verloren.
    schreiben(
        &p,
        "_aufbereitung/seiten/V/SAM_9003.json",
        &json!({"antworten": [{"eintrag": "e-1", "feld": "zukunft"}]}),
    );
    fs::write(
        antwortdatei(&p, "V/SAM_9001 (Konflikt 2026-12-25).json"),
        "{}",
    )
    .unwrap();
    fs::write(p.daten.join("_aufbereitung/regeln.json"), "[]").unwrap();
    let a = lade(&p);
    assert_eq!(a.seiten.keys().collect::<Vec<_>>(), [S1]);
    assert_eq!(a.fehler.len(), 4, "{:?}", a.fehler);
    assert_eq!(a.regeln, Regelwerk::vorgabe());
    // Nicht Gelesenes wird nie überschrieben.
    assert!(seite_speichern(&p, S2, &mit("Johann"), None, ZEIT).is_err());
    assert!(regeln_speichern(&p, &a.regeln, a.regeln_stand.as_deref(), ZEIT).is_err());
    assert_eq!(fs::read(antwortdatei(&p, S2)).unwrap(), b"{kaputt");
}

#[test]
fn nur_seiten_des_projekts() {
    let (_t, p) = projekt();
    for rel in [
        "../V/SAM_9001.json",
        "/tmp/SAM_9001.json",
        "V/andere.json",
        "",
    ] {
        assert!(
            seite_speichern(&p, rel, &mit("x"), None, ZEIT).is_err(),
            "{rel}"
        );
    }
    assert!(!p.daten.join("_aufbereitung").exists());
}

fn seite() -> Value {
    json!({
        "status": "geprueft", "geprueft": true, "bearbeitet": "2026-01-02",
        "zeilen": [{"n": 1, "text": "Gg. Muster 12"}],
        "eintraege": [
            {"nr": 1, "art": "Taufe", "zeilen": [1], "hausnummer": "12", "personen": []},
            {"id": "e-0000000a", "nr": 2, "art": "Tod", "zeilen": [1], "personen": []}
        ]
    })
}

#[test]
fn ids_nur_an_eintraegen() {
    let (_t, p) = projekt();
    schreiben(&p, S1, &seite());
    assert!(eintrag_ids_sichern(&p, S1, FRIST, ZEIT).unwrap());
    let mut nachher: Value = serde_json::from_slice(&fs::read(p.daten.join(S1)).unwrap()).unwrap();
    assert_eq!(nachher["eintraege"][1]["id"], "e-0000000a");
    let id = nachher["eintraege"][0]
        .as_object_mut()
        .unwrap()
        .shift_remove("id")
        .unwrap();
    assert!(id.as_str().unwrap().starts_with("e-"));
    // Sonst ist nichts anders: Text, Stand, Datum, keine id an der Zeile.
    assert_eq!(formatieren(&nachher), formatieren(&seite()));
}

#[test]
fn ids_zweiter_lauf_schreibt_nicht() {
    let (_t, p) = projekt();
    schreiben(&p, S1, &seite());
    eintrag_ids_sichern(&p, S1, FRIST, ZEIT).unwrap();
    let vorher = fs::read(p.daten.join(S1)).unwrap();
    assert!(!eintrag_ids_sichern(&p, S1, FRIST, ZEIT).unwrap());
    assert_eq!(fs::read(p.daten.join(S1)).unwrap(), vorher);
    assert_eq!(dateien(&p.sicherung().join("V")), 1);
}

#[test]
fn aufbereitung_ist_keine_seite() {
    let (_t, p) = projekt();
    schreiben(&p, S1, &seite());
    seite_speichern(&p, S1, &mit("Johann"), None, ZEIT).unwrap();
    regeln_speichern(&p, &Regelwerk::vorgabe(), None, ZEIT).unwrap();
    let seiten = |p: &Projekt| -> Vec<String> {
        seitendateien(p)
            .unwrap()
            .into_iter()
            .map(|(r, _)| r)
            .collect()
    };
    assert_eq!(seiten(&p), [S1]);

    // Freies Projekt; eine Seite darf dort auch „regeln.json“ heißen.
    let t = tempfile::tempdir().unwrap();
    fs::write(
        t.path().join("projekt.json"),
        r#"{"muster": "frei", "titel": "Heft"}"#,
    )
    .unwrap();
    let p = projekt_aus_ordner(t.path(), None, &t.path().join("_arbeit")).unwrap();
    schreiben(&p, "regeln.json", &seite());
    seite_speichern(&p, "regeln.json", &mit("Johann"), None, ZEIT).unwrap();
    regeln_speichern(&p, &Regelwerk::vorgabe(), None, ZEIT).unwrap();
    assert_eq!(seiten(&p), ["regeln.json"]);
    let a = lade(&p);
    assert_eq!(a.seiten["regeln.json"], mit("Johann"));
    assert!(a.fehler.is_empty(), "{:?}", a.fehler);
}

#[test]
fn vorgabe_ohne_ortsbezug() {
    let r = Regelwerk::vorgabe();
    assert!(r.zaehlungen.is_empty() && r.gleich_bis.is_none());
    assert_eq!(r.abkuerzungen["Gg."], ["Georg"]);
    assert_eq!(r.abkuerzungen["Joh."], ["Johann", "Johannes"]);
    assert_eq!(r.abstand_jahre, 10);
    let z = Regelwerk::vorgabe_zellingen();
    assert_eq!(z.gleich_bis, Some(179));
    assert_eq!(z.zaehlungen.len(), 2);
    assert_eq!(z.berufe_gleich, [["Bauer", "Häcker", "Ökonom"]]);
}

#[test]
fn eine_datei_allein_lesen() {
    let (_t, p) = projekt();
    let f = Duration::from_secs(5);
    assert_eq!(seite_lesen(&p, "V/SAM_9001.json", f).unwrap(), None);
    assert_eq!(regeln_lesen(&p, f).unwrap(), None);
    let st = seite_speichern(
        &p,
        "V/SAM_9001.json",
        &mit("Johann"),
        None,
        "20261225-100000",
    )
    .unwrap();
    assert_eq!(
        seite_lesen(&p, "V/SAM_9001.json", f).unwrap(),
        Some((mit("Johann"), st))
    );
    let r = Regelwerk::vorgabe();
    let st = regeln_speichern(&p, &r, None, "20261225-100000").unwrap();
    assert_eq!(regeln_lesen(&p, f).unwrap(), Some((r, st)));
}

fn ki(wert: &str, geschrieben: &str) -> Vorschlag {
    Vorschlag {
        eintrag: "e-00000001".into(),
        person: Some((0, "Vater".into())),
        feld: GemeintFeld::Vorname,
        wert: wert.into(),
        grund: "steht anderswo ausgeschrieben".into(),
        geschrieben: geschrieben.into(),
        sicher: false,
        programm: None,
        rest: Default::default(),
    }
}

fn vater() -> PersonOrt {
    PersonOrt {
        eintrag: EintragOrt {
            rel: S1.into(),
            id: "e-00000001".into(),
        },
        platz: 0,
        rolle: "Vater".into(),
    }
}

#[test]
fn vorschlag_ist_keine_antwort() {
    let (_t, p) = projekt();
    schreiben(&p, S1, &json!({"zeilen": []}));
    seite_speichern(&p, S1, &mit("Johann"), None, ZEIT).unwrap();
    let vorher = fs::read(antwortdatei(&p, S1)).unwrap();
    vorschlaege::vormerken(&p, S1, vec![ki("Johannes", "Joh.")], FRIST, ZEIT).unwrap();
    assert_eq!(fs::read(antwortdatei(&p, S1)).unwrap(), vorher);
    let a = lade(&p);
    assert!(a.fehler.is_empty(), "{:?}", a.fehler);
    assert_eq!(a.seiten[S1], mit("Johann"));
    let v = a.vorschlag(
        &vater().eintrag,
        Some(&vater()),
        GemeintFeld::Vorname,
        "Joh.",
    );
    assert_eq!(v.unwrap().wert, "Johannes");
}

#[test]
fn neuer_vorschlag_ersetzt_den_alten_zur_selben_stelle() {
    let (_t, p) = projekt();
    schreiben(&p, S1, &json!({"zeilen": []}));
    let beruf = Vorschlag {
        feld: GemeintFeld::Beruf,
        ..ki("Weber", "Wbr.")
    };
    vorschlaege::vormerken(&p, S1, vec![ki("Johann", "Joh."), beruf], FRIST, ZEIT).unwrap();
    vorschlaege::vormerken(&p, S1, vec![ki("Johannes", "Joh.")], FRIST, ZEIT).unwrap();
    let a = lade(&p);
    let werte: Vec<_> = a.vorschlaege[S1]
        .vorschlaege
        .iter()
        .map(|v| v.wert.as_str())
        .collect();
    assert_eq!(werte, ["Weber", "Johannes"]);
}

#[test]
fn vorschlag_verfaellt_nach_aenderung() {
    let (_t, p) = projekt();
    schreiben(&p, S1, &json!({"zeilen": []}));
    vorschlaege::vormerken(&p, S1, vec![ki("Johannes", "Joh.")], FRIST, ZEIT).unwrap();
    let mut a = lade(&p);
    let gilt = |a: &lesepult_kern::aufbereiten::antworten::Ablage, v: PersonOrt, g: &str| {
        a.vorschlag(&v.eintrag, Some(&v), GemeintFeld::Vorname, g)
            .is_some()
    };
    assert!(gilt(&a, vater(), "Joh."));
    assert!(!gilt(&a, vater(), "Jos."), "anderes steht da");
    let pate = PersonOrt {
        rolle: "Pate".into(),
        ..vater()
    };
    assert!(!gilt(&a, pate, "Joh."), "andere Person an diesem Platz");
    // Abgelehnt: derselbe Wert kommt nicht wieder, ein anderer schon.
    a.seiten.entry(S1.into()).or_default().vorschlaege_abgelehnt =
        vec![Abgelehnt::zu(&ki("Johannes", ""))];
    assert!(!gilt(&a, vater(), "Joh."));
    a.vorschlaege.get_mut(S1).unwrap().vorschlaege[0].wert = "Johann".into();
    assert!(gilt(&a, vater(), "Joh."));
}

#[test]
fn unlesbare_vorschlaege_lassen_antworten_nutzbar() {
    let (_t, p) = projekt();
    schreiben(&p, S1, &json!({"zeilen": []}));
    seite_speichern(&p, S1, &mit("Johann"), None, ZEIT).unwrap();
    let datei = p.daten.join("_aufbereitung/vorschlaege").join(S1);
    fs::create_dir_all(datei.parent().unwrap()).unwrap();
    fs::write(&datei, "{kaputt").unwrap();
    let a = lade(&p);
    assert_eq!((a.fehler.len(), a.seiten.len()), (1, 1));
    assert!(vorschlaege::vormerken(&p, S1, vec![ki("x", "y")], FRIST, ZEIT).is_err());
    assert_eq!(fs::read(&datei).unwrap(), b"{kaputt");
}

#[test]
fn ki_zu_abkuerzungen_steht_in_eigener_datei() {
    let (_t, p) = projekt();
    let k = |kurz: &str, wert: &str| vorschlaege::KiKurz {
        kurz: kurz.into(),
        wert: wert.into(),
        grund: "Steht auf Seite 2 ausgeschrieben".into(),
        sicher: true,
        programm: Some("Beispiel-KI".into()),
        rest: Default::default(),
    };
    let sagen = |l: &[vorschlaege::KiKurz]| {
        vorschlaege::kurz_vormerken(&p, l, FRIST, ZEIT).unwrap();
    };
    sagen(&[k("Hsgg.", "Hans Georg"), k("Joh.", "Johann")]);
    sagen(&[k("Joh.", "Johannes")]);
    let a = lade(&p);
    assert!(a.fehler.is_empty(), "{:?}", a.fehler);
    let da: Vec<_> = (a.regeln.ki.values())
        .map(|k| (k.kurz.as_str(), k.wert.as_str()))
        .collect();
    assert_eq!(da, [("Hsgg.", "Hans Georg"), ("Joh.", "Johannes")]);
    assert_eq!(a.regeln_stand, None, "das Regelwerk gehört den Menschen");
}
