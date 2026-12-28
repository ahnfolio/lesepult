//! Prüft das Aufbereiten mit eigenen Eintragsarten: Es richtet sich nach der Bedeutung von Rollen
//! und Feldern, nicht nach ihren Namen. Erfundene Daten.

mod aufbereiten_hilfe;

use aufbereiten_hilfe::*;
use lesepult_kern::aufbereiten::KEINE_PERSON;
use lesepult_kern::aufbereiten::antworten::Ablage;
use lesepult_kern::aufbereiten::fassung::{Fassung, Frage, berechnen};
use lesepult_kern::aufbereiten::geschrieben::Herkunft;
use lesepult_kern::aufbereiten::haushalt::Wohnt;
use lesepult_kern::aufbereiten::regelwerk::KurzArt;
use lesepult_kern::eintragsarten::{
    Art, Arten, Aufbereiten, Feld, Feldbedeutung, Rolle, Rollenbedeutung, Wo, Wohntregel, vorlagen,
};
use serde_json::{Value, json};
use std::sync::Arc;

fn mit_arten(dazu: Vec<Art>) -> Ablage {
    let mut arten = Arten::mitgeliefert();
    arten.arten.extend(dazu);
    Ablage {
        arten: Arc::new(arten),
        ..ablage()
    }
}

fn kataster() -> Art {
    let mut alle = vorlagen().into_iter();
    alle.find(|a| a.schluessel == "Brandkataster").unwrap()
}

fn rechnen(e: Vec<Value>, a: &Ablage) -> Fassung {
    berechnen(&bestand(e), a, None, None)
}

/// Besitzer und Gebäude eines Hauses; der Zeilentext nennt alles.
fn brand(haus: &str, name: &str, gebaeude: &[(&str, &str)]) -> Value {
    let zeilen: Vec<Value> = gebaeude
        .iter()
        .enumerate()
        .map(|(i, (g, w))| json!({"id": format!("z-{i}"), "werte": {"f-gebaeude": g, "f-anschlag": w}}))
        .collect();
    let text: Vec<String> = gebaeude.iter().map(|(g, w)| format!("{g} {w}")).collect();
    json!({"art": "Brandkataster", "datum": "1805", "hausnummer": haus,
        "zeilentext": format!("{haus} Johann {name} Bauer {}", text.join(" ")),
        "personen": [{"id": "p-1", "rolle": "Besitzer", "vorname": "Johann", "name": name, "beruf": "Bauer"}],
        "listen": {"l-gebaeude": zeilen}})
}

fn rolle(name: &str, bedeutet: Option<Rollenbedeutung>) -> Rolle {
    Rolle {
        schluessel: name.into(),
        name: name.into(),
        bedeutet,
        ..Rolle::default()
    }
}

#[test]
fn brandkataster_wird_aufbereitet_und_fragt_nicht_nach_dem_wohnen() {
    let e = || vec![brand("12", "Muster", &[("Wohnhaus", "400 fl.")])];
    assert!(rechnen(e(), &ablage()).eintraege.is_empty(), "ohne die Art");

    let f = rechnen(e(), &mit_arten(vec![kataster()]));
    let [a] = f.eintraege.as_slice() else {
        panic!("{:?}", f.eintraege.len());
    };
    assert_eq!(a.hausnummer.wert.as_deref(), Some("12"));
    assert_eq!(a.datum.wert.as_deref(), Some("1805"));
    assert_eq!(a.personen[0].beruf.wert.as_deref(), Some("Bauer"));
    assert_eq!(a.personen[0].wohnt, Wohnt::Offen);
    assert_eq!(a.gebaeude[0].wert.as_deref(), Some("Wohnhaus"));
    let zeile = &a.geschrieben.listen[0];
    assert_eq!((zeile.id.as_str(), zeile.werte.len()), ("z-0", 2));
    assert_eq!(f.fragen, []);
    // Von Hand festgelegt, wird doch gefragt.
    let mut art = kataster();
    art.rollen[0].wohnt = Wohntregel::Fragen;
    let f = rechnen(e(), &mit_arten(vec![art]));
    assert!(matches!(f.fragen.as_slice(), [Frage::Rolle(_)]));
}

