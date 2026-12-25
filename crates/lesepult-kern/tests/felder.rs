//! Task 25b: Felder (Blöcke mit Lage, in Lesereihenfolge) im Format, „Text tiefer/höher“.
//!
//! Die Seiten hier sind **erfunden** (Namen wie in `FORMAT.md`).

use lesepult_kern::felder::{
    Feld, FeldFehler, ZeileWeg, drehung, feld_anlegen, feld_der_zeile, feld_lage_setzen,
    feld_loeschen, felder, felder_ersetzen, felder_reihenfolge, foto_drehen, ordnen, text_hoeher,
    text_tiefer, zeile_im_foto_loeschen, zeile_nachzeichnen, zeilen_des_feldes, zuschnitt,
    zuschnitt_setzen,
};
use lesepult_kern::ids::{ids_vergeben, neue_id};
use lesepult_kern::layout::LageVorschlag;
use lesepult_kern::seite::Seite;
use lesepult_kern::zeilen_bearbeiten::{zeile_loeschen, zeilen_zusammenfuehren, zeilenhoehe};
use serde_json::{Map, Value, json};

const A: &str = "f-aaaaaaaa";
const B: &str = "f-bbbbbbbb";

fn seite(v: &Value) -> Seite {
    Seite::aus_bytes(v.to_string().as_bytes()).unwrap()
}

fn z(s: &Seite, i: usize) -> Map<String, Value> {
    s.zeile(i).unwrap().clone()
}

fn texte(s: &Seite) -> Vec<String> {
    (0..s.zeilen_anzahl())
        .map(|i| z(s, i)["text"].as_str().unwrap_or("").to_string())
        .collect()
}

fn zuordnung(s: &Seite) -> Vec<usize> {
    (0..s.zeilen_anzahl())
        .map(|i| feld_der_zeile(s, i))
        .collect()
}

fn feld_ids(s: &Seite) -> Vec<Option<String>> {
    felder(s).into_iter().map(|f| f.id).collect()
}

fn eintrag_zeilen(s: &Seite, e: usize) -> Vec<i64> {
    s.eintraege()[e].zeilen.clone()
}

const LAGEFELDER: [&str; 7] = [
    "y",
    "x0",
    "x1",
    "grundlinie",
    "spalten",
    "feld",
    "seite_teil",
];

/// Nur die Lagefelder einer Zeile (in ihrer Reihenfolge).
fn lage_teil(s: &Seite, i: usize) -> Map<String, Value> {
    z(s, i)
        .into_iter()
        .filter(|(k, _)| LAGEFELDER.contains(&k.as_str()))
        .collect()
}

/// Zwei Blöcke nebeneinander: Feld A links (drei Zeilen), Feld B rechts (zwei Zeilen).
fn zwei_bloecke() -> Value {
    json!({
        "bild": "DSC09998.JPG",
        "felder": [
            {"id": A, "kasten": [0.1, 0.15, 0.45, 0.3]},
            {"id": B, "kasten": [0.55, 0.15, 0.9, 0.3]}
        ],
        "zeilen": [
            {"id": "z-00000001", "n": 1, "y": 0.2, "x0": 0.1, "x1": 0.45, "feld": A,
             "grundlinie": [[0.1, 0.2], [0.45, 0.205]], "text": "Der [?Pflegschaftsrath]",
             "unsicher": [{"stelle": "[?Pflegschaftsrath]", "x": 0.15, "lesarten": ["Pflegschaftsrath"]}]},
            {"id": "z-00000002", "n": 2, "y": 0.23, "x0": 0.11, "x1": 0.44, "feld": A,
             "text": "u. [?⟨Kind⟩] Anna Muster", "notiz": "Rand",
             "unsicher": [{"stelle": "[?⟨Kind⟩]", "x": 0.14, "lesarten": ["Kind"]}],
             "kurzschrift_rahmen": [{"nr": 0, "stelle": "[?⟨Kind⟩]", "kasten": [0.13, 0.22, 0.17, 0.24], "quelle": "auto"}],
             "eigen": 7},
            {"id": "z-00000003", "n": 3, "y": 0.26, "x0": 0.1, "x1": 0.43, "feld": A,
             "spalten": [0.1, 0.3], "text": "die Gd.\tVerwaltung"},
            {"id": "z-00000004", "n": 4, "y": 0.21, "x0": 0.55, "x1": 0.9, "feld": B, "text": "Leumund"},
            {"id": "z-00000005", "n": 5, "y": 0.24, "x0": 0.56, "x1": 0.9, "feld": B, "text": "u. Vermögen"}
        ],
        "eintraege": [
            {"nr": 1, "art": "Leumund", "zeilen": [2]},
            {"nr": 2, "art": "Leumund", "zeilen": [4, 5]}
        ],
        "summen": [{"art": "Monat", "zeile": 2}]
    })
}

// ---------- Ansicht ----------

#[test]
fn ohne_felder_ein_feld() {
    let s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.2, "text": "a"}, {"n": 2, "y": 0.3, "text": "b"}, {"n": 3, "text": "c"}
    ]}));
    assert_eq!(
        felder(&s),
        vec![Feld {
            id: None,
            kasten: [0.0, 0.0, 1.0, 1.0]
        }]
    );
    assert_eq!(zuordnung(&s), vec![0, 0, 0]);
    assert_eq!(zeilen_des_feldes(&s, 0), vec![0, 1, 2]);
    assert!(zeilen_des_feldes(&s, 1).is_empty());

    // Auch eine leere Liste `felder` gilt wie ohne.
    let leer = seite(&json!({"felder": [], "zeilen": [{"n": 1, "text": "a"}]}));
    assert_eq!(felder(&leer).len(), 1);
    assert_eq!(feld_der_zeile(&leer, 0), 0);
}

#[test]
fn doppelseite_ohne_felder_zwei() {
    let s = seite(&json!({"bund": 0.48, "zeilen": [
        {"n": 1, "y": 0.2, "seite_teil": "links", "text": "a"},
        {"n": 2, "y": 0.3, "seite_teil": "links", "text": "b"},
        {"n": 3, "y": 0.2, "seite_teil": "rechts", "text": "c"},
        {"n": 4, "y": 0.3, "text": "d"}
    ]}));
    assert_eq!(
        felder(&s),
        vec![
            Feld {
                id: None,
                kasten: [0.0, 0.0, 0.48, 1.0]
            },
            Feld {
                id: None,
                kasten: [0.48, 0.0, 1.0, 1.0]
            }
        ]
    );
    assert_eq!(zuordnung(&s), vec![0, 0, 1, 1]);
    assert_eq!(zeilen_des_feldes(&s, 1), vec![2, 3]);

    // Ohne `bund`: Hälfte bei 0,5.
    let ohne_bund = seite(&json!({"zeilen": [{"n": 1, "seite_teil": "rechts", "text": "a"}]}));
    assert_eq!(felder(&ohne_bund)[1].kasten, [0.5, 0.0, 1.0, 1.0]);
    assert_eq!(feld_der_zeile(&ohne_bund, 0), 1);
}

