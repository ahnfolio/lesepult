//! Task 25f: Schreibmarke über Zeilen und Felder (Spiegelseite, ohne iced).
//!
//! Die Seiten hier sind **erfunden** (Namen wie in `FORMAT.md`).

use lesepult_kern::felder::feld_der_zeile;
use lesepult_kern::schreibmarke::{
    self as sm, Auswahl, Bearbeitung, Marke, auswahl_text, enter, entf_am_ende, naechste,
    ruecktaste_am_anfang, vorige, zeilen_laenge, zeilenende,
};
use lesepult_kern::seite::Seite;
use lesepult_kern::zeilen_bearbeiten::zeilenhoehe;
use serde_json::{Map, Value, json};

const A: &str = "f-aaaaaaaa";
const B: &str = "f-bbbbbbbb";

fn seite(v: &Value) -> Seite {
    Seite::aus_bytes(v.to_string().as_bytes()).unwrap()
}

fn z(s: &Seite, i: usize) -> Map<String, Value> {
    s.zeile(i).unwrap().clone()
}

fn texte(s: &Seite) -> Vec<String> {
    (0..s.zeilen_anzahl())
        .map(|i| z(s, i)["text"].as_str().unwrap_or("").to_string())
        .collect()
}

fn ns(s: &Seite) -> Vec<i64> {
    (0..s.zeilen_anzahl())
        .map(|i| z(s, i)["n"].as_i64().unwrap())
        .collect()
}

/// Nur die Marke (die Wortpaare prüfen eigene Tests).
fn einfuegen(s: &mut Seite, m: Marke, text: &str) -> Option<Marke> {
    sm::einfuegen(s, m, text).map(|b| b.marke)
}

fn auswahl_loeschen(s: &mut Seite, a: &Auswahl) -> Option<Marke> {
    sm::auswahl_loeschen(s, a).map(|b| b.marke)
}

fn wp(zeile: usize, alt: &str, neu: &str) -> (usize, String, String) {
    (zeile, alt.to_string(), neu.to_string())
}

fn mk(zeile: usize, pos: usize) -> Marke {
    Marke { zeile, pos }
}

fn ausw(a: Marke, m: Marke) -> Auswahl {
    Auswahl { anker: a, marke: m }
}

