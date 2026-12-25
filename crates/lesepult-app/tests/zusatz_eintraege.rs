//! Task 31: Zusatz Einträge. Alle Seiten sind erfunden (Dickert-Kopie und freie Projekte
//! unter `tempfile`).

mod gemeinsam;

use gemeinsam::{app_mit_dickert, leere_app, senden, ui};
use lesepult_app::app::{App, Message, Workspace};
use lesepult_app::inspektor::{InspektorNachricht as N, InspektorReiter};
use lesepult_app::pruefen::OffeneSeite;
use lesepult_app::zusaetze::ZusatzNachricht;
use lesepult_app::zusaetze::eintraege::{
    self as ein, EintragFeld as F, Nachricht as E, PersonFeld as P, personen_nachziehen,
    summe_stimmt, zeilen_aus_text,
};
use lesepult_app::zusaetze::kontext::Kontext;
use lesepult_kern::seite::Seite;
use lesepult_kern::zusatz::ZusatzId;
use serde_json::{Value, json};

const SAM_9001: &str = "VI/SAM_9001.json";

fn offen(app: &App) -> &OffeneSeite {
    app.projekt().unwrap().offen.as_ref().expect("Seite offen")
}

fn oeffnen(app: &mut App, rel: &str) {
    senden(app, Message::SeiteOeffnen(rel.into()));
    assert_eq!(offen(app).rel, rel, "{:?}", app.meldung);
}

fn eintraege(app: &App) -> Value {
    offen(app).seite.doc()["eintraege"].clone()
}

fn e(app: &mut App, n: E) {
    senden(app, Message::Zusatz(ZusatzNachricht::Eintraege(n)));
}

fn reiter(app: &mut App) {
    senden(
        app,
        Message::Inspektor(N::Reiter(InspektorReiter::Zusatz(ZusatzId::Eintraege))),
    );
}

fn meldung(app: &App) -> String {
    app.meldung
        .as_ref()
        .map(|m| m.text.clone())
        .unwrap_or_default()
}

/// Freies Projekt mit Zusatz Einträge und einer Seite.
fn frei(seite: &Value) -> (tempfile::TempDir, App) {
    let (dir, mut app) = leere_app();
    let ordner = dir.path().join("Matrikel");
    std::fs::create_dir_all(&ordner).unwrap();
    std::fs::write(
        ordner.join("projekt.json"),
        r#"{"muster": "frei", "zusaetze": ["eintraege"]}"#,
    )
    .unwrap();
    std::fs::write(ordner.join("S1.json"), seite.to_string()).unwrap();
    senden(&mut app, Message::OeffnenGewaehlt(Some(ordner)));
    oeffnen(&mut app, "S1.json");
    (dir, app)
}

#[test]
fn eintrag_feld_aendern() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    senden(&mut app, Message::ZeileWaehlen(Some(2)));
    reiter(&mut app);
    {
        let mut u = ui(&app);
        assert!(u.find("Nr. 1").is_ok(), "Eintrag der Zeile 3");
        assert!(u.find("Nr. 2").is_err(), "Eintrag der Zeile 4 nicht");
        for t in [
            "Datum",
            "Haus",
            "Alter",
            "Ursache",
            "Bemerkung",
            "Zeilen",
            "Rolle",
            "Vorname",
        ] {
            assert!(u.find(t).is_ok(), "{t}");
        }
        assert!(u.find("Person hinzufügen").is_ok());
        assert!(u.find(ein::ZEILEN_TIPP).is_err(), "nur Tooltip");
    }
    let vorher = offen(&app).seite.clone();
    e(&mut app, E::Feld(0, F::Datum, "1878-01-04".into()));
    e(&mut app, E::Feld(0, F::Haus, String::new()));
    e(&mut app, E::Feld(0, F::Art, "Tod".into()));
    let x = &eintraege(&app)[0];
    assert_eq!(x["datum"], json!("1878-01-04"));
    assert_eq!(x["hausnummer"], Value::Null, "leer wird null");
    assert_eq!(x["art"], json!("Tod"));
    // Zeilen als Zahlenliste; „3, “ bleibt beim Tippen stehen.
    e(&mut app, E::Feld(0, F::Zeilen, "3, ".into()));
    assert_eq!(eintraege(&app)[0]["zeilen"], json!([3]));
    {
        let mut u = ui(&app);
        assert!(u.find("3, ").is_ok(), "Eingabe bleibt");
    }
    assert_eq!(
        zeilen_aus_text("3; 4  x 5.5,"),
        [json!(3), json!(4), json!(5.5)],
        "was keine Zahl ist, fällt weg"
    );
    e(&mut app, E::Feld(0, F::Zeilen, "3, 4".into()));
    assert_eq!(eintraege(&app)[0]["zeilen"], json!([3, 4]));
    // Auch ohne die Zeile bleibt der Eintrag beim Umtippen im Reiter.
    e(&mut app, E::Feld(0, F::Zeilen, String::new()));
    assert_eq!(eintraege(&app)[0]["zeilen"], json!([]));
    assert!(ui(&app).find("Nr. 1").is_ok());
    e(&mut app, E::Feld(0, F::Zeilen, "3".into()));
    // Unbekannte Felder bleiben, die Schlüsselreihenfolge auch.
    let d = offen(&app).seite.doc();
    assert_eq!(d["zukunft"], vorher.doc()["zukunft"]);
    let vorher_schluessel: Vec<String> = vorher.doc()["eintraege"][0]
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    let jetzt_schluessel: Vec<String> = eintraege(&app)[0]
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    assert_eq!(jetzt_schluessel, vorher_schluessel);
    // Rückgängig nimmt alles zurück.
    for _ in 0..10 {
        senden(&mut app, Message::Rueckgaengig);
    }
    assert_eq!(offen(&app).seite, vorher);
}

