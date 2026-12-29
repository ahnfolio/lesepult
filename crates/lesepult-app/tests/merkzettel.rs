//! Merkzettel in der App: schreiben, ändern, erledigen, löschen, Übersicht, Ergänzungen der KI.
//! Alles erfunden (Dickert-Kopie unter `tempfile`).

mod gemeinsam;

use std::path::Path;

use gemeinsam::{app_mit_dickert, senden, ui};
use iced::widget::text_editor::{Action, Edit};
use lesepult_app::app::{App, Message};
use lesepult_app::inspektor::{InspektorNachricht, InspektorReiter};
use lesepult_app::merkzettel::{ANDERSWO, Gilt, MerkNachricht as N};
use lesepult_kern::merkzettel::{KI, Ort, Zettel, laden, speichern};
use serde_json::Value;

const SAM_9001: &str = "VI/SAM_9001.json";
const SAM_9010: &str = "VII/SAM_9010.json";

fn merk(app: &mut App, n: N) {
    senden(app, Message::Merkzettel(n));
}

fn auf_zeile(app: &mut App, rel: &str, zeile: usize) {
    senden(app, Message::SeiteOeffnen(rel.into()));
    senden(app, Message::ZeileWaehlen(Some(zeile)));
    let reiter = InspektorNachricht::Reiter(InspektorReiter::Merkzettel);
    senden(app, Message::Inspektor(reiter));
}

fn einfuegen(text: &str) -> Action {
    Action::Edit(Edit::Paste(std::sync::Arc::new(text.to_owned())))
}

fn notieren(app: &mut App, gilt: Gilt, text: &str) {
    merk(app, N::Gilt(gilt));
    merk(app, N::Tippen(einfuegen(text)));
    merk(app, N::Merken);
}

/// Alle Zettel mit eigener Datei.
fn dateien(daten: &Path) -> Vec<Zettel> {
    let g = laden(daten, std::time::Duration::from_secs(5)).unwrap();
    assert!(g.fehler.is_empty(), "{:?}", g.fehler);
    g.eintraege
}

fn mit_text(daten: &Path, text: &str) -> Zettel {
    let z = dateien(daten).into_iter().find(|z| z.text == text);
    z.unwrap_or_else(|| panic!("kein Zettel „{text}“"))
}

fn entwurf(app: &App) -> String {
    let t = app.projekt().unwrap().merkzettel.entwurf.text();
    t.trim_end().to_owned()
}

/// Schreibt wie ein anderes Programm in die Datei.
fn fremd(daten: &Path, z: &Zettel) {
    let g = laden(daten, std::time::Duration::from_secs(5)).unwrap();
    let stand = g.staende.get(&z.id).map(String::as_str);
    speichern(daten, z, stand, "2026-01-01T00:00:00Z").unwrap();
}

#[test]
fn schreiben_aendern_erledigen_loeschen() {
    let (_d, _a, mut app, daten, _) = app_mit_dickert();
    auf_zeile(&mut app, SAM_9001, 4);
    let seite = std::fs::read(daten.join(SAM_9001)).unwrap();
    notieren(&mut app, Gilt::Zeile, "Rand fehlt");
    notieren(&mut app, Gilt::Projekt, "Schreibt immer Jänner");
    assert_eq!(entwurf(&app), "");
    let z = mit_text(&daten, "Rand fehlt");
    assert_eq!(z.ort.seite.as_deref(), Some(SAM_9001));
    assert!(z.ort.hat_zeile() && z.von.is_empty());
    assert_eq!(
        mit_text(&daten, "Schreibt immer Jänner").ort,
        Ort::default()
    );
    let mut u = ui(&app);
    assert!(u.find("Rand fehlt").is_ok() && u.find("Schreibt immer Jänner").is_ok());
    drop(u);

    merk(&mut app, N::Aendern(z.id.clone()));
    merk(&mut app, N::AendernTippen(einfuegen("Oben: ")));
    merk(&mut app, N::Uebernehmen);
    assert_eq!(mit_text(&daten, "Oben: Rand fehlt").id, z.id);
    merk(&mut app, N::Erledigt(z.id.clone()));
    assert!(mit_text(&daten, "Oben: Rand fehlt").erledigt);
    assert!(ui(&app).find("Wieder offen").is_ok());
    merk(&mut app, N::Loeschen(z.id.clone()));
    assert!(ui(&app).find("Oben: Rand fehlt").is_err());
    assert!(ui(&app).find("Zurückholen").is_ok());
    merk(&mut app, N::Zurueckholen(z.id.clone()));
    assert!(!mit_text(&daten, "Oben: Rand fehlt").geloescht);
    assert!(ui(&app).find("Oben: Rand fehlt").is_ok());
    // Die Abschrift bleibt, wie sie war.
    assert_eq!(std::fs::read(daten.join(SAM_9001)).unwrap(), seite);
}

/// Ein angefangener Zettel geht weder beim Blättern noch beim Schließen verloren.
#[test]
fn angefangenes_wird_gespeichert() {
    let (_d, _a, mut app, daten, _) = app_mit_dickert();
    auf_zeile(&mut app, SAM_9001, 4);
    merk(&mut app, N::Gilt(Gilt::Seite));
    merk(&mut app, N::Tippen(einfuegen("Foto unscharf")));
    senden(&mut app, Message::SeiteOeffnen(SAM_9010.into()));
    assert_eq!(mit_text(&daten, "Foto unscharf").ort, Ort::seite(SAM_9001));
    assert_eq!(entwurf(&app), "");
    merk(&mut app, N::Tippen(einfuegen("Noch offen")));
    senden(&mut app, Message::AktivenTabSchliessen);
    assert_eq!(app.tabs.len(), 1);
    let ort = mit_text(&daten, "Noch offen").ort;
    assert_eq!(ort.seite.as_deref(), Some(SAM_9010));
}

