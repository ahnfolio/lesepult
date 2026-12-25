//! Unsichere Stellen und Kurzschrift-Wortbilder (Task 12, Review Focus 4).
//!
//! Sollwerte: `werkzeuge/sammel.py` (Python, mit `./_venv/bin/python` gelaufen) und
//! `pruefen.html` (Funktionen unverändert mit `node` ausgeführt). Die Dateien in
//! `tests/daten/unsicher/` sind die Ausgaben von `format.formatieren` nach diesen
//! Läufen. Alle Texte und Namen sind erfunden.

use lesepult_kern::seite::Seite;
use lesepult_kern::unsicher::{
    Uebernahme, abgleichen, bearbeitung_uebernehmen, falsch_umschalten, feld_uebernehmen,
    ist_kurzschrift, kasten_setzen, markiert, nach_bearbeitung, naechste_stelle, personen_ersetzen,
    personen_nachziehen, personen_nachziehen_in, pruefer_umschalten, pruefer_unsicher,
    quelltext_uebernehmen, rahmen_bestaetigen, rahmen_entfernen, rahmen_setzen, stelle_aufloesen,
    vermerk_von, wortbild_lesen, zeilenmodell_lesen,
};
use lesepult_kern::zeilenmodell::{FormatArt, Vermerk, Zeilenmodell};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

fn daten(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/daten/unsicher")
        .join(name)
}

fn lade(name: &str) -> Seite {
    Seite::aus_bytes(&std::fs::read(daten(name)).unwrap()).unwrap()
}

fn soll(name: &str) -> String {
    std::fs::read_to_string(daten(name)).unwrap()
}

fn text(s: &Seite) -> String {
    String::from_utf8(s.zu_bytes()).unwrap()
}

fn obj(v: Value) -> Map<String, Value> {
    v.as_object().unwrap().clone()
}

/// Reihenfolge zählt: kompakt geschrieben vergleichen (Map-Gleichheit ignoriert sie).
fn gleich(a: &Map<String, Value>, b: Value) {
    assert_eq!(
        serde_json::to_string(a).unwrap(),
        serde_json::to_string(&b).unwrap()
    );
}

fn seite(v: Value) -> Seite {
    Seite::aus_bytes(serde_json::to_string(&v).unwrap().as_bytes()).unwrap()
}

fn idx(modell: &Zeilenmodell, nadel: &str) -> usize {
    let k = modell.klartext();
    modell.byte_zu_index(k.find(nadel).unwrap()).unwrap()
}

// ---------- abgleichen (`pruefen.html:471-481`) ----------

#[test]
fn abgleichen_behaelt_felder() {
    let mut z = obj(json!({
        "n": 3, "y": 0.4, "text": "[?Anna] [?⟨Müster⟩] [?Kind]",
        "unsicher": [
            {"stelle": "[?Anna]", "x": 0.1, "lesarten": ["Anna"], "zeichen": null, "grund": "",
             "pruefer": true, "kasten": [0.1, 0.39, 0.15, 0.41], "eigen": "bleibt"},
            {"stelle": "[?Kind]", "x": 0.5, "lesarten": ["Kind"], "zeichen": null,
             "grund": "Prüfer: unsicher", "maschine": false, "pruefer": true,
             "kasten": [0.5, 0.39, 0.55, 0.41]}
        ],
        "notiz": "x"
    }));
    abgleichen(&mut z);
    // Sollwert: `abgleichen` aus pruefen.html mit node
    gleich(
        &z,
        json!({"n":3,"y":0.4,"text":"[?Anna] [?⟨Müster⟩] [?Kind]","unsicher":[
            {"stelle":"[?Anna]","x":0.1,"lesarten":["Anna"],"zeichen":null,"grund":"","pruefer":true,
             "kasten":[0.1,0.39,0.15,0.41],"eigen":"bleibt"},
            {"stelle":"[?⟨Müster⟩]","x":0.31,"lesarten":["Müster"],"zeichen":null,"grund":""},
            {"stelle":"[?Kind]","x":0.5,"lesarten":["Kind"],"zeichen":null,"grund":"Prüfer: unsicher",
             "maschine":false,"pruefer":true,"kasten":[0.5,0.39,0.55,0.41]}],"notiz":"x"}),
    );
}

#[test]
fn abgleichen_lage_in_utf16_wie_javascript() {
    let mut z = obj(
        json!({"n": 1, "text": "𝔄𝔄 Anna [?] und [?x]", "unsicher": [{"stelle": "[?x]", "x": 0.9}], "w": 1}),
    );
    abgleichen(&mut z);
    gleich(
        &z,
        json!({"n":1,"text":"𝔄𝔄 Anna [?] und [?x]","unsicher":[
            {"stelle":"[?]","x":0.45,"lesarten":[],"zeichen":null,"grund":""},
            {"stelle":"[?x]","x":0.9}],"w":1}),
    );
}

#[test]
fn abgleichen_leer_und_doppelt() {
    let mut z = obj(json!({"n": 1, "text": "ohne", "unsicher": [{"stelle": "[?a]"}], "w": 1}));
    abgleichen(&mut z);
    gleich(&z, json!({"n": 1, "text": "ohne", "w": 1}));

    // gleicher Text: der erste Eintrag mit diesem Text gewinnt (wie `findIndex`)
    let mut d = obj(json!({"n": 1, "text": "[?a] [?b] [?a]",
        "unsicher": [{"stelle": "[?a]", "k": 1}, {"stelle": "[?a]", "k": 2}, {"stelle": "[?b]", "k": 3}]}));
    abgleichen(&mut d);
    gleich(
        &d,
        json!({"n":1,"text":"[?a] [?b] [?a]","unsicher":[
            {"stelle":"[?a]","k":1},{"stelle":"[?b]","k":3},{"stelle":"[?a]","k":2}]}),
    );

    // kaputtes `unsicher` (kein Array) bleibt unangetastet
    let mut k = obj(json!({"n": 1, "text": "[?a]", "unsicher": {"stelle": "[?a]"}}));
    let vorher = k.clone();
    abgleichen(&mut k);
    gleich(&k, Value::Object(vorher));
}

// ---------- stelle_aufloesen (`sammel.py:117-134`) ----------

