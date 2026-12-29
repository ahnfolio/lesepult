//! Task 27: Inspektor (Kern) mit den Reitern „Unsicher“, „Notiz“, „Seite“ und dem Zeichen
//! „n zu prüfen“. Alle Seiten sind erfunden (Dickert-Kopie und freie Projekte unter
//! `tempfile`).

mod gemeinsam;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use gemeinsam::{app_mit_dickert, leere_app, senden, ui};
use iced::Task;
use lesepult_app::app::{App, Message, Workspace};
use lesepult_app::inspektor::{self, InspektorNachricht as N, InspektorReiter};
use lesepult_app::inspektor_notiz;
use lesepult_app::inspektor_seite::{self, SeitenFeld};
use lesepult_app::inspektor_unsicher;
use lesepult_app::pruefen::OffeneSeite;
use lesepult_app::zusaetze::kontext::KontextMut;
use lesepult_app::zusaetze::{Zusatz, ZusatzNachricht};
use lesepult_kern::zusatz::ZusatzId;
use serde_json::{Value, json};

const SAM_9001: &str = "VI/SAM_9001.json";
const SAM_9010: &str = "VII/SAM_9010.json";

fn offen(app: &App) -> &OffeneSeite {
    app.projekt().unwrap().offen.as_ref().expect("Seite offen")
}

fn oeffnen(app: &mut App, rel: &str) {
    senden(app, Message::SeiteOeffnen(rel.into()));
    assert_eq!(offen(app).rel, rel, "{:?}", app.meldung);
    assert_eq!(app.projekt().unwrap().workspace, Workspace::Pruefen);
}

fn insp(app: &mut App, n: N) {
    senden(app, Message::Inspektor(n));
}

fn zeile(app: &App, i: usize) -> Value {
    Value::Object(offen(app).seite.zeile(i).unwrap().clone())
}

fn text(app: &App, i: usize) -> String {
    zeile(app, i)["text"].as_str().unwrap().to_owned()
}

/// Stelle `k` der Zeile `i` wählen (über den Inspektor).
fn stelle(app: &mut App, i: usize, k: usize) {
    senden(app, Message::ZeileWaehlen(Some(i)));
    insp(app, N::StelleWaehlen(k));
    assert_eq!(offen(app).stelle, Some(k));
}

/// Die Zahl am Reiter „Unsicher“.
fn zahl(app: &App) -> usize {
    inspektor::reiter(app.projekt().unwrap())[0].zahl
}

fn titel(app: &App) -> Vec<String> {
    inspektor::reiter(app.projekt().unwrap())
        .into_iter()
        .map(|r| r.titel)
        .collect()
}

// ---------- Unsicher ----------

#[test]
fn lesart_uebernehmen_loest_auf() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    assert!(ui(&app).find("4 zu prüfen").is_ok());
    // Zeile n = 3: „[?unehel.] ⟨Kind⟩ …“, Lesarten „unehel.“, „ehel.“.
    stelle(&mut app, 2, 0);
    {
        let mut u = ui(&app);
        assert!(u.find("Unsicher").is_ok());
        assert_eq!(zahl(&app), 1);
        assert!(u.find("unehel.").is_ok(), "Wort und Vorschlag");
        assert!(u.find("ehel.").is_ok(), "zweite Lesart als Chip");
    }
    insp(&mut app, N::LesartUebernehmen(1));
    assert_eq!(
        text(&app, 2),
        "ehel. ⟨Kind⟩ ⟨der⟩ [^ledig.^] Anna Muster\t_12_\t3. Jan."
    );
    let z = zeile(&app, 2);
    assert!(z.get("unsicher").is_none(), "leere Liste fällt weg");
    assert_eq!(
        z["aufgeloest"][1],
        json!({"stelle": "[?unehel.]", "lesung": "ehel.", "x": 0.08,
               "zeichen": "kreismarke", "von": "Prüfer"})
    );
    assert_eq!(offen(&app).stelle, None);
    {
        let mut u = ui(&app);
        assert_eq!(zahl(&app), 0, "Zähler −1");
        assert!(u.find("3 zu prüfen").is_ok(), "Badge −1, ohne zu speichern");
    }
    // Ein Rückgängig-Schritt.
    senden(&mut app, Message::Rueckgaengig);
    assert!(text(&app, 2).starts_with("[?unehel.]"));
}

