//! Tests zu Suche, gleichen Stellen und Ersetzen über Seiten.
//! Seiten sind erfunden; Dateitests laufen auf Kopien unter `tempfile`.

use lesepult_kern::format::stand_datei;
use lesepult_kern::ort::{Projekt, projekt_aus_ordner};
use lesepult_kern::sammeln::{
    SeiteAendernFehler, ersetzen_in_zeilen, seite_aendern, suche, suche_ohne_kurzschrift, vorkommen,
};
use lesepult_kern::seite::Seite;
use lesepult_kern::speichern::SpeicherFehler;
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::time::Duration;

fn seite(j: Value) -> Seite {
    Seite::aus_bytes(serde_json::to_string(&j).unwrap().as_bytes()).unwrap()
}

fn bestand() -> Vec<(String, Seite)> {
    vec![
        (
            "VI/A.json".into(),
            seite(json!({"bild": "A.JPG", "geprueft": true, "zeilen": [
                {"n": 1, "y": 0.1, "text": "Anna [?Muster] Probe"},
                {"n": 2, "y": 0.2, "text": "_Muster_ und Georg", "extra": 5},
                {"n": 3, "text": "nichts"}
            ]})),
        ),
        (
            "VI/B.json".into(),
            seite(json!({"bild": "B.JPG", "zeilen": [
                {"n": 1, "y": 0.1, "text": "Muster\tMUSTER",
                 "unsicher": [{"stelle": "[?x]", "lesarten": ["x", "y"], "zeichen": "z1"}]}
            ]})),
        ),
    ]
}

#[test]
fn suche_ohne_auszeichnung() {
    let t = suche(&bestand(), "muster", 400);
    assert_eq!(t.len(), 3);
    assert_eq!((t[0].pfad.as_str(), t[0].n), ("VI/A.json", 1));
    assert_eq!(t[0].bild, "A.JPG");
    assert!(t[0].geprueft);
    assert_eq!((t[1].pfad.as_str(), t[1].n), ("VI/A.json", 2));
    assert_eq!(t[1].text, "_Muster_ und Georg");
    assert_eq!(t[1].y, Some(0.2));
    assert!(!t[2].geprueft);
    assert_eq!(
        t[2].unsicher,
        vec![(
            0,
            "[?x]".to_string(),
            vec!["x".to_string(), "y".to_string()]
        )]
    );
    // x: "[?muster]" -> Fundstelle bei Zeichen 7 von 20, anteilig Python-Wert
    assert_eq!(t[0].x, Some(0.365));
    // leere Suche findet nichts; Suchtext wird "schlicht" gemacht
    assert!(suche(&bestand(), "  ", 400).is_empty());
    assert_eq!(suche(&bestand(), "[?Muster]", 400).len(), 3);
}

#[test]
fn suche_ohne_lage_wenn_nur_schlicht_trifft() {
    // "Mus_ter" trifft nur im schlichten Text; die Lage bleibt offen (Python: find = -1)
    let s = seite(json!({"zeilen": [{"n": 1, "text": "Mus_ter"}]}));
    let t = suche(&[("S.json".into(), s)], "muster", 10);
    assert_eq!(t.len(), 1);
    assert_eq!(t[0].x, None);
}

#[test]
fn suche_grenze() {
    let t = suche(&bestand(), "muster", 2);
    assert_eq!(t.len(), 2);
    // wie Python: Abbruch erst nach dem Treffer, der die Grenze erreicht
    assert_eq!(suche(&bestand(), "muster", 0).len(), 1);
}

#[test]
fn suche_lage_mit_spalten_und_umlaut() {
    let s = seite(json!({"zeilen": [
        {"n": 1, "text": "ää\tÖl Gold", "spalten": [0.1, 0.5]}
    ]}));
    let t = suche(&[("S.json".into(), s)], "gold", 10);
    // Zeichen 3 im Feld 1 (Länge 7): 0,5 + 3/7*max(0,05, 0,95-0,5)
    assert_eq!(t[0].x, Some(0.693));
    assert_eq!(t[0].bild, "");
}

