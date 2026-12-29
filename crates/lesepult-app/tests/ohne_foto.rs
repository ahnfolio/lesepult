//! Seiten ohne Foto in der App: anlegen, Quelle, nächste Seite, Foto ergänzen.
//!
//! Alles erfunden und unter `tempfile`; nie ein Dialog des Systems, nie ein echter Browser.

mod gemeinsam;

use std::path::{Path, PathBuf};

use gemeinsam::{leere_app, senden, testfoto, ui};
use lesepult_app::app::{App, Dialog, Message, Workspace};
use lesepult_app::inspektor::{InspektorNachricht, InspektorReiter};
use lesepult_app::neu::NeuNachricht;
use lesepult_app::ohne_foto::{Angabe, OhneFotoNachricht as N, SeiteDialog};
use lesepult_kern::bilder;
use lesepult_kern::fundort::Fundort;

fn n(app: &mut App, n: N) {
    senden(app, Message::OhneFoto(n));
}

fn dialog(app: &App) -> &SeiteDialog {
    match &app.dialog {
        Some(Dialog::SeiteOhneFoto(d)) => d,
        d => panic!("{d:?} {:?}", app.meldung),
    }
}

fn offen(app: &App) -> &lesepult_app::pruefen::OffeneSeite {
    let t = app.projekt().unwrap();
    t.offen
        .as_ref()
        .unwrap_or_else(|| panic!("{:?}", app.meldung))
}

/// Projekt mit einer Seite mit Foto; Fotoordner bekannt.
fn projekt() -> (tempfile::TempDir, App, PathBuf) {
    let (d, mut app) = leere_app();
    let f = d.path().join("Fotos");
    testfoto(&f.join("Heft/S 1.jpg"), 600, 800, [235, 230, 215]);
    senden(&mut app, Message::Neu(NeuNachricht::Zeigen));
    senden(&mut app, Message::Neu(NeuNachricht::FotosGewaehlt(Some(f))));
    senden(&mut app, Message::Neu(NeuNachricht::Name("Übung".into())));
    senden(&mut app, Message::Neu(NeuNachricht::Anlegen));
    senden(&mut app, Message::Neu(NeuNachricht::BerichtSchliessen));
    let daten = app.projekt().unwrap().projekt.daten.clone();
    (d, app, daten)
}

fn anlegen(app: &mut App, angaben: &[(Angabe, &str)]) {
    n(app, N::Zeigen);
    for (a, w) in angaben {
        n(app, N::Angabe(*a, (*w).into()));
    }
    n(app, N::Anlegen);
}

const TAUFBUCH: [(Angabe, &str); 5] = [
    (Angabe::Buch, "Taufbuch"),
    (Angabe::Seite, "013"),
    (Angabe::Archiv, "Archiv Musterdorf"),
    (Angabe::Signatur, "KB 004"),
    (Angabe::Link, "https://example.org/?pg=13"),
];

fn lesen(pfad: &Path) -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(pfad).unwrap()).unwrap()
}

#[test]
fn anlegen_und_naechste() {
    let (_d, mut app, daten) = projekt();
    let mut s = ui(&app);
    s.click("Seite ohne Foto …").expect("Knopf");
    let m: Vec<_> = s.into_messages().collect();
    assert!(
        matches!(m.as_slice(), [Message::OhneFoto(N::Zeigen)]),
        "{m:?}"
    );

    anlegen(&mut app, &TAUFBUCH);
    assert!(app.dialog.is_none(), "{:?}", app.dialog);
    let o = offen(&app);
    assert_eq!(o.rel, "Taufbuch/013.json");
    assert!(o.ohne_foto());
    assert_eq!(app.projekt().unwrap().workspace, Workspace::Abschreiben);
    assert!(daten.join("Taufbuch/013.json").is_file());
    assert!(ui(&app).find("Archiv Musterdorf, KB 004").is_ok());
    assert!(ui(&app).find("Im Browser öffnen").is_ok());

    // Ein Klick auf die Quelle zeigt sie rechts zum Ändern, auch während eine Zeile gewählt ist.
    let mut s = ui(&app);
    s.click("Archiv Musterdorf, KB 004").expect("Quelle");
    for m in s.into_messages().collect::<Vec<_>>() {
        senden(&mut app, m);
    }
    assert!(ui(&app).find("Foto ergänzen …").is_ok());

    // „Nächste Seite“: Nummer, Archiv und Signatur stehen schon da, der Link nicht.
    let mut s = ui(&app);
    s.click("Nächste Seite").expect("Knopf");
    for m in s.into_messages().collect::<Vec<_>>() {
        senden(&mut app, m);
    }
    let d = dialog(&app);
    assert_eq!(
        (d.neu.buch.as_str(), d.neu.seite.as_str()),
        ("Taufbuch", "014")
    );
    assert_eq!(
        d.neu.fundort.kurz().as_deref(),
        Some("Archiv Musterdorf, KB 004")
    );
    assert_eq!(d.neu.fundort.link, "");
    n(&mut app, N::Anlegen);
    assert_eq!(offen(&app).rel, "Taufbuch/014.json");
    // Ohne Link kein Knopf für den Browser.
    assert!(ui(&app).find("Im Browser öffnen").is_err());

    // Gibt es die nächste schon, geht sie gleich auf.
    senden(&mut app, Message::SeiteOeffnen("Taufbuch/013.json".into()));
    n(&mut app, N::Naechste);
    assert!(app.dialog.is_none());
    assert_eq!(offen(&app).rel, "Taufbuch/014.json");
}

