//! Foto, Text und Reiter anordnen: am Griff ziehen, auskoppeln, zurückholen, merken.
//! Die eigenen Fenster öffnet hier niemand; geprüft wird, was die App dafür tut und zeigt.

mod gemeinsam;

use gemeinsam::{app_mit_dickert, rechteck, senden, ui, ziehen};
use iced::{Point, Size, Vector, window};
use lesepult_app::anordnung::{AnordnungNachricht as N, EINER_BLEIBT, FensterArt};
use lesepult_app::app::{App, Message, Workspace};
use lesepult_app::{fussleiste, inspektor, pruefen};
use lesepult_kern::anordnung::Bereich::{self, Foto, Reiter, Text};
use lesepult_kern::anordnung::{Anordnung, Seite};

const SAM_9001: &str = "VI/SAM_9001.json";

fn app() -> (tempfile::TempDir, tempfile::TempDir, App) {
    let (d, a, mut app, _, _) = app_mit_dickert();
    senden(&mut app, Message::FensterGroesse(Size::new(1440.0, 900.0)));
    senden(&mut app, Message::SeiteOeffnen(SAM_9001.into()));
    (d, a, app)
}

fn stand(app: &App) -> Anordnung {
    let a = app.einstellungen.anordnung.clone();
    let t = &app.projekt().unwrap().anordnung;
    assert_eq!(a.clone().unwrap_or_default().spalten, t.spalten);
    a.unwrap_or_default()
}

/// Mitte des Griffs vor dem Namen.
fn griff(app: &App, name: &str) -> Point {
    let r = ui(app).find(name).expect("Name").bounds();
    Point::new(r.x - 12.0, r.center_y())
}

fn fenster(app: &App, b: Bereich) -> iced_test::Simulator<'_, Message> {
    let groesse = Size::new(700.0, 700.0);
    iced_test::Simulator::with_size(
        iced::Settings::default(),
        groesse,
        app.fenster_ansicht(b, 1.0),
    )
}

#[test]
fn am_griff_umstellen() {
    let (_d, a, mut app) = app();
    let text = ui(&app).find("Text").unwrap().bounds();
    // Reiter unter den Text.
    let von = griff(&app, "Reiter");
    ziehen(&mut app, von, Point::new(text.x + 50.0, 700.0));
    assert_eq!(stand(&app).spalten, [vec![Foto], vec![Text, Reiter]]);
    let r = ui(&app).find("Reiter").unwrap().bounds();
    let text = ui(&app).find("Text").unwrap().bounds();
    assert!((r.x - text.x).abs() < 1.0 && r.y > text.y + 200.0, "{r:?}");
    // Die Fußleiste reicht jetzt über alles, das Blättern steht unter der Fuge.
    assert_eq!(rechteck(&app, fussleiste::FUSS).width, 1440.0);
    let fuge = rechteck(&app, pruefen::TEILER).center_x();
    assert!((rechteck(&app, fussleiste::BLAETTERN).center_x() - fuge).abs() < 1.5);

    // Foto nach rechts, neben beide.
    let von = griff(&app, "Foto");
    ziehen(&mut app, von, Point::new(1400.0, 300.0));
    assert_eq!(stand(&app).spalten, [vec![Text, Reiter], vec![Foto]]);

    // Gemerkt, auch nach dem Neustart, und mit einem Klick wieder wie am Anfang.
    let neu = App::mit_einstellungen(Some(a.path().join("einstellungen.json")));
    assert_eq!(neu.einstellungen.anordnung, app.einstellungen.anordnung);
    senden(&mut app, Message::Anordnung(N::Standard));
    assert_eq!(app.einstellungen.anordnung, None);
    assert_eq!(stand(&app), Anordnung::default());
}

#[test]
fn schieber_zwischen_oben_und_unten() {
    let (_d, _a, mut app) = app();
    let stellen = N::Stellen {
        bereich: Reiter,
        an: Text,
        seite: Seite::Unten,
    };
    senden(&mut app, Message::Anordnung(stellen));
    let r = ui(&app).find("Reiter").unwrap().bounds();
    // Die Fuge liegt über der Zeile mit dem Namen.
    let fuge = Point::new(r.x + 200.0, r.center_y() - 14.0 - 6.0);
    ziehen(&mut app, fuge, fuge - Vector::new(0.0, 100.0));
    let neu = ui(&app).find("Reiter").unwrap().bounds();
    assert!((r.y - neu.y - 100.0).abs() < 1.0, "{r:?} {neu:?}");
    assert_eq!(stand(&app).hoehen.len(), 2);
}

