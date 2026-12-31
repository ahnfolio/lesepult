//! `lesepult --mcp` und der Bereich „Aufbereiten“: Fragen lesen, Vorschläge machen, Einträge
//! schreiben. Alles erfunden, alles unter `tempfile`.

use std::path::{Path, PathBuf};

use lesepult_app::mcp::{Quellen, antwort};
use lesepult_kern::eintragsarten::{Art, Arten, vorlagen};
use serde_json::{Value, json};

const S1: &str = "V/SAM_9001.json";
const S2: &str = "V/SAM_9002.json";

struct Probe {
    _dir: tempfile::TempDir,
    q: Quellen,
    daten: PathBuf,
}

fn schreiben(daten: &Path, rel: &str, v: &Value) {
    let p = daten.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, v.to_string()).unwrap();
}

/// Zwei Seiten: auf der ersten „Joh. Beispiel“ und eine Taufe, deren Vorname Kurzschrift ist; auf
/// der zweiten ein Eintrag mit id ohne Haus und ohne Datum.
fn projekt() -> Probe {
    let dir = tempfile::tempdir().unwrap();
    let daten = dir.path().join("Musterdorf");
    schreiben(
        &daten,
        "projekt.json",
        &json!({"titel": "Musterdorf", "muster": "frei", "zusaetze": ["eintraege"]}),
    );
    let taufe = |n: i64, vor: &str, name: &str, haus: &str| {
        json!({"art": "Taufe", "datum": "1808-03-03", "hausnummer": haus, "zeilen": [n],
            "personen": [{"rolle": "Vater", "vorname": vor, "name": name}]})
    };
    schreiben(
        &daten,
        S1,
        &json!({
            "zeilen": [
                {"n": 1, "text": "Joh. Beispiel 31"},
                {"n": 2, "text": "[?Geheimwort] Muster 12", "unsicher": [
                    {"stelle": "[?Geheimwort]", "lesarten": ["Geheimwort"], "kurzschrift": {"zeichen": ["k-k"]}}]},
            ],
            "eintraege": [taufe(1, "Joh.", "Beispiel", "31"), taufe(2, "Geheimwort", "Muster", "12")],
        }),
    );
    let mut ohne = taufe(1, "Hsgg.", "Muster", "");
    ohne["id"] = json!("e-0a1b2c3d");
    ohne["datum"] = Value::Null;
    schreiben(
        &daten,
        S2,
        &json!({"geprueft": true, "zeilen": [{"n": 1, "text": "Hsgg. Muster"}], "eintraege": [ohne]}),
    );
    let einstellungen = dir.path().join("einstellungen.json");
    std::fs::write(&einstellungen, json!({"zuletzt": [daten]}).to_string()).unwrap();
    let q = Quellen {
        einstellungen: Some(einstellungen),
        heim: None,
        arbeit_wurzel: dir.path().join("arbeit"),
        programm: Default::default(),
    };
    Probe {
        _dir: dir,
        q,
        daten,
    }
}

impl Probe {
    fn rufen(&self, name: &str, mut a: Value) -> (bool, String) {
        a["projekt"] = json!("Musterdorf");
        let m = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": {"name": name, "arguments": a}});
        let r = antwort(&self.q, m.to_string().as_bytes()).unwrap();
        let r = &r["result"];
        let text = r["content"][0]["text"].as_str().unwrap_or_default();
        (r["isError"] == false, text.to_owned())
    }

    fn vorschlagen(&self, v: Value) -> (bool, String) {
        self.rufen("aufbereiten_vorschlagen", json!({"vorschlaege": v}))
    }

    fn datei(&self, rel: &str) -> Value {
        serde_json::from_slice(&std::fs::read(self.daten.join(rel)).unwrap()).unwrap()
    }

    fn vorschlaege(&self, rel: &str) -> Value {
        self.datei(&format!("_aufbereitung/vorschlaege/{rel}"))["vorschlaege"].clone()
    }

