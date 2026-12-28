//! Fenster „Eintragsarten“. Alle Daten sind erfunden.

mod gemeinsam;

use gemeinsam::{leere_app, senden, ui};
use lesepult_app::app::{App, Dialog, Message};
use lesepult_app::eintragsarten::{ArtenNachricht as N, Artenfenster, Teil};
use lesepult_kern::eintragsarten::{Art, Arten, Feldbedeutung, Wo};
use serde_json::json;

fn projekt() -> (tempfile::TempDir, App) {
    let (dir, mut app) = leere_app();
    let ordner = dir.path().join("Kirchenbuch");
    std::fs::create_dir_all(&ordner).unwrap();
    std::fs::write(
        ordner.join("projekt.json"),
        r#"{"muster": "frei", "zusaetze": ["eintraege"]}"#,
    )
    .unwrap();
    let seite = json!({"zeilen": [{"n": 1, "text": "Anna Muster"}], "eintraege": [
        {"nr": 1, "art": "Taufe", "zeilen": [1], "alter": "2 Tage",
         "personen": [{"rolle": "Pate", "name": "Muster"}]}]});
    std::fs::write(ordner.join("S1.json"), seite.to_string()).unwrap();
    senden(&mut app, Message::OeffnenGewaehlt(Some(ordner)));
    assert_eq!(app.tabs.len(), 2, "{:?}", app.meldung);
    (dir, app)
}

fn n(app: &mut App, n: N) {
    senden(app, Message::Eintragsarten(n));
}

fn fenster(app: &App) -> &Artenfenster {
    match &app.dialog {
        Some(Dialog::Eintragsarten(f)) => f,
        d => panic!("{d:?} {:?}", app.meldung),
    }
}

fn arten(app: &App) -> &Arten {
    &app.projekt().unwrap().projekt.arten
}

fn datei(app: &App) -> std::path::PathBuf {
    app.projekt()
        .unwrap()
        .projekt
        .daten
        .join("_eintraege/arten.json")
}

fn neue(app: &App) -> &Art {
    fenster(app).entwurf.arten.first().unwrap()
}

#[test]
fn vorlage_uebernehmen_aendern_und_speichern() {
    let (_d, mut app) = projekt();
    n(&mut app, N::Oeffnen);
    assert!(ui(&app).find("1 Eintrag").is_ok());
    ui(&app).find("+ Brandkataster").expect("Vorlage");
    n(&mut app, N::Vorlage("Brandkataster".into()));
    n(&mut app, N::Name(Teil::Art, " Feuerversicherung ".into()));
    n(&mut app, N::RolleNeu);
    n(&mut app, N::Name(Teil::Rolle(1), "Pächter".into()));
    n(&mut app, N::FeldNeu);
    let neu = neue(&app).felder.len() - 1;
    n(&mut app, N::Name(Teil::Feld(neu), "Dach".into()));
    n(&mut app, N::FeldWo(neu, Wo::Liste("l-gebaeude".into())));
    n(&mut app, N::Speichern);
    assert!(app.dialog.is_none(), "{:?}", app.dialog);
    let a = arten(&app).art("Brandkataster").unwrap();
    assert_eq!(a.name, "Feuerversicherung");
    assert_eq!(a.rollen[1].schluessel, "Pächter");
    assert!(a.felder[neu].schluessel.starts_with("f-"));
    let p = &app.projekt().unwrap().projekt;
    assert_eq!(Arten::laden(&p.daten), *p.arten);
}

#[test]
fn abbrechen_aendert_nichts() {
    let (_d, mut app) = projekt();
    n(&mut app, N::Oeffnen);
    n(&mut app, N::Weg(Teil::Feld(0)));
    n(&mut app, N::Abbrechen);
    assert!(app.dialog.is_none());
    assert_eq!(*arten(&app), Arten::mitgeliefert());
    assert!(!datei(&app).exists());
}

