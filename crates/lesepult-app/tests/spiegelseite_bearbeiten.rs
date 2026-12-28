//! Task 25h: Spiegelseite – Bearbeiten wie im Textprogramm. Seiten erfunden, keine echten
//! Fotos; alles unter `tempfile`.

mod gemeinsam;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gemeinsam::{app_mit_dickert, senden};
use iced::keyboard::{self, Key, Modifiers};
use iced::{Event, Point, Size, Task, event, window};
use lesepult_app::app::{self, App, Message, Workspace};
use lesepult_app::felder_werkzeug::FeldNachricht;
use lesepult_app::foto::{Abbildung, FotoAnsicht};
use lesepult_app::inspektor::InspektorReiter;
use lesepult_app::inspektor_unsicher::gezeigte_stelle;
use lesepult_app::pruefen::OffeneSeite;
use lesepult_app::speicherdienst::NOTFASSUNG_OFFEN;
use lesepult_app::spiegelseite::bearbeiten::{self, HOEHER_GESPERRT, Wohin};
use lesepult_app::spiegelseite::treffer::{self, Klick, punkt_von};
use lesepult_app::spiegelseite::{self, Bau, SpiegelNachricht, bauen, schriften_laden};
use lesepult_app::zusaetze::kontext::KontextMut;
use lesepult_app::zusaetze::{Zusatz, ZusatzNachricht};
use lesepult_kern::felder::felder;
use lesepult_kern::schreibmarke::Marke;
use lesepult_kern::seite::Seite;
use lesepult_kern::zeilenmodell::FormatArt;
use lesepult_kern::zusatz::ZusatzId;
use serde_json::{Value, json};

const SAM_9001: &str = "VI/SAM_9001.json";
const SAM_9002: &str = "VI/SAM_9002.json";
/// Größe des gezeichneten Fotos (Bildpunkte).
const BILD: Size = Size {
    width: 1000.0,
    height: 1500.0,
};

fn seite(v: &Value) -> Seite {
    Seite::aus_bytes(v.to_string().as_bytes()).unwrap()
}

/// Erfundene Seite mit zwei Feldern: links drei Zeilen (die mittlere leer), rechts zwei
/// (die zweite leer).
fn zweifelder() -> Seite {
    seite(&json!({
        "felder": [{"id": "f-1", "kasten": [0.05, 0.05, 0.6, 0.5]},
                   {"id": "f-2", "kasten": [0.65, 0.05, 0.95, 0.5]}],
        "zeilen": [
            {"n": 1, "y": 0.10, "x0": 0.08, "x1": 0.55, "text": "Johann Bauer", "feld": "f-1"},
            {"n": 2, "y": 0.15, "x0": 0.08, "x1": 0.55, "text": "", "feld": "f-1"},
            {"n": 3, "y": 0.20, "x0": 0.08, "x1": 0.55, "text": "Anna Muster", "feld": "f-1"},
            {"n": 4, "y": 0.10, "x0": 0.68, "x1": 0.93, "text": "Zellingen", "feld": "f-2"},
            {"n": 5, "y": 0.15, "x0": 0.68, "x1": 0.93, "text": "", "feld": "f-2"}
        ]
    }))
}

fn offen(app: &App) -> &OffeneSeite {
    app.projekt().unwrap().offen.as_ref().unwrap()
}

fn offen_mut(app: &mut App) -> &mut OffeneSeite {
    app.projekt_mut().unwrap().offen.as_mut().unwrap()
}

/// Ein Foto der Seite, ohne Datei (nur die Größe zählt).
fn foto_setzen(o: &mut OffeneSeite, feld: Size) {
    let pixel = vec![255u8; 4 * 4 * 4];
    o.bild = Some((
        iced::widget::image::Handle::from_rgba(4, 4, pixel),
        BILD.width as u32,
        BILD.height as u32,
    ));
    o.feld = Some(feld);
    o.spiegel_feld = Some(feld);
}

/// Dickert-Projekt, SAM_9001 offen (Prüfen), die Seite durch `s` ersetzt, mit Foto.
fn mit_seite(s: Seite) -> (tempfile::TempDir, tempfile::TempDir, App) {
    let (d, a, mut app, _, _) = app_mit_dickert();
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Pruefen));
    senden(&mut app, Message::SeiteOeffnen(SAM_9001.into()));
    assert_eq!(offen(&app).rel, SAM_9001);
    offen_mut(&mut app).seite = s;
    offen_mut(&mut app).revision += 1;
    foto_setzen(offen_mut(&mut app), Size::new(700.0, 900.0));
    offen_mut(&mut app).ansicht = FotoAnsicht {
        s: 0.6,
        tx: 10.0,
        ty: 5.0,
    };
    (d, a, app)
}

/// Abbildung wie die Spiegelseite in [`mit_seite`] (gekoppelt: die des Fotos).
fn abbildung() -> Abbildung {
    FotoAnsicht {
        s: 0.6,
        tx: 10.0,
        ty: 5.0,
    }
    .abbildung(Size::new(700.0, 900.0), BILD)
}

fn bau(s: &Seite) -> Bau {
    schriften_laden();
    bauen(s, f64::from(BILD.width / BILD.height), &[])
}

fn pt(a: &Abbildung, x: f64, y: f64) -> Point {
    let (fx, fy) = a.bruch_zu_feld(x, y);
    Point::new(fx, fy)
}

fn spiegel(app: &mut App, n: SpiegelNachricht) {
    senden(app, Message::Spiegel(n));
}

/// Klick auf die Stelle `pos` der Zeile `zeile` (mit ⇧: markieren).
fn klick(app: &mut App, zeile: usize, pos: usize, erweitern: bool) {
    spiegel(
        app,
        SpiegelNachricht::Klick {
            klick: Klick::Marke {
                marke: Marke { zeile, pos },
                stelle: None,
            },
            erweitern,
        },
    );
}

fn tippen(app: &mut App, s: &str) {
    for c in s.chars() {
        spiegel(app, SpiegelNachricht::Tippen(c.to_string()));
    }
}

/// Die Tipp-Pause ist vorbei.
fn pause(app: &mut App) {
    spiegel(
        app,
        SpiegelNachricht::Pause(Instant::now() + Duration::from_millis(1100)),
    );
}

/// Text der Zeile `i` der Seite (übernommen).
fn text(app: &App, i: usize) -> String {
    offen(app).seite.zeile(i).unwrap()["text"]
        .as_str()
        .unwrap()
        .to_string()
}

fn text_von(app: &App, i: usize) -> String {
    text(app, i)
}

/// Text der Zeile `i`, wie die Spiegelseite sie zeigt (mit der offenen Zeile).
fn gezeigt(app: &App, i: usize) -> String {
    bearbeiten::anzeige(offen(app)).zeile(i).unwrap()["text"]
        .as_str()
        .unwrap()
        .to_string()
}

fn schritte(app: &App) -> usize {
    offen(app).verlauf.zurueck.len()
}

fn marke(app: &App) -> Marke {
    offen(app).schreibmarke.as_ref().unwrap().auswahl.marke
}

fn meldung(app: &App) -> String {
    app.meldung
        .as_ref()
        .map(|m| m.text.clone())
        .unwrap_or_default()
}

fn druck(key: Key, modifiers: Modifiers, text: Option<&str>) -> Event {
    Event::Keyboard(keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: keyboard::key::Physical::Unidentified(
            keyboard::key::NativeCode::Unidentified,
        ),
        location: keyboard::Location::Standard,
        modifiers,
        text: text.map(Into::into),
        repeat: false,
    })
}

/// Simuliert Ereignisse auf der Spiegelseite der App (nach einem Klick bei `fokus`, der
/// der Spiegelseite den Fokus gibt) und gibt die Nachrichten zurück (ohne sie an die App
/// zu geben).
fn auf_spiegelseite(app: &App, fokus: Option<Point>, ereignisse: Vec<Event>) -> Vec<Message> {
    let tab = app.projekt().unwrap();
    let o = offen(app);
    let mut ui = iced_test::simulator::Simulator::with_size(
        iced::Settings::default(),
        (700.0, 900.0),
        spiegelseite::ansicht(tab, o),
    );
    if let Some(p) = fokus {
        ui.point_at(p);
        let _ = ui.simulate([
            Event::Mouse(iced::mouse::Event::CursorMoved { position: p }),
            Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left)),
            Event::Mouse(iced::mouse::Event::ButtonReleased(
                iced::mouse::Button::Left,
            )),
        ]);
    }
    let _ = ui.simulate(ereignisse);
    ui.into_messages().collect()
}

/// Zeichnet `nach_wortaenderung` auf.
#[derive(Debug)]
struct Schreiber(Arc<Mutex<Vec<(String, String)>>>);

