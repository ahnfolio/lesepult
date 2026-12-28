//! Task 25a: Zeilen einfügen, löschen, teilen, zusammenführen, verschieben und die Lage
//! jeder Zeile im Foto (Werkzeug „Lage“, `rahmen::Rahmen`).
//!
//! Anlass (R48): eine Seite mit zwei Blöcken nebeneinander, jeder mit eigenen
//! Grundlinien. Die Seite hier ist nach diesem Muster **erfunden**, alles liegt unter
//! `tempfile`; das Foto der Canvas-Tests ist ein leeres Bild im Speicher.

mod gemeinsam;

use gemeinsam::{leere_app, senden};
use iced::keyboard::{self, Key, Modifiers, key::Named};
use iced::mouse;
use iced::widget::canvas::Program;
use iced::widget::text_editor::{Action, Edit};
use iced::{Point, Rectangle, event, window};
use lesepult_app::app::{self, App, Dialog, Message, SEITE_LAEDT, Workspace};
use lesepult_app::foto::{Foto, FotoAnsicht, Markierung, zeilen_markierung};
use lesepult_app::kopplung::sichtbare_zeilen;
use lesepult_app::menueleiste;
use lesepult_app::pruefen::OffeneSeite;
use lesepult_app::rahmen::{Griff, RahmenEreignis, RahmenZustand, griff_bei};
use lesepult_app::speicherdienst::NOTFASSUNG_OFFEN;
use lesepult_app::zeilenlage::{zeilenkasten, zeilenkasten_von};
use lesepult_kern::seite::Seite;
use serde_json::{Value, json};

const Z3: &str = "die Gd. Verwaltung\t\t\t\t\t\tLeumund u. Vermögen";

/// Erfundene Seite mit zwei Blöcken: links drei Zeilen, rechts zwei, die erste des
/// rechten Blocks hängt an Zeile 3.
fn seite_json() -> Value {
    json!({
        "bild": "DSC09999.JPG",
        "zeilen": [
            {"id": "z-00000001", "n": 1, "y": 0.3, "x0": 0.115, "x1": 0.6, "text": "Der Pflegschaftsrath"},
            {"id": "z-00000002", "n": 2, "y": 0.33, "x0": 0.115, "x1": 0.6, "text": "u."},
            {"id": "z-00000003", "n": 3, "y": 0.36, "x0": 0.115, "x1": 0.9425, "text": Z3,
             "spalten": [0.115, null, null, null, null, null, 0.62]},
            {"id": "z-00000004", "n": 4, "y": 0.39, "x0": 0.62, "x1": 0.9425, "text": "der Anna Muster"},
            {"id": "z-00000005", "n": 5, "y": 0.42, "x0": 0.62, "x1": 0.9425, "text": "betr."}
        ]
    })
}

/// Freies Projekt mit der Seite, geöffnet in Prüfen.
fn app_mit_bloecken() -> (tempfile::TempDir, App) {
    let (dir, mut app) = leere_app();
    let ordner = dir.path().join("Leumundsbuch");
    std::fs::create_dir_all(&ordner).unwrap();
    std::fs::write(
        ordner.join("projekt.json"),
        r#"{"muster": "frei", "zusaetze": []}"#,
    )
    .unwrap();
    std::fs::write(ordner.join("DSC09999.json"), seite_json().to_string()).unwrap();
    senden(&mut app, Message::OeffnenGewaehlt(Some(ordner)));
    senden(&mut app, Message::SeiteOeffnen("DSC09999.json".into()));
    assert_eq!(offen(&app).rel, "DSC09999.json", "{:?}", app.meldung);
    (dir, app)
}

fn offen(app: &App) -> &OffeneSeite {
    app.projekt().unwrap().offen.as_ref().expect("Seite offen")
}

fn offen_mut(app: &mut App) -> &mut OffeneSeite {
    app.projekt_mut().unwrap().offen.as_mut().unwrap()
}

fn text(app: &App, i: usize) -> String {
    offen(app).seite.zeile(i).unwrap()["text"]
        .as_str()
        .unwrap()
        .to_string()
}

fn texte(app: &App) -> Vec<String> {
    (0..offen(app).seite.zeilen_anzahl())
        .map(|i| text(app, i))
        .collect()
}

fn feld(app: &App, i: usize, k: &str) -> Value {
    offen(app).seite.zeile(i).unwrap()[k].clone()
}

fn schritte(app: &App) -> usize {
    offen(app).verlauf.zurueck.len()
}

