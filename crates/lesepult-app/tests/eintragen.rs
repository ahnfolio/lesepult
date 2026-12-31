//! Der Ablauf: Abschreiben, Prüfen, Aufbereiten, Eintragen. Alle Daten erfunden, alles unter
//! `tempfile`.

mod gemeinsam;

use std::path::{Path, PathBuf};

use gemeinsam::{leere_app, senden, ui};
use lesepult_app::anordnung::sichtbare;
use lesepult_app::app::{App, Message, TEXT_STEHT_FEST, Workspace};
use lesepult_app::aufbereiten::AufbereitenNachricht as N;
use lesepult_app::aufbereiten::abkuerzungen::{KurzNachricht as K, KurzZeile};
use lesepult_app::aufbereiten::kurz_in_zeile::der_zeile;
use lesepult_app::inspektor;
use lesepult_app::spiegelseite::SpiegelNachricht as S;
use lesepult_kern::anordnung::Bereich;
use lesepult_kern::aufbereiten::abkuerzungen::Festgelegt;
use lesepult_kern::aufbereiten::regelwerk::KurzArt;
use serde_json::{Value, json};

const REL: &str = "S1.json";

fn schreiben(daten: &Path, rel: &str, v: &Value) {
    let p = daten.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, v.to_string()).unwrap();
}

/// Eine Seite mit Foto, ohne Einträge.
fn probe(zusaetze: &[&str], ki: Value) -> (tempfile::TempDir, tempfile::TempDir, App, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let daten = dir.path().join("Musterdorf");
    schreiben(
        &daten,
        "projekt.json",
        &json!({"titel": "Musterdorf", "muster": "frei", "zusaetze": zusaetze}),
    );
    schreiben(
        &daten,
        REL,
        &json!({"bild": "a.jpg", "zeilen": [
            {"n": 1, "id": "z1", "y": 0.1, "text": "Mich. Muster, Bürgerm. und Rath"},
            {"n": 2, "id": "z2", "y": 0.2, "text": "Eva Muster, Wittib"},
        ]}),
    );
    if !ki.is_null() {
        schreiben(
            &daten,
            "_aufbereitung/abkuerzungen_ki.json",
            &json!({"abkuerzungen": [ki]}),
        );
    }
    let (a, mut app) = leere_app();
    app.projekt_laden_sofort(&daten, &dir.path().join("arbeit"));
    assert_eq!(app.tabs.len(), 2, "{:?}", app.meldung);
    senden(&mut app, Message::SeiteOeffnen(REL.into()));
    (dir, a, app, daten)
}

fn geh(app: &mut App, ws: Workspace) {
    senden(app, Message::WorkspaceWaehlen(ws));
    assert_eq!(app.projekt().unwrap().workspace, ws);
}

fn reiter(app: &App) -> Vec<String> {
    let alle = inspektor::reiter(app.projekt().unwrap());
    alle.into_iter().map(|r| r.titel).collect()
}

fn text(app: &App) -> Value {
    let o = app.projekt().unwrap().offen.as_ref().unwrap();
    o.seite.doc()["zeilen"].clone()
}

fn meldung(app: &App) -> &str {
    app.meldung.as_ref().map_or("", |m| m.text.as_str())
}

fn kurz<'a>(app: &'a App, was: &str) -> &'a KurzZeile {
    let alle = app.projekt().unwrap().aufbereiten.abkuerzungen();
    alle.iter().find(|z| z.kurz == was).expect("Abkürzung")
}

#[test]
fn eintraege_nur_in_eintragen() {
    let (_d, _a, mut app, _) = probe(&["eintraege"], Value::Null);
    for ws in [Workspace::Abschreiben, Workspace::Pruefen] {
        geh(&mut app, ws);
        senden(&mut app, Message::ZeileWaehlen(Some(0)));
        assert!(!reiter(&app).contains(&"Einträge".into()), "{ws:?}");
        assert!(ui(&app).find("Eintrag hinzufügen").is_err(), "{ws:?}");
    }
    geh(&mut app, Workspace::Eintragen);
    assert_eq!(reiter(&app), ["Einträge", "Merkzettel"]);
    let mut u = ui(&app);
    for t in [
        "Eintrag hinzufügen",
        "Übernehmen als …",
        "Fehlende Angaben",
        "An die Hausgeschichte übergeben …",
    ] {
        assert!(u.find(t).is_ok(), "{t}");
    }
}

