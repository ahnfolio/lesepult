//! Prüft, was „Aufbereiten“ aus den Einträgen liest: unsichere Stellen, Kurzschrift,
//! Wiederholungen, Hausnummern. Nur erfundene Daten.

use lesepult_kern::aufbereiten::EintragOrt;
use lesepult_kern::aufbereiten::geschrieben::{
    Angabe, GeschriebenerEintrag, Herkunft, NummerArt, eintraege_lesen,
};
use lesepult_kern::seite::Seite;
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn lesen(zeilen: Value, eintraege: Value) -> Vec<GeschriebenerEintrag> {
    lesen_mit(zeilen, eintraege, &|_| None)
}

fn lesen_mit(
    zeilen: Value,
    eintraege: Value,
    aufnahme: &dyn Fn(&EintragOrt) -> Option<bool>,
) -> Vec<GeschriebenerEintrag> {
    let v = json!({"zeilen": zeilen, "eintraege": eintraege});
    let s = Seite::aus_bytes(v.to_string().as_bytes()).unwrap();
    eintraege_lesen(&BTreeMap::from([("V/SAM_9001.json".into(), s)]), aufnahme)
}

fn taufe(zeile: i64, haus: &str, vorname: &str, name: &str, beruf: &str) -> Value {
    json!({"id": format!("e-{zeile}"), "art": "Taufe", "zeilen": [zeile], "hausnummer": haus,
        "personen": [{"rolle": "Vater", "vorname": vorname, "name": name, "beruf": beruf}]})
}

fn angabe(text: &str, herkunft: Herkunft) -> Angabe {
    Angabe {
        text: text.into(),
        unsicher: false,
        herkunft,
        ..Angabe::default()
    }
}

#[test]
fn unsichere_lesung_bleibt_unsicher() {
    let e = lesen(
        json!([{"n": 1, "text": "Gg. [?Mustter] Müller [?]"},
               {"n": 2, "text": "Gg. [?Mustter] Müller"}]),
        json!([
            taufe(1, "[?]", "Gg.", "[?Mustter]", "Müller"),
            taufe(2, "", "Gg.", "Mustter", "Müller")
        ]),
    );
    let p = &e[0].personen[0];
    assert_eq!((p.name.text.as_str(), p.name.unsicher), ("Mustter", true));
    assert!(!p.vorname.unsicher);
    // Unlesbar: leer und unsicher.
    assert_eq!(
        (e[0].hausnummer.text.as_str(), e[0].hausnummer.unsicher),
        ("", true)
    );
    // Fehlen die Klammern im Feld, zählt die Zeile.
    assert!(e[1].personen[0].name.unsicher);
}

#[test]
fn kurzschrift_im_feld_ungelesen() {
    let zeilen = json!([
        {"n": 1, "text": "⟨Zwilling⟩ Anna 12"},
        {"n": 2, "text": "[?Zwilling] Eva 13",
         "unsicher": [{"stelle": "[?Zwilling]", "kurzschrift": {"zeichen": []}, "lesarten": ["Drilling"]}]}
    ]);
    let e = |zeile: i64, bezeichnung: &str| {
        json!({"art": "Tod", "zeilen": [zeile], "personen":
            [{"rolle": "verstorben", "bezeichnung": bezeichnung, "vorname": "Anna"}]})
    };
    let alle = lesen(
        zeilen,
        json!([
            e(1, "Zwilling"),
            e(1, "⟨Zwilling⟩"),
            e(1, "Zwilling, klein"),
            e(2, "Zwilling"),
            e(2, "[?Zwilling]"),
            e(2, "Drilling")
        ]),
    );
    assert_eq!(alle.len(), 6);
    for a in &alle {
        assert_eq!(a.personen[0].bezeichnung, angabe("", Herkunft::Ungelesen));
    }
    let alles = format!("{alle:?}");
    assert!(
        !alles.contains("willing") && !alles.contains("rilling"),
        "{alles}"
    );
    assert_eq!(
        alle[0].personen[0].vorname,
        angabe("Anna", Herkunft::Geschrieben)
    );
}