#[test]
fn leere_eigene_nimmt_erste_lesart() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    stelle(&mut app, 2, 0);
    insp(&mut app, N::EigeneLesung("   ".into()));
    insp(&mut app, N::EigeneUebernehmen);
    assert!(
        text(&app, 2).starts_with("unehel. ⟨Kind⟩"),
        "{}",
        text(&app, 2)
    );
    // Mit Eingabe gilt die eigene Lesung; das Feld ist danach leer.
    stelle(&mut app, 3, 0);
    insp(&mut app, N::EigeneLesung("Beyspiel".into()));
    insp(&mut app, N::EigeneUebernehmen);
    assert!(
        text(&app, 3).starts_with("Georg Beyspiel ⟨Kd⟩"),
        "{}",
        text(&app, 3)
    );
    assert_eq!(offen(&app).inspektor_zustand.eigene, "");
}

#[test]
fn unsicher_lassen_setzt_pruefer() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    let vorher = text(&app, 5);
    stelle(&mut app, 5, 0);
    insp(&mut app, N::UnsicherLassen);
    let z = zeile(&app, 5);
    assert_eq!(z["unsicher"][0]["pruefer"], json!(true));
    assert_eq!(
        z["unsicher"][0]["grund"],
        json!("nicht gelesen"),
        "Grund bleibt"
    );
    assert_eq!(text(&app, 5), vorher, "der Text bleibt");
    // „⋯“: falsch gelesen und wieder „ich bin mir doch sicher“.
    stelle(&mut app, 5, 0);
    insp(&mut app, N::FalschUmschalten);
    assert_eq!(zeile(&app, 5)["unsicher"][0]["falsch"], json!(true));
    insp(&mut app, N::PrueferUmschalten);
    assert!(zeile(&app, 5)["unsicher"][0].get("pruefer").is_none());
    // Lesarten in den Details (mit |).
    insp(&mut app, N::LesartenFeld("Probe | Prope |".into()));
    assert_eq!(
        zeile(&app, 5)["unsicher"][0]["lesarten"],
        json!(["Probe", "Prope"])
    );
}

/// Kurzschrift liest nur ein Mensch: Der Reiter zeigt keine Lesung einer
/// Kurzschrift-Stelle und setzt keine ein.
#[test]
fn kurzschrift_ohne_lesung() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    let vorher = text(&app, 3);
    stelle(&mut app, 3, 1); // „[?⟨Ehefrau⟩]“
    {
        let mut u = ui(&app);
        assert!(
            u.find("Ehefrau").is_err(),
            "keine Lesung einer Kurzschrift-Stelle"
        );
        assert!(u.find("Ehemann").is_err());
        assert!(u.find("∿").is_ok());
    }
    insp(&mut app, N::LesartUebernehmen(0));
    insp(&mut app, N::EigeneUebernehmen);
    assert_eq!(text(&app, 3), vorher);
}

#[test]
fn badge_springt_ueber_seiten() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    // Auf der Seite: Stelle für Stelle (ohne Kurzschrift).
    let mut orte = Vec::new();
    for _ in 0..3 {
        insp(&mut app, N::ZuPruefenKlick);
        orte.push((offen(&app).auswahl, offen(&app).stelle));
    }
    assert_eq!(
        orte,
        [(Some(2), Some(0)), (Some(3), Some(0)), (Some(5), Some(0))]
    );
    // Nach der letzten Stelle: die nächste ungeprüfte Seite mit Stellen.
    insp(&mut app, N::ZuPruefenKlick);
    assert_eq!(offen(&app).rel, SAM_9010, "{:?}", app.meldung);
    assert_eq!(
        (offen(&app).auswahl, offen(&app).stelle),
        (Some(1), Some(0))
    );
    // Dort auflösen; dann führt das Zeichen zurück zur ersten Seite.
    insp(&mut app, N::LesartUebernehmen(0));
    assert!(ui(&app).find("3 zu prüfen").is_ok());
    insp(&mut app, N::ZuPruefenKlick);
    assert_eq!(offen(&app).rel, SAM_9001, "{:?}", app.meldung);
    assert_eq!(
        (offen(&app).auswahl, offen(&app).stelle),
        (Some(2), Some(0))
    );
    // Das Zeichen in der Werkzeugleiste schickt dieselbe Nachricht.
    let mut u = ui(&app);
    u.click("3 zu prüfen").expect("Zeichen");
    assert!(
        u.into_messages()
            .any(|m| matches!(m, Message::Inspektor(N::ZuPruefenKlick)))
    );
}

#[test]
fn karte_zaehlt_seiten() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    senden(&mut app, Message::ZeileWaehlen(Some(2)));
    let mut u = ui(&app);
    assert!(
        u.find("4 unsichere Stellen auf dieser und 1 weiteren Seite")
            .is_ok()
    );
    assert!(u.find("Nächste →").is_ok());
}