#[test]
fn aufloesen_wie_sammel() {
    let mut s = lade("aufloesen_eingabe.json");
    assert!(!stelle_aufloesen(&mut s, 1, 2, "Kasp.", "Prüfer"));
    assert_eq!(text(&s), soll("aufloesen_eingabe.json"));
    assert!(stelle_aufloesen(&mut s, 1, 0, "Kasp.", "Prüfer"));
    assert_eq!(text(&s), soll("aufloesen_nach1.json"));
    // `[?⟨Kd⟩]` mit „Kind“: Personenfeld `[?Kd]` → `Kind`
    assert!(stelle_aufloesen(&mut s, 1, 0, "Kind", "Prüfer"));
    assert_eq!(text(&s), soll("aufloesen_nach2.json"));
    let z = s.zeile(1).unwrap();
    assert!(z.get("unsicher").is_none());
    assert_eq!(z["aufgeloest"][0]["von"], "Prüfer");
}

#[test]
fn aufloesen_nur_wenn_text_passt() {
    let mut s =
        seite(json!({"zeilen": [{"n": 9, "text": "[?a]", "unsicher": [{"stelle": "[?b]"}]}]}));
    let vorher = s.zu_bytes();
    assert!(!stelle_aufloesen(&mut s, 0, 0, "a", "Prüfer"));
    assert!(!stelle_aufloesen(&mut s, 5, 0, "a", "Prüfer"));
    assert_eq!(s.zu_bytes(), vorher);
}

#[test]
fn personen_ersetzen_wie_sammel() {
    let mut s = seite(json!({"zeilen": [], "eintraege": [
        {"zeilen": [2], "datum": "18[?7]8", "alter": 3, "personen": [{"name": "[?7] x [?7]", "n": 1}, "kaputt"]},
        // (an „kaputt“ bräche Python ab; Rust überspringt Personen, die kein Objekt sind)
        {"zeilen": [3], "personen": [{"name": "[?7]"}]}
    ]}));
    assert_eq!(personen_ersetzen(&mut s, 2, "[?7]", "7"), 2);
    assert_eq!(
        serde_json::to_string(&s.doc()["eintraege"]).unwrap(),
        r#"[{"zeilen":[2],"datum":"1878","alter":3,"personen":[{"name":"7 x 7","n":1},"kaputt"]},{"zeilen":[3],"personen":[{"name":"[?7]"}]}]"#
    );
}

// ---------- personen_nachziehen (`pruefen.html:2194-2203`) ----------

#[test]
fn personen_nachziehen_wie_web_app() {
    let mut s = seite(json!({"zeilen": [], "eintraege": [
        {"zeilen": [2], "personen": [{"name": "Mustr", "vorname": "[?Mustr] Anna", "rolle": "_Mustr_ x", "alter": 3}], "bemerkung": "Mustr"},
        {"zeilen": [5], "personen": [{"name": "Mustr"}]}
    ]}));
    assert_eq!(personen_nachziehen(&mut s, 2, "_Mustr_", "_Muster_"), 3);
    assert_eq!(
        serde_json::to_string(&s.doc()["eintraege"]).unwrap(),
        r#"[{"zeilen":[2],"personen":[{"name":"Muster","vorname":"Muster Anna","rolle":"_Muster_ x","alter":3}],"bemerkung":"Mustr"},{"zeilen":[5],"personen":[{"name":"Mustr"}]}]"#
    );
}

// ---------- pruefer_unsicher (`sammel.py:177-213`) ----------

#[test]
fn pruefer_unsicher_neu() {
    let mut s = lade("pruefer_eingabe.json");
    // Reihenfolge und Ergebnisse wie der Python-Lauf
    assert_eq!(
        pruefer_unsicher(&mut s, 0, "[?Muster]", None, Some("Muster")),
        1
    );
    assert_eq!(
        pruefer_unsicher(&mut s, 1, "[?Muster]", Some(0), Some("Muster")),
        1
    );
    assert_eq!(pruefer_unsicher(&mut s, 1, "[?Muster]", Some(7), None), 1);
    assert_eq!(
        pruefer_unsicher(&mut s, 2, "[?Otto]", None, Some("Otto")),
        0
    );
    assert_eq!(pruefer_unsicher(&mut s, 0, "[?Kind]", Some(0), None), 1);
    assert_eq!(pruefer_unsicher(&mut s, 0, "[?Anna]", Some(0), None), 1);
    assert_eq!(text(&s), soll("pruefer_erwartet.json"));
    let neu = &s.zeile(0).unwrap()["unsicher"][1];
    assert_eq!(neu["stelle"], "[?Muster]");
    assert_eq!(neu["pruefer"], true);
    assert_eq!(neu["maschine"], false);
    assert_eq!(neu["grund"], "Prüfer: unsicher");
}

#[test]
fn pruefer_unsicher_ohne_alt_und_ohne_stelle() {
    let mut s = seite(json!({"zeilen": [{"n": 1, "text": "Anna"}]}));
    assert_eq!(pruefer_unsicher(&mut s, 0, "[?Anna]", None, None), 0);
    assert_eq!(pruefer_unsicher(&mut s, 0, "[?Anna]", None, Some("")), 0);
    assert_eq!(
        pruefer_unsicher(&mut s, 3, "[?Anna]", None, Some("Anna")),
        0
    );
    assert_eq!(s.zeile(0).unwrap()["text"], "Anna");
}

// ---------- Knöpfe der Stelle (`pruefen.html:1753-1768`) ----------

#[test]
fn pruefer_und_falsch_umschalten() {
    let mut s = seite(
        json!({"zeilen": [{"n": 1, "text": "[?a] [?b] [?c]", "unsicher": [
            {"stelle": "[?a]", "grund": "", "eigen": 1},
            {"stelle": "[?b]", "maschine": false, "pruefer": true},
            {"stelle": "[?c]", "grund": "Schleife"}
        ]}]}),
    );
    assert!(pruefer_umschalten(&mut s, 0, 0));
    gleich(
        s.zeile(0).unwrap()["unsicher"][0].as_object().unwrap(),
        json!({"stelle": "[?a]", "grund": "", "eigen": 1, "pruefer": true}),
    );
    assert!(pruefer_umschalten(&mut s, 0, 0));
    gleich(
        s.zeile(0).unwrap()["unsicher"][0].as_object().unwrap(),
        json!({"stelle": "[?a]", "grund": "", "eigen": 1}),
    );
    // nur der Prüfer: kein Knopf, nichts ändert sich
    assert!(!pruefer_umschalten(&mut s, 0, 1));
    assert_eq!(s.zeile(0).unwrap()["unsicher"][1]["pruefer"], true);

    assert!(falsch_umschalten(&mut s, 0, 2));
    gleich(
        s.zeile(0).unwrap()["unsicher"][2].as_object().unwrap(),
        json!({"stelle": "[?c]", "grund": "Prüfer: falsch gelesen · Schleife", "falsch": true}),
    );
    assert!(falsch_umschalten(&mut s, 0, 2));
    gleich(
        s.zeile(0).unwrap()["unsicher"][2].as_object().unwrap(),
        json!({"stelle": "[?c]", "grund": "Prüfer: falsch gelesen · Schleife"}),
    );
    assert!(falsch_umschalten(&mut s, 0, 2));
    assert_eq!(
        s.zeile(0).unwrap()["unsicher"][2]["grund"],
        "Prüfer: falsch gelesen · Schleife"
    );
    assert!(falsch_umschalten(&mut s, 0, 0));
    assert_eq!(
        s.zeile(0).unwrap()["unsicher"][0]["grund"],
        "Prüfer: falsch gelesen"
    );
    // die Stelle bleibt in der Box immer stehen, auch nur wegen „falsch“ angelegt
    assert!(falsch_umschalten(&mut s, 0, 1));
    assert!(falsch_umschalten(&mut s, 0, 1));
    assert_eq!(s.zeile(0).unwrap()["unsicher"].as_array().unwrap().len(), 3);
    assert!(!falsch_umschalten(&mut s, 0, 9));
}