impl Zusatz for Schreiber {
    fn id(&self) -> ZusatzId {
        ZusatzId::Diktat
    }
    fn name(&self) -> &'static str {
        "Schreiber"
    }
    fn update(&mut self, _n: ZusatzNachricht, _k: &mut KontextMut<'_>) -> Task<Message> {
        Task::none()
    }
    fn nach_wortaenderung(&mut self, _k: &mut KontextMut<'_>, alt: &str, neu: &str) {
        self.0.lock().unwrap().push((alt.into(), neu.into()));
    }
}

// ---------- Schwebende Marke, Tippen, Übernehmen ----------

/// Klick in freie Fläche: ohne Tippen entsteht keine Zeile. Das erste Zeichen legt die
/// Zeile an (Lage = Klickstelle, `feld` = Feld des Klicks), zusammen mit dem Getippten
/// ein Rückgängig-Schritt.
#[test]
fn schwebende_marke_erstes_zeichen_legt_zeile_an() {
    let (_d, _a, mut app) = mit_seite(zweifelder());
    let a = abbildung();
    let b = bau(&offen(&app).seite);
    let Some(Klick::Schwebend(sw)) = treffer::klick(&b, &a, pt(&a, 0.3, 0.4)) else {
        panic!("schwebende Marke erwartet");
    };
    assert_eq!(sw.marke.zeile, 3, "nach der letzten Zeile von Feld 1");
    let schwebend = |app: &mut App| {
        spiegel(
            app,
            SpiegelNachricht::Klick {
                klick: Klick::Schwebend(sw.clone()),
                erweitern: false,
            },
        );
    };
    // ohne Tippen keine Zeile
    schwebend(&mut app);
    klick(&mut app, 0, 0, false);
    assert_eq!(offen(&app).seite, zweifelder());
    assert!(!offen(&app).geaendert);

    let vorher = schritte(&app);
    schwebend(&mut app);
    tippen(&mut app, "Jo");
    assert_eq!(
        gezeigt(&app, 3),
        "Jo",
        "die Spiegelseite zeigt die neue Zeile"
    );
    assert_eq!(marke(&app), Marke { zeile: 3, pos: 2 });
    pause(&mut app);
    let o = offen(&app);
    assert_eq!(o.seite.zeilen_anzahl(), 6);
    let z = o.seite.zeile(3).unwrap();
    assert_eq!(z["text"], "Jo");
    assert_eq!(z["feld"], "f-1");
    assert!((z["y"].as_f64().unwrap() - 0.4).abs() < 1e-3, "{z:?}");
    assert!((z["x0"].as_f64().unwrap() - 0.3).abs() < 1e-3, "{z:?}");
    assert_eq!(text(&app, 4), "Zellingen");
    assert_eq!(schritte(&app), vorher + 1, "ein Schritt: Zeile und Text");
    senden(&mut app, Message::Rueckgaengig);
    assert_eq!(offen(&app).seite, zweifelder());
}

/// Alt+Ziehen zeichnet auch auf der Spiegelseite ein Feld.
#[test]
fn alt_ziehen_feld_auf_spiegelseite() {
    let (_d, _a, mut app) = mit_seite(zweifelder());
    let a = abbildung();
    let (von, bis) = (pt(&a, 0.1, 0.6), pt(&a, 0.5, 0.8));
    let n: Vec<Message> = {
        let tab = app.projekt().unwrap();
        let mut ui = iced_test::simulator::Simulator::with_size(
            iced::Settings::default(),
            (700.0, 900.0),
            spiegelseite::ansicht(tab, offen(&app)),
        );
        ui.point_at(von);
        let _ = ui.simulate([
            Event::Keyboard(keyboard::Event::ModifiersChanged(Modifiers::ALT)),
            Event::Mouse(iced::mouse::Event::CursorMoved { position: von }),
            Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left)),
        ]);
        ui.point_at(bis);
        let _ = ui.simulate([
            Event::Mouse(iced::mouse::Event::CursorMoved { position: bis }),
            Event::Mouse(iced::mouse::Event::ButtonReleased(
                iced::mouse::Button::Left,
            )),
        ]);
        ui.into_messages().collect()
    };
    let neu = n
        .iter()
        .find_map(|m| match m {
            Message::Feld(FeldNachricht::Neu(k)) => Some(*k),
            _ => None,
        })
        .unwrap_or_else(|| panic!("kein neues Feld: {n:?}"));
    for (x, y) in neu.iter().zip([0.1, 0.6, 0.5, 0.8]) {
        assert!((x - y).abs() < 0.005, "{neu:?}");
    }
    assert!(
        !n.iter()
            .any(|m| matches!(m, Message::Spiegel(SpiegelNachricht::Klick { .. }))),
        "Alt+Ziehen setzt keine Schreibmarke: {n:?}"
    );
    senden(&mut app, Message::Feld(FeldNachricht::Neu(neu)));
    assert_eq!(felder(&offen(&app).seite).len(), 3);
}

/// Fünf Zeichen, dann 1 s Pause: übernommen, ein Rückgängig-Schritt. Vor der Pause ist
/// die Seite unverändert (das Getippte steht im Modell der offenen Zeile).
#[test]
fn tippen_und_pause_ein_schritt() {
    let (_d, _a, mut app) = mit_seite(zweifelder());
    let vorher = schritte(&app);
    klick(&mut app, 0, 12, false);
    tippen(&mut app, " sen.");
    assert_eq!(text(&app, 0), "Johann Bauer", "noch nicht übernommen");
    assert_eq!(gezeigt(&app, 0), "Johann Bauer sen.");
    assert!(!offen(&app).geaendert);
    assert_eq!(marke(&app), Marke { zeile: 0, pos: 17 });
    // eine kurze Pause übernimmt nicht
    spiegel(&mut app, SpiegelNachricht::Pause(Instant::now()));
    assert_eq!(text(&app, 0), "Johann Bauer");
    pause(&mut app);
    assert_eq!(text(&app, 0), "Johann Bauer sen.");
    assert_eq!(schritte(&app), vorher + 1);
    assert!(offen(&app).spiegel.zeile.is_none());
    // weitertippen nach der Pause: ein eigener Schritt
    tippen(&mut app, "!");
    pause(&mut app);
    assert_eq!(text(&app, 0), "Johann Bauer sen.!");
    assert_eq!(schritte(&app), vorher + 2);
    senden(&mut app, Message::Rueckgaengig);
    assert_eq!(text(&app, 0), "Johann Bauer sen.");
    senden(&mut app, Message::Rueckgaengig);
    assert_eq!(text(&app, 0), "Johann Bauer");
}

/// Verlässt die Schreibmarke die Zeile (Klick, Pfeil), wird übernommen; das geänderte
/// Wort geht an die Zusätze.
#[test]
fn marke_verlaesst_zeile_uebernimmt() {
    let (_d, _a, mut app) = mit_seite(zweifelder());
    let protokoll = Arc::new(Mutex::new(Vec::new()));
    app.projekt_mut()
        .unwrap()
        .zusaetze
        .push(Box::new(Schreiber(protokoll.clone())));
    klick(&mut app, 0, 6, false);
    tippen(&mut app, "es");
    klick(&mut app, 0, 2, false);
    assert_eq!(
        text(&app, 0),
        "Johann Bauer",
        "in derselben Zeile bleibt sie offen"
    );
    klick(&mut app, 2, 11, false);
    assert_eq!(text(&app, 0), "Johannes Bauer");
    assert_eq!(
        *protokoll.lock().unwrap(),
        vec![("Johann".to_string(), "Johannes".to_string())]
    );
    tippen(&mut app, "!");
    spiegel(
        &mut app,
        SpiegelNachricht::Bewegen {
            wohin: Wohin::Rechts,
            erweitern: false,
        },
    );
    assert_eq!(text(&app, 2), "Anna Muster!");
    assert_eq!(marke(&app), Marke { zeile: 3, pos: 0 });
    // ↑/↓ (Ziel aus dem Widget) ebenso
    tippen(&mut app, "Z");
    spiegel(
        &mut app,
        SpiegelNachricht::Gehe {
            marke: Marke { zeile: 4, pos: 0 },
            erweitern: false,
        },
    );
    assert_eq!(text(&app, 3), "ZZellingen");
}

