//! Task 25d: Felder im Foto – Erkennung mit Vorschau („Felder und Zeilen aus dem Foto …“)
//! und Werkzeug „Felder“ (Taste F).
//!
//! Alle Seiten sind **erfunden**, alles liegt unter `tempfile`; das Foto der Erkennung wird
//! im Test gezeichnet (Schriftzeilen als dunkle Rechtecke wie in den Kern-Tests), das Foto
//! der Canvas-Tests ist ein leeres Bild im Speicher.

mod gemeinsam;

use std::sync::Arc;
use std::time::Duration;

use gemeinsam::{ausfuehren, leere_app, senden};
use iced::keyboard::{self, Key, Modifiers};
use iced::mouse;
use iced::widget::canvas::Program;
use iced::{Point, Rectangle, event, window};
use lesepult_app::app::{self, App, Dialog, Message};
use lesepult_app::felder_werkzeug::{
    DREHEN_SCHRITT, DREHEN_TEXT, ERKENNEN_KURZ, FELD_LOESCHEN_FRAGE, FOLGENDE_TEXT,
    FOTO_UNGEPRUEFT, FeldNachricht, LOESCHEN_TEXT, NACHZEICHNEN_SCHRITT, NACHZEICHNEN_TEXT,
    NICHTS_GEWAEHLT, RAHMEN_ANDERE_SEITE, RAHMEN_SCHRITT, RAHMEN_TEXT, UNGEPRUEFT_WARNUNG,
    ZUSCHNITT_SCHRITT, ZUSCHNITT_TEXT, drehung_meldung, zuschnitt_meldung,
};
use lesepult_app::foto::{Foto, FotoAnsicht};
use lesepult_app::layout_vorschau::{VorschauNachricht, zaehlung};
use lesepult_app::menueleiste;
use lesepult_app::pruefen::OffeneSeite;
use lesepult_app::speicherdienst::NOTFASSUNG_OFFEN;
use lesepult_kern::felder::{feld_der_zeile, felder, zuschnitt};
use lesepult_kern::seite::Seite;
use serde_json::{Value, json};

// ---------- Hilfen ----------

fn offen(app: &App) -> &OffeneSeite {
    app.projekt().unwrap().offen.as_ref().expect("Seite offen")
}

fn offen_mut(app: &mut App) -> &mut OffeneSeite {
    app.projekt_mut().unwrap().offen.as_mut().unwrap()
}

fn seite(app: &App) -> &Seite {
    &offen(app).seite
}

fn texte(app: &App) -> Vec<String> {
    let s = seite(app);
    (0..s.zeilen_anzahl())
        .map(|i| s.zeile(i).unwrap()["text"].as_str().unwrap().to_string())
        .collect()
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

fn feld(m: FeldNachricht) -> Message {
    Message::Feld(m)
}

fn vorschau(m: VorschauNachricht) -> Message {
    Message::Vorschau(m)
}

/// Freies Projekt „Leumundsbuch“ mit der Seite `DSC09999.json`, geöffnet in Prüfen.
fn app_mit_seite(seite: &Value) -> (tempfile::TempDir, App) {
    let (dir, mut app) = leere_app();
    let ordner = dir.path().join("Leumundsbuch");
    std::fs::create_dir_all(&ordner).unwrap();
    std::fs::write(
        ordner.join("projekt.json"),
        r#"{"muster": "frei", "zusaetze": []}"#,
    )
    .unwrap();
    std::fs::write(ordner.join("DSC09999.json"), seite.to_string()).unwrap();
    senden(&mut app, Message::OeffnenGewaehlt(Some(ordner)));
    senden(&mut app, Message::SeiteOeffnen("DSC09999.json".into()));
    assert_eq!(offen(&app).rel, "DSC09999.json", "{:?}", app.meldung);
    (dir, app)
}

// ---------- Erkennung mit Vorschau ----------

const PAPIER: u8 = 230;
const TINTE: u8 = 40;

struct Zufall(u64);

impl Zufall {
    fn zahl(&mut self, bis: u32) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) % u64::from(bis)) as u32
    }
}

/// Zeichnet ein Blatt 1200×1800 mit zehn Schriftzeilen (Mitte `0,2 + i · 0,035`, von 0,1
/// bis 0,9 der Breite): Buchstaben als dunkle Rechtecke, Wortlücken dazwischen.
fn foto_zeichnen(pfad: &std::path::Path) {
    let (w, h) = (1200u32, 1800u32);
    let mut b = image::GrayImage::from_pixel(w, h, image::Luma([PAPIER]));
    let rechteck = |b: &mut image::GrayImage, x0: u32, x1: u32, y0: u32, y1: u32| {
        for y in y0..y1 {
            for x in x0..x1 {
                b.put_pixel(x, y, image::Luma([TINTE]));
            }
        }
    };
    let mut z = Zufall(7);
    for i in 0..10 {
        let yc = ((0.2 + f64::from(i) * 0.035) * f64::from(h)).round() as u32;
        let mut x = 120;
        let ende = 1080;
        let mut n = 0;
        while x + 10 < ende {
            let gw = (8 + z.zahl(10)).min(ende - 10 - x);
            let halb = if z.zahl(2) == 0 { 15 } else { 7 };
            rechteck(&mut b, x, x + gw, yc - halb, yc + halb);
            x += gw + 4 + z.zahl(4);
            n += 1;
            if n % 6 == 0 {
                x += 16;
            }
        }
    }
    std::fs::create_dir_all(pfad.parent().unwrap()).unwrap();
    image::DynamicImage::ImageLuma8(b)
        .into_rgb8()
        .save_with_format(pfad, image::ImageFormat::Jpeg)
        .unwrap();
}

/// Seite mit zwölf Zeilen Text ohne Lage (zwei mehr, als das Foto zeigt).
fn seite_ohne_lage() -> Value {
    let zeilen: Vec<Value> = (1..=12)
        .map(|n| json!({"n": n, "text": format!("Anna Muster Zeile {n} mit etwas Text")}))
        .collect();
    json!({"bild": "DSC09999.JPG", "foto": "DSC09999.jpg", "arbeitskopie": "_bilder/DSC09999.jpg", "zeilen": zeilen})
}

/// Die Felderkennung rechnet ohne Optimierung auf langsamen Rechnern länger als die üblichen 20 s.
const LANGE: Duration = Duration::from_secs(120);

/// App mit der Seite ohne Lage und dem gezeichneten Foto als Arbeitskopie.
fn app_mit_foto() -> (tempfile::TempDir, App) {
    let (dir, mut app) = leere_app();
    let ordner = dir.path().join("Leumundsbuch");
    std::fs::create_dir_all(&ordner).unwrap();
    std::fs::write(
        ordner.join("projekt.json"),
        r#"{"muster": "frei", "zusaetze": []}"#,
    )
    .unwrap();
    std::fs::write(ordner.join("DSC09999.json"), seite_ohne_lage().to_string()).unwrap();
    senden(&mut app, Message::OeffnenGewaehlt(Some(ordner)));
    let bilder = app.projekt().unwrap().projekt.bilder();
    foto_zeichnen(&bilder.join("DSC09999.jpg"));
    senden(&mut app, Message::SeiteOeffnen("DSC09999.json".into()));
    assert_eq!(offen(&app).rel, "DSC09999.json", "{:?}", app.meldung);
    app.projekt_mut().unwrap().frist = LANGE;
    (dir, app)
}

#[test]
fn vorschau_aendert_nichts_bis_uebernehmen() {
    let (_d, mut app) = app_mit_foto();
    let vorher = seite(&app).clone();
    let schritte_vorher = schritte(&app);
    senden(&mut app, vorschau(VorschauNachricht::Erkennen));
    let o = offen(&app);
    let v = o
        .felder_vorschau
        .as_ref()
        .unwrap_or_else(|| panic!("Vorschau erwartet: {:?}", app.meldung));
    assert_eq!(v.layout.bloecke.len(), 1, "{:?}", v.layout.bloecke);
    assert_eq!(v.layout.bloecke[0].zeilen.len(), 10);
    assert_eq!(zaehlung(v), "1 Feld · 10 Zeilen · 2 ohne Lage");
    // Nichts an der Seite: kein Feld, keine Lage, kein Schritt, nicht geändert.
    assert_eq!(o.seite, vorher);
    assert!(!o.geaendert);
    assert_eq!(schritte(&app), schritte_vorher);
    assert!(o.erkennung.is_none(), "die Erkennung ist fertig");

    // Die Leiste: Übernehmen, Abbrechen, die Zählung; die Erklärung nur im Tooltip.
    let mut ui = gemeinsam::ui(&app);
    assert!(ui.find("Übernehmen").is_ok());
    assert!(ui.find("Abbrechen").is_ok());
    assert!(ui.find("1 Feld · 10 Zeilen · 2 ohne Lage").is_ok());
    assert!(ui.find("Kein Text geht verloren").is_err());
    drop(ui);

    // Übernehmen: ein Feld, jede Zeile hat Text wie vorher, nichts verworfen.
    senden(&mut app, vorschau(VorschauNachricht::Uebernehmen));
    let s = seite(&app);
    assert!(offen(&app).felder_vorschau.is_none());
    assert_eq!(felder(s).len(), 1);
    assert!(
        felder(s)[0]
            .id
            .as_deref()
            .is_some_and(|i| i.starts_with("f-"))
    );
    let mut alt: Vec<String> = (0..12)
        .map(|i| vorher.zeile(i).unwrap()["text"].as_str().unwrap().into())
        .collect();
    let mut neu: Vec<String> = texte(&app).into_iter().filter(|t| !t.is_empty()).collect();
    alt.sort();
    neu.sort();
    assert_eq!(neu, alt, "kein Text geht verloren");
    let mit_lage = (0..s.zeilen_anzahl())
        .filter(|&i| s.zeile(i).unwrap().contains_key("y"))
        .count();
    assert_eq!(mit_lage, 10);
    assert!(offen(&app).geaendert);
}