#[test]
fn person_leeres_feld_entfernt_schluessel() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    senden(&mut app, Message::ZeileWaehlen(Some(2)));
    // Mutter: {rolle, vorname, name, stand}
    e(&mut app, E::PersonFeld(0, 1, P::Stand, String::new()));
    assert_eq!(
        eintraege(&app)[0]["personen"][1],
        json!({"rolle": "Mutter", "vorname": "Anna", "name": "Muster"})
    );
    e(&mut app, E::PersonFeld(0, 1, P::Beruf, "Magd".into()));
    e(
        &mut app,
        E::PersonFeld(0, 1, P::Vorname, "Anna Maria".into()),
    );
    assert_eq!(
        eintraege(&app)[0]["personen"][1],
        json!({"rolle": "Mutter", "vorname": "Anna Maria", "name": "Muster", "beruf": "Magd"})
    );
    let keys: Vec<String> = eintraege(&app)[0]["personen"][1]
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    assert_eq!(
        keys,
        ["rolle", "vorname", "name", "beruf"],
        "Reihenfolge bleibt"
    );
    e(&mut app, E::PersonNeu(0));
    assert_eq!(eintraege(&app)[0]["personen"][2], json!({"rolle": ""}));
    e(&mut app, E::PersonWeg(0, 0));
    let p = eintraege(&app)[0]["personen"].as_array().unwrap().clone();
    assert_eq!(p.len(), 2);
    assert_eq!(p[0]["rolle"], json!("Mutter"));
    // Ein Klick ist je ein Rückgängig-Schritt.
    senden(&mut app, Message::Rueckgaengig);
    assert_eq!(eintraege(&app)[0]["personen"].as_array().unwrap().len(), 3);
    senden(&mut app, Message::Rueckgaengig);
    assert_eq!(eintraege(&app)[0]["personen"].as_array().unwrap().len(), 2);
}