fn nah(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn felder() -> Value {
    json!([
        {"id": A, "kasten": [0.1, 0.1, 0.5, 0.5]},
        {"id": B, "kasten": [0.5, 0.1, 0.9, 0.5]}
    ])
}

/// Zwei Felder nebeneinander: links zwei Zeilen, rechts eine.
fn zwei_felder() -> Value {
    json!({
        "bild": "DSC00001.JPG",
        "felder": felder(),
        "zeilen": [
            {"id": "z-00000001", "n": 1, "y": 0.2, "x0": 0.1, "x1": 0.5, "feld": A, "text": "Johann Bauer"},
            {"id": "z-00000002", "n": 2, "y": 0.23, "x0": 0.1, "x1": 0.5, "feld": A, "text": "Anna"},
            {"id": "z-00000003", "n": 3, "y": 0.2, "x0": 0.5, "x1": 0.9, "feld": B, "text": "12"}
        ],
        "eintraege": [{"nr": 1, "art": "Taufe", "zeilen": [2, 3]}]
    })
}

#[test]
fn naechste_ueber_feldgrenze() {
    let s = seite(&zwei_felder());
    assert_eq!(naechste(&s, mk(0, 3)), mk(0, 4));
    // Zeilenende → nächste Zeile im selben Feld
    assert_eq!(naechste(&s, mk(0, 12)), mk(1, 0));
    // Ende des Feldes A → erste Zeile von Feld B
    assert_eq!(naechste(&s, mk(1, 4)), mk(2, 0));
    assert_eq!(vorige(&s, mk(2, 0)), mk(1, 4));
    assert_eq!(vorige(&s, mk(1, 0)), mk(0, 12));
    // Ränder der Seite
    assert_eq!(naechste(&s, mk(2, 2)), mk(2, 2));
    assert_eq!(vorige(&s, mk(0, 0)), mk(0, 0));
    // zu große Stelle wird geklemmt
    assert_eq!(naechste(&s, mk(1, 99)), mk(2, 0));

    // Modellzeichen: `[?Mus]ter` hat 6 Zeichen, `_x_` eins
    let s = seite(&json!({"zeilen": [
        {"n": 1, "text": "[?Mus]ter"},
        {"n": 2, "text": "_x_"}
    ]}));
    assert_eq!(zeilen_laenge(&s, 0), 6);
    assert_eq!(zeilen_laenge(&s, 1), 1);
    assert_eq!(naechste(&s, mk(0, 5)), mk(0, 6));
    assert_eq!(naechste(&s, mk(0, 6)), mk(1, 0));
    assert_eq!(naechste(&s, mk(1, 0)), mk(1, 1));

    // Quelltext-Zeile (nicht darstellbar): rohe Zeichen
    let s = seite(&json!({"zeilen": [{"n": 1, "text": "[?a [-b]"}, {"n": 2, "text": "c"}]}));
    assert_eq!(zeilen_laenge(&s, 0), 8);
    assert_eq!(naechste(&s, mk(0, 8)), mk(1, 0));
    assert_eq!(vorige(&s, mk(1, 0)), mk(0, 8));
}

/// Kopfzeile, drei erkannte leere Zeilen im Feld A, eine Zeile im Feld B.
fn leere_zeilen() -> Value {
    json!({
        "felder": felder(),
        "zeilen": [
            {"n": 1, "y": 0.2, "x0": 0.1, "x1": 0.5, "feld": A, "text": "Kopf"},
            {"n": 2, "y": 0.23, "x0": 0.1, "x1": 0.5, "feld": A, "text": ""},
            {"n": 3, "y": 0.26, "x0": 0.1, "x1": 0.5, "feld": A, "text": ""},
            {"n": 4, "y": 0.29, "x0": 0.1, "x1": 0.5, "feld": A, "text": ""},
            {"n": 5, "y": 0.2, "x0": 0.5, "x1": 0.9, "feld": B, "text": "x"}
        ]
    })
}

#[test]
fn enter_fuellt_erkannte_leere_zeilen() {
    let mut s = seite(&leere_zeilen());
    let vorher = s.zu_bytes();
    let m = enter(&mut s, mk(0, 4));
    assert_eq!(m, mk(1, 0));
    let m = enter(&mut s, m);
    assert_eq!(m, mk(2, 0));
    let m = enter(&mut s, m);
    assert_eq!(m, mk(3, 0));
    // bis hierher keine neue Zeile, die Seite unverändert
    assert_eq!(s.zu_bytes(), vorher);
    // zeilenende wirkt wie Enter am Zeilenende, auch von der Mitte der Zeile aus
    let mut s = seite(&leere_zeilen());
    assert_eq!(zeilenende(&mut s, mk(0, 1)), mk(1, 0));
    assert_eq!(s.zu_bytes(), vorher);
    assert_eq!(texte(&s)[0], "Kopf");
}

#[test]
fn enter_am_feldende_neue_zeile_im_feld() {
    let mut s = seite(&zwei_felder());
    let h = zeilenhoehe(&s);
    // Ende von „Anna“, der letzten Zeile von Feld A; Feld B folgt
    let m = enter(&mut s, mk(1, 4));
    assert_eq!(m, mk(2, 0));
    assert_eq!(texte(&s), ["Johann Bauer", "Anna", "", "12"]);
    assert_eq!(ns(&s), [1, 2, 3, 4]);
    let neu = z(&s, 2);
    assert_eq!(neu["feld"], json!(A));
    assert!(nah(neu["y"].as_f64().unwrap(), 0.23 + h));
    assert_eq!(neu["x0"], json!(0.1));
    assert_eq!(neu["x1"], json!(0.5));
    assert!(!neu.contains_key("id"));
    assert_eq!(feld_der_zeile(&s, 2), 0);
    assert_eq!(feld_der_zeile(&s, 3), 1);
    // Verweise ziehen mit
    assert_eq!(s.eintraege()[0].zeilen, [2, 4]);

    // nächste Zeile im Feld nicht leer → neue Zeile darunter
    let mut s = seite(&zwei_felder());
    assert_eq!(enter(&mut s, mk(0, 12)), mk(1, 0));
    assert_eq!(texte(&s), ["Johann Bauer", "", "Anna", "12"]);
    assert_eq!(z(&s, 1)["feld"], json!(A));
}

#[test]
fn enter_mitten_teilt() {
    let mut s = seite(&zwei_felder());
    assert_eq!(enter(&mut s, mk(0, 6)), mk(1, 0));
    assert_eq!(texte(&s), ["Johann", "Bauer", "Anna", "12"]);
    assert_eq!(z(&s, 1)["feld"], json!(A));
    assert_eq!(z(&s, 0)["id"], json!("z-00000001"));

    // Stellen in Modellzeichen, nicht in Bytes der Auszeichnung
    let mut s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.2, "x0": 0.1, "x1": 0.9, "text": "_Anna_ [?Mus]ter"}
    ]}));
    assert_eq!(enter(&mut s, mk(0, 4)), mk(1, 0));
    assert_eq!(texte(&s), ["_Anna_", "[?Mus]ter"]);

    // am Anfang einer Zeile mit Text: leere Zeile davor, die Marke bleibt beim Text
    let mut s = seite(&zwei_felder());
    assert_eq!(enter(&mut s, mk(1, 0)), mk(2, 0));
    assert_eq!(texte(&s), ["Johann Bauer", "", "Anna", "12"]);
    assert_eq!(z(&s, 1)["feld"], json!(A));
}