// ---------- Reiter ----------

/// Freies Projekt `Leumundsbuch` mit der Seite `DSC1.json`, geöffnet in Prüfen.
fn frei(seite: &Value) -> (tempfile::TempDir, App) {
    let (dir, mut app) = leere_app();
    let ordner = dir.path().join("Leumundsbuch");
    std::fs::create_dir_all(&ordner).unwrap();
    std::fs::write(
        ordner.join("projekt.json"),
        r#"{"muster": "frei", "zusaetze": []}"#,
    )
    .unwrap();
    std::fs::write(ordner.join("DSC1.json"), seite.to_string()).unwrap();
    senden(&mut app, Message::OeffnenGewaehlt(Some(ordner)));
    oeffnen(&mut app, "DSC1.json");
    (dir, app)
}

#[test]
fn reiter_der_zusaetze() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    // Ohne gewählte Zeile: „Seite“.
    senden(&mut app, Message::ZeileWaehlen(None));
    assert_eq!(titel(&app), ["Seite"]);
    senden(&mut app, Message::ZeileWaehlen(Some(2)));
    let t = titel(&app);
    assert_eq!(&t[..2], ["Unsicher", "Notiz"]);
    assert!(t.contains(&"Einträge".to_string()), "{t:?}");
    assert!(t.contains(&"Kurzschrift".to_string()), "{t:?}");
    {
        let mut u = ui(&app);
        assert!(u.find("Einträge").is_ok());
        assert!(u.find("Kurzschrift").is_ok());
    }
    // Ein Reiter eines Zusatzes lässt sich wählen.
    let kurz = inspektor::reiter(app.projekt().unwrap())
        .into_iter()
        .find(|r| r.titel == "Kurzschrift")
        .unwrap()
        .art;
    assert_eq!(kurz, InspektorReiter::Zusatz(ZusatzId::Bildausschnitte));
    insp(&mut app, N::Reiter(kurz));
    assert_eq!(offen(&app).inspektor, kurz);

    // Freies Projekt ohne Zusätze: nur die Reiter des Kerns.
    // Ohne Foto dazu „Seite“ (Quelle, „Foto ergänzen …“).
    let (_d3, mut ohne) = frei(&json!({"zeilen": [{"n": 1, "text": "Anna"}]}));
    senden(&mut ohne, Message::ZeileWaehlen(Some(0)));
    assert_eq!(titel(&ohne), ["Unsicher", "Notiz", "Seite"]);
    let (_d2, mut frei) = frei(
        &json!({"bild": "a.jpg", "zeilen": [{"n": 1, "y": 0.1, "text": "Anna [?Muster]",
        "unsicher": [{"stelle": "[?Muster]", "x": 0.3, "lesarten": ["Muster"], "zeichen": null, "grund": ""}]}]}),
    );
    senden(&mut frei, Message::ZeileWaehlen(Some(0)));
    assert_eq!(titel(&frei), ["Unsicher", "Notiz"]);
    let mut u = ui(&frei);
    assert_eq!(zahl(&frei), 1);
    assert!(u.find("Unsicher").is_ok());
    assert!(u.find("Notiz").is_ok());
    assert!(u.find("Einträge").is_err());
    assert!(u.find("Kurzschrift").is_err());
}

#[test]
fn inspektor_in_abschreiben_ueber_werkzeug() {
    let (_d, mut app) = frei(&json!({"zeilen": [{"n": 1, "y": 0.1, "text": "Anna Muster"}]}));
    senden(&mut app, Message::ZeileWaehlen(Some(0)));
    assert!(ui(&app).find("Notiz").is_ok(), "in Prüfen immer da");
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Abschreiben));
    assert!(ui(&app).find("Notiz").is_err(), "in Abschreiben zuerst aus");
    {
        // Task 25o: das Häkchen „Inspektor“ in der Auswahl „Ansicht“ der Fußleiste
        app.menue = Some(lesepult_app::app::Menue::AnsichtFuss);
        let mut u = ui(&app);
        u.click("Inspektor").expect("Ansicht › „Inspektor“");
        let n: Vec<Message> = u.into_messages().collect();
        assert!(
            n.iter()
                .any(|m| matches!(m, Message::Inspektor(N::Umschalten))),
            "{n:?}"
        );
    }
    app.menue = None;
    insp(&mut app, N::Umschalten);
    assert!(ui(&app).find("Notiz").is_ok());
    insp(&mut app, N::Umschalten);
    assert!(ui(&app).find("Notiz").is_err());
}

