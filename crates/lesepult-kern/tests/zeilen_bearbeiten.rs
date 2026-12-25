//! Task 25a: Zeilen einfügen, löschen, teilen, zusammenführen, verschieben und ihre Lage
//! (`y`, `x0`, `x1`, `grundlinie`).
//!
//! Anlass (Ruling R48): eine Seite mit zwei Textblöcken nebeneinander, jeder mit eigenen
//! Grundlinien; eine Zeile geht nicht immer von ganz links nach ganz rechts. Die Seite
//! hier ist nach diesem Muster **erfunden** (Namen wie in `FORMAT.md`).

use lesepult_kern::format::formatieren;
use lesepult_kern::seite::Seite;
use lesepult_kern::zeilen_bearbeiten::{
    Lage, ZeilenFehler, lage, lage_setzen, neu_nummerieren, zeile_einfuegen, zeile_loeschen,
    zeile_teilen, zeile_verschieben, zeilen_zusammenfuehren, zeilenhoehe,
};
use serde_json::{Value, json};

const Z3: &str = "die Gd. Verwaltung\t\t\t\t\t\tLeumund u. Vermögen";

/// Erfundene Seite nach dem Muster der Doppelblock-Seite: links „Der Pflegschaftsrath /
/// u. / die Gd. Verwaltung“, rechts ein eigener Block, dessen erste Zeile die
/// Zeilenerkennung an Zeile 3 gehängt hat.
fn roh() -> Value {
    json!({
        "bild": "DSC09999.JPG",
        "zeilen": [
            {"id": "z-00000001", "n": 1, "y": 0.3, "x0": 0.115, "x1": 0.6, "text": "Der Pflegschaftsrath"},
            {"id": "z-00000002", "n": 2, "y": 0.33, "x0": 0.115, "x1": 0.6, "text": "u."},
            {"id": "z-00000003", "n": 3, "y": 0.36, "x0": 0.115, "x1": 0.9425, "text": Z3,
             "spalten": [0.115, null, null, null, null, null, 0.62], "zusatz_x": 1},
            {"id": "z-00000004", "n": 4, "y": 0.39, "x0": 0.62, "x1": 0.9425, "text": "der Anna Muster"},
            {"id": "z-00000005", "n": 5, "y": 0.42, "x0": 0.62, "x1": 0.9425, "text": "betr."}
        ],
        "eintraege": [
            {"nr": 1, "art": "Leumund", "zeilen": [3], "personen": [{"name": "Anna Muster"}]},
            {"nr": 2, "art": "Leumund", "zeilen": [4, 5]}
        ],
        "summen": [{"art": "Monat", "zeile": 3}, {"art": "Jahr", "zeile": 5}, {"art": "Jahr", "zeile": null}]
    })
}

fn seite(v: &Value) -> Seite {
    Seite::aus_bytes(v.to_string().as_bytes()).unwrap()
}

fn z(s: &Seite, i: usize) -> serde_json::Map<String, Value> {
    s.zeile(i).unwrap().clone()
}

fn text(s: &Seite, i: usize) -> String {
    z(s, i)["text"].as_str().unwrap().to_string()
}

fn ns(s: &Seite) -> Vec<i64> {
    (0..s.zeilen_anzahl())
        .map(|i| z(s, i)["n"].as_i64().unwrap())
        .collect()
}

fn lueckenlos(s: &Seite) {
    let erwartet: Vec<i64> = (1..=s.zeilen_anzahl() as i64).collect();
    assert_eq!(ns(s), erwartet);
}

fn eintrag_zeilen(s: &Seite, e: usize) -> Value {
    s.doc()["eintraege"][e]["zeilen"].clone()
}

fn summe(s: &Seite, k: usize) -> Value {
    s.doc()["summen"][k]["zeile"].clone()
}