/// Lässt sich der Zettel nicht speichern, bleiben Text und Projekt offen.
#[test]
fn fehler_beim_speichern() {
    let (_d, _a, mut app, daten, _) = app_mit_dickert();
    auf_zeile(&mut app, SAM_9001, 4);
    std::fs::write(daten.join("_merkzettel"), "kein Ordner").unwrap();
    merk(&mut app, N::Tippen(einfuegen("Bleibt")));
    merk(&mut app, N::Merken);
    assert_eq!(entwurf(&app), "Bleibt");
    assert!(
        app.meldung
            .as_ref()
            .unwrap()
            .text
            .contains("nicht gespeichert")
    );
    senden(&mut app, Message::AktivenTabSchliessen);
    assert_eq!((app.tabs.len(), entwurf(&app).as_str()), (2, "Bleibt"));
}

#[test]
fn anderswo_geaendert() {
    let (_d, _a, mut app, daten, _) = app_mit_dickert();
    auf_zeile(&mut app, SAM_9001, 4);
    notieren(&mut app, Gilt::Seite, "Eins");
    let mut z = mit_text(&daten, "Eins");
    merk(&mut app, N::Aendern(z.id.clone()));
    merk(&mut app, N::AendernTippen(einfuegen("Meins ")));
    z.schreiben("Fremd");
    fremd(&daten, &z);
    merk(&mut app, N::Uebernehmen);
    assert_eq!(app.meldung.as_ref().unwrap().text, ANDERSWO.t());
    assert_eq!(mit_text(&daten, "Fremd").id, z.id);
    // Der getippte Text steht noch im Feld und lässt sich jetzt übernehmen.
    merk(&mut app, N::Uebernehmen);
    assert_eq!(mit_text(&daten, "Meins Eins").id, z.id);
}

/// Was die KI schreibt, erscheint von selbst; über ihre Ergänzung entscheidet der Mensch.
#[test]
fn ergaenzung_der_ki() {
    let (_d, _a, mut app, daten, _) = app_mit_dickert();
    auf_zeile(&mut app, SAM_9001, 4);
    notieren(&mut app, Gilt::Seite, "Haus 114 doppelt?");
    let mut z = mit_text(&daten, "Haus 114 doppelt?");
    z.ki_schreibt("Haus 114 doppelt? Ja, Seite 9.").unwrap();
    // Der erste Blick merkt sich den Stand.
    senden(&mut app, Message::ProjektPruefen);
    fremd(&daten, &z);
    fremd(
        &daten,
        &Zettel::neu("Schrift wechselt", Ort::default(), KI, "2026-01-01"),
    );
    senden(&mut app, Message::ProjektPruefen);
    let mut u = ui(&app);
    for t in [
        "Haus 114 doppelt? Ja, Seite 9.",
        "Schrift wechselt",
        "Behalten",
    ] {
        assert!(u.find(t).is_ok(), "{t}");
    }
    drop(u);
    merk(&mut app, N::Entscheiden(z.id.clone(), false));
    assert!(mit_text(&daten, "Haus 114 doppelt?").vorher.is_none());
    let mut z = mit_text(&daten, "Haus 114 doppelt?");
    z.ki_schreibt("Haus 114 doppelt? Ja.").unwrap();
    fremd(&daten, &z);
    senden(&mut app, Message::ProjektPruefen);
    merk(&mut app, N::Entscheiden(z.id, true));
    assert!(mit_text(&daten, "Haus 114 doppelt? Ja.").vorher.is_none());
}

#[test]
fn uebersicht_suchen_und_hingehen() {
    let (_d, _a, mut app, daten, _) = app_mit_dickert();
    auf_zeile(&mut app, SAM_9001, 4);
    notieren(&mut app, Gilt::Zeile, "Rand fehlt");
    senden(&mut app, Message::SeiteOeffnen(SAM_9010.into()));
    notieren(&mut app, Gilt::Seite, "Andere Hand");
    merk(&mut app, N::Alle(true));
    merk(&mut app, N::Suche("RAND".into()));
    let mut u = ui(&app);
    assert!(u.find("Alle Merkzettel").is_ok() && u.find("Rand fehlt").is_ok());
    drop(u);
    merk(&mut app, N::Suche("gibt es nicht".into()));
    assert!(ui(&app).find("Nichts gefunden").is_ok());
    merk(&mut app, N::Hin(mit_text(&daten, "Rand fehlt").id));
    assert!(app.dialog.is_none());
    let o = app.projekt().unwrap().offen.as_ref().unwrap();
    assert_eq!(o.rel, SAM_9001);
    assert_eq!(lesepult_app::inspektor::gewaehlte_zeile(o), Some(4));
}

/// Eine Notiz aus älteren Fassungen steht als Zettel da; erledigt wird sie in einer eigenen Datei.
#[test]
fn alte_notiz_wird_zettel() {
    let (_d, _a, mut app, daten, _) = app_mit_dickert();
    let p = daten.join(SAM_9001);
    let mut s: Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
    s["zeilen"][1]["notiz"] = "Tinte verlaufen".into();
    std::fs::write(&p, serde_json::to_vec(&s).unwrap()).unwrap();
    auf_zeile(&mut app, SAM_9001, 1);
    assert!(ui(&app).find("Tinte verlaufen").is_ok());
    let alle = app.projekt().unwrap().merkzettel.alle();
    let z = alle.iter().find(|z| z.text == "Tinte verlaufen").unwrap();
    let id = z.id.clone();
    merk(&mut app, N::Erledigt(id));
    assert!(mit_text(&daten, "Tinte verlaufen").erledigt);
    let nachher: Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
    assert_eq!(nachher, s);
}