#[test]
fn uebernehmen_ein_rueckgaengig_schritt() {
    let (_d, mut app) = app_mit_foto();
    let vorher = seite(&app).clone();
    senden(&mut app, vorschau(VorschauNachricht::Erkennen));
    assert!(offen(&app).felder_vorschau.is_some(), "{:?}", app.meldung);
    let n = schritte(&app);
    senden(&mut app, vorschau(VorschauNachricht::Uebernehmen));
    assert_eq!(schritte(&app), n + 1, "ein Rückgängig-Schritt");
    assert_ne!(*seite(&app), vorher);
    assert_eq!(
        app.projekt().unwrap().rueckgaengig_text(),
        Some("Felder aus dem Foto")
    );
    senden(&mut app, Message::Rueckgaengig);
    assert_eq!(
        *seite(&app),
        vorher,
        "Rückgängig holt die Seite ganz zurück"
    );

    // Wurde die Seite zwischen Vorschau und Übernehmen geändert, gilt die Seite von
    // jetzt (neu zugeordnet), weiter ein Schritt, kein Text geht verloren.
    senden(&mut app, vorschau(VorschauNachricht::Erkennen));
    offen_mut(&mut app).aendern_als("Text", |s| {
        s.zeile_mut(0)
            .unwrap()
            .insert("text".into(), json!("Anna Muster geändert"));
    });
    senden(&mut app, Message::ZeileWaehlen(None));
    let n = schritte(&app);
    senden(&mut app, vorschau(VorschauNachricht::Uebernehmen));
    assert_eq!(schritte(&app), n + 1);
    assert!(texte(&app).contains(&"Anna Muster geändert".to_string()));
    assert_eq!(texte(&app).iter().filter(|t| !t.is_empty()).count(), 12);
}

#[test]
fn abbrechen_laesst_seite() {
    let (_d, mut app) = app_mit_foto();
    let vorher = seite(&app).clone();
    senden(&mut app, vorschau(VorschauNachricht::Erkennen));
    assert!(offen(&app).felder_vorschau.is_some(), "{:?}", app.meldung);
    senden(&mut app, vorschau(VorschauNachricht::Abbrechen));
    assert!(offen(&app).felder_vorschau.is_none());
    assert_eq!(*seite(&app), vorher);
    assert!(!offen(&app).geaendert);
    // Esc bricht die Vorschau ebenso ab.
    senden(&mut app, vorschau(VorschauNachricht::Erkennen));
    assert!(offen(&app).felder_vorschau.is_some());
    senden(&mut app, Message::MenueSchliessen);
    assert!(offen(&app).felder_vorschau.is_none());
    assert_eq!(*seite(&app), vorher);
    // Ein spätes Ergebnis nach dem Abbrechen zeigt keine Vorschau.
    let tab = app.projekt().unwrap().id;
    senden(
        &mut app,
        vorschau(VorschauNachricht::Erkannt {
            tab,
            rel: "DSC09999.json".into(),
            nr: 999_999,
            ergebnis: Ok(Default::default()),
        }),
    );
    assert!(offen(&app).felder_vorschau.is_none());
    // Übernehmen ohne Vorschau tut nichts.
    senden(&mut app, vorschau(VorschauNachricht::Uebernehmen));
    assert_eq!(*seite(&app), vorher);
}

#[test]
fn frist_zeigt_fehler() {
    let (_d, mut app) = app_mit_seite(&seite_ohne_lage());
    let vorher = seite(&app).clone();
    {
        let t = app.projekt_mut().unwrap();
        t.frist = Duration::from_millis(50);
        t.erkenner = Arc::new(|_, _| {
            std::thread::sleep(Duration::from_millis(600));
            Ok(Default::default())
        });
    }
    senden(&mut app, vorschau(VorschauNachricht::Erkennen));
    let m = app.meldung.as_ref().expect("Meldung");
    assert!(m.fehler, "{m:?}");
    assert!(m.text.contains("antwortet nicht"), "{}", m.text);
    // F-I4: ein Fehler mit Aktion.
    assert!(
        matches!(
            &m.aktion,
            Some((t, Message::Vorschau(VorschauNachricht::Erkennen))) if t == "Erneut versuchen"
        ),
        "{m:?}"
    );
    let o = offen(&app);
    assert!(o.felder_vorschau.is_none());
    assert!(o.erkennung.is_none(), "die Erkennung gilt als beendet");
    assert_eq!(o.seite, vorher);

    // Ein Fehler der Erkennung (kein Foto) erscheint ebenso.
    app.projekt_mut().unwrap().erkenner = Arc::new(|_, _| Err("Bild fehlt".into()));
    app.projekt_mut().unwrap().frist = LANGE;
    senden(&mut app, vorschau(VorschauNachricht::Erkennen));
    assert!(meldung(&app).contains("Bild fehlt"), "{}", meldung(&app));
    // Ohne erkannte Schrift: Meldung, keine Vorschau.
    app.projekt_mut().unwrap().erkenner = Arc::new(|_, _| Ok(Default::default()));
    senden(&mut app, vorschau(VorschauNachricht::Erkennen));
    assert!(offen(&app).felder_vorschau.is_none());
    assert!(!meldung(&app).is_empty());
}

// ---------- Werkzeug „Felder“ ----------

/// Erfundene Seite mit drei Feldern: links oben (drei Zeilen), rechts daneben (zwei
/// Zeilen), unten ein leeres.
fn seite_mit_feldern() -> Value {
    json!({
        "bild": "DSC09999.JPG",
        "felder": [
            {"id": "f-00000001", "kasten": [0.1, 0.28, 0.6, 0.38]},
            {"id": "f-00000002", "kasten": [0.62, 0.37, 0.95, 0.44], "art": "Randnotiz"},
            {"id": "f-00000003", "kasten": [0.1, 0.6, 0.5, 0.7]}
        ],
        "zeilen": [
            {"id": "z-00000001", "n": 1, "y": 0.3, "x0": 0.115, "x1": 0.6, "feld": "f-00000001", "text": "Der Pflegschaftsrath"},
            {"id": "z-00000002", "n": 2, "y": 0.33, "x0": 0.115, "x1": 0.6, "feld": "f-00000001", "text": "u."},
            {"id": "z-00000003", "n": 3, "y": 0.36, "x0": 0.115, "x1": 0.6, "feld": "f-00000001", "text": "die Gd. Verwaltung"},
            {"id": "z-00000004", "n": 4, "y": 0.39, "x0": 0.62, "x1": 0.9425, "feld": "f-00000002", "text": "der Anna Muster"},
            {"id": "z-00000005", "n": 5, "y": 0.42, "x0": 0.62, "x1": 0.9425, "feld": "f-00000002", "text": "betr."}
        ]
    })
}

fn kasten(app: &App, f: usize) -> [f64; 4] {
    felder(seite(app))[f].kasten
}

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

/// Spielt Ereignisse auf dem Foto-Canvas (Werkzeug „Felder“ an) und sammelt die
/// Nachrichten.
fn ereignisse(app: &App, folge: &[(iced::Event, Point)]) -> Vec<Message> {
    let (o, projekt) = foto_vorlage(app);
    let foto = Foto::neu(&o, &[], &projekt, app.projekt().unwrap().workspace).mit_felder(true);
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

fn rechts() -> iced::Event {
    iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right))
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

#[test]
fn feld_ziehen_ein_schritt() {
    assert!(matches!(
        taste(Key::Character("f".into()), Modifiers::empty()),
        Some(Message::Feld(FeldNachricht::Umschalten))
    ));
    let (_d, mut app) = app_mit_seite(&seite_mit_feldern());
    senden(&mut app, feld(FeldNachricht::Umschalten));
    assert!(app.projekt().unwrap().felder);
    // „Lage“ und „Felder“ schließen einander aus.
    senden(&mut app, Message::LageUmschalten);
    assert!(app.projekt().unwrap().lage && !app.projekt().unwrap().felder);
    senden(&mut app, feld(FeldNachricht::Umschalten));
    assert!(!app.projekt().unwrap().lage && app.projekt().unwrap().felder);

    // Klick in ein Feld wählt es.
    let k = kasten(&app, 1);
    let mitte = bei((k[0] + k[2]) / 2.0, (k[1] + k[3]) / 2.0);
    let n = ereignisse(&app, &[(druck(), mitte), (los(), mitte)]);
    assert_eq!(n.len(), 1, "{n:?}");
    assert!(matches!(
        n[0],
        Message::Feld(FeldNachricht::Waehlen(Some(1)))
    ));
    senden(&mut app, n[0].clone());
    assert_eq!(offen(&app).feld_auswahl, Some(1));

    // Rechter Anfasser von 0,95 nach 0,98 in vielen kleinen Schritten: ein Ereignis.
    let y = (k[1] + k[3]) / 2.0;
    let mut folge = vec![(druck(), bei(0.95, y))];
    for i in 1..=6 {
        let x = 0.95 + 0.005 * f64::from(i);
        folge.push((bewegt(bei(x, y + 0.003)), bei(x, y + 0.003)));
    }
    folge.push((los(), bei(0.98, y + 0.003)));
    let n = ereignisse(&app, &folge);
    assert_eq!(n.len(), 1, "{n:?}");
    let Message::Feld(FeldNachricht::Geaendert {
        feld: 1,
        kasten: neu,
    }) = n[0]
    else {
        panic!("Geaendert erwartet: {n:?}");
    };
    assert_eq!(neu, [0.62, 0.37, 0.98, 0.44]);
    let vorher = schritte(&app);
    senden(&mut app, n[0].clone());
    assert_eq!(kasten(&app, 1), [0.62, 0.37, 0.98, 0.44]);
    assert_eq!(schritte(&app), vorher + 1, "ein Rückgängig-Schritt");
    // Unbekannte Schlüssel des Feldes bleiben, die Zeilen bleiben in ihrem Feld.
    assert_eq!(seite(&app).doc()["felder"][1]["art"], json!("Randnotiz"));
    assert_eq!(feld_der_zeile(seite(&app), 3), 1);
    senden(&mut app, Message::Rueckgaengig);
    assert_eq!(kasten(&app, 1), [0.62, 0.37, 0.95, 0.44]);

    // Esc während des Ziehens bricht ab: keine Nachricht.
    let esc = iced::Event::Keyboard(keyboard::Event::KeyPressed {
        key: Key::Named(keyboard::key::Named::Escape),
        modified_key: Key::Named(keyboard::key::Named::Escape),
        physical_key: keyboard::key::Physical::Unidentified(
            keyboard::key::NativeCode::Unidentified,
        ),
        location: keyboard::Location::Standard,
        modifiers: Modifiers::empty(),
        text: None,
        repeat: false,
    });
    let n = ereignisse(
        &app,
        &[
            (druck(), bei(0.95, y)),
            (bewegt(bei(0.99, y)), bei(0.99, y)),
            (esc, bei(0.99, y)),
            (los(), bei(0.99, y)),
        ],
    );
    assert!(n.is_empty(), "{n:?}");
}