#[test]
fn kurzschrift_mit_pruefer_beleg_gelesen() {
    let e = lesen(
        json!([{"n": 1, "text": "⟨Zwilling⟩ Anna",
            "aufgeloest": [{"stelle": "⟨?⟩", "lesung": "Zwilling", "von": "Prüfer"}]}]),
        json!([{"art": "Tod", "zeilen": [1], "personen": [{"rolle": "verstorben", "bezeichnung": "Zwilling"}]}]),
    );
    assert_eq!(
        e[0].personen[0].bezeichnung,
        angabe("Zwilling", Herkunft::Geschrieben)
    );
}

#[test]
fn wiederholung_eingesetzt_erkannt() {
    let e = lesen(
        json!([{"n": 4, "text": "Gg. Muster Müller 12"}, {"n": 5, "text": "Mich. 〃 Müller dto"},
               {"n": 6, "text": "Adam 〃 Schmied 14"}]),
        json!([
            taufe(4, "12", "Gg.", "Muster", "Müller"),
            taufe(5, "12", "Mich.", "Muster", "Müller"),
            taufe(6, "14", "Adam", "Beispiel", "Schmied")
        ]),
    );
    let p = &e[1].personen[0];
    assert_eq!(p.name, angabe("Muster", Herkunft::AusZeileDarueber));
    assert_eq!(e[1].hausnummer, angabe("12", Herkunft::AusZeileDarueber));
    // Steht der Wert selbst in der Zeile, ist er geschrieben.
    assert_eq!(p.beruf, angabe("Müller", Herkunft::Geschrieben));
    assert_eq!(p.vorname, angabe("Mich.", Herkunft::Geschrieben));
    // Eingesetzt wurde etwas anderes als darüber: nachfragen.
    assert_eq!(
        e[2].personen[0].name,
        Angabe {
            vorschlag: Some("Muster".into()),
            ..angabe("Beispiel", Herkunft::Abweichend)
        }
    );
}

#[test]
fn wiederholung_ueber_zwei_zeilen() {
    let e = lesen(
        json!([{"n": 1, "text": "Gg. [?Muster] 12"}, {"n": 2, "text": "Mich. 〃 13"}, {"n": 3, "text": "Jos. ditto 14"}]),
        json!([
            taufe(1, "12", "Gg.", "[?Muster]", ""),
            taufe(2, "13", "Mich.", "Muster", ""),
            taufe(3, "14", "Jos.", "〃", "")
        ]),
    );
    for p in e[1..].iter().map(|e| &e.personen[0]) {
        // Auch das Zeichen selbst im Feld wird aufgelöst; die Unsicherheit geht mit.
        assert_eq!(p.name.text, "Muster");
        assert_eq!(p.name.herkunft, Herkunft::AusZeileDarueber);
        assert!(p.name.unsicher);
    }
}

/// So werden Gänsefüßchen beim Abschreiben getippt.
#[test]
fn getippte_gaensefuesschen() {
    for zeichen in [
        "〃",
        "\"",
        "„",
        "“",
        "”",
        "„“",
        ",,",
        "''",
        "-\"-",
        "–„–",
        "\".",
        "dto.",
        "[?\"]",
        "\" \"",
    ] {
        // Als Feldwert, und in der Zeile bei schon eingesetztem Namen.
        for feld in [zeichen, "Muster"] {
            let e = lesen(
                json!([{"n": 1, "text": "Gg. Muster 12"}, {"n": 2, "text": format!("Mich. {zeichen} 13")}]),
                json!([
                    taufe(1, "12", "Gg.", "Muster", ""),
                    taufe(2, "13", "Mich.", feld, "")
                ]),
            );
            let n = &e[1].personen[0].name;
            assert_eq!(
                (n.text.as_str(), n.herkunft),
                ("Muster", Herkunft::AusZeileDarueber),
                "{zeichen} / {feld}"
            );
        }
    }
    // Ein Wort in Gänsefüßchen wiederholt nichts.
    let e = lesen(
        json!([{"n": 1, "text": "Gg. Muster 12"}, {"n": 2, "text": "Mich. \"Lang\", Muster 13"}]),
        json!([
            taufe(1, "12", "Gg.", "Muster", ""),
            taufe(2, "14", "Mich.", "\"Lang\"", "")
        ]),
    );
    assert_eq!(
        e[1].personen[0].name,
        angabe("\"Lang\"", Herkunft::Geschrieben)
    );
    assert_eq!(e[1].hausnummer, angabe("14", Herkunft::Geschrieben));
}