    fn abbild(&self) -> Vec<(PathBuf, Vec<u8>)> {
        fn rein(d: &Path, aus: &mut Vec<(PathBuf, Vec<u8>)>) {
            for e in std::fs::read_dir(d).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    rein(&p, aus);
                } else {
                    aus.push((p.clone(), std::fs::read(&p).unwrap()));
                }
            }
        }
        let mut aus = Vec::new();
        rein(&self.daten, &mut aus);
        aus.sort();
        aus
    }
}

fn hsgg(wert: &str) -> Value {
    json!({"stelle": "V/SAM_9002.json#e-0a1b2c3d#0:vorname", "geschrieben": "Hsgg.",
        "wert": wert, "grund": "„Hs.“ steht anderswo für Hans."})
}

fn joh() -> Value {
    json!({"stelle": "V/SAM_9001.json##1#0:vorname", "geschrieben": "Joh.",
        "wert": "Johannes", "grund": "Beim Tod steht Johannes."})
}

#[test]
fn fragen_nennen_stelle_und_geschriebenes() {
    let p = projekt();
    let vorher = p.abbild();
    let (gut, t) = p.rufen("aufbereiten_fragen", json!({}));
    assert!(gut, "{t}");
    for teil in [
        "V/SAM_9001.json##1#0:vorname\n",
        "geschrieben: „Joh.“",
        "Johann, Johannes",
        "Taufe 1808, Zeile 1: Joh. Beispiel, 31",
        "V/SAM_9002.json#e-0a1b2c3d#0:vorname\n",
        "V/SAM_9002.json#e-0a1b2c3d:datum\n",
        "1 Frage zu Kurzschrift",
    ] {
        assert!(t.contains(teil), "„{teil}“ fehlt:\n{t}");
    }
    let (_, t) = p.rufen("aufbereiten_fragen", json!({"seite": S2}));
    assert!(t.contains("Hsgg.") && !t.contains("Joh."), "{t}");
    let (_, t) = p.rufen("aufbereiten_fragen", json!({"band": "VI"}));
    assert!(t.starts_with("Keine offene Frage"), "{t}");
    let (_, t) = p.rufen("aufbereiten_fragen", json!({"hoechstens": 1}));
    assert!(t.contains("es gibt mehr"), "{t}");
    assert_eq!(p.abbild(), vorher, "Fragen ändert nichts");
}

/// War die KI unsicher, bleibt die Frage offen.
#[test]
fn unsicheres_ist_keine_antwort() {
    let p = projekt();
    let seite = p.datei(S2);
    let mut v = hsgg("Hans Georg");
    v["unsicher"] = json!(true);
    let (gut, t) = p.vorschlagen(json!([v]));
    assert!(
        gut && t.contains("Eingetragen: 1, davon unsicher: 1"),
        "{t}"
    );
    assert_eq!(
        p.vorschlaege(S2),
        json!([{"eintrag": "e-0a1b2c3d", "person": [0, "Vater"], "feld": "vorname",
            "wert": "Hans Georg", "grund": "„Hs.“ steht anderswo für Hans.", "geschrieben": "Hsgg."}])
    );
    assert!(!p.daten.join("_aufbereitung/seiten").exists());
    assert_eq!(p.datei(S2), seite, "die Abschrift bleibt");
    let (_, t) = p.rufen("aufbereiten_fragen", json!({"seite": S2}));
    assert!(
        t.contains("schon vorgeschlagen: „Hans Georg“, unsicher"),
        "{t}"
    );
}

/// War sie sicher, gilt es gleich, bleibt aber als ungeprüft erkennbar.
#[test]
fn sicheres_gilt_gleich() {
    let p = projekt();
    let seite = p.datei(S2);
    let (gut, t) = p.vorschlagen(json!([hsgg("Hans Georg")]));
    assert!(gut && t.contains("davon unsicher: 0"), "{t}");
    assert_eq!(p.vorschlaege(S2)[0]["sicher"], true);
    assert_eq!(p.datei(S2), seite, "die Abschrift bleibt");
    let (_, t) = p.rufen("aufbereiten_fragen", json!({"seite": S2}));
    assert!(
        t.contains("von der KI eingetragen: „Hans Georg“, gilt, noch nicht geprüft"),
        "{t}"
    );
}