fn meldung(app: &App) -> String {
    app.meldung
        .as_ref()
        .map(|m| m.text.clone())
        .unwrap_or_default()
}

fn nah(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

// ---------- Canvas „Foto“ mit Werkzeug „Lage“ ----------

/// Bild 1000×2000 Pixel, Maßstab 0,5, ohne Verschiebung: Bruchteil (x, y) liegt im Feld
/// bei (500·x, 1000·y).
const BOUNDS: Rectangle = Rectangle {
    x: 0.0,
    y: 0.0,
    width: 600.0,
    height: 1100.0,
};

fn bei(x: f64, y: f64) -> Point {
    Point::new((500.0 * x) as f32, (1000.0 * y) as f32)
}

/// Die offene Seite als Vorlage für das Foto-Canvas (mit gezeichnetem leeren Bild).
fn foto_vorlage(app: &App) -> (OffeneSeite, lesepult_kern::ort::Projekt) {
    let mut o = offen(app).clone();
    o.bild = Some((
        iced::widget::image::Handle::from_rgba(1, 1, vec![255; 4]),
        1000,
        2000,
    ));
    o.ansicht = FotoAnsicht {
        s: 0.5,
        tx: 0.0,
        ty: 0.0,
    };
    o.feld = Some(BOUNDS.size());
    (o, app.projekt().unwrap().projekt.clone())
}

/// Spielt Ereignisse auf dem Foto-Canvas (Werkzeug „Lage“ an) und sammelt die Nachrichten.
fn ereignisse(app: &App, folge: &[(iced::Event, Point)]) -> Vec<Message> {
    let (o, projekt) = foto_vorlage(app);
    let foto = Foto::neu(&o, &[], &projekt, app.projekt().unwrap().workspace).mit_lage(true);
    let mut z = <Foto<'_> as Program<Message>>::State::default();
    folge
        .iter()
        .filter_map(|(e, p)| {
            foto.update(&mut z, e, BOUNDS, mouse::Cursor::Available(*p))
                .and_then(|a| a.into_inner().0)
        })
        .collect()
}

fn druck() -> iced::Event {
    iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
}

fn los() -> iced::Event {
    iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
}

fn bewegt(p: Point) -> iced::Event {
    iced::Event::Mouse(mouse::Event::CursorMoved { position: p })
}

fn tasten(m: Modifiers) -> iced::Event {
    iced::Event::Keyboard(keyboard::Event::ModifiersChanged(m))
}

fn taste(key: Key, modifiers: Modifiers) -> Option<Message> {
    app::taste(
        iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key: keyboard::key::Physical::Unidentified(
                keyboard::key::NativeCode::Unidentified,
            ),
            location: keyboard::Location::Standard,
            modifiers,
            text: None,
            repeat: false,
        }),
        event::Status::Ignored,
        window::Id::unique(),
    )
}

// ---------- Rahmen (allgemeines Bauteil) ----------

#[test]
fn rahmen_anfasser_aendern_x1() {
    let k = [0.2, 0.4, 0.6, 0.44];
    let tol = [0.01, 0.01];
    assert_eq!(griff_bei(k, [0.6, 0.42], tol), Some(Griff::Rechts));
    assert_eq!(griff_bei(k, [0.2, 0.4], tol), Some(Griff::ObenLinks));
    assert_eq!(griff_bei(k, [0.4, 0.44], tol), Some(Griff::Unten));
    assert_eq!(griff_bei(k, [0.4, 0.42], tol), Some(Griff::Innen));
    assert_eq!(griff_bei(k, [0.8, 0.42], tol), None);
    let mut r = RahmenZustand::default();
    assert!(r.greifen(k, [0.6, 0.42], tol));
    // Der rechte Anfasser ändert nur x1, auch wenn die Maus dabei senkrecht wandert.
    assert_eq!(r.ziehen([0.65, 0.45]), Some([0.2, 0.4, 0.65, 0.44]));
    assert_eq!(r.ziehen([0.7, 0.47]), Some([0.2, 0.4, 0.7, 0.44]));
    assert_eq!(
        r.loslassen(),
        Some(RahmenEreignis::RahmenGeaendert([0.2, 0.4, 0.7, 0.44]))
    );
    assert!(!r.aktiv());
    // Innenfläche verschiebt; Esc bricht ab.
    assert!(r.greifen(k, [0.4, 0.42], tol));
    assert_eq!(r.ziehen([0.5, 0.43]), Some([0.3, 0.41, 0.7, 0.45]));
    assert!(r.abbrechen());
    assert_eq!(r.loslassen(), None);
    // Ohne Bewegung kein Ereignis.
    assert!(r.greifen(k, [0.2, 0.4], tol));
    assert_eq!(r.loslassen(), None);
}