#[test]
fn kasten_setzen_setzt_x() {
    let mut s = seite(json!({"zeilen": [{"n": 1, "text": "[?a]", "unsicher": [
        {"stelle": "[?a]", "x": 0.1, "umriss": [[0.1, 0.2]], "eigen": 1}
    ]}]}));
    // Gleichstand bei toFixed(3): 0.0625 → 0.063 (JavaScript rundet auf)
    assert!(kasten_setzen(&mut s, 0, 0, [0.0625, 0.2, 0.3, 0.25], None));
    gleich(
        s.zeile(0).unwrap()["unsicher"][0].as_object().unwrap(),
        json!({"stelle": "[?a]", "x": 0.063, "eigen": 1, "kasten": [0.0625, 0.2, 0.3, 0.25]}),
    );
    let umriss = vec![[0.2, 0.2], [0.3, 0.2], [0.3, 0.25]];
    assert!(kasten_setzen(
        &mut s,
        0,
        0,
        [0.2, 0.2, 0.3, 0.25],
        Some(umriss)
    ));
    gleich(
        s.zeile(0).unwrap()["unsicher"][0].as_object().unwrap(),
        json!({"stelle": "[?a]", "x": 0.2, "eigen": 1, "kasten": [0.2, 0.2, 0.3, 0.25],
               "umriss": [[0.2, 0.2], [0.3, 0.2], [0.3, 0.25]]}),
    );
    assert!(!kasten_setzen(&mut s, 0, 3, [0.2, 0.2, 0.3, 0.25], None));
}

// ---------- „∿ ist Kurzschrift“ und Teilung (`pruefen.html:1753-1760`, R22) ----------

#[test]
fn ist_kurzschrift_ganze_stelle() {
    let mut s = seite(
        json!({"zeilen": [{"n": 1, "text": "[?a] [?Kd] [?a]", "unsicher": [
            {"stelle": "[?a]", "kasten": [1]}, {"stelle": "[?Kd]"}, {"stelle": "[?a]", "kasten": [2]}
        ]}]}),
    );
    assert!(ist_kurzschrift(&mut s, 0, 1).is_ok());
    gleich(
        s.zeile(0).unwrap(),
        json!({"n": 1, "text": "[?a] ⟨?⟩ [?a]", "unsicher": [
            {"stelle": "[?a]", "kasten": [1]}, {"stelle": "[?a]", "kasten": [2]}]}),
    );
    // gleicher Text: genau der k-te Eintrag fällt weg (die Web-App behielte den ersten)
    assert!(ist_kurzschrift(&mut s, 0, 0).is_ok());
    gleich(
        s.zeile(0).unwrap(),
        json!({"n": 1, "text": "⟨?⟩ ⟨?⟩ [?a]", "unsicher": [{"stelle": "[?a]", "kasten": [2]}]}),
    );
    assert!(ist_kurzschrift(&mut s, 0, 0).is_ok());
    gleich(s.zeile(0).unwrap(), json!({"n": 1, "text": "⟨?⟩ ⟨?⟩ ⟨?⟩"}));
    assert_eq!(
        ist_kurzschrift(&mut s, 0, 0),
        Err("Stelle hat sich geändert – Zeile neu wählen".to_owned())
    );
}

#[test]
fn ks_teilt_stelle() {
    let mut s = seite(
        json!({"zeilen": [{"n": 1, "y": 0.2, "text": "[?Anna Kind]", "unsicher": [
            {"stelle": "[?Anna Kind]", "x": 0.1, "lesarten": ["Anna Kind"], "zeichen": null, "grund": "",
             "pruefer": true, "kasten": [0.1, 0.19, 0.3, 0.21], "eigen": 1}
        ]}]}),
    );
    let mut m = zeilenmodell_lesen(s.zeile(0).unwrap()).unwrap();
    assert!(m.stellen()[0].vermerk.pruefer);
    let i = idx(&m, "Kind");
    assert!(m.umschalten(i, i + 4, FormatArt::Kurzschrift));
    assert_eq!(m.zu_auszeichnung(), "[?Anna] ⟨?⟩");
    nach_bearbeitung(s.zeile_mut(0).unwrap(), &m);
    // der Eintrag bleibt für „Anna“: alle Felder, nur `stelle` neu
    gleich(
        s.zeile(0).unwrap(),
        json!({"n": 1, "y": 0.2, "text": "[?Anna] ⟨?⟩", "unsicher": [
            {"stelle": "[?Anna]", "x": 0.1, "lesarten": ["Anna Kind"], "zeichen": null, "grund": "",
             "pruefer": true, "kasten": [0.1, 0.19, 0.3, 0.21], "eigen": 1}]}),
    );

    // rechter Teil einer Teilung: neuer Eintrag (x wie `abgleichen`)
    let mut s = seite(
        json!({"zeilen": [{"n": 1, "text": "[?Anna Kind Muster]", "unsicher": [
            {"stelle": "[?Anna Kind Muster]", "x": 0.1, "lesarten": [], "zeichen": null, "grund": "", "pruefer": true}
        ]}]}),
    );
    let mut m = zeilenmodell_lesen(s.zeile(0).unwrap()).unwrap();
    let i = idx(&m, "Kind");
    assert!(m.umschalten(i, i + 4, FormatArt::Kurzschrift));
    assert_eq!(m.zu_auszeichnung(), "[?Anna] ⟨?⟩ [?Muster]");
    nach_bearbeitung(s.zeile_mut(0).unwrap(), &m);
    gleich(
        s.zeile(0).unwrap(),
        json!({"n": 1, "text": "[?Anna] ⟨?⟩ [?Muster]", "unsicher": [
            {"stelle": "[?Anna]", "x": 0.1, "lesarten": [], "zeichen": null, "grund": "", "pruefer": true},
            {"stelle": "[?Muster]", "x": 0.55, "lesarten": ["Muster"], "zeichen": null, "grund": ""}]}),
    );
}

