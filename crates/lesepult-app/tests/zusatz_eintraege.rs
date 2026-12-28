//! Task 31: Zusatz Einträge. Alle Seiten sind erfunden (Dickert-Kopie und freie Projekte
//! unter `tempfile`).

mod gemeinsam;

use gemeinsam::{app_mit_dickert, leere_app, senden, ui};
use iced::Event;
use iced::keyboard::{self, Key, Modifiers, key::Named};
use lesepult_app::app::{App, Message, Workspace};
use lesepult_app::inspektor::{InspektorNachricht as N, InspektorReiter};
use lesepult_app::pruefen::OffeneSeite;
use lesepult_app::spiegelseite::SpiegelNachricht;
use lesepult_app::spiegelseite::bearbeiten::menue_uebernehmen;
use lesepult_app::spiegelseite::treffer::Klick;
use lesepult_app::zusaetze::ZusatzNachricht;
use lesepult_app::zusaetze::eintraege::{
    self as ein, Nachricht as E, Ort, Vorgabe, personen_nachziehen, summe_stimmt, zeilen_aus_text,
};
use lesepult_app::zusaetze::kontext::Kontext;
use lesepult_app::zusaetze::uebernehmen::{Teil, Ziel, feldtext};
use lesepult_kern::schreibmarke::Marke;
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

fn feld(e: usize, f: &str, t: String) -> E {
    E::Wert(e, Ort::Eintrag, f.into(), t)
}

