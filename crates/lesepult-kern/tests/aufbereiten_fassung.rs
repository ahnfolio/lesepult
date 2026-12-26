//! Prüft die ganze Fassung: Haushalte, Kinder, dieselbe Person, Fragen. Erfundene Daten.

mod aufbereiten_hilfe;

use aufbereiten_hilfe::*;
use lesepult_kern::aufbereiten::abkuerzungen::Festgelegt;
use lesepult_kern::aufbereiten::antworten::Ablage;
use lesepult_kern::aufbereiten::fassung::{Fassung, Frage, OHNE_PLATZ, berechnen};
use lesepult_kern::aufbereiten::gemeint::{Grund, Sicherheit};
use lesepult_kern::aufbereiten::haushalt::Wohnt;
use lesepult_kern::aufbereiten::regelwerk::{Genannt, Gruppenantwort};
use lesepult_kern::aufbereiten::vergleich::FallArt;
use lesepult_kern::aufbereiten::{EintragOrt, PersonOrt};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn rechnen(e: Vec<Value>) -> Fassung {
    mit(e, &ablage())
}

fn mit(e: Vec<Value>, a: &Ablage) -> Fassung {
    berechnen(&bestand(e), a, None, None)
}

fn vater(eintrag: &str) -> PersonOrt {
    PersonOrt {
        eintrag: EintragOrt {
            rel: SEITE.into(),
            id: eintrag.into(),
        },
        platz: 0,
        rolle: "Vater".into(),
    }
}

/// Zusammengefasste Personen als Listen von Eintrags-ids.
fn menschen(f: &Fassung) -> Vec<Vec<&str>> {
    f.menschen
        .iter()
        .filter(|m| m.nennungen.len() > 1)
        .map(|m| m.nennungen.iter().map(|n| n.eintrag.id.as_str()).collect())
        .collect()
}

/// Je offenem Fall die späteste Nennung jedes Menschen.
fn personenfragen(f: &Fassung) -> Vec<Vec<&str>> {
    f.faelle
        .iter()
        .filter(|x| x.art == FallArt::Vergleichen)
        .map(|x| {
            x.menschen
                .iter()
                .filter_map(|&m| f.menschen[m].nennungen.last())
                .map(|n| n.eintrag.id.as_str())
                .collect()
        })
        .collect()
}

#[test]
fn wohnt_tabelle() {
    let w = |art: &str, personen: Value| -> Vec<Wohnt> {
        let e = eintrag(art, "1808", "12", personen);
        rechnen(vec![e]).eintraege[0]
            .personen
            .iter()
            .map(|p| p.wohnt)
            .collect()
    };
    let rollen = |r: &[&str]| {
        json!(
            r.iter()
                .map(|r| json!({"rolle": r, "name": "Muster"}))
                .collect::<Vec<_>>()
        )
    };
    use Wohnt::*;
    assert_eq!(
        w(
            "Taufe",
            rollen(&["Täufling", "Vater", "Mutter", "Pate", "Patin", "Taufender"])
        ),
        [Ja, Ja, Ja, Nein, Nein, Nein]
    );
    // Tod: bei einem Kind die Eltern, sonst der Ehepartner.
    assert_eq!(
        w(
            "Tod",
            json!([{"rolle": "verstorben", "bezeichnung": "Kind"}, {"rolle": "Vater"}, {"rolle": "Mutter"}])
        ),
        [Ja, Ja, Ja]
    );
    assert_eq!(
        w("Tod", rollen(&["verstorben", "Ehefrau", "Vater"])),
        [Ja, Ja, Nein]
    );
    assert_eq!(w("Tod", rollen(&["verstorben", "Vater"])), [Ja, Fragen]);
    assert_eq!(
        w(
            "Trauung",
            rollen(&[
                "Bräutigam",
                "Braut",
                "Vater des Bräutigams",
                "Mutter der Braut",
                "Zeuge"
            ])
        ),
        [ZurTrauungGenannt, ZurTrauungGenannt, Nein, Nein, Nein]
    );
    assert_eq!(
        w("Trauung", rollen(&["Braut oder Mutter der Braut"])),
        [Fragen]
    );
    assert_eq!(w("Notiz", rollen(&["Vater", "genannt"])), [Ja, Ja]);
    assert_eq!(
        w("Konfirmation", rollen(&["Konfirmand", "Vater"])),
        [Ja, Ja]
    );
    assert_eq!(
        w("Jahrtag", rollen(&["verstorben", "Ehefrau"])),
        [Nein, Nein]
    );
}