fn nah(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

// ---------- Teilen ----------

#[test]
fn teilen_an_tab() {
    let mut s = seite(&roh());
    let pos = Z3.find('\t').unwrap();
    let neu = zeile_teilen(&mut s, 2, pos, Some(0.62));
    assert_eq!(neu, 3);
    assert_eq!(s.zeilen_anzahl(), 6);
    assert_eq!(text(&s, 2), "die Gd. Verwaltung");
    assert_eq!(z(&s, 2)["x1"], json!(0.615));
    assert_eq!(z(&s, 2)["x0"], json!(0.115));
    assert_eq!(z(&s, 2)["id"], json!("z-00000003"));
    assert_eq!(text(&s, 3), "Leumund u. Vermögen");
    assert_eq!(z(&s, 3)["x0"], json!(0.62));
    assert_eq!(z(&s, 3)["x1"], json!(0.9425));
    assert_eq!(z(&s, 3)["y"], json!(0.36));
    assert!(!z(&s, 3).contains_key("id"), "neue Zeile ohne id");
    // Spalten folgen ihren Tab-Teilen.
    assert_eq!(z(&s, 2)["spalten"], json!([0.115]));
    assert_eq!(z(&s, 3)["spalten"], json!([0.62]));
    lueckenlos(&s);
    // Lage über die Funktion
    let l = lage(&s, 3);
    assert_eq!(
        l,
        Lage {
            y: 0.36,
            x0: Some(0.62),
            x1: Some(0.9425)
        }
    );
}

#[test]
fn teilen_ohne_x_nimmt_spaltenanfang() {
    let mut s = seite(&roh());
    let neu = zeile_teilen(&mut s, 2, Z3.find('\t').unwrap() + 2, None);
    assert_eq!(
        z(&s, neu)["x0"],
        json!(0.62),
        "Anfang des Tab-Teils aus spalten"
    );
    assert_eq!(z(&s, 2)["x1"], json!(0.615));
}

fn listen_zeile() -> Value {
    json!({
        "zeilen": [{
            "n": 1, "y": 0.5, "x0": 0.1, "x1": 0.9,
            "text": "Anna [?Muster] ⟨?⟩ geb.\t[?Leumund] ⟨?⟩ ⟨?⟩ betr.",
            "unsicher": [
                {"stelle": "[?Muster]", "x": 0.2, "lesarten": ["Muster"], "kasten": [0.18, 0.49, 0.26, 0.51]},
                {"stelle": "[?Leumund]", "x": 0.65, "lesarten": ["Leumund"]}
            ],
            "aufgeloest": [
                {"stelle": "[?A]", "lesung": "A", "x": 0.25, "zeichen": null, "von": "Prüfer"},
                {"stelle": "[?B]", "lesung": "B", "x": 0.66, "zeichen": null, "von": "Prüfer"},
                {"stelle": "[?C]", "lesung": "C", "x": null, "zeichen": null, "kasten": [0.7, 0.49, 0.8, 0.51], "von": "Prüfer"}
            ],
            "kurzschrift_rahmen": [
                {"nr": 0, "stelle": "⟨?⟩", "kasten": [0.28, 0.49, 0.32, 0.51], "quelle": "auto"},
                {"nr": 1, "stelle": "⟨?⟩", "kasten": [0.73, 0.49, 0.77, 0.51], "quelle": "pruefer"},
                {"nr": 2, "stelle": "⟨?⟩", "kasten": [0.78, 0.49, 0.82, 0.51], "quelle": "auto"}
            ],
            "notiz": "Anna Muster am Rand",
            "fremdlesungen": [{"quelle": "Test", "text": "Anna Muster"}]
        }]
    })
}

#[test]
fn teilen_verteilt_listen() {
    let mut s = seite(&listen_zeile());
    let t = text(&s, 0);
    let neu = zeile_teilen(&mut s, 0, t.find('\t').unwrap(), Some(0.6));
    assert_eq!(neu, 1);
    let (a, b) = (z(&s, 0), z(&s, 1));
    assert_eq!(a["text"], json!("Anna [?Muster] ⟨?⟩ geb."));
    assert_eq!(b["text"], json!("[?Leumund] ⟨?⟩ ⟨?⟩ betr."));
    // unsicher folgt seiner Stelle, mit allen Feldern, Reihenfolge bleibt
    assert_eq!(
        a["unsicher"],
        json!([{"stelle": "[?Muster]", "x": 0.2, "lesarten": ["Muster"], "kasten": [0.18, 0.49, 0.26, 0.51]}])
    );
    assert_eq!(
        b["unsicher"],
        json!([{"stelle": "[?Leumund]", "x": 0.65, "lesarten": ["Leumund"]}])
    );
    // Rahmen nach Kasten-Mitte, `nr` je Zeile ab 0
    let nr = |o: &serde_json::Map<String, Value>| -> Vec<(i64, f64)> {
        o["kurzschrift_rahmen"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| (r["nr"].as_i64().unwrap(), r["kasten"][0].as_f64().unwrap()))
            .collect()
    };
    assert_eq!(nr(&a), vec![(0, 0.28)]);
    assert_eq!(nr(&b), vec![(0, 0.73), (1, 0.78)]);
    assert_eq!(b["kurzschrift_rahmen"][0]["quelle"], json!("pruefer"));
    // aufgeloest nach x bzw. Kasten-Mitte
    let lesungen = |o: &serde_json::Map<String, Value>| -> Vec<String> {
        o["aufgeloest"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["lesung"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(lesungen(&a), vec!["A"]);
    assert_eq!(lesungen(&b), vec!["B", "C"]);
    // Notiz und Fremdlesungen bleiben an der ersten Zeile
    assert_eq!(a["notiz"], json!("Anna Muster am Rand"));
    assert!(!b.contains_key("notiz"));
    assert!(!b.contains_key("fremdlesungen"));
}

#[test]
fn teilen_nie_in_stelle() {
    let t = "die Gd. Verwaltung [?Leumund] u. Vermögen";
    let mut s = seite(&json!({"zeilen": [{
        "n": 1, "y": 0.5, "text": t,
        "unsicher": [{"stelle": "[?Leumund]", "x": 0.5, "lesarten": []}]
    }]}));
    let mitten = t.find("Leu").unwrap() + 2;
    let neu = zeile_teilen(&mut s, 0, mitten, None);
    assert_eq!(text(&s, 0), "die Gd. Verwaltung");
    assert_eq!(text(&s, neu), "[?Leumund] u. Vermögen");
    assert!(!z(&s, 0).contains_key("unsicher"), "leere Liste fällt weg");
    assert_eq!(z(&s, neu)["unsicher"][0]["stelle"], json!("[?Leumund]"));
    // auch nicht in ⟨…⟩ oder einer anderen Klammer
    let t = "Anna ⟨Kind⟩ und _Muster Zeile_";
    let mut s = seite(&json!({"zeilen": [{"n": 1, "y": 0.5, "text": t}]}));
    let neu = zeile_teilen(&mut s, 0, t.find("ind").unwrap(), None);
    assert_eq!(text(&s, 0), "Anna");
    assert_eq!(text(&s, neu), "⟨Kind⟩ und _Muster Zeile_");
    let neu = zeile_teilen(&mut s, neu, "⟨Kind⟩ und _Muster Z".len(), None);
    assert_eq!(text(&s, 1), "⟨Kind⟩ und");
    assert_eq!(text(&s, neu), "_Muster Zeile_");
}

#[test]
fn teilen_grundlinie() {
    let mut s = seite(&json!({"zeilen": [{
        "n": 1, "y": 0.5, "x0": 0.1, "x1": 0.6, "text": "eins zwei drei vier",
        "grundlinie": [[0.1, 0.5], [0.2, 0.51], [0.3, 0.52], [0.4, 0.53], [0.5, 0.54], [0.6, 0.55]]
    }]}));
    let neu = zeile_teilen(&mut s, 0, "eins zwei".len(), Some(0.35));
    assert_eq!(text(&s, 0), "eins zwei");
    assert_eq!(text(&s, neu), "drei vier");
    assert_eq!(
        z(&s, 0)["grundlinie"],
        json!([[0.1, 0.5], [0.2, 0.51], [0.3, 0.52], [0.35, 0.525]])
    );
    assert_eq!(
        z(&s, neu)["grundlinie"],
        json!([[0.35, 0.525], [0.4, 0.53], [0.5, 0.54], [0.6, 0.55]])
    );
    // Ein Teil mit weniger als 2 Punkten bekommt keine Grundlinie.
    let mut s = seite(&json!({"zeilen": [{
        "n": 1, "y": 0.5, "text": "eins zwei",
        "grundlinie": [[0.3, 0.5], [0.6, 0.53]]
    }]}));
    let neu = zeile_teilen(&mut s, 0, 4, Some(0.2));
    assert!(!z(&s, 0).contains_key("grundlinie"));
    assert_eq!(z(&s, neu)["grundlinie"], json!([[0.3, 0.5], [0.6, 0.53]]));
}

#[test]
fn teilen_eintraege_nennen_beide() {
    let mut s = seite(&roh());
    zeile_teilen(&mut s, 2, Z3.find('\t').unwrap(), Some(0.62));
    assert_eq!(eintrag_zeilen(&s, 0), json!([3, 4]));
    assert_eq!(eintrag_zeilen(&s, 1), json!([5, 6]));
    assert_eq!(summe(&s, 0), json!(3));
    assert_eq!(summe(&s, 1), json!(6));
    assert_eq!(summe(&s, 2), Value::Null);
}

// ---------- Zusammenführen ----------

#[test]
fn zusammenfuehren_kehrt_teilen_um() {
    let mut s = seite(&roh());
    zeile_teilen(&mut s, 2, Z3.find('\t').unwrap(), Some(0.62));
    zeilen_zusammenfuehren(&mut s, 2).unwrap();
    assert_eq!(s.zeilen_anzahl(), 5);
    assert_eq!(text(&s, 2), "die Gd. Verwaltung\tLeumund u. Vermögen");
    assert_eq!(z(&s, 2)["x0"], json!(0.115));
    assert_eq!(z(&s, 2)["x1"], json!(0.9425));
    assert_eq!(z(&s, 2)["y"], json!(0.36));
    assert_eq!(z(&s, 2)["id"], json!("z-00000003"));
    assert_eq!(z(&s, 2)["spalten"], json!([0.115, 0.62]));
    assert_eq!(z(&s, 2)["zusatz_x"], json!(1));
    lueckenlos(&s);
    assert_eq!(eintrag_zeilen(&s, 0), json!([3]));
    assert_eq!(eintrag_zeilen(&s, 1), json!([4, 5]));
    assert_eq!(summe(&s, 1), json!(5));

    // Listen vollständig, Rahmen-`nr` fortgezählt
    let mut s = seite(&listen_zeile());
    let vorher = z(&s, 0);
    let t = text(&s, 0);
    zeile_teilen(&mut s, 0, t.find('\t').unwrap(), Some(0.6));
    zeilen_zusammenfuehren(&mut s, 0).unwrap();
    let nachher = z(&s, 0);
    assert_eq!(nachher["text"], vorher["text"]);
    assert_eq!(nachher["unsicher"], vorher["unsicher"]);
    assert_eq!(nachher["kurzschrift_rahmen"], vorher["kurzschrift_rahmen"]);
    assert_eq!(nachher["aufgeloest"], vorher["aufgeloest"]);
    assert_eq!(nachher["x0"], vorher["x0"]);
    assert_eq!(nachher["x1"], vorher["x1"]);
    assert_eq!(nachher["notiz"], vorher["notiz"]);
}

#[test]
fn zusammenfuehren_grundlinie() {
    let mut s = seite(&json!({"zeilen": [{
        "n": 1, "y": 0.5, "x0": 0.1, "x1": 0.6, "text": "eins zwei drei vier",
        "grundlinie": [[0.1, 0.5], [0.3, 0.52], [0.6, 0.55]]
    }]}));
    zeile_teilen(&mut s, 0, "eins zwei".len(), Some(0.35));
    zeilen_zusammenfuehren(&mut s, 0).unwrap();
    assert_eq!(
        z(&s, 0)["grundlinie"],
        json!([[0.1, 0.5], [0.3, 0.52], [0.35, 0.525], [0.6, 0.55]])
    );
    // nur eine hat eine Grundlinie: weg
    let mut s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.5, "text": "a", "grundlinie": [[0.1, 0.5], [0.3, 0.52]]},
        {"n": 2, "y": 0.5, "text": "b"}
    ]}));
    zeilen_zusammenfuehren(&mut s, 0).unwrap();
    assert!(!z(&s, 0).contains_key("grundlinie"));
    assert_eq!(text(&s, 0), "a\tb");
}

