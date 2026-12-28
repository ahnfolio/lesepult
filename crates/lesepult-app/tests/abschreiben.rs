//! Task 26: Workspace „Abschreiben“ auf der Spiegelseite. Alle Seiten sind erfunden, das Foto
//! der Erkennung ist gezeichnet, alles liegt unter `tempfile`.

mod gemeinsam;

use std::time::{Duration, Instant};

use gemeinsam::{leere_app, senden, ui};
use iced::Size;
use lesepult_app::abschreiben::{self, AbschreibenNachricht};
use lesepult_app::app::{App, Message, Workspace};
use lesepult_app::foto::FotoAnsicht;
use lesepult_app::layout_vorschau::VorschauNachricht;
use lesepult_app::pruefen::OffeneSeite;
use lesepult_app::spiegelseite::SpiegelNachricht;
use lesepult_app::spiegelseite::bearbeiten::{self, Wohin};
use lesepult_app::spiegelseite::treffer::Klick;
use lesepult_kern::schreibmarke::Marke;
use serde_json::{Value, json};

fn offen(app: &App) -> &OffeneSeite {
    app.projekt().unwrap().offen.as_ref().expect("Seite offen")
}

fn offen_mut(app: &mut App) -> &mut OffeneSeite {
    app.projekt_mut().unwrap().offen.as_mut().unwrap()
}

/// Freies Projekt „Leumundsbuch“ mit den Seiten `DSC1.json`, `DSC2.json`, geöffnet wird
/// `DSC1.json` im Workspace `ws`.
fn app_mit(seite1: &Value, seite2: &Value, ws: Workspace) -> (tempfile::TempDir, App) {
    let (dir, mut app) = leere_app();
    let ordner = dir.path().join("Leumundsbuch");
    std::fs::create_dir_all(&ordner).unwrap();
    std::fs::write(
        ordner.join("projekt.json"),
        r#"{"muster": "frei", "zusaetze": []}"#,
    )
    .unwrap();
    std::fs::write(ordner.join("DSC1.json"), seite1.to_string()).unwrap();
    std::fs::write(ordner.join("DSC2.json"), seite2.to_string()).unwrap();
    senden(&mut app, Message::OeffnenGewaehlt(Some(ordner)));
    senden(&mut app, Message::SeiteOeffnen("DSC1.json".into()));
    assert_eq!(offen(&app).rel, "DSC1.json", "{:?}", app.meldung);
    // Das Öffnen wählt Prüfen (bei leerer Seite Abschreiben); dann der gewünschte Workspace.
    senden(&mut app, Message::WorkspaceWaehlen(ws));
    (dir, app)
}

fn app_mit_seite(seite: &Value, ws: Workspace) -> (tempfile::TempDir, App) {
    app_mit(seite, &json!({"zeilen": []}), ws)
}

fn zeilen(texte: &[&str]) -> Value {
    let z: Vec<Value> = texte
        .iter()
        .enumerate()
        .map(|(i, t)| {
            json!({"n": i + 1, "y": 0.1 + 0.05 * i as f64, "x0": 0.1, "x1": 0.9, "text": t})
        })
        .collect();
    json!({"bild": "DSC1.jpg", "zeilen": z})
}

fn text(app: &App, i: usize) -> String {
    offen(app).seite.zeile(i).unwrap()["text"]
        .as_str()
        .unwrap()
        .to_string()
}

fn gezeigt(app: &App, i: usize) -> String {
    bearbeiten::anzeige(offen(app)).zeile(i).unwrap()["text"]
        .as_str()
        .unwrap()
        .to_string()
}

fn marke(app: &App) -> Marke {
    offen(app).schreibmarke.as_ref().unwrap().auswahl.marke
}

fn spiegel(app: &mut App, n: SpiegelNachricht) {
    senden(app, Message::Spiegel(n));
}

fn tippen(app: &mut App, s: &str) {
    for c in s.chars() {
        spiegel(app, SpiegelNachricht::Tippen(c.to_string()));
    }
}