#[test]
fn wer_nur_wie_ueblich_besitzt_wohnt_nicht_von_selbst_dort() {
    let mut art = kataster();
    art.rollen = vec![
        rolle("Eigner", Some(Rollenbedeutung::Besitzer)),
        rolle("Nachbar", None),
        rolle("Mieter", Some(Rollenbedeutung::Hauptperson)),
    ];
    let mut e = brand("12", "Muster", &[]);
    e["personen"] = json!([
        {"rolle": "Eigner", "vorname": "Johann", "name": "Muster"},
        {"rolle": "Nachbar", "vorname": "Adam", "name": "Beispiel"},
        {"rolle": "Mieter", "vorname": "Kilian", "name": "Probe"}]);
    let f = rechnen(vec![e], &mit_arten(vec![art]));
    let w: Vec<Wohnt> = f.eintraege[0].personen.iter().map(|p| p.wohnt).collect();
    assert_eq!(w, [Wohnt::Offen, Wohnt::Offen, Wohnt::Ja]);
}

#[test]
fn derselbe_besitzer_ist_auch_der_vater_im_selben_haus() {
    let e = vec![
        brand("12", "Muster", &[]),
        taufe("1807-01-02", "12", "Johann", "Muster", "Bauer"),
    ];
    let f = rechnen(e, &mit_arten(vec![kataster()]));
    assert!(f.menschen.iter().any(|m| m.nennungen.len() == 2));
}

#[test]
fn nie_bleibt_draussen_und_nur_mit_person_und_haus_braucht_beides() {
    let art = |aufbereiten| Art {
        aufbereiten,
        ..kataster()
    };
    let e = || {
        let mut ohne = brand("", "Beispiel", &[]);
        ohne["hausnummer"] = Value::Null;
        vec![brand("12", "Muster", &[]), ohne]
    };
    let zahl = |a| rechnen(e(), &mit_arten(vec![art(a)])).eintraege.len();
    assert_eq!(zahl(Aufbereiten::Immer), 2);
    assert_eq!(zahl(Aufbereiten::MitPersonUndHaus), 1);
    assert_eq!(zahl(Aufbereiten::Nie), 0);
}

#[test]
fn eigene_rolle_mit_der_bedeutung_vater_wirkt_wie_vater() {
    let mut arten = Arten::mitgeliefert();
    let t = arten.arten.iter_mut().find(|a| a.schluessel == "Taufe");
    let t = t.unwrap();
    t.rollen.push(Rolle {
        name: "Kindsvater".into(),
        ..rolle("Erzeuger", Some(Rollenbedeutung::Vater))
    });
    let a = Ablage {
        arten: Arc::new(arten),
        ..ablage()
    };
    let mut e = taufe("1807-01-02", "12", "Johann", "Muster", "Bauer");
    e["personen"][0]["rolle"] = json!("Erzeuger");
    let f = rechnen(vec![e], &a);
    let [vater, kind] = f.eintraege[0].personen.as_slice() else {
        panic!()
    };
    assert_eq!(vater.wohnt, Wohnt::Ja);
    assert_eq!(vater.ort.rolle, "Erzeuger");
    assert_eq!(vater.geschrieben.rolle_name, "Kindsvater");
    // Das Kind heißt nach dem Vater.
    assert_eq!(kind.name.wert.as_deref(), Some("Muster"));
}