#[test]
fn eintrag_ohne_id_bekommt_eine() {
    let p = projekt();
    let mut vorher = p.datei(S1);
    let (gut, t) = p.vorschlagen(json!([joh()]));
    assert!(gut, "{t}");
    let mut nachher = p.datei(S1);
    let id = nachher["eintraege"][0]["id"].clone();
    assert!(id.as_str().unwrap().starts_with("e-"));
    assert_eq!(p.vorschlaege(S1)[0]["eintrag"], id);
    for s in [&mut vorher, &mut nachher] {
        for e in s["eintraege"].as_array_mut().unwrap() {
            e.as_object_mut().unwrap().remove("id");
        }
    }
    assert_eq!(vorher, nachher, "sonst ändert sich nichts");
}

#[test]
fn werte_werden_geprueft() {
    let p = projekt();
    let ort = "V/SAM_9002.json#e-0a1b2c3d";
    let v = |feld: &str, wert: &str| json!({"stelle": format!("{ort}:{feld}"), "geschrieben": "", "wert": wert, "grund": "Reihenfolge."});
    let (gut, t) = p.vorschlagen(json!([v("datum", "3. März 1809")]));
    assert!(gut, "{t}");
    assert_eq!(p.vorschlaege(S2)[0]["wert"], "1809-03-03");
    let vorher = p.abbild();
    let mit = |k: &str, w: Value| {
        let mut x = hsgg("Hans");
        x[k] = w;
        x
    };
    for falsch in [
        v("datum", "bald"),
        mit("wert", json!("")),
        mit("wert", json!("Hans\nGeorg")),
        mit("wert", json!("⟨Hans⟩")),
        mit("wert", json!("[?Hans]")),
        mit("grund", json!(" ")),
        mit("grund", json!("⟨Kind⟩ steht da")),
        mit("grund", json!("x".repeat(400))),
        mit("geschrieben", json!("Hs.")),
        mit("stelle", json!("V/SAM_9002.json#e-0a1b2c3d#7:vorname")),
        mit("stelle", json!("../geheim.json#e-1#0:vorname")),
    ] {
        // Ein Fehler, und auch der richtige Vorschlag daneben wird nicht geschrieben.
        let (gut, t) = p.vorschlagen(json!([joh(), falsch]));
        assert!(!gut && t.contains("ichts "), "{falsch}: {t}");
        assert_eq!(p.abbild(), vorher, "{falsch}");
    }
    assert!(!p.vorschlagen(json!([])).0);
    assert!(!p.vorschlagen(json!([joh(), joh()])).0, "doppelt");
}

#[test]
fn abgelehntes_kommt_nicht_wieder() {
    let p = projekt();
    schreiben(
        &p.daten,
        &format!("_aufbereitung/seiten/{S2}"),
        &json!({"antworten": [], "vorschlaege_abgelehnt": [
            {"eintrag": "e-0a1b2c3d", "person": [0, "Vater"], "feld": "vorname", "wert": "Hans"}]}),
    );
    let (gut, t) = p.vorschlagen(json!([hsgg("Hans")]));
    assert!(!gut && t.contains("abgelehnt"), "{t}");
    let (_, t) = p.rufen("aufbereiten_fragen", json!({"seite": S2}));
    assert!(t.contains("abgelehnt: „Hans“"), "{t}");
    assert!(p.vorschlagen(json!([hsgg("Hans Georg")])).0);
}

#[test]
fn kurzschrift_verdeckt_und_abgelehnt() {
    let p = projekt();
    let (_, t) = p.rufen("aufbereiten_fragen", json!({}));
    assert!(!t.contains("Geheimwort"), "{t}");
    assert!(!t.contains("##2#0"), "keine Stelle dafür: {t}");
    for geschrieben in ["", "Geheimwort"] {
        let (gut, t) = p.vorschlagen(json!([{"stelle": "V/SAM_9001.json##2#0:vorname",
            "geschrieben": geschrieben, "wert": "Hans", "grund": "Vom Foto."}]));
        assert!(!gut && !t.contains("Geheimwort"), "{t}");
    }
    assert!(!p.daten.join("_aufbereitung").exists());
}