fn pause(app: &mut App) {
    spiegel(
        app,
        SpiegelNachricht::Pause(Instant::now() + Duration::from_millis(1100)),
    );
}

/// Foto der Seite ohne Datei (nur die Größe zählt), das Feld der Ansicht 700 × 400.
fn foto_setzen(o: &mut OffeneSeite) {
    let feld = Size::new(700.0, 400.0);
    o.bild = Some((
        iced::widget::image::Handle::from_rgba(4, 4, vec![255u8; 64]),
        1000,
        1500,
    ));
    o.feld = Some(feld);
    o.spiegel_feld = Some(feld);
}

// ---------- Ansicht ----------

/// Eine Abschrift ohne Foto: nur der Text, ohne Meldung, ohne Zoom und ohne Werkzeuge im Foto.
/// Nennt die Seite dagegen ein Foto, das fehlt, steht das da.
#[test]
fn seite_ohne_foto_zeigt_nur_text() {
    let seite = |bild: &str| json!({"bild": bild, "zeilen": [{"n": 1, "text": "114 Joh. Muster"}]});
    for ws in [Workspace::Abschreiben, Workspace::Pruefen] {
        let (_d, mut app) = app_mit(&seite(""), &seite("fehlt.jpg"), ws);
        assert!(app.meldung.is_none(), "{:?}", app.meldung);
        assert!(offen(&app).ohne_foto() && offen(&app).bildfehler.is_none());
        let mut u = ui(&app);
        assert!(u.find("Anpassen").is_err(), "kein Zoom");
        assert!(u.find("Foto wird geladen …").is_err());
        assert!(u.find("Ansicht: Spiegelseite").is_ok());
        assert!(u.find("Seite 1 / 2").is_ok());
        drop(u);
        assert_eq!(
            lesepult_app::felder_werkzeug::lage_sperrgrund(app.projekt().unwrap()),
            Some("Diese Seite hat kein Foto")
        );
        app.menue = Some(lesepult_app::app::Menue::AnsichtFuss);
        assert!(ui(&app).find("Foto und Text gekoppelt").is_err());
        app.menue = None;

        senden(&mut app, Message::SeiteOeffnen("DSC2.json".into()));
        assert!(app.meldung.is_some(), "das genannte Foto fehlt");
        assert!(ui(&app).find("Anpassen").is_ok());
    }
}

/// Lange Abschrift ohne Foto: Das Blatt passt sich in die Mitte ein, die Ansicht folgt der
/// Schreibmarke, und eine neue Zeile bekommt keine erfundene Lage.
#[test]
fn lange_seite_ohne_foto() {
    let z: Vec<Value> = (1..=90).map(|n| json!({"n": n, "text": "Anna"})).collect();
    let (_d, mut app) = app_mit_seite(&json!({"zeilen": z}), Workspace::Abschreiben);
    // Auch entkoppelt gibt es ohne Foto nur eine Ansicht.
    app.projekt_mut().unwrap().gekoppelt = false;
    spiegel(&mut app, SpiegelNachricht::Feld(Size::new(1400.0, 600.0)));
    let a = offen(&app).spiegel_sicht(false);
    assert_eq!((a.s, a.tx, a.ty), (1.0, 200.0, 0.0));

    offen_mut(&mut app).zeile_waehlen(Some(79));
    let zeile = offen(&app).bildgroesse().unwrap().height as f64
        * lesepult_kern::satz::text_lage(&offen(&app).seite, 79).unwrap();
    assert!(offen_mut(&mut app).zu_zeile());
    let oben = offen(&app).spiegel_sicht(false).ty as f64 + zeile;
    assert!((0.0..600.0).contains(&oben), "{oben}");

    spiegel(
        &mut app,
        SpiegelNachricht::Bewegen {
            wohin: Wohin::Ende,
            erweitern: false,
        },
    );
    spiegel(&mut app, SpiegelNachricht::Enter);
    tippen(&mut app, "neu");
    pause(&mut app);
    let i = marke(&app).zeile;
    assert_eq!(text(&app, i), "neu");
    let s = &offen(&app).seite;
    assert_eq!(s.zeilen_anzahl(), 91);
    assert!(s.zeile(i).unwrap().get("y").is_none(), "{:?}", s.zeile(i));
}