fn pfeld(e: usize, p: usize, f: &str, t: String) -> E {
    E::Wert(e, Ort::Person(p), f.into(), t)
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
        assert!(u.find("Bemerkung").is_err(), "erst zugeklappt");
    }
    e(&mut app, E::Oeffnen(0, None));
    {
        let mut u = ui(&app);
        for t in ["Datum", "Haus", "+ Alter", "+ Ursache", "Zeilen"] {
            assert!(u.find(t).is_ok(), "{t}");
        }
        assert!(u.find("+ Person").is_ok());
        assert!(u.find(ein::ZEILEN_TIPP.t()).is_err(), "nur Tooltip");
    }
    let vorher = offen(&app).seite.clone();
    e(&mut app, feld(0, "datum", "1878-01-04".into()));
    e(&mut app, feld(0, "hausnummer", String::new()));
    e(&mut app, E::Art(0, "Tod".into()));
    let x = &eintraege(&app)[0];
    assert_eq!(x["datum"], json!("1878-01-04"));
    assert_eq!(x["hausnummer"], Value::Null, "leer wird null");
    assert_eq!(x["art"], json!("Tod"));
    // Zeilen als Zahlenliste; „3, “ bleibt beim Tippen stehen.
    e(&mut app, feld(0, "zeilen", "3, ".into()));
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
    e(&mut app, feld(0, "zeilen", "3, 4".into()));
    assert_eq!(eintraege(&app)[0]["zeilen"], json!([3, 4]));
    // Auch ohne die Zeile bleibt der Eintrag beim Umtippen im Reiter.
    e(&mut app, feld(0, "zeilen", String::new()));
    assert_eq!(eintraege(&app)[0]["zeilen"], json!([]));
    assert!(ui(&app).find("Nr. 1").is_ok());
    e(&mut app, feld(0, "zeilen", "3".into()));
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
    e(&mut app, pfeld(0, 1, "stand", String::new()));
    let mut mutter = eintraege(&app)[0]["personen"][1].clone();
    let id = mutter.as_object_mut().unwrap().remove("id").expect("id");
    assert_eq!(
        mutter,
        json!({"rolle": "Mutter", "vorname": "Anna", "name": "Muster"})
    );
    e(&mut app, pfeld(0, 1, "beruf", "Magd".into()));
    e(&mut app, pfeld(0, 1, "vorname", "Anna Maria".into()));
    assert_eq!(
        eintraege(&app)[0]["personen"][1],
        json!({"id": id, "rolle": "Mutter", "vorname": "Anna Maria", "name": "Muster", "beruf": "Magd"})
    );
    let keys: Vec<String> = eintraege(&app)[0]["personen"][1]
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    assert_eq!(
        keys,
        ["id", "rolle", "vorname", "name", "beruf"],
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
    assert_eq!(meldung(&app), ein::ERST_ZEILE.t());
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
        ein::eintrag_neu(&mut s, 1, Vorgabe::default()),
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

// ---------- Eigene Eintragsarten ----------

use lesepult_kern::eintragsarten::{Arten, vorlagen};

/// Projekt, in dem es nur „Brandkataster“ und „Taufe“ gibt.
fn mit_brandkataster(seite: &Value) -> (tempfile::TempDir, App) {
    let (dir, mut app) = frei(seite);
    let daten = app.projekt().unwrap().projekt.daten.clone();
    let mut a = Arten::laden(&daten);
    a.arten = vorlagen()
        .into_iter()
        .filter(|a| ["Brandkataster", "Taufe"].contains(&a.name.as_str()))
        .collect();
    a.arten.reverse();
    a.speichern(&daten, "20261227-120000").unwrap();
    senden(&mut app, Message::ProjektPruefen);
    assert!(app.projekt().unwrap().projekt.arten.eigene());
    (dir, app)
}

fn zwei_zeilen() -> Value {
    json!({"zeilen": [
        {"n": 1, "y": 0.1, "text": "114 Joh. Muster, Häck., Wohnhaus 400 fl."},
        {"n": 2, "y": 0.2, "text": "31 Mich. Beispiel, Bauer"}]})
}

#[test]
fn eintrag_mit_eigener_art_ausfuellen() {
    let (_d, mut app) = mit_brandkataster(&zwei_zeilen());
    senden(&mut app, Message::ZeileWaehlen(Some(0)));
    reiter(&mut app);
    e(&mut app, E::Neu);
    let x = eintraege(&app)[0].clone();
    assert_eq!(x["art"], "Brandkataster", "die erste sichtbare Art");
    assert_eq!(x["personen"], json!([{"rolle": "Besitzer"}]));

    e(&mut app, E::Oeffnen(0, None));
    {
        let mut u = ui(&app);
        assert!(u.find("+ Hausnummer").is_ok() && u.find("+ Jahr").is_ok());
        assert!(u.find("+ Ursache").is_err(), "gehört nicht zur Art");
        assert!(u.find("+ Gebäude").is_ok(), "Liste");
    }
    e(&mut app, feld(0, "hausnummer", "114".into()));
    e(&mut app, E::ListeNeu(0, "l-gebaeude".into()));
    let ort = Ort::Zeile("l-gebaeude".into(), 0);
    e(
        &mut app,
        E::Wert(0, ort, "f-anschlag".into(), "400 fl.".into()),
    );
    let x = eintraege(&app)[0].clone();
    assert_eq!(x["hausnummer"], "114");
    assert_eq!(
        x["listen"],
        json!({"l-gebaeude": [{"werte": {"f-anschlag": "400 fl."}}]})
    );
    // Eine zweite Person in derselben Rolle: „danach“.
    e(&mut app, E::PersonNeu(0));
    ui(&app).find("Zur Person davor").expect("gleiche Rolle");
    e(&mut app, pfeld(0, 1, "folge", "danach".into()));
    e(&mut app, pfeld(0, 1, "vorname", "Gg.".into()));
    e(&mut app, E::PersonHoch(0, 1));
    assert_eq!(
        eintraege(&app)[0]["personen"],
        json!([{"rolle": "Besitzer", "vorname": "Gg."}, {"rolle": "Besitzer", "folge": "danach"}]),
        "„danach“ bleibt an der zweiten Stelle"
    );
    e(&mut app, E::PersonWeg(0, 0));
    assert_eq!(
        eintraege(&app)[0]["personen"],
        json!([{"rolle": "Besitzer"}])
    );
    e(&mut app, E::ListeWeg(0, "l-gebaeude".into(), 0));
    assert!(eintraege(&app)[0].get("listen").is_none());

    // Der nächste Eintrag folgt der Art davor.
    e(&mut app, E::Art(0, "Taufe".into()));
    senden(&mut app, Message::ZeileWaehlen(Some(1)));
    e(&mut app, E::Neu);
    let x = eintraege(&app)[1].clone();
    assert_eq!(
        (&x["art"], &x["personen"]),
        (&json!("Taufe"), &json!([{"rolle": "Täufling"}]))
    );
}

#[test]
fn andere_art_verliert_keine_angaben() {
    let mut s = zwei_zeilen();
    s["eintraege"] = json!([{"nr": 1, "art": "Brandkataster", "zeilen": [1],
        "personen": [{"rolle": "Besitzer", "vorname": "Joh."}],
        "listen": {"l-gebaeude": [{"werte": {"f-gebaeude": "Wohnhaus"}}]}}]);
    let (_d, mut app) = mit_brandkataster(&s);
    senden(&mut app, Message::ZeileWaehlen(Some(0)));
    reiter(&mut app);
    e(&mut app, E::Art(0, "Taufe".into()));
    let vorher = eintraege(&app);
    assert_eq!(
        vorher[0]["listen"]["l-gebaeude"][0]["werte"]["f-gebaeude"],
        "Wohnhaus"
    );
    ui(&app).find("Gebäude").expect("steht noch da");
    // Und umgekehrt: Was es im Brandkataster nicht gibt, steht unter „Weitere Angaben“.
    e(&mut app, feld(0, "alter", "2 Tage".into()));
    e(&mut app, E::Art(0, "Brandkataster".into()));
    e(&mut app, E::Oeffnen(0, None));
    let mut u = ui(&app);
    assert!(u.find("Weitere Angaben").is_ok() && u.find("Alter").is_ok());
}

#[test]
fn karte_ist_kurz_und_oeffnet_eine_person() {
    let (_d, mut app) = frei(
        &json!({"zeilen": [{"n": 1, "text": "x"}, {"n": 2, "text": "y"},
        {"n": 3, "text": "z"}], "eintraege": [{"nr": 1, "art": "Taufe", "datum": "1878-01-04",
        "hausnummer": "114", "zeilen": [1, 2, 3], "personen": [
            {"rolle": "Vater", "vorname": "Georg", "name": "Beispiel", "beruf": "Bauer"},
            {"rolle": "Patin", "vorname": "Eva", "name": "Probe", "herkunft": "Musterdorf"}]}]}),
    );
    senden(&mut app, Message::ZeileWaehlen(Some(0)));
    reiter(&mut app);
    {
        let mut u = ui(&app);
        for t in [
            "4. Januar 1878 · Haus 114",
            "Gehört zu den Zeilen 1 bis 3",
            "Georg Beispiel",
            "Bauer",
            "aus Musterdorf",
        ] {
            assert!(u.find(t).is_ok(), "{t}");
        }
        assert!(u.find("Vorname").is_err());
        u.click("Eva Probe").unwrap();
        let klick: Vec<Message> = u.into_messages().collect();
        for m in klick {
            senden(&mut app, m);
        }
    }
    let vorher = offen(&app).seite.clone();
    {
        let mut u = ui(&app);
        assert!(u.find("Vorname").is_ok() && u.find("+ Beruf").is_ok());
        assert!(u.find("Georg Beispiel").is_ok(), "die anderen bleiben kurz");
    }
    e(&mut app, E::Zeigen(0, Ort::Person(1), "beruf".into()));
    assert!(ui(&app).find("+ Beruf").is_err() && ui(&app).find("Beruf").is_ok());
    assert_eq!(offen(&app).seite, vorher, "Ansehen ändert nichts");
}

#[test]
fn kennungen_kommen_beim_nachziehen_nicht_dran() {
    let mut s = Seite::aus_bytes(
        json!({"zeilen": [{"n": 1}], "eintraege": [{"zeilen": [1], "personen": [
            {"id": "Muster", "name": "Muster", "werte": {"f-1": "Muster"}}]}]})
        .to_string()
        .as_bytes(),
    )
    .unwrap();
    assert_eq!(personen_nachziehen(&mut s, 0, "Muster", "Probe"), 2);
    assert_eq!(
        s.doc()["eintraege"][0]["personen"][0],
        json!({"id": "Muster", "name": "Probe", "werte": {"f-1": "Probe"}})
    );
}

/// Markiert `von..bis` (Zeile, Stelle) in der Spiegelseite und öffnet „Übernehmen als“.
fn markieren(app: &mut App, von: (usize, usize), bis: (usize, usize)) {
    for (ort, erweitern) in [(von, false), (bis, true)] {
        let klick = Klick::Marke {
            marke: Marke {
                zeile: ort.0,
                pos: ort.1,
            },
            stelle: None,
        };
        let n = SpiegelNachricht::Klick { klick, erweitern };
        senden(app, Message::Spiegel(n));
    }
    let n = SpiegelNachricht::Kontextmenue {
        ort: iced::Point::new(20.0, 20.0),
        marke: None,
    };
    senden(app, Message::Spiegel(n));
}

fn anbieten(app: &mut App) {
    senden(
        app,
        Message::Spiegel(SpiegelNachricht::UebernehmenAls(None)),
    );
}

/// Klickt in der Auswahl auf das Feld.
fn als(app: &mut App, ziel: Ziel, feld: &str, text: &str, zeilen: &[usize]) {
    e(
        app,
        E::Uebernehmen {
            ziel,
            feld: feld.into(),
            text: text.into(),
            zeilen: zeilen.into(),
        },
    );
}

#[test]
fn markierten_text_uebernehmen() {
    let seite = json!({"zeilen": [
        {"n": 1, "y": 0.1, "text": "Den 4ten Jänner 1878 ward Eva Muster ge-"},
        {"n": 2, "y": 0.2, "text": "tauft, Pathe Hans Probe, Müller"},
    ], "eintraege": []});
    let (_d, mut app) = frei(&seite);
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Pruefen));
    let vorher = offen(&app).seite.doc()["zeilen"].clone();

    // Ohne Eintrag entsteht einer; der Text steht schon in der Auswahl.
    markieren(&mut app, (0, 26), (0, 36));
    let tab = app.projekt().unwrap();
    let m = menue_uebernehmen(tab, offen(&app)).expect("Menüeintrag");
    assert_eq!(m.nachricht, Some(SpiegelNachricht::UebernehmenAls(None)));
    anbieten(&mut app);
    {
        let mut u = ui(&app);
        for t in ["„Eva Muster“", "Neue Person", "Vor- und Nachname", "Beruf"] {
            assert!(u.find(t).is_ok(), "{t}");
        }
        u.click("Vor- und Nachname").expect("anklickbar");
        let n: Vec<Message> = u.into_messages().collect();
        for n in n {
            senden(&mut app, n);
        }
    }
    let x = eintraege(&app)[0].clone();
    assert_eq!(x["zeilen"], json!([1]));
    assert_eq!(x["personen"][0]["vorname"], "Eva");
    assert_eq!(x["personen"][0]["name"], "Muster");
    assert!(offen(&app).spiegel.menue.is_none());
    assert_eq!(
        offen(&app).inspektor,
        InspektorReiter::Zusatz(ZusatzId::Eintraege)
    );

    // Zweite Person in der nächsten Zeile: Der Eintrag gehört danach auch zu ihr.
    let neu = Ziel {
        eintrag: Some(0),
        teil: Teil::PersonNeu,
    };
    als(&mut app, neu, "name", "Probe", &[1]);
    let x = eintraege(&app)[0].clone();
    assert_eq!(x["personen"][1]["name"], "Probe");
    assert_eq!(x["zeilen"], json!([1, 2]));
    let zum_eintrag = Ziel {
        eintrag: Some(0),
        teil: Teil::Eintrag,
    };
    als(&mut app, zum_eintrag, "datum", "Den 4ten Jänner 1878", &[0]);
    assert_eq!(eintraege(&app)[0]["datum"], "1878-01-04");

    // Zu einer Zeile gehören auch mehrere Einträge.
    let weiterer = Ziel {
        eintrag: None,
        teil: Teil::Person(0),
    };
    als(&mut app, weiterer, "vorname", "Hans", &[1]);
    assert_eq!(eintraege(&app).as_array().unwrap().len(), 2);
    markieren(&mut app, (1, 0), (1, 5));
    anbieten(&mut app);
    assert!(ui(&app).find("Neuer Eintrag").is_ok());

    assert_eq!(
        offen(&app).seite.doc()["zeilen"],
        vorher,
        "Abschrift bleibt"
    );
    for _ in 0..4 {
        senden(&mut app, Message::Rueckgaengig);
    }
    assert_eq!(eintraege(&app), json!([]));
}