#[test]
fn zusammenfuehren_andere_haelfte_verweigert() {
    let v = json!({"doppelseite": true, "zeilen": [
        {"n": 1, "y": 0.3, "seite_teil": "links", "text": "Anna"},
        {"n": 2, "y": 0.3, "seite_teil": "rechts", "text": "Muster"}
    ]});
    let mut s = seite(&v);
    assert_eq!(
        zeilen_zusammenfuehren(&mut s, 0),
        Err(ZeilenFehler::AndereHaelfte)
    );
    assert_eq!(s, seite(&v), "unverändert");
    assert_eq!(zeilen_zusammenfuehren(&mut s, 1), Err(ZeilenFehler::Fehlt));
}

// ---------- Löschen, Einfügen, Verschieben ----------

#[test]
fn loeschen_nummeriert_und_bereinigt() {
    let mut s = seite(&roh());
    let weg = zeile_loeschen(&mut s, 2);
    assert_eq!(weg["text"], json!(Z3));
    assert_eq!(weg["id"], json!("z-00000003"));
    assert_eq!(s.zeilen_anzahl(), 4);
    lueckenlos(&s);
    assert_eq!(text(&s, 2), "der Anna Muster");
    assert_eq!(eintrag_zeilen(&s, 0), json!([]));
    assert_eq!(eintrag_zeilen(&s, 1), json!([3, 4]));
    assert_eq!(summe(&s, 0), Value::Null);
    assert_eq!(summe(&s, 1), json!(4));
    assert_eq!(zeile_loeschen(&mut s, 9), Value::Null, "keine Zeile 10");
}

