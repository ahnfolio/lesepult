//! Prüft Zählung, erschlossene Häuser, Namenshilfe und wer im Haus wohnt. Erfundene Daten; die
//! Projektdatei der Ortsgeschichte entsteht im `tempfile`-Ordner.

mod aufbereiten_hilfe;

use aufbereiten_hilfe::*;
use lesepult_kern::aufbereiten::besitzer::{Besitzerbestand, aus_projektdatei};
use lesepult_kern::aufbereiten::erschliessen::haus_erschliessen;
use lesepult_kern::aufbereiten::fassung::{Aufbereitet, berechnen};
use lesepult_kern::aufbereiten::gemeint::Sicherheit;
use lesepult_kern::aufbereiten::namen::familiennamen;
use lesepult_kern::aufbereiten::namenshilfe::{fuer_stelle, namenshilfe};
use lesepult_kern::aufbereiten::regelwerk::Regelwerk;
use lesepult_kern::aufbereiten::zaehlung::urteil;
use lesepult_kern::seite::Seite;
use lesepult_kern::unsicher::{stelle_aufloesen, stelle_mit_hausgeschichte};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn paare(v: &[(u32, &str)]) -> Vec<(String, String)> {
    v.iter()
        .map(|(n, w)| (n.to_string(), (*w).to_owned()))
        .collect()
}

/// Bestand, in dem Haus 200+i nach Zählung A „Aname“ und nach B „Bname“ gehört.
fn zwei_zaehlungen() -> Besitzerbestand {
    let mut zeilen = Vec::new();
    for i in 200..230 {
        zeilen.push((
            "Zählung 1796",
            i.to_string(),
            "Ahorner",
            "Kataster",
            Some(1800),
        ));
        zeilen.push((
            "Zählung 1817",
            i.to_string(),
            "Birkner",
            "Kataster",
            Some(1820),
        ));
    }
    let (_t, pfad) = projektdatei(&zeilen);
    aus_projektdatei(&pfad).unwrap()
}

fn eine(eintraege: Vec<Value>, b: Option<&Besitzerbestand>) -> Vec<Aufbereitet> {
    berechnen(&bestand(eintraege), &ablage(), b, None).eintraege
}

#[test]
fn bis_179_ist_klar() {
    let e = eine(
        vec![
            taufe("1808-03-01", "114", "Mich.", "Muster", "Müller"),
            taufe("1820-03-01", "179", "Mich.", "Muster", "Müller"),
            taufe("", "12", "Mich.", "Muster", "Müller"),
        ],
        None,
    );
    let z: Vec<_> = e
        .iter()
        .map(|e| (e.zaehlung.wert.as_deref().unwrap(), e.zaehlung.sicherheit))
        .collect();
    assert_eq!(
        z,
        [
            ("Zählung 1796", Sicherheit::Klar),
            ("Zählung 1817", Sicherheit::Klar),
            ("Zählung 1796", Sicherheit::Klar),
        ]
    );
}

#[test]
fn ueber_179_ohne_projektdatei_fragt() {
    let e = eine(
        vec![taufe("1808-03-01", "205", "Mich.", "Muster", "")],
        None,
    );
    assert_eq!(
        (e[0].zaehlung.wert.as_deref(), e[0].zaehlung.sicherheit),
        (None, Sicherheit::Fragen)
    );
}

#[test]
fn deutliche_treffer_schlagen_vor() {
    let b = zwei_zaehlungen();
    let r = Regelwerk::vorgabe_zellingen();
    let namen = |a: u32, bb: u32, fremd: u32| -> Vec<(String, String)> {
        let mut v = Vec::new();
        for i in 0..a + bb + fremd {
            v.push((
                200 + i,
                if i < a {
                    "Ahorner"
                } else if i < a + bb {
                    "Birkner"
                } else {
                    "Fremd"
                },
            ));
        }
        paare(&v)
    };
    let u = urteil(&namen(9, 2, 1), Some(&b), &r);
    assert_eq!(
        (u.vorschlag.as_deref(), u.geprueft),
        (Some("Zählung 1796"), 12)
    );
    assert_eq!(
        u.treffer,
        [
            ("Zählung 1796".to_owned(), 9),
            ("Zählung 1817".to_owned(), 2)
        ]
    );
    // Knapp, zu wenige oder bis 179: kein Vorschlag.
    assert_eq!(urteil(&namen(6, 4, 0), Some(&b), &r).vorschlag, None);
    assert_eq!(urteil(&namen(9, 0, 0), Some(&b), &r).vorschlag, None);
    let klein: Vec<_> = (100..120).map(|i| (i, "Ahorner")).collect();
    assert_eq!(urteil(&paare(&klein), Some(&b), &r).geprueft, 0);
    assert_eq!(urteil(&namen(12, 0, 0), None, &r).vorschlag, None);

    // In der Fassung: vorgeschlagen, vermutet, gefragt.
    let e = eine(
        (0..12)
            .map(|i| taufe("1808", &(200 + i).to_string(), "Gg.", "Ahorner", ""))
            .collect(),
        Some(&b),
    );
    let z = &e[0].zaehlung;
    assert_eq!(
        (z.wert.as_deref(), z.sicherheit, z.vermutet),
        (Some("Zählung 1796"), Sicherheit::Fragen, true)
    );
}