#[test]
fn zeile_ohne_feld_erbt_vom_vorgaenger() {
    // Die Web-App fügt Zeilen als `{n, y, text}` ein, ohne `feld`.
    let mut v = zwei_bloecke();
    let zeilen = v["zeilen"].as_array_mut().unwrap();
    zeilen.insert(4, json!({"n": 4.5, "y": 0.225, "text": ""}));
    zeilen.insert(0, json!({"n": 0.5, "y": 0.18, "text": ""}));
    let s = seite(&v);
    assert_eq!(zuordnung(&s), vec![0, 0, 0, 0, 1, 1, 1]);
    assert_eq!(zeilen_des_feldes(&s, 1), vec![4, 5, 6]);
}

#[test]
fn feld_ins_leere_kein_fehler() {
    let s = seite(&json!({
        "felder": [{"id": A, "kasten": [0.1, 0.1, 0.5, 0.5]}, {"id": B}, "kaputt"],
        "zeilen": [
            {"n": 1, "feld": "f-gibtsnicht", "text": "a"},
            {"n": 2, "feld": B, "text": "b"},
            {"n": 3, "feld": "f-weg", "text": "c"},
            {"n": 4, "feld": 17, "text": "d"},
            {"n": 5, "feld": "", "text": "e"}
        ]
    }));
    assert_eq!(zuordnung(&s), vec![0, 1, 1, 1, 1]);
    assert_eq!(feld_der_zeile(&s, 99), 0);
    assert!(zeilen_des_feldes(&s, 99).is_empty());
    // Jeder Eintrag in `felder` zählt (Stelle = Index), fehlender Kasten = ganze Seite.
    let f = felder(&s);
    assert_eq!(f.len(), 3);
    assert_eq!(f[1].kasten, [0.0, 0.0, 1.0, 1.0]);
    assert_eq!(f[2].id, None);
}

// ---------- Lesereihenfolge ----------

#[test]
fn ordnen_lesereihenfolge() {
    let mut s = seite(&zwei_bloecke());
    felder_reihenfolge(&mut s, &[1, 0]);
    assert_eq!(feld_ids(&s), vec![Some(B.into()), Some(A.into())]);
    assert_eq!(
        texte(&s),
        vec![
            "Leumund",
            "u. Vermögen",
            "Der [?Pflegschaftsrath]",
            "u. [?⟨Kind⟩] Anna Muster",
            "die Gd.\tVerwaltung"
        ]
    );
    assert_eq!(zuordnung(&s), vec![0, 0, 1, 1, 1]);
    // Eintrag `zeilen [2]` zeigt danach auf denselben Text.
    assert_eq!(eintrag_zeilen(&s, 0), vec![4]);
    assert_eq!(texte(&s)[3], "u. [?⟨Kind⟩] Anna Muster");
    assert_eq!(eintrag_zeilen(&s, 1), vec![1, 2]);
    assert_eq!(s.doc()["summen"][0]["zeile"], json!(4));
    let ns: Vec<i64> = (0..5).map(|i| z(&s, i)["n"].as_i64().unwrap()).collect();
    assert_eq!(ns, vec![1, 2, 3, 4, 5]);

    // Keine Vertauschung → nichts geändert.
    let vorher = s.clone();
    felder_reihenfolge(&mut s, &[0, 0]);
    felder_reihenfolge(&mut s, &[0]);
    assert_eq!(s, vorher);
}

#[test]
fn ordnen_sortiert_stabil_nach_feld() {
    // Eine von Hand durcheinandergebrachte Seite: B-Zeile zwischen A-Zeilen.
    let mut s = seite(&json!({
        "felder": [{"id": A, "kasten": [0, 0, 0.5, 1]}, {"id": B, "kasten": [0.5, 0, 1, 1]}],
        "zeilen": [
            {"n": 1, "feld": A, "text": "a1"},
            {"n": 2, "feld": B, "text": "b1"},
            {"n": 3, "feld": A, "text": "a2"},
            {"n": 4, "text": "a3"}
        ],
        "eintraege": [{"art": "Tod", "zeilen": [3, 2]}]
    }));
    ordnen(&mut s);
    assert_eq!(texte(&s), vec!["a1", "a2", "a3", "b1"]);
    assert_eq!(zuordnung(&s), vec![0, 0, 0, 1]);
    assert_eq!(eintrag_zeilen(&s, 0), vec![2, 4]);
    // Schon geordnet → bleibt gleich.
    let vorher = s.clone();
    ordnen(&mut s);
    assert_eq!(s, vorher);
}

#[test]
fn ordnen_haelt_erbende_zeilen_im_feld() {
    // Erste Zeile ohne `feld` gehört zu Feld 0 (A). Nach dem Umstellen ist B das erste
    // Feld; die Zeile bleibt trotzdem in A (sie bekommt ihr `feld`).
    let mut s = seite(&json!({
        "felder": [{"id": A, "kasten": [0, 0, 0.5, 1]}, {"id": B, "kasten": [0.5, 0, 1, 1]}],
        "zeilen": [{"n": 1, "text": "a1"}, {"n": 2, "feld": B, "text": "b1"}]
    }));
    felder_reihenfolge(&mut s, &[1, 0]);
    assert_eq!(texte(&s), vec!["b1", "a1"]);
    assert_eq!(zuordnung(&s), vec![0, 1]);
    assert_eq!(z(&s, 1)["feld"], json!(A));
}

// ---------- Felder anlegen, Lage, löschen ----------

#[test]
fn feld_anlegen_ohne_felder_behaelt_zeilen() {
    let mut s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.2, "text": "a"}, {"n": 2, "y": 0.3, "text": "b"}
    ]}));
    let f = feld_anlegen(&mut s, [0.6, 0.5, 0.2, 0.7], None);
    assert_eq!(f, 0);
    let fl = felder(&s);
    assert_eq!(fl.len(), 2);
    assert_eq!(fl[0].kasten, [0.2, 0.5, 0.6, 0.7]);
    assert_eq!(fl[1].kasten, [0.0, 0.0, 1.0, 1.0]);
    for f in &fl {
        let id = f.id.as_deref().expect("neue Felder haben eine id");
        assert!(id.starts_with("f-") && id.len() == 10, "{id}");
    }
    // Die Zeilen bleiben in ihrem (jetzt ausdrücklichen) Feld.
    assert_eq!(zuordnung(&s), vec![1, 1]);
    assert_eq!(texte(&s), vec!["a", "b"]);
    assert!(zeilen_des_feldes(&s, 0).is_empty());
    // `felder` steht vor `zeilen`.
    let schluessel: Vec<&str> = s.doc().keys().map(String::as_str).collect();
    assert_eq!(schluessel, vec!["felder", "zeilen"]);

    // Hinter dem letzten.
    let g = feld_anlegen(&mut s, [0.0, 0.8, 1.0, 0.9], Some(1));
    assert_eq!(g, 2);
    assert_eq!(zuordnung(&s), vec![1, 1]);
    // `nach` jenseits des Endes: hinten.
    assert_eq!(feld_anlegen(&mut s, [0.0, 0.9, 1.0, 1.0], Some(99)), 3);
}