#[test]
fn abschreiben_zeigt_spiegelseite() {
    let (_d, mut app) = app_mit_seite(
        &zeilen(&["Johann Bauer", "Anna Muster", "Zellingen"]),
        Workspace::Abschreiben,
    );
    // Auch wenn für Prüfen die Liste gemerkt ist: Abschreiben zeigt immer die Spiegelseite.
    app.projekt_mut().unwrap().spiegel = false;
    assert!(abschreiben::spiegel_aktiv(app.projekt().unwrap()));
    {
        let mut u = ui(&app);
        // Task 25o: Band und Fußleiste statt der Werkzeugknöpfe; kein Umschalter.
        assert!(u.find("ich unsicher").is_ok());
        assert!(u.find("Rahmen ziehen").is_ok());
        assert!(u.find("Ansicht: Spiegelseite · gekoppelt").is_ok());
        assert!(u.find("Spiegelseite").is_err(), "kein Umschalter");
        assert!(u.find("Liste").is_err(), "kein Umschalter");
    }
    // Zur Gegenprobe: in Prüfen steht mit gemerkter Liste die Liste da.
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Pruefen));
    assert!(!abschreiben::spiegel_aktiv(app.projekt().unwrap()));
    assert!(ui(&app).find("Ansicht: Liste · gekoppelt").is_ok());
    // Der Umschalter steht in der Auswahl „Ansicht“ und wirkt nur in Prüfen.
    let liste_wirkt = |app: &mut App| {
        app.menue = Some(lesepult_app::app::Menue::AnsichtFuss);
        let mut u = ui(app);
        u.click("Liste").expect("Umschalter");
        u.into_messages()
            .any(|m| matches!(m, Message::Spiegel(SpiegelNachricht::Umschalten)))
    };
    assert!(liste_wirkt(&mut app), "Prüfen hat den Umschalter");
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Abschreiben));
    assert!(!liste_wirkt(&mut app), "in Abschreiben aus");
}

#[test]
fn leere_seite_bietet_erkennung_an() {
    let leer = json!({"bild": "DSC1.jpg", "zeilen": []});
    let (_d, mut app) = app_mit(&leer, &json!({"zeilen": []}), Workspace::Abschreiben);
    {
        let mut u = ui(&app);
        u.click("Felder und Zeilen aus dem Foto …")
            .expect("Knopf der Leiste");
        let n: Vec<Message> = u.into_messages().collect();
        assert!(
            n.iter()
                .any(|m| matches!(m, Message::Vorschau(VorschauNachricht::Erkennen))),
            "{n:?}"
        );
    }
    // Ohne Foto gibt es nichts zu erkennen.
    senden(&mut app, Message::SeiteOeffnen("DSC2.json".into()));
    let mut u = ui(&app);
    assert!(u.find("Felder und Zeilen aus dem Foto …").is_err());
}

// ---------- Schreibmarke beim Öffnen ----------

#[test]
fn schreibmarke_beim_oeffnen() {
    // Erste Zeile mit Text: Marke an ihrem Ende, Fokus bei der Spiegelseite.
    let (_d, mut app) = app_mit(
        &zeilen(&["", "Heute kam Kaspar", "Anna"]),
        &zeilen(&["", ""]),
        Workspace::Abschreiben,
    );
    assert_eq!(marke(&app), Marke { zeile: 1, pos: 16 });
    assert_eq!(offen(&app).auswahl, Some(1));
    assert!(offen(&app).spiegel.fokus);
    // Nur leere Zeilen: die erste.
    senden(&mut app, Message::SeiteOeffnen("DSC2.json".into()));
    assert_eq!(marke(&app), Marke { zeile: 0, pos: 0 });
    // Blättern in Abschreiben öffnet die Seite mit der Marke am Ende ihrer ersten Textzeile.
    senden(&mut app, Message::Blaettern(-1));
    assert_eq!(offen(&app).rel, "DSC1.json", "{:?}", app.meldung);
    assert_eq!(app.projekt().unwrap().workspace, Workspace::Abschreiben);
    assert_eq!(marke(&app), Marke { zeile: 1, pos: 16 });
    senden(&mut app, Message::Blaettern(1));
    // Wechsel des Workspace auf eine offene Seite setzt sie ebenso.
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Pruefen));
    offen_mut(&mut app).schreibmarke = None;
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Abschreiben));
    assert_eq!(marke(&app), Marke { zeile: 0, pos: 0 });
}