#[test]
fn leere_seite_erste_zeile() {
    let mut s = seite(&json!({
        "felder": [{"id": A, "kasten": [0.2, 0.1, 0.6, 0.5]}],
        "zeilen": []
    }));
    assert_eq!(enter(&mut s, mk(0, 0)), mk(0, 0));
    assert_eq!(s.zeilen_anzahl(), 1);
    let neu = z(&s, 0);
    assert_eq!(neu["n"], json!(1));
    assert_eq!(neu["text"], json!(""));
    assert_eq!(neu["feld"], json!(A));
    assert_eq!(neu["x0"], json!(0.2));
    assert_eq!(neu["x1"], json!(0.6));
    let y = neu["y"].as_f64().unwrap();
    assert!(y > 0.1 && y < 0.5, "y {y} im Feld");

    // ganz ohne Felder
    let mut s = seite(&json!({"zeilen": []}));
    assert_eq!(enter(&mut s, mk(3, 7)), mk(0, 0));
    assert_eq!(texte(&s), [""]);

    // Einfügen auf einer leeren Seite legt die Zeile ebenso an
    let mut s =
        seite(&json!({"felder": [{"id": A, "kasten": [0.2, 0.1, 0.6, 0.5]}], "zeilen": []}));
    assert_eq!(einfuegen(&mut s, mk(0, 0), "Anna"), Some(mk(0, 4)));
    assert_eq!(texte(&s), ["Anna"]);
    assert_eq!(z(&s, 0)["feld"], json!(A));
}

#[test]
fn ruecktaste_fuehrt_zusammen() {
    // beide mit Text: wie 25a, mit `\t`; die Marke steht vor dem Text der zweiten Zeile
    let mut s = seite(&zwei_felder());
    assert_eq!(ruecktaste_am_anfang(&mut s, mk(1, 0)), Some(mk(0, 13)));
    assert_eq!(texte(&s), ["Johann Bauer\tAnna", "12"]);
    assert_eq!(s.eintraege()[0].zeilen, [1, 2]);

    // nicht am Anfang, über die Feldgrenze, erste Zeile: nichts
    let mut s = seite(&zwei_felder());
    let vorher = s.zu_bytes();
    assert_eq!(ruecktaste_am_anfang(&mut s, mk(1, 2)), None);
    assert_eq!(ruecktaste_am_anfang(&mut s, mk(2, 0)), None);
    assert_eq!(ruecktaste_am_anfang(&mut s, mk(0, 0)), None);
    assert_eq!(entf_am_ende(&mut s, mk(1, 4)), None);
    assert_eq!(entf_am_ende(&mut s, mk(2, 2)), None);
    assert_eq!(entf_am_ende(&mut s, mk(0, 3)), None);
    assert_eq!(s.zu_bytes(), vorher);

    // die zweite leer: ohne `\t`, Lage der ersten
    let leer_hinten = json!({"zeilen": [
        {"id": "z-00000001", "n": 1, "y": 0.2, "x0": 0.1, "x1": 0.5, "text": "Johann"},
        {"n": 2, "y": 0.23, "x0": 0.15, "x1": 0.45, "grundlinie": [[0.15, 0.24], [0.45, 0.24]], "text": ""}
    ]});
    let mut s = seite(&leer_hinten);
    assert_eq!(ruecktaste_am_anfang(&mut s, mk(1, 0)), Some(mk(0, 6)));
    assert_eq!(s.zeilen_anzahl(), 1);
    let e = z(&s, 0);
    assert_eq!(e["text"], json!("Johann"));
    assert_eq!(e["y"], json!(0.2));
    assert_eq!(e["x0"], json!(0.1));
    assert_eq!(e["x1"], json!(0.5));
    assert!(!e.contains_key("grundlinie"));
    assert_eq!(e["id"], json!("z-00000001"));
    // Entf am Ende der ersten: dasselbe, die Marke bleibt
    let mut s = seite(&leer_hinten);
    assert_eq!(entf_am_ende(&mut s, mk(0, 6)), Some(mk(0, 6)));
    assert_eq!(texte(&s), ["Johann"]);

    // die erste leer: Text und Lage der zweiten, ihre unsicheren Stellen ziehen mit
    let mut s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.2, "x0": 0.1, "x1": 0.5, "text": ""},
        {"id": "z-00000002", "n": 2, "y": 0.23, "x0": 0.15, "x1": 0.45, "text": "[?Mus]ter",
         "unsicher": [{"stelle": "[?Mus]", "kasten": [0.15, 0.22, 0.2, 0.24]}]}
    ]}));
    assert_eq!(ruecktaste_am_anfang(&mut s, mk(1, 0)), Some(mk(0, 0)));
    let e = z(&s, 0);
    assert_eq!(e["text"], json!("[?Mus]ter"));
    assert_eq!(e["y"], json!(0.23));
    assert_eq!(e["x0"], json!(0.15));
    assert_eq!(e["x1"], json!(0.45));
    assert_eq!(e["id"], json!("z-00000002"));
    assert_eq!(e["unsicher"][0]["kasten"], json!([0.15, 0.22, 0.2, 0.24]));
}