#[test]
fn feld_anlegen_doppelseite_behaelt_haelften() {
    let mut s = seite(&json!({"bund": 0.5, "zeilen": [
        {"n": 1, "seite_teil": "links", "text": "a"},
        {"n": 2, "seite_teil": "rechts", "text": "b"},
        {"n": 3, "text": "c"}
    ]}));
    let f = feld_anlegen(&mut s, [0.1, 0.1, 0.2, 0.2], Some(0));
    assert_eq!(f, 1);
    assert_eq!(felder(&s)[2].kasten, [0.5, 0.0, 1.0, 1.0]);
    assert_eq!(zuordnung(&s), vec![0, 2, 2]);
}

#[test]
fn feld_lage_gerundet_zeilen_bleiben() {
    let mut s = seite(&zwei_bloecke());
    let vorher_zeilen = s.doc()["zeilen"].clone();
    feld_lage_setzen(&mut s, 1, [1.2, 0.123_456_7, 0.5, -0.1]);
    assert_eq!(felder(&s)[1].kasten, [0.5, 0.0, 1.0, 0.1235]);
    assert_eq!(s.doc()["zeilen"], vorher_zeilen);
    // Gibt es das Feld nicht, bleibt alles.
    let vorher = s.clone();
    feld_lage_setzen(&mut s, 5, [0.0, 0.0, 1.0, 1.0]);
    assert_eq!(s, vorher);
}

#[test]
fn feld_loeschen_mit_text_verweigert() {
    let mut s = seite(&zwei_bloecke());
    let vorher = s.zu_bytes();
    assert_eq!(feld_loeschen(&mut s, 1, None), Err(FeldFehler::NichtLeer));
    assert_eq!(s.zu_bytes(), vorher);
    // Ziel = das Feld selbst oder ein fehlendes Feld: nichts geändert.
    assert_eq!(feld_loeschen(&mut s, 1, Some(1)), Err(FeldFehler::Fehlt));
    assert_eq!(feld_loeschen(&mut s, 1, Some(7)), Err(FeldFehler::Fehlt));
    assert_eq!(feld_loeschen(&mut s, 7, None), Err(FeldFehler::Fehlt));
    assert_eq!(s.zu_bytes(), vorher);
    // Eine Zeile ohne Text, aber mit Notiz zählt als nicht leer.
    let mut t = seite(&json!({
        "felder": [{"id": A, "kasten": [0, 0, 1, 1]}, {"id": B, "kasten": [0, 0, 1, 1]}],
        "zeilen": [{"n": 1, "feld": A, "text": "a"}, {"n": 2, "feld": B, "text": "", "notiz": "?"}]
    }));
    assert_eq!(feld_loeschen(&mut t, 1, None), Err(FeldFehler::NichtLeer));
}

#[test]
fn feld_loeschen_zeilen_wandern() {
    let mut v = zwei_bloecke();
    // Eine leere (erkannte) Zeile in B.
    v["zeilen"].as_array_mut().unwrap().insert(
        4,
        json!({"n": 4.5, "y": 0.225, "x0": 0.55, "x1": 0.9, "feld": B, "text": ""}),
    );
    let mut s = seite(&v);
    assert_eq!(feld_loeschen(&mut s, 1, Some(0)), Ok(()));
    assert_eq!(feld_ids(&s), vec![Some(A.into())]);
    assert_eq!(
        texte(&s),
        vec![
            "Der [?Pflegschaftsrath]",
            "u. [?⟨Kind⟩] Anna Muster",
            "die Gd.\tVerwaltung",
            "Leumund",
            "u. Vermögen"
        ]
    );
    assert_eq!(zuordnung(&s), vec![0, 0, 0, 0, 0]);
    for i in 3..5 {
        assert_eq!(z(&s, i)["feld"], json!(A));
    }
    assert_eq!(eintrag_zeilen(&s, 1), vec![4, 5]);

    // Ein Feld nur mit leeren Zeilen geht ohne Ziel; die leeren Zeilen fallen weg.
    let mut t = seite(&json!({
        "felder": [{"id": A, "kasten": [0, 0, 1, 1]}, {"id": B, "kasten": [0, 0, 1, 1]}],
        "zeilen": [
            {"n": 1, "feld": A, "text": "a"},
            {"n": 2, "feld": B, "y": 0.4, "text": ""},
            {"n": 3, "feld": B, "y": 0.5}
        ]
    }));
    assert_eq!(feld_loeschen(&mut t, 1, None), Ok(()));
    assert_eq!(feld_ids(&t), vec![Some(A.into())]);
    assert_eq!(texte(&t), vec!["a"]);
}

#[test]
fn feld_loeschen_wandert_in_spaeteres_feld() {
    // Die Zeilen aus A gehören danach zu B; in B bleibt die bisherige Reihenfolge.
    let mut s = seite(&zwei_bloecke());
    assert_eq!(feld_loeschen(&mut s, 0, Some(1)), Ok(()));
    assert_eq!(feld_ids(&s), vec![Some(B.into())]);
    assert_eq!(zuordnung(&s), vec![0, 0, 0, 0, 0]);
    assert_eq!(texte(&s)[0], "Der [?Pflegschaftsrath]");
    assert_eq!(eintrag_zeilen(&s, 0), vec![2]);
}

// ---------- Text tiefer / höher ----------

#[test]
fn text_tiefer_kaesten_bleiben() {
    let mut s = seite(&zwei_bloecke());
    let vorher = s.clone();
    let h = zeilenhoehe(&vorher);
    assert!(text_tiefer(&mut s, 1));
    // Feld A hat jetzt 4 Zeilen (0..=3), Feld B steht dahinter.
    assert_eq!(s.zeilen_anzahl(), 6);
    assert_eq!(zuordnung(&s), vec![0, 0, 0, 0, 1, 1]);
    // Lagefelder an Index 1..=2 vorher = nachher.
    for i in 1..=2 {
        assert_eq!(lage_teil(&s, i), lage_teil(&vorher, i), "Zeile {i}");
    }
    // Zeile 1 ist leer, ohne Wortfelder und ohne id.
    let leer = z(&s, 1);
    assert_eq!(leer["text"], json!(""));
    for k in ["id", "unsicher", "kurzschrift_rahmen", "notiz", "eigen"] {
        assert!(!leer.contains_key(k), "{k}");
    }
    // Der Text von 1 steht in 2, mit allen Wortfeldern und der id.
    let neu2 = z(&s, 2);
    let alt1 = z(&vorher, 1);
    for k in [
        "id",
        "text",
        "unsicher",
        "kurzschrift_rahmen",
        "notiz",
        "eigen",
    ] {
        assert_eq!(neu2[k], alt1[k], "{k}");
    }
    // Der Text der letzten Zeile des Feldes steht in der neuen Lage dahinter.
    let letzte = z(&s, 3);
    assert_eq!(letzte["text"], json!("die Gd.\tVerwaltung"));
    assert_eq!(letzte["id"], json!("z-00000003"));
    let y = letzte["y"].as_f64().unwrap();
    assert!((y - (0.26 + h)).abs() < 1e-4, "{y}");
    assert_eq!(letzte["x0"], json!(0.1));
    assert_eq!(letzte["x1"], json!(0.43));
    assert_eq!(letzte["feld"], json!(A));
    assert!(!letzte.contains_key("grundlinie") && !letzte.contains_key("spalten"));
    // Zeile 0 und Feld B unverändert (bis auf `n`).
    assert_eq!(z(&s, 0), z(&vorher, 0));
    assert_eq!(texte(&s)[4..], texte(&vorher)[3..]);
    // Verweise folgen dem Text.
    assert_eq!(eintrag_zeilen(&s, 0), vec![3]);
    assert_eq!(eintrag_zeilen(&s, 1), vec![5, 6]);
    assert_eq!(s.doc()["summen"][0]["zeile"], json!(3));

    assert!(!text_tiefer(&mut s, 99));
}

