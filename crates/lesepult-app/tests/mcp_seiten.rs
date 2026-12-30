//! KI-Anbindung: neue Seiten, Felder, Zeilen, Ersetzen, Nachschlagewerk. Fotos und Texte erfunden.

use std::path::{Path, PathBuf};

use lesepult_app::mcp::{Quellen, antwort};
use serde_json::{Value, json};

const P: &str = "Kirchenbuch";

/// Ein Foto mit zwei Blöcken untereinander zu je `zeilen` Strichen, die wie Schrift aussehen.
fn foto(pfad: &Path, zeilen: u32) {
    let mut b = image::RgbImage::from_pixel(900, 1200, image::Rgb([232, 224, 205]));
    for z in 0..zeilen {
        for (x0, x1, tiefer) in [(90, 800, 0), (90, 800, 560)] {
            let mitte = 150 + z * 60 + tiefer;
            for x in x0..x1 {
                if x % 48 > 38 {
                    continue; // Lücke zwischen den Wörtern
                }
                let welle = (f64::from(x) * 0.45).sin() * 9.0;
                for d in 0..4 {
                    let y = (f64::from(mitte) + welle) as u32 + d;
                    b.put_pixel(x, y, image::Rgb([45, 35, 30]));
                }
            }
        }
    }
    std::fs::create_dir_all(pfad.parent().unwrap()).unwrap();
    b.save(pfad).unwrap();
}

struct Probe {
    dir: tempfile::TempDir,
    q: Quellen,
}

/// Projekt `P` mit dem Fotoordner `Fotos`.
fn projekt(muster: &str) -> Probe {
    let dir = tempfile::tempdir().unwrap();
    // Wie die App: Die Einstellungen nennen den aufgelösten Pfad.
    let wurzel = dunce::canonicalize(dir.path()).unwrap();
    let daten = wurzel.join(P);
    std::fs::create_dir_all(&daten).unwrap();
    std::fs::create_dir_all(wurzel.join("Fotos")).unwrap();
    std::fs::write(
        daten.join("projekt.json"),
        json!({"muster": muster, "titel": "Probe", "zusaetze": ["eintraege"]}).to_string(),
    )
    .unwrap();
    let einstellungen = wurzel.join("einstellungen.json");
    let fotos = json!({daten.to_str().unwrap(): wurzel.join("Fotos")});
    std::fs::write(
        &einstellungen,
        json!({"zuletzt": [daten], "fotos": fotos}).to_string(),
    )
    .unwrap();
    let q = Quellen {
        einstellungen: Some(einstellungen),
        heim: None,
        arbeit_wurzel: wurzel.join("arbeit"),
        programm: Default::default(),
    };
    Probe { dir, q }
}

impl Probe {
    fn daten(&self) -> PathBuf {
        self.dir.path().join(P)
    }

    fn seite(&self, rel: &str, v: &Value) {
        let pfad = self.daten().join(rel);
        std::fs::create_dir_all(pfad.parent().unwrap()).unwrap();
        std::fs::write(pfad, v.to_string()).unwrap();
    }

    fn datei(&self, rel: &str) -> Value {
        serde_json::from_slice(&std::fs::read(self.daten().join(rel)).unwrap()).unwrap()
    }

    fn roh(&self, name: &str, mut a: Value) -> Value {
        a["projekt"] = json!(P);
        let m = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": name, "arguments": a}});
        antwort(&self.q, m.to_string().as_bytes()).unwrap()["result"].clone()
    }

    /// Alle Textteile der Antwort.
    fn rufen(&self, name: &str, a: Value) -> (bool, String) {
        let r = self.roh(name, a);
        let text = r["content"].as_array().unwrap().iter();
        let text = text.filter_map(|c| c["text"].as_str()).collect();
        (r["isError"] == false, text)
    }

    fn gut(&self, name: &str, a: Value) -> String {
        let (gut, t) = self.rufen(name, a);
        assert!(gut, "{name}: {t}");
        t
    }

    /// Es geht nicht, und keine Datei ändert sich.
    fn nicht(&self, name: &str, a: Value, grund: &str) {
        let vorher = abbild(&self.daten());
        let (gut, t) = self.rufen(name, a);
        assert!(!gut && t.contains(grund), "{name}: {t}");
        assert_eq!(abbild(&self.daten()), vorher);
    }

    fn fassung(&self, rel: &str) -> String {
        fassung(&self.gut("seite_lesen", json!({"seite": rel})))
    }

