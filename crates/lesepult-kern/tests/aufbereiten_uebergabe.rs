//! Prüft Kennungen und Übergabedatei (`docs/uebergabe-format.md`). Nur erfundene Daten.

mod aufbereiten_hilfe;

use aufbereiten_hilfe::*;
use lesepult_kern::aufbereiten::antworten::Ablage;
use lesepult_kern::aufbereiten::fassung::{Fassung, berechnen};
use lesepult_kern::aufbereiten::kennungen::{Kennungen, Zuordnung};
use lesepult_kern::aufbereiten::regelwerk::{Genannt, Gruppenantwort, Hausverweis};
use lesepult_kern::aufbereiten::uebergabe::{
    Auftrag, Ziel, dateiname, inhalt, kennungen_laden, nennung_beantworten, pruefsumme, uebergeben,
    vorschau, zahlen,
};
use lesepult_kern::aufbereiten::{EintragOrt, PersonOrt};
use lesepult_kern::ort::{Projekt, projekt_aus_ordner};
use lesepult_kern::seite::Seite;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

const FRIST: Duration = Duration::from_secs(5);
const ZEIT: &str = "20270110-140500";
const S2: &str = "V/SAM_9002.json";

fn zaehler() -> impl FnMut() -> String {
    let mut n = 0u32;
    move || {
        n += 1;
        format!("{n:032x}")
    }
}

fn fassung(b: &BTreeMap<String, Seite>, a: &Ablage) -> Fassung {
    berechnen(b, a, None, None)
}

fn auftrag<'a>(f: &'a Fassung, a: &'a Ablage) -> Auftrag<'a> {
    Auftrag {
        fassung: f,
        regeln: &a.regeln,
        arten: &a.arten,
        besitzer: None,
        titel: "Musterdorf",
        umfang: None,
        gelesen: f_seiten(f),
        nicht_gelesen: &[],
    }
}

/// Alle Seiten, auf denen ein Eintrag steht.
fn f_seiten(f: &Fassung) -> &'static [String] {
    let v: Vec<String> = f
        .eintraege
        .iter()
        .map(|e| e.geschrieben.ort.rel.clone())
        .collect();
    v.leak()
}

/// Ordnet Kennungen zu und liefert den Inhalt.
fn neu(k: &mut Kennungen, b: &BTreeMap<String, Seite>, a: &Ablage) -> Value {
    let f = fassung(b, a);
    let x = auftrag(&f, a);
    let z = k.zuordnen(&f, &[], &mut || uuid()).unwrap();
    inhalt(&x, k, &z)
}

fn uuid() -> String {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(1000);
    format!("{:032x}", N.fetch_add(1, Ordering::SeqCst))
}

fn einzeln(b: &BTreeMap<String, Seite>, a: &Ablage) -> Value {
    neu(&mut Kennungen::default(), b, a)
}

fn genannt(id: &str, platz: usize, rolle: &str, geschrieben: &str) -> Genannt {
    Genannt {
        ort: PersonOrt {
            eintrag: EintragOrt {
                rel: SEITE.into(),
                id: id.into(),
            },
            platz,
            rolle: rolle.into(),
        },
        geschrieben: geschrieben.into(),
    }
}

fn person<'a>(i: &'a Value, eintrag: usize, rolle: &str) -> &'a Value {
    i["eintraege"][eintrag]["personen"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["rolle"] == rolle)
        .unwrap()
}