#[test]
fn vorkommen_gleich_und_zeichen() {
    let s = seite(json!({"bild": "A.JPG", "zeilen": [
        {"n": 1, "y": 0.1, "text": "[?a] [?b] [?a]", "unsicher": [
            {"stelle": "[?a]", "x": 0.1, "lesarten": ["a"], "zeichen": "z1", "kasten": [0.1, 0.2, 0.3, 0.4]},
            {"stelle": "[?b]", "x": 0.2, "zeichen": "z1", "grund": "g"},
            {"stelle": "[?a]", "x": 0.3, "zeichen": "z2"}
        ]}
    ]}));
    let b = vec![("P.json".to_string(), s)];
    let v = vorkommen(&b, Some("[?a]"), None, 200);
    assert_eq!(v.iter().map(|f| f.k).collect::<Vec<_>>(), vec![0, 2]);
    assert!(v.iter().all(|f| f.gleich));
    assert_eq!(v[0].kasten, Some([0.1, 0.2, 0.3, 0.4]));
    assert_eq!(v[0].zeichen.as_deref(), Some("z1"));
    assert_eq!(v[0].text, "[?a] [?b] [?a]");
    let v = vorkommen(&b, Some("[?a]"), Some("z1"), 200);
    assert_eq!(
        v.iter().map(|f| (f.k, f.gleich)).collect::<Vec<_>>(),
        vec![(0, true), (1, false), (2, true)]
    );
    assert_eq!(v[1].grund.as_deref(), Some("g"));
    assert_eq!(v[1].lesarten, Vec::<String>::new());
    assert_eq!(vorkommen(&b, None, Some("z1"), 1).len(), 1);
    // leere Angaben zählen nicht
    assert!(vorkommen(&b, Some(""), Some(""), 10).is_empty());
    assert!(vorkommen(&b, None, None, 10).is_empty());
}

#[test]
fn kaputte_seiten_stoeren_nicht() {
    let s = seite(json!({"zeilen": [
        {"text": "ohne n [?a]"},
        "keine zeile",
        {"n": 2, "text": "muster", "unsicher": "kaputt"},
        {"n": 3, "text": "muster", "unsicher": [5, {"stelle": "[?a]", "zeichen": "z"}]}
    ]}));
    let b = vec![("K.json".to_string(), s)];
    assert_eq!(suche(&b, "muster", 10).len(), 2);
    assert_eq!(vorkommen(&b, Some("[?a]"), None, 10).len(), 1);
}

#[test]
fn ersetzen_zaehlt_und_aendert_nur_gewaehlte() {
    let mut s = seite(json!({"zeilen": [
        {"n": 1, "text": "aa b aa", "extra": [1]},
        {"n": 2, "text": "aa"},
        {"n": 3, "text": "aa"}
    ], "eintraege": [
        {"zeilen": [1], "alter": "aa Jahre", "personen": [{"name": "Xaa", "fremd": 1}], "id": "e1"},
        {"zeilen": [2], "alter": "aa", "personen": []}
    ]}));
    assert_eq!(ersetzen_in_zeilen(&mut s, &[1, 3], "aa", "c"), 3);
    assert_eq!(s.zeile(0).unwrap()["text"], "c b c");
    assert_eq!(s.zeile(1).unwrap()["text"], "aa");
    assert_eq!(s.zeile(2).unwrap()["text"], "c");
    assert_eq!(s.zeile(0).unwrap()["extra"], json!([1]));
    let e = &s.doc()["eintraege"];
    assert_eq!(e[0]["alter"], "c Jahre");
    assert_eq!(e[0]["personen"][0]["name"], "Xc");
    assert_eq!(e[0]["personen"][0]["fremd"], 1);
    assert_eq!(e[1]["alter"], "aa");
    assert_eq!(ersetzen_in_zeilen(&mut s, &[1], "", "q"), 0);
    assert_eq!(ersetzen_in_zeilen(&mut s, &[], "c", "q"), 0);
}