#[test]
fn alt_ziehen_legt_feld_an() {
    let (_d, mut app) = app_mit_seite(&seite_mit_feldern());
    senden(&mut app, feld(FeldNachricht::Umschalten));
    let n = ereignisse(
        &app,
        &[
            (tasten(Modifiers::ALT), bei(0.62, 0.48)),
            (druck(), bei(0.62, 0.48)),
            (bewegt(bei(0.8, 0.5)), bei(0.8, 0.5)),
            (bewegt(bei(0.9, 0.55)), bei(0.9, 0.55)),
            (los(), bei(0.9, 0.55)),
        ],
    );
    assert_eq!(n.len(), 1, "{n:?}");
    let Message::Feld(FeldNachricht::Neu(k)) = n[0] else {
        panic!("Neu erwartet: {n:?}");
    };
    assert_eq!(k, [0.62, 0.48, 0.9, 0.55]);
    let vorher = schritte(&app);
    let texte_vorher = texte(&app);
    senden(&mut app, n[0].clone());
    let f = felder(seite(&app));
    assert_eq!(f.len(), 4);
    // In Lesereihenfolge hinter dem rechten Feld (darüber), vor dem unteren.
    assert_eq!(f[2].kasten, [0.62, 0.48, 0.9, 0.55]);
    assert!(f[2].id.as_deref().is_some_and(|i| i.starts_with("f-")));
    assert_eq!(offen(&app).feld_auswahl, Some(2));
    assert_eq!(schritte(&app), vorher + 1);
    assert_eq!(texte(&app), texte_vorher);
    // Zu klein: nichts.
    senden(&mut app, feld(FeldNachricht::Neu([0.1, 0.8, 0.101, 0.801])));
    assert_eq!(felder(seite(&app)).len(), 4);
}

#[test]
fn feld_mit_text_loeschen_fragt() {
    let (_d, mut app) = app_mit_seite(&seite_mit_feldern());
    senden(&mut app, feld(FeldNachricht::Umschalten));
    // Rechtsklick in ein Feld öffnet sein Kontextmenü.
    let k = kasten(&app, 1);
    let mitte = bei((k[0] + k[2]) / 2.0, (k[1] + k[3]) / 2.0);
    let n = ereignisse(&app, &[(rechts(), mitte)]);
    assert_eq!(n.len(), 1, "{n:?}");
    assert!(matches!(
        n[0],
        Message::Feld(FeldNachricht::Menue { feld: 1, .. })
    ));
    senden(&mut app, n[0].clone());
    let mut ui = gemeinsam::ui(&app);
    for t in ["Feld löschen", "Früher lesen", "Später lesen"] {
        assert!(ui.find(t).is_ok(), "{t}");
    }
    drop(ui);

    // Leeres Feld: sofort, ohne Frage.
    let n = schritte(&app);
    senden(&mut app, feld(FeldNachricht::Loeschen(2)));
    assert!(app.dialog.is_none());
    assert_eq!(felder(seite(&app)).len(), 2);
    assert_eq!(schritte(&app), n + 1);
    assert!(offen(&app).feld_menue.is_none());

    // Mit Text: erst die Frage, nichts geändert.
    let vorher = seite(&app).clone();
    senden(&mut app, feld(FeldNachricht::Loeschen(1)));
    assert!(
        matches!(
            app.dialog,
            Some(Dialog::FeldLoeschen {
                feld: 1,
                ziel: 0,
                ..
            })
        ),
        "{:?}",
        app.dialog
    );
    assert_eq!(*seite(&app), vorher);
    let mut ui = gemeinsam::ui(&app);
    assert!(ui.find(FELD_LOESCHEN_FRAGE.t()).is_ok());
    assert!(ui.find("Übernehmen").is_ok());
    assert!(ui.find("Abbrechen").is_ok());
    drop(ui);
    // Abbrechen
    senden(&mut app, Message::MenueSchliessen);
    assert!(app.dialog.is_none());
    assert_eq!(*seite(&app), vorher);
    // Übernehmen: die Zeilen gehen ins Feld davor, kein Text geht verloren.
    senden(&mut app, feld(FeldNachricht::Loeschen(1)));
    let n = schritte(&app);
    senden(&mut app, feld(FeldNachricht::LoeschenBestaetigt));
    assert!(app.dialog.is_none());
    let s = seite(&app);
    assert_eq!(felder(s).len(), 1);
    assert_eq!(texte(&app).len(), 5);
    for i in 0..5 {
        assert_eq!(s.zeile(i).unwrap()["feld"], json!("f-00000001"));
    }
    assert_eq!(schritte(&app), n + 1);
    senden(&mut app, Message::Rueckgaengig);
    assert_eq!(*seite(&app), vorher);

    // Das erste Feld: „davor“ ist das nächste.
    senden(&mut app, feld(FeldNachricht::Loeschen(0)));
    assert!(matches!(
        app.dialog,
        Some(Dialog::FeldLoeschen {
            feld: 0,
            ziel: 1,
            ..
        })
    ));
    senden(&mut app, feld(FeldNachricht::LoeschenBestaetigt));
    assert_eq!(felder(seite(&app)).len(), 1);
    assert_eq!(seite(&app).zeile(0).unwrap()["feld"], json!("f-00000002"));
    assert_eq!(texte(&app).len(), 5);
}

#[test]
fn reihenfolge_aendern_ordnet_zeilen() {
    let (_d, mut app) = app_mit_seite(&seite_mit_feldern());
    senden(&mut app, feld(FeldNachricht::Umschalten));
    senden(&mut app, feld(FeldNachricht::Waehlen(Some(0))));
    let n = schritte(&app);
    senden(&mut app, feld(FeldNachricht::Spaeter(0)));
    let s = seite(&app);
    let ids: Vec<_> = felder(s).into_iter().map(|f| f.id.unwrap()).collect();
    assert_eq!(ids, ["f-00000002", "f-00000001", "f-00000003"]);
    assert_eq!(
        texte(&app),
        [
            "der Anna Muster",
            "betr.",
            "Der Pflegschaftsrath",
            "u.",
            "die Gd. Verwaltung"
        ]
    );
    let nummern: Vec<_> = (0..5).map(|i| s.zeile(i).unwrap()["n"].clone()).collect();
    assert_eq!(nummern, [json!(1), json!(2), json!(3), json!(4), json!(5)]);
    assert_eq!(offen(&app).feld_auswahl, Some(1), "die Wahl folgt dem Feld");
    assert_eq!(schritte(&app), n + 1);
    senden(&mut app, feld(FeldNachricht::Frueher(1)));
    assert_eq!(texte(&app)[0], "Der Pflegschaftsrath");
    assert_eq!(offen(&app).feld_auswahl, Some(0));
    // Am Rand geht es nicht weiter.
    let vorher = seite(&app).clone();
    senden(&mut app, feld(FeldNachricht::Frueher(0)));
    senden(&mut app, feld(FeldNachricht::Spaeter(2)));
    assert_eq!(*seite(&app), vorher);
}

#[test]
fn gesperrt_kein_knopf() {
    let (_d, mut app) = app_mit_seite(&seite_mit_feldern());
    senden(&mut app, feld(FeldNachricht::Umschalten));
    senden(&mut app, feld(FeldNachricht::Waehlen(Some(0))));
    // Menüeintrag „Felder und Zeilen aus dem Foto …“
    assert!(menueleiste::IDS.contains(&"felder-erkennen"));
    assert!(matches!(
        menueleiste::nachricht("felder-erkennen"),
        Some(Message::Vorschau(VorschauNachricht::Erkennen))
    ));
    {
        let mut ui = gemeinsam::ui(&app);
        ui.click(ERKENNEN_KURZ.t()).unwrap();
        let n: Vec<_> = ui.into_messages().collect();
        assert!(
            n.iter()
                .any(|m| matches!(m, Message::Vorschau(VorschauNachricht::Erkennen))),
            "{n:?}"
        );
    }
    let vorher = seite(&app).clone();
    offen_mut(&mut app).notfassung = true;
    {
        let mut ui = gemeinsam::ui(&app);
        ui.click(ERKENNEN_KURZ.t()).unwrap();
        let n: Vec<_> = ui.into_messages().collect();
        assert!(n.is_empty(), "Knopf aus: {n:?}");
    }
    for m in [
        vorschau(VorschauNachricht::Erkennen),
        feld(FeldNachricht::Geaendert {
            feld: 0,
            kasten: [0.1, 0.2, 0.6, 0.38],
        }),
        feld(FeldNachricht::Neu([0.6, 0.5, 0.9, 0.55])),
        feld(FeldNachricht::Loeschen(2)),
        feld(FeldNachricht::Loeschen(1)),
        feld(FeldNachricht::Spaeter(0)),
        feld(FeldNachricht::Frueher(1)),
    ] {
        app.meldung = None;
        let name = format!("{m:?}");
        senden(&mut app, m);
        assert_eq!(*seite(&app), vorher, "{name}");
        assert_eq!(meldung(&app), NOTFASSUNG_OFFEN.t(), "{name}");
        assert!(app.dialog.is_none(), "{name}");
        assert!(offen(&app).erkennung.is_none(), "{name}");
    }
    // Eine fertige Vorschau lässt sich gesperrt nicht übernehmen (Knopf aus).
    offen_mut(&mut app).notfassung = false;
    app.projekt_mut().unwrap().erkenner = Arc::new(|_, _| {
        Ok(lesepult_kern::layout::Layout {
            bloecke: vec![lesepult_kern::layout::Block {
                kasten: [0.1, 0.28, 0.6, 0.38],
                zeilen: vec![lesepult_kern::layout::LageVorschlag {
                    y: 0.3,
                    x0: 0.11,
                    x1: 0.59,
                    spalten: vec![],
                }],
            }],
            doppelseite: false,
            bund: None,
        })
    });
    senden(&mut app, vorschau(VorschauNachricht::Erkennen));
    assert!(offen(&app).felder_vorschau.is_some(), "{:?}", app.meldung);
    {
        let mut ui = gemeinsam::ui(&app);
        ui.click("Übernehmen").unwrap();
        let n: Vec<_> = ui.into_messages().collect();
        assert!(
            n.iter()
                .any(|m| matches!(m, Message::Vorschau(VorschauNachricht::Uebernehmen))),
            "{n:?}"
        );
    }
    offen_mut(&mut app).notfassung = true;
    {
        let mut ui = gemeinsam::ui(&app);
        ui.click("Übernehmen").unwrap();
        let n: Vec<_> = ui.into_messages().collect();
        assert!(n.is_empty(), "Knopf aus: {n:?}");
    }
    app.meldung = None;
    senden(&mut app, vorschau(VorschauNachricht::Uebernehmen));
    assert_eq!(*seite(&app), vorher);
    assert_eq!(meldung(&app), NOTFASSUNG_OFFEN.t());
    assert!(offen(&app).felder_vorschau.is_some(), "die Vorschau bleibt");
}

