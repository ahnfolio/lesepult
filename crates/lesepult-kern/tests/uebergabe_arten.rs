//! Prüft die Übergabe mit eigenen Eintragsarten (`lesepult-aufbereitung/2`) und dass ohne sie
//! alles beim Alten bleibt. Nur erfundene Daten.

mod aufbereiten_hilfe;

use aufbereiten_hilfe::*;
use lesepult_kern::aufbereiten::antworten::Ablage;
use lesepult_kern::aufbereiten::fassung::berechnen;
use lesepult_kern::aufbereiten::kennungen::Kennungen;
use lesepult_kern::aufbereiten::uebergabe::{Auftrag, Ziel, inhalt, uebergeben, zahlen};
use lesepult_kern::aufbereiten::uebergabe_arten::betrag;
use lesepult_kern::eintragsarten::{Arten, vorlagen};
use lesepult_kern::ort::projekt_aus_ordner;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;

fn mit_kataster() -> Ablage {
    let mut arten = Arten::mitgeliefert();
    let v = vorlagen().into_iter();
    arten
        .arten
        .extend(v.filter(|a| a.schluessel == "Brandkataster"));
    Ablage {
        arten: Arc::new(arten),
        ..ablage()
    }
}

fn auftrag<'a>(f: &'a lesepult_kern::aufbereiten::fassung::Fassung, a: &'a Ablage) -> Auftrag<'a> {
    Auftrag {
        fassung: f,
        regeln: &a.regeln,
        arten: &a.arten,
        besitzer: None,
        titel: "Musterdorf",
        umfang: None,
        gelesen: &[],
        nicht_gelesen: &[],
    }
}

fn uuid() -> String {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(1);
    format!("{:032x}", N.fetch_add(1, Ordering::SeqCst))
}

fn uebergabe(k: &mut Kennungen, e: Vec<Value>, a: &Ablage) -> Value {
    let f = berechnen(&bestand(e), a, None, None);
    let z = k.zuordnen(&f, &[], &mut uuid).unwrap();
    inhalt(&auftrag(&f, a), k, &z)
}

fn kataster() -> Value {
    json!({"art": "Brandkataster", "datum": "1805", "hausnummer": "12",
        "bemerkung": "GEHEIM Bemerkung",
        "zeilentext": "12 Johann Muster Bauer Adam Probe Wohnhaus 1.400 fl. 30 kr. Scheune 50 fl. ⟨heimlich⟩ ZEILENTEXT",
        "personen": [
            {"id": "p-1", "rolle": "Besitzer", "vorname": "Johann", "name": "Muster", "beruf": "Bauer"},
            {"id": "p-2", "rolle": "Besitzer", "vorname": "Adam", "name": "Probe", "folge": "danach"}],
        "listen": {"l-gebaeude": [
            {"id": "l-1", "werte": {"f-gebaeude": "Wohnhaus", "f-anschlag": "1.400 fl. 30 kr."}},
            {"id": "l-2", "werte": {"f-gebaeude": "Scheune", "f-anschlag": "50 fl.", "f-abgang": "1810"}},
            {"id": "l-3", "werte": {"f-gebaeude": "⟨heimlich⟩"}}]}})
}

