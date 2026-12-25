//! Prüft das Nachschlagewerk: eine Datei je Eintrag, Konflikte, Löschmarkierung,
//! Suche, Schreiber-Zuordnung und die Adapter. Alles in `tempfile`-Ordnern mit
//! erfundenen Daten; die echte Nextcloud wird nie berührt.

use lesepult_kern::einstellungen::AppEinstellungen;
use lesepult_kern::format::{formatieren, stand_datei};
use lesepult_kern::nachschlagen::{
    Ebene, Nachschlag, Schreiber, Seitenbereich, aus_auswahl, glossar_als_nachschlag, id_gueltig,
    laden, laden_mit, nachschlagen, schreiber_der_seite, schreiber_laden, speichern,
    standard_wurzel_alle, standard_wurzel_alle_mit, wortbilder_als_nachschlag, wurzel,
};
use lesepult_kern::seite::Seite;
use lesepult_kern::speichern::SpeicherFehler;
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::time::Duration;

const ZEIT: &str = "20261202-101500";
const FRIST: Duration = Duration::from_secs(5);

fn eintrag(id: &str, stichwort: &str) -> Nachschlag {
    Nachschlag {
        id: id.into(),
        stichwort: stichwort.into(),
        geaendert: "2026-12-02".into(),
        von: "Anna".into(),
        ..Nachschlag::default()
    }
}