#[test]
fn unbekannte_rolle_wird_gefragt() {
    let e = eintrag(
        "Trauung",
        "1808",
        "12",
        json!([{"rolle": "Braut oder Mutter der Braut", "name": "Muster"}]),
    );
    let mut a = ablage();
    let gefragt = |a: &Ablage| {
        mit(vec![e.clone()], a)
            .fragen
            .iter()
            .any(|f| matches!(f, Frage::Rolle(_)))
    };
    assert!(gefragt(&a));
    antworten(
        &mut a,
        "e-1",
        Some((0, "Braut oder Mutter der Braut")),
        "wohnt",
        "ja",
        "Braut oder Mutter der Braut",
    );
    assert!(!gefragt(&a));
    assert_eq!(
        mit(vec![e.clone()], &a).eintraege[0].personen[0].wohnt,
        Wohnt::Ja
    );
}

#[test]
fn taufe_ohne_kind_ergibt_kind() {
    let f = rechnen(vec![taufe("1808", "12", "Gg.", "Muster", "")]);
    let k = f.eintraege[0].personen.last().unwrap();
    assert_eq!(
        (k.ort.platz, k.ort.rolle.as_str()),
        (OHNE_PLATZ, "Täufling")
    );
    assert_eq!(k.anzeige(), "Kind (ohne Namen)");
    assert_eq!(k.wohnt, Wohnt::Ja);
    // Genannt: kein zweites.
    let mut e = taufe("1808", "12", "Gg.", "Muster", "");
    e["personen"]
        .as_array_mut()
        .unwrap()
        .push(json!({"rolle": "Täufling", "vorname": "Eva"}));
    assert_eq!(rechnen(vec![e]).eintraege[0].personen.len(), 2);
}

#[test]
fn kind_erbt_nachnamen_als_vermutet() {
    let mut e = taufe("1808", "12", "Gg.", "Muster", "");
    e["personen"]
        .as_array_mut()
        .unwrap()
        .push(json!({"rolle": "Täufling", "vorname": "Eva"}));
    let f = rechnen(vec![e]);
    let n = &f.eintraege[0].personen[1].name;
    assert_eq!(
        (n.wert.as_deref(), &n.grund, n.vermutet, n.sicherheit),
        (Some("Muster"), &Grund::VomVater, true, Sicherheit::Klar)
    );
}

fn mueller(datum: &str, vorname: &str) -> Value {
    taufe(datum, "114", vorname, "Beispiel", "Müller")
}

#[test]
fn drei_taufen_ein_vater() {
    let f = rechnen(vec![
        mueller("1806", "Mich."),
        mueller("1808", "Michael"),
        mueller("1811", "M."),
    ]);
    assert_eq!(menschen(&f), [["e-1", "e-2"]]);
    assert!(f.menschen[0].automatisch);
    let vornamen: Vec<_> = f
        .fragen
        .iter()
        .filter_map(|q| match q {
            Frage::Abkuerzung { kurz, orte, .. } => Some((kurz.as_str(), orte.len())),
            _ => None,
        })
        .collect();
    assert_eq!(vornamen, [("M.", 1)]);
    // Beantwortet gehört auch die dritte dazu.
    let mut a = ablage();
    antworten(
        &mut a,
        "e-3",
        Some((0, "Vater")),
        "vorname",
        "Michael",
        "M.",
    );
    let f = mit(
        vec![
            mueller("1806", "Mich."),
            mueller("1808", "Michael"),
            mueller("1811", "M."),
        ],
        &a,
    );
    assert_eq!(menschen(&f), [["e-1", "e-2", "e-3"]]);
}