#[test]
fn nur_ein_teil_wiederholt() {
    let e = lesen(
        json!([{"n": 1, "text": "Joh. Gg. Muster"}, {"n": 2, "text": "\" Mich. \""}, {"n": 3, "text": "\" Jos. Ad. \""}]),
        json!([
            taufe(1, "", "Joh. Gg.", "Muster", ""),
            taufe(2, "", "\" Mich.", "\"", ""),
            taufe(3, "", "\" Jos. Ad.", "\"", "")
        ]),
    );
    let v = &e[1].personen[0].vorname;
    assert_eq!(
        (v.text.as_str(), v.herkunft, v.zeichen.as_deref()),
        ("Joh. Mich.", Herkunft::AusZeileDarueber, Some("\" Mich."))
    );
    // Welches Wort gemeint ist, steht hier nicht fest.
    let v = &e[2].personen[0].vorname;
    assert_eq!(*v, angabe("\" Jos. Ad.", Herkunft::Abweichend));
    assert_eq!(e[2].personen[0].name.text, "Muster");
}

#[test]
fn datum_wiederholt() {
    let mit = |n: i64, datum: &str| {
        let mut e = taufe(n, "", "Gg.", "Muster", "");
        e["datum"] = json!(datum);
        e
    };
    let e = lesen(
        json!([{"n": 1, "text": "3. März Gg. Muster"}, {"n": 2, "text": "\" Gg. Muster"}, {"n": 3, "text": "\" Gg. Muster"}]),
        json!([mit(1, "1809-03-03"), mit(2, "\""), mit(3, "1810-01-01")]),
    );
    assert_eq!(e[1].datum, angabe("1809-03-03", Herkunft::AusZeileDarueber));
    // Ein festes Datum steht so nie in der Zeile und wird nicht verglichen.
    assert_eq!(e[2].datum, angabe("1810-01-01", Herkunft::Geschrieben));
}

/// Steht auf der Seite davor oder bei jemandem mit anderer Rolle etwas, wird es nur vorgeschlagen.
#[test]
fn ueber_die_seite_nur_vorgeschlagen() {
    let seite = |z: &str, namen: &[&str]| {
        let e: Vec<Value> = namen
            .iter()
            .map(|n| {
                let mut e = taufe(1, "12", "Gg.", n, "");
                e["id"] = Value::Null;
                e
            })
            .collect();
        let v = json!({"zeilen": [{"n": 1, "text": z}], "eintraege": e});
        Seite::aus_bytes(v.to_string().as_bytes()).unwrap()
    };
    let zwei = |rel: &str| {
        BTreeMap::from([
            (
                "V/SAM_9001.json".into(),
                seite("Gg. Muster 12", &["Muster"]),
            ),
            (rel.into(), seite("Gg. 〃 12", &["〃", "〃", "Muster"])),
        ])
    };
    let vorgeschlagen = Angabe {
        vorschlag: Some("Muster".into()),
        ..angabe("", Herkunft::Abweichend)
    };
    let e = eintraege_lesen(&zwei("V/SAM_9002.json"), &|_| None);
    assert_eq!(e[1].personen[0].name, vorgeschlagen);
    assert_eq!(e[2].personen[0].name, vorgeschlagen);
    // Ein anderer Band ist keine nächste Seite, eine leere Seite unterbricht.
    let e = eintraege_lesen(&zwei("VI/SAM_9002.json"), &|_| None);
    assert_eq!(e[1].personen[0].name, angabe("", Herkunft::Abweichend));
    let mut b = zwei("V/SAM_9003.json");
    b.insert("V/SAM_9002.json".into(), seite("", &[]));
    let e = eintraege_lesen(&b, &|_| None);
    assert_eq!(e[1].personen[0].name, angabe("", Herkunft::Abweichend));

    let mut tod = taufe(2, "13", "Mich.", "\"", "");
    tod["personen"][0]["rolle"] = json!("Verstorbener");
    let e = lesen(
        json!([{"n": 1, "text": "Gg. Muster 12"}, {"n": 2, "text": "Mich. \" 13"}]),
        json!([taufe(1, "12", "Gg.", "Muster", ""), tod]),
    );
    assert_eq!(e[1].personen[0].name, vorgeschlagen);
}