/// Ein Tastendruck auf die ganze App; ihre Nachrichten gehen an die App.
fn druck(app: &mut App, key: Key, modifiers: Modifiers) {
    let ereignis = Event::Keyboard(keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key.clone(),
        physical_key: keyboard::key::Physical::Unidentified(
            keyboard::key::NativeCode::Unidentified,
        ),
        location: keyboard::Location::Standard,
        modifiers,
        text: match &key {
            Key::Character(c) => Some(c.clone()),
            _ => None,
        },
        repeat: false,
    });
    let mut u = ui(app);
    let _ = u.simulate([ereignis]);
    let n: Vec<Message> = u.into_messages().collect();
    for n in n {
        senden(app, n);
    }
}

fn zeichen(app: &mut App, c: &str) {
    druck(app, Key::Character(c.into()), Modifiers::empty());
}

#[test]
fn uebernehmen_nur_mit_tasten() {
    let seite = json!({"zeilen": [
        {"n": 1, "y": 0.1, "text": "Eva Muster und Hans Probe, Müller"},
    ], "eintraege": []});
    let (_d, mut app) = frei(&seite);
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Pruefen));
    let vorher = offen(&app).seite.doc()["zeilen"].clone();
    let k = |app: &mut App| druck(app, Key::Character("k".into()), Modifiers::COMMAND);

    // Strg+K öffnet die Auswahl zur Markierung, 0 ist „Vor- und Nachname“.
    markieren(&mut app, (0, 0), (0, 10));
    senden(&mut app, Message::Spiegel(SpiegelNachricht::MenueZu));
    k(&mut app);
    assert!(offen(&app).spiegel.uebernehmen.is_some());
    assert!(ui(&app).find("„Eva Muster“").is_ok());
    // Was nichts bedeutet, tut nichts, auch nicht im Text.
    zeichen(&mut app, "x");
    zeichen(&mut app, "9");
    assert!(offen(&app).spiegel.menue.is_some());
    zeichen(&mut app, "0");
    assert!(offen(&app).spiegel.menue.is_none());
    assert_eq!(eintraege(&app)[0]["personen"][0]["vorname"], "Eva");
    assert_eq!(eintraege(&app)[0]["personen"][0]["name"], "Muster");

    // P: neue Person, 1: Vorname. Ohne Markierung gilt das Wort an der Schreibmarke.
    markieren(&mut app, (0, 17), (0, 17));
    senden(&mut app, Message::Spiegel(SpiegelNachricht::MenueZu));
    k(&mut app);
    assert!(ui(&app).find("„Hans“").is_ok());
    zeichen(&mut app, "p");
    zeichen(&mut app, "1");
    assert_eq!(eintraege(&app)[0]["personen"][1]["vorname"], "Hans");

    // Danach ist diese Person das Ziel; ← geht zur Person davor.
    k(&mut app);
    druck(&mut app, Key::Named(Named::ArrowLeft), Modifiers::empty());
    let ziel = |app: &App| {
        let u = offen(app).spiegel.uebernehmen.clone().unwrap();
        u.ziel.unwrap()
    };
    assert_eq!(ziel(&app).teil, Teil::Person(0));
    // ↓ und E: ein neuer Eintrag.
    druck(&mut app, Key::Named(Named::ArrowDown), Modifiers::empty());
    assert_eq!(ziel(&app).eintrag, None);
    zeichen(&mut app, "e");
    zeichen(&mut app, "2");
    assert_eq!(eintraege(&app)[1]["personen"][0]["name"], "Hans");

    assert_eq!(offen(&app).seite.doc()["zeilen"], vorher);
}