// ---------- Werkzeug „Lage“ ----------

#[test]
fn lage_ziehen_ein_rueckgaengig_schritt() {
    let (_d, mut app) = app_mit_bloecken();
    senden(&mut app, Message::ZeileWaehlen(Some(3)));
    senden(&mut app, Message::LageUmschalten);
    assert!(app.projekt().unwrap().lage);
    let kasten = zeilenkasten(&offen(&app).seite, 3).unwrap();
    assert!(nah(kasten[0], 0.62) && nah(kasten[2], 0.9425));
    // Rechter Anfasser von 0,9425 nach 0,97 in vielen kleinen Schritten.
    let y = (kasten[1] + kasten[3]) / 2.0;
    let mut folge = vec![(druck(), bei(0.9425, y))];
    for k in 1..=11 {
        let x = 0.9425 + 0.0025 * f64::from(k);
        folge.push((bewegt(bei(x, y + 0.002)), bei(x, y + 0.002)));
    }
    folge.push((los(), bei(0.97, y + 0.002)));
    let nachrichten = ereignisse(&app, &folge);
    assert_eq!(nachrichten.len(), 1, "{nachrichten:?}");
    assert!(matches!(
        nachrichten[0],
        Message::LageGeaendert { zeile: 3, .. }
    ));
    let vorher = schritte(&app);
    for m in nachrichten {
        senden(&mut app, m);
    }
    assert_eq!(feld(&app, 3, "x1"), json!(0.97));
    assert_eq!(feld(&app, 3, "x0"), json!(0.62));
    assert_eq!(feld(&app, 3, "y"), json!(0.39), "rechts ändert nur x1");
    assert_eq!(schritte(&app), vorher + 1, "ein Rückgängig-Schritt");
    assert!(offen(&app).geaendert);
    senden(&mut app, Message::Rueckgaengig);
    assert_eq!(feld(&app, 3, "x1"), json!(0.9425));

    // Oben ziehen ändert nur y (die Zeile wandert mit).
    let kasten = zeilenkasten(&offen(&app).seite, 3).unwrap();
    let mitte = (kasten[0] + kasten[2]) / 2.0;
    let nachrichten = ereignisse(
        &app,
        &[
            (druck(), bei(mitte, kasten[1])),
            (
                bewegt(bei(mitte + 0.05, kasten[1] - 0.01)),
                bei(mitte + 0.05, kasten[1] - 0.01),
            ),
            (los(), bei(mitte + 0.05, kasten[1] - 0.01)),
        ],
    );
    for m in nachrichten {
        senden(&mut app, m);
    }
    assert_eq!(feld(&app, 3, "y"), json!(0.38));
    assert_eq!(feld(&app, 3, "x0"), json!(0.62));
    assert_eq!(feld(&app, 3, "x1"), json!(0.9425));

    // Esc während des Ziehens bricht ab: keine Nachricht.
    let esc = iced::Event::Keyboard(keyboard::Event::KeyPressed {
        key: Key::Named(Named::Escape),
        modified_key: Key::Named(Named::Escape),
        physical_key: keyboard::key::Physical::Unidentified(
            keyboard::key::NativeCode::Unidentified,
        ),
        location: keyboard::Location::Standard,
        modifiers: Modifiers::empty(),
        text: None,
        repeat: false,
    });
    let kasten = zeilenkasten(&offen(&app).seite, 3).unwrap();
    let y = (kasten[1] + kasten[3]) / 2.0;
    let nachrichten = ereignisse(
        &app,
        &[
            (druck(), bei(kasten[2], y)),
            (bewegt(bei(0.99, y)), bei(0.99, y)),
            (esc, bei(0.99, y)),
            (los(), bei(0.99, y)),
        ],
    );
    assert!(nachrichten.is_empty(), "{nachrichten:?}");
}