/// Enter am Zeilenende: ist die nächste Zeile im Feld leer, dorthin; sonst eine neue
/// Zeile darunter. Enter mitten in der Zeile teilt.
#[test]
fn enter_fuellt_naechste_leere_zeile() {
    let (_d, _a, mut app) = mit_seite(zweifelder());
    klick(&mut app, 0, 12, false);
    tippen(&mut app, " sen.");
    spiegel(&mut app, SpiegelNachricht::Enter);
    assert_eq!(text(&app, 0), "Johann Bauer sen.");
    assert_eq!(marke(&app), Marke { zeile: 1, pos: 0 });
    assert_eq!(offen(&app).seite.zeilen_anzahl(), 5, "nur gesprungen");
    tippen(&mut app, "Maria");
    spiegel(&mut app, SpiegelNachricht::Enter);
    assert_eq!(text(&app, 1), "Maria");
    assert_eq!(marke(&app), Marke { zeile: 2, pos: 0 });
    assert_eq!(offen(&app).seite.zeilen_anzahl(), 6, "neue Zeile darunter");
    assert_eq!(text(&app, 2), "");
    assert_eq!(text(&app, 3), "Anna Muster");
    assert_eq!(offen(&app).seite.zeile(2).unwrap()["feld"], "f-1");
    // mitten in der Zeile: teilen
    klick(&mut app, 3, 4, false);
    spiegel(&mut app, SpiegelNachricht::Enter);
    assert_eq!(text(&app, 3), "Anna");
    assert_eq!(text(&app, 4), "Muster");
    assert_eq!(marke(&app), Marke { zeile: 4, pos: 0 });
}

/// ↓ geht zur Zeile darunter an dieselbe waagerechte Stelle (Geometrie des Satzes), am
/// Feldende ins nächste Feld der Lesereihenfolge. Das Widget meldet das Ziel.
#[test]
fn pfeil_runter_gleiche_x_lage() {
    let mut s = zweifelder();
    s.zeile_mut(1)
        .unwrap()
        .insert("text".into(), "Maria Musterfrau".into());
    let a = abbildung();
    let b = bau(&s);
    let start = Marke { zeile: 0, pos: 3 };
    let x0 = punkt_von(&b, &a, start).unwrap().center_x();
    let (ziel, x) = bearbeiten::senkrecht(&b, &a, start, true, None).expect("Zeile darunter");
    assert_eq!(ziel.zeile, 1);
    let x1 = punkt_von(&b, &a, ziel).unwrap().center_x();
    assert!((x1 - x0).abs() < 8.0, "{x0} → {x1} ({ziel:?})");
    assert!((x - x0).abs() < 1.0);
    // am Ende des Feldes: erste Zeile des nächsten Feldes
    let (ziel, _) = bearbeiten::senkrecht(&b, &a, Marke { zeile: 2, pos: 2 }, true, None).unwrap();
    assert_eq!(ziel.zeile, 3);
    // ↑ aus der ersten Zeile: an ihren Anfang
    let (ziel, _) = bearbeiten::senkrecht(&b, &a, start, false, None).unwrap();
    assert_eq!(ziel, Marke { zeile: 0, pos: 0 });
    // ↓ aus der letzten Zeile: an ihr Ende
    let (ziel, _) = bearbeiten::senkrecht(&b, &a, Marke { zeile: 4, pos: 0 }, true, None).unwrap();
    assert_eq!(ziel, Marke { zeile: 4, pos: 0 });

    // Über das Widget: ↓ meldet das Ziel.
    let (_d, _a, mut app) = mit_seite(s);
    klick(&mut app, 0, 3, false);
    let fokus = punkt_von(&b, &a, start).unwrap().center();
    let n = auf_spiegelseite(
        &app,
        Some(fokus),
        vec![druck(
            Key::Named(keyboard::key::Named::ArrowDown),
            Modifiers::empty(),
            None,
        )],
    );
    assert!(
        n.iter().any(|m| matches!(
            m,
            Message::Spiegel(SpiegelNachricht::Gehe {
                marke: Marke { zeile: 1, .. },
                erweitern: false
            })
        )),
        "{n:?}"
    );
}

/// ⌫ am Zeilenanfang führt mit der vorigen Zeile zusammen (eine leere fällt ohne Tab),
/// mitten in der Zeile löscht es ein Zeichen.
#[test]
fn ruecktaste_am_anfang_fuehrt_zusammen() {
    let (_d, _a, mut app) = mit_seite(zweifelder());
    klick(&mut app, 2, 0, false);
    spiegel(&mut app, SpiegelNachricht::Ruecktaste);
    assert_eq!(offen(&app).seite.zeilen_anzahl(), 4);
    assert_eq!(text(&app, 1), "Anna Muster");
    assert_eq!(marke(&app), Marke { zeile: 1, pos: 0 });
    spiegel(&mut app, SpiegelNachricht::Ruecktaste);
    assert_eq!(text(&app, 0), "Johann Bauer\tAnna Muster");
    assert_eq!(marke(&app), Marke { zeile: 0, pos: 13 });
    // mitten in der Zeile
    klick(&mut app, 0, 6, false);
    spiegel(&mut app, SpiegelNachricht::Ruecktaste);
    assert_eq!(gezeigt(&app, 0), "Johan Bauer\tAnna Muster");
    // ⌫ am Anfang mit offener Zeile: erst übernehmen, dann zusammenführen (hier nicht:
    // die Zeile darüber steht in einem anderen Feld)
    klick(&mut app, 1, 0, false);
    tippen(&mut app, "x");
    spiegel(
        &mut app,
        SpiegelNachricht::Bewegen {
            wohin: Wohin::Pos1,
            erweitern: false,
        },
    );
    spiegel(&mut app, SpiegelNachricht::Ruecktaste);
    assert_eq!(
        text(&app, 1),
        "xZellingen",
        "übernommen, über die Feldgrenze nicht"
    );
    assert_eq!(text(&app, 0), "Johan Bauer\tAnna Muster");
    assert_eq!(marke(&app), Marke { zeile: 1, pos: 0 });
    // Entf am Zeilenende: mit der nächsten
    klick(&mut app, 1, 10, false);
    spiegel(&mut app, SpiegelNachricht::Entf);
    assert_eq!(text(&app, 1), "xZellingen");
    assert_eq!(offen(&app).seite.zeilen_anzahl(), 2);
}

/// Eine Markierung über Zeilen und Felder wird mit Auszeichnung kopiert, Zeilen mit `\n`.
#[test]
fn auswahl_ueber_felder_kopieren() {
    let mut s = zweifelder();
    s.zeile_mut(0)
        .unwrap()
        .insert("text".into(), "Johann _Bauer_".into());
    let (_d, _a, mut app) = mit_seite(s);
    klick(&mut app, 0, 7, false);
    klick(&mut app, 3, 4, true);
    assert_eq!(
        bearbeiten::kopiertext(offen(&app)).as_deref(),
        Some("_Bauer_\n\nAnna Muster\nZell")
    );
    // ⇧+Pfeil erweitert
    spiegel(
        &mut app,
        SpiegelNachricht::Bewegen {
            wohin: Wohin::Rechts,
            erweitern: true,
        },
    );
    assert_eq!(
        bearbeiten::kopiertext(offen(&app)).as_deref(),
        Some("_Bauer_\n\nAnna Muster\nZelli")
    );
    // Tippen über eine Markierung über Zeilen: erst löschen, dann wie Tippen in der Zeile
    // (Zeichen der Auszeichnung wie `_` schreibt das Feld nie, wie in Task 25).
    {
        let (_d2, _a2, mut app2) = mit_seite(zweifelder());
        klick(&mut app2, 0, 7, false);
        klick(&mut app2, 2, 4, true);
        tippen(&mut app2, "_x");
        pause(&mut app2);
        assert_eq!(text(&app2, 0), "Johann x Muster");
        assert_eq!(offen(&app2).seite.zeilen_anzahl(), 3);
    }
    // ⌘A: das Feld der Schreibmarke
    spiegel(&mut app, SpiegelNachricht::AllesWaehlen);
    assert_eq!(
        bearbeiten::kopiertext(offen(&app)).as_deref(),
        Some("Zellingen\n")
    );
    // Ausschneiden löscht (ein Schritt)
    klick(&mut app, 0, 0, false);
    klick(&mut app, 0, 7, true);
    spiegel(&mut app, SpiegelNachricht::Ausschneiden);
    assert_eq!(text(&app, 0), "_Bauer_");
}

/// Einfügen mit Zeilenumbrüchen legt Zeilen an; Auszeichnung bleibt; ein Schritt.
#[test]
fn einfuegen_mehrzeilig() {
    let (_d, _a, mut app) = mit_seite(zweifelder());
    let vorher = schritte(&app);
    klick(&mut app, 2, 11, false);
    tippen(&mut app, ",");
    spiegel(
        &mut app,
        SpiegelNachricht::Einfuegen(Some("\nKarl _Huber_\nZeile".into())),
    );
    assert_eq!(text(&app, 2), "Anna Muster,");
    assert_eq!(text(&app, 3), "Karl _Huber_");
    assert_eq!(text(&app, 4), "Zeile");
    assert_eq!(offen(&app).seite.zeile(4).unwrap()["feld"], "f-1");
    assert_eq!(text(&app, 5), "Zellingen");
    assert_eq!(marke(&app), Marke { zeile: 4, pos: 5 });
    assert_eq!(schritte(&app), vorher + 2, "Tippen, dann Einfügen");
    senden(&mut app, Message::Rueckgaengig);
    assert_eq!(text(&app, 2), "Anna Muster,");
    assert_eq!(offen(&app).seite.zeilen_anzahl(), 5);
}