/// Vorschau, Werkzeug „Felder“ und Werkzeug „Lage“ mit Feldnummern lassen sich mit dem
/// gezeichneten Foto zeichnen; die Vorschau ändert das Bild, Abbrechen stellt es wieder her.
#[test]
fn ansicht_zeichnet_vorschau_und_felder() {
    let (_d, mut app) = app_mit_foto();
    assert!(
        offen(&app).bild.is_some(),
        "Foto geladen: {:?}",
        app.meldung
    );
    senden(&mut app, feld(FeldNachricht::Umschalten));
    let ohne = gemeinsam::bild_hash(&mut gemeinsam::ui(&app));
    senden(&mut app, vorschau(VorschauNachricht::Erkennen));
    let mit = gemeinsam::bild_hash(&mut gemeinsam::ui(&app));
    assert_ne!(ohne, mit, "die Vorschau ist zu sehen");
    senden(&mut app, vorschau(VorschauNachricht::Abbrechen));
    assert_eq!(gemeinsam::bild_hash(&mut gemeinsam::ui(&app)), ohne);
    senden(&mut app, vorschau(VorschauNachricht::Erkennen));
    senden(&mut app, vorschau(VorschauNachricht::Uebernehmen));
    senden(&mut app, feld(FeldNachricht::Neu([0.1, 0.6, 0.5, 0.7])));
    assert_eq!(felder(seite(&app)).len(), 2);
    let felder_bild = gemeinsam::bild_hash(&mut gemeinsam::ui(&app));
    senden(&mut app, Message::LageUmschalten);
    let lage_bild = gemeinsam::bild_hash(&mut gemeinsam::ui(&app));
    assert_ne!(felder_bild, lage_bild);
}

// ---------- Task 25m: Zuschnitt (Ruling R86), Rahmen ziehen (Ruling R87) ----------

/// „Zuschnitt …“: Rahmen mit Anfassern (ohne Foto die ganze Seite), Anfasser oben links
/// ziehen gibt beim Loslassen ein Ereignis; „Übernehmen“ schreibt `zuschnitt` als **ein**
/// Rückgängig-Schritt; Rückgängig holt die Seite byte-gleich zurück.
#[test]
fn zuschnitt_uebernehmen_ein_schritt() {
    let (_d, mut app) = app_mit_seite(&seite_mit_feldern());
    senden(&mut app, feld(FeldNachricht::Umschalten));
    {
        let mut ui = gemeinsam::ui(&app);
        assert!(ui.find(ZUSCHNITT_TEXT.t()).is_ok());
        assert!(ui.find(RAHMEN_TEXT.t()).is_ok());
    }
    let vorher = seite(&app).zu_bytes();
    senden(&mut app, feld(FeldNachricht::ZuschnittBeginnen));
    assert_eq!(offen(&app).zuschnitt_entwurf, Some([0.0, 0.0, 1.0, 1.0]));
    {
        let mut ui = gemeinsam::ui(&app);
        assert!(ui.find(FOLGENDE_TEXT.t()).is_ok());
        assert!(ui.find("Übernehmen").is_ok());
    }
    // Anfasser oben links von (0, 0) nach (0,1 / 0,05)
    let mut folge = vec![(druck(), bei(0.0, 0.0))];
    for i in 1..=5 {
        let t = f64::from(i) / 5.0;
        folge.push((bewegt(bei(0.1 * t, 0.05 * t)), bei(0.1 * t, 0.05 * t)));
    }
    folge.push((los(), bei(0.1, 0.05)));
    let n = ereignisse(&app, &folge);
    assert_eq!(n.len(), 1, "{n:?}");
    let Message::Feld(FeldNachricht::ZuschnittGezogen(k)) = n[0] else {
        panic!("ZuschnittGezogen erwartet: {n:?}");
    };
    assert_eq!(k, [0.1, 0.05, 1.0, 1.0]);
    senden(&mut app, n[0].clone());
    // bis „Übernehmen“ ändert sich die Seite nicht
    assert_eq!(seite(&app).zu_bytes(), vorher);
    let schritte_vorher = schritte(&app);
    senden(&mut app, feld(FeldNachricht::ZuschnittUebernehmen));
    assert_eq!(
        schritte(&app),
        schritte_vorher + 1,
        "ein Rückgängig-Schritt"
    );
    assert_eq!(zuschnitt(seite(&app)), Some([0.1, 0.05, 1.0, 1.0]));
    assert!(offen(&app).zuschnitt_entwurf.is_none());
    assert_eq!(
        app.projekt().unwrap().rueckgaengig_text(),
        Some(ZUSCHNITT_SCHRITT.t())
    );
    senden(&mut app, Message::Rueckgaengig);
    assert_eq!(seite(&app).zu_bytes(), vorher);
    // Abbrechen (und Esc) lassen die Seite
    senden(&mut app, feld(FeldNachricht::ZuschnittBeginnen));
    senden(
        &mut app,
        feld(FeldNachricht::ZuschnittGezogen([0.2, 0.2, 0.8, 0.8])),
    );
    senden(&mut app, feld(FeldNachricht::ZuschnittAbbrechen));
    assert!(offen(&app).zuschnitt_entwurf.is_none());
    assert_eq!(seite(&app).zu_bytes(), vorher);
}

/// „Für folgende Seiten übernehmen“: die offene Seite (ein Schritt) und jede folgende Seite
/// desselben Ordners **ohne** Zuschnitt; eine mit eigenem Zuschnitt und Seiten anderer
/// Ordner bleiben unberührt. Meldung „Zuschnitt auf n Seiten übernommen“.
#[test]
fn zuschnitt_fuer_folgende_seiten() {
    let (dir, mut app) = leere_app();
    let ordner = dir.path().join("Register");
    let seite_json = |z: Option<Value>| {
        let mut v = json!({"bild": "x.jpg", "zeilen": [{"n": 1, "text": "Anna Muster"}]});
        if let Some(z) = z {
            v["zuschnitt"] = z;
        }
        v.to_string()
    };
    for (rel, z) in [
        ("V/SAM_9001.json", None),
        ("V/SAM_9002.json", Some(json!([0.2, 0.2, 0.7, 0.7]))),
        ("V/SAM_9003.json", None),
        ("V/SAM_9004.json", None),
        ("VI/SAM_9100.json", None),
    ] {
        let p = ordner.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, seite_json(z)).unwrap();
    }
    std::fs::write(
        ordner.join("projekt.json"),
        r#"{"muster": "frei", "zusaetze": []}"#,
    )
    .unwrap();
    senden(&mut app, Message::OeffnenGewaehlt(Some(ordner.clone())));
    senden(&mut app, Message::SeiteOeffnen("V/SAM_9001.json".into()));
    assert_eq!(offen(&app).rel, "V/SAM_9001.json", "{:?}", app.meldung);
    senden(&mut app, feld(FeldNachricht::Umschalten));
    senden(&mut app, feld(FeldNachricht::ZuschnittBeginnen));
    let k = [0.05, 0.06, 0.95, 0.94];
    senden(&mut app, feld(FeldNachricht::ZuschnittGezogen(k)));
    let n = schritte(&app);
    senden(&mut app, feld(FeldNachricht::ZuschnittFolgende));
    assert_eq!(schritte(&app), n + 1);
    assert_eq!(zuschnitt(seite(&app)), Some(k));
    let lesen = |rel: &str| Seite::aus_bytes(&std::fs::read(ordner.join(rel)).unwrap()).unwrap();
    assert_eq!(
        zuschnitt(&lesen("V/SAM_9002.json")),
        Some([0.2, 0.2, 0.7, 0.7])
    );
    assert_eq!(zuschnitt(&lesen("V/SAM_9003.json")), Some(k));
    assert_eq!(zuschnitt(&lesen("V/SAM_9004.json")), Some(k));
    assert_eq!(zuschnitt(&lesen("VI/SAM_9100.json")), None);
    // nichts sonst geändert: der Text bleibt
    assert_eq!(
        lesen("V/SAM_9003.json").zeile(0).unwrap()["text"],
        json!("Anna Muster")
    );
    assert_eq!(meldung(&app), zuschnitt_meldung(2));
    assert_eq!(zuschnitt_meldung(1), "Zuschnitt auf 1 Seite übernommen");
    // der Bestand kennt die neuen Fassungen
    let t = app.projekt().unwrap();
    assert_eq!(zuschnitt(&t.bestand["V/SAM_9003.json"]), Some(k));

    // F-I4: eine Seite, die nicht ging, bekommt „Erneut versuchen“.
    std::fs::write(ordner.join("V/SAM_9003.json"), seite_json(None)).unwrap();
    std::fs::write(ordner.join("V/SAM_9004.json"), "{kaputt").unwrap();
    senden(&mut app, feld(FeldNachricht::ZuschnittBeginnen));
    senden(&mut app, feld(FeldNachricht::ZuschnittGezogen(k)));
    senden(&mut app, feld(FeldNachricht::ZuschnittFolgende));
    let m = app.meldung.clone().expect("Meldung");
    assert!(m.fehler && m.text.contains("SAM_9004"), "{m:?}");
    let Some((titel, nochmal)) = m.aktion else {
        panic!("ohne Aktion: {m:?}");
    };
    assert_eq!(titel, "Erneut versuchen");
    assert!(
        matches!(
            &nochmal,
            Message::Feld(FeldNachricht::ZuschnittErneut { seiten, kasten, .. })
                if seiten == &["V/SAM_9004.json".to_string()] && *kasten == k
        ),
        "{nochmal:?}"
    );
    std::fs::write(ordner.join("V/SAM_9004.json"), seite_json(None)).unwrap();
    // N2: Inzwischen ist ein anderes Projekt mit denselben Seitennamen vorn; die
    // Wiederholung gilt nur dem Tab, aus dem sie kam.
    let anderes = dir.path().join("Register2");
    for rel in ["V/SAM_9001.json", "V/SAM_9004.json"] {
        let p = anderes.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, seite_json(None)).unwrap();
    }
    std::fs::write(
        anderes.join("projekt.json"),
        r#"{"muster": "frei", "zusaetze": []}"#,
    )
    .unwrap();
    let erster = app.projekt().unwrap().id;
    senden(&mut app, Message::OeffnenGewaehlt(Some(anderes.clone())));
    assert_ne!(
        app.projekt().unwrap().id,
        erster,
        "das andere Projekt ist vorn"
    );
    senden(&mut app, nochmal.clone());
    assert_eq!(zuschnitt(&lesen("V/SAM_9004.json")), Some(k));
    let fremd = Seite::aus_bytes(&std::fs::read(anderes.join("V/SAM_9004.json")).unwrap()).unwrap();
    assert_eq!(
        zuschnitt(&fremd),
        None,
        "das andere Projekt bleibt unberührt"
    );
    // Ist der Tab zu, geschieht nichts (Meldung).
    let i = app
        .tabs
        .iter()
        .position(|t| matches!(t, lesepult_app::app::Tab::Projekt(p) if p.id == erster))
        .unwrap();
    senden(&mut app, Message::TabSchliessen(i));
    senden(&mut app, nochmal);
    assert_eq!(
        meldung(&app),
        lesepult_app::felder_werkzeug::ZUSCHNITT_TAB_ZU.t()
    );
    assert_eq!(
        zuschnitt(
            &Seite::aus_bytes(&std::fs::read(anderes.join("V/SAM_9004.json")).unwrap()).unwrap()
        ),
        None
    );
}