#[test]
fn antwort_zur_gruppe_gilt() {
    let mut a = ablage();
    a.regeln
        .zaehlung_je_gruppe
        .insert("V/1800/tinte".into(), "Zählung 1817".into());
    let mut blei = taufe("1808", "206", "Gg.", "Muster", "");
    blei["zeilentext"] = json!("Gg. Muster {blei:206}");
    let f = berechnen(
        &bestand(vec![taufe("1808", "205", "Gg.", "Muster", ""), blei]),
        &a,
        None,
        None,
    );
    let z = |i: usize| {
        (
            f.eintraege[i].zaehlung.wert.as_deref(),
            f.eintraege[i].zaehlung.sicherheit,
        )
    };
    assert_eq!(z(0), (Some("Zählung 1817"), Sicherheit::Klar));
    assert!(f.eintraege[0].zaehlung.vermutet);
    // Mit Bleistift geschriebene Nummern sind eine eigene Gruppe.
    assert_eq!(z(1), (None, Sicherheit::Fragen));
}

#[test]
fn projektdatei_nur_gelesen() {
    let (_t, pfad) = projektdatei(&[(
        "Zählung 1796",
        "12".into(),
        "Muster",
        "Kataster",
        Some(1800),
    )]);
    let vorher = (
        std::fs::read(&pfad).unwrap(),
        pfad.metadata().unwrap().modified().unwrap(),
    );
    let b = aus_projektdatei(&pfad).unwrap();
    assert!(b.passt("Zählung 1796", "12", "Mustter"));
    assert!(!b.passt("Zählung 1817", "12", "Muster"));
    assert_eq!(
        vorher,
        (
            std::fs::read(&pfad).unwrap(),
            pfad.metadata().unwrap().modified().unwrap()
        )
    );
    assert_eq!(
        std::fs::read_dir(pfad.parent().unwrap()).unwrap().count(),
        1
    );

    std::fs::write(&pfad, "keine Datenbank").unwrap();
    assert!(aus_projektdatei(&pfad).is_err());
    let leer = pfad.with_file_name("leer");
    rusqlite::Connection::open(&leer)
        .unwrap()
        .execute_batch("CREATE TABLE x (y)")
        .unwrap();
    assert!(
        aus_projektdatei(&leer)
            .unwrap_err()
            .contains("Hausgeschichte")
    );
    let fehlt = pfad.with_file_name("fehlt");
    assert!(aus_projektdatei(&fehlt).is_err() && !fehlt.exists());
}

#[test]
fn zweitschrift_ist_kein_zweiter_beleg() {
    let zeile = |quelle| {
        (
            "Zählung 1796",
            "12".to_owned(),
            "Muster",
            quelle,
            Some(1800),
        )
    };
    let (_t, pfad) = projektdatei(&[zeile("Kataster"), zeile("Kataster, Zweitschrift")]);
    let namen = || {
        aus_projektdatei(&pfad)
            .unwrap()
            .namen("Zählung 1796", "12")
            .to_vec()
    };
    assert_eq!(namen().len(), 2);
    rusqlite::Connection::open(&pfad)
        .unwrap()
        .execute_batch(
            "UPDATE sources SET abschrift_von = (SELECT id FROM sources WHERE titel = 'Kataster')
             WHERE titel = 'Kataster, Zweitschrift'",
        )
        .unwrap();
    let n = namen();
    assert_eq!(n.len(), 1);
    assert_eq!(n[0].quelle, "Kataster");
}