#[test]
fn ersetzen_passt_unsicher_an() {
    // Umbenennen: Felder bleiben, Reihenfolge bleibt
    let mut s = seite(json!({"zeilen": [
        {"n": 1, "text": "[?Mustr] und [?Probe]", "unsicher": [
            {"stelle": "[?Mustr]", "x": 0.1, "lesarten": ["Mustr"], "zeichen": null, "grund": "g", "pruefer": true, "fremd": 7},
            {"stelle": "[?Probe]", "x": 0.4, "lesarten": ["Probe"], "zeichen": "z", "grund": "h"}
        ]}
    ]}));
    ersetzen_in_zeilen(&mut s, &[1], "Mustr", "Muster");
    let u = s.zeile(0).unwrap()["unsicher"].as_array().unwrap().clone();
    assert_eq!(u.len(), 2);
    assert_eq!(u[0]["stelle"], "[?Muster]");
    assert_eq!(u[0]["fremd"], 7);
    assert_eq!(u[0]["pruefer"], true);
    assert_eq!(u[1]["zeichen"], "z");

    // R28: x -> [?x] legt einen Eintrag an, die vorhandenen behalten ihre Felder
    let mut s = seite(json!({"zeilen": [
        {"n": 1, "text": "[?a] x", "unsicher": [
            {"stelle": "[?a]", "x": 0.1, "lesarten": ["a"], "zeichen": "z", "grund": "g", "kasten": [0.1, 0.1, 0.2, 0.2]}
        ]}
    ]}));
    ersetzen_in_zeilen(&mut s, &[1], "x", "[?x]");
    let z = s.zeile(0).unwrap();
    assert_eq!(z["text"], "[?a] [?x]");
    let u = z["unsicher"].as_array().unwrap();
    assert_eq!(u.len(), 2);
    assert_eq!(u[0]["stelle"], "[?a]");
    assert_eq!(u[0]["kasten"], json!([0.1, 0.1, 0.2, 0.2]));
    assert_eq!(u[0]["grund"], "g");
    assert_eq!(u[1]["stelle"], "[?x]");

    // Entfernen: Eintrag fällt weg, leere Liste verschwindet
    let mut s = seite(json!({"zeilen": [
        {"n": 1, "text": "[?a]", "keep": 1, "unsicher": [{"stelle": "[?a]", "x": 0.1, "lesarten": []}]}
    ]}));
    ersetzen_in_zeilen(&mut s, &[1], "[?a]", "a");
    let z = s.zeile(0).unwrap();
    assert_eq!(z["text"], "a");
    assert!(!z.contains_key("unsicher"));
    assert_eq!(z["keep"], 1);
}

struct Versuch {
    _t: tempfile::TempDir,
    p: Projekt,
}

fn kopieren(von: &Path, nach: &Path) {
    fs::create_dir_all(nach).unwrap();
    for e in fs::read_dir(von).unwrap() {
        let e = e.unwrap();
        let ziel = nach.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            kopieren(&e.path(), &ziel);
        } else {
            fs::copy(e.path(), ziel).unwrap();
        }
    }
}

impl Versuch {
    fn neu() -> Versuch {
        let t = tempfile::tempdir().unwrap();
        let daten = t.path().join("daten");
        let quelle = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/daten/projekte/dickert");
        kopieren(&quelle, &daten);
        let p = projekt_aus_ordner(&daten, None, &t.path().join("arbeit")).unwrap();
        Versuch { _t: t, p }
    }
    fn datei(&self, rel: &str) -> std::path::PathBuf {
        self.p.daten.join(rel)
    }
}

const REL: &str = "VI/SAM_9001.json";
const ZEIT: &str = "20261204-101500";
const FRIST: Duration = Duration::from_secs(5);