/// Rahmen ziehen (Taste R schaltet den Modus): ein Feld zu 80 % im Rahmen wird ersetzt, seine
/// Zeilen wandern mit (ohne Foto ohne neue Lage, mit Meldung); kein Text geht verloren, ein
/// Rückgängig-Schritt, und Rückgängig holt die Seite byte-gleich zurück.
#[test]
fn rahmen_ersetzen_rueckgaengig() {
    assert!(matches!(
        taste(Key::Character("r".into()), Modifiers::empty()),
        Some(Message::Feld(FeldNachricht::RahmenModus))
    ));
    let (_d, mut app) = app_mit_seite(&seite_mit_feldern());
    // Task 25o: R schaltet das Werkzeug und blendet die Felder selbst ein; noch einmal: aus.
    assert!(!app.projekt().unwrap().felder);
    senden(&mut app, feld(FeldNachricht::RahmenModus));
    assert!(offen(&app).rahmen_modus && app.projekt().unwrap().felder);
    senden(&mut app, feld(FeldNachricht::RahmenModus));
    assert!(!offen(&app).rahmen_modus && !app.projekt().unwrap().felder);
    senden(&mut app, feld(FeldNachricht::Umschalten));
    senden(&mut app, feld(FeldNachricht::RahmenModus));
    assert!(offen(&app).rahmen_modus);
    let vorher = seite(&app).zu_bytes();
    let texte_vorher = texte(&app);
    // Feld 1 [0.1, 0.28, 0.6, 0.38] zu 80 % im Rahmen [0.05, 0.25, 0.5, 0.45]; Feld 2 nicht
    let n = ereignisse(
        &app,
        &[
            (druck(), bei(0.05, 0.25)),
            (bewegt(bei(0.3, 0.35)), bei(0.3, 0.35)),
            (bewegt(bei(0.5, 0.45)), bei(0.5, 0.45)),
            (los(), bei(0.5, 0.45)),
        ],
    );
    assert_eq!(n.len(), 1, "{n:?}");
    let Message::Feld(FeldNachricht::Rahmen(k)) = n[0] else {
        panic!("Rahmen erwartet: {n:?}");
    };
    assert_eq!(k, [0.05, 0.25, 0.5, 0.45]);
    let schritte_vorher = schritte(&app);
    senden(&mut app, n[0].clone());
    assert_eq!(
        schritte(&app),
        schritte_vorher + 1,
        "ein Rückgängig-Schritt"
    );
    assert_eq!(
        app.projekt().unwrap().rueckgaengig_text(),
        Some(RAHMEN_SCHRITT.t())
    );
    let s = seite(&app);
    let ids: Vec<Option<String>> = felder(s).into_iter().map(|f| f.id).collect();
    assert!(!ids.contains(&Some("f-00000001".into())), "{ids:?}");
    assert!(ids.contains(&Some("f-00000002".into())), "{ids:?}");
    assert_eq!(
        texte(&app),
        texte_vorher,
        "kein Text verloren, Reihenfolge bleibt"
    );
    let neu = offen(&app).feld_auswahl.expect("neues Feld gewählt");
    assert_eq!(felder(s)[neu].kasten, k);
    assert!(
        meldung(&app).contains("Zeilen nicht erkannt"),
        "{}",
        meldung(&app)
    );
    // F-I4: „Erneut versuchen“ zieht denselben Rahmen noch einmal.
    assert!(
        matches!(
            &app.meldung.as_ref().unwrap().aktion,
            Some((t, Message::Feld(FeldNachricht::Rahmen(r)))) if t == "Erneut versuchen" && *r == k
        ),
        "{:?}",
        app.meldung
    );
    for i in 0..3 {
        assert_eq!(feld_der_zeile(s, i), neu);
    }
    senden(&mut app, Message::Rueckgaengig);
    assert_eq!(seite(&app).zu_bytes(), vorher, "byte-gleich wie vorher");
}

/// Mit Foto: die Zeilen im Rahmen kommen aus dem Foto und werden den gewanderten Zeilen
/// zugeordnet; „Felder und Zeilen aus dem Foto …“ erkennt mit Zuschnitt nur darin.
#[test]
fn rahmen_mit_foto_und_zuschnitt() {
    let (_d, mut app) = app_mit_foto();
    senden(&mut app, feld(FeldNachricht::Umschalten));
    senden(&mut app, feld(FeldNachricht::RahmenModus));
    // Rahmen über die ersten fünf Schriftzeilen (0,2 … 0,34)
    let k = [0.05, 0.18, 0.95, 0.355];
    senden(&mut app, feld(FeldNachricht::Rahmen(k)));
    let s = seite(&app);
    let neu = offen(&app).feld_auswahl.expect("neues Feld");
    let im_feld: Vec<usize> = (0..s.zeilen_anzahl())
        .filter(|&i| feld_der_zeile(s, i) == neu)
        .collect();
    let mit_lage = im_feld
        .iter()
        .filter(|&&i| s.zeile(i).unwrap().contains_key("y"))
        .count();
    assert_eq!(mit_lage, 5, "{:?}", app.meldung);
    assert_eq!(texte(&app).iter().filter(|t| !t.is_empty()).count(), 12);
    // Zuschnitt auf die untere Hälfte: die Erkennung findet nur die Zeilen darin
    senden(&mut app, feld(FeldNachricht::ZuschnittBeginnen));
    senden(
        &mut app,
        feld(FeldNachricht::ZuschnittGezogen([0.05, 0.37, 0.95, 0.6])),
    );
    senden(&mut app, feld(FeldNachricht::ZuschnittUebernehmen));
    senden(&mut app, vorschau(VorschauNachricht::Erkennen));
    let v = offen(&app).felder_vorschau.as_ref().expect("Vorschau");
    let ys: Vec<f64> = v
        .layout
        .bloecke
        .iter()
        .flat_map(|b| b.zeilen.iter().map(|z| z.y))
        .collect();
    assert_eq!(ys.len(), 5, "{ys:?}");
    assert!(ys.iter().all(|&y| y > 0.37 && y < 0.6), "{ys:?}");
}

/// Fix-Runde 1: Die Erkennung im Rahmen läuft im Hintergrund. Ist bei ihrem Ende ein anderer
/// Tab vorn, wird das Ergebnis nicht auf dessen Seite angewendet (und auch nicht still auf die
/// alte): Meldung, beide Seiten unverändert, kein Rückgängig-Schritt.
#[test]
fn rahmen_ergebnis_nach_tabwechsel_verworfen() {
    let (dir, mut app) = app_mit_seite(&seite_mit_feldern());
    senden(&mut app, feld(FeldNachricht::Umschalten));
    senden(&mut app, feld(FeldNachricht::RahmenModus));
    let tab_a = app.aktiv;
    let seite_a = seite(&app).zu_bytes();
    // Erkennung starten, ihr Ergebnis aber noch nicht abholen
    let laufend = app.update(feld(FeldNachricht::Rahmen([0.05, 0.25, 0.5, 0.45])));
    assert!(offen(&app).rahmen_erkennung.is_some());
    // zweites Projekt mit derselben Seitenform öffnen: dessen Tab ist jetzt vorn
    let zweit = dir.path().join("Zweitbuch");
    std::fs::create_dir_all(&zweit).unwrap();
    std::fs::write(
        zweit.join("projekt.json"),
        r#"{"muster": "frei", "zusaetze": []}"#,
    )
    .unwrap();
    std::fs::write(zweit.join("DSC09999.json"), seite_mit_feldern().to_string()).unwrap();
    senden(&mut app, Message::OeffnenGewaehlt(Some(zweit)));
    senden(&mut app, Message::SeiteOeffnen("DSC09999.json".into()));
    assert_ne!(app.aktiv, tab_a);
    let seite_b = seite(&app).zu_bytes();
    let schritte_b = schritte(&app);
    // jetzt kommt das Ergebnis
    ausfuehren(&mut app, laufend);
    assert_eq!(seite(&app).zu_bytes(), seite_b, "fremde Seite unverändert");
    assert_eq!(schritte(&app), schritte_b);
    assert_eq!(meldung(&app), RAHMEN_ANDERE_SEITE.t());
    senden(&mut app, Message::TabWaehlen(tab_a));
    assert_eq!(seite(&app).zu_bytes(), seite_a, "alte Seite unverändert");
    assert!(offen(&app).rahmen_erkennung.is_none());
}