fn namen(ordner: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(ordner)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

#[test]
fn eine_datei_je_eintrag() {
    let t = tempfile::tempdir().unwrap();
    let mut a = eintrag("n-00000001", "dto");
    a.schreibweisen = vec!["dito".into()];
    a.art = "abkuerzung".into();
    let b = eintrag("n-00000002", "obiit");
    let sa = speichern(t.path(), &a, None, ZEIT).unwrap();
    speichern(t.path(), &b, None, ZEIT).unwrap();
    assert_eq!(
        namen(&t.path().join("eintraege")),
        ["n-00000001.json", "n-00000002.json"]
    );
    // Inhalt formatiert wie Task 4, `stand` stammt aus den Bytes.
    let datei = t.path().join("eintraege/n-00000001.json");
    let wert: Value = serde_json::from_slice(&fs::read(&datei).unwrap()).unwrap();
    assert_eq!(fs::read_to_string(&datei).unwrap(), formatieren(&wert));
    assert_eq!(stand_datei(&datei).unwrap(), sa);
    let geladen = laden(t.path(), FRIST).unwrap().eintraege;
    assert_eq!(geladen, vec![a, b]);
}

#[test]
fn zwei_rechner_gleichzeitig() {
    let t = tempfile::tempdir().unwrap();
    // Zwei Rechner legen je einen neuen Eintrag an: beide bleiben.
    speichern(t.path(), &eintrag("n-aaaaaaaa", "dto"), None, ZEIT).unwrap();
    let stand_b = speichern(t.path(), &eintrag("n-bbbbbbbb", "obiit"), None, ZEIT).unwrap();
    assert_eq!(laden(t.path(), FRIST).unwrap().eintraege.len(), 2);
    // Rechner 1 ändert B; Rechner 2 hat noch den alten Stand.
    let mut b = eintrag("n-bbbbbbbb", "obiit");
    b.bedeutung = "starb".into();
    let neu = speichern(t.path(), &b, Some(&stand_b), "20261202-101501").unwrap();
    let mut b2 = eintrag("n-bbbbbbbb", "obiit");
    b2.bedeutung = "verstarb".into();
    let f = speichern(t.path(), &b2, Some(&stand_b), "20261202-101502").unwrap_err();
    assert_eq!(f, SpeicherFehler::EintragKonflikt { jetzt: neu });
    let heute = laden(t.path(), FRIST).unwrap().eintraege;
    assert_eq!(heute[1].bedeutung, "starb");
    // Ein „neuer“ Eintrag überschreibt nie eine vorhandene Datei.
    let f = speichern(t.path(), &eintrag("n-aaaaaaaa", "anders"), None, ZEIT).unwrap_err();
    assert_eq!(f, SpeicherFehler::EintragExistiert);
    // Die vorige Fassung liegt in der Sicherung derselben Wurzel.
    let sich = namen(&t.path().join("_sicherung/eintraege"));
    assert_eq!(sich, ["n-bbbbbbbb.20261202-101501.json"]);
    // Zwischendateien bleiben nicht liegen.
    assert!(
        namen(&t.path().join("eintraege"))
            .iter()
            .all(|n| !n.starts_with('~'))
    );
}

#[test]
fn loeschen_ist_markierung() {
    let t = tempfile::tempdir().unwrap();
    let mut a = eintrag("n-00000001", "dto");
    let s = speichern(t.path(), &a, None, ZEIT).unwrap();
    a.geloescht = true;
    speichern(t.path(), &a, Some(&s), "20261202-101501").unwrap();
    assert!(t.path().join("eintraege/n-00000001.json").is_file());
    let geladen = laden(t.path(), FRIST).unwrap().eintraege;
    assert_eq!(geladen.len(), 1);
    assert!(geladen[0].geloescht);
    let ebenen = [(Ebene::Alle, geladen)];
    assert!(nachschlagen(&ebenen, "dto").is_empty());
}

#[test]
fn findet_schreibweisen_ohne_auszeichnung() {
    let mut a = eintrag("n-00000001", "〃");
    a.schreibweisen = vec!["dto".into(), "Ähnlich".into()];
    let ebenen = [(Ebene::Projekt, vec![a])];
    assert_eq!(nachschlagen(&ebenen, "[?dto]").len(), 1);
    assert_eq!(nachschlagen(&ebenen, "〃").len(), 1);
    assert_eq!(nachschlagen(&ebenen, " DTO ").len(), 1);
    assert!(nachschlagen(&ebenen, "dtoo").is_empty());
    assert!(nachschlagen(&ebenen, "[?]").is_empty());
    // Unicode-NFC: zerlegtes „A" + Trema findet „Ä".
    assert_eq!(nachschlagen(&ebenen, "A\u{308}hnlich").len(), 1);
}

#[test]
fn reihenfolge_schreiber_projekt_alle() {
    let e = |id: &str| eintrag(id, "dto");
    let ebenen = [
        (Ebene::Alle, vec![e("n-00000001")]),
        (Ebene::Projekt, vec![e("n-00000002")]),
        (Ebene::Schreiber("a".into()), vec![e("n-00000003")]),
    ];
    let ids: Vec<&str> = nachschlagen(&ebenen, "dto")
        .iter()
        .map(|(_, n)| n.id.as_str())
        .collect();
    assert_eq!(ids, ["n-00000003", "n-00000002", "n-00000001"]);
    let ebenen_je: Vec<&Ebene> = nachschlagen(&ebenen, "dto")
        .iter()
        .map(|(e, _)| *e)
        .collect();
    assert_eq!(ebenen_je[0], &Ebene::Schreiber("a".into()));
}

fn seite(rel_feld: Option<Value>) -> Seite {
    let mut d = json!({"zeilen": []});
    if let Some(s) = rel_feld {
        d["schreiber"] = s;
    }
    Seite::aus_bytes(d.to_string().as_bytes()).unwrap()
}

#[test]
fn schreiber_nach_bereich_und_feld() {
    let liste = vec![
        Schreiber {
            id: "anna".into(),
            name: "Anna".into(),
            seiten: vec![Seitenbereich {
                ordner: Some("VI".into()),
                von: Some("SAM_9001".into()),
                bis: Some("SAM_9005".into()),
            }],
        },
        Schreiber {
            id: "bert".into(),
            name: "Bert".into(),
            seiten: vec![Seitenbereich {
                ordner: Some("VII".into()),
                von: None,
                bis: None,
            }],
        },
    ];
    let leer = seite(None);
    assert_eq!(
        schreiber_der_seite(&liste, "VI/SAM_9003.json", &leer),
        ["anna"]
    );
    assert_eq!(
        schreiber_der_seite(&liste, "VI/SAM_9001.json", &leer),
        ["anna"]
    );
    assert_eq!(
        schreiber_der_seite(&liste, "VI/SAM_9005.json", &leer),
        ["anna"]
    );
    assert!(schreiber_der_seite(&liste, "VI/SAM_9006.json", &leer).is_empty());
    assert!(schreiber_der_seite(&liste, "VI/SAM_9000.json", &leer).is_empty());
    assert!(schreiber_der_seite(&liste, "VI/SAM_10.json", &leer).is_empty());
    assert_eq!(
        schreiber_der_seite(&liste, "VII/SAM_1.json", &leer),
        ["bert"]
    );
    // Das Seitenfeld geht vor.
    let feld = seite(Some(json!(["bert"])));
    assert_eq!(
        schreiber_der_seite(&liste, "VI/SAM_9003.json", &feld),
        ["bert"]
    );
}

#[test]
fn schreiber_liste_laden() {
    let t = tempfile::tempdir().unwrap();
    assert!(schreiber_laden(t.path(), FRIST).unwrap().is_empty());
    fs::create_dir_all(t.path().join("_nachschlagen")).unwrap();
    fs::write(
        t.path().join("_nachschlagen/schreiber.json"),
        r#"[{"id": "anna", "name": "Anna", "seiten": [{"ordner": "VI", "von": "SAM_9001"}]}]"#,
    )
    .unwrap();
    let l = schreiber_laden(t.path(), FRIST).unwrap();
    assert_eq!(l[0].seiten[0].von.as_deref(), Some("SAM_9001"));
    assert_eq!(l[0].seiten[0].bis, None);
}

#[test]
fn glossar_adapter_liest_nur() {
    let quelle =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/daten/projekte/dickert/glossar.json");
    let t = tempfile::tempdir().unwrap();
    let kopie = t.path().join("glossar.json");
    fs::copy(&quelle, &kopie).unwrap();
    let vorher = fs::read(&kopie).unwrap();
    let g: Value = serde_json::from_slice(&vorher).unwrap();
    let l = glossar_als_nachschlag(&g);
    assert_eq!(l.len(), 2);
    assert_eq!(l[0].stichwort, "Kreismarke");
    assert_eq!(l[0].art, "zeichen");
    assert_eq!(l[0].bedeutung, "Kleiner Kreis vor der Zeile");
    assert!(l[0].id.starts_with("n-") && l[0].id.len() == 10);
    // Dieselbe Eingabe ergibt dieselben ids.
    assert_eq!(glossar_als_nachschlag(&g)[0].id, l[0].id);
    assert_ne!(l[0].id, l[1].id);
    assert_eq!(fs::read(&kopie).unwrap(), vorher);
    // Kein Feld, nicht erwartete Form: nichts, kein Absturz.
    assert!(glossar_als_nachschlag(&json!({"a": 1})).is_empty());
}

fn seite_aus(j: Value) -> Seite {
    Seite::aus_bytes(j.to_string().as_bytes()).unwrap()
}

#[test]
fn ungelesene_wortbilder_kein_eintrag() {
    let s = seite_aus(json!({"zeilen": [
        {"n": 1, "text": "⟨Kd⟩ ⟨?⟩ [?⟨Ehefrau⟩] ⟨Kd⟩",
         "unsicher": [{"stelle": "[?⟨Ehefrau⟩]", "kurzschrift": {"zeichen": []}}],
         "kurzschrift_rahmen": [
            {"nr": 0, "stelle": "⟨Kd⟩", "kasten": [0.1, 0.1, 0.2, 0.2], "quelle": "pruefer"},
            {"nr": 1, "stelle": "⟨?⟩", "kasten": [0.3, 0.1, 0.4, 0.2], "quelle": "pruefer"},
            {"nr": 2, "stelle": "[?⟨Ehefrau⟩]", "kasten": [0.5, 0.1, 0.6, 0.2], "quelle": "pruefer"},
            {"nr": 3, "stelle": "⟨Kd⟩", "kasten": [0.7, 0.1, 0.8, 0.2], "quelle": "pruefer"}]},
        {"n": 2, "text": "⟨Sohn⟩ ohne Rahmen"}
    ]}));
    let l = wortbilder_als_nachschlag(&[("VI/SAM_9002.json".into(), s)]);
    assert_eq!(l.len(), 1, "{l:?}");
    assert_eq!(l[0].stichwort, "Kd");
    assert_eq!(l[0].art, "wortbild");
    assert_eq!(l[0].belege.len(), 2);
    assert_eq!(l[0].belege[0]["seite"], "VI/SAM_9002.json");
    assert_eq!(l[0].belege[1]["nr"], 3);
}

#[test]
fn wortbild_braucht_menschliches_signal() {
    let rahmen = |quelle: &str| json!([{"nr": 0, "stelle": "⟨Kd⟩", "kasten": [0.1, 0.1, 0.2, 0.2], "quelle": quelle}]);
    let zeile = |quelle: &str, aufgeloest: Value| {
        let mut z = json!({"n": 1, "text": "⟨Kd⟩", "kurzschrift_rahmen": rahmen(quelle)});
        if !aufgeloest.is_null() {
            z["aufgeloest"] = aufgeloest;
        }
        wortbilder_als_nachschlag(&[("a.json".into(), seite_aus(json!({"zeilen": [z]})))])
    };
    // auto: kein Eintrag, es kann eine Agenten-Lesung sein
    assert!(zeile("auto", Value::Null).is_empty());
    // pruefer: Eintrag
    assert_eq!(zeile("pruefer", Value::Null).len(), 1);
    // aufgeloest-Beleg von Prüfer mit genau dieser Lesung: Eintrag
    let beleg = json!([{"stelle": "⟨?⟩", "lesung": "Kd", "von": "Prüfer"}]);
    assert_eq!(zeile("auto", beleg).len(), 1);
    // andere Lesung oder anderer Urheber: keiner
    let fremd = json!([{"stelle": "⟨?⟩", "lesung": "Kind", "von": "Prüfer"},
                       {"stelle": "⟨?⟩", "lesung": "Kd", "von": "Agent"}]);
    assert!(zeile("auto", fremd).is_empty());
}

#[test]
fn wortbild_rahmen_braucht_gleiche_stelle() {
    // Rahmen {nr 0, ⟨?⟩}; davor wurde ⟨Sohn⟩ getippt: der Rahmen ist nicht der von „Sohn“.
    let s = seite_aus(json!({"zeilen": [{"n": 1, "text": "⟨Sohn⟩",
        "kurzschrift_rahmen": [{"nr": 0, "stelle": "⟨?⟩", "kasten": [0.1, 0.1, 0.2, 0.2], "quelle": "pruefer"}]}]}));
    assert!(wortbilder_als_nachschlag(&[("a.json".into(), s)]).is_empty());
}

#[test]
fn unbekannte_felder_bleiben() {
    let t = tempfile::tempdir().unwrap();
    let ordner = t.path().join("eintraege");
    fs::create_dir_all(&ordner).unwrap();
    let wert = json!({
        "id": "n-0000000f", "stichwort": "dto", "schreibweisen": ["dito"], "art": "frei",
        "bedeutung": "dasselbe", "notiz": "", "belege": [{"seite": "VI/SAM_9001.json", "zeile": 2}],
        "geloescht": false, "geaendert": "2026-12-02", "von": "Anna",
        "zukunft": {"b": 1, "a": [1, 2]}, "weiteres": "x"
    });
    let datei = ordner.join("n-0000000f.json");
    let text = formatieren(&wert);
    fs::write(&datei, &text).unwrap();
    let n = laden(t.path(), FRIST).unwrap().eintraege.remove(0);
    assert_eq!(n.rest.keys().collect::<Vec<_>>(), ["zukunft", "weiteres"]);
    let s = stand_datei(&datei).unwrap();
    speichern(t.path(), &n, Some(&s), ZEIT).unwrap();
    assert_eq!(fs::read_to_string(&datei).unwrap(), text);
}

#[test]
fn kaputte_datei_fehlt_nur_dieser_eintrag() {
    let t = tempfile::tempdir().unwrap();
    speichern(t.path(), &eintrag("n-00000001", "dto"), None, ZEIT).unwrap();
    let o = t.path().join("eintraege");
    fs::write(o.join("n-00000002.json"), "{kaputt").unwrap();
    fs::write(o.join("n-00000003.json"), r#"{"id": "n-99999999"}"#).unwrap();
    fs::write(o.join("n-00000001 (conflicted copy).json"), "{}").unwrap();
    fs::write(o.join("~lesepult-1.tmp"), "x").unwrap();
    fs::write(o.join("notiz.txt"), "x").unwrap();
    let g = laden(t.path(), FRIST).unwrap();
    assert_eq!(g.eintraege.len(), 1);
    assert_eq!(g.fehler.len(), 3, "{:?}", g.fehler);
    // Fehlt die Wurzel ganz, ist das keine Störung.
    assert!(
        laden(&t.path().join("gibt-es-nicht"), FRIST)
            .unwrap()
            .eintraege
            .is_empty()
    );
}

#[test]
fn ungueltige_id_wird_nicht_geschrieben() {
    let t = tempfile::tempdir().unwrap();
    for id in ["", "../x", "a/b", "a\\b", ".."] {
        assert!(
            speichern(t.path(), &eintrag(id, "x"), None, ZEIT).is_err(),
            "{id}"
        );
    }
    assert!(!t.path().join("eintraege").exists());
}

#[test]
fn aus_auswahl_ohne_auszeichnung() {
    let k = json!({"seite": "VI/SAM_9001.json", "zeile": 3});
    let n = aus_auswahl("[?dto]", Some(k.clone()), &Ebene::Projekt);
    assert_eq!(n.stichwort, "dto");
    assert_eq!(n.belege, vec![k]);
    assert!(n.id.starts_with("n-") && n.id.len() == 10);
    assert!(!n.geloescht);
    let o = aus_auswahl("x", None, &Ebene::Alle);
    assert!(o.belege.is_empty());
    let sch = aus_auswahl("x", None, &Ebene::Schreiber("anna".into()));
    assert_eq!(sch.von, "anna");
}

#[test]
fn standardwurzel_mit_fremdem_heim() {
    let t = tempfile::tempdir().unwrap();
    let heim = t.path();
    let mut e = AppEinstellungen::default();
    // Nichts da: kein Nachschlagewerk, aber auch kein Fehler.
    assert_eq!(standard_wurzel_alle(&e, heim, FRIST), Ok(None));
    let w = heim.join("Library/CloudStorage/Nextcloud-x/Ahnenforschung/Nachschlagewerk");
    fs::create_dir_all(&w).unwrap();
    assert_eq!(standard_wurzel_alle(&e, heim, FRIST), Ok(Some(w)));
    // Die Einstellung geht vor, `~` steht für den Heimordner.
    e.nachschlagewerk = Some("~/eigen".into());
    assert_eq!(
        standard_wurzel_alle(&e, heim, FRIST),
        Ok(Some(heim.join("eigen")))
    );
}

#[test]
fn haengende_nextcloud_ist_ein_fehler() {
    let t = tempfile::tempdir().unwrap();
    fs::create_dir_all(t.path().join("Nextcloud")).unwrap();
    let e = AppEinstellungen::default();
    let haengt: lesepult_kern::ort::OrdnerPruefung = std::sync::Arc::new(|_| {
        std::thread::sleep(Duration::from_millis(800));
        true
    });
    let r = standard_wurzel_alle_mit(&e, t.path(), Duration::from_millis(50), haengt);
    assert!(
        matches!(r, Err(lesepult_kern::datei::Lesefehler::Frist(..))),
        "{r:?}"
    );
}

#[test]
fn wurzeln_nur_mit_gueltiger_schreiber_id() {
    let daten = Path::new("/daten");
    assert_eq!(
        wurzel(&Ebene::Schreiber("anna".into()), daten, None),
        Some(daten.join("_nachschlagen/schreiber/anna"))
    );
    for id in [
        "../../x", "/etc", "..", "a/b", "C:x", "CON", "con", "Nul", "COM1", "lpt9", "aux.txt", "",
    ] {
        assert_eq!(
            wurzel(&Ebene::Schreiber(id.into()), daten, None),
            None,
            "{id}"
        );
        assert!(!id_gueltig(id), "{id}");
    }
    assert!(id_gueltig("n-0000000f") && id_gueltig("COM10") && id_gueltig("console"));
}

#[test]
fn falsch_getypte_felder_bleiben_bytegleich() {
    let t = tempfile::tempdir().unwrap();
    let ordner = t.path().join("eintraege");
    fs::create_dir_all(&ordner).unwrap();
    let wert = json!({
        "id": "n-0000000a", "stichwort": 5, "schreibweisen": ["dto", 7], "art": "frei",
        "bedeutung": "", "notiz": "", "belege": "keine", "bild": null,
        "geloescht": "true", "geaendert": "", "von": "Anna", "zukunft": 1
    });
    let text = formatieren(&wert);
    let datei = ordner.join("n-0000000a.json");
    fs::write(&datei, &text).unwrap();
    let n = laden(t.path(), FRIST).unwrap().eintraege.remove(0);
    let s = stand_datei(&datei).unwrap();
    speichern(t.path(), &n, Some(&s), ZEIT).unwrap();
    assert_eq!(fs::read_to_string(&datei).unwrap(), text);
    // Wird ein solches Feld geändert, gilt der neue Wert.
    let mut n2 = n.clone();
    n2.schreibweisen = vec!["dito".into()];
    let s = stand_datei(&datei).unwrap();
    speichern(t.path(), &n2, Some(&s), "20261202-101501").unwrap();
    let neu: Value = serde_json::from_slice(&fs::read(&datei).unwrap()).unwrap();
    assert_eq!(neu["schreibweisen"], json!(["dito"]));
    assert_eq!(neu["belege"], "keine");
}

#[test]
fn glossar_ohne_id_verschiedene_ids() {
    let g = json!([{"zeichen": "a"}, {"zeichen": "a"}, {"zeichen": "b"}]);
    let l = glossar_als_nachschlag(&g);
    let ids: std::collections::BTreeSet<_> = l.iter().map(|n| n.id.clone()).collect();
    assert_eq!(ids.len(), 3);
    assert_eq!(glossar_als_nachschlag(&g)[1].id, l[1].id);
}

#[test]
fn laden_ordner_statt_datei_meldet_io_und_liest_weiter() {
    // Ein Ordner statt Datei: Lesen scheitert mit Io, nicht Frist; weiter geht es.
    let t = tempfile::tempdir().unwrap();
    speichern(t.path(), &eintrag("n-00000001", "a"), None, ZEIT).unwrap();
    fs::create_dir_all(t.path().join("eintraege/n-00000002.json")).unwrap();
    speichern(t.path(), &eintrag("n-00000003", "c"), None, ZEIT).unwrap();
    let g = laden(t.path(), FRIST).unwrap();
    assert_eq!(g.eintraege.len(), 2);
    assert_eq!(g.fehler.len(), 1);
}

#[test]
fn laden_nach_frist_meldet_den_rest() {
    // Die zweite von vier Dateien hängt: danach wird nicht mehr gelesen, die beiden
    // übrigen stehen als ein einziger Fehler.
    let t = tempfile::tempdir().unwrap();
    for (id, s) in [
        ("n-00000001", "a"),
        ("n-00000002", "b"),
        ("n-00000003", "c"),
        ("n-00000004", "d"),
    ] {
        speichern(t.path(), &eintrag(id, s), None, ZEIT).unwrap();
    }
    let gelesen = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let g2 = gelesen.clone();
    let g = laden_mit(t.path(), Duration::from_millis(200), move |p| {
        g2.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if p.ends_with("n-00000002.json") {
            std::thread::sleep(Duration::from_millis(1500));
        }
        fs::read(p)
    })
    .unwrap();
    assert_eq!(g.eintraege.len(), 1);
    assert_eq!(g.fehler.len(), 2);
    assert!(matches!(
        g.fehler[0],
        lesepult_kern::datei::Lesefehler::Frist(..)
    ));
    assert!(
        g.fehler[1].to_string().contains("2 weitere Dateien"),
        "{}",
        g.fehler[1]
    );
    assert_eq!(gelesen.load(std::sync::atomic::Ordering::SeqCst), 2);
}

#[test]
fn laden_liefert_stand_je_eintrag() {
    let t = tempfile::tempdir().unwrap();
    let a = eintrag("n-0000000a", "dto");
    let sa = speichern(t.path(), &a, None, ZEIT).unwrap();
    let g = laden(t.path(), FRIST).unwrap();
    assert_eq!(g.staende.get("n-0000000a"), Some(&sa));
}

#[test]
fn bilddatei_nur_innerhalb_der_wurzel() {
    use lesepult_kern::nachschlagen::bild_pfad;
    let w = Path::new("/w/nachschlagen");
    let mit = |d: Value| Nachschlag {
        bild: Some(json!({ "datei": d })),
        ..eintrag("n-1", "x")
    };
    assert_eq!(
        bild_pfad(w, &mit(json!("bilder/n-1.png"))).unwrap(),
        Some(w.join("bilder").join("n-1.png"))
    );
    for boese in [
        "../x.png",
        "bilder/../../x.png",
        "/etc/x.png",
        "C:/x.png",
        "C:\\x.png",
        "bilder\\..\\x.png",
        "",
        "./x.png",
        "bilder//x.png",
    ] {
        assert!(bild_pfad(w, &mit(json!(boese))).is_err(), "{boese}");
    }
    assert!(bild_pfad(w, &mit(json!(5))).is_err());
    // Kennzeichen oder gar kein Bild: nichts zu lesen.
    let k = Nachschlag {
        bild: Some(json!({"kennzeichen": {"seite": "VI/SAM_9001.json"}})),
        ..eintrag("n-2", "x")
    };
    assert_eq!(bild_pfad(w, &k).unwrap(), None);
    assert_eq!(bild_pfad(w, &eintrag("n-3", "x")).unwrap(), None);
}

#[test]
fn schreiber_zuordnen_bereich_und_einzelseite() {
    use lesepult_kern::nachschlagen::{
        schreiber_aus_roh, schreiber_id, schreiber_roh_laden, schreiber_speichern,
        schreiber_zuordnen,
    };
    let t = tempfile::tempdir().unwrap();
    let (mut roh, st) = schreiber_roh_laden(t.path(), FRIST).unwrap();
    assert_eq!((roh.clone(), st.as_str()), (json!([]), ""));
    // Neuer Schreiber mit einem Bereich.
    assert!(schreiber_zuordnen(
        &mut roh,
        &[
            "VI/SAM_9010.json".into(),
            "VI/SAM_9002.json".into(),
            "VI/SAM_9009.json".into()
        ],
        "anna",
        "Anna Muster"
    ));
    assert_eq!(
        roh,
        json!([{"id": "anna", "name": "Anna Muster",
                "seiten": [{"ordner": "VI", "von": "SAM_9002", "bis": "SAM_9010"}]}])
    );
    // Eine einzelne Seite an Bert, dann zurück an Anna: Berts Einzelbereich fällt weg.
    schreiber_zuordnen(&mut roh, &["VI/SAM_9005.json".into()], "bert", "Bert");
    schreiber_zuordnen(
        &mut roh,
        &["VI/SAM_9005.json".into()],
        "anna",
        "Anna Muster",
    );
    let l = schreiber_aus_roh(&roh).unwrap();
    assert!(l[1].seiten.is_empty(), "{roh}");
    assert!(!schreiber_zuordnen(
        &mut roh,
        &["VI/x.json".into()],
        "../x",
        "X"
    ));
    // Speichern mit Stand; ein veralteter Stand ist ein Konflikt.
    let s1 = schreiber_speichern(t.path(), &roh, "", ZEIT).unwrap();
    let (gelesen, s2) = schreiber_roh_laden(t.path(), FRIST).unwrap();
    assert_eq!((gelesen, s2.clone()), (roh.clone(), s1));
    assert!(matches!(
        schreiber_speichern(t.path(), &roh, "", ZEIT),
        Err(SpeicherFehler::Konflikt { .. })
    ));
    assert_eq!(schreiber_id("Anna Müller", &[]), "anna-mueller");
    assert_eq!(
        schreiber_id("Anna Müller", &["anna-mueller".into()]),
        "anna-mueller-2"
    );
    assert_eq!(schreiber_id("…", &[]), "schreiber");
}

#[test]
fn menschliche_lesung_nie_von_maschine() {
    use lesepult_kern::kurzschrift::kurz_stellen;
    use lesepult_kern::nachschlagen::menschliche_lesung;
    let z = json!({
        "n": 4,
        "text": "⟨Kd⟩ [?⟨Ehefrau⟩] ⟨Kind⟩ ⟨?⟩",
        "unsicher": [{"stelle": "[?⟨Ehefrau⟩]", "lesarten": ["Ehefrau"], "kurzschrift": true}],
        "kurzschrift_rahmen": [
            {"nr": 0, "stelle": "⟨Kd⟩", "kasten": [0, 0, 0.1, 0.1], "quelle": "auto"},
            {"nr": 1, "stelle": "[?⟨Ehefrau⟩]", "kasten": [0, 0, 0.1, 0.1], "quelle": "pruefer"},
            {"nr": 2, "stelle": "⟨Kind⟩", "kasten": [0, 0, 0.1, 0.1], "quelle": "pruefer"}
        ]
    });
    let z = z.as_object().unwrap();
    let st = kurz_stellen(z);
    let l: Vec<Option<String>> = st.iter().map(|s| menschliche_lesung(z, &st, s)).collect();
    assert_eq!(l, [None, None, Some("Kind".into()), None]);
}