#[test]
fn eintrag_neu_einsortiert() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    // Das Werkzeug schickt `Neu`.
    let t = app.projekt().unwrap();
    let k = Kontext {
        projekt: &t.projekt,
        seite: t.offen.as_ref(),
        workspace: t.workspace,
    };
    let w = t
        .zusaetze
        .iter()
        .find(|z| z.id() == ZusatzId::Eintraege)
        .unwrap()
        .werkzeuge(&k);
    assert!(matches!(
        w[0].nachricht,
        Some(Message::Zusatz(ZusatzNachricht::Eintraege(E::Neu)))
    ));
    // Ohne gewählte Zeile: Meldung, nichts geändert.
    senden(&mut app, Message::ZeileWaehlen(None));
    let vorher = offen(&app).seite.clone();
    e(&mut app, E::Neu);
    assert_eq!(offen(&app).seite, vorher);
    assert_eq!(meldung(&app), ein::ERST_ZEILE);
    // Zeile 3: vor Eintrag 2 (kleinste Zeile 4) einsortiert.
    senden(&mut app, Message::ZeileWaehlen(Some(2)));
    e(&mut app, E::Neu);
    let l = eintraege(&app);
    assert_eq!(l.as_array().unwrap().len(), 4);
    assert_eq!(
        l[1],
        json!({"nr": 4, "art": "Tod", "zeilen": [3], "datum": null, "hausnummer": null,
               "personen": [{"rolle": "verstorben"}], "alter": null, "ursache": null, "bemerkung": null})
    );
    assert_eq!(l[2]["nr"], json!(2));
    // Letzte Zeile: ans Ende … außer vor Einträgen ohne Zeilen.
    senden(&mut app, Message::ZeileWaehlen(Some(11)));
    e(&mut app, E::Neu);
    let l = eintraege(&app);
    assert_eq!(l[4]["zeilen"], json!([12]));
    assert_eq!(l[4]["nr"], json!(5));
    let s = Seite::aus_bytes(
        json!({"zeilen": [{"n": 1}, {"n": 2}], "eintraege": [{"nr": "7", "zeilen": []}]})
            .to_string()
            .as_bytes(),
    );
    let mut s = s.unwrap();
    assert_eq!(
        ein::eintrag_neu(&mut s, 1),
        Some(0),
        "leere Zeilen: unendlich"
    );
    assert_eq!(s.doc()["eintraege"][0]["nr"], json!(8));

    // Löschen mit Rückfrage.
    senden(&mut app, Message::ZeileWaehlen(Some(3)));
    reiter(&mut app);
    let vorher = offen(&app).seite.clone();
    e(&mut app, E::LoeschenBestaetigt(2));
    assert_eq!(offen(&app).seite, vorher, "ohne Rückfrage nichts");
    e(&mut app, E::Loeschen(2));
    assert!(ui(&app).find("Eintrag 2 löschen?").is_ok());
    assert_eq!(offen(&app).seite, vorher, "die Rückfrage ändert nichts");
    e(&mut app, E::Loeschen(2));
    assert!(ui(&app).find("Eintrag 2 löschen?").is_err(), "Abbrechen");
    e(&mut app, E::Loeschen(2));
    e(&mut app, E::LoeschenBestaetigt(2));
    let l = eintraege(&app);
    assert_eq!(l.as_array().unwrap().len(), 4);
    assert!(l.as_array().unwrap().iter().all(|x| x["nr"] != json!(2)));
    senden(&mut app, Message::Rueckgaengig);
    assert_eq!(offen(&app).seite, vorher);
}

#[test]
fn summen_markiert_abweichung() {
    let su = |v: Value| v.as_object().unwrap().clone();
    assert!(summe_stimmt(&su(json!({"angegeben": 2, "gezaehlt": 2}))));
    assert!(summe_stimmt(&su(json!({"angegeben": null, "gezaehlt": 2}))));
    assert!(summe_stimmt(&su(json!({"gezaehlt": 2}))));
    assert!(!summe_stimmt(&su(json!({"angegeben": 5, "gezaehlt": 3}))));

    let (_d, mut app) = frei(&json!({"zeilen": [{"n": 1, "y": 0.2, "text": "Summa 5"}],
    "summen": [
        {"bezug": "1878-01", "art": "Monat", "zeile": 1, "angegeben": 2, "gezaehlt": 2},
        {"bezug": "1878", "art": "Jahr", "zeile": null, "angegeben": 5, "gezaehlt": 3}
    ]}));
    senden(&mut app, Message::ZeileWaehlen(None));
    let mut u = ui(&app);
    assert!(u.find("Summen").is_ok());
    assert!(u.find("2 ✓").is_ok());
    assert!(u.find("3 ≠").is_ok());
    assert!(u.find("Zeile 1").is_ok());
}