// ---------- Task 25n: Zeile nachzeichnen, Löschen, Foto drehen ----------

/// „Zeile nachzeichnen“ (Umschalter): Ziehen entlang der Schrift im rechten Feld gibt beim
/// Loslassen **ein** Ereignis mit den Punkten; daraus wird eine leere Zeile mit
/// `grundlinie` im Feld unter dem Anfang, nach ihrer Höhe eingereiht – ein Rückgängig-Schritt.
#[test]
fn zeile_nachzeichnen_legt_zeile_an() {
    let (_d, mut app) = app_mit_seite(&seite_mit_feldern());
    senden(&mut app, feld(FeldNachricht::Umschalten));
    {
        let mut ui = gemeinsam::ui(&app);
        for t in [NACHZEICHNEN_TEXT.t(), LOESCHEN_TEXT.t(), DREHEN_TEXT.t()] {
            assert!(ui.find(t).is_ok(), "{t}");
        }
    }
    senden(&mut app, feld(FeldNachricht::NachzeichnenModus));
    assert!(offen(&app).nachzeichnen);
    // Rahmen ziehen und Nachzeichnen schließen einander aus
    senden(&mut app, feld(FeldNachricht::RahmenModus));
    assert!(offen(&app).rahmen_modus && !offen(&app).nachzeichnen);
    senden(&mut app, feld(FeldNachricht::NachzeichnenModus));
    assert!(!offen(&app).rahmen_modus && offen(&app).nachzeichnen);
    let mut folge = vec![(druck(), bei(0.63, 0.404))];
    for i in 1..=10 {
        let x = 0.63 + 0.03 * f64::from(i);
        folge.push((bewegt(bei(x, 0.405)), bei(x, 0.405)));
    }
    folge.push((los(), bei(0.93, 0.406)));
    let n = ereignisse(&app, &folge);
    assert_eq!(n.len(), 1, "{n:?}");
    assert!(
        matches!(&n[0], Message::Feld(FeldNachricht::Nachgezeichnet(p)) if p.len() >= 10),
        "{n:?}"
    );
    let vorher = texte(&app);
    let schritte_vorher = schritte(&app);
    senden(&mut app, n[0].clone());
    assert_eq!(
        schritte(&app),
        schritte_vorher + 1,
        "ein Rückgängig-Schritt"
    );
    assert_eq!(
        app.projekt().unwrap().rueckgaengig_text(),
        Some(NACHZEICHNEN_SCHRITT.t())
    );
    let s = seite(&app);
    let z = s.zeile(4).unwrap();
    assert_eq!(z["text"], json!(""));
    assert_eq!(z["feld"], json!("f-00000002"));
    assert!(z["grundlinie"].as_array().is_some_and(|g| g.len() >= 2));
    assert!(z["id"].as_str().is_some_and(|i| i.starts_with("z-")));
    let mut soll = vorher.clone();
    soll.insert(4, String::new());
    assert_eq!(texte(&app), soll);
    assert_eq!(offen(&app).auswahl, Some(4));
    senden(&mut app, Message::Rueckgaengig);
    assert_eq!(texte(&app), vorher);
    // ein Klick (kein Zug) legt nichts an
    let n = ereignisse(&app, &[(druck(), bei(0.7, 0.5)), (los(), bei(0.7, 0.5))]);
    assert!(
        !n.iter()
            .any(|m| matches!(m, Message::Feld(FeldNachricht::Nachgezeichnet(_)))),
        "{n:?}"
    );
}

/// „Löschen“ bzw. Entf im Werkzeug „Felder“: ein gewähltes Feld mit Text erst nach der Frage,
/// seine Zeilen kommen ins Feld davor; ohne gewähltes Feld die gewählte Zeile: mit Text bleibt
/// sie (ohne Lage), leer fällt sie weg. Je ein Rückgängig-Schritt, kein Text geht verloren.
#[test]
fn feld_loeschen_text_ins_feld_davor() {
    assert!(matches!(
        taste(Key::Named(keyboard::key::Named::Delete), Modifiers::empty()),
        Some(Message::Entf)
    ));
    let (_d, mut app) = app_mit_seite(&seite_mit_feldern());
    senden(&mut app, feld(FeldNachricht::Umschalten));
    senden(&mut app, feld(FeldNachricht::Waehlen(Some(1))));
    let vorher = seite(&app).zu_bytes();
    senden(&mut app, Message::Entf);
    assert!(
        matches!(
            app.dialog,
            Some(Dialog::FeldLoeschen {
                feld: 1,
                ziel: 0,
                ..
            })
        ),
        "{:?}",
        app.dialog
    );
    assert_eq!(seite(&app).zu_bytes(), vorher);
    let n = schritte(&app);
    senden(&mut app, feld(FeldNachricht::LoeschenBestaetigt));
    assert_eq!(schritte(&app), n + 1);
    let s = seite(&app);
    assert_eq!(felder(s).len(), 2);
    assert_eq!(texte(&app).len(), 5);
    assert_eq!(s.zeile(3).unwrap()["feld"], json!("f-00000001"));
    senden(&mut app, Message::Rueckgaengig);
    assert_eq!(seite(&app).zu_bytes(), vorher);
}

/// Ohne gewähltes Feld: „Löschen“ nimmt der gewählten Zeile mit Text nur die Lage (sie bleibt
/// „ohne Lage“); eine leere Zeile fällt weg; nichts gewählt → Meldung.
#[test]
fn zeile_loeschen_mit_text_bleibt_ohne_lage() {
    let mut v = seite_mit_feldern();
    v["zeilen"].as_array_mut().unwrap().push(json!(
        {"id": "z-00000006", "n": 6, "y": 0.65, "x0": 0.12, "x1": 0.5, "feld": "f-00000003", "text": ""}));
    let (_d, mut app) = app_mit_seite(&v);
    senden(&mut app, feld(FeldNachricht::Umschalten));
    senden(&mut app, feld(FeldNachricht::Waehlen(None)));
    offen_mut(&mut app).zeile_waehlen(None);
    let vorher = seite(&app).zu_bytes();
    senden(&mut app, feld(FeldNachricht::Entfernen));
    assert_eq!(meldung(&app), NICHTS_GEWAEHLT.t());
    assert_eq!(seite(&app).zu_bytes(), vorher);
    offen_mut(&mut app).zeile_waehlen(Some(0));
    let n = schritte(&app);
    senden(&mut app, Message::Entf);
    assert_eq!(schritte(&app), n + 1);
    let z = seite(&app).zeile(0).unwrap().clone();
    assert_eq!(z["text"], json!("Der Pflegschaftsrath"));
    assert!(!z.contains_key("y") && !z.contains_key("x0") && !z.contains_key("x1"));
    assert_eq!(z["feld"], json!("f-00000001"));
    assert!(app.dialog.is_none(), "keine Frage: kein Text geht verloren");
    // die leere Zeile fällt weg
    offen_mut(&mut app).zeile_waehlen(Some(5));
    senden(&mut app, Message::Entf);
    assert_eq!(seite(&app).zeilen_anzahl(), 5);
    senden(&mut app, Message::Rueckgaengig);
    senden(&mut app, Message::Rueckgaengig);
    assert_eq!(seite(&app).zu_bytes(), vorher);
    // außerhalb des Werkzeugs bleibt Entf „Zeile löschen“ (mit Rückfrage bei Text)
    senden(&mut app, feld(FeldNachricht::Umschalten));
    offen_mut(&mut app).zeile_waehlen(Some(0));
    senden(&mut app, Message::Entf);
    assert!(matches!(app.dialog, Some(Dialog::ZeileLoeschen { .. })));
}

/// Task 25n Fix-Runde 1: dasselbe gezeichnete Foto auch als Original (Feld `foto` der Seite,
/// Fotoordner des Tabs) – die Kopie wird zur Drehung aus dem Original neu gebaut.
fn mit_original(app: &mut App, dir: &std::path::Path) {
    let fotos = dir.join("fotos");
    foto_zeichnen(&fotos.join("DSC09999.jpg"));
    app.projekt_mut().unwrap().projekt.fotos = Some(fotos);
}

/// Anteil dunkler Pixel (Tinte) in einem waagerechten Streifen der Arbeitskopie (+ 1e-4,
/// damit ein leerer Streifen kein Nenner 0 ist).
fn tinte_im_streifen(pfad: &std::path::Path, y0: f64, y1: f64) -> f64 {
    let b = image::open(pfad).unwrap().to_luma8();
    let (w, h) = b.dimensions();
    let (a, e) = ((y0 * f64::from(h)) as u32, (y1 * f64::from(h)) as u32);
    let mut n = 0u64;
    for y in a..e {
        for x in 0..w {
            n += u64::from(b.get_pixel(x, y).0[0] < 128);
        }
    }
    n as f64 / f64::from((e - a) * w) + 1e-4
}