#[test]
fn vorschlag_folgt_dem_buch() {
    let (_d, mut app, _) = projekt();
    anlegen(&mut app, &TAUFBUCH);
    n(&mut app, N::Zeigen);
    assert_eq!(dialog(&app).neu.seite, "014");
    n(&mut app, N::Angabe(Angabe::Buch, "Sterbebuch".into()));
    // Die Quelle des Taufbuchs gilt für das Sterbebuch nicht.
    assert_eq!(dialog(&app).neu.fundort, Fundort::default());
    n(&mut app, N::Angabe(Angabe::Buch, "Taufbuch".into()));
    assert_eq!(dialog(&app).neu.fundort.signatur, "KB 004");
    // Selbst Eingetragenes bleibt.
    n(&mut app, N::Angabe(Angabe::Signatur, "KB 9".into()));
    n(&mut app, N::Angabe(Angabe::Buch, "Ehebuch".into()));
    assert_eq!(dialog(&app).neu.fundort.signatur, "KB 9");
}

#[test]
fn fehler_und_vorhandene_seite() {
    let (_d, mut app, daten) = projekt();
    anlegen(&mut app, &[(Angabe::Buch, "a:b"), (Angabe::Seite, "1")]);
    assert!(dialog(&app).fehler.is_some() && !dialog(&app).laeuft);
    n(&mut app, N::Angabe(Angabe::Buch, "a".into()));
    assert!(dialog(&app).fehler.is_none());
    n(
        &mut app,
        N::Angabe(Angabe::Link, "file:///etc/passwd".into()),
    );
    n(&mut app, N::Anlegen);
    assert!(dialog(&app).fehler.is_some());
    senden(&mut app, Message::MenueSchliessen);
    assert!(!daten.join("a").exists());

    // Die Seite mit Foto gibt es schon: Sie geht auf, unverändert.
    let vorher = std::fs::read(daten.join("Heft/S 1.json")).unwrap();
    anlegen(&mut app, &[(Angabe::Buch, "Heft"), (Angabe::Seite, "s 1")]);
    assert_eq!(offen(&app).rel, "Heft/S 1.json");
    assert_eq!(std::fs::read(daten.join("Heft/S 1.json")).unwrap(), vorher);
    assert!(app.meldung.as_ref().unwrap().text.contains("gibt es schon"));
}

#[test]
fn quelle_aendern() {
    let (_d, mut app, _) = projekt();
    let quelle = |a, w: &str| Message::Inspektor(InspektorNachricht::Quelle(a, w.into()));
    let seite = Message::Inspektor(InspektorNachricht::Reiter(InspektorReiter::Seite));
    // Mit Foto: zugeklappt, solange nichts dasteht.
    senden(&mut app, Message::SeiteOeffnen("Heft/S 1.json".into()));
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Pruefen));
    senden(&mut app, seite.clone());
    assert!(ui(&app).find("Quelle angeben").is_ok());
    assert!(ui(&app).find("Archiv").is_err());
    assert!(ui(&app).find("Foto ergänzen …").is_err());
    assert!(ui(&app).find("Nächste Seite").is_err());
    senden(
        &mut app,
        Message::Inspektor(InspektorNachricht::QuelleUmschalten),
    );
    assert!(ui(&app).find("Archiv").is_ok());
    senden(&mut app, quelle(Angabe::Archiv, "Archiv A"));
    assert_eq!(Fundort::von(&offen(&app).seite).archiv, "Archiv A");
    senden(&mut app, Message::Rueckgaengig);
    assert!(offen(&app).seite.doc().get("fundort").is_none());

    // Ein Link, der keiner ist (etwa aus einer fremden Datei), lässt sich nicht öffnen.
    anlegen(&mut app, &TAUFBUCH);
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Pruefen));
    senden(&mut app, seite);
    assert!(ui(&app).find("Foto ergänzen …").is_ok());
    senden(&mut app, quelle(Angabe::Link, "file:///etc/passwd"));
    assert!(ui(&app).find("Im Browser öffnen").is_err());
    n(&mut app, N::ImBrowser);
    let m = app.meldung.clone().unwrap();
    assert!(m.fehler && m.text.contains("Link nicht geöffnet"), "{m:?}");
}