impl Probe {
    fn fassung(&self, rel: &str) -> String {
        let (gut, t) = self.rufen("eintraege_lesen", json!({"seite": rel}));
        assert!(gut, "{t}");
        let t = t.split("Fassung ").nth(1).unwrap();
        t.lines().next().unwrap().to_owned()
    }

    fn eintragen(&self, rel: &str, eintraege: Value, ueberschreiben: bool) -> (bool, String) {
        let fassung = self.fassung(rel);
        self.rufen(
            "eintraege_schreiben",
            json!({"seite": rel, "fassung": fassung, "eintraege": eintraege,
                "ueberschreiben": ueberschreiben}),
        )
    }
}

#[test]
fn eintraege_lesen_verdeckt_kurzschrift() {
    let p = projekt();
    let vorher = p.abbild();
    let (gut, t) = p.rufen("eintraege_lesen", json!({"seite": S1}));
    assert!(gut, "{t}");
    let zeile = |n: &str| {
        let z = t.lines().find_map(|z| z.strip_prefix(n)).unwrap();
        serde_json::from_str::<Value>(z).unwrap()
    };
    assert_eq!(
        zeile("1: "),
        json!({"art": "Taufe", "zeilen": [1], "datum": "1808-03-03", "hausnummer": "31",
            "personen": [{"person": 1, "rolle": "Vater", "vorname": "Joh.", "name": "Beispiel"}]})
    );
    assert_eq!(zeile("2: ")["personen"][0]["vorname"], "⟨?⟩");
    assert!(!t.contains("Geheimwort"), "{t}");
    assert_eq!(p.abbild(), vorher);
}

#[test]
fn eintrag_anlegen() {
    let p = projekt();
    let vorher = p.datei(S1);
    let (gut, t) = p.eintragen(
        S1,
        json!([{"art": "Tod", "zeilen": [1], "datum": "1808-04", "hausnummer": "31 ½",
            "personen": [{"rolle": "verstorben", "vorname": "[?Anna]", "name": "Beispiel"},
                {"rolle": "Vater", "vorname": "Joh."}]}]),
        false,
    );
    assert!(gut && t.contains("Neu: 2"), "{t}");
    assert!(t.contains(&format!("Fassung {}", p.fassung(S1))), "{t}");
    let d = p.datei(S1);
    // Nach den Zeilen einsortiert, vor den Eintrag der zweiten Zeile.
    let e = &d["eintraege"][1];
    assert_eq!(
        (&e["art"], &e["zeilen"], &e["datum"], &e["hausnummer"]),
        (
            &json!("Tod"),
            &json!([1]),
            &json!("1808-04"),
            &json!("31 ½")
        )
    );
    assert_eq!(
        e["personen"],
        json!([{"rolle": "verstorben", "von_ki": ["rolle", "vorname", "name"], "vorname": "[?Anna]", "name": "Beispiel"},
            {"rolle": "Vater", "von_ki": ["rolle", "vorname"], "vorname": "Joh."}])
    );
    // Bleibend vermerkt; was die KI nicht angefasst hat, bekommt nichts.
    assert_eq!(e["ki"], json!({"programm": null}));
    assert_eq!(d["eintraege"][0], vorher["eintraege"][0]);
    assert_eq!(d["eintraege"][2], vorher["eintraege"][1]);
    assert_eq!(d["zeilen"], vorher["zeilen"]);
    assert_eq!(d["status"], "bearbeitung");
}