/// ⌘/Strg+U unterstreicht die Markierung, ⌘/Strg+⇧+= stellt hoch, „ich unsicher“ macht
/// das Wort an der Marke zur Stelle des Prüfers. Jedes ein Schritt, die Markierung bleibt.
#[test]
fn strg_u_unterstreicht() {
    let befehl = if cfg!(target_os = "macos") {
        Modifiers::COMMAND
    } else {
        Modifiers::CTRL
    };
    let t = |key: &str, m: Modifiers| {
        app::taste(
            druck(Key::Character(key.into()), m, None),
            event::Status::Ignored,
            window::Id::unique(),
        )
    };
    assert!(matches!(
        t("u", befehl),
        Some(Message::Formatieren(FormatArt::Unterstrichen))
    ));
    assert!(matches!(
        t("=", befehl | Modifiers::SHIFT),
        Some(Message::Formatieren(FormatArt::Darueber))
    ));

    let (_d, _a, mut app) = mit_seite(zweifelder());
    klick(&mut app, 0, 0, false);
    klick(&mut app, 0, 6, true);
    let vorher = schritte(&app);
    senden(&mut app, Message::Formatieren(FormatArt::Unterstrichen));
    assert_eq!(text(&app, 0), "_Johann_ Bauer");
    assert_eq!(schritte(&app), vorher + 1);
    let au = offen(&app).schreibmarke.as_ref().unwrap().auswahl;
    assert_eq!((au.anker.pos, au.marke.pos), (0, 6), "Markierung bleibt");
    klick(&mut app, 0, 7, false);
    klick(&mut app, 0, 12, true);
    senden(&mut app, Message::Formatieren(FormatArt::Darueber));
    assert_eq!(text(&app, 0), "_Johann_ [^Bauer^]");
    // „ich unsicher“ ohne Markierung: das Wort an der Marke
    klick(&mut app, 2, 7, false);
    senden(&mut app, Message::Formatieren(FormatArt::IchUnsicher));
    assert_eq!(text(&app, 2), "Anna [?Muster]");
    assert_eq!(
        offen(&app).seite.zeile(2).unwrap()["unsicher"][0]["pruefer"],
        true
    );
}

fn mit_unsicheren() -> Seite {
    seite(&json!({
        "zeilen": [
            {"n": 1, "id": "z-1", "y": 0.1, "x0": 0.1, "x1": 0.8, "text": "Johann [?Bauer] [?Hecker]",
             "unsicher": [{"stelle": "[?Bauer]", "x": 0.3, "lesarten": ["Bauer", "Baur"]},
                          {"stelle": "[?Hecker]", "lesarten": ["Häcker"]}]},
            {"n": 2, "id": "z-2", "y": 0.15, "x0": 0.1, "x1": 0.8, "text": "Anna [?Musterfrau]",
             "unsicher": [{"stelle": "[?Musterfrau]", "kurzschrift": true}]}],
        "eintraege": [{"zeilen": [1], "personen": [{"rolle": "Vater", "name": "[?Bauer]"}]}]
    }))
}

/// Wer in einer unsicheren Stelle tippt, hat sie gelesen: Beim Verlassen der Zeile gilt das
/// als Lesung des Prüfers.
#[test]
fn getipptes_in_unsicherer_stelle_ist_die_lesung() {
    let (_d, _a, mut app) = mit_seite(mit_unsicheren());
    klick(&mut app, 0, 11, false);
    spiegel(&mut app, SpiegelNachricht::Ruecktaste);
    pause(&mut app);
    assert_eq!(
        text(&app, 0),
        "Johann [?Baur] [?Hecker]",
        "noch in der Zeile"
    );
    tippen(&mut app, "e");
    pause(&mut app);
    spiegel(&mut app, SpiegelNachricht::Ruecktaste);
    klick(&mut app, 1, 0, false);
    assert_eq!(text(&app, 0), "Johann Baur [?Hecker]");
    let s = &offen(&app).seite;
    let z = s.zeile(0).unwrap();
    assert_eq!(
        z["aufgeloest"],
        json!([{"stelle": "[?Bauer]", "lesung": "Baur", "x": 0.3, "zeichen": null,
                "von": "Prüfer"}])
    );
    assert_eq!(z["unsicher"].as_array().unwrap().len(), 1);
    assert_eq!(s.doc()["eintraege"][0]["personen"][0]["name"], "Baur");
}

#[test]
fn unberuehrte_stellen_bleiben_unsicher() {
    let (_d, _a, mut app) = mit_seite(mit_unsicheren());
    // daneben getippt, und in der Stelle getippt und wieder gelöscht
    klick(&mut app, 0, 0, false);
    tippen(&mut app, "x");
    pause(&mut app);
    klick(&mut app, 0, 11, false);
    tippen(&mut app, "n");
    pause(&mut app);
    spiegel(&mut app, SpiegelNachricht::Ruecktaste);
    klick(&mut app, 1, 0, false);
    assert_eq!(text(&app, 0), "xJohann [?Bauer] [?Hecker]");
    assert!(
        offen(&app)
            .seite
            .zeile(0)
            .unwrap()
            .get("aufgeloest")
            .is_none()
    );
}

/// Das ganze Wort überschrieben, auch in einem Zug mit der Zeile davor.
#[test]
fn ueberschriebene_stelle_ist_die_lesung() {
    let (_d, _a, mut app) = mit_seite(mit_unsicheren());
    klick(&mut app, 0, 7, false);
    klick(&mut app, 0, 12, true);
    tippen(&mut app, "Baur");
    klick(&mut app, 1, 0, false);
    assert_eq!(text(&app, 0), "Johann Baur [?Hecker]");
    let z = offen(&app).seite.zeile(0).unwrap();
    assert_eq!(z["aufgeloest"][0]["stelle"], "[?Bauer]");
}

/// Eben selbst als unsicher gekennzeichnet: Weitertippen macht die Stelle nicht sicher.
#[test]
fn eigene_unsicherheit_bleibt() {
    let (_d, _a, mut app) = mit_seite(mit_unsicheren());
    klick(&mut app, 0, 2, false);
    senden(&mut app, Message::Formatieren(FormatArt::IchUnsicher));
    pause(&mut app);
    klick(&mut app, 0, 2, false);
    tippen(&mut app, "x");
    pause(&mut app);
    // eine vorhandene Stelle geändert und dabei als unsicher bestätigt
    klick(&mut app, 0, 12, false);
    spiegel(&mut app, SpiegelNachricht::Ruecktaste);
    senden(&mut app, Message::Formatieren(FormatArt::IchUnsicher));
    let vorher = text(&app, 0);
    klick(&mut app, 1, 0, false);
    assert_eq!(text(&app, 0), vorher);
    assert_eq!(vorher.matches("[?").count(), 3, "{vorher}");
}

/// Klick auf eine unsichere Stelle: kein Fenster über dem Text, die Spalte zeigt sie.
#[test]
fn klick_auf_unsichere_stelle_zeigt_sie_in_der_spalte() {
    let (_d, _a, mut app) = mit_seite(mit_unsicheren());
    offen_mut(&mut app).inspektor = InspektorReiter::Notiz;
    klick(&mut app, 0, 2, false);
    assert_eq!(offen(&app).inspektor, InspektorReiter::Notiz);
    spiegel(
        &mut app,
        SpiegelNachricht::Klick {
            klick: Klick::Marke {
                marke: Marke { zeile: 0, pos: 18 },
                stelle: Some(1),
            },
            erweitern: false,
        },
    );
    assert_eq!(offen(&app).inspektor, InspektorReiter::Unsicher);
    assert_eq!(gezeigte_stelle(offen(&app)), Some((0, 1)));
}