    /// Schreibt mit der jetzigen Fassung.
    fn mit(&self, rel: &str, mut a: Value) -> Value {
        a["seite"] = json!(rel);
        a["fassung"] = json!(self.fassung(rel));
        a
    }
}

fn fassung(t: &str) -> String {
    let rest = t.split("Fassung ").last().unwrap();
    rest.split_whitespace().next().unwrap().to_owned()
}

fn abbild(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut aus = Vec::new();
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            aus.extend(abbild(&p));
        } else {
            aus.push((p.clone(), std::fs::read(&p).unwrap()));
        }
    }
    aus.sort();
    aus
}

fn texte(s: &Value) -> Vec<&str> {
    let l = s["zeilen"].as_array().unwrap().iter();
    l.map(|z| z["text"].as_str().unwrap()).collect()
}

/// Vom Foto bis zur Abschrift mit Eintrag, ohne dass jemand in der App etwas tut.
#[test]
fn vom_foto_zur_abschrift() {
    let p = projekt("frei");
    p.seite("Heft/B00.json", &json!({"bild": "B00.jpg", "zeilen": []}));
    foto(&p.dir.path().join("Fotos/Heft/B01.jpg"), 8);
    foto(&p.dir.path().join("Fotos/Heft/B02.jpg"), 8);
    let t = p.gut("fotos_ohne_seite", json!({}));
    assert!(
        t.contains("2 ohne Seite:\n  Heft/B01.jpg\n  Heft/B02.jpg"),
        "{t}"
    );
    p.nicht(
        "seite_anlegen",
        json!({"fotos": ["Heft/B09.jpg"]}),
        "Kein Foto",
    );
    p.nicht("seite_anlegen", json!({"fotos": []}), "1 bis 10");
    let t = p.gut("seite_anlegen", json!({"fotos": ["Heft/B01.jpg"]}));
    assert!(t.starts_with("Angelegt: Heft/B01.json"), "{t}");
    let rel = "Heft/B01.json";
    assert_eq!(fassung(&t), p.fassung(rel));
    assert!(
        !p.daten().join("Heft/B02.json").exists(),
        "nur das genannte"
    );
    let vorher = p.datei(rel);
    let t = p.gut("seite_anlegen", json!({"fotos": ["Heft/B01.jpg"]}));
    assert!(t.contains("Schon vorhanden, unverändert: 1"), "{t}");
    assert_eq!(p.datei(rel), vorher);

    // Vorschau: Bild, Felder, Fassung; nichts geändert.
    let r = p.roh("felder_erkennen", json!({"seite": rel}));
    assert_eq!(r["content"][0]["type"], "image", "{r}");
    let t = r["content"][1]["text"].as_str().unwrap();
    // Wie viele es sind, ist Sache der Erkennung; übernommen wird genau das Gezeigte.
    let zahl = |wort: &str| -> usize {
        let vor = t.split(wort).next().unwrap();
        vor.split_whitespace().last().unwrap().parse().unwrap()
    };
    let (felder, zeilen) = (zahl(" Felder,"), zahl(" Zeilen erkannt"));
    assert!(t.starts_with("Vorschau, nichts geändert.") && felder > 1 && zeilen > 3);
    assert_eq!(p.datei(rel), vorher);

    // Drehen: Die Lagen drehen mit, und das Foto kommt gedreht.
    let a = json!({"kopf": "Taufen", "spalten": [0.4, 0.6], "drehung": 90});
    let t = p.gut("seite_einrichten", p.mit(rel, a));
    assert!(t.contains("Gesetzt: drehung, kopf, spalten"), "{t}");
    let r = p.roh("foto_ansehen", json!({"seite": rel}));
    assert_eq!(
        fassung(r["content"][1]["text"].as_str().unwrap()),
        p.fassung(rel)
    );
    p.gut("seite_einrichten", p.mit(rel, json!({"drehung": 0})));
    let t = p.gut("felder_erkennen", p.mit(rel, json!({"uebernehmen": true})));
    assert!(t.starts_with("Übernommen."), "{t}");
    let s = p.datei(rel);
    assert_eq!(s["felder"].as_array().unwrap().len(), felder);
    assert_eq!(s["zeilen"].as_array().unwrap().len(), zeilen);
    assert_eq!(s["seite_kopf"], "Taufen");
    let t = p.gut("seite_lesen", json!({"seite": rel}));
    assert!(t.contains("\nFeld 2:\n"), "{t}");

    let zeilen = json!([
        {"n": 1, "text": "Joh. [?Muster]\t⟨?⟩",
         "unsicher": [{"lesarten": ["Muster", "Mustor"], "grund": "e oder o"}]},
        {"n": 2, "text": "\" Maria"},
        {"n": 3, "text": "Anna Beispiel\t}"},
    ]);
    let t = p.gut("zeilen_schreiben", p.mit(rel, json!({"zeilen": zeilen})));
    assert!(t.contains("Eingetragen: 1, 2, 3"), "{t}");
    let s = p.datei(rel);
    assert_eq!(
        texte(&s)[..3],
        ["Joh. [?Muster]\t⟨?⟩", "\" Maria", "Anna Beispiel\t}"]
    );
    let u = &s["zeilen"][0]["unsicher"];
    assert_eq!(u.as_array().unwrap().len(), 1);
    assert_eq!(u[0]["lesarten"], json!(["Muster", "Mustor"]));
    assert_eq!(u[0]["grund"], "e oder o");
    assert_eq!(s["status"], "bearbeitung");
    let e = json!([{"art": "Taufe", "zeilen": [3], "personen": [{"rolle": "Mutter", "vorname": "Anna", "name": "Beispiel"}]}]);
    p.gut("eintraege_schreiben", p.mit(rel, json!({"eintraege": e})));
}