#[test]
fn blaettern_mit_ungespeicherter_aenderung_bleibt_in_abschreiben() {
    let (_d, mut app) = app_mit(
        &zeilen(&["Heute kam Kaspar"]),
        &zeilen(&["", "Anna"]),
        Workspace::Abschreiben,
    );
    tippen(&mut app, " heim");
    pause(&mut app);
    senden(&mut app, Message::Blaettern(1));
    assert_eq!(offen(&app).rel, "DSC2.json", "{:?}", app.meldung);
    assert_eq!(app.projekt().unwrap().workspace, Workspace::Abschreiben);
    assert_eq!(marke(&app), Marke { zeile: 1, pos: 4 });

    // Aus Prüfen bleibt es beim bisherigen Verhalten (Seite mit Text: Prüfen).
    let (_d, mut app) = app_mit(
        &zeilen(&["Heute kam Kaspar"]),
        &zeilen(&["", "Anna"]),
        Workspace::Pruefen,
    );
    senden(&mut app, Message::Blaettern(1));
    assert_eq!(offen(&app).rel, "DSC2.json", "{:?}", app.meldung);
    assert_eq!(app.projekt().unwrap().workspace, Workspace::Pruefen);
}

// ---------- Leere Seite ----------

#[test]
fn leere_seite_erstes_tippen() {
    let (_d, mut app) = app_mit_seite(&json!({"zeilen": []}), Workspace::Abschreiben);
    let schritte = offen(&app).verlauf.zurueck.len();
    let sm = offen(&app).schreibmarke.clone().expect("Schreibmarke");
    assert!(sm.schwebend.is_some(), "auf der leeren Seite schwebt sie");
    assert_eq!(offen(&app).seite.zeilen_anzahl(), 0, "noch keine Zeile");
    tippen(&mut app, "Jo");
    assert_eq!(gezeigt(&app, 0), "Jo");
    pause(&mut app);
    assert_eq!(offen(&app).seite.zeilen_anzahl(), 1);
    assert_eq!(text(&app, 0), "Jo");
    assert_eq!(offen(&app).verlauf.zurueck.len(), schritte + 1);
    assert_eq!(marke(&app), Marke { zeile: 0, pos: 2 });
    senden(&mut app, Message::Rueckgaengig);
    assert_eq!(offen(&app).seite.zeilen_anzahl(), 0);

    // Eine Seite mit Feld, aber ohne Zeilen: Zeile 1 im ersten Feld.
    let (_d2, mut app) = app_mit_seite(
        &json!({"felder": [{"id": "f-1", "kasten": [0.1, 0.3, 0.9, 0.5]}], "zeilen": []}),
        Workspace::Abschreiben,
    );
    tippen(&mut app, "Anna");
    pause(&mut app);
    let z = offen(&app).seite.zeile(0).unwrap();
    assert_eq!(z["text"], "Anna");
    assert_eq!(z["feld"], "f-1");
}

// ---------- Unsicher ----------