#[test]
fn seite_aendern_speichert_mit_stand() {
    let v = Versuch::neu();
    let vorher = stand_datei(&v.datei(REL)).unwrap();
    let (zahl, neu) = seite_aendern(&v.p, REL, FRIST, ZEIT, &mut |s| {
        ersetzen_in_zeilen(s, &[1], "1878", "1879")
    })
    .unwrap();
    assert_eq!(zahl, 1);
    assert_ne!(neu, vorher);
    assert_eq!(neu, stand_datei(&v.datei(REL)).unwrap());
    assert!(
        fs::read_to_string(v.datei(REL))
            .unwrap()
            .contains("__1879.__")
    );
    assert!(
        v.p.sicherung()
            .join("VI/SAM_9001.20261204-101500.json")
            .is_file()
    );
}

#[test]
fn seite_aendern_ohne_aenderung_schreibt_nicht() {
    let v = Versuch::neu();
    let vorher = fs::metadata(v.datei(REL)).unwrap().modified().unwrap();
    let bytes = fs::read(v.datei(REL)).unwrap();
    std::thread::sleep(Duration::from_millis(30));
    let (zahl, stand) = seite_aendern(&v.p, REL, FRIST, ZEIT, &mut |_| 0).unwrap();
    assert_eq!(zahl, 0);
    assert_eq!(stand, stand_datei(&v.datei(REL)).unwrap());
    assert_eq!(
        fs::metadata(v.datei(REL)).unwrap().modified().unwrap(),
        vorher
    );
    assert_eq!(fs::read(v.datei(REL)).unwrap(), bytes);
    assert!(!v.p.sicherung().exists());
}

#[test]
fn seite_aendern_konflikt() {
    let v = Versuch::neu();
    let datei = v.datei(REL);
    let fremd = b"{\"zeilen\": [], \"fremd\": 1}\n";
    let e = seite_aendern(&v.p, REL, FRIST, ZEIT, &mut |s| {
        fs::write(&datei, fremd).unwrap();
        ersetzen_in_zeilen(s, &[1], "1878", "1879")
    })
    .unwrap_err();
    assert!(matches!(
        e,
        SeiteAendernFehler::Speichern(SpeicherFehler::Konflikt { .. })
    ));
    assert_eq!(fs::read(v.datei(REL)).unwrap(), fremd);
    // weder Zwischendatei noch Sicherung bleiben liegen
    let ordner = v.datei(REL).parent().unwrap().to_path_buf();
    assert!(fs::read_dir(ordner).unwrap().all(|e| {
        !e.unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with("~lesepult-")
    }));
    assert!(!v.p.sicherung().exists());
}

#[test]
fn seite_aendern_lehnt_ungueltigen_pfad_vor_dem_lesen_ab() {
    let v = Versuch::neu();
    let abs = v.datei(REL).to_string_lossy().into_owned();
    for rel in [
        abs.as_str(),
        "../daten/VI/SAM_9001.json",
        "VI/../VI/SAM_9001.json",
        "VI\\..\\VI\\SAM_9001.json",
        "VI/notiz.txt",
        "",
    ] {
        let mut gerufen = false;
        let e = seite_aendern(&v.p, rel, FRIST, ZEIT, &mut |_| {
            gerufen = true;
            1
        })
        .unwrap_err();
        assert!(
            matches!(
                e,
                SeiteAendernFehler::Speichern(SpeicherFehler::KeinSeitenpfad(_))
            ),
            "{rel}: {e:?}"
        );
        assert!(!gerufen, "{rel}");
    }
}

#[test]
fn ersetzen_in_zeilen_nimmt_n_als_zahl() {
    // n = 1.0 ist Zeile 1 (wie unsicher::nummer)
    let mut s = seite(json!({"zeilen": [{"n": 1.0, "text": "Jahr 1878"}]}));
    assert_eq!(ersetzen_in_zeilen(&mut s, &[1], "1878", "1879"), 1);
    assert_eq!(s.zeile(0).unwrap()["text"], "Jahr 1879");
}