#[test]
fn unbekannter_schemastand_wird_gemeldet() {
    let (_t, pfad) = projektdatei(&[]);
    for (stand, hinweis) in [(9, "Lesepult aktualisieren"), (4, "einmal öffnen")] {
        rusqlite::Connection::open(&pfad)
            .unwrap()
            .pragma_update(None, "user_version", stand)
            .unwrap();
        let fehler = aus_projektdatei(&pfad).unwrap_err();
        assert!(fehler.contains(hinweis), "{fehler}");
    }
}

/// Ein neueres Schema sagt selbst, ab welchem Stand man es versteht.
#[test]
fn neueres_schema_nur_wenn_es_lesbar_ist() {
    let (_t, pfad) = projektdatei(&[(Z, "114".into(), "Günter", "Kataster", Some(1801))]);
    let c = auf_schema_8(&pfad);
    let namen = || aus_projektdatei(&pfad).map(|b| b.namen(Z, "114").len());
    assert_eq!(namen(), Ok(1));
    // Hausgeschichte 0.8.0 schreibt Schema 10.
    c.pragma_update(None, "user_version", 10).unwrap();
    let setzen = |n: i64| {
        c.execute("UPDATE projekt_angaben SET lesbar_ab = ?1", [n])
            .unwrap();
    };
    setzen(8);
    assert_eq!(namen(), Ok(1));
    setzen(9);
    let fehler = namen().unwrap_err();
    assert!(fehler.contains("Lesepult aktualisieren"), "{fehler}");
    // Lesbar, sagt sie, aber eine nötige Tabelle fehlt.
    setzen(8);
    c.execute_batch("DROP TABLE personen_verlauf").unwrap();
    assert!(namen().is_err());
}

const Z: &str = "Zählung 1796";

/// Häuser, die für den ersten Eintrag gefunden werden, mit „schwach“.
fn funde(eintraege: Vec<Value>) -> Vec<(String, bool)> {
    eine(eintraege, None)[0]
        .hausfunde
        .iter()
        .map(|f| (f.haus.clone(), f.schwach))
        .collect()
}

fn ohne(jahr: &str) -> Value {
    taufe(jahr, "", "Mich.", "Muster", "Häcker")
}

#[test]
fn geschwister_ergibt_haus() {
    let e = eine(
        vec![
            ohne("1808-03-01"),
            taufe("1811", "114", "Michael", "Muster", "Häcker"),
        ],
        None,
    );
    let f = &e[0].hausfunde[0];
    assert_eq!(
        (f.haus.as_str(), f.zaehlung.as_str(), f.schwach),
        ("114", "Zählung 1796", false)
    );
    assert_eq!(f.orte, [e[1].geschrieben.ort.clone()]);
    // Vorgeschlagen, nicht übernommen.
    let h = &e[0].hausnummer;
    assert_eq!(
        (h.wert.as_deref(), h.sicherheit, h.vermutet),
        (Some("114"), Sicherheit::Fragen, true)
    );
}

#[test]
fn nur_name_ist_schwach() {
    let e = vec![ohne("1808"), taufe("1811", "114", "Michael", "Muster", "")];
    assert_eq!(funde(e.clone()), [("114".into(), true)]);
    // Ohne Vorauswahl.
    assert_eq!(eine(e, None)[0].hausnummer.wert, None);
}

#[test]
fn andere_schreibweise_findet_das_haus_auch() {
    let mustter = |haus| taufe("1811", haus, "Michael", "Mustter", "Häcker");
    let f = berechnen(
        &bestand(vec![ohne("1808"), mustter("114")]),
        &ablage(),
        None,
        None,
    );
    let e = &f.eintraege;
    assert_eq!(e[0].hausfunde[0].haus, "114");
    // Vorgeschlagen, nicht übernommen, und der Name bleibt, wie er dasteht.
    assert_eq!(e[0].hausnummer.sicherheit, Sicherheit::Fragen);
    assert_eq!(e[1].personen[0].name.wert.as_deref(), Some("Mustter"));
    assert_eq!(f.fragen.len(), 1, "nur das Haus: {:?}", f.fragen);
    assert_eq!(f.schreibweisen.len(), 1);
}