fn gruende(v: &Value) -> Vec<(String, String)> {
    v["pruefen"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["feld"].as_str().unwrap().to_owned(),
                p["grund"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

fn schluessel(v: &Value) -> Vec<&str> {
    v.as_object().unwrap().keys().map(String::as_str).collect()
}

/// Prüfsumme und Feldliste genau wie im vereinbarten Beispiel.
#[test]
fn beispiel_wie_im_format() {
    let soll: Value = serde_json::from_str(include_str!("daten/uebergabe-beispiel.json")).unwrap();
    assert_eq!(pruefsumme(&soll["inhalt"]), soll["pruefsumme"]);

    let mut t = taufe("1808-03-01", "114", "Mich.", "Beispiel", "Müller");
    t["personen"]
        .as_array_mut()
        .unwrap()
        .insert(0, json!({"rolle": "Täufling", "vorname": "Eva"}));
    let ist = einzeln(&bestand(vec![t]), &ablage());
    let (si, e) = (&soll["inhalt"], &ist["eintraege"][0]);
    assert_eq!(schluessel(&ist), schluessel(si));
    let se = &si["eintraege"][0];
    assert_eq!(schluessel(e), schluessel(se));
    assert_eq!(e["haus"], se["haus"]);
    for (p, sp) in e["personen"]
        .as_array()
        .unwrap()
        .iter()
        .zip(se["personen"].as_array().unwrap())
    {
        assert_eq!(schluessel(p), schluessel(sp));
        let (mut p, mut sp) = (p.clone(), sp.clone());
        for v in [&mut p, &mut sp] {
            for k in ["kennung", "vater"] {
                v[k] = json!(v[k].is_string());
            }
        }
        assert_eq!(p, sp);
    }
    assert_eq!(
        person(&ist, 0, "Täufling")["vater"],
        person(&ist, 0, "Vater")["kennung"]
    );
    assert_eq!(
        ist["baende"],
        json!([{"band": "V", "von": 1808, "bis": 1808}])
    );
    assert_eq!(e["band"], "V");
    assert_eq!(e["seite"], "SAM_9001");
    assert_eq!(e["zeilen"], json!([1]));
}

#[test]
fn pruefsumme_maskiert_nur_das_noetige() {
    // Nachgerechnet mit json.dumps(sort_keys, separators=(",", ":"), ensure_ascii=False).
    let v = json!({"b": "Ä/\"\\\n\u{1}\u{7f}", "a": [1, null, true]});
    assert_eq!(
        pruefsumme(&v),
        "232ac9666f8be4517a0440eab6b4388b451ee5c21b31528e945a5f9d0ed89475"
    );
}

#[test]
fn kein_wortlaut() {
    let mut t = taufe("1808-03-01", "114", "Mich.", "Beispiel", "Müller");
    t["zeilentext"] = json!("GEHEIMTEXT Mich. Beispiel Müller 114");
    t["bemerkung"] = json!("GEHEIMTEXT");
    t["ursache"] = json!("GEHEIMTEXT");
    t["personen"][0]["bezeichnung"] = json!("GEHEIMTEXT");
    t["personen"][0]["bemerkung"] = json!("GEHEIMTEXT");
    t["personen"][0]["alter"] = json!("GEHEIMTEXT");
    let i = einzeln(&bestand(vec![t]), &ablage());
    assert_eq!(person(&i, 0, "Vater")["vorname"], "Michael");
    assert!(!i.to_string().contains("GEHEIM"));
}

#[test]
fn kurzschrift_nicht_uebergeben() {
    let mut t = taufe("1808-03-01", "114", "Mich.", "Beispiel", "Müller");
    t["zeilentext"] = json!("Mich. ⟨Beispiel⟩ Müller 114");
    let i = einzeln(&bestand(vec![t]), &ablage());
    let p = person(&i, 0, "Vater");
    assert_eq!(p["name"], Value::Null);
    assert_eq!(p["geschrieben"], "Mich.");
    assert_eq!(
        gruende(p),
        [("name".into(), "Kurzschrift, noch nicht gelesen".into())]
    );
    assert!(!i.to_string().contains("Beispiel"));
}

#[test]
fn vermutetes_haus_gekennzeichnet() {
    let b = bestand(vec![
        taufe("1808-03-01", "114", "Mich.", "Beispiel", "Müller"),
        taufe("1809-03-01", "", "Mich.", "Beispiel", "Müller"),
    ]);
    let i = einzeln(&b, &ablage());
    let h = &i["eintraege"][1]["haus"];
    assert_eq!(h["nummer"], "114");
    assert_eq!(h["vermutet"], true);
    assert!(h["grund"].as_str().unwrap().contains("der Familie"));
    assert_eq!(h["zaehlung_vermutet"], true);
    let felder: Vec<String> = gruende(&i["eintraege"][1])
        .into_iter()
        .map(|g| g.0)
        .collect();
    assert_eq!(felder, ["hausnummer"]);
    assert_eq!(i["eintraege"][0]["haus"]["vermutet"], false);

    // Bestätigt bleibt es vermutet, ist aber nicht mehr zu prüfen.
    let mut a = ablage();
    antworten(&mut a, "e-2", None, "hausnummer", "114", "");
    let i = einzeln(&b, &a);
    assert_eq!(i["eintraege"][1]["haus"]["vermutet"], true);
    assert_eq!(gruende(&i["eintraege"][1]), []);
}

#[test]
fn ohne_haus_steht_null() {
    let i = einzeln(
        &bestand(vec![taufe("1808", "", "Mich.", "Beispiel", "")]),
        &ablage(),
    );
    assert_eq!(i["eintraege"][0]["haus"], Value::Null);
}

#[test]
fn zaehlung_erst_nach_bestaetigung_sicher() {
    let b = bestand(vec![taufe("1808", "250", "Mich.", "Beispiel", "")]);
    let mut a = ablage();
    let i = einzeln(&b, &a);
    assert_eq!(i["eintraege"][0]["haus"]["zaehlung"], Value::Null);
    assert_eq!(gruende(&i["eintraege"][0])[0].0, "zaehlung");

    antworten(&mut a, "e-1", None, "zaehlung", "Zählung 1817", "250");
    let h = &einzeln(&b, &a)["eintraege"][0]["haus"];
    assert_eq!(h["zaehlung"], "Zählung 1817");
    assert_eq!(h["zaehlung_vermutet"], false);
}

#[test]
fn kind_ohne_namen() {
    let i = einzeln(
        &bestand(vec![taufe("1808", "114", "Mich.", "Beispiel", "")]),
        &ablage(),
    );
    let k = person(&i, 0, "Täufling");
    assert_eq!(k["vorname"], Value::Null);
    assert_eq!(k["geschrieben"], Value::Null);
    assert_eq!(k["name"], "Beispiel");
    assert_eq!(k["erschlossen"], json!(["name"]));
    assert_eq!(k["rolle_art"], "hauptperson");
    assert_eq!(k["kennung"].as_str().unwrap().len(), 32);
}

#[test]
fn offene_frage_wird_pruefgrund() {
    let i = einzeln(
        &bestand(vec![taufe("1808", "114", "Joh.", "Beispiel", "")]),
        &ablage(),
    );
    let p = person(&i, 0, "Vater");
    assert_eq!(p["vorname"], "Joh.");
    assert_eq!(
        gruende(p),
        [(
            "vorname".into(),
            "„Joh.“ kann Johann oder Johannes sein".into()
        )]
    );
}

#[test]
fn unsichere_lesung_wird_pruefgrund_bis_jemand_antwortet() {
    let mut t = taufe("1808", "114", "Mich.", "[?Beispiel]", "");
    t["zeilentext"] = json!("Mich. [?Beispiel] 114");
    let b = bestand(vec![t]);
    let mut a = ablage();
    let i = einzeln(&b, &a);
    assert_eq!(
        gruende(person(&i, 0, "Vater")),
        [("name".into(), "unsicher gelesen".into())]
    );
    antworten(
        &mut a,
        "e-1",
        Some((0, "Vater")),
        "name",
        "Beispiel",
        "Beispiel",
    );
    let i = einzeln(&b, &a);
    assert_eq!(gruende(person(&i, 0, "Vater")), []);
}

#[test]
fn rollen_und_verweise() {
    let b = bestand(vec![
        eintrag(
            "Trauung",
            "1810",
            "114",
            json!([
                {"rolle": "Bräutigam", "vorname": "Anton", "name": "Beispiel"},
                {"rolle": "Braut", "vorname": "Eva", "name": "Muster"},
                {"rolle": "Vater des Bräutigams", "vorname": "Michael", "name": "Beispiel"},
                {"rolle": "Vater der Braut", "vorname": "Peter", "name": "Muster"},
                {"rolle": "Mutter der Braut", "vorname": "Anna", "name": "Muster"},
                {"rolle": "Trauzeuge", "vorname": "Karl", "name": "Probe"},
                {"rolle": "Lehrer", "vorname": "Emil", "name": "Probe"}
            ]),
        ),
        eintrag(
            "Tod",
            "1811",
            "114",
            json!([
                {"rolle": "Verstorbener", "vorname": "Michael", "name": "Beispiel"},
                {"rolle": "Witwe", "vorname": "Rosa", "name": "Beispiel"}
            ]),
        ),
        eintrag(
            "Taufe",
            "1812",
            "114",
            json!([
                {"rolle": "Täufling", "vorname": "Fritz"},
                {"rolle": "Vater", "vorname": "Anton", "name": "Beispiel"},
                {"rolle": "Mutter", "vorname": "Eva"},
                {"rolle": "Patin", "vorname": "Ida", "name": "Probe"}
            ]),
        ),
    ]);
    let i = einzeln(&b, &ablage());
    let k = |e, r| person(&i, e, r)["kennung"].clone();
    let art = |e, r| person(&i, e, r)["rolle_art"].as_str().unwrap().to_owned();
    assert_eq!(
        [
            art(0, "Bräutigam"),
            art(0, "Braut"),
            art(0, "Vater des Bräutigams"),
            art(0, "Mutter der Braut"),
            art(0, "Trauzeuge"),
            art(0, "Lehrer"),
            art(1, "Verstorbener"),
            art(1, "Witwe"),
            art(2, "Patin"),
        ],
        [
            "braeutigam",
            "braut",
            "vater",
            "mutter",
            "zeuge",
            "sonst",
            "hauptperson",
            "ehepartner",
            "pate"
        ]
    );
    assert_eq!(person(&i, 0, "Braut")["vater"], k(0, "Vater der Braut"));
    assert_eq!(person(&i, 0, "Braut")["mutter"], k(0, "Mutter der Braut"));
    assert_eq!(
        person(&i, 0, "Bräutigam")["vater"],
        k(0, "Vater des Bräutigams")
    );
    assert_eq!(person(&i, 0, "Bräutigam")["mutter"], Value::Null);
    assert_eq!(person(&i, 0, "Braut")["wohnt"], "zur_trauung_genannt");
    assert_eq!(person(&i, 2, "Täufling")["mutter"], k(2, "Mutter"));
    let mut soll: Vec<Vec<String>> = [
        [k(0, "Bräutigam"), k(0, "Braut")],
        [k(0, "Vater der Braut"), k(0, "Mutter der Braut")],
        [k(1, "Verstorbener"), k(1, "Witwe")],
        [k(2, "Vater"), k(2, "Mutter")],
    ]
    .iter()
    .map(|p| {
        let mut p: Vec<String> = p.iter().map(|x| x.as_str().unwrap().into()).collect();
        p.sort();
        p
    })
    .collect();
    soll.sort();
    assert_eq!(i["ehepaare"], json!(soll));
}

#[test]
fn dieselbe_person_bestaetigt_oder_nur_nach_regeln() {
    let b = bestand(vec![
        taufe("1808", "114", "Mich.", "Beispiel", "Müller"),
        taufe("1809", "114", "Mich.", "Beispiel", "Müller"),
        taufe("1810", "114", "Mich.", "Beispiel", "Müller"),
    ]);
    let mut a = ablage();
    let i = einzeln(&b, &a);
    let m = &i["menschen"];
    assert_eq!(m.as_array().unwrap().len(), 1);
    assert_eq!(m[0]["bestaetigt"], false);
    assert_eq!(m[0]["person"], Value::Null);
    assert_eq!(m[0]["nennungen"].as_array().unwrap().len(), 3);
    assert_eq!(m[0].get("nur_regeln"), None);

    // Zwei hat jemand bestätigt, die dritte stellen nur die Regeln dazu.
    a.regeln.gruppen.push(Gruppenantwort::Zusammen {
        wer: vec![
            genannt("e-1", 0, "Vater", "Mich. Beispiel"),
            genannt("e-2", 0, "Vater", "Mich. Beispiel"),
        ],
        vorname: None,
        name: None,
    });
    let i = einzeln(&b, &a);
    let m = &i["menschen"][0];
    assert_eq!(m["bestaetigt"], true);
    assert_eq!(m["nur_regeln"], json!([person(&i, 2, "Vater")["kennung"]]));
}

#[test]
fn zuordnung_und_verschieden() {
    let b = bestand(vec![
        taufe("1808", "114", "Mich.", "Beispiel", "Müller"),
        taufe("1809", "23", "Mich.", "Beispiel", "Bauer"),
    ]);
    let mut a = ablage();
    let wer = |n: usize| vec![genannt(&format!("e-{n}"), 0, "Vater", "Mich. Beispiel")];
    let v = |id: i64, k: &str| Hausverweis {
        id,
        name: "Michael Beispiel".into(),
        kennung: Some(k.into()),
        projekt: Some("projekt".into()),
    };
    a.regeln.gruppen = vec![
        Gruppenantwort::Zugeordnet {
            wer: wer(1),
            person: v(7, "k7"),
        },
        Gruppenantwort::NichtZugeordnet {
            wer: wer(2),
            person: v(8, "k8"),
        },
        Gruppenantwort::NichtZugeordnet {
            wer: wer(2),
            person: v(7, "k7"),
        },
        Gruppenantwort::Getrennt(vec![wer(1), wer(2)]),
    ];
    let i = einzeln(&b, &a);
    let k = |e| person(&i, e, "Vater")["kennung"].clone();
    let von = |e: usize| {
        let m = i["menschen"].as_array().unwrap();
        m.iter().find(|m| m["nennungen"] == json!([k(e)])).unwrap()
    };
    assert_eq!(
        von(0)["person"],
        json!({"kennung": "k7", "name": "Michael Beispiel"})
    );
    assert_eq!(von(0)["bestaetigt"], true);
    assert_eq!(von(1)["person"], Value::Null);
    let namen: Vec<_> = von(1)["nicht"].as_array().unwrap().iter().collect();
    assert_eq!(
        (&namen[0]["kennung"], &namen[1]["kennung"]),
        (&json!("k7"), &json!("k8"))
    );
    let mut paar = [k(0), k(1)];
    paar.sort_by_key(|k| k.to_string());
    assert_eq!(i["verschieden"], json!([paar]));
}

#[test]
fn offener_vergleich_wird_pruefgrund() {
    // Gleicher Name und Haus, aber kein Beruf im zweiten: Das wird gefragt.
    let b = bestand(vec![
        taufe("1808", "114", "Mich.", "Beispiel", "Müller"),
        taufe("1809", "114", "Mich.", "Beispiel", ""),
    ]);
    let i = einzeln(&b, &ablage());
    for e in [0, 1] {
        let g = gruende(person(&i, e, "Vater"));
        assert_eq!(g.len(), 1, "{g:?}");
        assert_eq!(g[0].0, "person");
    }
}

#[test]
fn bytegleich_bei_gleicher_fassung() {
    let b = bestand(vec![
        taufe("1808", "114", "Mich.", "Beispiel", "Müller"),
        taufe("1809", "", "Joh.", "Muster", ""),
    ]);
    let mut k = Kennungen::default();
    let eins = neu(&mut k, &b, &ablage());
    let zwei = neu(&mut k.clone(), &b, &ablage());
    assert_eq!(eins.to_string(), zwei.to_string());
}

#[test]
fn ein_band_oder_alles() {
    let mut b = bestand(vec![taufe("1808", "114", "Mich.", "Beispiel", "")]);
    b.insert(
        "VI/SAM_1.json".into(),
        seite(vec![taufe("1820", "114", "Karl", "Probe", "")]),
    );
    b.insert(
        "V/Nachträge/a.json".into(),
        seite(vec![taufe("1809", "114", "Emil", "Probe", "")]),
    );
    let a = ablage();
    let f = fassung(&b, &a);
    let mut k = Kennungen::default();
    let z = k.zuordnen(&f, &[], &mut zaehler()).unwrap();
    let alles = inhalt(&auftrag(&f, &a), &k, &z);
    assert_eq!(alles["umfang"], Value::Null);
    let baende = |i: &Value| -> Vec<String> {
        let b = i["baende"].as_array().unwrap();
        b.iter()
            .map(|b| b["band"].as_str().unwrap().into())
            .collect()
    };
    assert_eq!(baende(&alles), ["V", "V/Nachträge", "VI"]);
    let nur = ["V".to_owned()];
    let fehlt = ["V/SAM_7.json".to_owned(), "VI/SAM_7.json".to_owned()];
    let x = Auftrag {
        umfang: Some(&nur),
        nicht_gelesen: &fehlt,
        ..auftrag(&f, &a)
    };
    let i = inhalt(&x, &k, &z);
    assert_eq!(i["umfang"], json!(["V"]));
    assert_eq!(baende(&i), ["V"]);
    assert_eq!(i["nicht_gelesen"], json!([{"band": "V", "seite": "SAM_7"}]));
}

#[test]
fn ganzer_ordner_fehlt() {
    let mut b = bestand(vec![taufe("1808", "114", "Mich.", "Beispiel", "")]);
    b.insert(
        "VI/SAM_1.json".into(),
        seite(vec![taufe("1820", "114", "Karl", "Probe", "")]),
    );
    let a = ablage();
    let mut k = Kennungen::default();
    neu(&mut k, &b, &a);
    b.remove("VI/SAM_1.json");
    let i = neu(&mut k, &b, &a);
    assert_eq!(i["nicht_gelesen"], json!([{"band": "VI", "seite": null}]));
}

// ---- Kennungen ----

fn kennungen(z: &Zuordnung, id: &str) -> (String, Vec<String>) {
    let ort = |o: &EintragOrt| o.rel == SEITE && o.id == id;
    let e = z.eintraege.iter().find(|(o, _)| ort(o)).unwrap().1.clone();
    let mut n: Vec<_> = z
        .nennungen
        .iter()
        .filter(|(o, _)| ort(&o.eintrag))
        .collect();
    n.sort();
    (e, n.into_iter().map(|n| n.1.clone()).collect())
}

fn zu(k: &mut Kennungen, b: &BTreeMap<String, Seite>) -> Zuordnung {
    k.zuordnen(&fassung(b, &ablage()), &[], &mut || uuid())
        .unwrap()
}

fn mit_paten(namen: &[&str]) -> Value {
    let mut p = vec![
        json!({"rolle": "Täufling", "vorname": "Eva"}),
        json!({"rolle": "Vater", "vorname": "Mich.", "name": "Beispiel"}),
    ];
    p.extend(
        namen
            .iter()
            .map(|n| json!({"rolle": "Pate", "vorname": n, "name": "Muster"})),
    );
    eintrag("Taufe", "1808", "114", json!(p))
}

#[test]
fn kennungen_bleiben_beim_umsortieren() {
    let mut k = Kennungen::default();
    let vorher = kennungen(
        &zu(&mut k, &bestand(vec![mit_paten(&["Karl", "Emil"])])),
        "e-1",
    );
    let mut t = mit_paten(&["Emil", "Karl"]);
    t["personen"].as_array_mut().unwrap().swap(0, 1);
    let nachher = kennungen(&zu(&mut k, &bestand(vec![t])), "e-1");
    assert_eq!(vorher.0, nachher.0);
    let v = &vorher.1;
    assert_eq!(
        nachher.1,
        [v[1].clone(), v[0].clone(), v[3].clone(), v[2].clone()]
    );
}

#[test]
fn verbesserte_schreibung_bleibt_dieselbe_nennung() {
    let mut k = Kennungen::default();
    let vorher = zu(
        &mut k,
        &bestand(vec![taufe("1808", "114", "Mich.", "Beispiel", "")]),
    );
    for name in ["Beispill", "Beispihl"] {
        let z = zu(
            &mut k,
            &bestand(vec![taufe("1808", "114", "Mich.", name, "")]),
        );
        assert_eq!(z.nennungen, vorher.nennungen);
        assert!(z.ungeklaert.is_empty());
    }
    // Das Kind bekommt später seinen Namen.
    let mut t = taufe("1808", "114", "Mich.", "Beispiel", "");
    t["personen"]
        .as_array_mut()
        .unwrap()
        .push(json!({"rolle": "Kind", "vorname": "Eva"}));
    let z = zu(&mut k, &bestand(vec![t]));
    let kind = |z: &Zuordnung, r: &str| {
        let (_, k) = z.nennungen.iter().find(|(o, _)| o.rolle == r).unwrap();
        k.clone()
    };
    assert_eq!(kind(&z, "Kind"), kind(&vorher, "Täufling"));
}

#[test]
fn anderer_name_ist_ungeklaert_bis_jemand_antwortet() {
    let a = bestand(vec![taufe("1808", "114", "Mich.", "Beispiel", "")]);
    let b = bestand(vec![taufe("1808", "114", "Hans", "Probe", "")]);
    let mut k = Kennungen::default();
    let vorher = zu(&mut k, &a);
    let alt = vorher.nennungen.iter().find(|n| n.0.platz == 0).unwrap();
    let z = zu(&mut k, &b);
    let ort = alt.0.eintrag.clone();
    assert_eq!(z.ungeklaert[&ort], std::slice::from_ref(alt.1));
    assert_ne!(z.nennungen[alt.0], *alt.1);
    assert_eq!(
        neu(&mut k, &b, &ablage())["eintraege"][0]["ungeklaert"],
        json!([alt.1])
    );

    let offen = k.offene();
    assert_eq!(offen.len(), 1);
    assert_eq!(offen[0].eintrag, ort);
    assert_eq!(offen[0].geschrieben, "Mich. Beispiel");
    let kandidaten: Vec<&str> = offen[0]
        .moeglich
        .iter()
        .map(|m| m.geschrieben.as_str())
        .collect();
    assert_eq!(kandidaten, ["Hans Probe"]);

    let mut ja = k.clone();
    assert!(ja.beantworten(&ort, alt.1, Some(&offen[0].moeglich[0].kennung)));
    let z = zu(&mut ja, &b);
    assert_eq!((&z.nennungen[alt.0], z.ungeklaert.len()), (alt.1, 0));
    assert!(ja.offene().is_empty());

    let jetzt = z_von(&mut k.clone(), &b, alt.0);
    assert!(k.beantworten(&ort, alt.1, None));
    let z = zu(&mut k, &b);
    assert_eq!((&z.nennungen[alt.0], z.ungeklaert.len()), (&jetzt, 0));
    assert!(k.offene().is_empty());
}

fn z_von(k: &mut Kennungen, b: &BTreeMap<String, Seite>, o: &PersonOrt) -> String {
    zu(k, b).nennungen[o].clone()
}

#[test]
fn geloeschte_nennung_ist_entfallen_und_kommt_mit_rueckgaengig_wieder() {
    let zwei = bestand(vec![mit_paten(&["Karl", "Emil"])]);
    let mut k = Kennungen::default();
    let vorher = zu(&mut k, &zwei);
    let z = zu(&mut k, &bestand(vec![mit_paten(&["Karl"])]));
    assert!(z.ungeklaert.is_empty());
    assert_eq!(z.nennungen.len(), 3);
    assert_eq!(zu(&mut k, &zwei).nennungen, vorher.nennungen);
}

#[test]
fn zwei_gleiche_von_denen_eine_fehlt_sind_ungeklaert() {
    let mut k = Kennungen::default();
    zu(&mut k, &bestand(vec![mit_paten(&["Karl", "Karl"])]));
    let z = zu(&mut k, &bestand(vec![mit_paten(&["Karl"])]));
    assert_eq!(z.ungeklaert.values().map(Vec::len).sum::<usize>(), 2);
}

#[test]
fn umbenannte_seite_behaelt_kennungen_eine_kopie_nicht() {
    let a = bestand(vec![taufe("1808", "114", "Mich.", "Beispiel", "")]);
    let mut k = Kennungen::default();
    let vorher = zu(&mut k, &a);
    let e = |z: &Zuordnung, rel: &str| {
        let (_, k) = z.eintraege.iter().find(|(o, _)| o.rel == rel).unwrap();
        k.clone()
    };
    let verschoben = BTreeMap::from([("VI/neu.json".to_owned(), a[SEITE].clone())]);
    let mut kopie = a.clone();
    kopie.insert(S2.into(), a[SEITE].clone());

    let z = zu(&mut k.clone(), &verschoben);
    assert_eq!(e(&z, "VI/neu.json"), e(&vorher, SEITE));
    let z = zu(&mut k.clone(), &kopie);
    assert_eq!(e(&z, SEITE), e(&vorher, SEITE));
    assert_ne!(e(&z, S2), e(&vorher, SEITE));
    // Die alte Seite ist nur gerade nicht lesbar: Dann ist die andere eine Kopie.
    let f = fassung(&verschoben, &ablage());
    let z = k.zuordnen(&f, &[SEITE.into()], &mut || uuid()).unwrap();
    assert_ne!(e(&z, "VI/neu.json"), e(&vorher, SEITE));
}

#[test]
fn eintrag_ohne_id_wird_nie_uebergeben() {
    let v = json!({"zeilen": [{"n": 1, "text": "Mich. Beispiel 114"}], "eintraege": [
        {"art": "Taufe", "datum": "1808", "hausnummer": "114", "zeilen": [1], "personen": []}]});
    let s = Seite::aus_bytes(v.to_string().as_bytes()).unwrap();
    let b = BTreeMap::from([(SEITE.to_owned(), s)]);
    let f = fassung(&b, &ablage());
    let mut k = Kennungen::default();
    assert!(k.zuordnen(&f, &[], &mut || uuid()).is_err());
    assert_eq!(k, Kennungen::default());
}

// ---- Schreiben ----

fn projekt() -> (tempfile::TempDir, Projekt) {
    let t = tempfile::tempdir().unwrap();
    let daten = t.path().join("Abschrift");
    std::fs::create_dir_all(daten.join("V")).unwrap();
    let p = projekt_aus_ordner(&daten, None, &t.path().join("arbeit")).unwrap();
    (t, p)
}

fn lesen(pfad: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(pfad).unwrap()).unwrap()
}

#[test]
fn schreiben_zaehlt_nur_bei_aenderung() {
    let (t, p) = projekt();
    let (a, b) = (
        ablage(),
        bestand(vec![taufe("1808", "114", "Mich.", "Beispiel", "")]),
    );
    let haus = t.path().join("Musterdorf.hausgeschichte");
    std::fs::write(&haus, "unberührt").unwrap();
    let f = fassung(&b, &a);
    let tun =
        |f: &Fassung, ziel: &Ziel| uebergeben(&p, &auftrag(f, &a), ziel, FRIST, ZEIT).unwrap();
    let neben = Ziel::Neben(haus.clone());
    let e = tun(&f, &neben);
    assert!(e.geschrieben);
    let v = lesen(&e.pfad);
    let herkunft = v["inhalt"]["herkunft"].as_str().unwrap().to_owned();
    assert_eq!(e.pfad, t.path().join(dateiname("Musterdorf", &herkunft)));
    assert_eq!(
        e.pfad.file_name().unwrap().to_str().unwrap(),
        format!("Musterdorf.{}.aufbereitung.json", &herkunft[..8])
    );
    assert_eq!(
        schluessel(&v),
        ["format", "nummer", "erzeugt", "pruefsumme", "inhalt"]
    );
    assert_eq!(v["format"], "lesepult-aufbereitung/1");
    assert_eq!(v["nummer"], 1);
    assert_eq!(v["erzeugt"], "2027-01-10T14:05:00");
    assert_eq!(v["pruefsumme"], pruefsumme(&v["inhalt"]));
    assert!(herkunft.len() == 32 && herkunft.bytes().all(|c| c.is_ascii_hexdigit()));

    assert!(!tun(&f, &neben).geschrieben);
    let f2 = fassung(
        &bestand(vec![taufe("1809", "114", "Mich.", "Beispiel", "")]),
        &a,
    );
    let e2 = tun(&f2, &neben);
    let v2 = lesen(&e2.pfad);
    assert_eq!((e2.geschrieben, &v2["nummer"]), (true, &json!(2)));
    assert_eq!(v2["inhalt"]["herkunft"], herkunft);
    assert_eq!(
        v["inhalt"]["eintraege"][0]["kennung"],
        v2["inhalt"]["eintraege"][0]["kennung"]
    );

    // Von Hand anderswohin: dieselbe Nummer, solange sich nichts geändert hat.
    let hand = t.path().join("weiter.aufbereitung.json");
    assert_eq!(
        lesen(&tun(&f2, &Ziel::Datei(hand.clone())).pfad)["nummer"],
        2
    );
    // Von Hand gewählt wird immer geschrieben.
    assert!(tun(&f2, &Ziel::Datei(hand)).geschrieben);
    // Fehlt die Datei, kommt sie wieder.
    std::fs::remove_file(&e2.pfad).unwrap();
    assert!(tun(&f2, &neben).geschrieben);

    assert_eq!(std::fs::read_to_string(&haus).unwrap(), "unberührt");
    let reste = std::fs::read_dir(t.path()).unwrap().flatten();
    assert!(
        !reste
            .into_iter()
            .any(|e| e.file_name().to_string_lossy().starts_with('~'))
    );
}

#[test]
fn projektkennung_bleibt_und_gilt_vom_anderen_rechner() {
    let (t, p) = projekt();
    let a = ablage();
    let f = fassung(
        &bestand(vec![taufe("1808", "114", "Mich.", "Beispiel", "")]),
        &a,
    );
    let ziel = Ziel::Datei(t.path().join("x.aufbereitung.json"));
    // Der andere Rechner hat schon Kennungen vergeben.
    let mut k = Kennungen::default();
    k.zuordnen(&f, &[], &mut zaehler()).unwrap();
    let ordner = p.daten.join("_aufbereitung");
    std::fs::create_dir_all(&ordner).unwrap();
    std::fs::write(
        ordner.join("kennungen.json"),
        serde_json::to_vec(&k).unwrap(),
    )
    .unwrap();
    let e = uebergeben(&p, &auftrag(&f, &a), &ziel, FRIST, ZEIT).unwrap();
    assert_eq!(e.kennungen, k);
    assert_eq!(lesen(&e.pfad)["inhalt"]["herkunft"], k.herkunft);
}

#[test]
fn unlesbare_kennungen_werden_nie_ersetzt() {
    let (t, p) = projekt();
    let a = ablage();
    let f = fassung(
        &bestand(vec![taufe("1808", "114", "Mich.", "Beispiel", "")]),
        &a,
    );
    let ordner = p.daten.join("_aufbereitung");
    std::fs::create_dir_all(&ordner).unwrap();
    std::fs::write(ordner.join("kennungen.json"), "{\"herk").unwrap();
    let ziel = t.path().join("x.aufbereitung.json");
    assert!(
        uebergeben(
            &p,
            &auftrag(&f, &a),
            &Ziel::Datei(ziel.clone()),
            FRIST,
            ZEIT
        )
        .is_err()
    );
    assert!(!ziel.exists());
    assert_eq!(
        std::fs::read_to_string(ordner.join("kennungen.json")).unwrap(),
        "{\"herk"
    );
}

#[test]
fn zahlen_fuer_den_dialog() {
    let b = bestand(vec![
        taufe("1808", "114", "Mich.", "Beispiel", "Müller"),
        taufe("1809", "114", "Mich.", "Beispiel", "Müller"),
        taufe("1809", "", "Mich.", "Beispiel", "Müller"),
        taufe("1809", "23", "Joh.", "Muster", ""),
    ]);
    let z = zahlen(&einzeln(&b, &ablage()));
    assert_eq!(z.eintraege, 4);
    // Vier Kinder und vier Väter; zwei Väter sind derselbe.
    assert_eq!((z.personen, z.mehrfach), (7, 1));
    assert_eq!((z.haeuser, z.haeuser_vermutet), (2, 0));
    assert_eq!(z.zugeordnet, 0);
    assert!(z.pruefen >= 2);
}

#[test]
fn vorschau_schreibt_nichts_und_geht_ohne_ids() {
    let (_t, p) = projekt();
    let a = ablage();
    let b = bestand(vec![
        taufe("1808", "114", "Mich.", "Beispiel", "Müller"),
        taufe("1809", "114", "Mich.", "Beispiel", "Müller"),
    ]);
    let mut f = fassung(&b, &a);
    let ort = f.eintraege[1].geschrieben.ort.clone();
    f.umbenennen(&ort.rel, &[(ort.id.clone(), "#2".into())]);
    let z = vorschau(&p, &auftrag(&f, &a), FRIST).unwrap();
    assert_eq!((z.eintraege, z.mehrfach), (2, 1));
    assert!(!p.daten.join("_aufbereitung").exists());
}

#[test]
fn antwort_auf_ungeklaerte_nennung_wird_gespeichert() {
    let (t, p) = projekt();
    let a = ablage();
    let ziel = Ziel::Datei(t.path().join("x.aufbereitung.json"));
    let gib = |v: Vec<Value>| {
        let f = fassung(&bestand(v), &a);
        uebergeben(&p, &auftrag(&f, &a), &ziel, FRIST, ZEIT).unwrap()
    };
    gib(vec![taufe("1808", "114", "Mich.", "Beispiel", "")]);
    let e = gib(vec![taufe("1808", "114", "Hans", "Probe", "")]);
    let offen = e.kennungen.offene().remove(0);
    let heute = offen.moeglich[0].kennung.clone();
    let k = nennung_beantworten(
        &p,
        &offen.eintrag,
        &offen.kennung,
        Some(&heute),
        FRIST,
        ZEIT,
    );
    let k = k.unwrap();
    assert!(k.offene().is_empty());
    assert_eq!(kennungen_laden(&p, FRIST).unwrap().unwrap().0, k);
}