/// Drei Zeilen in Feld A, eine in Feld B.
fn drei_zeilen() -> Value {
    json!({
        "felder": felder(),
        "zeilen": [
            {"id": "z-00000001", "n": 1, "y": 0.2, "x0": 0.1, "x1": 0.5, "feld": A, "text": "Johann Bauer"},
            {"id": "z-00000002", "n": 2, "y": 0.23, "x0": 0.1, "x1": 0.5, "feld": A, "text": "Anna Maria"},
            {"id": "z-00000003", "n": 3, "y": 0.26, "x0": 0.1, "x1": 0.5, "feld": A, "text": "[?Mus]ter",
             "unsicher": [{"stelle": "[?Mus]", "kasten": [0.1, 0.25, 0.15, 0.27]}]},
            {"id": "z-00000004", "n": 4, "y": 0.2, "x0": 0.5, "x1": 0.9, "feld": B, "text": "12"}
        ],
        "eintraege": [{"nr": 1, "art": "Taufe", "zeilen": [3, 4]}]
    })
}

#[test]
fn auswahl_ueber_zwei_zeilen_loeschen() {
    // „Johann |Bauer / Anna |Maria“ → „Johann Maria“; Anker hinter der Marke geht auch
    let mut s = seite(&drei_zeilen());
    let a = ausw(mk(1, 5), mk(0, 7));
    assert_eq!(auswahl_loeschen(&mut s, &a), Some(mk(0, 7)));
    assert_eq!(texte(&s), ["Johann Maria", "[?Mus]ter", "12"]);
    assert_eq!(ns(&s), [1, 2, 3]);
    let e = z(&s, 0);
    assert_eq!(e["y"], json!(0.2));
    assert_eq!(e["id"], json!("z-00000001"));
    assert_eq!(e["feld"], json!(A));
    assert_eq!(s.eintraege()[0].zeilen, [2, 3]);

    // über drei Zeilen: die mittlere fällt ganz, die unsichere Stelle zieht mit
    let mut s = seite(&drei_zeilen());
    let a = ausw(mk(0, 6), mk(2, 0));
    assert_eq!(auswahl_loeschen(&mut s, &a), Some(mk(0, 6)));
    assert_eq!(texte(&s), ["Johann[?Mus]ter", "12"]);
    let e = z(&s, 0);
    assert_eq!(e["unsicher"].as_array().unwrap().len(), 1);
    assert_eq!(e["unsicher"][0]["kasten"], json!([0.1, 0.25, 0.15, 0.27]));
    assert_eq!(e["unsicher"][0]["stelle"], json!("[?Mus]"));

    // Anfang einer Zeile bis Anfang der nächsten: die erste fällt, Lage der zweiten
    let mut s = seite(&drei_zeilen());
    let a = ausw(mk(1, 0), mk(2, 0));
    assert_eq!(auswahl_loeschen(&mut s, &a), Some(mk(1, 0)));
    assert_eq!(texte(&s), ["Johann Bauer", "[?Mus]ter", "12"]);
    assert_eq!(z(&s, 1)["y"], json!(0.26));

    // in einer Zeile, mit Auszeichnung
    let mut s = seite(&drei_zeilen());
    let a = ausw(mk(2, 1), mk(2, 3));
    assert_eq!(auswahl_loeschen(&mut s, &a), Some(mk(2, 1)));
    assert_eq!(texte(&s)[2], "[?M]ter");
    assert_eq!(
        z(&s, 2)["unsicher"][0]["kasten"],
        json!([0.1, 0.25, 0.15, 0.27])
    );

    // leere Auswahl: nichts zu tun
    let mut s = seite(&drei_zeilen());
    let vorher = s.zu_bytes();
    assert_eq!(
        auswahl_loeschen(&mut s, &ausw(mk(1, 2), mk(1, 2))),
        Some(mk(1, 2))
    );
    assert_eq!(s.zu_bytes(), vorher);

    // über die Feldgrenze: gekürzt, aber nicht zusammengeführt (kein Text ins andere Feld)
    let mut s = seite(&drei_zeilen());
    let a = ausw(mk(2, 3), mk(3, 1));
    assert_eq!(auswahl_loeschen(&mut s, &a), Some(mk(2, 3)));
    assert_eq!(texte(&s), ["Johann Bauer", "Anna Maria", "[?Mus]", "2"]);
    assert_eq!(z(&s, 3)["feld"], json!(B));
}