#[test]
fn haecker_und_bauer_passen() {
    assert_eq!(
        funde(vec![
            ohne("1808"),
            taufe("1811", "114", "Mich.", "Muster", "Bauer")
        ]),
        [("114".into(), false)]
    );
    assert!(
        funde(vec![
            ohne("1808"),
            taufe("1811", "114", "Mich.", "Muster", "Schmied")
        ])
        .is_empty()
    );
}

#[test]
fn andere_mutter_widerspricht() {
    let mut a = ohne("1808");
    mutter(&mut a, "Eva");
    let mut b = taufe("1811", "114", "Mich.", "Muster", "Häcker");
    mutter(&mut b, "Anna");
    assert!(funde(vec![a.clone(), b.clone()]).is_empty());
    b["personen"][1]["vorname"] = json!("Eva");
    assert_eq!(funde(vec![a, b]), [("114".into(), false)]);
}

#[test]
fn zu_grosser_abstand() {
    let t = |j: &str| taufe(j, "114", "Mich.", "Muster", "Häcker");
    assert!(funde(vec![ohne("1800"), t("1811")]).is_empty());
    assert_eq!(funde(vec![ohne("1801"), t("1811")]).len(), 1);
    // Ohne Jahr lässt sich nichts sagen.
    assert!(funde(vec![ohne(""), t("1811")]).is_empty());
}

#[test]
fn vermutung_traegt_keine_vermutung() {
    let b = bestand(vec![
        ohne("1800"),
        ohne("1808"),
        taufe("1816", "114", "Mich.", "Muster", "Häcker"),
    ]);
    let mut a = ablage();
    antworten(&mut a, "e-2", None, "hausnummer", "114", "");
    let f = berechnen(&b, &a, None, None);
    let h = &f.eintraege[1].hausnummer;
    assert_eq!(
        (h.wert.as_deref(), h.sicherheit, h.vermutet),
        (Some("114"), Sicherheit::Klar, true)
    );
    assert_eq!(
        f.eintraege[1].zaehlung.wert.as_deref(),
        Some("Zählung 1796")
    );
    // 1800 liegt nur an der Vermutung von 1808 nah genug.
    assert!(f.eintraege[0].hausfunde.is_empty());
}

#[test]
fn unsichere_nummer_traegt_keine_vermutung() {
    assert!(
        funde(vec![
            ohne("1808"),
            taufe("1811", "[?114]", "Mich.", "Muster", "Häcker")
        ])
        .is_empty()
    );
}

#[test]
fn zwei_haeuser_ohne_entscheidung() {
    let t = |j: &str, h: &str| taufe(j, h, "Mich.", "Muster", "Häcker");
    let e = vec![ohne("1808"), t("1806", "110"), t("1811", "114")];
    assert_eq!(funde(e.clone()).len(), 2);
    assert_eq!(eine(e, None)[0].hausnummer.wert, None);
    // Davor und danach dasselbe Haus: dieses.
    let e = vec![
        ohne("1808"),
        t("1801", "110"),
        t("1806", "114"),
        t("1811", "114"),
    ];
    assert_eq!(funde(e), [("114".into(), false)]);
}

#[test]
fn pate_erbt_kein_haus() {
    let mut a = ohne("1808");
    a["personen"][0]["rolle"] = json!("Pate");
    let e = eine(
        vec![a, taufe("1811", "114", "Mich.", "Muster", "Häcker")],
        None,
    );
    assert!(e[0].hausfunde.is_empty());
    // Und ein Pate belegt keins.
    let mut p = taufe("1811", "114", "Mich.", "Muster", "Häcker");
    p["personen"][0]["rolle"] = json!("Pate");
    assert!(funde(vec![ohne("1808"), p]).is_empty());
    let r = Regelwerk::vorgabe_zellingen();
    assert!(
        haus_erschliessen(&e[1], &[&e[1]], &r, &[]).is_empty(),
        "nie aus sich selbst"
    );
}

/// Namen, die zum Vater des einzigen Eintrags genannt werden.
fn hilfe(e: Value) -> Vec<String> {
    let (_t, pfad) = projektdatei(&[
        (
            "Zählung 1796",
            "114".into(),
            "Günter",
            "Brandkataster",
            Some(1817),
        ),
        (
            "Zählung 1796",
            "114".into(),
            "Günter",
            "Brandkataster",
            Some(1801),
        ),
        (
            "Zählung 1796",
            "115".into(),
            "Anders",
            "Brandkataster",
            Some(1801),
        ),
    ]);
    let b = aus_projektdatei(&pfad).unwrap();
    let e = eine(vec![e], Some(&b));
    namenshilfe(&e[0], 0, &b)
        .into_iter()
        .map(|h| {
            format!(
                "{} ({}, {:?}–{:?})",
                h.name,
                h.quelle,
                h.von.unwrap(),
                h.bis.unwrap()
            )
        })
        .collect()
}