#[test]
fn text_tiefer_doppelseite_ohne_felder() {
    // Ohne `felder`: im Feld = in derselben Hälfte; `seite_teil` bleibt beim Foto.
    let mut s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.2, "seite_teil": "links", "text": "a"},
        {"n": 2, "y": 0.2, "seite_teil": "rechts", "text": "b"},
        {"n": 3, "y": 0.3, "seite_teil": "rechts", "text": "c"}
    ]}));
    assert!(text_tiefer(&mut s, 1));
    assert_eq!(texte(&s), vec!["a", "", "b", "c"]);
    assert_eq!(zuordnung(&s), vec![0, 1, 1, 1]);
    assert_eq!(z(&s, 1)["seite_teil"], json!("rechts"));
    assert!(s.doc().get("felder").is_none());
}

#[test]
fn text_hoeher_nur_wenn_leer() {
    let mut s = seite(&zwei_bloecke());
    let vorher = s.clone();
    // Zeile darüber hat Text.
    assert!(!text_hoeher(&mut s, 2));
    // Erste Zeile, fehlende Zeile.
    assert!(!text_hoeher(&mut s, 0));
    assert!(!text_hoeher(&mut s, 99));
    assert_eq!(s, vorher);

    // Zeile darüber leer, aber in einem anderen Feld.
    let mut v = zwei_bloecke();
    v["zeilen"][2]["text"] = json!("");
    v["zeilen"][2].as_object_mut().unwrap().remove("spalten");
    let mut t = seite(&v);
    let vorher_t = t.clone();
    assert!(!text_hoeher(&mut t, 3));
    assert_eq!(t, vorher_t);

    // Leere Zeile darüber im selben Feld: der Text rückt hoch, die Kästen bleiben.
    let mut v = zwei_bloecke();
    v["zeilen"][1] = json!({"id": "z-00000002", "n": 2, "y": 0.23, "x0": 0.11, "x1": 0.44, "feld": A, "text": ""});
    v["eintraege"][0]["zeilen"] = json!([3]);
    let mut u = seite(&v);
    let vorher_u = u.clone();
    assert!(text_hoeher(&mut u, 2));
    assert_eq!(u.zeilen_anzahl(), 5);
    for i in 0..5 {
        assert_eq!(lage_teil(&u, i), lage_teil(&vorher_u, i), "Zeile {i}");
    }
    assert_eq!(
        texte(&u),
        vec![
            "Der [?Pflegschaftsrath]",
            "die Gd.\tVerwaltung",
            "",
            "Leumund",
            "u. Vermögen"
        ]
    );
    assert_eq!(z(&u, 1)["id"], json!("z-00000003"));
    assert!(!z(&u, 2).contains_key("id"));
    assert_eq!(eintrag_zeilen(&u, 0), vec![2]);

    // Leere Zeile mit Notiz zählt nicht als leer.
    let mut v = zwei_bloecke();
    v["zeilen"][1]["text"] = json!("");
    let mut w = seite(&v);
    let vorher_w = w.clone();
    assert!(!text_hoeher(&mut w, 2));
    assert_eq!(w, vorher_w);
}

#[test]
fn text_hoeher_umkehrung() {
    let original = seite(&zwei_bloecke());
    let mut s = original.clone();
    assert!(text_tiefer(&mut s, 1));
    assert!(text_hoeher(&mut s, 2));
    // Gleich bis auf die zuletzt angehängte Lage hinter dem Feld (Index 3, leer).
    assert_eq!(s.zeilen_anzahl(), 6);
    assert_eq!(z(&s, 3)["text"], json!(""));
    assert_eq!(zeile_loeschen(&mut s, 3)["text"], json!(""));
    assert_eq!(
        String::from_utf8(s.zu_bytes()).unwrap(),
        String::from_utf8(original.zu_bytes()).unwrap()
    );
}

// ---------- Unbekanntes, ids, Zusammenführen ----------

#[test]
fn unbekannte_schluessel_in_feldern_bleiben() {
    let mut s = seite(&json!({
        "felder": [
            {"kasten": [0.1, 0.1, 0.5, 0.5], "id": A, "art": "kopf", "umriss": [[0.1, 0.1], [0.5, 0.1], [0.5, 0.5]]},
            {"id": B, "kasten": [0.5, 0.1, 0.9, 0.5], "zukunft": {"x": [1, 2]}}
        ],
        "zeilen": [
            {"n": 1, "feld": A, "text": "a", "unbekannt": true},
            {"n": 2, "feld": B, "text": "b"}
        ],
        "seite_neu": 1
    }));
    feld_lage_setzen(&mut s, 0, [0.2, 0.2, 0.4, 0.4]);
    felder_reihenfolge(&mut s, &[1, 0]);
    feld_anlegen(&mut s, [0.0, 0.6, 1.0, 0.9], Some(1));
    let fl = s.doc()["felder"].as_array().unwrap().clone();
    assert_eq!(
        fl[0],
        json!({"id": B, "kasten": [0.5, 0.1, 0.9, 0.5], "zukunft": {"x": [1, 2]}})
    );
    let a = fl[1].as_object().unwrap();
    let schluessel: Vec<&str> = a.keys().map(String::as_str).collect();
    assert_eq!(schluessel, vec!["kasten", "id", "art", "umriss"]);
    assert_eq!(a["kasten"], json!([0.2, 0.2, 0.4, 0.4]));
    assert_eq!(a["art"], json!("kopf"));
    assert_eq!(s.doc()["seite_neu"], json!(1));
    let za = (0..2)
        .map(|i| z(&s, i))
        .find(|m| m["text"] == json!("a"))
        .unwrap();
    assert_eq!(za["unbekannt"], json!(true));
}