/// Kontextmenü „Text ab hier eine Zeile tiefer“: die Kästen bleiben, der Text rückt nach,
/// die Schreibmarke folgt ihm.
#[test]
fn text_tiefer_aus_kontextmenue() {
    let (_d, _a, mut app) = mit_seite(zweifelder());
    klick(&mut app, 0, 3, false);
    tippen(&mut app, "-");
    spiegel(
        &mut app,
        SpiegelNachricht::Kontextmenue {
            ort: Point::new(50.0, 60.0),
            marke: None,
        },
    );
    assert!(offen(&app).spiegel.menue.is_some());
    // Beim Blättern bliebe es an der falschen Stelle stehen.
    spiegel(
        &mut app,
        SpiegelNachricht::Verschieben(iced::Vector::new(0.0, -40.0)),
    );
    assert!(offen(&app).spiegel.menue.is_none());
    spiegel(
        &mut app,
        SpiegelNachricht::Kontextmenue {
            ort: Point::new(50.0, 60.0),
            marke: None,
        },
    );
    let eintraege = bearbeiten::menue_eintraege(app.projekt().unwrap(), offen(&app));
    let tiefer = eintraege
        .iter()
        .find(|e| e.titel == "Text ab hier eine Zeile tiefer")
        .expect("Eintrag");
    assert_eq!(tiefer.nachricht, Some(SpiegelNachricht::TextTiefer));
    for titel in [
        "Ausschneiden",
        "Kopieren",
        "Einfügen",
        "Zeile im Quelltext bearbeiten",
    ] {
        assert!(eintraege.iter().any(|e| e.titel == titel), "{titel}");
    }
    let _ = gemeinsam::ui(&app);
    spiegel(&mut app, SpiegelNachricht::TextTiefer);
    let o = offen(&app);
    assert!(o.spiegel.menue.is_none());
    assert_eq!(o.seite.zeilen_anzahl(), 6);
    assert_eq!(text(&app, 0), "");
    assert_eq!(o.seite.zeile(0).unwrap()["y"], 0.1, "der Kasten bleibt");
    assert_eq!(
        text(&app, 1),
        "Joh-ann Bauer",
        "erst übernommen, dann verschoben"
    );
    assert_eq!(o.seite.zeile(1).unwrap()["y"], 0.15);
    assert_eq!(text(&app, 3), "Anna Muster");
    assert_eq!(marke(&app), Marke { zeile: 1, pos: 4 });
}

/// „Text ab hier eine Zeile höher“ ist aus (mit Tooltip), wenn die Zeile darüber Text hat.
#[test]
fn text_hoeher_aus_wenn_darueber_text() {
    let (_d, _a, mut app) = mit_seite(zweifelder());
    let hoeher = |app: &App| {
        bearbeiten::menue_eintraege(app.projekt().unwrap(), offen(app))
            .into_iter()
            .find(|e| e.titel == "Text ab hier eine Zeile höher")
            .expect("Eintrag")
    };
    klick(&mut app, 2, 0, false);
    let e = hoeher(&app);
    assert_eq!(e.nachricht, Some(SpiegelNachricht::TextHoeher));
    spiegel(&mut app, SpiegelNachricht::TextHoeher);
    assert_eq!(text(&app, 1), "Anna Muster");
    assert_eq!(text(&app, 2), "");
    assert_eq!(marke(&app), Marke { zeile: 1, pos: 0 });
    // jetzt hat die Zeile darüber Text: aus, mit Grund im Tooltip
    let e = hoeher(&app);
    assert_eq!(e.nachricht, None);
    assert_eq!(e.tipp, HOEHER_GESPERRT.t());
    let vorher = offen(&app).seite.clone();
    spiegel(&mut app, SpiegelNachricht::TextHoeher);
    assert_eq!(offen(&app).seite, vorher);
    assert_eq!(meldung(&app), HOEHER_GESPERRT.t());
}