#[test]
fn alt_ziehen_legt_zeile_an() {
    let (_d, mut app) = app_mit_bloecken();
    senden(&mut app, Message::LageUmschalten);
    let nachrichten = ereignisse(
        &app,
        &[
            (tasten(Modifiers::ALT), bei(0.15, 0.5)),
            (druck(), bei(0.15, 0.5)),
            (bewegt(bei(0.3, 0.51)), bei(0.3, 0.51)),
            (bewegt(bei(0.45, 0.52)), bei(0.45, 0.52)),
            (los(), bei(0.45, 0.52)),
        ],
    );
    assert_eq!(nachrichten.len(), 1, "{nachrichten:?}");
    let Message::LageNeu(k) = nachrichten[0] else {
        panic!("LageNeu erwartet: {nachrichten:?}");
    };
    assert_eq!(k, [0.15, 0.5, 0.45, 0.52]);
    let vorher = schritte(&app);
    senden(&mut app, Message::LageNeu(k));
    // hinter der Zeile, deren y darüber liegt (Zeile 5, y 0,42)
    assert_eq!(offen(&app).seite.zeilen_anzahl(), 6);
    assert_eq!(text(&app, 5), "");
    assert_eq!(feld(&app, 5, "y"), json!(0.51));
    assert_eq!(feld(&app, 5, "x0"), json!(0.15));
    assert_eq!(feld(&app, 5, "x1"), json!(0.45));
    assert_eq!(feld(&app, 5, "n"), json!(6));
    assert_eq!(offen(&app).auswahl, Some(5));
    assert_eq!(schritte(&app), vorher + 1);
    // Zwischen zwei Zeilen: hinter der mit dem nächsthöheren y.
    senden(&mut app, Message::LageNeu([0.7, 0.34, 0.9, 0.36]));
    assert_eq!(text(&app, 2), "");
    assert_eq!(feld(&app, 2, "y"), json!(0.35));
    assert_eq!(text(&app, 3), Z3);
}

#[test]
fn strg_klick_teilt() {
    let (_d, mut app) = app_mit_bloecken();
    senden(&mut app, Message::LageUmschalten);
    let kasten = zeilenkasten(&offen(&app).seite, 2).unwrap();
    let y = (kasten[1] + kasten[3]) / 2.0;
    let nachrichten = ereignisse(
        &app,
        &[
            (tasten(Modifiers::COMMAND), bei(0.62, y)),
            (bewegt(bei(0.62, y)), bei(0.62, y)),
            (druck(), bei(0.62, y)),
            (los(), bei(0.62, y)),
        ],
    );
    assert_eq!(nachrichten.len(), 1, "{nachrichten:?}");
    let Message::LageTeilen { zeile: 2, x } = nachrichten[0] else {
        panic!("LageTeilen erwartet: {nachrichten:?}");
    };
    assert!(nah(x, 0.62));
    let vorher = schritte(&app);
    senden(&mut app, Message::LageTeilen { zeile: 2, x });
    assert_eq!(text(&app, 2), "die Gd. Verwaltung");
    assert_eq!(text(&app, 3), "Leumund u. Vermögen");
    assert_eq!(feld(&app, 2, "x1"), json!(0.615));
    assert_eq!(feld(&app, 3, "x0"), json!(0.62));
    assert_eq!(feld(&app, 2, "id"), json!("z-00000003"));
    assert_eq!(offen(&app).auswahl, Some(3));
    assert_eq!(schritte(&app), vorher + 1);
    // Mitten in einem Block: an der Wortgrenze, die anteilig am nächsten liegt.
    let k = zeilenkasten(&offen(&app).seite, 0).unwrap();
    let x = k[0] + (k[2] - k[0]) * 0.55;
    senden(&mut app, Message::LageTeilen { zeile: 0, x });
    assert_eq!(text(&app, 0), "Der");
    assert_eq!(text(&app, 1), "Pflegschaftsrath");
}

#[test]
fn entf_loescht_leere_sofort_mit_text_nach_rueckfrage() {
    assert!(matches!(
        taste(Key::Named(Named::Delete), Modifiers::empty()),
        Some(Message::Entf)
    ));
    assert!(matches!(
        taste(Key::Named(Named::ArrowUp), Modifiers::ALT),
        Some(Message::ZeileNachOben)
    ));
    assert!(matches!(
        taste(Key::Named(Named::ArrowDown), Modifiers::ALT),
        Some(Message::ZeileNachUnten)
    ));
    assert!(matches!(
        taste(Key::Character("l".into()), Modifiers::empty()),
        Some(Message::LageUmschalten)
    ));
    let (_d, mut app) = app_mit_bloecken();
    senden(&mut app, Message::ZeileWaehlen(Some(1)));
    senden(&mut app, Message::ZeileDarunter);
    assert_eq!(offen(&app).auswahl, Some(2));
    assert_eq!(text(&app, 2), "");
    assert_eq!(feld(&app, 2, "y"), json!(0.345));
    // leer: sofort
    senden(&mut app, Message::ZeileLoeschen);
    assert!(app.dialog.is_none());
    assert_eq!(texte(&app).len(), 5);
    assert_eq!(text(&app, 2), Z3);
    // mit Text: erst die Frage
    senden(&mut app, Message::ZeileWaehlen(Some(3)));
    senden(&mut app, Message::ZeileLoeschen);
    assert!(
        matches!(app.dialog, Some(Dialog::ZeileLoeschen { zeile: 3, .. })),
        "{:?}",
        app.dialog
    );
    assert_eq!(texte(&app).len(), 5);
    // Abbrechen (Esc)
    senden(&mut app, Message::MenueSchliessen);
    assert!(app.dialog.is_none());
    assert_eq!(texte(&app).len(), 5);
    senden(&mut app, Message::ZeileLoeschen);
    senden(&mut app, Message::ZeileLoeschenBestaetigt);
    assert!(app.dialog.is_none());
    assert_eq!(texte(&app).len(), 4);
    assert_eq!(text(&app, 3), "betr.");
    assert!(
        meldung(&app).contains("der Anna Muster"),
        "{}",
        meldung(&app)
    );
    senden(&mut app, Message::Rueckgaengig);
    assert_eq!(text(&app, 3), "der Anna Muster");
}