#[test]
fn ids_fuer_felder() {
    let id = neue_id("f-");
    let rest = id.strip_prefix("f-").expect("Präfix");
    assert_eq!(rest.len(), 8);
    assert!(rest.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')));

    let mut s = seite(&json!({
        "felder": [
            {"kasten": [0, 0, 0.5, 1]},
            {"id": "f-doppelt", "kasten": [0.5, 0, 1, 1]},
            {"id": "f-doppelt", "kasten": [0.5, 0.5, 1, 1]}
        ],
        "zeilen": [{"id": "z-1", "n": 1, "text": "a"}]
    }));
    let mut n = 0;
    let mut erzeuger = |p: &str| {
        n += 1;
        format!("{p}{n}")
    };
    assert_eq!(ids_vergeben(&mut s, &mut erzeuger), 2);
    assert_eq!(
        feld_ids(&s),
        vec![
            Some("f-1".into()),
            Some("f-doppelt".into()),
            Some("f-2".into())
        ]
    );
    // Die neue id steht vorn.
    let erstes = s.doc()["felder"][0].as_object().unwrap();
    assert_eq!(erstes.keys().next().map(String::as_str), Some("id"));
    // Schon vollständig → nichts.
    assert_eq!(ids_vergeben(&mut s, &mut erzeuger), 0);
}

#[test]
fn zusammenfuehren_uebernimmt_feld_nicht() {
    // Die erste Zeile erbt ihr Feld; das `feld` der zweiten darf sie nicht verschieben.
    let mut s = seite(&json!({
        "felder": [{"id": A, "kasten": [0, 0, 0.5, 1]}, {"id": B, "kasten": [0.5, 0, 1, 1]}],
        "zeilen": [
            {"n": 1, "feld": A, "text": "a1"},
            {"n": 2, "text": "a2"},
            {"n": 3, "feld": B, "text": "b1"}
        ]
    }));
    zeilen_zusammenfuehren(&mut s, 1).unwrap();
    assert_eq!(texte(&s), vec!["a1", "a2\tb1"]);
    assert!(!z(&s, 1).contains_key("feld"));
    assert_eq!(zuordnung(&s), vec![0, 0]);
}

// ---------- Fix-Runde 1: `feld` steht nach dem Festschreiben an jeder Zeile ----------

#[test]
fn erste_zeile_loeschen_laesst_rest_im_feld() {
    let mut s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.2, "text": "a"}, {"n": 2, "y": 0.3, "text": "b"}
    ]}));
    feld_anlegen(&mut s, [0.6, 0.5, 0.2, 0.7], None);
    assert_eq!(zuordnung(&s), vec![1, 1]);
    zeile_loeschen(&mut s, 0);
    assert_eq!(texte(&s), vec!["b"]);
    assert_eq!(zuordnung(&s), vec![1]);
}

#[test]
fn zusammenfuehren_ueber_feldgrenze_bewegt_nur_die_zeile() {
    let mut s = seite(&json!({
        "felder": [{"id": A, "kasten": [0, 0, 0.5, 1]}, {"id": B, "kasten": [0.5, 0, 1, 1]}],
        "zeilen": [
            {"n": 1, "feld": A, "text": "a1"},
            {"n": 2, "text": "a2"},
            {"n": 3, "feld": B, "text": "b1"},
            {"n": 4, "text": "b2"}
        ]
    }));
    felder_reihenfolge(&mut s, &[1, 0]);
    assert_eq!(texte(&s), vec!["b1", "b2", "a1", "a2"]);
    // ⌫ am Anfang der ersten Zeile von A: mit der letzten Zeile von B zusammenführen.
    zeilen_zusammenfuehren(&mut s, 1).unwrap();
    assert_eq!(texte(&s), vec!["b1", "b2\ta1", "a2"]);
    assert_eq!(zuordnung(&s), vec![0, 0, 1]);
}

#[test]
fn ordnen_schreibt_feld_an_jede_zeile() {
    // Seite mit `felder`, Zeilen der Web-App ohne `feld`: nach `ordnen` nennt jede Zeile
    // ihr Feld; die Zuordnung bleibt.
    let mut s = seite(&json!({
        "felder": [{"id": A, "kasten": [0, 0, 0.5, 1]}, {"id": B, "kasten": [0.5, 0, 1, 1]}],
        "zeilen": [
            {"n": 1, "text": "a1"},
            {"n": 2, "feld": B, "text": "b1"},
            {"n": 3, "feld": "f-weg", "text": "b2"}
        ]
    }));
    ordnen(&mut s);
    let felder_der_zeilen: Vec<Value> = (0..3).map(|i| z(&s, i)["feld"].clone()).collect();
    assert_eq!(felder_der_zeilen, vec![json!(A), json!(B), json!(B)]);
    // Ohne `felder` und ohne Umordnung wird nichts geschrieben.
    let mut alt = seite(&json!({"zeilen": [{"n": 1, "text": "a"}, {"n": 2, "text": "b"}]}));
    let vorher = alt.clone();
    ordnen(&mut alt);
    assert_eq!(alt, vorher);
}

// ---------- Task 25m: Rahmen ziehen (Ruling R87), Zuschnitt (Ruling R86) ----------

fn vorschlag(y: f64, x0: f64, x1: f64) -> LageVorschlag {
    LageVorschlag {
        y,
        x0,
        x1,
        spalten: Vec::new(),
    }
}

/// Drei Felder: A oben links (wird zu 80 % überdeckt), B rechts daneben (30 %), C unten.
fn drei_felder() -> Value {
    json!({
        "bild": "x.jpg",
        "felder": [
            {"id": "f-aaaaaaaa", "kasten": [0.1, 0.1, 0.5, 0.3]},
            {"id": "f-bbbbbbbb", "kasten": [0.5, 0.1, 0.9, 0.3]},
            {"id": "f-cccccccc", "kasten": [0.1, 0.6, 0.9, 0.9]}
        ],
        "zeilen": [
            {"n": 1, "y": 0.15, "x0": 0.12, "x1": 0.48, "feld": "f-aaaaaaaa", "text": "Anna Muster"},
            {"n": 2, "y": 0.25, "x0": 0.12, "x1": 0.48, "feld": "f-aaaaaaaa", "text": "Kind"},
            {"n": 3, "y": 0.15, "x0": 0.52, "x1": 0.88, "feld": "f-bbbbbbbb", "text": "Johann Bauer"},
            {"n": 4, "y": 0.7, "x0": 0.12, "x1": 0.88, "feld": "f-cccccccc", "text": "Unten"}
        ],
        "eintraege": [{"zeilen": [2, 3]}]
    })
}

/// Ruling R87: Ein Feld zu 80 % im neuen Rahmen wird ersetzt (seine Zeilen wandern ins neue
/// Feld), eins zu 30 % bleibt mit seinen Zeilen.
#[test]
fn rahmen_ersetzt_ueberdeckte_felder() {
    let mut s = seite(&drei_felder());
    // A: [0.1,0.1]–[0.5,0.3] → im Rahmen [0.18, 0.05, 0.62, 0.35]: 0.32/0.4 = 80 %;
    // B: [0.5,0.1]–[0.9,0.3] → 0.12/0.4 = 30 %
    let rahmen = [0.18, 0.05, 0.62, 0.35];
    let id = felder_ersetzen(&mut s, rahmen, &[]).unwrap();
    let ids = feld_ids(&s);
    assert!(!ids.contains(&Some(A.to_owned())), "{ids:?}");
    assert!(ids.contains(&Some(B.to_owned())), "{ids:?}");
    assert_eq!(ids.len(), 3, "{ids:?}");
    let neu = ids
        .iter()
        .position(|i| i.as_deref() == Some(id.as_str()))
        .unwrap();
    assert_eq!(felder(&s)[neu].kasten, rahmen);
    // die Zeilen von A im neuen Feld (Text und Lage unverändert), die von B in B
    let feld_von = |t: &str| {
        let i = texte(&s).iter().position(|x| x == t).unwrap();
        (
            z(&s, i)["feld"].as_str().unwrap().to_owned(),
            z(&s, i)["y"].clone(),
        )
    };
    assert_eq!(feld_von("Anna Muster"), (id.clone(), json!(0.15)));
    assert_eq!(feld_von("Kind"), (id.clone(), json!(0.25)));
    assert_eq!(feld_von("Johann Bauer").0, B);
    assert_eq!(feld_von("Unten").0, "f-cccccccc");
}