#[test]
fn auswahl_text_mit_auszeichnung() {
    let s = seite(&json!({"zeilen": [
        {"n": 1, "text": "Johann _Bauer_"},
        {"n": 2, "text": "[?Anna] Muster"},
        {"n": 3, "text": "a\tb"}
    ]}));
    assert_eq!(
        auswahl_text(&s, &ausw(mk(0, 7), mk(1, 4))),
        "_Bauer_\n[?Anna]"
    );
    // rückwärts markiert: dasselbe
    assert_eq!(
        auswahl_text(&s, &ausw(mk(1, 4), mk(0, 7))),
        "_Bauer_\n[?Anna]"
    );
    // halb unterstrichen bleibt unterstrichen
    assert_eq!(auswahl_text(&s, &ausw(mk(0, 8), mk(0, 10))), "_au_");
    // über drei Zeilen, mit Spalte
    assert_eq!(
        auswahl_text(&s, &ausw(mk(0, 11), mk(2, 1))),
        "_r_\n[?Anna] Muster\na"
    );
    assert_eq!(auswahl_text(&s, &ausw(mk(2, 0), mk(2, 3))), "a\tb");
    assert_eq!(auswahl_text(&s, &ausw(mk(1, 2), mk(1, 2))), "");
}

#[test]
fn einfuegen_mehrzeilig() {
    let mut s = seite(&json!({
        "felder": felder(),
        "zeilen": [
            {"n": 1, "y": 0.2, "x0": 0.1, "x1": 0.5, "feld": A, "text": "Johann Bauer"},
            {"n": 2, "y": 0.23, "x0": 0.1, "x1": 0.5, "feld": A, "text": ""},
            {"n": 3, "y": 0.2, "x0": 0.5, "x1": 0.9, "feld": B, "text": "12"}
        ]
    }));
    let m = einfuegen(&mut s, mk(0, 12), " und\n[?Anna] _Muster_\r\nx\ty");
    assert_eq!(m, Some(mk(2, 3)));
    assert_eq!(
        texte(&s),
        ["Johann Bauer und", "[?Anna] _Muster_", "x\ty", "12"]
    );
    assert_eq!(z(&s, 2)["feld"], json!(A));
    // die eingefügte Stelle bekommt ihren Eintrag
    let u = z(&s, 1)["unsicher"].as_array().unwrap().clone();
    assert_eq!(u.len(), 1);
    assert_eq!(u[0]["stelle"], json!("[?Anna]"));

    // mitten in der Zeile: teilt dort
    let mut s =
        seite(&json!({"zeilen": [{"n": 1, "y": 0.2, "x0": 0.1, "x1": 0.9, "text": "ab cd"}]}));
    assert_eq!(einfuegen(&mut s, mk(0, 3), "X\nY"), Some(mk(1, 1)));
    assert_eq!(texte(&s), ["ab X", "Ycd"]);

    // Text ohne Umbruch erbt wie Tippen das Format links davon
    let mut s = seite(&json!({"zeilen": [{"n": 1, "text": "[?Mus] x"}]}));
    assert_eq!(einfuegen(&mut s, mk(0, 3), "ter"), Some(mk(0, 6)));
    assert_eq!(texte(&s), ["[?Muster] x"]);

    // eine eingefügte Stelle vor einer alten: der alte Eintrag behält seine Felder
    let mut s = seite(&json!({"zeilen": [{"n": 1, "text": "[?Mus]ter",
        "unsicher": [{"stelle": "[?Mus]", "kasten": [0.1, 0.2, 0.15, 0.22], "pruefer": true}]}]}));
    assert_eq!(einfuegen(&mut s, mk(0, 0), "[?Anna] "), Some(mk(0, 5)));
    let e = z(&s, 0);
    assert_eq!(e["text"], json!("[?Anna] [?Mus]ter"));
    assert_eq!(e["unsicher"][0]["stelle"], json!("[?Anna]"));
    assert!(e["unsicher"][0].get("kasten").is_none());
    assert_eq!(e["unsicher"][1]["kasten"], json!([0.1, 0.2, 0.15, 0.22]));
    assert_eq!(e["unsicher"][1]["pruefer"], json!(true));

    // Kopieren und wieder einfügen gibt dieselbe Auszeichnung
    let mut s = seite(
        &json!({"zeilen": [{"n": 1, "text": "Johann _Bauer_ [-alt-]"}, {"n": 2, "text": ""}]}),
    );
    let t = auswahl_text(&s, &ausw(mk(0, 0), mk(0, 16)));
    assert_eq!(einfuegen(&mut s, mk(1, 0), &t), Some(mk(1, 16)));
    assert_eq!(texte(&s)[1], "Johann _Bauer_ [-alt-]");
}