#[test]
fn auswahl_der_eintraege() {
    let e = |art: &str, haus: Value, personen: Value| json!({"art": art, "zeilen": [1], "hausnummer": haus, "personen": personen});
    let zeilen = json!([{"n": 1, "text": "Gg. Muster 12"}]);
    let p = json!([{"rolle": "genannt", "name": "Muster"}]);
    let eintraege = json!([
        e("Notiz", json!("12"), p.clone()),
        e("Notiz", Value::Null, p.clone()),
        e("Notiz", json!("12"), json!([])),
        e("Statistik", json!("12"), p.clone()),
        e("Buchbeschreibung", json!("12"), p.clone()),
        e("Jahrtag", Value::Null, p.clone()),
        e("Konfirmation", Value::Null, p.clone()),
    ]);
    let arten = |a: &dyn Fn(&EintragOrt) -> Option<bool>| -> Vec<String> {
        lesen_mit(zeilen.clone(), eintraege.clone(), a)
            .into_iter()
            .map(|e| format!("{}{}", e.ort.id, e.art))
            .collect()
    };
    // Berufslisten sind dabei, Statistik nicht. Ohne id zählt vorläufig die Stelle.
    assert_eq!(arten(&|_| None), ["#1Notiz", "#6Jahrtag", "#7Konfirmation"]);
    // Von Hand aufgenommen oder ausgenommen.
    let von_hand = |o: &EintragOrt| match o.id.as_str() {
        "#2" => Some(true),
        "#1" => Some(false),
        _ => None,
    };
    assert_eq!(arten(&von_hand), ["#2Notiz", "#6Jahrtag", "#7Konfirmation"]);
}

#[test]
fn doppelte_id_bleibt_unterscheidbar() {
    let e = lesen(
        json!([{"n": 1, "text": "Gg. Muster"}]),
        json!([
            taufe(1, "", "Gg.", "Muster", ""),
            taufe(1, "", "Gg.", "Muster", "")
        ]),
    );
    assert_eq!((e[0].ort.id.as_str(), e[1].ort.id.as_str()), ("e-1", "#2"));
}

#[test]
fn bleistiftnummer_erkannt() {
    let art = |zeile: &str| {
        lesen(
            json!([{"n": 1, "text": zeile}]),
            json!([taufe(1, "12", "Gg.", "Muster", "")]),
        )[0]
        .nummer_art
    };
    assert_eq!(art("Gg. Muster 12"), NummerArt::Tinte);
    assert_eq!(art("Gg. Muster {blei:12}"), NummerArt::Bleistift);
    assert_eq!(art("Gg. Muster (○12)"), NummerArt::Eingekreist);
    assert_eq!(art("Gg. Muster 112"), NummerArt::Unbekannt);
}