/// Kein Text geht verloren: Vorschläge werden den gewanderten Zeilen zugeordnet (Lage aus dem
/// Foto), überzählige Vorschläge werden leere Zeilen, überzählige Textzeilen behalten ihre
/// alte Lage; Nummern laufen danach 1, 2, …, und Verweise ziehen mit (`neu_nummerieren`).
#[test]
fn rahmen_ersetzen_kein_text_verloren() {
    let mut s = seite(&drei_felder());
    let vorher = texte(&s);
    let rahmen = [0.05, 0.05, 0.6, 0.35];
    // drei Vorschläge für zwei Textzeilen: die Zeilen bekommen die Lage, einer wird leer
    let vs = [
        vorschlag(0.152, 0.11, 0.47),
        vorschlag(0.2, 0.11, 0.40),
        vorschlag(0.252, 0.11, 0.45),
    ];
    let id = felder_ersetzen(&mut s, rahmen, &vs).unwrap();
    let nachher = texte(&s);
    for t in &vorher {
        assert_eq!(
            nachher.iter().filter(|n| *n == t).count(),
            1,
            "{t} in {nachher:?}"
        );
    }
    let ns: Vec<i64> = (0..s.zeilen_anzahl())
        .map(|i| z(&s, i)["n"].as_i64().unwrap())
        .collect();
    assert_eq!(ns, (1..=s.zeilen_anzahl() as i64).collect::<Vec<_>>());
    let im_neuen: Vec<usize> = (0..s.zeilen_anzahl())
        .filter(|&i| z(&s, i)["feld"] == json!(id))
        .collect();
    assert_eq!(im_neuen.len(), 3, "{nachher:?}");
    let ys: Vec<f64> = im_neuen
        .iter()
        .map(|&i| z(&s, i)["y"].as_f64().unwrap())
        .collect();
    assert_eq!(ys, vec![0.152, 0.2, 0.252]);
    let i_anna = nachher.iter().position(|t| t == "Anna Muster").unwrap();
    assert_eq!(z(&s, i_anna)["x1"], json!(0.47));
    // der Eintrag nennt weiter „Kind“ und „Johann Bauer“
    let kind = nachher.iter().position(|t| t == "Kind").unwrap() as i64 + 1;
    let johann = nachher.iter().position(|t| t == "Johann Bauer").unwrap() as i64 + 1;
    assert_eq!(eintrag_zeilen(&s, 0), vec![kind, johann]);
    // Lesereihenfolge: das neue Feld vor B (links daneben) und C (darunter)
    let ids = feld_ids(&s);
    assert_eq!(ids[0].as_deref(), Some(id.as_str()), "{ids:?}");
    // weniger Vorschläge als Zeilen: die Zeile ohne Vorschlag behält Text und alte Lage
    let mut s = seite(&drei_felder());
    let id = felder_ersetzen(&mut s, rahmen, &[vorschlag(0.151, 0.11, 0.47)]).unwrap();
    let i_kind = texte(&s).iter().position(|t| t == "Kind").unwrap();
    assert_eq!(z(&s, i_kind)["y"], json!(0.25));
    assert_eq!(z(&s, i_kind)["feld"], json!(id));
    assert_eq!(s.zeilen_anzahl(), 4);
    // leerer Rahmen: nichts geändert
    let mut s = seite(&drei_felder());
    let vorher = s.clone();
    assert_eq!(
        felder_ersetzen(&mut s, [0.3, 0.3, 0.3, 0.5], &[]),
        Err(FeldFehler::Fehlt)
    );
    assert_eq!(s, vorher);
}

/// Ruling R64: Eigene Schlüssel eines ersetzten Feldes gehen auf das neue über; widerspricht
/// einer einem schon übertragenen, bleibt das zweite Feld (mit seinen Zeilen) stehen. Fremde
/// Schlüssel der Seite und der Zeilen bleiben.
#[test]
fn unbekannte_felder_bleiben() {
    let mut v = drei_felder();
    v["felder"][0]["art"] = json!("tabelle");
    v["felder"][1]["art"] = json!("liste");
    v["zuschnitt"] = json!([0.02, 0.03, 0.97, 0.96]);
    v["eigenes"] = json!({"bleibt": true});
    v["zeilen"][0]["eigen"] = json!(1);
    let mut s = seite(&v);
    // beide Felder ganz im Rahmen; das zweite widerspricht dem ersten
    let id = felder_ersetzen(&mut s, [0.05, 0.05, 0.95, 0.35], &[]).unwrap();
    let liste = s.doc()["felder"].as_array().unwrap().clone();
    let neu = liste.iter().find(|f| f["id"] == json!(id)).unwrap();
    assert_eq!(neu["art"], json!("tabelle"));
    let b = liste
        .iter()
        .find(|f| f["id"] == json!(B))
        .expect("B bleibt");
    assert_eq!(b["art"], json!("liste"));
    assert_eq!(s.doc()["eigenes"], json!({"bleibt": true}));
    assert_eq!(zuschnitt(&s), Some([0.02, 0.03, 0.97, 0.96]));
    let i = texte(&s).iter().position(|t| t == "Anna Muster").unwrap();
    assert_eq!(z(&s, i)["eigen"], json!(1));
}

/// Ruling R86: `zuschnitt` gehört zur Seite (vor `felder`/`zeilen`, an seiner Stelle beim
/// Ändern, gerundet und geordnet); ungültige Werte gelten als „kein Zuschnitt“.
#[test]
fn zuschnitt_lesen_und_setzen() {
    let mut s = seite(&drei_felder());
    assert_eq!(zuschnitt(&s), None);
    zuschnitt_setzen(&mut s, Some([0.912345, 0.05, 0.1, 0.95]));
    assert_eq!(zuschnitt(&s), Some([0.1, 0.05, 0.9123, 0.95]));
    let schluessel: Vec<&String> = s.doc().keys().collect();
    assert_eq!(
        schluessel,
        ["bild", "zuschnitt", "felder", "zeilen", "eintraege"]
    );
    zuschnitt_setzen(&mut s, Some([0.2, 0.1, 0.8, 0.9]));
    let schluessel: Vec<&String> = s.doc().keys().collect();
    assert_eq!(schluessel[1], "zuschnitt");
    zuschnitt_setzen(&mut s, None);
    assert_eq!(zuschnitt(&s), None);
    assert!(!s.doc().contains_key("zuschnitt"));
    for kaputt in [
        json!([0.5, 0.1, 0.4, 0.9]),
        json!([0.1, 0.1, 1.5, 0.9]),
        json!("x"),
        json!([0.1, 0.2, 0.3]),
    ] {
        let mut v = drei_felder();
        v["zuschnitt"] = kaputt.clone();
        assert_eq!(zuschnitt(&seite(&v)), None, "{kaputt}");
    }
}