#[test]
fn befehle_ueber_den_zentralen_weg() {
    let (_d, mut app) = app_mit_bloecken();
    senden(&mut app, Message::ZeileWaehlen(Some(3)));
    senden(&mut app, Message::ZeileNachOben);
    assert_eq!(text(&app, 2), "der Anna Muster");
    assert_eq!(offen(&app).auswahl, Some(2));
    assert_eq!(feld(&app, 2, "n"), json!(3));
    assert_eq!(feld(&app, 2, "y"), json!(0.39), "Lage bleibt");
    senden(&mut app, Message::ZeileNachUnten);
    assert_eq!(text(&app, 3), "der Anna Muster");
    // Zeile darüber übernimmt den Block der Zeile.
    senden(&mut app, Message::ZeileDarueber);
    assert_eq!(offen(&app).auswahl, Some(3));
    assert_eq!(feld(&app, 3, "x0"), json!(0.62));
    assert_eq!(feld(&app, 3, "y"), json!(0.375));
    senden(&mut app, Message::ZeileLoeschen);
    // Teilen ohne Feld: am ersten Tab
    senden(&mut app, Message::ZeileWaehlen(Some(2)));
    senden(&mut app, Message::ZeileTeilen);
    assert_eq!(text(&app, 2), "die Gd. Verwaltung");
    assert_eq!(text(&app, 3), "Leumund u. Vermögen");
    assert_eq!(feld(&app, 3, "x0"), json!(0.62));
    senden(&mut app, Message::ZeileWaehlen(Some(2)));
    senden(&mut app, Message::ZeilenZusammenfuehren);
    assert_eq!(text(&app, 2), "die Gd. Verwaltung\tLeumund u. Vermögen");
    assert_eq!(texte(&app).len(), 5);
    // Ohne Tab: Meldung, nichts geteilt.
    senden(&mut app, Message::ZeileWaehlen(Some(3)));
    let vorher = offen(&app).seite.clone();
    senden(&mut app, Message::ZeileTeilen);
    assert_eq!(offen(&app).seite, vorher);
    assert!(meldung(&app).contains("Lage"), "{}", meldung(&app));
    // Menüeinträge der Systemleiste
    for (id, m) in [
        ("zeile-darueber", "ZeileDarueber"),
        ("zeile-darunter", "ZeileDarunter"),
        ("zeile-teilen", "ZeileTeilen"),
        ("zeile-zusammenfuehren", "ZeilenZusammenfuehren"),
        ("zeile-nach-oben", "ZeileNachOben"),
        ("zeile-nach-unten", "ZeileNachUnten"),
        ("zeile-loeschen", "ZeileLoeschen"),
    ] {
        assert!(menueleiste::IDS.contains(&id), "{id}");
        let n = menueleiste::nachricht(id).unwrap();
        assert_eq!(format!("{n:?}"), m);
    }
}