#[test]
fn benutztes_wird_ausgeblendet_statt_geloescht() {
    let (_d, mut app) = projekt();
    n(&mut app, N::Oeffnen);
    let taufe = |app: &App| fenster(app).entwurf.arten[0].clone();
    let rolle = |a: &Art, r: &str| a.rollen.iter().position(|x| x.schluessel == r).unwrap();
    let feld = |a: &Art, f: &str| a.felder.iter().position(|x| x.schluessel == f).unwrap();

    let i = rolle(&taufe(&app), "Pate");
    n(&mut app, N::Weg(Teil::Rolle(i)));
    assert!(taufe(&app).rollen[i].ausgeblendet);
    ui(&app).find("Ausgeblendet:").expect("steht da");
    n(&mut app, N::Zeigen(Teil::Rolle(i)));
    assert!(!taufe(&app).rollen[i].ausgeblendet);
    let i = rolle(&taufe(&app), "Patin");
    n(&mut app, N::Weg(Teil::Rolle(i)));
    assert!(taufe(&app).rolle("Patin").is_none());

    let i = feld(&taufe(&app), "alter");
    n(&mut app, N::Weg(Teil::Feld(i)));
    assert!(taufe(&app).felder[i].ausgeblendet);
    let i = feld(&taufe(&app), "ursache");
    n(&mut app, N::Weg(Teil::Feld(i)));
    assert!(taufe(&app).feld("ursache").is_none());

    n(&mut app, N::Weg(Teil::Art));
    assert!(taufe(&app).ausgeblendet);
    n(&mut app, N::Waehlen(1));
    n(&mut app, N::Weg(Teil::Art));
    assert!(fenster(&app).entwurf.art("Tod").is_none());
}

#[test]
fn liste_nimmt_ihre_felder_mit_und_bedeutung_gibt_es_einmal() {
    let (_d, mut app) = projekt();
    n(&mut app, N::Oeffnen);
    n(&mut app, N::Neu);
    n(&mut app, N::ListeNeu);
    assert_eq!((neue(&app).listen.len(), neue(&app).felder.len()), (1, 1));
    n(&mut app, N::Weg(Teil::Liste(0)));
    assert!(neue(&app).listen.is_empty() && neue(&app).felder.is_empty());

    n(&mut app, N::FeldNeu);
    n(&mut app, N::FeldNeu);
    n(&mut app, N::FeldBedeutet(0, Some(Feldbedeutung::Haus)));
    n(&mut app, N::FeldBedeutet(1, Some(Feldbedeutung::Haus)));
    let b: Vec<_> = neue(&app).felder.iter().map(|f| f.bedeutet).collect();
    assert_eq!(b, [None, Some(Feldbedeutung::Haus)]);
    // Bei der Person gibt es kein Haus.
    n(&mut app, N::FeldWo(1, Wo::Person));
    assert_eq!(neue(&app).felder[1].bedeutet, None);
}

#[test]
fn namen_fehlen_oder_sind_doppelt() {
    let (_d, mut app) = projekt();
    n(&mut app, N::Oeffnen);
    n(&mut app, N::Neu);
    for (name, fehler) in [("  ", "keinen Namen"), ("Taufe", "„Taufe“ gibt es zweimal")] {
        n(&mut app, N::Name(Teil::Art, name.into()));
        n(&mut app, N::Speichern);
        let f = fenster(&app).fehler.clone().unwrap();
        assert!(f.contains(fehler), "{f}");
    }
    n(&mut app, N::Name(Teil::Art, "Steuerliste".into()));
    n(&mut app, N::Speichern);
    assert!(arten(&app).art("Steuerliste").is_some());
}

#[test]
fn fremde_aenderung_und_kaputte_datei() {
    let (_d, mut app) = projekt();
    n(&mut app, N::Oeffnen);
    let daten = app.projekt().unwrap().projekt.daten.clone();
    let fremd = Arten::laden(&daten)
        .speichern(&daten, "20261227-120000")
        .unwrap();
    n(&mut app, N::Name(Teil::Art, "Geburt".into()));
    n(&mut app, N::Speichern);
    let f = fenster(&app).fehler.clone().unwrap();
    assert!(f.contains("anderswo geändert"), "{f}");
    assert_eq!(Arten::laden(&daten), fremd);
    // Abgebrochen und neu geöffnet: Der fremde Stand gilt.
    n(&mut app, N::Abbrechen);
    n(&mut app, N::Oeffnen);
    assert_eq!(fenster(&app).entwurf, fremd);
    n(&mut app, N::Abbrechen);

    std::fs::write(datei(&app), "{").unwrap();
    n(&mut app, N::Oeffnen);
    assert!(app.dialog.is_none());
    assert!(app.meldung.as_ref().unwrap().text.contains("arten.json"));
}

#[test]
fn geaendert_auf_einem_anderen_rechner_gilt_von_selbst() {
    let (_d, mut app) = projekt();
    let daten = app.projekt().unwrap().projekt.daten.clone();
    let mut a = Arten::laden(&daten);
    a.arten[0].name = "Geburt".into();
    a.speichern(&daten, "20261227-120000").unwrap();
    senden(&mut app, Message::ProjektPruefen);
    assert_eq!(arten(&app).name("Taufe"), "Geburt");
}