/// Schluss-Review (25b): ein `felder`, das keine Liste ist, wird nie ersetzt.
#[test]
fn felder_ohne_liste_bleiben() {
    let roh = json!({"felder": {"alt": "unbekannt"}, "zeilen": [
        {"n": 1, "y": 0.1, "text": "a"}, {"n": 2, "y": 0.2, "text": "b"}]});
    let mut s = seite(&roh);
    feld_anlegen(&mut s, [0.1, 0.1, 0.5, 0.5], None);
    feld_lage_setzen(&mut s, 0, [0.2, 0.2, 0.6, 0.6]);
    let _ = felder_ersetzen(&mut s, [0.0, 0.0, 1.0, 1.0], &[]);
    assert_eq!(s.doc()["felder"], json!({"alt": "unbekannt"}));
    assert_eq!(texte(&s), ["a", "b"]);
}

// ---------- Task 25n: Werkzeuge für Sonderfälle ----------

/// „Zeile nachzeichnen“: aus den gezogenen Punkten wird eine leere Zeile mit `grundlinie`
/// (links → rechts, auch von rechts gezogen), gerade nach der Sehne (`y` Mitte der Sehne,
/// `x0`/`x1` die Ränder), im Feld unter dem ersten Punkt, dort nach der Höhe eingereiht;
/// Nummern und Verweise ziehen mit, kein Text ändert sich. Eine zu kurze Sehne: nichts.
#[test]
fn zeile_nachzeichnen_legt_zeile_an() {
    let mut s = seite(&zwei_bloecke());
    let vorher = texte(&s);
    // im rechten Feld B zwischen den Zeilen 4 (0,21) und 5 (0,24), von rechts nach links
    let punkte: Vec<[f64; 2]> = (0..40)
        .map(|k| {
            let t = f64::from(k) / 39.0;
            [
                0.88 - 0.3 * t,
                0.224 + 0.004 * t + 0.001 * (t * std::f64::consts::PI * 3.0).sin(),
            ]
        })
        .collect();
    let i = zeile_nachzeichnen(&mut s, &punkte).expect("Zeile angelegt");
    assert_eq!(i, 4, "in Feld B zwischen „Leumund“ und „u. Vermögen“");
    let neu = z(&s, i);
    assert_eq!(neu["text"], json!(""));
    assert_eq!(neu["feld"], json!(B));
    let gl = neu["grundlinie"].as_array().unwrap();
    assert!(gl.len() >= 2 && gl.len() <= 24, "{gl:?}");
    assert_eq!(gl[0], json!([0.58, 0.228]));
    assert_eq!(gl[gl.len() - 1], json!([0.88, 0.224]));
    assert_eq!(neu["x0"], json!(0.58));
    assert_eq!(neu["x1"], json!(0.88));
    assert_eq!(neu["y"], json!(0.226));
    // die übrigen Zeilen: Text gleich, Nummern fortlaufend, Verweise gezogen
    let mut erwartet = vorher.clone();
    erwartet.insert(4, String::new());
    assert_eq!(texte(&s), erwartet);
    let ns: Vec<i64> = (0..s.zeilen_anzahl())
        .map(|k| z(&s, k)["n"].as_i64().unwrap())
        .collect();
    assert_eq!(ns, vec![1, 2, 3, 4, 5, 6]);
    assert_eq!(eintrag_zeilen(&s, 1), vec![4, 6]);
    // Anfang im linken Feld A ganz oben: vor der ersten Zeile
    let i = zeile_nachzeichnen(&mut s, &[[0.12, 0.17], [0.4, 0.172]]).unwrap();
    assert_eq!(i, 0);
    assert_eq!(z(&s, 0)["feld"], json!(A));
    // zu kurz: nichts
    let vorher = s.zu_bytes();
    assert_eq!(
        zeile_nachzeichnen(&mut s, &[[0.5, 0.5], [0.502, 0.5]]),
        None
    );
    assert_eq!(s.zu_bytes(), vorher);
    // ohne `felder`: kein `felder` wird angelegt
    let mut ohne = seite(&json!({"bild": "x.jpg", "zeilen": [
        {"n": 1, "y": 0.2, "text": "Anna Muster"}, {"n": 2, "y": 0.3, "text": "Hans Muster"}]}));
    let i = zeile_nachzeichnen(&mut ohne, &[[0.1, 0.25], [0.8, 0.25]]).unwrap();
    assert_eq!(i, 1);
    assert!(!ohne.doc().contains_key("felder"));
    assert!(!z(&ohne, 1).contains_key("feld"));
}

/// „Löschen“ eines Feldes mit Text: die Zeilen gehen ins Feld davor (beim ersten ins
/// nächste), kein Text geht verloren, leere Zeilen des Feldes fallen weg.
#[test]
fn feld_loeschen_text_ins_feld_davor() {
    let mut v = zwei_bloecke();
    v["zeilen"]
        .as_array_mut()
        .unwrap()
        .push(json!({"n": 6, "y": 0.27, "x0": 0.55, "x1": 0.9, "feld": B, "text": ""}));
    let mut s = seite(&v);
    let vorher: Vec<String> = texte(&s).into_iter().filter(|t| !t.is_empty()).collect();
    feld_loeschen(&mut s, 1, Some(0)).unwrap();
    assert_eq!(feld_ids(&s), vec![Some(A.to_owned())]);
    assert_eq!(texte(&s), vorher, "Text da, leere Zeile weg");
    for i in 0..s.zeilen_anzahl() {
        assert_eq!(z(&s, i)["feld"], json!(A));
    }
    // die Lage der gewanderten Zeilen bleibt
    assert_eq!(z(&s, 3)["x0"], json!(0.55));
}

/// „Löschen“ einer Zeile im Foto: leer → weg (Nummern ziehen mit); mit Text → sie bleibt mit
/// allem Text, nur `y`/`x0`/`x1`/`grundlinie`/`spalten` fallen weg („ohne Lage“).
#[test]
fn zeile_loeschen_mit_text_bleibt_ohne_lage() {
    let mut v = zwei_bloecke();
    v["zeilen"].as_array_mut().unwrap().insert(
        1,
        json!({"n": 2, "y": 0.215, "x0": 0.1, "x1": 0.45, "feld": A, "text": ""}),
    );
    let mut s = seite(&v);
    // leere Zeile: weg
    assert_eq!(zeile_im_foto_loeschen(&mut s, 1), ZeileWeg::Geloescht);
    assert_eq!(s.zeilen_anzahl(), 5);
    let mut s = seite(&zwei_bloecke());
    let vorher = z(&s, 0);
    assert_eq!(zeile_im_foto_loeschen(&mut s, 0), ZeileWeg::OhneLage);
    let nachher = z(&s, 0);
    for k in ["y", "x0", "x1", "grundlinie"] {
        assert!(!nachher.contains_key(k), "{k}");
    }
    for (k, w) in &vorher {
        if !["y", "x0", "x1", "grundlinie"].contains(&k.as_str()) {
            assert_eq!(&nachher[k], w, "{k} bleibt");
        }
    }
    assert_eq!(texte(&s), texte(&seite(&zwei_bloecke())));
    // spalten fallen mit weg; ein zweites Mal ändert nichts
    assert_eq!(zeile_im_foto_loeschen(&mut s, 2), ZeileWeg::OhneLage);
    assert!(!z(&s, 2).contains_key("spalten"));
    assert_eq!(zeile_im_foto_loeschen(&mut s, 0), ZeileWeg::Nichts);
    assert_eq!(zeile_im_foto_loeschen(&mut s, 99), ZeileWeg::Nichts);
}