#[test]
fn tod_dazwischen_fragt() {
    let tod = eintrag(
        "Tod",
        "1808",
        "114",
        json!([{"rolle": "verstorben", "vorname": "Mich.", "name": "Beispiel", "beruf": "Müller"}]),
    );
    let f = rechnen(vec![
        mueller("1806", "Mich."),
        tod,
        mueller("1811", "Mich."),
    ]);
    assert_eq!(menschen(&f), [["e-1", "e-2"]]);
    assert_eq!(personenfragen(&f), [["e-2", "e-3"]]);
}

#[test]
fn andere_mutter_fragt() {
    let mut a = mueller("1806", "Mich.");
    mutter(&mut a, "Eva");
    let mut b = mueller("1811", "Mich.");
    mutter(&mut b, "Anna");
    let f = rechnen(vec![a, b]);
    assert!(menschen(&f).is_empty());
    assert_eq!(personenfragen(&f), [["e-1", "e-2"]]);
}

#[test]
fn alt_und_jung_getrennt() {
    let mut a = mueller("1806", "Mich.");
    a["personen"][0]["stand"] = json!("alt");
    let mut b = mueller("1808", "Mich.");
    b["personen"][0]["stand"] = json!("jung");
    let f = rechnen(vec![a, b, mueller("1809", "Mich.")]);
    assert!(menschen(&f).is_empty());
    // Der dritte könnte jeder von beiden sein.
    assert_eq!(personenfragen(&f), [["e-1", "e-2", "e-3"]]);
}

#[test]
fn kette_ueber_zehn_jahre() {
    let f = rechnen(vec![
        mueller("1800", "Mich."),
        mueller("1808", "Mich."),
        mueller("1816", "Mich."),
    ]);
    assert_eq!(menschen(&f), [["e-1", "e-2", "e-3"]]);
    let f = rechnen(vec![mueller("1800", "Mich."), mueller("1811", "Mich.")]);
    assert!(menschen(&f).is_empty());
    assert_eq!(personenfragen(&f).len(), 1);
}

#[test]
fn ohne_haus_nie_automatisch() {
    let e = vec![
        mueller("1806", "Mich."),
        taufe("1808", "", "Mich.", "Beispiel", "Müller"),
    ];
    let f = rechnen(e.clone());
    assert!(menschen(&f).is_empty());
    assert_eq!(personenfragen(&f), [["e-1", "e-2"]]);
    // Auch nicht mit bestätigtem, weiterhin vermutetem Haus.
    let mut a = ablage();
    antworten(&mut a, "e-2", None, "hausnummer", "114", "");
    assert!(menschen(&mit(e, &a)).is_empty());
}

#[test]
fn anderes_haus_oder_anderer_beruf_ist_jemand_anderes() {
    let f = rechnen(vec![
        mueller("1806", "Mich."),
        taufe("1808", "90", "Mich.", "Beispiel", "Müller"),
        taufe("1809", "114", "Mich.", "Beispiel", "Schmied"),
    ]);
    assert!(menschen(&f).is_empty() && personenfragen(&f).is_empty());
}

fn beide() -> Vec<Genannt> {
    ["e-1", "e-2"]
        .map(|e| Genannt {
            ort: vater(e),
            geschrieben: "Mich. Beispiel".into(),
        })
        .to_vec()
}

fn zusammen() -> Gruppenantwort {
    Gruppenantwort::Zusammen {
        wer: beide(),
        vorname: None,
        name: None,
    }
}

#[test]
fn getrennt_bleibt_getrennt() {
    let mut a = ablage();
    let einzeln = beide().into_iter().map(|g| vec![g]).collect();
    a.regeln.gruppen = vec![Gruppenantwort::Getrennt(einzeln), zusammen()];
    let f = mit(vec![mueller("1806", "Mich."), mueller("1808", "Mich.")], &a);
    assert!(menschen(&f).is_empty() && personenfragen(&f).is_empty());
    // Zusammen von Hand, auch wo die Regeln fragen.
    let mut a = ablage();
    a.regeln.gruppen.push(zusammen());
    let f = mit(
        vec![
            mueller("1806", "Mich."),
            taufe("1808", "", "Mich.", "Beispiel", "Müller"),
        ],
        &a,
    );
    assert_eq!(menschen(&f), [["e-1", "e-2"]]);
    assert!(!f.menschen[0].automatisch && personenfragen(&f).is_empty());
}