/// „Foto drehen“ 180°: `drehung` und alle Lagen drehen mit (ein Rückgängig-Schritt), die
/// Arbeitskopie wird im Hintergrund gedreht (die Schrift steht dann unten) und neu geladen;
/// Rückgängig dreht Seite und Kopie zurück – die Seite byte-gleich.
#[test]
fn foto_drehen_dreht_lagen() {
    let (d, mut app) = app_mit_foto();
    mit_original(&mut app, d.path());
    assert!(offen(&app).bild.is_some(), "{:?}", app.meldung);
    senden(&mut app, feld(FeldNachricht::Umschalten));
    senden(&mut app, feld(FeldNachricht::Neu([0.1, 0.18, 0.9, 0.4])));
    let vorher = seite(&app).zu_bytes();
    let projekt = app.projekt().unwrap().projekt.clone();
    let kopie = projekt.bilder().join("DSC09999.jpg");
    assert!(tinte_im_streifen(&kopie, 0.2, 0.4) > 4.0 * tinte_im_streifen(&kopie, 0.6, 0.8));
    senden(&mut app, feld(FeldNachricht::DrehenZeigen));
    {
        let mut ui = gemeinsam::ui(&app);
        for t in ["↻ 90°", "180°", "↺ 90°", FOLGENDE_TEXT.t(), "Fertig"] {
            assert!(ui.find(t).is_ok(), "{t}");
        }
    }
    let n = schritte(&app);
    senden(&mut app, feld(FeldNachricht::Drehen(180)));
    assert_eq!(schritte(&app), n + 1, "ein Rückgängig-Schritt");
    assert_eq!(
        app.projekt().unwrap().rueckgaengig_text(),
        Some(DREHEN_SCHRITT.t())
    );
    let s = seite(&app);
    assert_eq!(s.doc()["drehung"], json!(180));
    let kaesten: Vec<[f64; 4]> = felder(s).iter().map(|f| f.kasten).collect();
    assert!(
        kaesten.contains(&[0.1, 0.6, 0.9, 0.82]),
        "das Feld [0,1; 0,18; 0,9; 0,4] steht gedreht unten: {kaesten:?}"
    );
    // die Kopie ist gedreht (Schrift unten) und neu geladen
    assert!(
        tinte_im_streifen(&kopie, 0.6, 0.8) > 4.0 * tinte_im_streifen(&kopie, 0.2, 0.4),
        "Kopie nicht gedreht"
    );
    assert!(offen(&app).bild.is_some());
    let gemerkt: Value =
        serde_json::from_slice(&std::fs::read(projekt.bilder().join("drehung.json")).unwrap())
            .unwrap();
    assert_eq!(gemerkt["DSC09999.jpg"]["drehung"], json!(180));
    // Rückgängig: Seite byte-gleich, Kopie zurückgedreht
    senden(&mut app, Message::Rueckgaengig);
    assert_eq!(seite(&app).zu_bytes(), vorher);
    assert!(
        tinte_im_streifen(&kopie, 0.2, 0.4) > 4.0 * tinte_im_streifen(&kopie, 0.6, 0.8),
        "Kopie nicht zurückgedreht"
    );
    // zweimal 180° → byte-gleich
    senden(&mut app, feld(FeldNachricht::Drehen(180)));
    senden(&mut app, feld(FeldNachricht::Drehen(180)));
    assert_eq!(seite(&app).zu_bytes(), vorher);
    // die Erkennung sieht das gedrehte Foto: Zeilen jetzt unten
    senden(&mut app, feld(FeldNachricht::Drehen(180)));
    senden(&mut app, vorschau(VorschauNachricht::Erkennen));
    let v = offen(&app).felder_vorschau.as_ref().expect("Vorschau");
    let ys: Vec<f64> = v
        .layout
        .bloecke
        .iter()
        .flat_map(|b| b.zeilen.iter().map(|z| z.y))
        .collect();
    assert_eq!(ys.len(), 10, "{ys:?}");
    assert!(ys.iter().all(|&y| y > 0.45), "{ys:?}");
}

/// „Für folgende Seiten übernehmen“ der Drehung: jede folgende Seite desselben Ordners
/// bekommt dieselbe `drehung` (ihre Lagen drehen um den Unterschied mit); eine schon so
/// gedrehte und Seiten anderer Ordner bleiben unberührt; Meldung „Drehung auf n Seiten
/// übernommen“.
#[test]
fn drehung_folgende_seiten() {
    let (dir, mut app) = leere_app();
    let ordner = dir.path().join("Register");
    let seite_json = |d: Option<u16>| {
        let mut v = json!({"bild": "x.jpg", "zeilen": [{"n": 1, "y": 0.2, "x0": 0.1, "x1": 0.6, "text": "Anna Muster"}]});
        if let Some(d) = d {
            v["drehung"] = json!(d);
        }
        v.to_string()
    };
    for (rel, d) in [
        ("VI/SAM_6280.json", None),
        ("VI/SAM_6281.json", None),
        ("VI/SAM_6282.json", Some(180)),
        ("VI/SAM_6283.json", Some(90)),
        ("VII/SAM_6450.json", None),
    ] {
        let p = ordner.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, seite_json(d)).unwrap();
    }
    std::fs::write(
        ordner.join("projekt.json"),
        r#"{"muster": "frei", "zusaetze": []}"#,
    )
    .unwrap();
    senden(&mut app, Message::OeffnenGewaehlt(Some(ordner.clone())));
    senden(&mut app, Message::SeiteOeffnen("VI/SAM_6280.json".into()));
    assert_eq!(offen(&app).rel, "VI/SAM_6280.json", "{:?}", app.meldung);
    senden(&mut app, feld(FeldNachricht::Umschalten));
    senden(&mut app, feld(FeldNachricht::DrehenZeigen));
    senden(&mut app, feld(FeldNachricht::Drehen(180)));
    let unveraendert = std::fs::read(ordner.join("VI/SAM_6282.json")).unwrap();
    senden(&mut app, feld(FeldNachricht::DrehenFolgende));
    let lesen = |rel: &str| Seite::aus_bytes(&std::fs::read(ordner.join(rel)).unwrap()).unwrap();
    let s1 = lesen("VI/SAM_6281.json");
    assert_eq!(s1.doc()["drehung"], json!(180));
    assert_eq!(s1.zeile(0).unwrap()["y"], json!(0.8));
    assert_eq!(s1.zeile(0).unwrap()["x0"], json!(0.4));
    assert_eq!(s1.zeile(0).unwrap()["text"], json!("Anna Muster"));
    assert_eq!(
        std::fs::read(ordner.join("VI/SAM_6282.json")).unwrap(),
        unveraendert,
        "schon 180°: unberührt"
    );
    // von 90° auf 180°: um 90° weitergedreht
    assert_eq!(lesen("VI/SAM_6283.json").doc()["drehung"], json!(180));
    assert!(!lesen("VII/SAM_6450.json").doc().contains_key("drehung"));
    assert_eq!(meldung(&app), drehung_meldung(2));
    assert_eq!(drehung_meldung(1), "Drehung auf 1 Seite übernommen");
    let t = app.projekt().unwrap();
    assert_eq!(t.bestand["VI/SAM_6281.json"].doc()["drehung"], json!(180));
    // eine Seite, die nicht ging: „Erneut versuchen“ nur für sie
    std::fs::write(ordner.join("VI/SAM_6281.json"), "{kaputt").unwrap();
    senden(&mut app, feld(FeldNachricht::DrehenFolgende));
    let m = app.meldung.clone().expect("Meldung");
    assert!(m.fehler && m.text.contains("SAM_6281"), "{m:?}");
    assert!(
        matches!(
            &m.aktion,
            Some((t, Message::Feld(FeldNachricht::DrehenErneut { seiten, drehung: 180, .. })))
                if t == "Erneut versuchen" && seiten == &["VI/SAM_6281.json".to_string()]
        ),
        "{m:?}"
    );
}

/// Fix-Runde 1, C1: Kopien, die schon vor dem Drehen da waren (ohne Eintrag in
/// `drehung.json`, wie nach dem Update oder auf dem anderen Rechner), werden beim Öffnen der
/// folgenden Seite aus dem Original zur neuen Drehung gebaut – Foto und Lagen passen.
#[test]
fn drehung_folgende_seiten_baut_vorhandene_kopien_neu() {
    let (dir, mut app) = leere_app();
    let ordner = dir.path().join("Register");
    let fotos = dir.path().join("fotos");
    for n in ["6280", "6281"] {
        let p = ordner.join(format!("VI/SAM_{n}.json"));
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(
            &p,
            json!({"bild": format!("SAM_{n}.JPG"), "foto": format!("VI/SAM_{n}.jpg"),
                "arbeitskopie": format!("_bilder/VI/SAM_{n}.jpg"),
                "zeilen": [{"n": 1, "y": 0.2, "x0": 0.1, "x1": 0.9, "text": "Anna Muster"}]})
            .to_string(),
        )
        .unwrap();
        foto_zeichnen(&fotos.join(format!("VI/SAM_{n}.jpg")));
    }
    std::fs::write(
        ordner.join("projekt.json"),
        r#"{"muster": "frei", "zusaetze": []}"#,
    )
    .unwrap();
    senden(&mut app, Message::OeffnenGewaehlt(Some(ordner.clone())));
    let bilder = app.projekt().unwrap().projekt.bilder();
    // die Kopien liegen schon da (vor Task 25n angelegt: ohne Eintrag)
    for n in ["6280", "6281"] {
        foto_zeichnen(&bilder.join(format!("VI/SAM_{n}.jpg")));
    }
    app.projekt_mut().unwrap().projekt.fotos = Some(fotos);
    senden(&mut app, Message::SeiteOeffnen("VI/SAM_6280.json".into()));
    assert!(offen(&app).bild.is_some(), "{:?}", app.meldung);
    senden(&mut app, feld(FeldNachricht::Umschalten));
    senden(&mut app, feld(FeldNachricht::Drehen(180)));
    senden(&mut app, feld(FeldNachricht::DrehenFolgende));
    assert_eq!(meldung(&app), drehung_meldung(1));
    let kopie = bilder.join("VI/SAM_6281.jpg");
    // die folgende Seite öffnen: ihre Kopie wird zur Drehung 180 neu gebaut
    senden(&mut app, Message::SeiteOeffnen("VI/SAM_6281.json".into()));
    assert_eq!(offen(&app).rel, "VI/SAM_6281.json");
    assert_eq!(seite(&app).doc()["drehung"], json!(180));
    assert!(offen(&app).bild.is_some(), "{:?}", app.meldung);
    assert!(
        tinte_im_streifen(&kopie, 0.6, 0.8) > 4.0 * tinte_im_streifen(&kopie, 0.2, 0.4),
        "die Kopie der folgenden Seite ist gedreht"
    );
    let gemerkt: Value =
        serde_json::from_slice(&std::fs::read(bilder.join("drehung.json")).unwrap()).unwrap();
    assert_eq!(gemerkt["VI/SAM_6281.jpg"]["drehung"], json!(180));
}