// ---------- Notiz ----------

/// Zählt die Aufrufe von `nach_neunummerierung`.
#[derive(Debug)]
struct Zaehler(Arc<Mutex<Vec<BTreeMap<i64, i64>>>>);

impl Zusatz for Zaehler {
    fn id(&self) -> ZusatzId {
        ZusatzId::Hausgeschichte
    }
    fn name(&self) -> &'static str {
        "Zähler"
    }
    fn update(&mut self, _n: ZusatzNachricht, _k: &mut KontextMut<'_>) -> Task<Message> {
        Task::none()
    }
    fn nach_neunummerierung(&mut self, _k: &mut KontextMut<'_>, z: &BTreeMap<i64, i64>) {
        self.0.lock().unwrap().push(z.clone());
    }
}

#[test]
fn zeile_darunter_nummeriert_neu() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    let aufrufe = Arc::new(Mutex::new(Vec::new()));
    app.projekt_mut()
        .unwrap()
        .zusaetze
        .push(Box::new(Zaehler(aufrufe.clone())));
    senden(&mut app, Message::ZeileWaehlen(Some(0)));
    insp(&mut app, N::Reiter(InspektorReiter::Notiz));
    {
        let mut u = ui(&app);
        u.click("Zeile darunter").expect("Knopf im Reiter Notiz");
        let n: Vec<Message> = u.into_messages().collect();
        assert!(
            n.iter().any(|m| matches!(m, Message::ZeileDarunter)),
            "{n:?}"
        );
    }
    senden(&mut app, Message::ZeileDarunter);
    let s = &offen(&app).seite;
    assert_eq!(s.zeilen_anzahl(), 13);
    assert_eq!(s.zeile(1).unwrap()["text"], json!(""));
    assert_eq!(s.zeile(1).unwrap()["n"], json!(2));
    assert_eq!(s.zeile(2).unwrap()["n"], json!(3));
    assert_eq!(
        s.doc()["summen"][0]["zeile"],
        json!(3),
        "Summen-Verweis mitgezogen"
    );
    assert_eq!(s.doc()["eintraege"][2]["zeilen"], json!([1, 3]));
    let a = aufrufe.lock().unwrap();
    assert_eq!(a.len(), 1, "Hook einmal aufgerufen");
    assert_eq!(a[0].get(&1), Some(&1));
    assert_eq!(a[0].get(&2), Some(&3));
    assert_eq!(a[0].get(&12), Some(&13));
    drop(a);
    // Zeile löschen (die neue, leere: ohne Rückfrage) nummeriert zurück.
    senden(&mut app, Message::ZeileLoeschen);
    assert_eq!(offen(&app).seite.zeilen_anzahl(), 12);
    assert_eq!(offen(&app).seite.doc()["summen"][0]["zeile"], json!(2));
    assert_eq!(aufrufe.lock().unwrap().len(), 2);
}

#[test]
fn notiz_und_lage() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    senden(&mut app, Message::ZeileWaehlen(Some(4)));
    insp(&mut app, N::Reiter(InspektorReiter::Notiz));
    assert!(ui(&app).find("Zeile darunter beschnitten").is_ok());
    insp(&mut app, N::NotizGeaendert("Rand fehlt".into()));
    assert_eq!(zeile(&app, 4)["notiz"], json!("Rand fehlt"));
    // Leer: wie die Web-App `null`.
    insp(&mut app, N::NotizGeaendert(String::new()));
    assert_eq!(zeile(&app, 4)["notiz"], Value::Null);
    // Lage: Zeilenmitte und Anfang einer Stelle.
    senden(&mut app, Message::ZeileWaehlen(Some(2)));
    insp(&mut app, N::ZeileY("0.27".into()));
    assert_eq!(zeile(&app, 2)["y"], json!(0.27));
    insp(&mut app, N::ZeileY("0.".into()));
    assert_eq!(zeile(&app, 2)["y"], json!(0.0));
    insp(&mut app, N::ZeileY("x".into()));
    assert_eq!(zeile(&app, 2)["y"], json!(0.0), "keine Zahl: nichts");
    insp(&mut app, N::StelleX(0, "0.09".into()));
    assert_eq!(zeile(&app, 2)["unsicher"][0]["x"], json!(0.09));
}