#[test]
fn einfuegen_zwischen() {
    let mut s = seite(&json!({"doppelseite": true, "zeilen": [
        {"id": "z-0000000a", "n": 1, "y": 0.3, "x0": 0.08, "x1": 0.46, "seite_teil": "links", "text": "Anna"},
        {"id": "z-0000000b", "n": 2, "y": 0.34, "x0": 0.08, "x1": 0.46, "seite_teil": "links", "text": "Muster"},
        {"id": "z-0000000c", "n": 3, "y": 0.3, "x0": 0.54, "x1": 0.93, "seite_teil": "rechts", "text": "geb."}
    ], "eintraege": [{"zeilen": [2, 3]}]}));
    let i = zeile_einfuegen(&mut s, Some(0), None);
    assert_eq!(i, 1);
    let neu = z(&s, 1);
    assert_eq!(neu["y"], json!(0.32));
    assert_eq!(neu["seite_teil"], json!("links"));
    assert_eq!(neu["text"], json!(""));
    assert!(!neu.contains_key("id"));
    let schluessel: Vec<&str> = neu.keys().map(String::as_str).collect();
    assert_eq!(schluessel, ["n", "y", "x0", "x1", "seite_teil", "text"]);
    lueckenlos(&s);
    assert_eq!(eintrag_zeilen(&s, 0), json!([3, 4]));
    // hinter der letzten: y + Zeilenhöhe; mit Lage: diese Lage
    let j = zeile_einfuegen(&mut s, Some(3), None);
    assert_eq!(j, 4);
    assert!(nah(z(&s, 4)["y"].as_f64().unwrap(), 0.3 + zeilenhoehe(&s)));
    let k = zeile_einfuegen(
        &mut s,
        None,
        Some(Lage {
            y: 0.2,
            x0: Some(0.5),
            x1: Some(0.7),
        }),
    );
    assert_eq!(k, 0);
    assert_eq!(z(&s, 0)["y"], json!(0.2));
    assert_eq!(z(&s, 0)["x0"], json!(0.5));
    assert_eq!(z(&s, 0)["x1"], json!(0.7));
    lueckenlos(&s);
}