#[test]
fn nach_bearbeitung_herkunft_statt_text() {
    // Korrektur in der Stelle: `kasten` und `maschine` bleiben, nur `stelle` folgt
    let mut s = seite(
        json!({"zeilen": [{"n": 1, "text": "[?Kid] und [?Anna]", "unsicher": [
            {"stelle": "[?Kid]", "x": 0.1, "lesarten": ["Kid"], "zeichen": null, "grund": "", "kasten": [1, 2, 3, 4]},
            {"stelle": "[?Anna]", "x": 0.5, "lesarten": [], "zeichen": null, "grund": "", "maschine": false, "pruefer": true}
        ]}]}),
    );
    let mut m = zeilenmodell_lesen(s.zeile(0).unwrap()).unwrap();
    assert!(m.einfuegen(idx(&m, "id") + 1, "n"));
    assert_eq!(m.zu_auszeichnung(), "[?Kind] und [?Anna]");
    nach_bearbeitung(s.zeile_mut(0).unwrap(), &m);
    gleich(
        s.zeile(0).unwrap(),
        json!({"n": 1, "text": "[?Kind] und [?Anna]", "unsicher": [
            {"stelle": "[?Kind]", "x": 0.1, "lesarten": ["Kid"], "zeichen": null, "grund": "", "kasten": [1, 2, 3, 4]},
            {"stelle": "[?Anna]", "x": 0.5, "lesarten": [], "zeichen": null, "grund": "", "maschine": false, "pruefer": true}]}),
    );
    // die erste Stelle auflösen: Eintrag 0 fällt weg, Eintrag 1 bleibt bei „Anna“
    let mut m = zeilenmodell_lesen(s.zeile(0).unwrap()).unwrap();
    assert!(m.formatierung_entfernen(1, 2));
    assert_eq!(m.zu_auszeichnung(), "Kind und [?Anna]");
    nach_bearbeitung(s.zeile_mut(0).unwrap(), &m);
    gleich(
        s.zeile(0).unwrap(),
        json!({"n": 1, "text": "Kind und [?Anna]", "unsicher": [
            {"stelle": "[?Anna]", "x": 0.5, "lesarten": [], "zeichen": null, "grund": "", "maschine": false, "pruefer": true}]}),
    );
    // letzte Stelle weg: `unsicher` fällt weg
    let mut m = zeilenmodell_lesen(s.zeile(0).unwrap()).unwrap();
    let i = idx(&m, "Anna");
    assert!(m.formatierung_entfernen(i, i + 4));
    nach_bearbeitung(s.zeile_mut(0).unwrap(), &m);
    gleich(
        s.zeile(0).unwrap(),
        json!({"n": 1, "text": "Kind und Anna"}),
    );
}

#[test]
fn nach_bearbeitung_vermerke_wie_web_app() {
    // Sollwerte: `schliesseInPlace` (pruefen.html:2218-2230) mit node, gleiche Markierungen
    // neue Stelle „ich unsicher“
    let mut z = obj(json!({"n": 1, "text": "Anna Muster [?Kind]", "unsicher": [
        {"stelle": "[?Kind]", "x": 0.6, "lesarten": ["Kind"], "zeichen": null, "grund": "", "kasten": [0.6, 0.1, 0.7, 0.2]}]}));
    let mut m = zeilenmodell_lesen(&z).unwrap();
    let i = idx(&m, "Muster");
    assert!(m.umschalten(i, i + 6, FormatArt::IchUnsicher));
    nach_bearbeitung(&mut z, &m);
    gleich(
        &z,
        json!({"n":1,"text":"Anna [?Muster] [?Kind]","unsicher":[
            {"stelle":"[?Muster]","x":0.25,"lesarten":["Muster"],"zeichen":null,"grund":"Prüfer: unsicher","maschine":false,"pruefer":true},
            {"stelle":"[?Kind]","x":0.6,"lesarten":["Kind"],"zeichen":null,"grund":"","kasten":[0.6,0.1,0.7,0.2]}]}),
    );

    // „falsch gelesen“ an einer Stelle der Maschine
    let mut z = obj(json!({"n": 1, "text": "Anna [?Kind]", "unsicher": [
        {"stelle": "[?Kind]", "x": 0.6, "lesarten": ["Kind", "Kund"], "zeichen": null, "grund": "Schleife"}]}));
    let mut m = zeilenmodell_lesen(&z).unwrap();
    let i = idx(&m, "Kind");
    assert!(m.umschalten(i, i + 4, FormatArt::Falsch));
    nach_bearbeitung(&mut z, &m);
    gleich(
        &z,
        json!({"n":1,"text":"Anna [?Kind]","unsicher":[
            {"stelle":"[?Kind]","x":0.6,"lesarten":["Kund"],"zeichen":null,"grund":"Prüfer: falsch gelesen · Schleife","falsch":true,"bisher":"Kind"}]}),
    );

    // „falsch gelesen“ auf neuem Text
    let mut z = obj(json!({"n": 1, "text": "Anna Muster"}));
    let mut m = zeilenmodell_lesen(&z).unwrap();
    let i = idx(&m, "Muster");
    assert!(m.umschalten(i, i + 6, FormatArt::Falsch));
    nach_bearbeitung(&mut z, &m);
    gleich(
        &z,
        json!({"n":1,"text":"Anna [?Muster]","unsicher":[
            {"stelle":"[?Muster]","x":0.36,"lesarten":[],"zeichen":null,"grund":"Prüfer: falsch gelesen","falsch":true,"bisher":"Muster","maschine":false}]}),
    );

    // „ich unsicher“ aus, „falsch“ aus (`bisher` bleibt)
    let mut z = obj(json!({"n": 1, "text": "[?a] [?b]", "unsicher": [
        {"stelle": "[?a]", "pruefer": true, "grund": "g"},
        {"stelle": "[?b]", "falsch": true, "bisher": "b", "grund": "Prüfer: falsch gelesen"}]}));
    let mut m = zeilenmodell_lesen(&z).unwrap();
    assert!(m.umschalten(1, 1, FormatArt::IchUnsicher));
    assert!(m.umschalten(2, 2, FormatArt::Falsch));
    nach_bearbeitung(&mut z, &m);
    gleich(
        &z,
        json!({"n":1,"text":"[?a] [?b]","unsicher":[
            {"stelle":"[?a]","grund":"g"},
            {"stelle":"[?b]","bisher":"b","grund":"Prüfer: falsch gelesen"}]}),
    );
}