#[test]
fn quelltext_auswahl_unsicher() {
    let (_d, mut app) = frei(&json!({"zeilen": [{"n": 1, "y": 0.1, "text": "Anna Muster"}]}));
    senden(&mut app, Message::ZeileWaehlen(Some(0)));
    insp(&mut app, N::Reiter(InspektorReiter::Notiz));
    insp(&mut app, N::QuelltextUmschalten);
    assert!(app.projekt().unwrap().quelltext_offen, "je Projekt gemerkt");
    // „Muster“ im Quelltext markieren, dann „Auswahl unsicher“.
    use iced::widget::text_editor::{Action, Edit, Motion};
    insp(&mut app, N::Quelltext(Action::Move(Motion::DocumentEnd)));
    for _ in 0..6 {
        insp(&mut app, N::Quelltext(Action::Select(Motion::Left)));
    }
    insp(&mut app, N::AuswahlUnsicher);
    let z = zeile(&app, 0);
    assert_eq!(z["text"], json!("Anna [?Muster]"));
    assert_eq!(z["unsicher"][0]["pruefer"], json!(true));
    assert_eq!(z["unsicher"][0]["maschine"], json!(false));
    assert_eq!(z["unsicher"][0]["grund"], json!("Prüfer: unsicher"));
    // Tippen im Quelltext ändert die Zeile; halb getippte Auszeichnung erst, wenn sie
    // vollständig ist.
    insp(&mut app, N::Quelltext(Action::Move(Motion::DocumentEnd)));
    let tippe = |app: &mut App, s: &str| {
        for c in s.chars() {
            insp(app, N::Quelltext(Action::Edit(Edit::Insert(c))));
        }
    };
    tippe(&mut app, " [-x");
    assert_eq!(
        text(&app, 0),
        "Anna [?Muster] ",
        "„[-x“ halb getippt: noch nicht"
    );
    tippe(&mut app, "-]");
    assert_eq!(text(&app, 0), "Anna [?Muster] [-x-]", "{:?}", app.meldung);
}

// ---------- Seite ----------

#[test]
fn stopps_aus_text_test() {
    use inspektor_seite::stopps_aus_text as aus;
    assert_eq!(aus("0.63, 0.40"), vec![0.4, 0.63]);
    assert_eq!(aus("0.5;0.2  1.5 abc 0.7x"), vec![0.2, 0.5, 0.7]);
    assert!(aus("").is_empty());
}

#[test]
fn stopps_aus_text() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    senden(&mut app, Message::ZeileWaehlen(None));
    assert_eq!(titel(&app), ["Seite"]);
    insp(&mut app, N::StoppsGeaendert("0.63, 0.40".into()));
    assert_eq!(offen(&app).seite.doc()["tabstopps"], json!([0.4, 0.63]));
    insp(&mut app, N::StoppsGeaendert(String::new()));
    assert!(
        offen(&app).seite.doc().get("tabstopps").is_none(),
        "Feld entfernt"
    );
    insp(
        &mut app,
        N::SeitenFeld(SeitenFeld::Ueberschrift, "Taufen Februar".into()),
    );
    insp(&mut app, N::SeitenFeld(SeitenFeld::Seitentyp, "B".into()));
    let d = offen(&app).seite.doc();
    assert_eq!(d["seite_kopf"], json!("Taufen Februar"));
    assert_eq!(d["seitentyp"], json!("B"));
    let mut u = ui(&app);
    assert!(u.find("1. Ist die Hausnummer 7 oder 1?").is_ok(), "Fragen");
}

// ---------- Erklärungen ----------

#[test]
fn erklaerungen_nur_tooltip() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    stelle(&mut app, 2, 0);
    insp(&mut app, N::DetailsUmschalten);
    insp(&mut app, N::MenueUmschalten);
    {
        let mut u = ui(&app);
        for sichtbar in [
            "Übernehmen",
            "Unsicher lassen",
            "⋯",
            "falsch gelesen",
            "Details",
        ] {
            assert!(u.find(sichtbar).is_ok(), "{sichtbar}");
        }
        for tipp in inspektor_unsicher::TIPPS {
            assert!(u.find(tipp.t()).is_err(), "nur Tooltip: {tipp}");
        }
    }
    insp(&mut app, N::Reiter(InspektorReiter::Notiz));
    insp(&mut app, N::LageUmschalten);
    {
        let mut u = ui(&app);
        assert!(u.find("Zeile löschen").is_ok());
        assert!(u.find("Ersetzen in Zeilen …").is_ok());
        for tipp in inspektor_notiz::TIPPS {
            assert!(u.find(tipp.t()).is_err(), "nur Tooltip: {tipp}");
        }
    }
    senden(&mut app, Message::ZeileWaehlen(None));
    let mut u = ui(&app);
    assert!(u.find("Spaltenanfänge").is_ok());
    for tipp in inspektor_seite::TIPPS {
        assert!(u.find(tipp.t()).is_err(), "nur Tooltip: {tipp}");
    }
}