#[test]
fn vorhandenes_bleibt_ohne_wunsch() {
    let p = projekt();
    let neu = json!([{"eintrag": 1, "datum": "1809", "bemerkung": "Zwilling",
        "personen": [{"person": 1, "vorname": "Johann", "beruf": "Weber"}, {"rolle": "Mutter", "name": "[?]"}]}]);
    let (gut, t) = p.eintragen(S1, neu.clone(), false);
    assert!(gut, "{t}");
    assert!(
        t.contains("Schon ausgefüllt: 1 datum, 1 Person 1 vorname"),
        "{t}"
    );
    let e = p.datei(S1)["eintraege"][0].clone();
    assert_eq!(
        (&e["datum"], &e["bemerkung"]),
        (&json!("1808-03-03"), &json!("Zwilling"))
    );
    assert_eq!(
        e["personen"],
        json!([{"rolle": "Vater", "vorname": "Joh.", "name": "Beispiel", "beruf": "Weber", "von_ki": ["beruf"]},
            {"rolle": "Mutter", "von_ki": ["rolle", "name"], "name": "[?]"}])
    );
    let ersetzen =
        json!([{"eintrag": 1, "datum": "1809", "personen": [{"person": 1, "vorname": "Johann"}]}]);
    let (gut, t) = p.eintragen(S1, ersetzen, true);
    assert!(gut && !t.contains("Schon"), "{t}");
    let e = p.datei(S1)["eintraege"][0].clone();
    assert_eq!(
        (&e["datum"], &e["personen"][0]["vorname"]),
        (&json!("1809"), &json!("Johann"))
    );
}

/// Auf einer geprüften Seite kommen nur Einträge dazu; Text und Stand bleiben.
#[test]
fn eintraege_auch_auf_gepruefter_seite() {
    let p = projekt();
    let lesen =
        || -> Value { serde_json::from_slice(&std::fs::read(p.daten.join(S2)).unwrap()).unwrap() };
    let vorher = lesen();
    let (gut, t) = p.eintragen(S2, json!([{"art": "Tod", "zeilen": [1]}]), false);
    assert!(gut, "{t}");
    let nachher = lesen();
    assert_eq!(nachher["eintraege"].as_array().unwrap().len(), 2);
    assert_eq!(nachher["zeilen"], vorher["zeilen"]);
    assert_eq!(nachher["geprueft"], json!(true));
    // Den Text ändert die KI dort weiterhin nie.
    let vorher = p.abbild();
    let fassung = p.fassung(S2);
    let (gut, t) = p.rufen(
        "zeilen_schreiben",
        json!({"seite": S2, "fassung": fassung, "ueberschreiben": true,
            "zeilen": [{"n": 1, "text": "Anderes"}]}),
    );
    assert!(!gut && t.contains("geprüft"), "{t}");
    assert_eq!(p.abbild(), vorher);
}