/// Fix-Runde 1, I1: Ein Ergebnis im Hintergrund, das für eine andere Drehung gerechnet wurde
/// (hier eine Seitenfläche von vor dem Drehen), gilt nicht.
#[test]
fn ergebnis_vor_dem_drehen_verworfen() {
    let (d, mut app) = app_mit_foto();
    mit_original(&mut app, d.path());
    senden(&mut app, feld(FeldNachricht::Umschalten));
    senden(&mut app, feld(FeldNachricht::Drehen(180)));
    let tab = app.projekt().unwrap().id;
    let alt = [0.11, 0.12, 0.13, 0.14];
    senden(
        &mut app,
        Message::FlaecheBerechnet {
            tab,
            rel: "DSC09999.json".into(),
            drehung: 0,
            ergebnis: Ok(alt),
        },
    );
    assert_ne!(offen(&app).flaeche, Some(alt), "Fläche von vor dem Drehen");
    senden(
        &mut app,
        Message::FlaecheBerechnet {
            tab,
            rel: "DSC09999.json".into(),
            drehung: 180,
            ergebnis: Ok(alt),
        },
    );
    assert_eq!(offen(&app).flaeche, Some(alt));
}

// ---------- Task 25n, Fix-Runde 2 ----------

/// Seite mit `drehung` 90, deren Kopie da ist, aber ohne Eintrag und ohne Original (R102).
fn app_ungeprueft() -> (tempfile::TempDir, App) {
    let (dir, mut app) = leere_app();
    let ordner = dir.path().join("Leumundsbuch");
    std::fs::create_dir_all(&ordner).unwrap();
    std::fs::write(
        ordner.join("projekt.json"),
        r#"{"muster": "frei", "zusaetze": []}"#,
    )
    .unwrap();
    let mut v = seite_mit_feldern();
    v["drehung"] = json!(90);
    v["foto"] = json!("DSC09999.jpg");
    v["arbeitskopie"] = json!("_bilder/DSC09999.jpg");
    std::fs::write(ordner.join("DSC09999.json"), v.to_string()).unwrap();
    senden(&mut app, Message::OeffnenGewaehlt(Some(ordner)));
    let bilder = app.projekt().unwrap().projekt.bilder();
    foto_zeichnen(&bilder.join("DSC09999.jpg"));
    senden(&mut app, Message::SeiteOeffnen("DSC09999.json".into()));
    (dir, app)
}

/// Ruling R102: Das ungeprüfte Foto wird gezeigt, mit Warnung und „Erneut versuchen“; nichts
/// wird gemerkt, und alles, was Lagen aus dem Foto schreibt, ist gesperrt. Text bleibt
/// bearbeitbar. „Erneut versuchen“ mit erreichbarem Original prüft und gibt frei.
#[test]
fn ungeprueftes_foto_sperrt_lagen() {
    let (dir, mut app) = app_ungeprueft();
    assert!(offen(&app).bild.is_some(), "{:?}", app.meldung);
    assert!(offen(&app).foto_ungeprueft.is_some());
    let merk = app.projekt().unwrap().projekt.bilder().join("drehung.json");
    assert!(!merk.exists());
    senden(&mut app, feld(FeldNachricht::Umschalten));
    {
        let mut ui = gemeinsam::ui(&app);
        assert!(ui.find(UNGEPRUEFT_WARNUNG.t()).is_ok());
        assert!(ui.find("Erneut versuchen").is_ok());
    }
    let vorher = seite(&app).zu_bytes();
    for m in [
        feld(FeldNachricht::RahmenModus),
        feld(FeldNachricht::Rahmen([0.1, 0.1, 0.6, 0.6])),
        feld(FeldNachricht::NachzeichnenModus),
        feld(FeldNachricht::Nachgezeichnet(vec![[0.1, 0.5], [0.6, 0.5]])),
        feld(FeldNachricht::Neu([0.1, 0.7, 0.6, 0.8])),
        feld(FeldNachricht::Geaendert {
            feld: 0,
            kasten: [0.1, 0.1, 0.2, 0.2],
        }),
        feld(FeldNachricht::ZuschnittBeginnen),
        feld(FeldNachricht::ZuschnittUebernehmen),
        feld(FeldNachricht::Drehen(180)),
        feld(FeldNachricht::DrehenFolgende),
        vorschau(VorschauNachricht::Erkennen),
        Message::LageNeu([0.1, 0.8, 0.5, 0.85]),
        Message::LageGeaendert {
            zeile: 0,
            kasten: [0.2, 0.5, 0.6, 0.55],
        },
        Message::LageTeilen { zeile: 0, x: 0.3 },
        Message::FotoSpalte(0.4),
        Message::FotoRahmen([0.1, 0.1, 0.3, 0.3]),
        Message::FotoUmriss(vec![[0.1, 0.1], [0.3, 0.1], [0.3, 0.3], [0.1, 0.3]]),
    ] {
        app.meldung = None;
        let name = format!("{m:?}");
        senden(&mut app, m);
        assert_eq!(meldung(&app), FOTO_UNGEPRUEFT.t(), "{name}");
        assert_eq!(seite(&app).zu_bytes(), vorher, "{name}");
        let o = offen(&app);
        assert!(
            !o.rahmen_modus && !o.nachzeichnen && o.zuschnitt_entwurf.is_none(),
            "{name}"
        );
    }
    // Ohne Foto Entscheidbares bleibt: die Lesereihenfolge
    senden(&mut app, feld(FeldNachricht::Spaeter(0)));
    assert_ne!(seite(&app).zu_bytes(), vorher);
    senden(&mut app, Message::Rueckgaengig);
    // Original wieder erreichbar
    mit_original(&mut app, dir.path());
    let tab = app.projekt().unwrap().id;
    senden(&mut app, Message::FotoErneutLaden(tab));
    assert_eq!(offen(&app).foto_ungeprueft, None);
    assert!(merk.exists());
    assert!(
        gemeinsam::ui(&app).find(UNGEPRUEFT_WARNUNG.t()).is_err(),
        "Warnung weg"
    );
    senden(&mut app, feld(FeldNachricht::RahmenModus));
    assert!(offen(&app).rahmen_modus);
}

/// I1a: Eine Erkennung im Rahmen, die beim Drehen noch läuft, gilt der alten Drehung: ihr
/// Ergebnis ändert die gedrehte Seite nicht.
#[test]
fn rahmen_erkennung_vor_dem_drehen_verworfen() {
    let (d, mut app) = app_mit_foto();
    mit_original(&mut app, d.path());
    senden(&mut app, feld(FeldNachricht::Umschalten));
    let laufend = app.update(feld(FeldNachricht::Rahmen([0.05, 0.18, 0.95, 0.35])));
    assert!(offen(&app).rahmen_erkennung.is_some());
    senden(&mut app, feld(FeldNachricht::Drehen(180)));
    let gedreht = seite(&app).zu_bytes();
    ausfuehren(&mut app, laufend);
    assert_eq!(seite(&app).zu_bytes(), gedreht);
}

/// I1b: Rückgängig und Wiederholen einer Drehung verwerfen die Vorschau und die laufende
/// Erkennung der anderen Drehung.
#[test]
fn rueckgaengig_der_drehung_verwirft_erkennung() {
    let (d, mut app) = app_mit_foto();
    mit_original(&mut app, d.path());
    senden(&mut app, feld(FeldNachricht::Umschalten));
    senden(&mut app, feld(FeldNachricht::Drehen(180)));
    senden(&mut app, vorschau(VorschauNachricht::Erkennen));
    assert!(offen(&app).felder_vorschau.is_some());
    senden(&mut app, Message::Rueckgaengig);
    assert!(offen(&app).felder_vorschau.is_none(), "Vorschau");
    let laufend = app.update(vorschau(VorschauNachricht::Erkennen));
    senden(&mut app, Message::Wiederholen);
    ausfuehren(&mut app, laufend);
    assert!(offen(&app).felder_vorschau.is_none(), "laufende Erkennung");
    // eine Änderung ohne Drehung lässt die Vorschau in Ruhe
    senden(&mut app, feld(FeldNachricht::Neu([0.1, 0.6, 0.5, 0.7])));
    senden(&mut app, vorschau(VorschauNachricht::Erkennen));
    senden(&mut app, Message::Rueckgaengig);
    assert!(offen(&app).felder_vorschau.is_some());
}

/// C1b: „Neue Fassung laden“ bringt eine Seite, die auf dem anderen Rechner gedreht wurde:
/// Foto und Seitenfläche werden zur neuen Drehung geladen, eine Vorschau verfällt.
#[test]
fn neue_fassung_mit_anderer_drehung_laedt_foto_neu() {
    let (d, mut app) = app_mit_foto();
    mit_original(&mut app, d.path());
    senden(&mut app, vorschau(VorschauNachricht::Erkennen));
    let alte_flaeche = [0.11, 0.12, 0.13, 0.14];
    offen_mut(&mut app).flaeche = Some(alte_flaeche);
    let kopie = app.projekt().unwrap().projekt.bilder().join("DSC09999.jpg");
    let mut neu = seite(&app).clone();
    lesepult_kern::felder::foto_drehen(&mut neu, 180);
    let (tab, revision) = (app.projekt().unwrap().id, offen(&app).revision);
    senden(
        &mut app,
        Message::KonfliktGeladen {
            tab,
            rel: "DSC09999.json".into(),
            revision,
            ergebnis: Ok((d.path().join("meine.json"), neu, "0123456789abcdef".into())),
        },
    );
    assert!(
        tinte_im_streifen(&kopie, 0.6, 0.8) > 4.0 * tinte_im_streifen(&kopie, 0.2, 0.4),
        "Kopie zur neuen Drehung gebaut"
    );
    assert!(offen(&app).bild.is_some());
    assert_ne!(offen(&app).flaeche, Some(alte_flaeche));
    assert!(offen(&app).felder_vorschau.is_none());
}