#[test]
fn hilfe_nur_bei_unsicherem_namen() {
    assert_eq!(
        hilfe(taufe("1808", "114", "Mich.", "[?Güntter]", "")),
        ["Günter (Brandkataster, 1801–1817)"]
    );
    assert_eq!(hilfe(taufe("1808", "114", "Mich.", "[?]", "")).len(), 1);
    assert!(hilfe(taufe("1808", "114", "Mich.", "Güntter", "")).is_empty());
}

#[test]
fn hilfe_nie_bei_kurzschrift() {
    let mut e = taufe("1808", "114", "Mich.", "Güntter", "");
    e["zeilentext"] = json!("Mich. ⟨Güntter⟩ 114");
    assert!(hilfe(e).is_empty());
}

#[test]
fn hilfe_nie_bei_vermutetem_haus() {
    assert!(hilfe(taufe("1808", "", "Mich.", "[?Güntter]", "")).is_empty());
    assert!(hilfe(taufe("1808", "[?114]", "Mich.", "[?Güntter]", "")).is_empty());
}

#[test]
fn hilfe_nie_fuer_paten() {
    let mut e = taufe("1808", "114", "Mich.", "[?Güntter]", "");
    e["personen"][0]["rolle"] = json!("Pate");
    assert!(hilfe(e).is_empty());
}

#[test]
fn name_mit_hilfe_traegt_keine_regel() {
    let b = bestand(vec![
        ohne("1808"),
        taufe("1811", "114", "Mich.", "[?Musster]", "Häcker"),
    ]);
    let mut a = ablage();
    antworten(
        &mut a,
        "e-2",
        Some((0, "Vater")),
        "name",
        "Muster",
        "Musster",
    );
    a.seiten.values_mut().next().unwrap().antworten[0].namenshilfe = true;
    let f = berechnen(&b, &a, None, None);
    let n = &f.eintraege[1].personen[0].name;
    assert_eq!((n.wert.as_deref(), n.namenshilfe), (Some("Muster"), true));
    assert!(f.eintraege[0].hausfunde.is_empty());
}

#[test]
fn hilfe_nie_bei_bestaetigter_vermutung() {
    let (_t, pfad) = projektdatei(&[(
        "Zählung 1796",
        "114".into(),
        "Günter",
        "Kataster",
        Some(1801),
    )]);
    let b = aus_projektdatei(&pfad).unwrap();
    let hilfen = |haus: &str| {
        let mut a = ablage();
        antworten(&mut a, "e-1", None, "hausnummer", "114", haus);
        let e = bestand(vec![taufe("1808", haus, "Mich.", "[?Güntter]", "")]);
        let f = berechnen(&e, &a, Some(&b), None);
        assert_eq!(f.eintraege[0].hausnummer.wert.as_deref(), Some("114"));
        namenshilfe(&f.eintraege[0], 0, &b).len()
    };
    assert_eq!((hilfen("114"), hilfen("")), (1, 0));
}

// ---------- Namenshilfe an einer Stelle der Abschrift („Prüfen“) ----------

/// Seite mit einer Zeile `text`, ihren unsicheren Stellen und einem Vater mit dem Namen `name`.
fn seite_mit_stelle(text: &str, stellen: &[&str], name: &str) -> Seite {
    let u: Vec<Value> = stellen
        .iter()
        .map(|s| json!({"stelle": s, "x": 0.3, "lesarten": ["Güntter"]}))
        .collect();
    let v = json!({
        "zeilen": [{"n": 1, "text": text, "unsicher": u}],
        "eintraege": [{"id": "e-1", "art": "Taufe", "datum": "1808", "hausnummer": "114", "zeilen": [1],
            "personen": [{"rolle": "Vater", "vorname": "Mich.", "name": name}]}],
    });
    Seite::aus_bytes(v.to_string().as_bytes()).unwrap()
}