/// Nach dem Übernehmen geht „Nächste →“ in derselben Zeile weiter.
#[test]
fn naechste_bleibt_in_der_zeile() {
    let u = |s: &str| json!({"stelle": s, "x": 0.3, "lesarten": [s[2..s.len() - 1].to_string()], "zeichen": null, "grund": ""});
    let (_d, mut app) = frei(&json!({"zeilen": [
        {"n": 1, "y": 0.1, "text": "[?Anna] [?Muster]", "unsicher": [u("[?Anna]"), u("[?Muster]")]},
        {"n": 2, "y": 0.2, "text": "[?Zellingen]", "unsicher": [u("[?Zellingen]")]}
    ]}));
    insp(&mut app, N::ZuPruefenKlick);
    assert_eq!(
        (offen(&app).auswahl, offen(&app).stelle),
        (Some(0), Some(0))
    );
    insp(&mut app, N::EigeneUebernehmen);
    assert_eq!(text(&app, 0), "Anna [?Muster]");
    insp(&mut app, N::ZuPruefenKlick);
    assert_eq!(
        (offen(&app).auswahl, offen(&app).stelle),
        (Some(0), Some(0))
    );
    insp(&mut app, N::ZuPruefenKlick);
    assert_eq!(
        (offen(&app).auswahl, offen(&app).stelle),
        (Some(1), Some(0))
    );
    // Nur eine Seite: rundum.
    insp(&mut app, N::ZuPruefenKlick);
    assert_eq!(
        (offen(&app).auswahl, offen(&app).stelle),
        (Some(0), Some(0))
    );
}

// ---------- Fix-Runde 1: Quelltext ----------

/// Merkt die Wortpaare an `nach_wortaenderung`.
#[derive(Debug)]
struct Woerter(Arc<Mutex<Vec<(String, String)>>>);

impl Zusatz for Woerter {
    fn id(&self) -> ZusatzId {
        ZusatzId::Hausgeschichte
    }
    fn name(&self) -> &'static str {
        "Wörter"
    }
    fn update(&mut self, _n: ZusatzNachricht, _k: &mut KontextMut<'_>) -> Task<Message> {
        Task::none()
    }
    fn nach_wortaenderung(&mut self, _k: &mut KontextMut<'_>, alt: &str, neu: &str) {
        self.0.lock().unwrap().push((alt.into(), neu.into()));
    }
}

/// Quelltext der gewählten Zeile öffnen (Reiter Notiz).
fn quelltext_auf(app: &mut App) {
    insp(app, N::Reiter(InspektorReiter::Notiz));
    insp(app, N::QuelltextUmschalten);
    assert!(app.projekt().unwrap().quelltext_offen);
}

fn quelltext_tippen(app: &mut App, s: &str) {
    use iced::widget::text_editor::{Action, Edit, Motion};
    insp(app, N::Quelltext(Action::Move(Motion::DocumentEnd)));
    for c in s.chars() {
        insp(app, N::Quelltext(Action::Edit(Edit::Insert(c))));
    }
}

fn meldung(app: &App) -> String {
    app.meldung
        .as_ref()
        .map(|m| m.text.clone())
        .unwrap_or_default()
}

/// Wichtig 1: Ein Zeilenwechsel bei offenem Quelltext ohne Tippen ändert nichts.
#[test]
fn quelltext_zeilenwechsel_ohne_tippen_aendert_nichts() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    senden(&mut app, Message::ZeileWaehlen(Some(2)));
    quelltext_auf(&mut app);
    app.meldung = None;
    for i in [3, 4, 2, 6] {
        senden(&mut app, Message::ZeileWaehlen(Some(i)));
    }
    assert!(!offen(&app).geaendert, "Seite unverändert");
    assert_eq!(
        app.projekt().unwrap().rueckgaengig_text(),
        None,
        "kein Schritt"
    );
    assert_eq!(meldung(&app), "", "keine Meldung");
}

