//! Umschalten der Oberfläche auf Englisch. In einer eigenen Datei, weil die Sprache für das
//! ganze Programm gilt: Die übrigen Tests laufen auf Deutsch.

use iced_test::simulator;
use lesepult_app::app::{App, Message};
use lesepult_kern::einstellungen::{AppEinstellungen, SprachWahl, laden};
use sprache::Sprache;

/// Ein Test für den ganzen Ablauf, damit sich nichts in die Quere kommt.
#[test]
fn umschalten_wirkt_sofort_und_bleibt() {
    let t = tempfile::tempdir().unwrap();
    let datei = t.path().join("einstellungen.json");
    let mut app = App::mit_einstellungen(Some(datei.clone()));
    assert!(simulator(app.view()).find("Neues Projekt …").is_ok());

    let _ = app.update(Message::EinstellungenZeigen);
    assert!(simulator(app.view()).find("Sprache / Language").is_ok());
    let _ = app.update(Message::SpracheGewaehlt(SprachWahl::Englisch));
    {
        let mut u = simulator(app.view());
        for da in ["Settings", "Sprache / Language", "Working folder"] {
            assert!(u.find(da).is_ok(), "{da}");
        }
        assert!(u.find("Arbeitsordner").is_err());
    }
    let _ = app.update(Message::EinstellungenSchliessen);
    assert!(simulator(app.view()).find("New project …").is_ok());

    // „Wie das System“ folgt dem Rechner.
    let _ = app.update(Message::SpracheGewaehlt(SprachWahl::System));
    assert_eq!(sprache::aktuell(), Sprache::Deutsch);
    app.systemsprache = Sprache::Englisch;
    let geladen = AppEinstellungen::default();
    let _ = app.update(Message::EinstellungenGeladen(
        Ok(Box::new(geladen)),
        false,
        None,
    ));
    assert_eq!(sprache::aktuell(), Sprache::Englisch);
    let _ = app.update(Message::SpracheGewaehlt(SprachWahl::Deutsch));
    assert_eq!(sprache::aktuell(), Sprache::Deutsch);
}

/// Eine Datei ohne das Feld (bis 0.5.0) folgt dem System; die Wahl steht lesbar darin.
#[test]
fn wahl_in_der_datei() {
    let t = tempfile::tempdir().unwrap();
    let datei = t.path().join("einstellungen.json");
    std::fs::write(&datei, "{}").unwrap();
    let mut e = laden(&datei).unwrap();
    assert_eq!(e.sprache, SprachWahl::System);
    e.sprache = SprachWahl::Englisch;
    e.speichern(&datei).unwrap();
    assert!(
        std::fs::read_to_string(&datei)
            .unwrap()
            .contains("\"sprache\": \"englisch\"")
    );
    assert_eq!(laden(&datei).unwrap().sprache, SprachWahl::Englisch);
}