#[test]
fn zeilenhoehe_je_block() {
    // Zwei Blöcke nebeneinander, versetzt: Abstand je Block 0,03, nicht 0,015.
    let s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.3, "x0": 0.1, "x1": 0.5, "text": "a"},
        {"n": 2, "y": 0.315, "x0": 0.6, "x1": 0.9, "text": "b"},
        {"n": 3, "y": 0.33, "x0": 0.1, "x1": 0.5, "text": "c"},
        {"n": 4, "y": 0.345, "x0": 0.6, "x1": 0.9, "text": "d"},
        {"n": 5, "y": 0.36, "x0": 0.1, "x1": 0.5, "text": "e"}
    ]}));
    assert!(nah(zeilenhoehe(&s), 0.03), "{}", zeilenhoehe(&s));
    let leer = seite(&json!({"zeilen": [{"n": 1, "y": 0.3, "text": "a"}]}));
    assert_eq!(zeilenhoehe(&leer), 0.025);
}

#[test]
fn verschieben_tauscht_reihenfolge() {
    let mut s = seite(&roh());
    let vorher: Vec<(Value, Value, Value)> = (0..5)
        .map(|i| {
            (
                z(&s, i)["y"].clone(),
                z(&s, i)["x0"].clone(),
                z(&s, i)["x1"].clone(),
            )
        })
        .collect();
    assert_eq!(zeile_verschieben(&mut s, 2, true), Some(1));
    assert_eq!(text(&s, 1), Z3);
    assert_eq!(text(&s, 2), "u.");
    // Lage bleibt an der Zeile
    assert_eq!(z(&s, 1)["y"], vorher[2].0);
    assert_eq!(z(&s, 1)["x1"], vorher[2].2);
    assert_eq!(z(&s, 2)["y"], vorher[1].0);
    lueckenlos(&s);
    assert_eq!(eintrag_zeilen(&s, 0), json!([2]));
    assert_eq!(summe(&s, 0), json!(2));
    assert_eq!(zeile_verschieben(&mut s, 0, true), None);
    assert_eq!(zeile_verschieben(&mut s, 4, false), None);
    assert_eq!(zeile_verschieben(&mut s, 1, false), Some(2));
    assert_eq!(text(&s, 2), Z3);
    assert_eq!(eintrag_zeilen(&s, 0), json!([3]));
}

#[test]
fn neu_nummerieren_wie_web_app() {
    // `n` = Index + 1; Verweise über die Zuordnung alt → neu, weggefallene raus/`null`.
    let mut s = seite(&json!({
        "zeilen": [{"n": 4, "text": "a"}, {"n": 2, "text": "b"}, {"n": 7, "text": "c"}],
        "eintraege": [{"zeilen": [2, 9, 4]}, {"art": "ohne"}],
        "summen": [{"zeile": 7}, {"zeile": 5}, {"art": "ohne"}]
    }));
    neu_nummerieren(&mut s);
    assert_eq!(ns(&s), vec![1, 2, 3]);
    assert_eq!(eintrag_zeilen(&s, 0), json!([2, 1]));
    assert_eq!(summe(&s, 0), json!(3));
    assert_eq!(summe(&s, 1), Value::Null);
    assert!(
        !s.doc()["summen"][2]
            .as_object()
            .unwrap()
            .contains_key("zeile")
    );
}