#[test]
fn markierung_nur_ueber_x0_x1() {
    let s = Seite::aus_bytes(seite_json().to_string().as_bytes()).unwrap();
    match zeilen_markierung(&s, 3, 0.03) {
        Some(Markierung::Band { x0, x1, .. }) => {
            assert!(nah(x0, 0.62) && nah(x1, 0.9425), "{x0} {x1}");
        }
        m => panic!("Band erwartet: {m:?}"),
    }
    // Sichtbar ist nur, was waagerecht im Ausschnitt liegt.
    assert_eq!(sichtbare_zeilen(&s, [0.0, 0.0, 0.5, 1.0]), vec![0, 1, 2]);
    assert_eq!(sichtbare_zeilen(&s, [0.7, 0.0, 1.0, 1.0]), vec![2, 3, 4]);
    // Kasten: [x0, y − h/2, x1, y + h/2] mit h = 0,8 × Zeilenhöhe; ohne x0/x1 die Hälfte
    // bei seite_teil, sonst [0,03; 0,97].
    let k = zeilenkasten(&s, 3).unwrap();
    assert!(nah(k[1], 0.39 - 0.012) && nah(k[3], 0.39 + 0.012), "{k:?}");
    let ohne = Seite::aus_bytes(
        json!({"bund": 0.52, "zeilen": [
            {"n": 1, "y": 0.3, "text": "a"},
            {"n": 2, "y": 0.3, "seite_teil": "rechts", "text": "b"}
        ]})
        .to_string()
        .as_bytes(),
    )
    .unwrap();
    let k = zeilenkasten_von(&ohne, 0, 0.025).unwrap();
    assert!(nah(k[0], 0.03) && nah(k[2], 0.97), "{k:?}");
    let k = zeilenkasten_von(&ohne, 1, 0.025).unwrap();
    assert!(nah(k[0], 0.52) && nah(k[2], 1.0), "{k:?}");
}

#[test]
fn gesperrt_aendert_nichts() {
    let (_d, mut app) = app_mit_bloecken();
    senden(&mut app, Message::LageUmschalten);
    senden(&mut app, Message::ZeileWaehlen(Some(3)));
    let vorher = offen(&app).seite.clone();
    // Notfassung offen (R45)
    offen_mut(&mut app).notfassung = true;
    for m in [
        Message::LageGeaendert {
            zeile: 3,
            kasten: [0.5, 0.38, 0.97, 0.4],
        },
        Message::LageNeu([0.1, 0.5, 0.4, 0.52]),
        Message::LageTeilen { zeile: 2, x: 0.62 },
        Message::ZeileDarunter,
        Message::ZeileDarueber,
        Message::ZeileTeilen,
        Message::ZeilenZusammenfuehren,
        Message::ZeileNachOben,
        Message::ZeileNachUnten,
        Message::ZeileLoeschen,
    ] {
        app.meldung = None;
        let name = format!("{m:?}");
        senden(&mut app, m);
        assert_eq!(offen(&app).seite, vorher, "{name}");
        assert_eq!(meldung(&app), NOTFASSUNG_OFFEN.t(), "{name}");
        assert!(app.dialog.is_none(), "{name}");
    }
    offen_mut(&mut app).notfassung = false;
    // Eine andere Seite lädt (R40)
    app.projekt_mut().unwrap().oeffnet = Some("andere.json".into());
    senden(
        &mut app,
        Message::LageGeaendert {
            zeile: 3,
            kasten: [0.5, 0.38, 0.97, 0.4],
        },
    );
    assert_eq!(offen(&app).seite, vorher);
    assert_eq!(meldung(&app), SEITE_LAEDT.t());
    assert!(!offen(&app).geaendert);
}

#[test]
fn editor_teilen_an_schreibmarke() {
    let (_d, mut app) = app_mit_bloecken();
    senden(&mut app, Message::Bearbeiten(3));
    let e = offen(&app).editor.as_ref().expect("Editor offen");
    let k = e.modell.klartext();
    let i = e.modell.byte_zu_index(k.find("Muster").unwrap()).unwrap();
    offen_mut(&mut app).editor.as_mut().unwrap().waehlen(i, i);
    // Getipptes, noch nicht übernommen, wird erst übernommen.
    senden(
        &mut app,
        Message::EditorAktion(Action::Edit(Edit::Insert('!'))),
    );
    let vorher = schritte(&app);
    senden(&mut app, Message::ZeileTeilen);
    assert_eq!(text(&app, 3), "der Anna !");
    assert_eq!(text(&app, 4), "Muster");
    assert_eq!(feld(&app, 3, "id"), json!("z-00000004"));
    assert_eq!(feld(&app, 4, "y"), json!(0.39));
    // Das Feld steht danach in der neuen Zeile, Schreibmarke am Anfang.
    let e = offen(&app)
        .editor
        .as_ref()
        .expect("Editor in der neuen Zeile");
    assert_eq!(e.zeile, 4);
    assert!(
        e.id.is_some(),
        "die neue Zeile hat eine id, damit der Editor ihr folgt"
    );
    assert_eq!(feld(&app, 4, "id"), json!(e.id.clone().unwrap()));
    assert_eq!(e.auswahl(), (0, 0));
    assert_eq!(schritte(&app), vorher + 2, "Bearbeiten und Teilen");
}