#[test]
fn menue_am_namen() {
    let (_d, _a, mut app) = app();
    let klick = |app: &mut App, was: &str| {
        let l: Vec<Message> = {
            let mut u = ui(app);
            u.click(was).unwrap();
            u.into_messages().collect()
        };
        for m in l {
            senden(app, m);
        }
    };
    klick(&mut app, "Foto");
    assert!(ui(&app).find("Eigenes Fenster").is_ok());
    // Esc und ein Klick daneben schließen es.
    senden(&mut app, Message::MenueSchliessen);
    assert!(ui(&app).find("Eigenes Fenster").is_err());
    klick(&mut app, "Foto");
    klick(&mut app, "Reiter");
    klick(&mut app, "Eigenes Fenster");
    let a = stand(&app);
    assert!(a.fenster.contains_key(&Reiter) && !a.im_hauptfenster(Reiter));
    assert!(ui(&app).find("Reiter").is_err());
    assert!(ui(&app).find(inspektor::GRIFF).is_err());

    // Im eigenen Fenster stehen dieselben Reiter, auch in „Abschreiben“.
    for ws in [Workspace::Pruefen, Workspace::Abschreiben] {
        senden(&mut app, Message::WorkspaceWaehlen(ws));
        assert!(fenster(&app, Reiter).find("Merkzettel").is_ok(), "{ws:?}");
    }
    let l: Vec<Message> = {
        let mut u = fenster(&app, Reiter);
        u.click("Reiter").unwrap();
        u.into_messages().collect()
    };
    for m in l {
        senden(&mut app, m);
    }
    assert!(
        fenster(&app, Reiter)
            .find("Zurück ins Hauptfenster")
            .is_ok()
    );
    senden(&mut app, Message::Anordnung(N::Heim(Reiter)));
    assert_eq!(stand(&app), Anordnung::default());
}

/// Aus dem Fenster gezogen, wird es ein eigenes; der letzte Bereich bleibt.
#[test]
fn herausziehen() {
    let (_d, _a, mut app) = app();
    let haupt = window::Id::unique();
    // Das Hauptfenster ragt links hinaus, damit der Platz daneben auch auf einem kleinen
    // Bildschirm liegt: Windows und macOS holen ein Fenster ohne Bildschirm gleich zurück.
    senden(
        &mut app,
        Message::Fenster(haupt, FensterArt::Ort(Point::new(-1200.0, 50.0))),
    );
    let von = griff(&app, "Foto");
    ziehen(&mut app, von, Point::new(1700.0, 300.0));
    let lage = stand(&app).fenster[&Foto];
    assert!(lage.breite > 300.0 && lage.hoehe > 500.0, "{lage:?}");
    assert_eq!(lage.ort, Some((460.0, 336.0)));
    let von = griff(&app, "Reiter");
    ziehen(&mut app, von, Point::new(1700.0, 300.0));
    let von = griff(&app, "Text");
    ziehen(&mut app, von, Point::new(1700.0, 300.0));
    assert_eq!(stand(&app).spalten, [vec![Text]]);
    assert_eq!(app.meldung.as_ref().unwrap().text, EINER_BLEIBT.t());

    // Aus dem eigenen Fenster zurück über das Hauptfenster gezogen: Der Platz leuchtet auf und
    // der Bereich landet dort.
    let id = app.fenster_id(Foto).unwrap();
    let ort = FensterArt::Ort(Point::new(300.0, 100.0));
    senden(&mut app, Message::Fenster(id, ort));
    let punkt = Point::new(-1200.0, 300.0);
    let bereich = Foto;
    let vorher = gemeinsam::bild_hash(&mut ui(&app));
    senden(
        &mut app,
        Message::Anordnung(N::ZugAussen { bereich, punkt }),
    );
    assert_ne!(gemeinsam::bild_hash(&mut ui(&app)), vorher);
    let start = Point::new(20.0, 14.0);
    let los = N::ZugAussenLos {
        bereich,
        start,
        punkt,
    };
    senden(&mut app, Message::Anordnung(los));
    assert_eq!(stand(&app).spalten, [vec![Foto], vec![Text]]);
    assert!(app.fenster_id(Foto).is_none());
}

/// Lage und Größe eines eigenen Fensters werden gemerkt; Schließen holt den Bereich zurück und
/// beendet nicht das Programm.
#[test]
fn fenster_merken_und_schliessen() {
    let (_d, a, mut app) = app();
    let loesen = N::Loesen {
        bereich: Text,
        punkt: None,
        groesse: None,
    };
    senden(&mut app, Message::Anordnung(loesen));
    let id = app.fenster_id(Text).unwrap();
    senden(
        &mut app,
        Message::Fenster(id, FensterArt::Ort(Point::new(30.0, 40.0))),
    );
    let groesse = FensterArt::Groesse(Size::new(800.0, 600.0));
    senden(&mut app, Message::Fenster(id, groesse));
    assert_eq!(app.fenster, Some(Size::new(1440.0, 900.0)), "Hauptfenster");
    senden(&mut app, Message::Anordnung(N::FensterMerken));
    let datei = a.path().join("einstellungen.json");
    let gelesen = lesepult_kern::einstellungen::laden(&datei).unwrap();
    let lage = gelesen.anordnung.unwrap().fenster[&Text];
    assert_eq!((lage.breite, lage.hoehe), (800.0, 600.0));
    assert_eq!(lage.ort, Some((30.0, 40.0)));
    senden(&mut app, Message::FensterSchliessen(id));
    assert_eq!(app.tabs.len(), 2);
    assert_eq!(stand(&app), Anordnung::default());

    // Ohne offenes Projekt bleibt kein Fenster stehen.
    let loesen = N::Loesen {
        bereich: Foto,
        punkt: None,
        groesse: None,
    };
    senden(&mut app, Message::Anordnung(loesen));
    assert!(app.fenster_id(Foto).is_some());
    senden(&mut app, Message::AktivenTabSchliessen);
    assert!(app.fenster_id(Foto).is_none());
    assert!(
        app.einstellungen.anordnung.is_some(),
        "gemerkt fürs nächste Mal"
    );
}