/// Wichtig 1: Eine Änderung auf der Spiegelseite meldet ihr Wortpaar genau einmal, auch
/// wenn der Quelltext der Zeile offen ist und die Zeile danach wechselt.
#[test]
fn spiegelseite_wortpaar_nur_einmal() {
    let (_d, mut app) = frei(&json!({"zeilen": [
        {"n": 1, "y": 0.1, "x0": 0.1, "x1": 0.9, "text": "Anna Mülle"},
        {"n": 2, "y": 0.2, "x0": 0.1, "x1": 0.9, "text": "Zellingen"}
    ]}));
    let paare = Arc::new(Mutex::new(Vec::new()));
    app.projekt_mut()
        .unwrap()
        .zusaetze
        .push(Box::new(Woerter(paare.clone())));
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Abschreiben));
    insp(&mut app, N::Umschalten);
    quelltext_auf(&mut app);
    // Abschreiben: die Schreibmarke steht am Ende von „Anna Mülle“.
    use lesepult_app::spiegelseite::SpiegelNachricht as S;
    senden(&mut app, Message::Spiegel(S::Tippen("r".into())));
    senden(
        &mut app,
        Message::Spiegel(S::Pause(
            std::time::Instant::now() + std::time::Duration::from_millis(1100),
        )),
    );
    assert_eq!(text(&app, 0), "Anna Müller");
    senden(&mut app, Message::ZeileWaehlen(Some(1)));
    senden(&mut app, Message::ZeileWaehlen(Some(0)));
    senden(&mut app, Message::ZeileWaehlen(Some(1)));
    assert_eq!(
        *paare.lock().unwrap(),
        [("Mülle".to_string(), "Müller".to_string())],
        "genau einmal"
    );
}

/// Wichtig 1: Ein im Quelltext geändertes Wort geht einmal an die Zusätze, wenn die Zeile
/// wechselt.
#[test]
fn quelltext_wortpaar_beim_zeilenwechsel() {
    let (_d, mut app) = frei(&json!({"zeilen": [
        {"n": 1, "y": 0.1, "text": "Anna Mülle"},
        {"n": 2, "y": 0.2, "text": "Zellingen"}
    ]}));
    let paare = Arc::new(Mutex::new(Vec::new()));
    app.projekt_mut()
        .unwrap()
        .zusaetze
        .push(Box::new(Woerter(paare.clone())));
    senden(&mut app, Message::ZeileWaehlen(Some(0)));
    quelltext_auf(&mut app);
    quelltext_tippen(&mut app, "r");
    assert_eq!(text(&app, 0), "Anna Müller");
    senden(&mut app, Message::ZeileWaehlen(Some(1)));
    senden(&mut app, Message::ZeileWaehlen(Some(0)));
    senden(&mut app, Message::ZeileWaehlen(Some(1)));
    assert_eq!(
        *paare.lock().unwrap(),
        [("Mülle".to_string(), "Müller".to_string())]
    );
}

/// R79: Ein Quelltext mit ungespeichertem Text überschreibt nie eine neuere Änderung der
/// Zeile.
#[test]
fn veralteter_quelltext_ueberschreibt_nicht() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    senden(&mut app, Message::ZeileWaehlen(Some(2)));
    quelltext_auf(&mut app);
    quelltext_tippen(&mut app, " [-x"); // „[-x“ wartet im Feld
    insp(&mut app, N::StelleWaehlen(0));
    insp(&mut app, N::LesartUebernehmen(1));
    assert!(text(&app, 2).starts_with("ehel. "), "{}", text(&app, 2));
    assert!(
        meldung(&app).contains("inzwischen geändert"),
        "{}",
        meldung(&app)
    );
    quelltext_tippen(&mut app, "-]");
    assert!(
        text(&app, 2).starts_with("ehel. "),
        "Lesart nicht zurückgedreht: {}",
        text(&app, 2)
    );
    assert!(!text(&app, 2).contains("[?unehel.]"));
    assert!(
        meldung(&app).contains("inzwischen geändert"),
        "{}",
        meldung(&app)
    );
    // „Neu laden“ nimmt die Zeile der Seite; danach geht Tippen wieder.
    let tab = app.projekt().unwrap().id;
    insp(&mut app, N::QuelltextVerwerfen(tab));
    quelltext_tippen(&mut app, "!");
    assert!(
        text(&app, 2).starts_with("ehel. ") && text(&app, 2).ends_with('!'),
        "{}",
        text(&app, 2)
    );
}