#[test]
fn vermerk_aus_eintrag() {
    let v = vermerk_von(&obj(
        json!({"stelle": "[?a]", "pruefer": true, "maschine": false, "falsch": 1}),
    ));
    assert_eq!(
        v,
        Vermerk {
            pruefer: true,
            nur_pruefer: true,
            falsch: true
        }
    );
    assert_eq!(
        vermerk_von(&obj(json!({"maschine": 0}))),
        Vermerk::default()
    );
}

#[test]
fn bearbeitung_uebernehmen_mit_personen() {
    let mut s = seite(
        json!({"zeilen": [{"n": 2, "text": "Anna Mustr [?x]", "unsicher": [{"stelle": "[?x]"}]}],
        "eintraege": [{"zeilen": [2], "personen": [{"name": "[?Mustr]"}]}]}),
    );
    let vorher = "Anna Mustr [?x]";
    // unverändert: nichts zu tun
    let m = zeilenmodell_lesen(s.zeile(0).unwrap()).unwrap();
    assert_eq!(bearbeitung_uebernehmen(&mut s, 0, vorher, &m), Ok(false));

    let mut m = zeilenmodell_lesen(s.zeile(0).unwrap()).unwrap();
    assert!(m.einfuegen(idx(&m, "tr") + 1, "e"));
    // Zeile inzwischen anders geändert: nichts übernehmen
    let mut t = s.clone();
    t.zeile_mut(0)
        .unwrap()
        .insert("text".into(), json!("anders [?x]"));
    assert_eq!(
        bearbeitung_uebernehmen(&mut t, 0, vorher, &m),
        Err(
            "Zeile 2 wurde inzwischen anders geändert – Bearbeitung im Feld nicht übernommen"
                .to_owned()
        )
    );
    assert_eq!(bearbeitung_uebernehmen(&mut s, 0, vorher, &m), Ok(true));
    assert_eq!(s.zeile(0).unwrap()["text"], "Anna Muster [?x]");
    // erste passende Variante gewinnt (`Mustr` vor `[?Mustr]`, wie die Web-App)
    assert_eq!(s.doc()["eintraege"][0]["personen"][0]["name"], "[?Muster]");

    // mit Vermerk geändert: keine Personen nachziehen
    let mut s = seite(json!({"zeilen": [{"n": 2, "text": "Anna Mustr"}],
        "eintraege": [{"zeilen": [2], "personen": [{"name": "Mustr"}]}]}));
    let mut m = zeilenmodell_lesen(s.zeile(0).unwrap()).unwrap();
    let i = idx(&m, "Mustr");
    assert!(m.umschalten(i, i + 5, FormatArt::IchUnsicher));
    assert_eq!(
        bearbeitung_uebernehmen(&mut s, 0, "Anna Mustr", &m),
        Ok(true)
    );
    assert_eq!(s.zeile(0).unwrap()["text"], "Anna [?Mustr]");
    assert_eq!(s.doc()["eintraege"][0]["personen"][0]["name"], "Mustr");
}

/// Task 25: Das Feld übernimmt die Zeile wie `bearbeitung_uebernehmen`, zieht die
/// Personen aber **nicht** selbst nach; es meldet das geänderte Wortpaar (das tut der
/// Zusatz Einträge über `nach_wortaenderung`).
#[test]
fn feld_uebernehmen_meldet_wortpaar_ohne_personen() {
    let mut s = seite(
        json!({"zeilen": [{"n": 2, "text": "Anna Mustr [?x]", "unsicher": [{"stelle": "[?x]", "grund": "g"}]}],
        "eintraege": [{"zeilen": [2], "personen": [{"name": "Mustr"}]}]}),
    );
    let vorher = "Anna Mustr [?x]";
    let m = zeilenmodell_lesen(s.zeile(0).unwrap()).unwrap();
    assert_eq!(
        feld_uebernehmen(&mut s, 0, vorher, &m),
        Ok(Uebernahme {
            geaendert: false,
            woerter: None
        })
    );
    let mut m = zeilenmodell_lesen(s.zeile(0).unwrap()).unwrap();
    assert!(m.einfuegen(idx(&m, "tr") + 1, "e"));
    let mut t = s.clone();
    t.zeile_mut(0)
        .unwrap()
        .insert("text".into(), json!("anders [?x]"));
    assert!(feld_uebernehmen(&mut t, 0, vorher, &m).is_err());
    assert_eq!(
        feld_uebernehmen(&mut s, 0, vorher, &m),
        Ok(Uebernahme {
            geaendert: true,
            woerter: Some(("Mustr".into(), "Muster".into()))
        })
    );
    gleich(
        s.zeile(0).unwrap(),
        json!({"n": 2, "text": "Anna Muster [?x]", "unsicher": [{"stelle": "[?x]", "grund": "g"}]}),
    );
    assert_eq!(s.doc()["eintraege"][0]["personen"][0]["name"], "Mustr");

    // mit Vermerk geändert: kein Wortpaar (wie `bearbeitung_uebernehmen`)
    let mut s = seite(json!({"zeilen": [{"n": 2, "text": "Anna Mustr"}]}));
    let mut m = zeilenmodell_lesen(s.zeile(0).unwrap()).unwrap();
    let i = idx(&m, "Mustr");
    assert!(m.umschalten(i, i + 5, FormatArt::IchUnsicher));
    let r = feld_uebernehmen(&mut s, 0, "Anna Mustr", &m).unwrap();
    assert!(r.geaendert);
    assert_eq!(r.woerter, None);
}