// ---------- Lage setzen ----------

fn gl_zeile() -> Value {
    json!({"zeilen": [{
        "n": 1, "y": 0.5, "x0": 0.1, "x1": 0.6, "text": "eins\tzwei\tdrei",
        "spalten": [0.1, 0.3, 0.5],
        "grundlinie": [[0.1, 0.5], [0.2, 0.51], [0.3, 0.52], [0.4, 0.53], [0.5, 0.54], [0.6, 0.55]]
    }]})
}

#[test]
fn lage_setzen_verschiebt_grundlinie() {
    let mut s = seite(&gl_zeile());
    lage_setzen(
        &mut s,
        0,
        Lage {
            y: 0.52,
            x0: Some(0.1),
            x1: Some(0.6),
        },
    );
    assert_eq!(z(&s, 0)["y"], json!(0.52));
    assert_eq!(
        z(&s, 0)["grundlinie"],
        json!([
            [0.1, 0.52],
            [0.2, 0.53],
            [0.3, 0.54],
            [0.4, 0.55],
            [0.5, 0.56],
            [0.6, 0.57]
        ])
    );
    // Ganzer Kasten waagerecht verschoben: Grundlinie mit.
    lage_setzen(
        &mut s,
        0,
        Lage {
            y: 0.52,
            x0: Some(0.15),
            x1: Some(0.65),
        },
    );
    assert_eq!(z(&s, 0)["grundlinie"][0], json!([0.15, 0.52]));
    assert_eq!(z(&s, 0)["grundlinie"][5], json!([0.65, 0.57]));
}

#[test]
fn lage_setzen_kuerzt_grundlinie() {
    let mut s = seite(&gl_zeile());
    lage_setzen(
        &mut s,
        0,
        Lage {
            y: 0.5,
            x0: Some(0.25),
            x1: Some(0.450_04),
        },
    );
    let zl = z(&s, 0);
    assert_eq!(zl["x0"], json!(0.25));
    assert_eq!(zl["x1"], json!(0.45), "auf 4 Stellen");
    assert_eq!(
        zl["grundlinie"],
        json!([[0.25, 0.515], [0.3, 0.52], [0.4, 0.53], [0.45, 0.535]])
    );
    // Spalten außerhalb von [x0, x1] werden null.
    assert_eq!(zl["spalten"], json!([null, 0.3, null]));
    // Begrenzt auf [0, 1], x0 < x1; weniger als 2 Punkte: Grundlinie weg.
    lage_setzen(
        &mut s,
        0,
        Lage {
            y: 1.3,
            x0: Some(0.9),
            x1: Some(0.92),
        },
    );
    let zl = z(&s, 0);
    assert_eq!(zl["y"], json!(1.0));
    assert!(!zl.contains_key("grundlinie"));
    lage_setzen(
        &mut s,
        0,
        Lage {
            y: 0.5,
            x0: Some(0.7),
            x1: Some(0.4),
        },
    );
    assert_eq!(z(&s, 0)["x0"], json!(0.4));
    assert_eq!(z(&s, 0)["x1"], json!(0.7));
}

// ---------- Unbekannte Felder ----------

#[test]
fn unbekannte_felder_bleiben() {
    let original = roh();
    let mut s = seite(&original);
    let schluessel_vorher: Vec<String> = z(&s, 2).keys().cloned().collect();
    zeile_teilen(&mut s, 2, Z3.find('\t').unwrap(), Some(0.62));
    let schluessel_nachher: Vec<String> = z(&s, 2).keys().cloned().collect();
    assert_eq!(schluessel_vorher, schluessel_nachher);
    assert_eq!(z(&s, 2)["zusatz_x"], json!(1));
    // Rundlauf bytegleich bis auf die geänderten Werte
    let mut erwartet = original.clone();
    {
        let zeilen = erwartet["zeilen"].as_array_mut().unwrap();
        zeilen[2]["text"] = json!("die Gd. Verwaltung");
        zeilen[2]["x1"] = json!(0.615);
        zeilen[2]["spalten"] = json!([0.115]);
        zeilen.insert(
            3,
            json!({"n": 4, "y": 0.36, "x0": 0.62, "x1": 0.9425, "text": "Leumund u. Vermögen", "spalten": [0.62]}),
        );
        zeilen[4]["n"] = json!(5);
        zeilen[5]["n"] = json!(6);
        erwartet["eintraege"][0]["zeilen"] = json!([3, 4]);
        erwartet["eintraege"][1]["zeilen"] = json!([5, 6]);
        erwartet["summen"][1]["zeile"] = json!(6);
    }
    assert_eq!(
        String::from_utf8(s.zu_bytes()).unwrap(),
        formatieren(&erwartet)
    );
}