/// Nach dem Drehen stehen die alten leeren Zeilen falsch herum: Neu erkannt wird frisch. Eine
/// Zeile mit eigener Angabe bleibt.
#[test]
fn nach_dem_drehen_neu_erkannt() {
    let p = projekt("frei");
    p.seite("Heft/B00.json", &json!({"bild": "B00.jpg", "zeilen": []}));
    foto(&p.dir.path().join("Fotos/Heft/B01.jpg"), 8);
    p.gut("seite_anlegen", json!({"fotos": ["Heft/B01.jpg"]}));
    let rel = "Heft/B01.json";
    let t = p.gut("seite_einrichten", p.mit(rel, json!({"drehung": 180})));
    assert!(t.contains("neu erkennen"), "{t}");
    let neu = || {
        let t = p.gut("felder_erkennen", p.mit(rel, json!({"uebernehmen": true})));
        let vor = t.split(" Zeilen erkannt").next().unwrap();
        let erkannt: usize = vor.split_whitespace().last().unwrap().parse().unwrap();
        (erkannt, p.datei(rel))
    };
    let (erkannt, s) = neu();
    let zeilen = s["zeilen"].as_array().unwrap();
    assert_eq!(zeilen.len(), erkannt);
    for paar in zeilen.windows(2).filter(|p| p[0]["feld"] == p[1]["feld"]) {
        assert!(paar[0]["y"].as_f64() < paar[1]["y"].as_f64(), "{paar:?}");
    }

    let mut s = s.clone();
    s["zeilen"][1]["notiz"] = json!("Fleck");
    p.seite(rel, &s);
    let (_, s) = neu();
    let notizen = s["zeilen"].as_array().unwrap().iter();
    assert_eq!(notizen.filter(|z| z["notiz"] == "Fleck").count(), 1);
}

/// Beim Muster Dickert liegt die neue Seite im Band der Nachbarn aus demselben Fotoordner.
#[test]
fn seite_anlegen_dickert() {
    let p = projekt("dickert");
    let fotos = p.dir.path().join("Fotos");
    for f in [
        "VI_Buch/a/SAM_0001.JPG",
        "VI_Buch/a/SAM_0002.JPG",
        "Neu/SAM_0003.JPG",
        "VI_Buch/a/SAM_0004.JPG",
        "Neu/SAM_0004.JPG",
        "VI_Buch/a/Deckel.JPG",
    ] {
        foto(&fotos.join(f), 5);
    }
    let alt = json!({"schema": 1, "bild": "SAM_0001.JPG", "ordner": "VI_Buch", "unterordner": "a", "band": "VI",
        "arbeitskopie": "_bilder/VI/SAM_0001.jpg", "zeilen": [{"n": 1, "text": "Probe"}]});
    p.seite("VI/SAM_0001.json", &alt);
    let t = p.gut("fotos_ohne_seite", json!({}));
    assert!(
        t.contains("1 ohne Seite:\n  VI_Buch/a/SAM_0002.JPG\n"),
        "{t}"
    );
    assert!(
        t.contains("Neu/SAM_0003.JPG: Der Band ist nicht bekannt"),
        "{t}"
    );
    assert!(
        t.contains("Neu/SAM_0004.JPG: Ein anderes Foto heißt genauso"),
        "{t}"
    );
    assert!(t.contains("Deckel.JPG: In diesem Projekt heißen"), "{t}");
    p.nicht(
        "seite_anlegen",
        json!({"fotos": ["Neu/SAM_0003.JPG"]}),
        "Band ist nicht bekannt",
    );
    let t = p.gut(
        "seite_anlegen",
        json!({"fotos": ["VI_Buch/a/SAM_0002.JPG"]}),
    );
    assert!(t.contains("Angelegt: VI/SAM_0002.json"), "{t}");
    let s = p.datei("VI/SAM_0002.json");
    for (k, v) in [("ordner", "VI_Buch"), ("unterordner", "a"), ("band", "VI")] {
        assert_eq!(s[k], v);
    }
    assert!(s["zeilen"].as_array().unwrap().len() >= 5);
    assert_eq!(p.datei("VI/SAM_0001.json"), alt, "unverändert");
    // Das Foto findet sich über die neue Seite wieder.
    let r = p.roh("foto_ansehen", json!({"seite": "VI/SAM_0002.json"}));
    assert_eq!(r["isError"], false, "{r}");
}