/// Task 25: Quelltext einer Zeile, die das Feld nicht zeigen kann, übernehmen: Text
/// setzen, `unsicher` über den Text abgleichen, Wortpaar melden.
#[test]
fn quelltext_uebernehmen_gleicht_ueber_den_text_ab() {
    let mut s = seite(json!({"zeilen": [{"n": 4, "text": "Anna [?a [-b]",
        "unsicher": [{"stelle": "[?a [-b]", "grund": "alt"}]}]}));
    let vorher = "Anna [?a [-b]";
    assert_eq!(
        quelltext_uebernehmen(&mut s, 0, vorher, vorher),
        Ok(Uebernahme {
            geaendert: false,
            woerter: None
        })
    );
    let mut t = s.clone();
    t.zeile_mut(0).unwrap().insert("text".into(), json!("x"));
    assert!(quelltext_uebernehmen(&mut t, 0, vorher, "Anna [?a] [-b-]").is_err());
    let r = quelltext_uebernehmen(&mut s, 0, vorher, "Anne [?a [-b]").unwrap();
    assert!(r.geaendert);
    assert_eq!(r.woerter, Some(("Anna".into(), "Anne".into())));
    // gleicher Stellentext: der Eintrag bleibt mit allen Feldern
    assert_eq!(s.zeile(0).unwrap()["unsicher"][0]["grund"], "alt");
    let r = quelltext_uebernehmen(&mut s, 0, "Anne [?a [-b]", "Anne [?a] [-b-]").unwrap();
    assert!(r.geaendert);
    let z = s.zeile(0).unwrap();
    assert_eq!(z["text"], "Anne [?a] [-b-]");
    // anderer Stellentext: neuer Eintrag (Zuordnung über den Text)
    assert_eq!(z["unsicher"][0]["stelle"], "[?a]");
    assert_eq!(z["unsicher"][0]["grund"], "");
    assert_eq!(z["unsicher"].as_array().unwrap().len(), 1);
}

/// Fix-Runde 1 (Task 25): Halb getippte Auszeichnung (`[?` ohne Schluss, loses `⟨`,
/// Klammern), die `zerlegen` nicht sauber liest, übernimmt der Quelltext nicht. Was die
/// Zeile vorher schon so hatte, hindert nicht.
#[test]
fn quelltext_kaputt_wird_nicht_uebernommen() {
    let mut s = seite(json!({"zeilen": [{"n": 1, "text": "Anna Muster"}]}));
    for kaputt in [
        "Anna [?Muster",
        "Anna ⟨Muster",
        "Anna Muster]",
        "Anna {rot:Muster",
    ] {
        let e = quelltext_uebernehmen(&mut s, 0, "Anna Muster", kaputt).unwrap_err();
        assert!(e.contains("unvollständig"), "{kaputt}: {e}");
        assert_eq!(s.zeile(0).unwrap()["text"], "Anna Muster");
    }
    assert!(quelltext_uebernehmen(&mut s, 0, "Anna Muster", "Anna [?Muster]").is_ok());
    // schon vorher nicht sauber: dieselben losen Zeichen hindern nicht, neue schon
    let mut t = seite(json!({"zeilen": [{"n": 4, "text": "Anna [?a [-b]"}]}));
    assert!(quelltext_uebernehmen(&mut t, 0, "Anna [?a [-b]", "Anne [?a [-b]").is_ok());
    let e = quelltext_uebernehmen(&mut t, 0, "Anne [?a [-b]", "Anne [?a [-b] ⟨x").unwrap_err();
    assert!(e.contains("unvollständig"), "{e}");
}

/// `markiert` ist öffentlich (die App verweigert damit den Quelltext).
#[test]
fn markiert_bei_pruefer_vermerk() {
    let z = obj(json!({"n": 1, "text": "Anna Muster"}));
    let mut m = zeilenmodell_lesen(&z).unwrap();
    assert!(!markiert(&m));
    assert!(m.umschalten(0, 4, FormatArt::IchUnsicher));
    assert!(markiert(&m));
}

/// Fix-Runde 1: Die Zeilennummer wird als Zahl verglichen (`3.5` ist nicht `3`).
#[test]
fn personen_nachziehen_in_mit_bruchnummer() {
    let mut s = seite(
        json!({"zeilen": [{"n": 3, "text": "Anna"}, {"n": 3.5, "text": "Anne"}],
        "eintraege": [
            {"zeilen": [3], "personen": [{"vorname": "Anna"}]},
            {"zeilen": [3.5], "personen": [{"vorname": "Anna"}]}
        ]}),
    );
    assert_eq!(personen_nachziehen_in(&mut s, 1, "Anna", "Anne"), 1);
    assert_eq!(s.doc()["eintraege"][0]["personen"][0]["vorname"], "Anna");
    assert_eq!(s.doc()["eintraege"][1]["personen"][0]["vorname"], "Anne");
}

// ---------- Kurzschrift-Wortbilder (`pruefen.html:1189-1272`) ----------

#[test]
fn wortbild_lesen_mit_beleg() {
    let mut s = lade("wortbild_eingabe.json");
    assert_eq!(wortbild_lesen(&mut s, 0, 0, "Kind"), Ok(()));
    assert_eq!(wortbild_lesen(&mut s, 0, 1, " ⟨Vater⟩ "), Ok(()));
    assert_eq!(wortbild_lesen(&mut s, 0, 2, "Sohn"), Ok(()));
    // unsichere Kurzschriftstelle: über das Auflösen, Lesung als ⟨…⟩
    assert_eq!(wortbild_lesen(&mut s, 1, 0, "Kind"), Ok(()));
    assert_eq!(
        wortbild_lesen(&mut s, 1, 3, "x"),
        Err("Stelle hat sich geändert – Zeile neu wählen".to_owned())
    );
    assert_eq!(text(&s), soll("wortbild_erwartet.json"));
}

#[test]
fn wortbild_lesen_nur_getippte_lesung() {
    let mut s = seite(json!({"zeilen": [{"n": 1, "text": "Anna ⟨?⟩"}]}));
    assert!(wortbild_lesen(&mut s, 0, 0, "  ⟨⟩ ").is_err());
    assert!(wortbild_lesen(&mut s, 0, 0, "").is_err());
    assert_eq!(s.zeile(0).unwrap()["text"], "Anna ⟨?⟩");
    assert!(s.zeile(0).unwrap().get("aufgeloest").is_none());
}