/// Fix-Runde 1: Passt `unsicher` nicht zum Text, wird nach dem `stelle`-Text verteilt
/// (wie `abgleichen`), nicht nach Platz; kein Eintrag fällt weg.
#[test]
fn teilen_unstimmige_liste_nach_stelle() {
    let t = "[?A] x\t[?B]";
    let mut s = seite(&json!({"bild": "a.jpg", "zeilen": [
        {"n": 1, "y": 0.5, "x0": 0.1, "x1": 0.9, "text": t, "unsicher": [
            {"stelle": "[?C]", "lesarten": ["alt"]},
            {"stelle": "[?B]", "lesarten": ["Bb"], "pruefer": true, "kasten": [0.7, 0.49, 0.75, 0.51]}
        ]}
    ]}));
    zeile_teilen(&mut s, 0, t.find('\t').unwrap(), Some(0.5));
    assert!(!z(&s, 0).contains_key("unsicher"), "{:?}", z(&s, 0));
    assert_eq!(
        z(&s, 1)["unsicher"],
        json!([
            {"stelle": "[?C]", "lesarten": ["alt"]},
            {"stelle": "[?B]", "lesarten": ["Bb"], "pruefer": true, "kasten": [0.7, 0.49, 0.75, 0.51]}
        ])
    );
}

/// Stimmige Rahmen folgen ihrer `nr`, auch wenn ihr Kasten auf der anderen Seite des
/// Klicks liegt.
#[test]
fn teilen_rahmen_nach_nr() {
    let t = "⟨Kind⟩ und ⟨Vater⟩";
    let mut s = seite(&json!({"bild": "a.jpg", "zeilen": [
        {"n": 1, "y": 0.5, "x0": 0.1, "x1": 0.9, "text": t, "kurzschrift_rahmen": [
            {"nr": 0, "stelle": "⟨Kind⟩", "kasten": [0.45, 0.49, 0.55, 0.51], "quelle": "pruefer"},
            {"nr": 1, "stelle": "⟨Vater⟩", "kasten": [0.2, 0.49, 0.3, 0.51], "quelle": "auto"}
        ]}
    ]}));
    zeile_teilen(&mut s, 0, t.find(" ⟨Vater").unwrap(), Some(0.4));
    assert_eq!(text(&s, 1), "⟨Vater⟩");
    assert_eq!(
        z(&s, 0)["kurzschrift_rahmen"],
        json!([{"nr": 0, "stelle": "⟨Kind⟩", "kasten": [0.45, 0.49, 0.55, 0.51], "quelle": "pruefer"}])
    );
    assert_eq!(
        z(&s, 1)["kurzschrift_rahmen"],
        json!([{"nr": 0, "stelle": "⟨Vater⟩", "kasten": [0.2, 0.49, 0.3, 0.51], "quelle": "auto"}])
    );
}

/// Unstimmige Rahmen gehen nach x; danach ist keine `nr` doppelt und keine zeigt auf eine
/// fehlende Stelle. Ein Rahmen ohne freie Stelle bleibt, nur ohne `nr`.
#[test]
fn teilen_rahmen_unstimmig_nach_x() {
    let t = "⟨Kind⟩ und ⟨Vater⟩";
    let mut s = seite(&json!({"bild": "a.jpg", "zeilen": [
        {"n": 1, "y": 0.5, "x0": 0.1, "x1": 0.9, "text": t, "kurzschrift_rahmen": [
            {"nr": 5, "stelle": "⟨X⟩", "kasten": [0.65, 0.49, 0.75, 0.51]},
            {"nr": 5, "stelle": "⟨Vater⟩", "kasten": [0.75, 0.49, 0.85, 0.51]}
        ]}
    ]}));
    zeile_teilen(&mut s, 0, t.find(" ⟨Vater").unwrap(), Some(0.6));
    assert!(!z(&s, 0).contains_key("kurzschrift_rahmen"));
    assert_eq!(
        z(&s, 1)["kurzschrift_rahmen"],
        json!([
            {"stelle": "⟨X⟩", "kasten": [0.65, 0.49, 0.75, 0.51]},
            {"nr": 0, "stelle": "⟨Vater⟩", "kasten": [0.75, 0.49, 0.85, 0.51]}
        ])
    );
}