#[test]
fn text_fuer_ein_feld() {
    assert_eq!(
        feldtext("_Müller_ und\nBauer,").unwrap(),
        "Müller und Bauer"
    );
    assert_eq!(feldtext("ge-\ntauft").unwrap(), "getauft");
    assert_eq!(feldtext("Muster-\nHof").unwrap(), "Muster- Hof");
    assert!(feldtext("Hans ⟨?⟩ Probe").is_err(), "Kurzschrift");
}

#[test]
fn neue_person_hat_die_felder_der_davor_leer() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    senden(&mut app, Message::ZeileWaehlen(Some(2)));
    reiter(&mut app);
    e(&mut app, E::PersonWeg(0, 1));
    e(&mut app, pfeld(0, 0, "beruf", "Müller".into()));
    e(&mut app, pfeld(0, 0, "herkunft", String::new()));
    let zahl = eintraege(&app)[0]["personen"].as_array().unwrap().len();
    // Nur die letzte Person zählt.
    e(&mut app, pfeld(0, zahl - 1, "beruf", "Magd".into()));
    e(&mut app, E::PersonNeu(0));
    let neu = eintraege(&app)[0]["personen"][zahl].clone();
    assert_eq!(neu, json!({"rolle": ""}), "leer");
    let mut u = ui(&app);
    assert!(u.find("Beruf").is_ok(), "gleich offen");
    assert!(u.find("+ Beruf").is_err());
    assert!(u.find("+ Herkunft").is_ok());
}