#[test]
fn abkuerzungen_ohne_eintraege() {
    let p = projekt();
    let ohne = json!({"zeilen": [{"n": 1, "text": "Xaverl. Muster, Ziegl. dahier"}, {"n": 2, "text": "⟨Zgl.⟩ Muster"}]});
    schreiben(&p.daten, S1, &ohne);
    let lesen = |a: Value| p.rufen("abkuerzungen_lesen", a);
    let (gut, t) = lesen(json!({}));
    assert!(gut && t.contains("\nZiegl., 1 Stelle: offen"), "{t}");
    assert!(t.contains("V/SAM_9001.json, Zeile 1: Xaverl."), "{t}");
    assert!(!t.contains("Zgl."), "Kurzschrift bleibt verborgen: {t}");

    let festlegen = |kurz: &str, wert: &str, unsicher: bool| {
        p.rufen(
            "abkuerzungen_festlegen",
            json!({"abkuerzungen": [{"kurz": kurz, "wert": wert, "grund": "Seite 1, Zeile 1", "unsicher": unsicher}]}),
        )
    };
    let vorher = p.abbild();
    for (kurz, wert) in [
        ("Fehlt.", "Fehler"),
        ("Ziegl.", ""),
        ("Ziegl.", "[?Ziegler]"),
        ("Ziegl.", "Ziegl."),
        ("Ziegl.", "⟨Ziegler⟩"),
    ] {
        let (gut, t) = festlegen(kurz, wert, false);
        assert!(
            !gut && t.contains("Nichts geschrieben"),
            "{kurz} {wert}: {t}"
        );
    }
    assert_eq!(p.abbild(), vorher);

    let text = std::fs::read(p.daten.join(S1)).unwrap();
    assert!(festlegen("Ziegl.", "Ziegler", false).0);
    assert!(lesen(json!({})).1.contains("von der KI: „Ziegler“, gilt"));
    assert!(festlegen("Ziegl.", "Ziegelmacher", true).0);
    let t = lesen(json!({})).1;
    assert!(
        t.contains("„Ziegelmacher“, unsicher") && !t.contains("„Ziegler“"),
        "{t}"
    );
    assert_eq!(
        std::fs::read(p.daten.join(S1)).unwrap(),
        text,
        "Abschrift bleibt"
    );

    // Was ein Mensch festgelegt oder abgelehnt hat, bleibt.
    schreiben(
        &p.daten,
        "_aufbereitung/regeln.json",
        &json!({"abkuerzungen_text": {"Ziegl.": ["Ziegler"]}, "abkuerzungen_ki_nein": {"Xaverl.": ["Xaver"]}}),
    );
    let (gut, t) = festlegen("Ziegl.", "Ziegelmacher", false);
    assert!(!gut && t.contains("steht schon fest"), "{t}");
    let (gut, t) = festlegen("Xaverl.", "Xaver", false);
    assert!(!gut && t.contains("abgelehnt"), "{t}");
    let t = lesen(json!({"alle": true})).1;
    assert!(t.contains("Ziegler (von einem Menschen festgelegt)"), "{t}");
}

#[test]
fn ein_fehler_schreibt_nichts() {
    let p = projekt();
    let vorher = p.abbild();
    let gut = json!({"art": "Tod", "zeilen": [1]});
    for falsch in [
        json!({"zeilen": [1]}),
        json!({"art": "Fest", "zeilen": [1]}),
        json!({"art": "Tod"}),
        json!({"art": "Tod", "zeilen": []}),
        json!({"art": "Tod", "zeilen": [9]}),
        json!({"art": "Tod", "zeilen": [1], "datum": "3. März"}),
        json!({"art": "Tod", "zeilen": [1], "datum": "1808-02-31"}),
        json!({"art": "Tod", "zeilen": [1], "hausnummer": "[?12]"}),
        json!({"art": "Tod", "zeilen": [1], "ursache": "⟨Fieber⟩"}),
        json!({"art": "Tod", "zeilen": [1], "ursache": "a\nb"}),
        json!({"art": "Tod", "zeilen": [1], "ursache": ""}),
        json!({"art": "Tod", "zeilen": [1], "ursache": 3}),
        json!({"art": "Tod", "zeilen": [1], "quelle": "x"}),
        json!({"art": "Tod", "zeilen": [1], "personen": [{"vorname": "Anna"}]}),
        json!({"art": "Tod", "zeilen": [1], "personen": [{"rolle": "Vater", "vorname": "halb [?offen"}]}),
        json!({"art": "Tod", "zeilen": [1], "personen": [{"rolle": "Vater", "alter": "3"}]}),
        json!({"art": "Tod", "zeilen": [1], "personen": [{"person": 1, "rolle": "Vater"}]}),
        json!({"eintrag": 7, "alter": "3 J."}),
        json!({"eintrag": 1, "personen": [{"person": 2, "beruf": "Weber"}]}),
        json!({"eintrag": 1}),
    ] {
        let (ok, t) = p.eintragen(S1, json!([gut, falsch]), true);
        assert!(!ok && t.contains("ichts geschrieben"), "{falsch}: {t}");
        assert_eq!(p.abbild(), vorher, "{falsch}");
    }
    assert!(!p.eintragen(S1, json!([]), false).0);
    let doppelt = json!([{"eintrag": 1, "alter": "3"}, {"eintrag": 1, "alter": "4"}]);
    assert!(!p.eintragen(S1, doppelt, false).0);
    let (ok, t) = p.rufen(
        "eintraege_schreiben",
        json!({"seite": S1, "fassung": "alt", "eintraege": [gut]}),
    );
    assert!(!ok && t.contains("inzwischen"), "{t}");
    assert_eq!(p.abbild(), vorher);
}