#[test]
fn ohne_eintraege_gibt_es_eintragen_nicht() {
    let (_d, _a, mut app, _) = probe(&[], Value::Null);
    for ws in [Workspace::Eintragen, Workspace::Fehlt] {
        senden(&mut app, Message::WorkspaceWaehlen(ws));
        assert_eq!(app.projekt().unwrap().workspace, Workspace::Pruefen);
    }
    // Abkürzungen löst man trotzdem auf.
    geh(&mut app, Workspace::Aufbereiten);
    assert!(ui(&app).find("Bürgerm.").is_ok());
    assert!(ui(&app).find("Fehlende Angaben").is_err());
}

#[test]
fn text_steht_in_eintragen_fest() {
    let (_d, _a, mut app, _) = probe(&["eintraege"], Value::Null);
    geh(&mut app, Workspace::Eintragen);
    let vorher = text(&app);
    let verboten = [
        Message::Spiegel(S::Tippen("x".into())),
        Message::Spiegel(S::Ruecktaste),
        Message::Spiegel(S::Enter),
        Message::Spiegel(S::Einfuegen(Some("x".into()))),
        Message::Entf,
        Message::ZeileDarunter,
        Message::ZeileLoeschen,
    ];
    for m in verboten {
        app.meldung = None;
        let was = format!("{m:?}");
        senden(&mut app, m);
        assert_eq!(meldung(&app), TEXT_STEHT_FEST.t(), "{was}");
        assert_eq!(text(&app), vorher, "{was}");
    }
    // Woanders lässt er sich ändern.
    geh(&mut app, Workspace::Abschreiben);
    senden(&mut app, Message::Spiegel(S::Tippen("x".into())));
    geh(&mut app, Workspace::Eintragen);
    assert_ne!(text(&app), vorher, "Getipptes ist übernommen");
}

#[test]
fn foto_laesst_sich_ausblenden() {
    let (_d, _a, mut app, _) = probe(&["eintraege"], Value::Null);
    let foto = |app: &App| {
        let t = app.projekt().unwrap();
        let alle = sichtbare(t, &t.anordnung);
        assert!(alle.iter().flatten().any(|b| *b == Bereich::Text));
        assert!(alle.iter().flatten().any(|b| *b == Bereich::Reiter));
        alle.iter().flatten().any(|b| *b == Bereich::Foto)
    };
    geh(&mut app, Workspace::Eintragen);
    assert!(foto(&app));
    // Der Knopf steht in der Leiste unten.
    assert!(ui(&app).find(lesepult_app::fussleiste::FOTO).is_ok());
    senden(&mut app, Message::EintragenFoto);
    assert!(!foto(&app));
    assert!(ui(&app).find(lesepult_app::fussleiste::FOTO).is_ok());
    let gemerkt = app.einstellungen.ansicht.values().next().unwrap();
    assert_eq!(gemerkt.eintragen_foto, Some(false));
    // Beim Prüfen bleibt es.
    geh(&mut app, Workspace::Pruefen);
    assert!(foto(&app));
    assert!(ui(&app).find(lesepult_app::fussleiste::FOTO).is_err());
}

#[test]
fn uebernehmen_fuehrt_nach_eintragen() {
    let (_d, _a, mut app, _) = probe(&["eintraege"], Value::Null);
    geh(&mut app, Workspace::Abschreiben);
    let taste = || Message::Spiegel(S::UebernehmenBei(iced::Point::ORIGIN));
    senden(&mut app, taste());
    let m = app.meldung.clone().expect("Meldung");
    assert_eq!(m.text, "Einträge machst du in „Eintragen“.");
    let o = app.projekt().unwrap().offen.as_ref().unwrap();
    assert!(o.spiegel.uebernehmen.is_none());
    senden(&mut app, m.aktion.unwrap().1);
    assert_eq!(app.projekt().unwrap().workspace, Workspace::Eintragen);
    senden(&mut app, taste());
    let o = app.projekt().unwrap().offen.as_ref().unwrap();
    assert!(o.spiegel.uebernehmen.is_some());
}