#[test]
fn beruf_und_haus_kommen_aus_dem_feld_mit_dieser_bedeutung() {
    let feld = |k: &str, wo, bedeutet| Feld {
        schluessel: k.into(),
        name: k.into(),
        wo,
        bedeutet: Some(bedeutet),
        ..Feld::default()
    };
    let art = Art {
        schluessel: "Steuerliste".into(),
        name: "Steuerliste".into(),
        rollen: vec![rolle("Zahler", Some(Rollenbedeutung::Besitzer))],
        felder: vec![
            feld("f-1", Wo::Eintrag, Feldbedeutung::Haus),
            feld("f-2", Wo::Person, Feldbedeutung::Beruf),
        ],
        ..Art::default()
    };
    let e = json!({"art": "Steuerliste", "datum": "", "hausnummer": Value::Null,
        "werte": {"f-1": "7"}, "zeilentext": "7 Johann Muster Häcker",
        "personen": [{"rolle": "Zahler", "vorname": "Johann", "name": "Muster",
            "beruf": "bleibt liegen", "werte": {"f-2": "Häcker"}}]});
    let f = rechnen(vec![e], &mit_arten(vec![art]));
    let a = &f.eintraege[0];
    assert_eq!(a.hausnummer.wert.as_deref(), Some("7"));
    assert_eq!(a.personen[0].beruf.wert.as_deref(), Some("Häcker"));
    assert!(a.geschrieben.werte.is_empty() && a.personen[0].geschrieben.werte.is_empty());
}

#[test]
fn abkuerzung_bei_gebaeuden_gilt_ueberall_oder_an_einer_stelle() {
    let e = || {
        vec![
            brand(
                "12",
                "Muster",
                &[("Nebengeb.", "50 fl."), ("Scheune", "60 fl.")],
            ),
            brand("13", "Beispiel", &[("Nebengeb.", "40 fl.")]),
        ]
    };
    let mut a = mit_arten(vec![kataster()]);
    let f = rechnen(e(), &a);
    let [
        Frage::Abkuerzung {
            art, kurz, orte, ..
        },
    ] = f.fragen.as_slice()
    else {
        panic!("{:?}", f.fragen);
    };
    assert_eq!(
        (*art, kurz.as_str(), orte.len()),
        (KurzArt::Gebaeude, "Nebengeb.", 2)
    );
    assert!(orte.iter().all(|o| o.platz >= KEINE_PERSON));

    // Eine Antwort nur für diese Stelle gilt auch, wenn davor ein Gebäude dazukommt.
    let wo = orte[0].rolle.clone();
    antworten(
        &mut a,
        "e-1",
        Some((KEINE_PERSON + 5, &wo)),
        "gebaeude",
        "Nebenbau",
        "Nebengeb.",
    );
    a.regeln
        .abkuerzungen_gebaeude
        .insert("Nebengeb.".into(), vec!["Nebengebäude".into()]);
    let f = rechnen(e(), &a);
    let wert = |i: usize| f.eintraege[i].gebaeude[0].wert.clone().unwrap();
    assert_eq!(
        (wert(0).as_str(), wert(1).as_str()),
        ("Nebenbau", "Nebengebäude")
    );
    assert_eq!(f.fragen, []);
}

#[test]
fn gaensefuesschen_wiederholen_die_listenzeile_darueber() {
    let mut e = brand("12", "Muster", &[("Scheune", "50 fl."), ("〃", "60 fl.")]);
    e["zeilentext"] = json!("12 Johann Muster Bauer Scheune 50 fl. 〃 60 fl.");
    let f = rechnen(vec![e], &mit_arten(vec![kataster()]));
    let (_, a) = &f.eintraege[0].geschrieben.gebaeude[1];
    assert_eq!(
        (a.text.as_str(), a.herkunft),
        ("Scheune", Herkunft::AusZeileDarueber)
    );
}

#[test]
fn ungelesene_kurzschrift_bleibt_auch_in_eigenen_feldern_verdeckt() {
    let mut e = brand("12", "Muster", &[("⟨stall⟩", "50 fl.")]);
    e["zeilentext"] = json!("12 Johann Muster Bauer ⟨stall⟩ 50 fl.");
    let f = rechnen(vec![e], &mit_arten(vec![kataster()]));
    let (_, a) = &f.eintraege[0].geschrieben.gebaeude[0];
    assert_eq!((a.text.as_str(), a.herkunft), ("", Herkunft::Ungelesen));
}