const S: &str = "S.json";

fn seite_mit_text() -> Value {
    json!({
        "bild": "S.jpg", "foto": "S.jpg", "arbeitskopie": "_bilder/S.jpg", "seite_kopf": "Taufen",
        "felder": [
            {"id": "f-00000001", "kasten": [0.05, 0.05, 0.48, 0.9]},
            {"id": "f-00000002", "kasten": [0.52, 0.05, 0.95, 0.9]},
        ],
        "zeilen": [
            {"n": 1, "y": 0.1, "x0": 0.1, "x1": 0.4, "feld": "f-00000001", "text": "Joh. Muster, Bauer"},
            {"n": 2, "y": 0.15, "x0": 0.1, "x1": 0.4, "feld": "f-00000001", "text": "⟨Kind⟩ Anna"},
            {"n": 3, "y": 0.2, "x0": 0.1, "x1": 0.4, "feld": "f-00000001", "text": ""},
            {"n": 4, "y": 0.1, "x0": 0.6, "x1": 0.9, "feld": "f-00000002", "text": "Eva Muster"},
        ],
        "eintraege": [{"nr": 1, "art": "Taufe", "zeilen": [4], "personen": [{"rolle": "Mutter", "name": "Muster"}]}],
    })
}

/// Vorhandenes bleibt ohne ausdrücklichen Wunsch, eine geprüfte Seite immer.
#[test]
fn vorhandenes_bleibt() {
    let p = projekt("frei");
    foto(&p.dir.path().join("Fotos/S.jpg"), 8);
    p.seite(S, &seite_mit_text());
    let t = p.gut("seite_einrichten", p.mit(S, json!({"kopf": "Anders"})));
    assert!(t.contains("Schon ausgefüllt: kopf"), "{t}");
    assert_eq!(p.datei(S), seite_mit_text());
    let wunsch = "ausdrücklich verlangt";
    p.nicht(
        "seite_einrichten",
        p.mit(S, json!({"drehung": 180})),
        wunsch,
    );
    p.nicht(
        "felder_erkennen",
        p.mit(S, json!({"uebernehmen": true})),
        wunsch,
    );
    let anders = json!({"felder": [{"feld": 2}, {"feld": 1}]});
    p.nicht("felder_schreiben", p.mit(S, anders.clone()), wunsch);
    p.nicht(
        "felder_schreiben",
        p.mit(S, json!({"felder": [{"feld": 1}]})),
        "2 Felder",
    );
    for x in [
        json!({"tun": "loeschen", "zeile": 1}),
        json!({"tun": "teilen", "zeile": 1, "ab": "Bauer"}),
        json!({"tun": "lage", "zeile": 4, "y": 0.5}),
        json!({"tun": "verschieben", "zeile": 1, "hinter": 3}),
    ] {
        p.nicht("zeilen_ordnen", p.mit(S, json!({"schritte": [x]})), wunsch);
    }
    // Eine veraltete Fassung.
    let a = json!({"seite": S, "fassung": "0000", "kopf": "x"});
    p.nicht("seite_einrichten", a, "inzwischen geändert");

    let mut g = seite_mit_text();
    g["geprueft"] = json!(true);
    g["status"] = json!("geprueft");
    p.seite(S, &g);
    let auf = |mut a: Value| {
        a["ueberschreiben"] = json!(true);
        p.mit(S, a)
    };
    let eins = json!([{"tun": "einfuegen", "zeile": 1}]);
    p.nicht("seite_einrichten", auf(json!({"kopf": "x"})), "geprüft");
    p.nicht(
        "felder_erkennen",
        auf(json!({"uebernehmen": true})),
        "geprüft",
    );
    p.nicht("felder_schreiben", auf(anders), "geprüft");
    p.nicht("zeilen_ordnen", auf(json!({"schritte": eins})), "geprüft");
    p.nicht(
        "zeilen_schreiben",
        auf(json!({"zeilen": [{"n": 3, "text": "x"}]})),
        "geprüft",
    );
}

