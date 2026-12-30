//! `lesepult --mcp`: das echte Programm über Standardein- und -ausgabe. Seiten erfunden.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use lesepult_app::mcp::{Quellen, antwort, dienen};
use serde_json::{Value, json};

fn projekt(dir: &Path) -> Quellen {
    let daten = dir.join("Kirchenbuch");
    std::fs::create_dir_all(daten.join("Heft")).unwrap();
    std::fs::write(
        daten.join("projekt.json"),
        r#"{"muster": "frei", "titel": "Kirchenbuch 1801"}"#,
    )
    .unwrap();
    let s1 = json!({
        "bild": "S01.JPG", "arbeitskopie": "_bilder/S01.jpg", "seite_kopf": "Taufen",
        "zeilen": [
            {"n": 1, "text": "Johann __Müller__\tBauer"},
            {"n": 2, "text": "[?Geheimwort] Anna", "unsicher": [
                {"stelle": "[?Geheimwort]", "lesarten": ["Geheimwort"], "kurzschrift": {"zeichen": ["k-k"]}}]},
            {"n": 3, "y": 0.3, "x0": 0.1, "x1": 0.9, "text": ""},
            {"n": 4, "y": 0.4, "text": " "},
        ],
    });
    std::fs::write(daten.join("Heft/S01.json"), s1.to_string()).unwrap();
    std::fs::write(daten.join("Heft/S02.json"), "{kaputt").unwrap();
    std::fs::write(dir.join("geheim.json"), r#"{"zeilen": []}"#).unwrap();
    let kopie = dir.join("arbeit/Kirchenbuch/_bilder/S01.jpg");
    std::fs::create_dir_all(kopie.parent().unwrap()).unwrap();
    image::RgbImage::from_pixel(100, 200, image::Rgb([200, 180, 160]))
        .save(&kopie)
        .unwrap();
    let einstellungen = dir.join("einstellungen.json");
    std::fs::write(&einstellungen, json!({"zuletzt": [daten]}).to_string()).unwrap();
    Quellen {
        einstellungen: Some(einstellungen),
        heim: None,
        arbeit_wurzel: dir.join("arbeit"),
        programm: Default::default(),
    }
}

fn fragen(q: &Quellen, methode: &str, params: Value) -> Value {
    let m = json!({"jsonrpc": "2.0", "id": 7, "method": methode, "params": params});
    let a = antwort(q, m.to_string().as_bytes()).unwrap();
    assert_eq!(a["id"], 7);
    a
}

fn rufen(q: &Quellen, name: &str, a: Value) -> (bool, String) {
    let r = fragen(q, "tools/call", json!({"name": name, "arguments": a}));
    let r = &r["result"];
    let text = r["content"][0]["text"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    (r["isError"] == false, text)
}

/// Alle Dateien unter `dir` mit Inhalt.
fn abbild(dir: &Path) -> Vec<(std::path::PathBuf, Vec<u8>)> {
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

#[test]
fn werkzeuge_lesen_und_aendern_nichts() {
    let dir = tempfile::tempdir().unwrap();
    let q = projekt(dir.path());
    let daten = dir.path().join("Kirchenbuch");
    let vorher = abbild(&daten);
    let k = "Kirchenbuch";
    assert_eq!(
        rufen(&q, "projekte_auflisten", json!({})),
        (true, "Kirchenbuch\n".into())
    );

    let (gut, t) = rufen(&q, "seiten_auflisten", json!({"projekt": k}));
    assert!(
        gut && t.contains("Heft/S01.json\tTaufen\toffen\t4\t0\t1"),
        "{t}"
    );
    assert!(t.contains("Nicht gelesen: Heft/S02.json"), "{t}");

    let (gut, t) = rufen(
        &q,
        "seite_lesen",
        json!({"projekt": k, "seite": "Heft/S01.json"}),
    );
    assert!(
        gut && t
            .contains("1: Johann __Müller__\tBauer\n2: ⟨?⟩ Anna\n3 (y 0.300, x 0.10–0.90): (leer)"),
        "{t}"
    );

    let (gut, t) = rufen(&q, "suchen", json!({"projekt": k, "text": "müller"}));
    assert!(gut && t.contains("Heft/S01.json, Zeile 1"), "{t}");
    let (_, t) = rufen(&q, "suchen", json!({"projekt": k, "text": "Geheimwort"}));
    assert!(
        t.starts_with("Kein Treffer"),
        "Kurzschrift bleibt verdeckt: {t}"
    );

    let r = fragen(
        &q,
        "tools/call",
        json!({"name": "foto_ansehen", "arguments": {"projekt": k, "seite": "Heft/S01.json", "ausschnitt": [0, 0, 0.5, 0.5]}}),
    );
    let bild = &r["result"]["content"][0];
    assert_eq!(bild["mimeType"], "image/jpeg", "{r}");
    assert!(bild["data"].as_str().unwrap().starts_with("/9j/"));
    assert_eq!(abbild(&daten), vorher);
}

#[test]
fn fehler_sind_verstaendlich() {
    let dir = tempfile::tempdir().unwrap();
    let q = projekt(dir.path());
    let (gut, t) = rufen(&q, "seiten_auflisten", json!({"projekt": "Nix"}));
    assert!(!gut && t.contains("Bekannt: Kirchenbuch"), "{t}");
    for seite in ["../geheim.json", "projekt.json", "Heft/S02.json"] {
        let (gut, t) = rufen(
            &q,
            "seite_lesen",
            json!({"projekt": "Kirchenbuch", "seite": seite}),
        );
        assert!(!gut, "{seite}: {t}");
    }
    for a in [json!([0, 0, 0, 1]), json!([0, 0, 2, 1]), json!("x")] {
        let a = json!({"projekt": "Kirchenbuch", "seite": "Heft/S01.json", "ausschnitt": a});
        assert!(!rufen(&q, "foto_ansehen", a).0);
    }
    assert_eq!(
        fragen(&q, "server/discover", json!({}))["error"]["code"],
        -32601
    );
    assert_eq!(
        fragen(&q, "tools/call", json!({"name": "loeschen"}))["error"]["code"],
        -32602
    );
    assert_eq!(antwort(&q, b"{").unwrap()["error"]["code"], -32700);
    let alt = fragen(&q, "initialize", json!({"protocolVersion": "2025-06-18"}));
    assert_eq!(alt["result"]["protocolVersion"], "2025-06-18");
    let neu = fragen(&q, "initialize", json!({"protocolVersion": "2099-01-01"}));
    assert_eq!(neu["result"]["protocolVersion"], "2025-11-25");
}

#[test]
fn je_nachricht_eine_zeile() {
    let dir = tempfile::tempdir().unwrap();
    let ein = "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n\r\n{\"jsonrpc\":\"2.0\",\"id\":\"a\",\"method\":\"ping\"}\r\n";
    let mut aus = Vec::new();
    dienen(&projekt(dir.path()), ein.as_bytes(), &mut aus).unwrap();
    let aus = String::from_utf8(aus).unwrap();
    assert_eq!(
        aus.lines().count(),
        1,
        "Mitteilungen bleiben ohne Antwort: {aus}"
    );
    assert_eq!(serde_json::from_str::<Value>(&aus).unwrap()["id"], "a");
}

/// Das fertige Programm antwortet und endet, wenn die Eingabe endet (alle Systeme in der CI).
#[test]
fn programm_antwortet_und_endet() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = Command::new(env!("CARGO_BIN_EXE_lesepult"))
        .arg("--mcp")
        .env("HOME", dir.path())
        .env("XDG_CONFIG_HOME", dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    p.stdin
        .take()
        .unwrap()
        .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/list\"}\n")
        .unwrap();
    let aus = p.wait_with_output().unwrap();
    assert!(aus.status.success());
    let a: Value = serde_json::from_slice(&aus.stdout).unwrap();
    assert_eq!(a["result"]["tools"].as_array().unwrap().len(), 27);
}

const S01: &str = "Heft/S01.json";

fn schreiben(q: &Quellen, zeilen: Value, mehr: Value) -> (bool, String) {
    let mut a = json!({"projekt": "Kirchenbuch", "seite": S01, "zeilen": zeilen});
    a["fassung"] = json!(fassung(q));
    for (k, v) in mehr.as_object().unwrap() {
        a[k] = v.clone();
    }
    rufen(q, "zeilen_schreiben", a)
}

fn datei(dir: &Path) -> Value {
    let b = std::fs::read(dir.join("Kirchenbuch").join(S01)).unwrap();
    serde_json::from_slice(&b).unwrap()
}

fn fassung(q: &Quellen) -> String {
    let (_, t) = rufen(
        q,
        "seite_lesen",
        json!({"projekt": "Kirchenbuch", "seite": S01}),
    );
    let t = t.split("Fassung ").nth(1).unwrap();
    t.lines().next().unwrap().to_owned()
}

#[test]
fn schreiben_fuellt_leere_zeilen() {
    let dir = tempfile::tempdir().unwrap();
    let q = projekt(dir.path());
    let vorher = datei(dir.path());
    let (gut, t) = schreiben(
        &q,
        json!([{"n": 1, "text": "Falsch"}, {"n": 3, "text": "Georg [?Bauer]\t⟨?⟩ ledig"}]),
        json!({}),
    );
    assert!(gut && t.contains("Eingetragen: 3"), "{t}");
    assert!(t.contains("Schon Text: 1"), "{t}");
    let d = datei(dir.path());
    assert_eq!(d["zeilen"][0], vorher["zeilen"][0]);
    assert_eq!(d["zeilen"][1], vorher["zeilen"][1]);
    assert_eq!(d["zeilen"][2]["text"], "Georg [?Bauer]\t⟨?⟩ ledig");
    let u = &d["zeilen"][2]["unsicher"];
    assert_eq!(
        (&u[0]["stelle"], &u[0]["lesarten"]),
        (&json!("[?Bauer]"), &json!(["Bauer"]))
    );
    assert_eq!(
        (&d["status"], &d["geprueft"]),
        (&json!("bearbeitung"), &json!(false))
    );
    let sicherung = dir.path().join("arbeit/Kirchenbuch/_sicherung/Heft");
    assert_eq!(std::fs::read_dir(sicherung).unwrap().count(), 1);
    // nichts einzutragen: Datei bleibt
    let vorher = abbild(&dir.path().join("Kirchenbuch"));
    assert!(schreiben(&q, json!([{"n": 1, "text": "Falsch"}]), json!({})).0);
    assert_eq!(abbild(&dir.path().join("Kirchenbuch")), vorher);
}

#[test]
fn ueberschreiben_nur_mit_fassung_und_nie_kurzschrift() {
    let dir = tempfile::tempdir().unwrap();
    let q = projekt(dir.path());
    let neu = json!([{"n": 1, "text": "Johann Möller"}, {"n": 2, "text": "Kind Anna"}]);
    let alt = fassung(&q);
    assert!(schreiben(&q, json!([{"n": 4, "text": "x"}]), json!({})).0);
    let (gut, t) = schreiben(
        &q,
        neu.clone(),
        json!({"ueberschreiben": true, "fassung": alt}),
    );
    assert!(!gut && t.contains("inzwischen"), "{t}");
    let (gut, t) = schreiben(
        &q,
        neu,
        json!({"ueberschreiben": true, "fassung": fassung(&q)}),
    );
    assert!(
        gut && t.contains("Eingetragen: 1") && t.contains("Kurzschrift: 2"),
        "{t}"
    );
    assert!(!t.contains("Geheimwort"), "{t}");
    assert_eq!(datei(dir.path())["zeilen"][0]["text"], "Johann Möller");
    assert_eq!(datei(dir.path())["zeilen"][1]["text"], "[?Geheimwort] Anna");
}

#[test]
fn falsche_angaben_schreiben_nichts() {
    let dir = tempfile::tempdir().unwrap();
    let q = projekt(dir.path());
    let daten = dir.path().join("Kirchenbuch");
    let vorher = abbild(&daten);
    for falsch in [
        json!({"n": 9, "text": "x"}),
        json!({"n": 3, "text": "y"}),
        json!({"n": 4, "text": ""}),
        json!({"n": 4, "text": "a\nb"}),
        json!({"n": 4, "text": "halb [?offen"}),
        json!({"n": 4, "text": "⟨Kind⟩ Anna"}),
        json!({"n": 4, "text": "[?⟨Kind⟩] Anna"}),
        json!({"n": "4", "text": "x"}),
        json!({"n": 4}),
    ] {
        let (gut, t) = schreiben(&q, json!([{"n": 3, "text": "gut"}, falsch]), json!({}));
        assert!(!gut, "{falsch}: {t}");
    }
    assert!(!schreiben(&q, json!([]), json!({})).0);
    assert_eq!(abbild(&daten), vorher);
    // geprüft: nie, auch nicht mit Überschreiben
    let mut d = datei(dir.path());
    d["geprueft"] = json!(true);
    std::fs::write(daten.join(S01), d.to_string()).unwrap();
    let mehr = json!({"ueberschreiben": true, "fassung": fassung(&q)});
    let (gut, t) = schreiben(&q, json!([{"n": 3, "text": "x"}]), mehr);
    assert!(!gut && t.contains("geprüft"), "{t}");
}

#[test]
fn seite_ohne_zeilen_bekommt_welche() {
    let dir = tempfile::tempdir().unwrap();
    let q = projekt(dir.path());
    let p = dir.path().join("Kirchenbuch").join(S01);
    std::fs::write(&p, r#"{"bild": "S01.JPG", "zeilen": []}"#).unwrap();
    assert!(
        !schreiben(&q, json!([{"n": 2, "text": "b"}]), json!({})).0,
        "ab 1"
    );
    let (gut, t) = schreiben(
        &q,
        json!([{"n": 1, "text": "a", "y": 0.1}, {"n": 2, "text": "[?b]"}]),
        json!({}),
    );
    assert!(gut, "{t}");
    let z = &datei(dir.path())["zeilen"];
    assert_eq!(
        (&z[0]["n"], &z[0]["y"], &z[0]["text"]),
        (&json!(1), &json!(0.1), &json!("a"))
    );
    assert_eq!(z[1]["unsicher"][0]["stelle"], "[?b]");
}

/// Ohne passende Fassung wird auch keine leere Zeile gefüllt: Die Nummern könnten inzwischen
/// andere Zeilen meinen. Die Antwort nennt die neue Fassung für den nächsten Schwung.
#[test]
fn immer_mit_der_gelesenen_fassung() {
    let dir = tempfile::tempdir().unwrap();
    let q = projekt(dir.path());
    let alt = fassung(&q);
    let (gut, t) = schreiben(&q, json!([{"n": 4, "text": "x"}]), json!({"fassung": alt}));
    assert!(
        gut && t.contains(&format!("Fassung {}", fassung(&q))),
        "{t}"
    );
    let drei = json!([{"n": 3, "text": "y"}]);
    let (gut, t) = schreiben(&q, drei.clone(), json!({"fassung": alt}));
    assert!(!gut && t.contains("inzwischen"), "{t}");
    let (gut, t) = schreiben(&q, drei, json!({"fassung": null}));
    assert!(!gut && t.contains("fassung"), "{t}");
    assert_eq!(datei(dir.path())["zeilen"][2]["text"], "");
}