#[test]
fn kurzschrift_ganz_oder_gar_nicht() {
    let roh = json!({"zeilen": [
        {"n": 1, "text": "Anna [?⟨?⟩] Muster",
         "unsicher": [{"stelle": "[?⟨?⟩]", "kasten": [0.3, 0.2, 0.35, 0.22]}]}
    ]});
    let mut s = seite(&roh);
    assert_eq!(zeilen_laenge(&s, 0), 13);
    // ein Schritt über das ganze Wortbild
    assert_eq!(naechste(&s, mk(0, 5)), mk(0, 6));
    assert_eq!(vorige(&s, mk(0, 6)), mk(0, 5));
    // markiert nur ganz
    assert_eq!(auswahl_text(&s, &ausw(mk(0, 5), mk(0, 6))), "[?⟨?⟩]");
    // Einfügen eines `∿` als Text geht nicht (nie eine Lesung, nie halbe Auszeichnung)
    let vorher = s.zu_bytes();
    assert_eq!(einfuegen(&mut s, mk(0, 0), "∿"), None);
    assert_eq!(einfuegen(&mut s, mk(0, 0), "⟨?"), None);
    assert_eq!(s.zu_bytes(), vorher);
    // ganz gelöscht: die Stelle und ihr Eintrag fallen
    assert_eq!(
        auswahl_loeschen(&mut s, &ausw(mk(0, 5), mk(0, 6))),
        Some(mk(0, 5))
    );
    let e = z(&s, 0);
    assert_eq!(e["text"], json!("Anna  Muster"));
    assert!(!e.contains_key("unsicher"));
}

#[test]
fn ablehnung_aendert_nichts() {
    // das Modell lehnt ab: `_a_ __b__` ohne Leerzeichen wäre nicht mehr lesbar
    let mut s = seite(&json!({"zeilen": [{"n": 1, "text": "_a_ __b__"}]}));
    let vorher = s.zu_bytes();
    assert_eq!(auswahl_loeschen(&mut s, &ausw(mk(0, 1), mk(0, 2))), None);
    assert_eq!(s.zu_bytes(), vorher);

    // über zwei Zeilen: Kürzen ginge, Zusammenführen nicht (`_a__b_`) → gar nichts
    let mut s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.2, "text": "_a_ x"},
        {"n": 2, "y": 0.23, "text": "y _b_"}
    ]}));
    let vorher = s.zu_bytes();
    assert_eq!(auswahl_loeschen(&mut s, &ausw(mk(0, 1), mk(1, 2))), None);
    assert_eq!(s.zu_bytes(), vorher);

    // Zeile im Quelltext: Bearbeiten im Text geht nicht
    let mut s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.2, "text": "ok"},
        {"n": 2, "y": 0.23, "text": "[?a [-b]"},
        {"n": 3, "y": 0.26, "text": "ok"}
    ]}));
    let vorher = s.zu_bytes();
    assert_eq!(einfuegen(&mut s, mk(1, 2), "x"), None);
    assert_eq!(auswahl_loeschen(&mut s, &ausw(mk(1, 0), mk(1, 2))), None);
    assert_eq!(auswahl_loeschen(&mut s, &ausw(mk(0, 1), mk(2, 1))), None);
    // mehrzeiliges Einfügen, das erst in der Quelltext-Zeile scheitert: auch nichts
    // (der Umbruch vorn hätte schon eine Zeile angelegt)
    assert_eq!(einfuegen(&mut s, mk(1, 0), "\nx"), None);
    assert_eq!(s.zu_bytes(), vorher);

    // lose Klammer im eingefügten Text: weder Auszeichnung noch erlaubter Text
    let mut s = seite(&json!({"zeilen": [{"n": 1, "text": "Anna"}]}));
    let vorher = s.zu_bytes();
    assert_eq!(einfuegen(&mut s, mk(0, 4), " [x"), None);
    assert_eq!(s.zu_bytes(), vorher);

    // verschiedene Buchseiten: kein Zusammenführen
    let mut s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.2, "seite_teil": "links", "text": "a"},
        {"n": 2, "y": 0.2, "seite_teil": "rechts", "text": "b"}
    ]}));
    let vorher = s.zu_bytes();
    assert_eq!(entf_am_ende(&mut s, mk(0, 1)), None);
    assert_eq!(s.zu_bytes(), vorher);
}