/// Zusammenführen: Hat nur eine Zeile `x0`/`x1`, gilt für die andere die Hälfte bzw.
/// ganze Breite – die Zeile wird nie schmaler als eine der beiden.
#[test]
fn zusammenfuehren_einseitige_lage() {
    let mut s = seite(&json!({"bild": "a.jpg", "zeilen": [
        {"n": 1, "y": 0.5, "x0": 0.4, "x1": 0.7, "text": "a"},
        {"n": 2, "y": 0.53, "text": "b"}
    ]}));
    zeilen_zusammenfuehren(&mut s, 0).unwrap();
    let m = z(&s, 0);
    assert!(!m.contains_key("x0") && !m.contains_key("x1"), "{m:?}");

    let mut s = seite(&json!({"bild": "a.jpg", "zeilen": [
        {"n": 1, "y": 0.5, "seite_teil": "rechts", "text": "a"},
        {"n": 2, "y": 0.53, "seite_teil": "rechts", "x0": 0.4, "x1": 0.8, "text": "b"}
    ]}));
    zeilen_zusammenfuehren(&mut s, 0).unwrap();
    let m = z(&s, 0);
    assert_eq!(m["x0"], json!(0.4), "{m:?}");
    assert!(!m.contains_key("x1"), "{m:?}");
}

/// Unveränderte Werte schreibt `lage_setzen` nicht neu (kein Runden).
#[test]
fn lage_setzen_laesst_unveraenderte_werte() {
    let mut s = seite(&json!({"bild": "a.jpg", "zeilen": [
        {"n": 1, "y": 0.390007, "x0": 0.123456, "x1": 0.6, "text": "a"}
    ]}));
    lage_setzen(
        &mut s,
        0,
        Lage {
            y: 0.390007,
            x0: Some(0.123456),
            x1: Some(0.97),
        },
    );
    assert_eq!(z(&s, 0)["y"], json!(0.390007));
    assert_eq!(z(&s, 0)["x0"], json!(0.123456));
    assert_eq!(z(&s, 0)["x1"], json!(0.97));
}

/// Schluss-Review A-I1: zwei gleiche `⟨?⟩`, unstimmige Liste (doppelte `nr`). Der Rahmen
/// des rechten Worts geht mit ihm nach rechts (nach Text und Lage), nicht nach links an
/// das andere Wort; ein Rahmen ohne Stelle seines Texts bekommt keine fremde `nr`.
#[test]
fn teilen_rahmen_unstimmig_nach_text_und_lage() {
    let t = "Anna ⟨?⟩ und Eva ⟨?⟩ Muster";
    let mut s = seite(&json!({"bild": "a.jpg", "zeilen": [
        {"n": 1, "y": 0.5, "x0": 0.1, "x1": 0.9, "text": t, "kurzschrift_rahmen": [
            {"nr": 0, "stelle": "⟨?⟩", "kasten": [0.62, 0.49, 0.68, 0.51], "quelle": "pruefer"},
            {"nr": 0, "stelle": "⟨Kd⟩", "kasten": [0.2, 0.49, 0.25, 0.51]}
        ]}
    ]}));
    // ohne x: die neue Zeile beginnt anteilig, der Rahmen liegt nahe der Schnittstelle
    zeile_teilen(&mut s, 0, t.find(" Eva").unwrap(), None);
    assert_eq!(text(&s, 1), "Eva ⟨?⟩ Muster");
    let rechts = &z(&s, 1)["kurzschrift_rahmen"];
    assert_eq!(rechts[0]["quelle"], json!("pruefer"), "{rechts}");
    assert_eq!(rechts[0]["nr"], json!(0));
    let links = z(&s, 0)
        .get("kurzschrift_rahmen")
        .cloned()
        .unwrap_or(json!([]));
    for r in links.as_array().unwrap() {
        assert!(
            r.get("nr").is_none() || r["stelle"] == json!("⟨?⟩"),
            "{links}"
        );
        assert_ne!(r["quelle"], json!("pruefer"), "{links}");
    }
}

/// Schluss-Review A-M11 (25a): ein unbekanntes Feld beider Zeilen mit verschiedenem Wert
/// geht beim Zusammenführen nie verloren – es wird nicht zusammengeführt.
#[test]
fn zusammenfuehren_behaelt_unbekannte_felder() {
    let mut s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.1, "text": "a", "eigen": 1},
        {"n": 2, "y": 0.2, "text": "b", "eigen": 2}
    ]}));
    let vorher = s.clone();
    assert_eq!(
        zeilen_zusammenfuehren(&mut s, 0),
        Err(ZeilenFehler::Unvereinbar("eigen".into()))
    );
    assert_eq!(s, vorher);
    let mut s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.1, "text": "a", "eigen": 1},
        {"n": 2, "y": 0.2, "text": "b", "eigen": 1, "nur_b": true}
    ]}));
    assert_eq!(zeilen_zusammenfuehren(&mut s, 0), Ok(()));
    assert_eq!(z(&s, 0)["eigen"], json!(1));
    assert_eq!(z(&s, 0)["nur_b"], json!(true));
}