#[test]
fn felder_und_zeilen_ordnen() {
    let p = projekt("frei");
    p.seite(S, &seite_mit_text());
    // Kurzschrift teilt, verbindet und löscht auch auf Wunsch niemand.
    for x in [
        json!({"tun": "loeschen", "zeile": 2}),
        json!({"tun": "teilen", "zeile": 2, "ab": "Anna"}),
        json!({"tun": "verbinden", "zeile": 1}),
    ] {
        let a = json!({"schritte": [x], "ueberschreiben": true});
        p.nicht("zeilen_ordnen", p.mit(S, a), "nur ein Mensch");
    }
    // Leere Zeilen gehen frei; geht ein Schritt nicht, gilt keiner.
    let schritte =
        json!([{"tun": "einfuegen", "zeile": 3, "y": 0.25}, {"tun": "loeschen", "zeile": 9}]);
    p.nicht(
        "zeilen_ordnen",
        p.mit(S, json!({"schritte": schritte})),
        "2. Schritt: Zeile 9",
    );
    let schritte = json!([{"tun": "einfuegen", "zeile": 3, "y": 0.25}, {"tun": "loeschen", "zeile": 3}, {"tun": "einfuegen", "zeile": 0}]);
    let t = p.gut("zeilen_ordnen", p.mit(S, json!({"schritte": schritte})));
    assert!(
        t.contains("1 ist neu, 1 ist jetzt 2, 2 ist jetzt 3, 4 ist neu, 4 ist jetzt 5"),
        "{t}"
    );
    let s = p.datei(S);
    assert_eq!(
        texte(&s),
        ["", "Joh. Muster, Bauer", "⟨Kind⟩ Anna", "", "Eva Muster"]
    );
    assert_eq!(s["zeilen"][3]["feld"], "f-00000001");
    assert_eq!(s["zeilen"][3]["y"], 0.25);
    assert_eq!(
        s["eintraege"][0]["zeilen"],
        json!([5]),
        "Verweise ziehen mit"
    );
    // Auf Wunsch: teilen und wieder verbinden.
    let auf = |x: Value| p.mit(S, json!({"schritte": [x], "ueberschreiben": true}));
    p.nicht(
        "zeilen_ordnen",
        auf(json!({"tun": "teilen", "zeile": 2, "ab": "nix"})),
        "genau einmal",
    );
    p.gut(
        "zeilen_ordnen",
        auf(json!({"tun": "teilen", "zeile": 2, "ab": "Bauer"})),
    );
    assert_eq!(texte(&p.datei(S))[1..3], ["Joh. Muster,", "Bauer"]);
    p.gut(
        "zeilen_ordnen",
        auf(json!({"tun": "verbinden", "zeile": 2})),
    );
    assert_eq!(texte(&p.datei(S))[1], "Joh. Muster,\tBauer");
    p.gut(
        "zeilen_ordnen",
        auf(json!({"tun": "verschieben", "zeile": 2, "hinter": 0})),
    );
    assert_eq!(texte(&p.datei(S))[..2], ["Joh. Muster,\tBauer", ""]);
    p.nicht(
        "zeilen_ordnen",
        auf(json!({"tun": "verschieben", "zeile": 1, "hinter": 5})),
        "anderes Feld",
    );

    // Neues Feld ohne Wunsch, Löschen nur auf Wunsch; der Text bleibt.
    let neu = json!({"felder": [{"feld": 1}, {"kasten": [0.05, 0.92, 0.95, 0.98]}, {"feld": 2}]});
    let t = p.gut("felder_schreiben", p.mit(S, neu));
    assert!(
        t.contains("Feld 2: [0.050, 0.920, 0.950, 0.980], 0 Zeilen\nFeld 3:"),
        "{t}"
    );
    let weg =
        json!({"felder": [{"feld": 3}, {"feld": 1}], "loeschen": [2], "ueberschreiben": true});
    p.gut("felder_schreiben", p.mit(S, weg));
    let s = p.datei(S);
    assert_eq!(s["felder"].as_array().unwrap().len(), 2);
    assert_eq!(texte(&s)[..2], ["Eva Muster", "Joh. Muster,\tBauer"]);
    let weg = json!({"felder": [{"feld": 2}], "loeschen": [1], "ueberschreiben": true});
    p.gut("felder_schreiben", p.mit(S, weg));
    assert!(texte(&p.datei(S)).contains(&"Eva Muster"));
}