/// Tote Taste: `¨` und `a` ergeben über die Eingabemethode `ä`; der Vorschlag `¨` wird
/// nie geschrieben.
#[test]
fn tote_taste_umlaut() {
    let (_d, _a, mut app) = mit_seite(zweifelder());
    klick(&mut app, 0, 12, false);
    let a = abbildung();
    let b = bau(&offen(&app).seite);
    let fokus = punkt_von(&b, &a, Marke { zeile: 0, pos: 12 })
        .unwrap()
        .center();
    let n = auf_spiegelseite(
        &app,
        Some(fokus),
        vec![
            druck(Key::Character("¨".into()), Modifiers::empty(), None),
            Event::InputMethod(iced::advanced::input_method::Event::Opened),
            Event::InputMethod(iced::advanced::input_method::Event::Preedit(
                "¨".into(),
                Some(0..2),
            )),
            Event::InputMethod(iced::advanced::input_method::Event::Preedit(
                String::new(),
                None,
            )),
            Event::InputMethod(iced::advanced::input_method::Event::Commit("ä".into())),
            druck(Key::Character("b".into()), Modifiers::empty(), Some("b")),
        ],
    );
    let getippt: Vec<&str> = n
        .iter()
        .filter_map(|m| match m {
            Message::Spiegel(SpiegelNachricht::Tippen(t)) => Some(t.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(getippt, vec!["ä", "b"], "{n:?}");
    // Der Fokus steht in der App: auch ein neu entstandenes Widget (die Ansicht ringsum
    // hat sich geändert) nimmt die Tasten.
    assert!(offen(&app).spiegel.fokus);
    let neu = auf_spiegelseite(
        &app,
        None,
        vec![druck(
            Key::Character("c".into()),
            Modifiers::empty(),
            Some("c"),
        )],
    );
    assert!(
        neu.iter()
            .any(|m| matches!(m, Message::Spiegel(SpiegelNachricht::Tippen(t)) if t == "c")),
        "{neu:?}"
    );
    // Ohne Fokus (kein Klick in die Spiegelseite) gehören die Tasten der App.
    spiegel(&mut app, SpiegelNachricht::FokusWeg);
    assert!(!offen(&app).spiegel.fokus);
    let ohne = auf_spiegelseite(
        &app,
        None,
        vec![druck(
            Key::Character("n".into()),
            Modifiers::empty(),
            Some("n"),
        )],
    );
    assert!(
        !ohne
            .iter()
            .any(|m| matches!(m, Message::Spiegel(SpiegelNachricht::Tippen(_)))),
        "{ohne:?}"
    );
    tippen(&mut app, "ä");
    pause(&mut app);
    assert_eq!(text(&app, 0), "Johann Bauerä");
}

/// Gesperrte Seite: Tippen erzeugt nichts, Meldung wie Task 24. Kommt die Sperre bei
/// offener Zeile, bleibt der Text im Modell, Übernehmen wird mit der Meldung abgelehnt.
#[test]
fn gesperrt_tippen_meldet() {
    let (_d, _a, mut app) = mit_seite(zweifelder());
    offen_mut(&mut app).notfassung = true;
    klick(&mut app, 0, 12, false);
    tippen(&mut app, "x");
    assert_eq!(meldung(&app), NOTFASSUNG_OFFEN.t());
    assert!(offen(&app).spiegel.zeile.is_none());
    assert_eq!(gezeigt(&app, 0), "Johann Bauer");

    offen_mut(&mut app).notfassung = false;
    app.meldung = None;
    tippen(&mut app, "x");
    offen_mut(&mut app).notfassung = true;
    pause(&mut app);
    assert_eq!(text(&app, 0), "Johann Bauer", "gesperrt: nicht übernommen");
    klick(&mut app, 2, 0, false);
    assert_eq!(meldung(&app), NOTFASSUNG_OFFEN.t());
    assert_eq!(
        gezeigt(&app, 0),
        "Johann Bauerx",
        "der Text bleibt im Modell"
    );
    assert_eq!(marke(&app).zeile, 0, "die Marke bleibt in der Zeile");
    assert!(!offen(&app).geaendert);
    offen_mut(&mut app).notfassung = false;
    klick(&mut app, 2, 0, false);
    assert_eq!(text(&app, 0), "Johann Bauerx");
}

/// Seitenwechsel übernimmt die offene Zeile (und speichert sie mit).
#[test]
fn seitenwechsel_uebernimmt() {
    let (_d, _a, mut app) = mit_seite(zweifelder());
    klick(&mut app, 2, 11, false);
    tippen(&mut app, " geb.");
    senden(&mut app, Message::SeiteOeffnen(SAM_9002.into()));
    assert_eq!(offen(&app).rel, SAM_9002, "{:?}", app.meldung);
    let t = app.projekt().unwrap();
    let alt = &t.bestand[SAM_9001];
    assert_eq!(alt.zeile(2).unwrap()["text"], "Anna Muster geb.");
}

/// Diktat: Text an der Marke wie getippt, Zeilenende wie Enter am Zeilenende; am
/// Feldende geht es im nächsten Feld weiter. Pausen beenden keine Zeile.
#[test]
fn diktat_text_und_zeilenende() {
    let s = seite(&json!({
        "felder": [{"id": "f-1", "kasten": [0.05, 0.05, 0.6, 0.5]},
                   {"id": "f-2", "kasten": [0.65, 0.05, 0.95, 0.5]}],
        "zeilen": [
            {"n": 1, "y": 0.10, "x0": 0.08, "x1": 0.55, "text": "", "feld": "f-1"},
            {"n": 2, "y": 0.15, "x0": 0.08, "x1": 0.55, "text": "", "feld": "f-1"},
            {"n": 3, "y": 0.10, "x0": 0.68, "x1": 0.93, "text": "", "feld": "f-2"}
        ]
    }));
    let (_d, _a, mut app) = mit_seite(s);
    klick(&mut app, 0, 0, false);
    app.text_an_marke("Johann");
    app.zeilenende();
    app.text_an_marke("Bauer");
    app.zeilenende();
    assert_eq!(marke(&app), Marke { zeile: 2, pos: 0 }, "im nächsten Feld");
    app.text_an_marke("Zel");
    pause(&mut app);
    app.text_an_marke("lingen");
    pause(&mut app);
    assert_eq!(text(&app, 0), "Johann");
    assert_eq!(text(&app, 1), "Bauer");
    assert_eq!(text(&app, 2), "Zellingen");
    assert_eq!(offen(&app).seite.zeilen_anzahl(), 3);
    // am Seitenende: eine neue Zeile darunter
    app.zeilenende();
    assert_eq!(offen(&app).seite.zeilen_anzahl(), 4);
    assert_eq!(marke(&app), Marke { zeile: 3, pos: 0 });
}

/// Ein Kurzschrift-Platzhalter `∿` wirkt wie ein Zeichen: die Marke steht nie darin,
/// Löschen nimmt ihn ganz, Getipptes gerät nie hinein; „∿ Kurzschrift“ setzt nur `⟨?⟩`.
#[test]
fn kurzschrift_platzhalter_unteilbar() {
    let s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.1, "x0": 0.1, "x1": 0.8, "text": "Anna [?Musterfrau] Muster",
         "unsicher": [{"stelle": "[?Musterfrau]", "kurzschrift": true}]}
    ]}));
    let (_d, _a, mut app) = mit_seite(s);
    // „Anna “ = 5, Stelle 5..15, „ Muster“ 15..22
    klick(&mut app, 0, 15, false);
    let links = SpiegelNachricht::Bewegen {
        wohin: Wohin::Links,
        erweitern: false,
    };
    spiegel(&mut app, links.clone());
    assert_eq!(marke(&app).pos, 5, "über den Platzhalter hinweg");
    spiegel(
        &mut app,
        SpiegelNachricht::Bewegen {
            wohin: Wohin::Rechts,
            erweitern: false,
        },
    );
    assert_eq!(marke(&app).pos, 15);
    klick(&mut app, 0, 9, false);
    assert_eq!(marke(&app).pos, 5, "nie mitten im Platzhalter");
    // Getipptes hinter dem Platzhalter bleibt draußen
    klick(&mut app, 0, 15, false);
    tippen(&mut app, "x");
    assert_eq!(gezeigt(&app, 0), "Anna [?Musterfrau]x Muster");
    // Markierung, die im Platzhalter endet, nimmt ihn ganz
    klick(&mut app, 0, 3, false);
    klick(&mut app, 0, 9, true);
    tippen(&mut app, "y");
    assert_eq!(gezeigt(&app, 0), "Annyx Muster");
    pause(&mut app);
    assert_eq!(text(&app, 0), "Annyx Muster");
    assert!(
        offen(&app)
            .seite
            .zeile(0)
            .unwrap()
            .get("unsicher")
            .is_none()
    );

    // ⌫ hinter dem Platzhalter löscht ihn ganz; danach Getipptes ist gewöhnlicher Text
    let s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.1, "x0": 0.1, "x1": 0.8, "text": "Anna [?Musterfrau] Muster",
         "unsicher": [{"stelle": "[?Musterfrau]", "kurzschrift": true}]}
    ]}));
    offen_mut(&mut app).seite = s;
    offen_mut(&mut app).revision += 1;
    klick(&mut app, 0, 15, false);
    spiegel(&mut app, SpiegelNachricht::Ruecktaste);
    assert_eq!(gezeigt(&app, 0), "Anna  Muster");
    tippen(&mut app, "Z");
    pause(&mut app);
    assert_eq!(text(&app, 0), "Anna Z Muster");
    assert!(
        offen(&app)
            .seite
            .zeile(0)
            .unwrap()
            .get("unsicher")
            .is_none()
    );

    // Ein Platzhalter aus nur einem Modellzeichen (`[?x]` als Kurzschrift, `[?⟨?⟩]`) wirkt
    // genauso: (a) Getipptes dahinter bleibt draußen, (b) ⌫ nimmt ihn ganz und das nächste
    // Zeichen holt ihn nicht zurück, (c) Tippen über eine Markierung, die mit ihm beginnt,
    // erbt ihn nicht.
    let einzeln = |text: &str| {
        seite(&json!({"zeilen": [
            {"n": 1, "y": 0.1, "x0": 0.1, "x1": 0.8, "text": text,
             "unsicher": [{"stelle": text.split(' ').nth(1).unwrap(), "kurzschrift": true}]}
        ]}))
    };
    for (text, aussen) in [
        ("Anna [?x] Muster", "Anna [?x]y Muster"),
        ("Anna [?⟨?⟩] Muster", "Anna [?⟨?⟩]y Muster"),
    ] {
        // (a) „Anna “ = 5, Platzhalter 5..6
        offen_mut(&mut app).seite = einzeln(text);
        offen_mut(&mut app).revision += 1;
        klick(&mut app, 0, 6, false);
        tippen(&mut app, "y");
        assert_eq!(gezeigt(&app, 0), aussen, "{text}");
        pause(&mut app);
        assert_eq!(text_von(&app, 0), aussen, "{text}");
        // (b)
        offen_mut(&mut app).seite = einzeln(text);
        offen_mut(&mut app).revision += 1;
        klick(&mut app, 0, 6, false);
        spiegel(&mut app, SpiegelNachricht::Ruecktaste);
        tippen(&mut app, "z");
        pause(&mut app);
        assert_eq!(text_von(&app, 0), "Anna z Muster", "{text}");
        assert!(
            offen(&app)
                .seite
                .zeile(0)
                .unwrap()
                .get("unsicher")
                .is_none()
        );
        // (c)
        offen_mut(&mut app).seite = einzeln(text);
        offen_mut(&mut app).revision += 1;
        klick(&mut app, 0, 5, false);
        klick(&mut app, 0, 7, true);
        tippen(&mut app, "q");
        pause(&mut app);
        assert_eq!(text_von(&app, 0), "Anna qMuster", "{text}");
        assert!(
            offen(&app)
                .seite
                .zeile(0)
                .unwrap()
                .get("unsicher")
                .is_none()
        );
    }
    offen_mut(&mut app).seite = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.1, "x0": 0.1, "x1": 0.8, "text": "Anna Z Muster"}]}));
    offen_mut(&mut app).revision += 1;

    // „∿ Kurzschrift“ (Zusatz Kurzschrift im Dickert-Projekt) setzt nur den Platzhalter
    klick(&mut app, 0, 7, false);
    klick(&mut app, 0, 13, true);
    senden(&mut app, Message::Formatieren(FormatArt::Kurzschrift));
    assert_eq!(text(&app, 0), "Anna Z ⟨?⟩");
    let _ = links;
}

// ---------- Nachbesserung 1 ----------

/// Die Spiegelseite (und das Foto) springen nicht: weder beim ersten Klick (Schreibmarke,
/// Formatleiste), noch bei Esc, noch wenn eine Meldung kommt.
#[test]
fn spiegelseite_bleibt_stehen() {
    let (_d, _a, mut app) = mit_seite(zweifelder());
    senden(&mut app, Message::FensterGroesse(Size::new(1440.0, 900.0)));
    let lage = |app: &App| {
        let mut ui = gemeinsam::ui(app);
        ui.find(spiegelseite::SPIEGELSEITE)
            .expect("Spiegelseite sichtbar")
            .bounds()
    };
    let vorher = lage(&app);
    klick(&mut app, 0, 3, false);
    assert!(offen(&app).schreibmarke.is_some());
    assert_eq!(lage(&app), vorher, "nach dem ersten Klick");
    senden(&mut app, Message::MenueSchliessen);
    assert!(offen(&app).schreibmarke.is_none());
    assert_eq!(lage(&app), vorher, "nach Esc");
    klick(&mut app, 0, 0, false);
    spiegel(&mut app, SpiegelNachricht::TextHoeher);
    assert_eq!(meldung(&app), HOEHER_GESPERRT.t());
    assert_eq!(lage(&app), vorher, "mit Meldung");
    tippen(&mut app, "x");
    pause(&mut app);
    assert_eq!(lage(&app), vorher, "nach dem ersten Übernehmen");
}