/// Nach „Neu laden“ ohne die Zeile des Editors steht das Feld nicht in einer anderen
/// Zeile; der Text bleibt.
#[test]
fn verwaister_editor_steht_nicht_in_fremder_zeile() {
    let (_d, mut app) = app_mit_bloecken();
    senden(&mut app, Message::Bearbeiten(3));
    senden(
        &mut app,
        Message::EditorAktion(Action::Edit(Edit::Insert('!'))),
    );
    let mut neu = seite_json();
    neu["zeilen"].as_array_mut().unwrap().remove(3);
    let neu = Seite::aus_bytes(neu.to_string().as_bytes()).unwrap();
    assert!(!offen_mut(&mut app).neu_geladen(neu, "abc".into()));
    let o = offen(&app);
    let e = o.editor.as_ref().expect("Text bleibt im Feld");
    assert!(e.verwaist);
    assert!(e.inhalt.text().contains("der Anna Muster!"));
    assert_eq!(lesepult_app::abschrift::feld_in_zeile(o), None);
    // Fertig übernimmt nichts, die Meldung nennt den Text zum Kopieren.
    senden(&mut app, Message::EditorFertig);
    assert!(offen(&app).editor.is_some());
    assert!(
        meldung(&app).contains("der Anna Muster!"),
        "{}",
        meldung(&app)
    );
    assert_eq!(texte(&app)[3], "betr.");
}

/// Die Ansicht mit Werkzeug „Lage“ und Löschfrage lässt sich zeichnen.
#[test]
fn ansicht_mit_lage_und_frage() {
    let (_d, mut app) = app_mit_bloecken();
    senden(&mut app, Message::LageUmschalten);
    senden(&mut app, Message::ZeileWaehlen(Some(3)));
    // Task 25o: kein Knopf „Lage“ mehr; die Kästen sind zu sehen, bis dieselbe Taste sie
    // wieder ausblendet.
    assert!(app.projekt().unwrap().lage);
    let mut ui = gemeinsam::ui(&app);
    assert!(ui.find("Lage").is_err());
    drop(ui);
    senden(&mut app, Message::ZeileLoeschen);
    let mut ui = gemeinsam::ui(&app);
    assert!(ui.find("Zeile 4 mit Text löschen?").is_ok());
    assert!(ui.find("Löschen").is_ok());
    assert!(ui.find("Abbrechen").is_ok());
    // Die Erklärung steht im Tooltip, nicht dauerhaft.
    assert!(ui.find("Die Zeile und ihr Text werden entfernt.").is_err());
}

/// Oben/unten ziehen ändert nur `y`: Eine Zeile ohne eigene Lage bekommt dabei kein
/// `x0`/`x1` (die Kanten des Kastens sind dann nur die Hälfte bzw. der Rand).
#[test]
fn hoehe_ziehen_setzt_kein_x0_x1() {
    let (_d, mut app) = app_mit_bloecken();
    let z = offen_mut(&mut app).seite.zeile_mut(1).unwrap();
    z.shift_remove("x0");
    z.shift_remove("x1");
    let k = zeilenkasten(&offen(&app).seite, 1).unwrap();
    senden(
        &mut app,
        Message::LageGeaendert {
            zeile: 1,
            kasten: [k[0], k[1] + 0.01, k[2], k[3] + 0.01],
        },
    );
    assert_eq!(feld(&app, 1, "y"), json!(0.34));
    let z = offen(&app).seite.zeile(1).unwrap();
    assert!(!z.contains_key("x0") && !z.contains_key("x1"), "{z:?}");
}

// ---------- Fix-Runde 1 ----------

/// Ein Klick mit leichtem Zittern im Werkzeug „Lage“ schreibt nichts (Schwelle
/// `KLICK_WEG` in Bildschirmpunkten wie beim Verschieben).
#[test]
fn zitternder_klick_schreibt_nichts() {
    let (_d, mut app) = app_mit_bloecken();
    senden(&mut app, Message::ZeileWaehlen(Some(3)));
    senden(&mut app, Message::LageUmschalten);
    let k = zeilenkasten(&offen(&app).seite, 3).unwrap();
    let y = (k[1] + k[3]) / 2.0;
    let p = bei(k[2], y);
    let q = Point::new(p.x + 1.0, p.y);
    let nachrichten = ereignisse(&app, &[(druck(), p), (bewegt(q), q), (los(), q)]);
    assert!(nachrichten.is_empty(), "{nachrichten:?}");
    // Auch in der Innenfläche.
    let m = bei((k[0] + k[2]) / 2.0, y);
    let n = Point::new(m.x, m.y + 1.0);
    let nachrichten = ereignisse(&app, &[(druck(), m), (bewegt(n), n), (los(), n)]);
    assert!(nachrichten.is_empty(), "{nachrichten:?}");
}