/// Felder und Zeilen auf einer Seite, auf der noch nichts steht.
#[test]
fn leere_seite_von_hand() {
    let p = projekt("frei");
    p.seite(S, &json!({"bild": "S.jpg", "zeilen": []}));
    let zwei =
        json!({"felder": [{"kasten": [0.0, 0.0, 0.5, 1.0]}, {"kasten": [0.5, 0.0, 1.0, 1.0]}]});
    p.gut("felder_schreiben", p.mit(S, zwei));
    assert_eq!(p.datei(S)["felder"].as_array().unwrap().len(), 2);
    let z = |feld: Value| json!({"zeilen": [{"n": 1, "feld": 1, "y": 0.1, "x0": 0.1, "x1": 0.4, "text": "a"}, {"n": 2, "feld": feld, "text": "b"}]});
    p.nicht(
        "zeilen_schreiben",
        p.mit(S, z(json!(3))),
        "Feld 3 gibt es nicht",
    );
    p.nicht(
        "zeilen_schreiben",
        p.mit(S, z(Value::Null)),
        "bitte „feld“ angeben",
    );
    p.gut("zeilen_schreiben", p.mit(S, z(json!(2))));
    let s = p.datei(S);
    assert_eq!(s["zeilen"][1]["feld"], s["felder"][1]["id"]);
    assert_eq!(s["zeilen"][0]["x1"], 0.4);
    for (zeilen, grund) in [
        (json!([{"n": 1, "x0": 0.2, "text": "c"}]), "zeilen_ordnen"),
        (
            json!([{"n": 1, "unsicher": [{"lesarten": ["a"]}]}]),
            "gehören 0 Angaben",
        ),
        (json!([{"n": 1, "text": "[□a□]"}]), "[□…]"),
        (json!([{"n": 1, "text": "a } b"}]), "Auszeichnung"),
        (json!([{"n": 1, "notiz": "Fleck"}]), "merkzettel_schreiben"),
    ] {
        let a = json!({"zeilen": zeilen, "ueberschreiben": true});
        p.nicht("zeilen_schreiben", p.mit(S, a), grund);
    }
}

#[test]
fn merkzettel_lesen_schreiben_ergaenzen() {
    let p = projekt("frei");
    p.seite(
        S,
        &json!({"geprueft": true, "fragen": ["Welches Jahr?"], "zeilen": [
            {"n": 1, "id": "z-1", "text": "Den 4. Jänner, Haus 114", "notiz": "Haus 114 auch auf Seite 9?"},
            {"n": 2, "id": "z-2", "text": "⟨?⟩ Muster", "notiz": "heißt Kind"},
        ]}),
    );
    let abschrift = p.datei(S);
    let t = p.gut("seite_lesen", json!({"seite": S}));
    assert!(
        t.contains("(KI): Welches Jahr?") && t.contains("Haus 114 auch"),
        "{t}"
    );
    assert!(
        !t.contains("heißt Kind") && t.contains("Zeile 2: vorhanden, hier nicht"),
        "{t}"
    );
    let id = |t: &str, wo: &str| {
        let z = t.lines().find(|z| z.contains(wo)).unwrap();
        z[1..z.find(']').unwrap()].to_owned()
    };

    // Neue: Projekt, Wort; geprüfte Seiten bleiben, wie sie sind.
    p.gut(
        "merkzettel_schreiben",
        json!({"text": "Schreibt immer „Jänner“"}),
    );
    let wort = json!({"text": "Lesart von 1850", "seite": S, "zeile": 1, "wort": "Jänner"});
    let neu = p.gut("merkzettel_schreiben", wort.clone());
    assert!(neu.contains("Zeile 1, „Jänner“ (KI): Lesart"), "{neu}");
    p.nicht("merkzettel_schreiben", wort, "gibt es schon");
    for (a, grund) in [
        (json!({"text": " "}), "„text“ fehlt"),
        (json!({"text": "⟨Kind⟩"}), "Kurzschrift"),
        (json!({"text": "a", "seite": S, "zeile": 2}), "Kurzschrift"),
        (
            json!({"text": "a", "seite": S, "zeile": 9}),
            "gibt es nicht",
        ),
        (
            json!({"text": "a", "seite": S, "zeile": 1, "wort": "Jän"}),
            "steht nicht in",
        ),
        (json!({"text": "a", "zeile": 1}), "brauchen „seite“"),
        (json!({"text": "a", "zettel": "m-x"}), "Kein Merkzettel"),
        (
            json!({"text": "a", "zettel": id(&t, "Zeile 2")}),
            "zeigt Lesepult der KI nicht",
        ),
        (
            json!({"text": "a", "zettel": id(&t, "Haus 114 auch")}),
            "Text muss unverändert",
        ),
    ] {
        p.nicht("merkzettel_schreiben", a, grund);
    }

    // Den Zettel eines Menschen ergänzen: sein Text bleibt daneben stehen.
    let haus = id(&t, "Haus 114 auch");
    let a = json!({"zettel": haus, "text": "Haus 114 auch auf Seite 9? Ja, dort Zeile 3."});
    let t = p.gut("merkzettel_schreiben", a.clone());
    assert!(t.contains("Mensch, von der KI ergänzt"), "{t}");
    assert_eq!(p.gut("merkzettel_schreiben", a), "Nichts geändert.\n");
    let datei = p.daten().join(format!("_merkzettel/eintraege/{haus}.json"));
    let z: Value = serde_json::from_slice(&std::fs::read(datei).unwrap()).unwrap();
    assert_eq!(z["vorher"], "Haus 114 auch auf Seite 9?");
    assert_eq!(p.datei(S), abschrift);

    let t = p.gut("merkzettel_lesen", json!({}));
    assert!(
        t.starts_with('[') && t.lines().next().unwrap().contains("Ganzes Projekt"),
        "{t}"
    );
    assert_eq!(t.lines().count(), 5, "{t}");
}