fn hilfe_an_stelle(s: &Seite, k: usize) -> Vec<String> {
    let (_t, pfad) = projektdatei(&[(
        "Zählung 1796",
        "114".into(),
        "Günter",
        "Brandkataster",
        Some(1801),
    )]);
    let b = aus_projektdatei(&pfad).unwrap();
    let alle = BTreeMap::from([(SEITE.to_owned(), s.clone())]);
    let f = berechnen(&alle, &ablage(), Some(&b), None);
    fuer_stelle(&f.eintraege, SEITE, s, 0, k, &b)
        .map(|h| {
            assert_eq!(h.haus, "114");
            h.namen.into_iter().map(|n| n.name).collect()
        })
        .unwrap_or_default()
}

#[test]
fn hilfe_an_der_stelle_des_namens() {
    let s = seite_mit_stelle(
        "[?Mich.] [?Güntter] 114",
        &["[?Mich.]", "[?Güntter]"],
        "[?Güntter]",
    );
    assert!(hilfe_an_stelle(&s, 0).is_empty(), "der Vorname nicht");
    assert_eq!(hilfe_an_stelle(&s, 1), ["Günter"]);
    let s = seite_mit_stelle("Mich. [?] 114", &["[?]"], "[?]");
    assert_eq!(hilfe_an_stelle(&s, 0), ["Günter"]);
}

#[test]
fn hilfe_nicht_wo_die_stelle_mehrdeutig_ist() {
    // Nur ein Teil des Namens ist unsicher: Ein ganzer Name passt dort nicht hinein.
    let s = seite_mit_stelle("Mich. [?Günt]ter 114", &["[?Günt]"], "[?Günt]ter");
    assert!(hilfe_an_stelle(&s, 0).is_empty());
    // Zwei unlesbare Stellen: welche der Name ist, steht nirgends.
    let s = seite_mit_stelle("Mich. [?] [?] 114", &["[?]", "[?]"], "[?]");
    assert!(hilfe_an_stelle(&s, 0).is_empty());
    // Kurzschrift liest nur ein Mensch.
    let s = seite_mit_stelle("Mich. [?⟨Güntter⟩] 114", &["[?⟨Güntter⟩]"], "[?Güntter]");
    assert!(hilfe_an_stelle(&s, 0).is_empty());
}

#[test]
fn mit_der_hausgeschichte_gelesen_bleibt_vermerkt() {
    let mut s = seite_mit_stelle("Mich. [?Güntter] 114", &["[?Güntter]"], "[?Güntter]");
    assert!(stelle_mit_hausgeschichte(&mut s, 0, 0, "Günter"));
    let z = s.zeile(0).unwrap();
    assert_eq!(z["text"], "Mich. Günter 114");
    assert_eq!(z["aufgeloest"][0]["lesung"], "Günter");
    assert_eq!(z["aufgeloest"][0]["namenshilfe"], true);
    let alle = BTreeMap::from([(SEITE.to_owned(), s)]);
    let f = berechnen(&alle, &ablage(), None, None);
    let p = &f.eintraege[0].personen;
    assert_eq!(p[0].name.wert.as_deref(), Some("Günter"));
    assert!(p[0].name.namenshilfe && !p[0].vorname.namenshilfe);
    assert!(p[1].name.namenshilfe, "auch das Kind trägt den Vermerk");
    // Nie Grundlage für eine Namensgruppe.
    let gelesen = f.eintraege[0].geschrieben.clone();
    let mut anderer = gelesen.clone();
    anderer.personen[0].name.text = "Güntter".into();
    anderer.personen[0].name.namenshilfe = false;
    assert!(familiennamen(&[gelesen, anderer], &Regelwerk::vorgabe_zellingen()).is_empty());
}

#[test]
fn ohne_hausgeschichte_gelesen_ohne_vermerk() {
    let mut s = seite_mit_stelle("Mich. [?Güntter] 114", &["[?Güntter]"], "[?Güntter]");
    assert!(stelle_aufloesen(&mut s, 0, 0, "Günter", "Prüfer"));
    assert!(
        s.zeile(0).unwrap()["aufgeloest"][0]
            .get("namenshilfe")
            .is_none()
    );
    let alle = BTreeMap::from([(SEITE.to_owned(), s)]);
    let f = berechnen(&alle, &ablage(), None, None);
    assert!(!f.eintraege[0].personen[0].name.namenshilfe);
}