#[test]
fn foto_ergaenzen() {
    let (d, mut app, daten) = projekt();
    anlegen(&mut app, &TAUFBUCH);
    let rel = "Taufbuch/013.json";
    let tab = app.projekt().unwrap().id;
    let q = d.path().join("Downloads/bild.png");
    testfoto(&q, 600, 800, [235, 230, 215]);
    n(&mut app, N::FotoGewaehlt(tab, rel.into(), Some(q.clone())));
    assert!(!offen(&app).ohne_foto(), "{:?}", app.meldung);
    let m = app.meldung.clone().unwrap();
    assert_eq!(m.aktion.unwrap().0, "Felder und Zeilen aus dem Foto …");
    assert!(offen(&app).bild.is_some());
    let fotos = app.projekt().unwrap().projekt.fotos.clone().unwrap();
    assert!(fotos.join("Taufbuch/013.png").is_file() && q.is_file());
    assert_eq!(
        offen(&app).seite.text_feld("foto"),
        Some("Taufbuch/013.png")
    );

    // Rückgängig: wieder reiner Text; Wiederholen zeigt das Foto wieder.
    senden(&mut app, Message::Rueckgaengig);
    let o = offen(&app);
    assert!(o.ohne_foto() && o.bild.is_none());
    assert_eq!(Fundort::von(&o.seite).signatur, "KB 004");
    assert!(ui(&app).find("Nächste Seite").is_ok());
    senden(&mut app, Message::Wiederholen);
    assert!(!offen(&app).ohne_foto() && offen(&app).bild.is_some());
    senden(&mut app, Message::JetztSpeichern);
    assert_eq!(lesen(&daten.join(rel))["bild"], "013.png");

    // „Neue Fotos einlesen“ legt keine zweite Seite an.
    senden(&mut app, Message::Neu(NeuNachricht::Einlesen));
    senden(&mut app, Message::Neu(NeuNachricht::BerichtSchliessen));
    assert_eq!(app.projekt().unwrap().seiten.len(), 2);

    // Ein anderes Foto unter diesem Namen: Fehler, die Seite bleibt.
    anlegen(
        &mut app,
        &[(Angabe::Buch, "Taufbuch"), (Angabe::Seite, "014")],
    );
    testfoto(&fotos.join("Taufbuch/014.jpg"), 500, 700, [200, 200, 200]);
    let rel = "Taufbuch/014.json".to_string();
    n(&mut app, N::FotoGewaehlt(tab, rel, Some(q)));
    assert!(app.meldung.as_ref().unwrap().fehler);
    assert!(bilder::ohne_foto(&offen(&app).seite));
}

/// Ein Projekt ohne Fotos: erste Seite im Dialog, Fotoordner und Foto später.
#[test]
fn projekt_ohne_fotos() {
    let (d, mut app) = leere_app();
    let neu = |app: &mut App, n| senden(app, Message::Neu(n));
    neu(&mut app, NeuNachricht::Zeigen);
    neu(&mut app, NeuNachricht::OhneFotos(true));
    assert!(ui(&app).find("Fotoordner").is_err());
    assert!(ui(&app).find("Erste Seite").is_ok());
    let ablage = d.path().join("Ablage");
    std::fs::create_dir_all(&ablage).unwrap();
    neu(&mut app, NeuNachricht::AblageGewaehlt(Some(ablage.clone())));
    neu(&mut app, NeuNachricht::Name("Taufen".into()));
    neu(
        &mut app,
        NeuNachricht::ErsteSeite(Angabe::Seite, "a:1".into()),
    );
    neu(&mut app, NeuNachricht::Anlegen);
    match &app.dialog {
        Some(Dialog::NeuesProjekt(d)) => assert!(d.fehler.is_some()),
        d => panic!("{d:?}"),
    }
    assert_eq!(std::fs::read_dir(&ablage).unwrap().count(), 0);
    neu(
        &mut app,
        NeuNachricht::ErsteSeite(Angabe::Seite, "001".into()),
    );
    neu(&mut app, NeuNachricht::Anlegen);
    assert!(app.dialog.is_none(), "{:?}", app.dialog);
    assert_eq!(offen(&app).rel, "001.json");
    assert_eq!(app.projekt().unwrap().workspace, Workspace::Abschreiben);
    assert!(app.projekt().unwrap().projekt.fotos.is_none());
    assert!(app.einstellungen.fotos.is_empty());

    // Ohne Fotoordner erst danach fragen.
    n(&mut app, N::FotoWaehlen);
    let m = app.meldung.clone().unwrap();
    assert_eq!(m.aktion.unwrap().0, "Fotoordner wählen …");
    // Keine Seite nennt ein Foto: Ein leerer Ordner ist recht.
    let fotos = d.path().join("Fotos");
    std::fs::create_dir_all(&fotos).unwrap();
    let tab = app.projekt().unwrap().id;
    neu(
        &mut app,
        NeuNachricht::OrdnerGewaehlt(tab, Some(fotos.clone())),
    );
    assert!(
        app.projekt().unwrap().projekt.fotos.is_some(),
        "{:?}",
        app.meldung
    );
    let q = d.path().join("x.jpg");
    testfoto(&q, 600, 800, [235, 230, 215]);
    n(&mut app, N::FotoGewaehlt(tab, "001.json".into(), Some(q)));
    assert!(fotos.join("001.jpg").is_file(), "{:?}", app.meldung);
}