#[test]
fn ersetzen_erst_nach_vorschau() {
    let p = projekt("frei");
    p.seite(S, &seite_mit_text());
    let mut g = seite_mit_text();
    g["geprueft"] = json!(true);
    p.seite("G.json", &g);
    let mut k = seite_mit_text();
    k["zeilen"] = json!([{"n": 1, "text": "⟨?⟩ Muster"}, {"n": 2, "text": "Mustermann"}]);
    p.seite("K.json", &k);
    let a = json!({"alt": "Muster", "neu": "Mustor"});
    let vorher = abbild(&p.daten());
    let t = p.gut("ersetzen", a.clone());
    assert_eq!(abbild(&p.daten()), vorher, "nur Vorschau");
    assert!(
        t.contains("in 2 Zeilen") && t.contains("→ Joh. Mustor, Bauer"),
        "{t}"
    );
    assert!(t.contains("Geprüft, bleibt unverändert: G.json"), "{t}");
    assert!(
        t.contains("Mit Kurzschrift, bleibt unverändert: K.json, Zeile 1"),
        "{t}"
    );
    let mut b = a.clone();
    b["fassung"] = json!(fassung(&t));
    p.nicht("ersetzen", b.clone(), "ausdrücklich verlangt");
    b["ueberschreiben"] = json!(true);
    let mut falsch = b.clone();
    falsch["neu"] = json!("Muster2");
    p.nicht("ersetzen", falsch, "seit der Vorschau geändert");
    let halb = json!({"alt": "Bauer", "neu": "[?Bauer"});
    p.nicht("ersetzen", halb, "unvollständig");
    let t = p.gut("ersetzen", b);
    assert!(t.starts_with("Ersetzt auf 1 Seiten: S.json"), "{t}");
    let s = p.datei(S);
    assert_eq!(texte(&s)[0], "Joh. Mustor, Bauer");
    assert_eq!(s["eintraege"][0]["personen"][0]["name"], "Mustor");
    assert_eq!(p.datei("G.json"), g);
    assert_eq!(p.datei("K.json"), k);
}