fn kennungen(i: &Value) -> Vec<String> {
    let e = &i["eintraege"][0];
    let teile = ["personen", "listen"].into_iter();
    teile
        .flat_map(|k| e[k].as_array().unwrap())
        .map(|x| x["kennung"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn eigene_arten_werden_beschrieben_und_mitgegeben() {
    let i = uebergabe(&mut Kennungen::default(), vec![kataster()], &mit_kataster());
    let art = &i["arten"][0];
    assert_eq!(
        (&art["art"], &art["name"]),
        (&json!("Brandkataster"), &json!("Brandkataster"))
    );
    assert_eq!(
        art["felder"][0],
        json!({"feld": "f-gebaeude", "name": "Gebäude", "wo": "l-gebaeude", "form": "text",
            "bedeutet": "gebaeude"})
    );
    assert_eq!(
        art["listen"],
        json!([{"liste": "l-gebaeude", "name": "Gebäude"}])
    );

    let e = &i["eintraege"][0];
    assert_eq!(e["haus"]["nummer"], "12");
    let p = &e["personen"];
    for x in [&p[0], &p[1]] {
        assert_eq!(
            (&x["rolle_art"], &x["wohnt"]),
            (&json!("besitzer"), &json!("unbekannt"))
        );
    }
    assert_eq!(
        (&p[0]["folge"], &p[1]["folge"]),
        (&Value::Null, &json!("danach"))
    );
    let g = &e["listen"];
    assert_eq!(
        g[0]["werte"][1],
        json!({"feld": "f-anschlag", "wert": "1.400 fl. 30 kr.", "geschrieben": "1.400 fl. 30 kr.",
            "betrag": [{"zahl": "1400", "einheit": "fl."}, {"zahl": "30", "einheit": "kr."}]})
    );
    assert_eq!(g[1]["werte"][2]["datum"], "1810");
    // Ungelesene Kurzschrift: nur, dass dort etwas ist.
    assert_eq!(g[2]["werte"][0]["wert"], Value::Null);
    assert_eq!(g[2]["pruefen"][0]["feld"], "f-gebaeude");
    let alles = i.to_string();
    for nie in ["heimlich", "GEHEIM", "ZEILENTEXT", "bemerkung"] {
        assert!(!alles.contains(nie), "{nie}");
    }
    assert!(zahlen(&i).eigene_arten);
}

/// Namen tauschen, „danach“ setzen, Gebäude umbenennen und umsortieren: Alles bleibt dasselbe.
#[test]
fn kennungen_bleiben_an_person_und_gebaeude() {
    let (mut k, a) = (Kennungen::default(), mit_kataster());
    let vorher = kennungen(&uebergabe(&mut k, vec![kataster()], &a));
    assert_eq!(vorher.len(), 5);
    let mut e = kataster();
    for (p, (vor, nach)) in [(0, ("Adam", "Probe")), (1, ("Johann", "Muster"))] {
        e["personen"][p]["vorname"] = json!(vor);
        e["personen"][p]["name"] = json!(nach);
    }
    e["personen"][1]["folge"] = Value::Null;
    e["listen"]["l-gebaeude"][0]["werte"]["f-gebaeude"] = json!("Haus mit Keller");
    e["listen"]["l-gebaeude"].as_array_mut().unwrap().swap(0, 1);
    let i = uebergabe(&mut k, vec![e], &a);
    let v = |n: usize| vorher[n].clone();
    assert_eq!(kennungen(&i), [v(0), v(1), v(3), v(2), v(4)]);
    assert_eq!(i["eintraege"][0]["ungeklaert"], json!([]));

    // Eine andere Person mit demselben Namen ist eine neue.
    let mut e = kataster();
    e["personen"][0]["id"] = json!("p-9");
    e["personen"][0]["vorname"] = json!("Adam");
    e["personen"][0]["name"] = json!("Probe");
    let i = uebergabe(&mut k, vec![e], &a);
    assert!(!vorher.contains(&kennungen(&i)[0]));
    assert_eq!(kennungen(&i)[1], vorher[1]);
}

/// Früher übergebene Personen hatten keine `id`; sie werden einmal am Namen wiedererkannt.
#[test]
fn frueher_ohne_id_uebergeben_behaelt_seine_kennung() {
    let (mut k, a) = (Kennungen::default(), ablage());
    let mut t = taufe("1808", "114", "Mich.", "Beispiel", "");
    let vorher = uebergabe(&mut k, vec![t.clone()], &a);
    t["personen"][0]["id"] = json!("p-1");
    let i = uebergabe(&mut k, vec![t.clone()], &a);
    assert_eq!(i, vorher);
    t["personen"][0]["name"] = json!("Ganzanders");
    let i = uebergabe(&mut k, vec![t], &a);
    let kennung = |i: &Value| i["eintraege"][0]["personen"][0]["kennung"].clone();
    assert_eq!(kennung(&i), kennung(&vorher));
}

/// Eigene Arten sind festgelegt, kommen in den Einträgen aber nicht vor: Es bleibt Format 1.
#[test]
fn ohne_eigene_eintraege_bleibt_es_byte_fuer_byte_format_1() {
    let e = || {
        vec![
            taufe("1808", "114", "Mich.", "Beispiel", "Müller"),
            eintrag(
                "Notiz",
                "1810",
                "7",
                json!([{"rolle": "Besitzer", "vorname": "Karl", "name": "Probe"}]),
            ),
        ]
    };
    let mut k = Kennungen::default();
    let ohne = uebergabe(&mut k, e(), &ablage());
    let mit = uebergabe(&mut k, e(), &mit_kataster());
    assert_eq!(ohne.to_string(), mit.to_string());
    assert!(ohne.get("arten").is_none() && !zahlen(&ohne).eigene_arten);
    let p = &ohne["eintraege"][1]["personen"][0];
    assert_eq!(
        (&p["rolle_art"], &p["wohnt"]),
        (&json!("sonst"), &json!("ja"))
    );
    assert!(p.get("folge").is_none() && p.get("werte").is_none());
}

#[test]
fn die_datei_nennt_ihr_format() {
    let dir = tempfile::tempdir().unwrap();
    let daten = dir.path().join("Musterdorf");
    std::fs::create_dir_all(daten.join("V")).unwrap();
    std::fs::write(daten.join("projekt.json"), r#"{"titel":"Musterdorf"}"#).unwrap();
    let p = projekt_aus_ordner(&daten, None, &dir.path().join("arbeit")).unwrap();
    let a = mit_kataster();
    let format = |e: Vec<Value>| {
        let f = berechnen(&bestand(e), &a, None, None);
        let ziel = Ziel::Datei(dir.path().join("x.aufbereitung.json"));
        let x = auftrag(&f, &a);
        let u = uebergeben(&p, &x, &ziel, Duration::from_secs(5), "20270110-140500").unwrap();
        let v: Value = serde_json::from_slice(&std::fs::read(u.pfad).unwrap()).unwrap();
        v["format"].clone()
    };
    let t = taufe("1808", "114", "Mich.", "Beispiel", "");
    assert_eq!(format(vec![t]), "lesepult-aufbereitung/1");
    assert_eq!(format(vec![kataster()]), "lesepult-aufbereitung/2");
}

#[test]
fn betraege_lesen_ohne_zu_raten() {
    let b = |t: &str| {
        betrag(t).map(|v| {
            v.into_iter()
                .map(|(z, e)| format!("{z} {e}"))
                .collect::<Vec<_>>()
                .join("; ")
        })
    };
    assert_eq!(b("400 fl. 30 kr.").as_deref(), Some("400 fl.; 30 kr."));
    assert_eq!(b("1.400 fl").as_deref(), Some("1400 fl"));
    assert_eq!(b("12,50 M.").as_deref(), Some("12.50 M."));
    assert_eq!(b("400").as_deref(), Some("400 "));
    for t in ["", "400 30", "ca. 400 fl.", "4½ fl.", "400 fl. oder mehr"] {
        assert_eq!(b(t), None, "{t}");
    }
}

/// Was von der KI kommt, geht gekennzeichnet mit; alles andere bleibt, wie es war.
#[test]
fn eintraege_der_ki_sind_gekennzeichnet() {
    use lesepult_kern::eintragsarten::{bestaetigen, ki_vermerken};
    let ki = |e: &Value| {
        let i = uebergabe(&mut Kennungen::default(), vec![e.clone()], &ablage());
        i["eintraege"][0].get("ki").cloned()
    };
    let mut e = taufe("1808", "114", "Mich.", "Beispiel", "");
    assert_eq!(ki(&e), None);
    // Aus einer älteren Fassung: nur die Felder sind gemerkt.
    e["personen"][0]["von_ki"] = json!(["vorname"]);
    assert_eq!(ki(&e), Some(json!({"programm": null, "geprueft": false})));
    ki_vermerken(e.as_object_mut().unwrap(), Some("Claude"));
    assert_eq!(
        ki(&e),
        Some(json!({"programm": "Claude", "geprueft": false}))
    );
    assert!(bestaetigen(e.as_object_mut().unwrap()));
    // Ein Programm ohne Namen löscht den bekannten nicht.
    ki_vermerken(e.as_object_mut().unwrap(), None);
    assert_eq!(
        ki(&e),
        Some(json!({"programm": "Claude", "geprueft": true}))
    );
}

/// Eine Antwort der KI: sicher gilt sie gleich, unsicher erst nach der Prüfung. Ein Ja eines
/// Menschen macht sie geprüft, eine andere Antwort löscht ihre Herkunft.
#[test]
fn antworten_der_ki_gelten_je_nach_sicherheit() {
    let e = taufe("1808", "114", "Xyz.", "Beispiel", "");
    let b = bestand(vec![e.clone()]);
    let (rel, s) = b.iter().next().unwrap();
    let rel = rel.clone();
    let id = s.eintraege()[0].id.clone().unwrap();
    let mut a = ablage();
    let stelle = json!({"eintrag": id, "person": [0, "Vater"], "feld": "vorname", "wert": "Xaver",
        "geschrieben": "Xyz."});
    let mit = |mehr: Value| {
        let mut v = stelle.clone();
        v.as_object_mut()
            .unwrap()
            .extend(mehr.as_object().unwrap().clone());
        v
    };
    let vorschlag = |sicher: bool| {
        let v = mit(json!({"grund": "steht im Register", "sicher": sicher, "programm": "Claude"}));
        serde_json::from_value(json!({"vorschlaege": [v]})).unwrap()
    };
    let lesen = |a: &Ablage| {
        let i = uebergabe(&mut Kennungen::default(), vec![e.clone()], a);
        let x = &i["eintraege"][0];
        let p = &x["personen"][0];
        let offen = !p["pruefen"].as_array().unwrap().is_empty();
        (p["vorname"].clone(), offen, x.get("ki").cloned())
    };
    a.vorschlaege.insert(rel.clone(), vorschlag(false));
    let (_, offen, ki) = lesen(&a);
    assert!(offen && ki.is_none(), "unsicher zählt nicht");

    a.vorschlaege.insert(rel.clone(), vorschlag(true));
    let von = |g: bool| Some(json!({"programm": "Claude", "geprueft": g}));
    let (w, offen, ki) = lesen(&a);
    assert!(w.to_string().contains("Xaver") && !offen, "{w}");
    assert_eq!(ki, von(false));

    let antwort = |wert: &str, art: &str| {
        let v = mit(json!({"wert": wert, "art": art}));
        serde_json::from_value(json!({"antworten": [v]})).unwrap()
    };
    a.seiten.insert(rel.clone(), antwort("Xaver", "bestaetigt"));
    assert_eq!(lesen(&a).2, von(true));
    a.seiten.insert(rel, antwort("Xerxes", "ueberschrieben"));
    let (w, offen, ki) = lesen(&a);
    assert!(
        w.to_string().contains("Xerxes") && !offen && ki.is_none(),
        "{w}"
    );
}