#[test]
fn eintraege_aendern_nie_kurzschrift() {
    let p = projekt();
    let neu =
        json!([{"eintrag": 2, "alter": "3 J.", "personen": [{"person": 1, "vorname": "Hans"}]}]);
    let (gut, t) = p.eintragen(S1, neu, true);
    assert!(gut && t.contains("Kurzschrift: 2 Person 1 vorname"), "{t}");
    assert!(!t.contains("Geheimwort"), "{t}");
    let e = p.datei(S1)["eintraege"][1].clone();
    assert_eq!(
        (&e["alter"], &e["personen"][0]["vorname"]),
        (&json!("3 J."), &json!("Geheimwort"))
    );
}

#[test]
fn lesung_von_kurzschrift_wird_nirgends_eingetragen() {
    let p = projekt();
    let vorher = p.abbild();
    for falsch in [
        json!({"art": "Tod", "zeilen": [2], "ursache": "Geheimwort"}),
        json!({"art": "Tod", "zeilen": [2], "personen": [{"rolle": "Vater", "vorname": "Geheimwort"}]}),
        json!({"eintrag": 2, "bemerkung": "Geheimwort"}),
        json!({"eintrag": 2, "personen": [{"rolle": "Mutter", "vorname": "Geheimwort"}]}),
    ] {
        let (gut, t) = p.eintragen(S1, json!([falsch]), true);
        assert!(!gut && t.contains("nur ein Mensch"), "{falsch}: {t}");
        assert!(!t.contains("Geheimwort"), "{t}");
        assert_eq!(p.abbild(), vorher);
    }
}

/// Andere Zeilen zu nennen hebt die Sperre nicht auf: Der Eintrag behält seine.
#[test]
fn andere_zeilen_heben_die_sperre_nicht_auf() {
    let p = projekt();
    let vorher = p.abbild();
    let neu = json!([{"eintrag": 2, "zeilen": [1],
        "personen": [{"rolle": "Mutter", "vorname": "Geheimwort"}]}]);
    let (gut, t) = p.eintragen(S1, neu, false);
    assert!(!gut && t.contains("nur ein Mensch"), "{t}");
    assert_eq!(p.abbild(), vorher);
}

/// Ein Projekt mit eigener Art „Brandkataster“ (Besitzer, Gebäude mit Anschlag).
fn mit_brandkataster() -> Probe {
    let p = projekt();
    let mut a = Arten::laden(&p.daten);
    let art = |a: &Art| a.schluessel == "Brandkataster";
    a.arten.push(vorlagen().into_iter().find(art).unwrap());
    a.speichern(&p.daten, "20261227-200000").unwrap();
    p
}