/// Unbewegte Kanten bleiben genau (nicht gerundet), und ein Ziehen nur in x schreibt `y`
/// nicht neu.
#[test]
fn unbewegte_kanten_bleiben_genau() {
    let k = [0.123456, 0.400001, 0.6, 0.440009];
    let mut r = RahmenZustand::default();
    assert!(r.greifen(k, [0.6, 0.42], [0.01, 0.01]));
    assert_eq!(
        r.ziehen([0.65, 0.42]),
        Some([0.123456, 0.400001, 0.65, 0.440009])
    );

    let (_d, mut app) = app_mit_bloecken();
    offen_mut(&mut app)
        .seite
        .zeile_mut(3)
        .unwrap()
        .insert("y".into(), json!(0.390007));
    let k = zeilenkasten(&offen(&app).seite, 3).unwrap();
    senden(
        &mut app,
        Message::LageGeaendert {
            zeile: 3,
            kasten: [k[0], k[1], 0.97, k[3]],
        },
    );
    assert_eq!(feld(&app, 3, "x1"), json!(0.97));
    assert_eq!(feld(&app, 3, "y"), json!(0.390007));
    assert_eq!(feld(&app, 3, "x0"), json!(0.62));
}

/// „Löschen“ in der Frage löscht nichts, wenn sich die Zeile inzwischen geändert hat.
#[test]
fn loeschen_bestaetigt_prueft_zeile() {
    let (_d, mut app) = app_mit_bloecken();
    senden(&mut app, Message::ZeileWaehlen(Some(3)));
    senden(&mut app, Message::ZeileLoeschen);
    assert!(matches!(app.dialog, Some(Dialog::ZeileLoeschen { .. })));
    offen_mut(&mut app)
        .seite
        .zeile_mut(3)
        .unwrap()
        .insert("text".into(), json!("der Anna Muster geb."));
    senden(&mut app, Message::ZeileLoeschenBestaetigt);
    assert!(app.dialog.is_none());
    assert_eq!(texte(&app).len(), 5);
    assert!(
        meldung(&app).contains("nicht gelöscht"),
        "{}",
        meldung(&app)
    );
}

/// Neue Zeilen (darüber, darunter, Alt+Ziehen, Teilen) bekommen im selben Schritt eine id,
/// damit ein Feld ihnen auch nach „Neu laden“ folgt.
#[test]
fn neue_zeilen_haben_id() {
    let (_d, mut app) = app_mit_bloecken();
    senden(&mut app, Message::ZeileWaehlen(Some(1)));
    let vorher = schritte(&app);
    senden(&mut app, Message::ZeileDarunter);
    assert!(
        feld(&app, 2, "id")
            .as_str()
            .is_some_and(|i| i.starts_with("z-"))
    );
    senden(&mut app, Message::ZeileDarueber);
    assert!(
        feld(&app, 2, "id")
            .as_str()
            .is_some_and(|i| i.starts_with("z-"))
    );
    senden(&mut app, Message::LageNeu([0.7, 0.34, 0.9, 0.36]));
    let i = offen(&app).auswahl.unwrap();
    assert!(feld(&app, i, "id").as_str().is_some());
    senden(&mut app, Message::LageTeilen { zeile: 0, x: 0.3 });
    assert!(feld(&app, 1, "id").as_str().is_some());
    assert_eq!(schritte(&app), vorher + 4);
}

/// Alt+↑/↓ wirkt nicht, solange die Suche der Seitenübersicht gilt (ein Textfeld fängt
/// ↑/↓ nicht ab): dort gibt es keine gewählte Zeile zum Verschieben.
#[test]
fn alt_pfeil_nicht_in_der_suche() {
    let (_d, mut app) = app_mit_bloecken();
    senden(&mut app, Message::ZeileWaehlen(Some(3)));
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Seiten));
    let m = taste(Key::Named(keyboard::key::Named::ArrowUp), Modifiers::ALT).unwrap();
    senden(&mut app, m);
    assert_eq!(text(&app, 3), "der Anna Muster");
}