#[test]
fn unsicher_werkzeug_letztes_wort() {
    let (_d, mut app) = app_mit_seite(&zeilen(&["Heute kam Kaspar"]), Workspace::Abschreiben);
    assert_eq!(marke(&app), Marke { zeile: 0, pos: 16 }, "am Zeilenende");
    let schritte = offen(&app).verlauf.zurueck.len();
    senden(
        &mut app,
        Message::Abschreiben(AbschreibenNachricht::Unsicher),
    );
    assert_eq!(text(&app, 0), "Heute kam [?Kaspar]");
    let u = &offen(&app).seite.zeile(0).unwrap()["unsicher"][0];
    assert_eq!(u["pruefer"], true, "{u:?}");
    assert_eq!(u["maschine"], false, "{u:?}");
    assert_eq!(
        offen(&app).verlauf.zurueck.len(),
        schritte + 1,
        "ein Schritt"
    );
    // Schreiben geht hinter der Stelle weiter, ohne sie zu ändern.
    tippen(&mut app, " und");
    pause(&mut app);
    assert!(
        text(&app, 0).starts_with("Heute kam [?Kaspar]"),
        "{}",
        text(&app, 0)
    );
    assert!(text(&app, 0).ends_with(" und"), "{}", text(&app, 0));

    // Mitten im Wort: dieses Wort.
    let (_d, mut app) = app_mit_seite(&zeilen(&["Heute kam Kaspar"]), Workspace::Abschreiben);
    spiegel(
        &mut app,
        SpiegelNachricht::Klick {
            klick: Klick::Marke {
                marke: Marke { zeile: 0, pos: 2 },
                stelle: None,
            },
            erweitern: false,
        },
    );
    senden(
        &mut app,
        Message::Abschreiben(AbschreibenNachricht::Unsicher),
    );
    assert_eq!(text(&app, 0), "[?Heute] kam Kaspar");

    // Satzzeichen am Ende: das letzte Wort davor.
    let (_d, mut app) = app_mit_seite(&zeilen(&["Heute kam Kaspar."]), Workspace::Abschreiben);
    senden(
        &mut app,
        Message::Abschreiben(AbschreibenNachricht::Unsicher),
    );
    assert_eq!(text(&app, 0), "Heute kam [?Kaspar].");
}

// ---------- Foto folgt der Schreibmarke ----------

#[test]
fn foto_folgt_schreibmarke() {
    let namen: Vec<String> = (0..30).map(|i| format!("Zeile {i}")).collect();
    let namen: Vec<&str> = namen.iter().map(String::as_str).collect();
    let (_d, mut app) = app_mit_seite(&zeilen(&namen), Workspace::Abschreiben);
    // Entkoppelt, damit sich Foto und Spiegelseite getrennt bewegen.
    senden(&mut app, Message::KopplungUmschalten);
    {
        let o = offen_mut(&mut app);
        foto_setzen(o);
        o.ansicht = FotoAnsicht {
            s: 0.4,
            tx: 0.0,
            ty: 0.0,
        };
    }
    let vorher = offen(&app).ansicht;
    let spiegel_vorher = offen(&app).spiegel_ansicht;
    // Pfeil abwärts über viele Zeilen (Zeile 25 liegt weit unter dem Ausschnitt).
    spiegel(
        &mut app,
        SpiegelNachricht::Gehe {
            marke: Marke { zeile: 25, pos: 0 },
            erweitern: false,
        },
    );
    assert_eq!(marke(&app).zeile, 25);
    let o = offen(&app);
    assert_ne!(o.ansicht, vorher, "das Foto folgt der Zeile");
    let y = o.seite.zeile(25).unwrap()["y"].as_f64().unwrap() * 1500.0;
    let ym = y as f32 * o.ansicht.s + o.ansicht.ty;
    assert!(
        ym > 0.15 * 400.0 && ym < 0.85 * 400.0,
        "die Zeile steht im Foto: {ym}"
    );
    assert_eq!(o.spiegel_ansicht, spiegel_vorher, "die Spiegelseite bleibt");
    // Auch ←/→ über die Zeilengrenze und Enter folgen.
    spiegel(
        &mut app,
        SpiegelNachricht::Bewegen {
            wohin: Wohin::Pos1,
            erweitern: false,
        },
    );
    assert_eq!(marke(&app).zeile, 25);
}

// ---------- Erkannte Zeilen füllen ----------