// ---------- Fix-Runde 1 (R69): Teilen in Formaten und Stellen ----------

#[test]
fn enter_in_format_teilt_durch_das_modell() {
    let mut s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.2, "x0": 0.1, "x1": 0.9, "text": "_abcd_ e"}
    ]}));
    assert_eq!(enter(&mut s, mk(0, 2)), mk(1, 0));
    assert_eq!(texte(&s), ["_ab_", "_cd_ e"]);
    // Lage wie `zeile_teilen`: die neue Zeile beginnt rechts der ersten
    let (x1, x0) = (
        z(&s, 0)["x1"].as_f64().unwrap(),
        z(&s, 1)["x0"].as_f64().unwrap(),
    );
    assert!(x1 < x0 && x0 < 0.9, "{x1} {x0}");
    // hochgestellt mitten im Wort und Leerzeichen an der Schnittstelle (wie 25a weg)
    let mut s = seite(
        &json!({"zeilen": [{"n": 1, "y": 0.2, "x0": 0.1, "x1": 0.9, "text": "x [^ab cd^] y"}]}),
    );
    assert_eq!(enter(&mut s, mk(0, 5)), mk(1, 0));
    assert_eq!(texte(&s), ["x [^ab^]", "[^cd^] y"]);
    // Stelle im Format links der Teilung: ihr Eintrag bleibt links
    let mut s = seite(&json!({"zeilen": [{"n": 1, "y": 0.2, "x0": 0.1, "x1": 0.9,
        "text": "_x [?a] yz_", "unsicher": [{"stelle": "[?a]", "kasten": [0.2, 0.19, 0.3, 0.21]}]}]}));
    assert_eq!(enter(&mut s, mk(0, 5)), mk(1, 0));
    assert_eq!(texte(&s), ["_x [?a] y_", "_z_"]);
    assert_eq!(
        z(&s, 0)["unsicher"][0]["kasten"],
        json!([0.2, 0.19, 0.3, 0.21])
    );
    assert!(!z(&s, 1).contains_key("unsicher"));
}

#[test]
fn enter_in_stelle_teilt_davor_und_marke_bleibt_im_text() {
    let mut s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.2, "x0": 0.1, "x1": 0.9, "text": "a [?Muster] e",
         "unsicher": [{"stelle": "[?Muster]", "kasten": [0.3, 0.19, 0.5, 0.21]}]}
    ]}));
    // „a Mus|ter e“: geteilt vor der Stelle, die Marke steht wieder hinter „Mus“
    assert_eq!(enter(&mut s, mk(0, 5)), mk(1, 3));
    assert_eq!(texte(&s), ["a", "[?Muster] e"]);
    assert!(!z(&s, 0).contains_key("unsicher"));
    assert_eq!(
        z(&s, 1)["unsicher"][0]["kasten"],
        json!([0.3, 0.19, 0.5, 0.21])
    );
    // Stelle ganz am Anfang: leere Zeile davor, die Marke bleibt an derselben Textstelle
    let mut s = seite(&json!({"zeilen": [{"n": 1, "y": 0.2, "text": "[?Muster] e"}]}));
    assert_eq!(enter(&mut s, mk(0, 3)), mk(1, 3));
    assert_eq!(texte(&s), ["", "[?Muster] e"]);
}

#[test]
fn einfuegen_mit_umbruch_in_format_und_stelle() {
    let mut s =
        seite(&json!({"zeilen": [{"n": 1, "y": 0.2, "x0": 0.1, "x1": 0.9, "text": "_abcd_ e"}]}));
    assert_eq!(einfuegen(&mut s, mk(0, 2), "X\nY"), Some(mk(1, 1)));
    assert_eq!(texte(&s), ["_abX_", "Y_cd_ e"]);

    let mut s = seite(
        &json!({"zeilen": [{"n": 1, "y": 0.2, "x0": 0.1, "x1": 0.9, "text": "a [?Muster] e"}]}),
    );
    assert_eq!(einfuegen(&mut s, mk(0, 5), "X\nY"), Some(mk(1, 5)));
    assert_eq!(texte(&s), ["a", "[?MusXYter] e"]);

    let mut s = seite(&json!({"zeilen": [{"n": 1, "y": 0.2, "text": "[?Muster] e"}]}));
    assert_eq!(einfuegen(&mut s, mk(0, 3), "X\nY"), Some(mk(1, 5)));
    assert_eq!(texte(&s), ["", "[?MusXYter] e"]);
}

// ---------- Fix-Runde 1: Wortpaare für die Zusätze ----------