/// Wichtig 2: Halb Getipptes im Quelltext geht beim Verlassen der Seite nicht still
/// verloren: Blättern, „Nächste →“ auf eine andere Seite und Tab schließen bleiben stehen,
/// mit Meldung samt Text; „Verwerfen“ gibt den Weg frei.
#[test]
fn unfertiger_quelltext_haelt_seitenwechsel_auf() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    // letzte Stelle der Seite: „6. Probezeile [?] Maria Probe“
    stelle(&mut app, 5, 0);
    quelltext_auf(&mut app);
    quelltext_tippen(&mut app, " [-x");
    let tab = app.projekt().unwrap().id;
    // Blättern
    senden(&mut app, Message::Blaettern(1));
    assert_eq!(offen(&app).rel, SAM_9001, "Blättern bleibt");
    assert!(meldung(&app).contains("[-x"), "{}", meldung(&app));
    // „Nächste →“ auf die nächste Seite
    app.meldung = None;
    insp(&mut app, N::ZuPruefenKlick);
    assert_eq!(offen(&app).rel, SAM_9001, "„Nächste →“ bleibt");
    assert!(meldung(&app).contains("[-x"), "{}", meldung(&app));
    // Tab schließen
    app.meldung = None;
    let i = app.aktiv;
    senden(&mut app, Message::TabSchliessen(i));
    assert_eq!(app.tabs.len(), 2, "Tab bleibt");
    assert!(meldung(&app).contains("[-x"), "{}", meldung(&app));
    // Verwerfen, dann geht es weiter.
    insp(&mut app, N::QuelltextVerwerfen(tab));
    insp(&mut app, N::ZuPruefenKlick);
    assert_eq!(offen(&app).rel, SAM_9010, "{:?}", app.meldung);
}

// ---------- Bildschirmfoto ----------

/// Bildschirmfoto von Prüfen mit dem Inspektor (Reiter Unsicher an einer gewählten Stelle;
/// kein Test der Funktion): `INSPEKTOR_BILD=<pfad.png> cargo test -p lesepult-app --test
/// inspektor bildschirmfoto_inspektor -- --ignored`.
#[test]
#[ignore]
fn bildschirmfoto_inspektor() {
    use std::borrow::Cow;
    let (_d, _a, mut app, _, arbeit) = app_mit_dickert();
    gemeinsam::testfoto(
        &arbeit.join("_bilder/VI/SAM_9001.jpg"),
        1350,
        1800,
        [236, 230, 214],
    );
    oeffnen(&mut app, SAM_9001);
    senden(
        &mut app,
        Message::FensterGroesse(iced::Size::new(1440.0, 900.0)),
    );
    senden(&mut app, Message::FotoFeld(iced::Size::new(520.0, 760.0)));
    senden(&mut app, Message::FotoEinpassen);
    stelle(&mut app, 2, 0);
    insp(&mut app, N::DetailsUmschalten);
    let settings = iced::Settings {
        fonts: gestalt::stil::SCHRIFTEN
            .iter()
            .map(|f| Cow::Borrowed(*f))
            .collect(),
        default_font: gestalt::stil::SANS,
        antialiasing: true,
        ..Default::default()
    };
    let ziel = std::env::var("INSPEKTOR_BILD").map_or_else(
        |_| {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/bildschirmfotos/inspektor.png")
        },
        std::path::PathBuf::from,
    );
    std::fs::create_dir_all(ziel.parent().unwrap()).unwrap();
    let mut ui =
        iced_test::simulator::Simulator::with_size(settings, gemeinsam::FENSTER, app.view());
    let _ = ui.snapshot(&iced::Theme::Light).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(500));
    let bild = ui.snapshot(&iced::Theme::Light).unwrap();
    let _ = std::fs::remove_file(&ziel);
    let _ = bild.matches_image(ziel.with_extension(""));
}

/// Schluss-Review F-I5: Ein Zeilenwechsel auf derselben Seite lässt unfertigen Quelltext
/// nicht fallen: die Wahl bleibt bei seiner Zeile, die Meldung bietet „Verwerfen“.
#[test]
fn unfertiger_quelltext_haelt_zeilenwechsel_auf() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    stelle(&mut app, 5, 0);
    quelltext_auf(&mut app);
    quelltext_tippen(&mut app, " [-x");
    let tab = app.projekt().unwrap().id;
    senden(&mut app, Message::ZeileWaehlen(Some(1)));
    assert_eq!(offen(&app).auswahl, Some(5), "die Wahl bleibt");
    assert!(meldung(&app).contains("[-x"), "{}", meldung(&app));
    let q = offen(&app)
        .inspektor_zustand
        .quelltext
        .as_ref()
        .expect("Puffer bleibt");
    assert!(q.inhalt.text().contains("[-x"));
    insp(&mut app, N::QuelltextVerwerfen(tab));
    senden(&mut app, Message::ZeileWaehlen(Some(1)));
    assert_eq!(offen(&app).auswahl, Some(1));
}