#[test]
fn paten_nie_automatisch() {
    let mut e = vec![mueller("1806", "Mich."), mueller("1808", "Mich.")];
    e[1]["personen"][0]["rolle"] = json!("Pate");
    let f = rechnen(e);
    assert!(menschen(&f).is_empty() && personenfragen(&f).is_empty());
}

#[test]
fn fragen_nur_im_umfang() {
    let mut b = bestand(vec![taufe("1808", "12", "M.", "Muster", "")]);
    b.insert(
        "VI/SAM_9002.json".into(),
        seite(vec![
            taufe("1809", "13", "X.", "Mustter", ""),
            taufe("1809", "330 1/9", "Gg.", "Muster", ""),
        ]),
    );
    let f = |u| -> Vec<String> {
        berechnen(&b, &ablage(), None, u)
            .fragen
            .iter()
            .map(Frage::schluessel)
            .collect()
    };
    assert_eq!(f(None).len(), 3);
    assert_eq!(f(Some("V")), ["vorname:M."]);
    assert_eq!(f(Some("VI")).len(), 2);
}

#[test]
fn familienname_wird_am_eintrag_nie_gefragt() {
    let f = rechnen(vec![
        taufe("1808", "12", "Mich.", "Muster", ""),
        taufe("1809", "13", "Gg.", "Mustter", ""),
        taufe("1810", "14", "Gg.", "Musterin", ""),
        // Unsicheres und Unlesbares klärt „Prüfen“.
        taufe("1811", "15", "Gg.", "[?Musster]", ""),
        taufe("1812", "16", "Gg.", "[?]", ""),
    ]);
    assert!(f.fragen.is_empty(), "{:?}", f.fragen);
    let namen: Vec<_> = f
        .eintraege
        .iter()
        .map(|e| e.personen[0].name.wert.as_deref().unwrap_or("–"))
        .collect();
    assert_eq!(namen, ["Muster", "Mustter", "Musterin", "Musster", "–"]);
}

#[test]
fn berechnen_ist_stabil() {
    let e: Vec<Value> = (0..40)
        .map(|i| {
            taufe(
                &(1800 + i % 15).to_string(),
                if i % 5 == 0 { "" } else { "114" },
                ["Mich.", "M.", "Gg."][i % 3],
                ["Muster", "Mustter"][i % 2],
                "Müller",
            )
        })
        .collect();
    let a = rechnen(e.clone());
    let b = rechnen(e);
    assert_eq!(format!("{a:?}"), format!("{b:?}"));
    let s: Vec<_> = a.fragen.iter().map(Frage::schluessel).collect();
    let einmal: std::collections::BTreeSet<_> = s.iter().collect();
    assert_eq!(einmal.len(), s.len(), "{s:?}");
}

#[test]
fn kurzschrift_nirgends() {
    let mut e = taufe("1808", "12", "Mich.", "Muster", "Zwilling");
    e["zeilentext"] = json!("Mich. Muster ⟨Zwilling⟩ 12");
    let mut n = taufe("1809", "12", "Mich.", "Drilling", "");
    n["zeilentext"] = json!("Mich. ⟨Drilling⟩ 12");
    let f = rechnen(vec![e, n]);
    let alles = format!("{f:?}");
    assert!(!alles.contains("willing") && !alles.contains("rilling"));
    assert!(f.fragen.iter().any(|q| matches!(q, Frage::Ungelesen(..))));
}

#[test]
#[ignore = "Zeitmessung, im Release-Bau ausführen"]
fn schnell_genug() {
    let mut b = BTreeMap::new();
    for s in 0..500 {
        let e = (0..10)
            .map(|i| {
                let k = s * 10 + i;
                let name = format!(
                    "Name{}",
                    ["a", "b", "c", "d", "e", "f"][k % 6].repeat(1 + k % 17)
                );
                taufe(
                    &(1800 + k % 60).to_string(),
                    &if k % 5 == 0 {
                        String::new()
                    } else {
                        (k % 170).to_string()
                    },
                    ["Mich.", "Gg.", "Jos."][k % 3],
                    &name,
                    ["Bauer", "Müller"][k % 2],
                )
            })
            .collect();
        b.insert(format!("V/SAM_{}.json", 1000 + s), seite(e));
    }
    let t = std::time::Instant::now();
    let f = berechnen(&b, &ablage(), None, None);
    let d = t.elapsed();
    println!(
        "{} Einträge, {} Fragen, {d:?}",
        f.eintraege.len(),
        f.fragen.len()
    );
    assert!(d.as_secs_f64() < 1.0, "{d:?}");
}