#[test]
fn wortaenderung_zieht_personen_nach() {
    // Rein: ganze Wörter, erste passende Variante, Felder des Eintrags bleiben.
    let mut s = Seite::aus_bytes(
        json!({"zeilen": [{"n": 1, "text": "Anna Müller"}, {"n": 2, "text": "x"}],
        "eintraege": [
            {"zeilen": [1], "bemerkung": "Mülle", "personen": [
                {"vorname": "Anna", "name": "Mülle"}, {"name": "Müllerin"}, {"name": "[?Mülle]"}]},
            {"zeilen": [2], "personen": [{"name": "Mülle"}]}
        ]})
        .to_string()
        .as_bytes(),
    )
    .unwrap();
    assert_eq!(personen_nachziehen(&mut s, 0, "Mülle", "Müller"), 2);
    let l = &s.doc()["eintraege"];
    assert_eq!(l[0]["personen"][0]["name"], json!("Müller"));
    assert_eq!(
        l[0]["personen"][1]["name"],
        json!("Müllerin"),
        "nur ganze Wörter"
    );
    assert_eq!(l[0]["personen"][2]["name"], json!("[?Müller]"));
    assert_eq!(
        l[0]["bemerkung"],
        json!("Mülle"),
        "Felder des Eintrags bleiben"
    );
    assert_eq!(l[1]["personen"][0]["name"], json!("Mülle"), "andere Zeile");
    let mut s2 = s.clone();
    assert_eq!(personen_nachziehen(&mut s2, 0, "[?Bauer]", "Häcker"), 0);
    let mut s3 = Seite::aus_bytes(
        json!({"zeilen": [{"n": 1}], "eintraege": [{"zeilen": [1], "personen": [{"beruf": "[?Bauer]"}]}]})
            .to_string()
            .as_bytes(),
    )
    .unwrap();
    assert_eq!(personen_nachziehen(&mut s3, 0, "[?Bauer]", "Häcker"), 1);
    assert_eq!(
        s3.doc()["eintraege"][0]["personen"][0]["beruf"],
        json!("Häcker")
    );

    // Über die App: Tippen auf der Spiegelseite, die Zeilensitzung endet (R81).
    let (_d, mut app) = frei(&json!({"zeilen": [
        {"n": 1, "y": 0.1, "x0": 0.1, "x1": 0.9, "text": "Anna Mülle"},
        {"n": 2, "y": 0.2, "x0": 0.1, "x1": 0.9, "text": "Zellingen"}],
        "eintraege": [{"nr": 1, "zeilen": [1], "bemerkung": "Mülle", "personen": [
            {"vorname": "Anna", "name": "Mülle"}, {"name": "Müllerin"}]}]}));
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Abschreiben));
    use lesepult_app::spiegelseite::SpiegelNachricht as S;
    senden(&mut app, Message::Spiegel(S::Tippen("r".into())));
    senden(
        &mut app,
        Message::Spiegel(S::Pause(
            std::time::Instant::now() + std::time::Duration::from_millis(1100),
        )),
    );
    // Die Pause allein zieht nichts nach (kein halbes Wort, R81).
    assert_eq!(eintraege(&app)[0]["personen"][0]["name"], json!("Mülle"));
    senden(&mut app, Message::ZeileWaehlen(Some(1)));
    let l = eintraege(&app);
    assert_eq!(
        offen(&app).seite.zeile(0).unwrap()["text"],
        json!("Anna Müller")
    );
    assert_eq!(l[0]["personen"][0]["name"], json!("Müller"));
    assert_eq!(l[0]["personen"][1]["name"], json!("Müllerin"));
    assert_eq!(l[0]["bemerkung"], json!("Mülle"));
}

/// Task 27: Der Kern zieht beim Neunummerieren die Zeilenverweise mit; der Zusatz
/// Einträge tut es nicht noch einmal (genau eine Verschiebung).
#[test]
fn neunummerierung_zieht_verweise_genau_einmal() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    assert!(
        app.projekt()
            .unwrap()
            .zusaetze
            .iter()
            .any(|z| z.id() == ZusatzId::Eintraege)
    );
    senden(&mut app, Message::ZeileWaehlen(Some(0)));
    senden(&mut app, Message::ZeileDarunter);
    let l = eintraege(&app);
    assert_eq!(l[0]["zeilen"], json!([4]), "3 → 4, nicht 5");
    assert_eq!(l[1]["zeilen"], json!([5]));
    assert_eq!(l[2]["zeilen"], json!([1, 3]));
    assert_eq!(offen(&app).seite.doc()["summen"][0]["zeile"], json!(3));
    // Verschieben (Alt+↓) ebenso genau einmal.
    senden(&mut app, Message::ZeileWaehlen(Some(2)));
    senden(&mut app, Message::ZeileNachUnten);
    let l = eintraege(&app);
    assert_eq!(l[2]["zeilen"], json!([1, 4]));
    assert_eq!(l[0]["zeilen"], json!([3]));
    // Löschen der leeren Zeile nummeriert zurück.
    senden(&mut app, Message::ZeileWaehlen(Some(1)));
    senden(&mut app, Message::ZeileLoeschen);
    let l = eintraege(&app);
    assert_eq!(l[2]["zeilen"], json!([1, 3]));
    assert_eq!(l[0]["zeilen"], json!([2]));
}