#[test]
fn bedeutung_steht_neben_der_abschrift() {
    let (_d, _a, mut app, daten) = probe(&["eintraege"], Value::Null);
    geh(&mut app, Workspace::Eintragen);
    senden(&mut app, Message::ZeileWaehlen(Some(0)));
    let da = |app: &App| {
        let t = app.projekt().unwrap();
        let alle = der_zeile(t, t.offen.as_ref().unwrap());
        (alle.into_iter().map(|a| (a.schluessel.1, a.heisst))).collect::<Vec<_>>()
    };
    let michael = ("Mich.".to_owned(), Some("Michael".to_owned()));
    assert_eq!(da(&app), [michael.clone(), ("Bürgerm.".into(), None)]);
    assert!(ui(&app).find("Offene Abkürzungen:").is_ok());

    // Ein Klick führt nach „Aufbereiten“ zu genau dieser Abkürzung.
    let s = (KurzArt::Text, "Bürgerm.".to_owned());
    senden(&mut app, Message::Aufbereiten(N::KurzZeigen(s.clone())));
    let t = app.projekt().unwrap();
    assert_eq!(t.workspace, Workspace::Aufbereiten);
    assert_eq!(t.aufbereiten.kurz.gewaehlt, Some(s.clone()));
    let festlegen = N::Kurz(K::Festlegen(s, "Bürgermeister".into()));
    senden(&mut app, Message::Aufbereiten(festlegen));

    geh(&mut app, Workspace::Eintragen);
    let meister = ("Bürgerm.".to_owned(), Some("Bürgermeister".to_owned()));
    assert_eq!(da(&app), [michael, meister]);
    assert!(ui(&app).find("heißt Bürgermeister").is_ok());
    assert_eq!(text(&app)[0]["text"], "Mich. Muster, Bürgerm. und Rath");
    let regeln = std::fs::read(daten.join("_aufbereitung/regeln.json")).unwrap();
    let regeln: Value = serde_json::from_slice(&regeln).unwrap();
    assert_eq!(
        regeln["abkuerzungen_text"]["Bürgerm."],
        json!(["Bürgermeister"])
    );
}

#[test]
fn keine_abkuerzung() {
    let (_d, _a, mut app, _) = probe(&[], Value::Null);
    geh(&mut app, Workspace::Aufbereiten);
    let z = kurz(&app, "Bürgerm.");
    assert_eq!((z.festgelegt, z.anzahl()), (Festgelegt::Offen, 1));
    let s = z.schluessel();
    let selbst = N::Kurz(K::Festlegen(s, "Bürgerm.".into()));
    senden(&mut app, Message::Aufbereiten(selbst));
    let z = kurz(&app, "Bürgerm.");
    assert!(z.keine_abkuerzung() && z.festgelegt == Festgelegt::Projekt);
}

#[test]
fn ki_antwort_gilt_bis_jemand_nein_sagt() {
    let ki = json!({"kurz": "Bürgerm.", "wert": "Bürgermeister", "grund": "Vor „und Rath“.",
        "sicher": true, "programm": "Muster-KI"});
    let (_d, _a, mut app, _) = probe(&["eintraege"], ki);
    geh(&mut app, Workspace::Eintragen);
    senden(&mut app, Message::ZeileWaehlen(Some(0)));
    assert!(ui(&app).find("heißt Bürgermeister (KI, ungeprüft)").is_ok());
    let posten = |app: &App| {
        let alle = lesepult_app::ki_liste::posten(app.projekt().unwrap());
        alle.into_iter().map(|p| p.text).collect::<Vec<_>>()
    };
    assert_eq!(posten(&app), ["Bürgerm. → Bürgermeister"]);

    let s = kurz(&app, "Bürgerm.").schluessel();
    senden(&mut app, Message::Aufbereiten(N::Kurz(K::KiNein(s))));
    assert!(posten(&app).is_empty());
    assert_eq!(kurz(&app, "Bürgerm.").ki, None);
    assert!(ui(&app).find("Offene Abkürzungen:").is_ok());

    // Rückgängig: Die Antwort der KI ist wieder da.
    geh(&mut app, Workspace::Aufbereiten);
    senden(&mut app, Message::Rueckgaengig);
    assert_eq!(posten(&app).len(), 1);
}