#[test]
fn seite_aendern_lesefehler() {
    let v = Versuch::neu();
    let e = seite_aendern(&v.p, "VI/SAM_9999.json", FRIST, ZEIT, &mut |_| 1).unwrap_err();
    assert!(matches!(e, SeiteAendernFehler::Lesen(_)));
    fs::write(v.datei("VI/SAM_9002.json"), b"kaputt").unwrap();
    let e = seite_aendern(&v.p, "VI/SAM_9002.json", FRIST, ZEIT, &mut |_| 1).unwrap_err();
    assert!(matches!(e, SeiteAendernFehler::Lesen(_)));
    assert_eq!(fs::read(v.datei("VI/SAM_9002.json")).unwrap(), b"kaputt");
}

#[test]
fn suche_liest_n_als_zahl() {
    // `1.0` und `1` sind dieselbe Zeilennummer (wie in Python und JavaScript).
    let b = vec![(
        "VI/C.json".to_string(),
        seite(json!({"zeilen": [{"n": 1.0, "text": "Anna"}, {"n": 2, "text": "Anna"}]})),
    )];
    let t = suche(&b, "anna", 400);
    assert_eq!(t.iter().map(|x| x.n).collect::<Vec<_>>(), vec![1, 2]);
}

/// R82: Kurzschrift-Stellen der Maschine (`[?…]` mit Kurzschrift-Eintrag) werden weder
/// durchsucht noch gezeigt: im Treffer stehen sie als `∿`, ohne Lesarten.
#[test]
fn kurzschrift_nicht_durchsucht() {
    let b = vec![(
        "K.json".to_string(),
        seite(json!({"zeilen": [
            {"n": 1, "y": 0.1, "text": "Kind [?Treudlein] Muster", "unsicher": [
                {"stelle": "[?Treudlein]", "lesarten": ["Treudlein"], "grund": "Kurzschrift"}]},
            {"n": 2, "y": 0.2, "text": "Anna [?Treudlein] Probe", "unsicher": [
                {"stelle": "[?Treudlein]", "lesarten": ["Treudlein", "Träudlein"], "grund": ""}]},
            {"n": 3, "y": 0.3, "text": "[?Gabel] Treudlein ⟨?⟩ Muster", "unsicher": [
                {"stelle": "[?Gabel]", "lesarten": ["Gabel"], "kurzschrift": true}]}
        ]})),
    )];
    // Nur die Lesung der Maschine in Zeile 1 trifft: kein Treffer dort.
    let t = suche_ohne_kurzschrift(&b, "treudlein", 400);
    assert_eq!(t.iter().map(|x| x.n).collect::<Vec<_>>(), vec![2, 3]);
    assert_eq!(t[0].text, "Anna [?Treudlein] Probe");
    assert_eq!(t[0].unsicher[0].2, vec!["Treudlein", "Träudlein"]);
    // Zeile 3: die Kurzschrift-Stelle und `⟨?⟩` als ∿, ohne Lesarten.
    assert_eq!(t[1].text, "∿ Treudlein ∿ Muster");
    assert_eq!(
        t[1].unsicher,
        vec![(0, "∿".to_string(), Vec::<String>::new())]
    );
    // Die Lage zählt im echten Text (wie `suche`): „Treudlein“ bei Zeichen 8 von 30.
    let roh = suche(&b, "treudlein", 400);
    assert_eq!(t[1].x, roh.iter().find(|x| x.n == 3).unwrap().x);
    assert!(suche_ohne_kurzschrift(&b, "gabel", 400).is_empty());
    assert_eq!(
        suche_ohne_kurzschrift(&b, "muster", 400)
            .iter()
            .map(|x| x.n)
            .collect::<Vec<_>>(),
        vec![1, 3]
    );
    assert_eq!(
        suche_ohne_kurzschrift(&b, "muster", 400)[0].text,
        "Kind ∿ Muster"
    );
    // `suche` selbst bleibt wie Python.
    assert_eq!(suche(&b, "treudlein", 400).len(), 3);
}