#[test]
fn enter_fuellt_erkannte_zeilen() {
    let (_d, mut app) = app_mit_seite(&json!({"zeilen": []}), Workspace::Abschreiben);
    // Erkennung nachgespielt: ein Block mit drei Zeilen.
    app.projekt_mut().unwrap().erkenner = std::sync::Arc::new(|_, _| {
        let mut l = lesepult_kern::layout::Layout::default();
        l.bloecke.push(lesepult_kern::layout::Block {
            kasten: [0.1, 0.1, 0.9, 0.3],
            zeilen: (0..3)
                .map(|i| lesepult_kern::layout::LageVorschlag {
                    y: 0.12 + 0.07 * f64::from(i),
                    x0: 0.1,
                    x1: 0.9,
                    spalten: Vec::new(),
                })
                .collect(),
        });
        Ok(l)
    });
    senden(&mut app, Message::Vorschau(VorschauNachricht::Erkennen));
    senden(&mut app, Message::Vorschau(VorschauNachricht::Uebernehmen));
    assert_eq!(offen(&app).seite.zeilen_anzahl(), 3, "{:?}", app.meldung);
    // Die Marke steht in der ersten erkannten Zeile.
    assert_eq!(marke(&app), Marke { zeile: 0, pos: 0 });
    tippen(&mut app, "Anna");
    spiegel(&mut app, SpiegelNachricht::Enter);
    assert_eq!(
        marke(&app),
        Marke { zeile: 1, pos: 0 },
        "die nächste erkannte Zeile"
    );
    tippen(&mut app, "Muster");
    spiegel(&mut app, SpiegelNachricht::Enter);
    tippen(&mut app, "Zellingen");
    pause(&mut app);
    assert_eq!(
        offen(&app).seite.zeilen_anzahl(),
        3,
        "keine zusätzlichen Zeilen"
    );
    assert_eq!(
        (text(&app, 0), text(&app, 1), text(&app, 2)),
        ("Anna".into(), "Muster".into(), "Zellingen".into())
    );
}

/// Bildschirmfoto des Workspace (kein Test der Funktion): `ABSCHREIBEN_BILD=<pfad.png> cargo
/// test -p lesepult-app --test abschreiben bildschirmfoto_abschreiben -- --ignored`.
#[test]
#[ignore]
fn bildschirmfoto_abschreiben() {
    use std::borrow::Cow;
    let (d, mut app) = app_mit_seite(
        &json!({
            "bild": "DSC1.JPG", "arbeitskopie": "_bilder/DSC1.jpg",
            "felder": [{"id": "f-1", "kasten": [0.06, 0.08, 0.9, 0.4]}],
            "zeilen": [
                {"n": 1, "y": 0.11, "x0": 0.08, "x1": 0.85, "feld": "f-1", "text": "Heute kam Kaspar"},
                {"n": 2, "y": 0.16, "x0": 0.08, "x1": 0.85, "feld": "f-1", "text": ""},
                {"n": 3, "y": 0.21, "x0": 0.08, "x1": 0.85, "feld": "f-1", "text": ""}
            ]
        }),
        Workspace::Abschreiben,
    );
    gemeinsam::testfoto(
        &d.path().join("Leumundsbuch/_bilder/DSC1.jpg"),
        1000,
        1500,
        [236, 230, 214],
    );
    senden(&mut app, Message::SeiteOeffnen("DSC1.json".into()));
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Abschreiben));
    senden(&mut app, Message::FensterGroesse(Size::new(1440.0, 900.0)));
    senden(&mut app, Message::FotoFeld(Size::new(640.0, 700.0)));
    spiegel(&mut app, SpiegelNachricht::Feld(Size::new(690.0, 700.0)));
    senden(&mut app, Message::FotoEinpassen);
    senden(
        &mut app,
        Message::Abschreiben(AbschreibenNachricht::Unsicher),
    );
    spiegel(&mut app, SpiegelNachricht::Enter);
    tippen(&mut app, "Anna Muster");
    let settings = iced::Settings {
        fonts: gestalt::stil::SCHRIFTEN
            .iter()
            .map(|f| Cow::Borrowed(*f))
            .collect(),
        default_font: gestalt::stil::SANS,
        antialiasing: true,
        ..Default::default()
    };
    let ziel = std::env::var("ABSCHREIBEN_BILD").map_or_else(
        |_| {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/bildschirmfotos/abschreiben.png")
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