/// Kurz, was sie heißt, wer es festgelegt hat und an wie vielen Stellen sie steht.
fn kuerzel(f: &Fassung) -> Vec<(&str, String, Festgelegt, usize)> {
    f.abkuerzungen
        .iter()
        .map(|a| {
            (
                a.kurz.as_str(),
                a.heisst.join("/"),
                a.festgelegt,
                a.stellen.len(),
            )
        })
        .collect()
}

#[test]
fn abkuerzungen_mit_stellen() {
    let e = || {
        vec![
            taufe("1808", "1", "Joh.", "Muster", "Häck."),
            taufe("1809", "2", "Joh. Gg.", "Anders", "Häck."),
            taufe("1810", "3", "[?Xyl.]", "Beispiel", "Weber"),
        ]
    };
    let mut a = ablage();
    let f = mit(e(), &a);
    assert_eq!(
        kuerzel(&f),
        [
            ("Gg.", "Georg".to_owned(), Festgelegt::Mitgeliefert, 1),
            ("Joh.", "Johann/Johannes".to_owned(), Festgelegt::Offen, 2),
            ("Häck.", String::new(), Festgelegt::Offen, 2),
        ],
        "unsicher Gelesenes klärt „Prüfen“"
    );
    let s: Vec<_> = f.fragen.iter().map(Frage::schluessel).collect();
    assert_eq!(s, ["vorname:Joh.", "beruf:Häck."]);

    // Einmal festgelegt, gilt es überall; eine Stelle weicht ab und bleibt dabei.
    a.regeln
        .abkuerzungen
        .insert("Joh.".into(), vec!["Johann".into()]);
    a.regeln
        .abkuerzungen_beruf
        .insert("Häck.".into(), vec!["Häcker".into()]);
    a.regeln
        .abkuerzungen_beruf
        .insert("Wgn.".into(), vec!["Wagner".into()]);
    antworten(
        &mut a,
        "e-1",
        Some((0, "Vater")),
        "vorname",
        "Johannes",
        "Joh.",
    );
    let f = mit(e(), &a);
    assert_eq!(
        kuerzel(&f)[1..],
        [
            ("Joh.", "Johann".to_owned(), Festgelegt::Projekt, 2),
            ("Häck.", "Häcker".to_owned(), Festgelegt::Projekt, 2),
            ("Wgn.", "Wagner".to_owned(), Festgelegt::Projekt, 0),
        ]
    );
    let hier: Vec<_> = f.abkuerzungen[1]
        .stellen
        .iter()
        .map(|s| s.hier.as_deref())
        .collect();
    assert_eq!(hier, [Some("Johannes"), None]);
    let p = |i: usize| &f.eintraege[i].personen[0];
    assert_eq!(p(0).vorname.wert.as_deref(), Some("Johannes"));
    assert_eq!(p(1).vorname.wert.as_deref(), Some("Johann Georg"));
    assert_eq!(p(0).beruf.wert.as_deref(), Some("Häcker"));
    assert!(f.fragen.is_empty(), "{:?}", f.fragen);
}

#[test]
fn einzeln_beantwortet_ist_nicht_offen() {
    let mut a = ablage();
    antworten(
        &mut a,
        "e-1",
        Some((0, "Vater")),
        "vorname",
        "Johannes",
        "Joh.",
    );
    let f = mit(vec![taufe("1808", "1", "Joh.", "Muster", "")], &a);
    assert_eq!(f.abkuerzungen[0].festgelegt, Festgelegt::Einzeln);
    assert!(f.fragen.is_empty());
}