#[test]
fn rahmen_setzen_bestaetigen_entfernen() {
    let mut s = seite(json!({"zeilen": [{"n": 1, "text": "⟨?⟩ [?⟨Kd⟩] ⟨Kind⟩",
        "unsicher": [{"stelle": "[?⟨Kd⟩]", "x": 0.4}],
        "kurzschrift_rahmen": [{"nr": 2, "stelle": "⟨Kind⟩", "kasten": [0.7, 0.1, 0.8, 0.2], "quelle": "auto", "eigen": 1}]}]}));
    // Wortbild 0 neu: Rahmen kommt nach Nummer sortiert vor die 2
    assert!(rahmen_setzen(
        &mut s,
        0,
        0,
        [0.1, 0.1, 0.2, 0.2],
        None,
        "pruefer"
    ));
    // unsichere Kurzschriftstelle: Rahmen am Eintrag (`kasten`, `x`)
    assert!(rahmen_setzen(
        &mut s,
        0,
        1,
        [0.4, 0.1, 0.5, 0.2],
        Some(vec![[0.4, 0.1], [0.5, 0.2]]),
        "pruefer"
    ));
    assert!(rahmen_bestaetigen(&mut s, 0, 2));
    // vorhandener Rahmen: Felder überschrieben, Umriss neu
    assert!(rahmen_setzen(
        &mut s,
        0,
        0,
        [0.1, 0.1, 0.25, 0.2],
        Some(vec![[0.1, 0.1]]),
        "pruefer"
    ));
    gleich(
        s.zeile(0).unwrap(),
        json!({"n": 1, "text": "⟨?⟩ [?⟨Kd⟩] ⟨Kind⟩",
            "unsicher": [{"stelle": "[?⟨Kd⟩]", "x": 0.4, "kasten": [0.4, 0.1, 0.5, 0.2], "umriss": [[0.4, 0.1], [0.5, 0.2]]}],
            "kurzschrift_rahmen": [
                {"nr": 0, "stelle": "⟨?⟩", "kasten": [0.1, 0.1, 0.25, 0.2], "quelle": "pruefer", "umriss": [[0.1, 0.1]]},
                {"nr": 2, "stelle": "⟨Kind⟩", "kasten": [0.7, 0.1, 0.8, 0.2], "quelle": "pruefer", "eigen": 1}]}),
    );
    assert!(rahmen_entfernen(&mut s, 0, 2));
    assert!(!rahmen_entfernen(&mut s, 0, 2));
    assert!(rahmen_entfernen(&mut s, 0, 0));
    assert!(s.zeile(0).unwrap().get("kurzschrift_rahmen").is_none());
    assert!(!rahmen_bestaetigen(&mut s, 0, 0));
    assert!(!rahmen_setzen(
        &mut s,
        0,
        7,
        [0.1, 0.1, 0.2, 0.2],
        None,
        "pruefer"
    ));
}

// ---------- naechste_stelle (`pruefen.html:1918-1928`) ----------

/// (gewählte Zeile, gewählte Stelle)
type Jetzt = Option<(usize, Option<usize>)>;

#[test]
fn naechste_stelle_rundum() {
    let s = seite(json!({"zeilen": [
        {"n": 1, "text": "[?a] [?⟨b⟩]", "unsicher": [{"stelle": "[?a]"}, {"stelle": "[?⟨b⟩]"}]},
        {"n": 2, "text": "nichts"},
        {"n": 3, "text": "[?c] [?d]", "unsicher": [{"stelle": "[?c]"}, {"stelle": "[?d]", "grund": "Gabelsberger"}]},
        {"n": 4, "text": "[?e]", "unsicher": [{"stelle": "[?e]"}]}
    ]}));
    // Sollwerte: `naechsteUnsichere` mit node
    let faelle: &[(Jetzt, bool, (usize, usize))] = &[
        (None, true, (0, 0)),
        (None, false, (3, 0)),
        (Some((3, Some(0))), true, (0, 0)),
        (Some((0, Some(0))), false, (3, 0)),
        (Some((0, Some(0))), true, (2, 0)),
        (Some((2, Some(0))), false, (0, 0)),
        (Some((1, None)), true, (2, 0)),
        (Some((1, None)), false, (0, 0)),
        (Some((3, None)), true, (0, 0)),
        (Some((0, None)), false, (3, 0)),
        (Some((0, Some(1))), true, (2, 0)),
        (Some((0, Some(1))), false, (3, 0)),
    ];
    for &(jetzt, vor, erwartet) in faelle {
        assert_eq!(
            naechste_stelle(&s, jetzt, vor),
            Some(erwartet),
            "{jetzt:?} {vor}"
        );
    }
    let leer = seite(json!({"zeilen": [{"n": 1, "text": "x"}]}));
    assert_eq!(naechste_stelle(&leer, None, true), None);
}

// ---------- Fix-Runde 1 (R23, R24, R25) ----------

#[test]
fn falle_modell_ohne_vermerke() {
    // Modell ohne Vermerke aus der Seite (nur `aus_auszeichnung`): nichts löschen
    let mut s = seite(
        json!({"zeilen": [{"n": 1, "text": "[?Anna] x", "unsicher": [
            {"stelle": "[?Anna]", "pruefer": true, "falsch": true, "bisher": "Ana", "kasten": [1, 2, 3, 4]}
        ]}]}),
    );
    let vorher = s.zu_bytes();
    let m = Zeilenmodell::aus_auszeichnung("[?Anna] x").unwrap();
    assert_eq!(
        bearbeitung_uebernehmen(&mut s, 0, "[?Anna] x", &m),
        Ok(false)
    );
    assert_eq!(s.zu_bytes(), vorher);
    nach_bearbeitung(s.zeile_mut(0).unwrap(), &m);
    assert_eq!(s.zu_bytes(), vorher);
    // mit Textänderung: die Flags des Eintrags bleiben trotzdem
    let mut m = Zeilenmodell::aus_auszeichnung("[?Anna] x").unwrap();
    assert!(m.einfuegen(9, "y"));
    assert_eq!(
        bearbeitung_uebernehmen(&mut s, 0, "[?Anna] x", &m),
        Ok(true)
    );
    gleich(
        s.zeile(0).unwrap(),
        json!({"n": 1, "text": "[?Anna] xy", "unsicher": [
            {"stelle": "[?Anna]", "pruefer": true, "falsch": true, "bisher": "Ana", "kasten": [1, 2, 3, 4]}]}),
    );
}