#[test]
fn einfuegen_meldet_wortpaare() {
    let mut s = seite(&json!({"zeilen": [{"n": 1, "text": "Anna Must"}, {"n": 2, "text": "x"}]}));
    let b = sm::einfuegen(&mut s, mk(0, 9), "er").unwrap();
    assert_eq!(
        b,
        Bearbeitung {
            marke: mk(0, 11),
            woerter: vec![wp(0, "Must", "Muster")]
        }
    );
    // mehrzeilig: je geänderter Zeile ein Paar, in Reihenfolge, Zeile wie nach dem Einfügen
    let mut s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.2, "text": "Joh"},
        {"n": 2, "y": 0.23, "text": "Bau"}
    ]}));
    let b = sm::einfuegen(&mut s, mk(0, 3), "ann\n").unwrap();
    assert_eq!(texte(&s), ["Johann", "", "Bau"]);
    assert_eq!(b.woerter, vec![wp(0, "Joh", "Johann")]);
    let b = sm::einfuegen(&mut s, mk(2, 3), "er").unwrap();
    assert_eq!(b.woerter, vec![wp(2, "Bau", "Bauer")]);
    // Umbruch in einer Stelle am Zeilenanfang: die Zeile rückt nach unten, das schon
    // gemeldete Paar zieht mit
    let mut s = seite(&json!({"zeilen": [{"n": 1, "y": 0.2, "text": "[?Muster] e"}]}));
    let b = sm::einfuegen(&mut s, mk(0, 3), "X\nY").unwrap();
    assert_eq!(texte(&s), ["", "[?MusXYter] e"]);
    assert_eq!(
        b.woerter,
        vec![wp(1, "Muster", "MusXter"), wp(1, "MusXter", "MusXYter")]
    );
}

#[test]
fn auswahl_loeschen_meldet_wortpaare() {
    let mut s = seite(&json!({"zeilen": [{"n": 1, "text": "Muster Anna"}]}));
    let b = sm::auswahl_loeschen(&mut s, &ausw(mk(0, 4), mk(0, 6))).unwrap();
    assert_eq!(
        b,
        Bearbeitung {
            marke: mk(0, 4),
            woerter: vec![wp(0, "Muster", "Must")]
        }
    );
    // über zwei Zeilen: beide gekürzten Zeilen melden, Zeile wie danach (verbunden: 0)
    let mut s = seite(&drei_zeilen());
    let b = sm::auswahl_loeschen(&mut s, &ausw(mk(0, 9), mk(1, 3))).unwrap();
    assert_eq!(texte(&s), ["Johann Baa Maria", "[?Mus]ter", "12"]);
    assert_eq!(b.woerter, vec![wp(0, "Bauer", "Ba"), wp(0, "Anna", "a")]);
    // über die Feldgrenze (nicht verbunden): die Endzeile behält ihren Platz
    let mut s = seite(&drei_zeilen());
    let b = sm::auswahl_loeschen(&mut s, &ausw(mk(1, 9), mk(3, 1))).unwrap();
    assert_eq!(texte(&s), ["Johann Bauer", "Anna Mari", "2"]);
    assert_eq!(b.woerter, vec![wp(1, "Maria", "Mari"), wp(2, "12", "2")]);
}

/// R94: die Zwischenablage bekommt nie den Text einer Kurzschrift-Stelle, auch nicht bei
/// einem `null`-Eintrag davor, einem offenen `⟨` oder in einer Quelltext-Zeile.
#[test]
fn auswahl_text_verdeckt_kurzschrift() {
    let s = seite(&json!({"zeilen": [
        {"n": 1, "text": "Johann [?Bauer] [?Musterfrau] da",
         "unsicher": [null, {"stelle": "[?Musterfrau]", "kurzschrift": true}]},
        {"n": 2, "text": "7. ⟨ Pate [?Geheim] ⟨?⟩",
         "unsicher": [{"stelle": "[?Geheim]", "kurzschrift": true}]},
        {"n": 3, "text": "[-a [?Geheim] b",
         "unsicher": [{"stelle": "[?Geheim]", "kurzschrift": true}]}
    ]}));
    for i in 0..3 {
        let n = zeilen_laenge(&s, i);
        let t = auswahl_text(&s, &ausw(mk(i, 0), mk(i, n)));
        assert!(
            !t.contains("Musterfrau") && !t.contains("Geheim"),
            "{i}: {t}"
        );
        assert!(t.contains("⟨?⟩"), "{i}: {t}");
    }
    // Über zwei Zeilen und nur ein Teil der Stelle.
    let t = auswahl_text(&s, &ausw(mk(0, 3), mk(1, 4)));
    assert!(!t.contains("Musterfrau") && t.contains("[?Bauer]"), "{t}");
    let t = auswahl_text(&s, &ausw(mk(0, 18), mk(0, 22)));
    assert!(!t.contains("ster"), "{t}");
}