/// Die Schreibmarke folgt der gewählten Zeile: nach einem Klick ins Foto bzw. „Nächste
/// Stelle“ geht Getipptes dorthin, wo die Marke zu sehen ist.
#[test]
fn getipptes_folgt_der_gewaehlten_zeile() {
    let mut s = zweifelder();
    s.zeile_mut(2)
        .unwrap()
        .insert("text".into(), "Anna [?Muster]".into());
    s.zeile_mut(2).unwrap().insert(
        "unsicher".into(),
        json!([{"stelle": "[?Muster]", "lesarten": ["Muster"]}]),
    );
    let (_d, _a, mut app) = mit_seite(s);
    klick(&mut app, 0, 3, false);
    // Klick auf den Kasten der Zeile 3 im Foto
    senden(&mut app, Message::FotoKlick([0.3, 0.2]));
    assert_eq!(offen(&app).auswahl, Some(2));
    assert_eq!(marke(&app), Marke { zeile: 2, pos: 0 });
    tippen(&mut app, "X");
    pause(&mut app);
    assert_eq!(text(&app, 2), "XAnna [?Muster]");
    assert_eq!(text(&app, 0), "Johann Bauer");
    // „Nächste Stelle“: an die Stelle
    klick(&mut app, 0, 3, false);
    senden(&mut app, Message::NaechsteStelle);
    assert_eq!(offen(&app).auswahl, Some(2));
    assert_eq!(marke(&app), Marke { zeile: 2, pos: 6 });
    tippen(&mut app, "Y");
    pause(&mut app);
    assert!(text(&app, 2).contains('Y'), "{}", text(&app, 2));
    assert_eq!(text(&app, 0), "Johann Bauer");
    // Keine Zeile gewählt: keine Schreibmarke (nichts tippt unsichtbar)
    senden(&mut app, Message::ZeileWaehlen(None));
    assert!(offen(&app).schreibmarke.is_none());
}

/// R74: „Verwerfen“ einer Meldung gehört zu ihrem Tab und ihrer Seite; es verwirft nur eine
/// Zeile, die dort wirklich nicht mehr übernommen werden kann.
#[test]
fn verwerfen_nur_im_eigenen_tab() {
    let (d, _a, mut app) = mit_seite(zweifelder());
    // Tab A: getippt, dann wird die Zeile anderswo geändert → nicht übernehmbar
    klick(&mut app, 0, 12, false);
    tippen(&mut app, " sen.");
    offen_mut(&mut app)
        .seite
        .zeile_mut(0)
        .unwrap()
        .insert("text".into(), "Johann Baur".into());
    klick(&mut app, 2, 0, false);
    let (titel, verwerfen) = app
        .meldung
        .as_ref()
        .unwrap()
        .aktion
        .clone()
        .expect("Verwerfen");
    assert_eq!(titel, "Verwerfen");
    assert!(
        offen(&app)
            .spiegel
            .zeile
            .as_ref()
            .is_some_and(|z| z.verwaist)
    );
    // Tab B: ein anderes Projekt, dort getippt
    let ordner = gemeinsam::freies_projekt(d.path(), "Leumundsbuch");
    senden(&mut app, Message::OeffnenGewaehlt(Some(ordner)));
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Pruefen));
    senden(&mut app, Message::SeiteOeffnen("Foto 1.json".into()));
    assert_eq!(offen(&app).rel, "Foto 1.json");
    klick(&mut app, 0, 11, false);
    tippen(&mut app, "!");
    // A's „Verwerfen“ lässt B's Text stehen
    senden(&mut app, verwerfen.clone());
    assert_eq!(gezeigt(&app, 0), "Anna Muster!");
    assert!(offen(&app).spiegel.zeile.is_some());
    // … und verwirft A's verwaiste Zeile
    let a = app
        .tabs
        .iter()
        .find_map(|t| match t {
            app::Tab::Projekt(p) if p.projekt.name != "Leumundsbuch" => Some(p),
            _ => None,
        })
        .unwrap();
    assert!(a.offen.as_ref().unwrap().spiegel.zeile.is_none());
    // ein zweites Mal (nichts mehr verwaist): nichts geschieht
    senden(&mut app, verwerfen);
    assert_eq!(gezeigt(&app, 0), "Anna Muster!");
}

// ---------- Messung und Bildschirmfoto (nicht im normalen Lauf) ----------

/// Erfundene Seite mit 40 Zeilen Text in zwei Feldern.
fn vierzig_zeilen() -> Seite {
    let mut zeilen = Vec::new();
    for i in 0..40 {
        let (feld, x0, x1, y) = if i < 20 {
            ("f-1", 0.06, 0.6, 0.05 + 0.045 * i as f64)
        } else {
            ("f-2", 0.66, 0.95, 0.05 + 0.045 * (i - 20) as f64)
        };
        zeilen.push(json!({
            "n": i + 1, "y": y, "x0": x0, "x1": x1, "feld": feld,
            "text": format!("{}. Johann [?Bauer] _Häcker_ von Zellingen, ledig", i + 1),
            "unsicher": [{"stelle": "[?Bauer]", "lesarten": ["Bauer", "Baur"]}]
        }));
    }
    seite(&json!({
        "felder": [{"id": "f-1", "kasten": [0.04, 0.02, 0.62, 0.98]},
                   {"id": "f-2", "kasten": [0.64, 0.02, 0.97, 0.98]}],
        "zeilen": zeilen
    }))
}

/// Zeit vom Tastendruck bis zum fertigen Bild (Nachricht an die App, Ansicht des ganzen
/// Fensters aufbauen, Layout, Zeichnen, Bild rendern) auf einer Seite mit 40 Zeilen:
/// `cargo test --release -p lesepult-app --test spiegelseite_bearbeiten tempo_tippen --
/// --ignored --nocapture`. Zum Vergleich derselbe Ablauf mit neuem Aufbau der ganzen Seite
/// je Taste (wie vor Task 25h bei jeder Revision).
#[test]
#[ignore]
fn tempo_tippen() {
    use iced::advanced::renderer::{Headless, Style};
    use iced_runtime::user_interface::{Cache, UserInterface};
    spiegelseite::schriften_laden();
    let (_d, _a, mut app) = mit_seite(vierzig_zeilen());
    senden(&mut app, Message::FensterGroesse(Size::new(1440.0, 900.0)));
    klick(&mut app, 7, 20, false);
    let mut renderer = iced::futures::executor::block_on(<iced::Renderer as Headless>::new(
        gestalt::stil::SANS,
        iced::Pixels(14.0),
        None,
    ))
    .expect("Renderer");
    eprintln!("Renderer: {}", renderer.name());
    let fenster = Size::new(1440.0, 900.0);
    let bild = |app: &App, cache: Cache, r: &mut iced::Renderer| -> Cache {
        let mut ui = UserInterface::build(app.view(), fenster, cache, r);
        let mut n = Vec::new();
        let _ = ui.update(
            &[Event::Window(
                window::Event::RedrawRequested(Instant::now()),
            )],
            iced::mouse::Cursor::Unavailable,
            r,
            &mut iced::advanced::clipboard::Null,
            &mut n,
        );
        ui.draw(
            r,
            &iced::Theme::Light,
            &Style {
                text_color: iced::Color::BLACK,
            },
            iced::mouse::Cursor::Unavailable,
        );
        let cache = ui.into_cache();
        let _ = r.screenshot(iced::Size::new(1440, 900), 1.0, iced::Color::WHITE);
        cache
    };
    let mut cache = bild(&app, Cache::default(), &mut renderer);
    let messen = |app: &mut App, cache: &mut Cache, r: &mut iced::Renderer, voll: bool| {
        let mut zeiten = Vec::new();
        for c in "Johann Bauer sen. Häcker".chars() {
            let t0 = Instant::now();
            spiegel(app, SpiegelNachricht::Tippen(c.to_string()));
            if voll {
                offen_mut(app).revision += 1;
            }
            *cache = bild(app, std::mem::take(cache), r);
            zeiten.push(t0.elapsed().as_secs_f64() * 1000.0);
        }
        zeiten.sort_by(f64::total_cmp);
        (zeiten[zeiten.len() / 2], zeiten[zeiten.len() - 1])
    };
    // erstes Zeichen öffnet die Zeile (das gemerkte Bild ohne sie entsteht einmal neu)
    let (m, x) = messen(&mut app, &mut cache, &mut renderer, false);
    eprintln!("nur die offene Zeile neu: Median {m:.1} ms, höchstens {x:.1} ms");
    let (m, x) = messen(&mut app, &mut cache, &mut renderer, true);
    eprintln!("ganze Seite neu je Taste:  Median {m:.1} ms, höchstens {x:.1} ms");
}