#[test]
fn unstimmige_liste_wird_erst_abgeglichen() {
    // Eintrag fehlt für die erste Stelle: `kasten` bleibt an „Kind“
    let mut s = seite(
        json!({"zeilen": [{"n": 1, "text": "[?Anna] [?Kind] x", "unsicher": [
            {"stelle": "[?Kind]", "kasten": [3], "pruefer": true}
        ]}]}),
    );
    let mut m = zeilenmodell_lesen(s.zeile(0).unwrap()).unwrap();
    assert!(m.stellen()[1].vermerk.pruefer);
    assert!(!m.stellen()[0].vermerk.pruefer);
    assert!(m.einfuegen(m.len(), "y"));
    nach_bearbeitung(s.zeile_mut(0).unwrap(), &m);
    gleich(
        s.zeile(0).unwrap(),
        json!({"n": 1, "text": "[?Anna] [?Kind] xy", "unsicher": [
            {"stelle": "[?Anna]", "x": 0.06, "lesarten": ["Anna"], "zeichen": null, "grund": ""},
            {"stelle": "[?Kind]", "kasten": [3], "pruefer": true}]}),
    );

    // vertauschte Reihenfolge: die Kästen bleiben bei ihrem Wort
    let mut s = seite(
        json!({"zeilen": [{"n": 1, "text": "[?Anna] [?Kind]", "unsicher": [
            {"stelle": "[?Kind]", "kasten": [1]}, {"stelle": "[?Anna]", "kasten": [2]}
        ]}]}),
    );
    let mut m = zeilenmodell_lesen(s.zeile(0).unwrap()).unwrap();
    assert!(m.einfuegen(m.len(), " x"));
    nach_bearbeitung(s.zeile_mut(0).unwrap(), &m);
    gleich(
        s.zeile(0).unwrap(),
        json!({"n": 1, "text": "[?Anna] [?Kind] x", "unsicher": [
            {"stelle": "[?Anna]", "kasten": [2]}, {"stelle": "[?Kind]", "kasten": [1]}]}),
    );
}

#[test]
fn ks_linker_teil() {
    let mut s = seite(
        json!({"zeilen": [{"n": 1, "text": "[?Anna Kind]", "unsicher": [
            {"stelle": "[?Anna Kind]", "x": 0.1, "lesarten": ["Anna Kind"], "zeichen": null, "grund": "",
             "pruefer": true, "kasten": [0.1, 0.19, 0.3, 0.21], "eigen": 1}
        ]}]}),
    );
    let mut m = zeilenmodell_lesen(s.zeile(0).unwrap()).unwrap();
    let i = idx(&m, "Anna");
    assert!(m.umschalten(i, i + 4, FormatArt::Kurzschrift));
    assert_eq!(m.zu_auszeichnung(), "⟨?⟩ [?Kind]");
    nach_bearbeitung(s.zeile_mut(0).unwrap(), &m);
    gleich(
        s.zeile(0).unwrap(),
        json!({"n": 1, "text": "⟨?⟩ [?Kind]", "unsicher": [
            {"stelle": "[?Kind]", "x": 0.1, "lesarten": ["Anna Kind"], "zeichen": null, "grund": "",
             "pruefer": true, "kasten": [0.1, 0.19, 0.3, 0.21], "eigen": 1}]}),
    );
}

#[test]
fn personen_ersetzen_leeres_alt() {
    let mut s = seite(json!({"zeilen": [], "eintraege": [
        {"zeilen": [2], "datum": "1878", "personen": [{"name": "Anna"}]}]}));
    let vorher = s.zu_bytes();
    assert_eq!(personen_ersetzen(&mut s, 2, "", "x"), 0);
    assert_eq!(s.zu_bytes(), vorher);
}

#[test]
fn rahmen_knoepfe_nicht_bei_eigenem_kasten() {
    let mut s = seite(json!({"zeilen": [{"n": 1, "text": "[?⟨Kd⟩]",
        "unsicher": [{"stelle": "[?⟨Kd⟩]", "kasten": [0.1, 0.1, 0.2, 0.2]}],
        "kurzschrift_rahmen": [{"nr": 0, "stelle": "[?⟨Kd⟩]", "kasten": [0.1, 0.1, 0.3, 0.2], "quelle": "auto"}]}]}));
    let vorher = s.zu_bytes();
    assert!(!rahmen_bestaetigen(&mut s, 0, 0));
    assert!(!rahmen_entfernen(&mut s, 0, 0));
    assert_eq!(s.zu_bytes(), vorher);
    // ohne eigenen Kasten gehen beide
    s.zeile_mut(0).unwrap()["unsicher"][0]
        .as_object_mut()
        .unwrap()
        .shift_remove("kasten");
    assert!(rahmen_bestaetigen(&mut s, 0, 0));
    assert!(rahmen_entfernen(&mut s, 0, 0));
}

// ---------- Fix-Runde 2 (R26) ----------

#[test]
fn umschalten_nach_laden_wird_geschrieben() {
    let mut s = seite(
        json!({"zeilen": [{"n": 1, "text": "[?Anna] x", "unsicher": [
            {"stelle": "[?Anna]", "kasten": [1]}
        ]}]}),
    );
    let mut m = zeilenmodell_lesen(s.zeile(0).unwrap()).unwrap();
    // der einzige öffentliche Weg, einen Vermerk zu ändern: der Knopf
    assert!(m.umschalten(1, 1, FormatArt::IchUnsicher));
    assert_eq!(
        bearbeitung_uebernehmen(&mut s, 0, "[?Anna] x", &m),
        Ok(true)
    );
    gleich(
        s.zeile(0).unwrap(),
        json!({"n": 1, "text": "[?Anna] x", "unsicher": [
            {"stelle": "[?Anna]", "kasten": [1], "pruefer": true, "grund": "Prüfer: unsicher"}]}),
    );
}

#[test]
fn ich_unsicher_bei_schon_pruefer_schreibt_nichts() {
    // Modell ohne Vermerke, Eintrag schon `pruefer: true` (ohne Grund)
    let mut s = seite(
        json!({"zeilen": [{"n": 1, "text": "[?Anna] x", "unsicher": [
            {"stelle": "[?Anna]", "pruefer": true}
        ]}]}),
    );
    let vorher = s.zu_bytes();
    let mut m = Zeilenmodell::aus_auszeichnung("[?Anna] x").unwrap();
    assert!(m.umschalten(1, 1, FormatArt::IchUnsicher));
    assert_eq!(
        bearbeitung_uebernehmen(&mut s, 0, "[?Anna] x", &m),
        Ok(false)
    );
    assert_eq!(s.zu_bytes(), vorher);
    nach_bearbeitung(s.zeile_mut(0).unwrap(), &m);
    assert_eq!(s.zu_bytes(), vorher);
}

/// Schluss-Review A-M1 (R81): Personen ziehen nur ganze Wörter nach, nie einen Teil.
#[test]
fn personen_nachziehen_nur_ganze_woerter() {
    let mut s = seite(json!({"zeilen": [], "eintraege": [
        {"zeilen": [2], "personen": [{"name": "Annamaria Muster", "vorname": "Anna"}]}
    ]}));
    assert_eq!(personen_nachziehen(&mut s, 2, "Anna", "Anne"), 1);
    assert_eq!(
        s.doc()["eintraege"][0]["personen"][0],
        json!({"name": "Annamaria Muster", "vorname": "Anne"})
    );
}