#[test]
fn eigene_arten_lesen_und_ausfuellen() {
    let p = mit_brandkataster();
    let (_, t) = p.rufen("eintraege_lesen", json!({"seite": S1}));
    for w in [
        "Brandkataster",
        "Besitzer",
        "datum = Jahr",
        "Anschlag (Betrag)",
    ] {
        assert!(t.contains(w), "„{w}“ fehlt: {t}");
    }
    let neu = json!([{"art": "Brandkataster", "zeilen": [1], "hausnummer": "31", "datum": "1808",
        "personen": [{"rolle": "Besitzer", "name": "Beispiel", "werte": {"Zusatz": "jung"}},
            {"rolle": "Besitzer", "name": "Muster", "folge": "danach"}],
        "listen": {"Gebäude": [{"werte": {"Gebäude": "Wohnhaus", "Anschlag": "400 fl."}},
            {"werte": {"Gebäude": "Scheune"}}]}}]);
    let (gut, t) = p.eintragen(S1, neu, false);
    assert!(gut, "{t}");
    let e = p.datei(S1)["eintraege"][1].clone();
    assert_eq!(
        e["personen"][0]["stand"], "jung",
        "übliches Feld bleibt am Platz"
    );
    assert_eq!(e["personen"][1]["folge"], "danach");
    let l = &e["listen"]["l-gebaeude"];
    assert_eq!(l[0]["werte"]["f-anschlag"], "400 fl.");
    assert_eq!(l[0]["von_ki"], json!(["f-gebaeude", "f-anschlag"]));

    // Ergänzen: Vorhandenes bleibt, die leere Angabe wird gefüllt.
    let mehr = json!([{"eintrag": 2, "listen": {"Gebäude": [
        {"zeile": 1, "werte": {"Anschlag": "500 fl."}}, {"zeile": 2, "werte": {"Anschlag": "150 fl."}}]}}]);
    let (gut, t) = p.eintragen(S1, mehr, false);
    assert!(gut && t.contains("Schon ausgefüllt: 2 Zeile 1"), "{t}");
    let l = p.datei(S1)["eintraege"][1]["listen"]["l-gebaeude"].clone();
    assert_eq!(l[0]["werte"]["f-anschlag"], "400 fl.");
    assert_eq!(l[1]["werte"]["f-anschlag"], "150 fl.");
    let (_, t) = p.rufen("eintraege_lesen", json!({"seite": S1}));
    assert!(t.contains(r#""Anschlag":"150 fl.""#), "{t}");
}

#[test]
fn eigene_felder_mit_fehlern_schreiben_nichts() {
    let p = mit_brandkataster();
    let vorher = p.abbild();
    let art = |mehr: Value| {
        let mut e = json!({"art": "Brandkataster", "zeilen": [2]});
        e.as_object_mut()
            .unwrap()
            .extend(mehr.as_object().unwrap().clone());
        e
    };
    for falsch in [
        art(json!({"werte": {"Farbe": "rot"}})),
        art(json!({"werte": "rot"})),
        art(json!({"listen": {"Wiesen": [{"werte": {"Anschlag": "1 fl."}}]}})),
        art(json!({"listen": {"Gebäude": [{"werte": {}}]}})),
        art(json!({"listen": {"Gebäude": [{"zeile": 1, "werte": {"Anschlag": "1 fl."}}]}})),
        art(json!({"listen": {"Gebäude": [{"werte": {"Abgang": "bald"}}]}})),
        art(json!({"listen": {"Gebäude": [{"werte": {"Gebäude": "Geheimwort"}}]}})),
        art(json!({"personen": [{"rolle": "Besitzer", "folge": "davor"}]})),
        json!({"art": "Taufe", "zeilen": [1], "werte": {"Anschlag": "1 fl."}}),
    ] {
        let (gut, t) = p.eintragen(S1, json!([falsch]), true);
        assert!(!gut && t.contains("ichts geschrieben"), "{falsch}: {t}");
        assert_eq!(p.abbild(), vorher, "{falsch}");
    }
}

/// Das Programm nennt sich beim Verbinden; der Name bleibt am Eintrag stehen.
#[test]
fn eintrag_merkt_sich_das_programm() {
    let p = projekt();
    let m = json!({"jsonrpc": "2.0", "id": 0, "method": "initialize",
        "params": {"protocolVersion": "2025-06-18", "capabilities": {},
            "clientInfo": {"name": "claude-ai", "version": "1"}}});
    antwort(&p.q, m.to_string().as_bytes()).unwrap();
    let vorher = p.datei(S1);
    let neu = json!([{"eintrag": 1, "bemerkung": "Zwilling"}]);
    let (gut, t) = p.eintragen(S1, neu, false);
    assert!(gut, "{t}");
    let d = p.datei(S1);
    assert_eq!(d["eintraege"][0]["ki"], json!({"programm": "Claude"}));
    assert_eq!(d["eintraege"][1], vorher["eintraege"][1]);
}