/// Was die KI ausgefüllt hat, ist zu sehen, bis ein Mensch es ändert oder bestätigt.
#[test]
fn angaben_der_ki_bestaetigen() {
    let seite = json!({"zeilen": [{"n": 1, "y": 0.1, "text": "Eva Muster, Magd"}], "eintraege": [
        {"nr": 1, "art": "Tod", "von_ki": ["art"], "zeilen": [1], "personen": [
            {"rolle": "verstorben", "vorname": "Eva", "beruf": "Magd", "von_ki": ["vorname", "beruf"]}]}]});
    let (_d, mut app) = frei(&seite);
    senden(&mut app, Message::ZeileWaehlen(Some(0)));
    reiter(&mut app);
    {
        let mut u = ui(&app);
        assert!(u.find("Von der KI ausgefüllt. Stimmt alles?").is_ok());
        assert!(u.find("KI").is_ok(), "an der Person");
    }
    e(&mut app, pfeld(0, 0, "beruf", "Wäscherin".into()));
    assert_eq!(
        eintraege(&app)[0]["personen"][0]["von_ki"],
        json!(["vorname"])
    );
    e(&mut app, E::Bestaetigen(0));
    let x = eintraege(&app)[0].clone();
    assert!(x.get("von_ki").is_none() && x["personen"][0].get("von_ki").is_none());
    assert_eq!(x["personen"][0]["vorname"], "Eva");
    assert!(ui(&app).find("Bestätigen").is_err());
}