/// „Foto drehen“: `drehung` zählt im Uhrzeigersinn hoch; Felder, Zuschnitt, Zeilen (Kasten,
/// Grundlinie, Spalten), Rahmen und Stellen drehen mit; 180° zweimal → byte-gleich wie
/// vorher (mit und ohne `drehung` aus `seite.py`); 90° dreht einen Kasten richtig.
#[test]
fn foto_drehen_dreht_lagen() {
    let mut v = zwei_bloecke();
    v["zuschnitt"] = json!([0.05, 0.1, 0.95, 0.9]);
    v["bund"] = json!(0.5);
    let ohne = seite(&v);
    let mut s = ohne.clone();
    foto_drehen(&mut s, 180);
    assert_eq!(drehung(&s), 180);
    let keys: Vec<&String> = s.doc().keys().collect();
    let d = keys.iter().position(|k| *k == "drehung").unwrap();
    assert_eq!(
        keys[d + 1],
        "felder",
        "neue drehung vor felder/zuschnitt/zeilen"
    );
    assert_eq!(zuschnitt(&s), Some([0.05, 0.1, 0.95, 0.9]));
    assert_eq!(felder(&s)[0].kasten, [0.55, 0.7, 0.9, 0.85]);
    let z0 = z(&s, 0);
    assert_eq!(z0["y"], json!(0.8));
    assert_eq!(z0["x0"], json!(0.55));
    assert_eq!(z0["x1"], json!(0.9));
    assert_eq!(z0["grundlinie"], json!([[0.55, 0.795], [0.9, 0.8]]));
    assert_eq!(z0["unsicher"][0]["x"], json!(0.85));
    assert_eq!(z(&s, 2)["spalten"], json!([0.7, 0.9]));
    assert_eq!(
        z(&s, 1)["kurzschrift_rahmen"][0]["kasten"],
        json!([0.83, 0.76, 0.87, 0.78])
    );
    assert_eq!(texte(&s), texte(&ohne));
    foto_drehen(&mut s, 180);
    assert_eq!(s.zu_bytes(), ohne.zu_bytes(), "zweimal 180° → byte-gleich");
    // mit `drehung: 0` aus seite.py (weiter vorn): bleibt stehen, auch byte-gleich
    let mut v2 = json!({"bild": "SAM_1234.JPG", "arbeitskopie": "_bilder/X/SAM_1234.jpg",
        "drehung": 0, "seitentyp": "B"});
    for (k, w) in zwei_bloecke().as_object().unwrap() {
        v2[k] = w.clone();
    }
    let mit = seite(&v2);
    let mut s = mit.clone();
    foto_drehen(&mut s, 180);
    assert_eq!(s.doc()["drehung"], json!(180));
    foto_drehen(&mut s, 180);
    assert_eq!(s.zu_bytes(), mit.zu_bytes());
    // 90°: ein Kasten [x0, y0, x1, y1] wird [1 − y1, x0, 1 − y0, x1]; viermal 90° → Felder
    // und Zuschnitt wie vorher
    let mut s = ohne.clone();
    foto_drehen(&mut s, 90);
    assert_eq!(drehung(&s), 90);
    assert_eq!(zuschnitt(&s), Some([0.1, 0.05, 0.9, 0.95]));
    assert_eq!(felder(&s)[0].kasten, [0.7, 0.1, 0.85, 0.45]);
    // die Zeile läuft jetzt senkrecht: Grundlinie von oben nach unten bei x = 1 − y
    assert_eq!(z(&s, 3)["grundlinie"], json!([[0.79, 0.55], [0.79, 0.9]]));
    for _ in 0..3 {
        foto_drehen(&mut s, 90);
    }
    assert_eq!(drehung(&s), 0);
    assert_eq!(zuschnitt(&s), zuschnitt(&ohne));
    assert_eq!(
        felder(&s).iter().map(|f| f.kasten).collect::<Vec<_>>(),
        felder(&ohne).iter().map(|f| f.kasten).collect::<Vec<_>>()
    );
    assert_eq!(texte(&s), texte(&ohne));
    // anderes als 90/180/270: nichts
    let mut s = ohne.clone();
    foto_drehen(&mut s, 45);
    assert_eq!(s.zu_bytes(), ohne.zu_bytes());
}

/// Fix-Runde 1, I2: Zeilen nur mit `y` (Form aus `FORMAT.md`) behalten bei 90° ihre Lage
/// (die Sehne über die ganze Breite wird ihre `grundlinie`) und 90° + 270° gibt die Seite
/// byte-gleich zurück; ebenso Zeilen mit `x0`/`x1`. `tabstopps` drehen bei 180° mit.
#[test]
fn foto_drehen_90_und_zurueck_nur_y() {
    let s0 = seite(
        &json!({"bild": "SAM_1234.JPG", "drehung": 0, "tabstopps": [0.42, 0.62],
        "zeilen": [
            {"n": 1, "y": 0.13, "text": "__1878.__"},
            {"n": 2, "y": 0.212, "text": "Anna Muster\t_12_"},
            {"n": 3, "y": 0.25, "x0": 0.1, "x1": 0.6, "text": "Hans Muster"}
        ]}),
    );
    let mut s = s0.clone();
    foto_drehen(&mut s, 90);
    let gl: Vec<Value> = (0..3).map(|i| z(&s, i)["grundlinie"].clone()).collect();
    assert_eq!(gl[0], json!([[0.87, 0.0], [0.87, 1.0]]));
    assert_eq!(gl[1], json!([[0.788, 0.0], [0.788, 1.0]]));
    assert_ne!(gl[0], gl[1], "die Zeilen behalten verschiedene Lagen");
    assert!(!z(&s, 0).contains_key("x0"), "keine neuen x0/x1");
    foto_drehen(&mut s, 270);
    assert_eq!(s.zu_bytes(), s0.zu_bytes(), "90° und zurück → byte-gleich");
    // 180°: tabstopps gespiegelt und umgekehrt
    let mut s = s0.clone();
    foto_drehen(&mut s, 180);
    assert_eq!(s.doc()["tabstopps"], json!([0.38, 0.58]));
    foto_drehen(&mut s, 180);
    assert_eq!(s.zu_bytes(), s0.zu_bytes());
}