/// Bildschirmfoto der Spiegelseite beim Bearbeiten (Schreibmarke, Markierung,
/// Formatknöpfe, Kontextmenü): `SPIEGEL_BILD=<pfad.png> cargo test -p lesepult-app --test
/// spiegelseite_bearbeiten bildschirmfoto_bearbeiten -- --ignored`.
#[test]
#[ignore]
fn bildschirmfoto_bearbeiten() {
    use std::borrow::Cow;
    let (_d, _a, mut app, _, arbeit) = app_mit_dickert();
    gemeinsam::testfoto(
        &arbeit.join("_bilder/VI/SAM_9001.jpg"),
        1000,
        1500,
        [236, 230, 214],
    );
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Pruefen));
    senden(&mut app, Message::SeiteOeffnen(SAM_9001.into()));
    offen_mut(&mut app).seite = seite(&json!({
        "felder": [{"id": "f-1", "kasten": [0.06, 0.08, 0.62, 0.42]},
                   {"id": "f-2", "kasten": [0.66, 0.08, 0.95, 0.42]}],
        "zeilen": [
            {"n": 1, "y": 0.11, "x0": 0.08, "x1": 0.55, "text": "__1878.__ Januar", "feld": "f-1"},
            {"n": 2, "y": 0.16, "x0": 0.08, "x1": 0.6, "feld": "f-1",
             "text": "Johann [?Bauer] _Häcker_",
             "unsicher": [{"stelle": "[?Bauer]", "lesarten": ["Bauer", "Baur"]}]},
            {"n": 3, "y": 0.21, "x0": 0.08, "x1": 0.58, "feld": "f-1",
             "text": "Anna [?Musterfrau] [^ledig^] Muster",
             "unsicher": [{"stelle": "[?Musterfrau]", "kurzschrift": true}]},
            {"n": 4, "y": 0.26, "x0": 0.08, "x1": 0.58, "text": "", "feld": "f-1"},
            {"n": 5, "y": 0.11, "x0": 0.68, "x1": 0.93, "text": "Zellingen", "feld": "f-2"},
            {"n": 6, "y": 0.16, "x0": 0.68, "x1": 0.93, "text": "", "feld": "f-2"}
        ]
    }));
    offen_mut(&mut app).revision += 1;
    senden(&mut app, Message::FensterGroesse(Size::new(1440.0, 900.0)));
    senden(&mut app, Message::FotoFeld(Size::new(640.0, 700.0)));
    spiegel(&mut app, SpiegelNachricht::Feld(Size::new(690.0, 700.0)));
    senden(&mut app, Message::FotoEinpassen);
    // In Zeile 4 getippt (offen, noch nicht übernommen), dann in Zeile 1 markiert.
    klick(&mut app, 3, 0, false);
    tippen(&mut app, "geb. Zellingen");
    klick(&mut app, 3, 5, false);
    klick(&mut app, 3, 14, true);
    let settings = iced::Settings {
        fonts: gestalt::stil::SCHRIFTEN
            .iter()
            .map(|f| Cow::Borrowed(*f))
            .collect(),
        default_font: gestalt::stil::SANS,
        antialiasing: true,
        ..Default::default()
    };
    let ziel = std::env::var("SPIEGEL_BILD").map_or_else(
        |_| {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/bildschirmfotos/spiegelseite_bearbeiten.png")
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

// ---------- Task 29, R81: Wortpaar je Zeilensitzung, Fundstellen nicht modal ----------

/// Seite mit Wörtern, die anderswo ganz oder nur als Teil vorkommen; ein Zusatz zeichnet
/// die Wortpaare auf (wie Einträge sie bekäme).
#[allow(clippy::type_complexity)]
fn mit_wortseite() -> (
    tempfile::TempDir,
    tempfile::TempDir,
    App,
    Arc<Mutex<Vec<(String, String)>>>,
) {
    let s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.10, "x0": 0.08, "x1": 0.9, "text": "Johann Bauer"},
        {"n": 2, "y": 0.15, "x0": 0.08, "x1": 0.9, "text": "Eva Bauer"},
        {"n": 3, "y": 0.20, "x0": 0.08, "x1": 0.9, "text": "Bauersfrau Anna"},
        {"n": 4, "y": 0.25, "x0": 0.08, "x1": 0.9, "text": "Anna Muster"},
        {"n": 5, "y": 0.30, "x0": 0.08, "x1": 0.9, "text": "Muster Hans"},
        {"n": 6, "y": 0.35, "x0": 0.08, "x1": 0.9, "text": "Musterfrau Eva"}
    ]}));
    let (d, a, mut app) = mit_seite(s);
    let protokoll = Arc::new(Mutex::new(Vec::new()));
    app.projekt_mut()
        .unwrap()
        .zusaetze
        .push(Box::new(Schreiber(protokoll.clone())));
    (d, a, app, protokoll)
}

/// Das Wortpaar gilt für die ganze Sitzung in der Zeile (Text beim Betreten gegen Text
/// beim Verlassen), nie für eine Tipp-Pause. Das Angebot „Fundstellen“ kommt erst nach dem
/// Verlassen, die Navigation ist dann schon ausgeführt, und es hält das Tippen nicht auf.
#[test]
fn wortpaar_je_zeilensitzung_nicht_je_pause() {
    let (_d, _a, mut app, protokoll) = mit_wortseite();
    klick(&mut app, 0, 7, false);
    klick(&mut app, 0, 12, true);
    tippen(&mut app, "Mus");
    pause(&mut app);
    assert_eq!(text(&app, 0), "Johann Mus", "die Pause übernimmt");
    assert!(
        protokoll.lock().unwrap().is_empty(),
        "kein Wortpaar aus der Pause"
    );
    assert!(app.fundstellen.is_none(), "kein Angebot beim Tippen");
    tippen(&mut app, "ter");
    assert!(app.fundstellen.is_none());
    klick(&mut app, 3, 0, false);
    assert_eq!(text(&app, 0), "Johann Muster");
    assert_eq!(
        *protokoll.lock().unwrap(),
        vec![("Bauer".to_string(), "Muster".to_string())],
        "genau ein Paar für die Sitzung"
    );
    assert_eq!(
        marke(&app),
        Marke { zeile: 3, pos: 0 },
        "die Navigation ist ausgeführt"
    );
    let d = app
        .fundstellen
        .as_ref()
        .expect("Angebot nach dem Verlassen");
    assert_eq!(
        d.art,
        lesepult_app::fundstellen::FundArt::Ersetzen {
            alt: "Bauer".into(),
            neu: "Muster".into()
        }
    );
    // nur ganze Wörter: „Eva Bauer“, nicht „Bauersfrau Anna“
    let orte: Vec<i64> = d
        .reihen
        .iter()
        .filter(|r| r.pfad == SAM_9001)
        .map(|r| r.n)
        .collect();
    assert_eq!(orte, [2]);
    assert!(app.dialog.is_none(), "nicht modal");
    // Weitertippen geht, während das Angebot steht.
    tippen(&mut app, "X");
    assert_eq!(gezeigt(&app, 3), "XAnna Muster");
    assert!(app.fundstellen.is_some());
}

/// Nur Satzzeichen oder nur Format geändert: kein Angebot.
#[test]
fn kein_angebot_bei_satzzeichen_oder_format() {
    let (_d, _a, mut app, _) = mit_wortseite();
    klick(&mut app, 3, 11, false);
    tippen(&mut app, "!");
    klick(&mut app, 0, 0, false);
    assert_eq!(text(&app, 3), "Anna Muster!");
    assert!(app.fundstellen.is_none(), "nur ein Satzzeichen");
    klick(&mut app, 4, 0, false);
    klick(&mut app, 4, 6, true);
    senden(&mut app, Message::Formatieren(FormatArt::Unterstrichen));
    klick(&mut app, 0, 0, false);
    assert_eq!(text(&app, 4), "_Muster_ Hans");
    assert!(app.fundstellen.is_none(), "nur Format");
}

/// Schluss-Review E-I2: In der Liste (Spiegelseite aus) ändern ⌘F/⌘U nichts an einer
/// verborgenen Schreibmarke der Spiegelseite.
#[test]
fn format_in_der_liste_nicht_an_verborgener_marke() {
    let (_d, _a, mut app) = mit_seite(zweifelder());
    klick(&mut app, 0, 3, false);
    pause(&mut app);
    assert!(app.projekt().unwrap().spiegel, "Spiegelseite an");
    spiegel(&mut app, SpiegelNachricht::Umschalten);
    assert!(!app.projekt().unwrap().spiegel, "Liste");
    senden(&mut app, Message::ZeileWaehlen(Some(2)));
    let vorher = offen(&app).seite.clone();
    senden(&mut app, Message::Formatieren(FormatArt::Falsch));
    senden(&mut app, Message::Formatieren(FormatArt::Unterstrichen));
    assert_eq!(offen(&app).seite, vorher, "nichts geändert");
}

/// Schluss-Review E-M2: Die Tipp-Pause schließt kein offenes Menü.
#[test]
fn pause_schliesst_kein_menue() {
    let (_d, _a, mut app) = mit_seite(zweifelder());
    klick(&mut app, 0, 3, false);
    tippen(&mut app, "x");
    senden(
        &mut app,
        Message::MenueUmschalten(lesepult_app::app::Menue::Ansicht),
    );
    assert!(app.menue.is_some());
    pause(&mut app);
    assert!(app.menue.is_some(), "Menü bleibt offen");
    assert_eq!(text(&app, 0), "Johxann Bauer", "die Pause hat übernommen");
}