#[test]
fn nachschlagewerk() {
    let p = projekt("frei");
    p.seite(S, &seite_mit_text());
    let a = |wort: &str, zeile: i64| json!({"stichwort": wort, "bedeutung": "Johann", "art": "abkuerzung", "seite": S, "zeile": zeile});
    p.nicht(
        "nachschlagewerk_schreiben",
        a("Gg.", 1),
        "steht nicht in Zeile 1",
    );
    p.nicht("nachschlagewerk_schreiben", a("Anna", 2), "Kurzschrift");
    let t = p.gut("nachschlagewerk_schreiben", a("Joh.", 1));
    assert!(t.contains("Joh. (Projekt): Johann"), "{t}");
    p.nicht("nachschlagewerk_schreiben", a("Joh.", 1), "Gibt es schon");
    let datei = abbild(&p.daten().join("_nachschlagen"));
    let e: Value = serde_json::from_slice(&datei[0].1).unwrap();
    assert_eq!(e["von"], "KI");
    assert_eq!(e["belege"], json!([{"seite": S, "zeile": 1}]));
    let t = p.gut("nachschlagewerk_suchen", json!({"wort": "jo"}));
    assert!(t.contains("Joh. (Projekt)"), "{t}");
    // Zeichen der Kurzschrift nennt es nicht.
    let z =
        json!({"id": "n-00000001", "stichwort": "Haken", "art": "zeichen", "bedeutung": "Kind"});
    std::fs::write(
        p.daten().join("_nachschlagen/eintraege/n-00000001.json"),
        z.to_string(),
    )
    .unwrap();
    let t = p.gut("nachschlagewerk_suchen", json!({"wort": "Haken"}));
    assert!(t.contains("steht nicht") && !t.contains("Kind"), "{t}");
}

/// Eine Quelle, die nur online steht: Seite ohne Foto, Quelle, Text ohne Lage.
#[test]
fn seite_ohne_foto() {
    let p = projekt("frei");
    p.seite("S01.json", &json!({"zeilen": []}));
    let a = |mehr: Value| {
        let mut a = json!({"projekt": P, "name": "Blatt 9r"});
        a.as_object_mut()
            .unwrap()
            .extend(mehr.as_object().unwrap().clone());
        a
    };
    let neu = "seite_ohne_foto_anlegen";
    p.nicht(neu, a(json!({"link": "datei:x"})), "http");
    p.nicht(neu, a(json!({"name": "a/b"})), "Name");
    let quelle = json!({"buch": "Bürgerbuch", "archiv": "Archiv Musterdorf", "link": "https://example.org/9r"});
    let t = p.gut(neu, a(quelle));
    let rel = "Bürgerbuch/Blatt 9r.json";
    assert!(t.contains(rel) && t.contains("Fassung"), "{t}");
    let t = p.gut(neu, a(json!({"buch": "Bürgerbuch"})));
    assert!(t.starts_with("Schon vorhanden"), "{t}");

    let zeilen = json!({"zeilen": [{"n": 1, "text": "Anna Muster"}, {"n": 2, "text": "Haus 4"}]});
    p.gut("zeilen_schreiben", p.mit(rel, zeilen));
    // Die Quelle lässt sich ergänzen; Ausgefülltes bleibt.
    let mehr = json!({"signatur": "B 12", "archiv": "Anderswo"});
    let t = p.gut("seite_einrichten", p.mit(rel, mehr));
    assert!(
        t.contains("Gesetzt: signatur") && t.contains("Schon ausgefüllt: archiv"),
        "{t}"
    );
    let t = p.gut("seite_lesen", json!({"projekt": P, "seite": rel}));
    for da in [
        "Archiv: Archiv Musterdorf",
        "Signatur: B 12",
        "Link: https://example.org/9r",
        "Anna Muster",
    ] {
        assert!(t.contains(da), "{da}: {t}");
    }
    assert!(t.contains("Ohne Foto"), "{t}");
    for w in ["foto_ansehen", "felder_erkennen"] {
        p.nicht(w, json!({"seite": rel}), "hat kein Foto");
    }

    // Wo zu jeder Seite ein Foto gehört, geht es nicht.
    let p = projekt("dickert");
    p.seite("VI/SAM_9001.json", &json!({"zeilen": []}));
    p.nicht(neu, a(json!({})), "gehört zu jeder Seite ein Foto");
}

/// Die Namen der Werkzeuge sieht der Mensch im KI-Programm.
#[test]
fn namen_auf_englisch() {
    let p = projekt("frei");
    let datei = p.q.einstellungen.clone().unwrap();
    let mut e: Value = serde_json::from_slice(&std::fs::read(&datei).unwrap()).unwrap();
    for (wahl, titel) in [
        ("englisch", "List projects"),
        ("deutsch", "Projekte auflisten"),
    ] {
        e["sprache"] = json!(wahl);
        std::fs::write(&datei, e.to_string()).unwrap();
        let m = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}).to_string();
        let a = antwort(&p.q, m.as_bytes()).unwrap();
        assert_eq!(a["result"]["tools"][0]["title"], titel);
    }
}
