//! Task 21: Seite öffnen und Foto (Zoom, Einpassen, Zeilenmarkierung, Marken,
//! Spaltenanfänge, ⇧+Ziehen für den Kasten, Klick wählt die Zeile).
//!
//! Zahlen wie in `pruefen.html` (`einpassen`, `zoom`, `zeileBei`, `stoppSetzen`,
//! `markiere`). Testdaten erfunden, Fotos im Test gezeichnet, alles unter `tempfile`.

mod gemeinsam;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use gemeinsam::{app_mit_dickert, leere_app, nachrichten, senden, testfoto, ui};
use iced::mouse;
use iced::widget::canvas::Program;
use iced::{Point, Rectangle, Size, Task, Vector, keyboard};
use lesepult_app::app::{App, Message, Workspace};
use lesepult_app::foto::{Abbildung, Foto, FotoAnsicht, Markierung, marken, zeilen_markierung};
use lesepult_app::pruefen::{OffeneSeite, stopp_setzen, zeile_bei};
use lesepult_app::zusaetze::kontext::KontextMut;
use lesepult_app::zusaetze::{Zusatz, ZusatzNachricht};
use lesepult_kern::seite::Seite;
use lesepult_kern::zusatz::ZusatzId;
use serde_json::Value;

const SAM_9001: &str = "VI/SAM_9001.json";

fn nah(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-3
}

fn seite(json: &str) -> Seite {
    Seite::aus_bytes(json.as_bytes()).unwrap()
}

/// Öffnet eine Seite der Dickert-Kopie und führt alles aus, was daraus folgt.
fn oeffnen(app: &mut App, rel: &str) {
    senden(app, Message::SeiteOeffnen(rel.into()));
    let offen = app.projekt().unwrap().offen.as_ref().expect("Seite offen");
    assert_eq!(offen.rel, rel);
}

fn offen(app: &App) -> &OffeneSeite {
    app.projekt().unwrap().offen.as_ref().unwrap()
}

fn offen_mut(app: &mut App) -> &mut OffeneSeite {
    app.projekt_mut().unwrap().offen.as_mut().unwrap()
}

fn unsicher(app: &App, zeile: usize, k: usize) -> serde_json::Map<String, Value> {
    offen(app).seite.zeile(zeile).unwrap()["unsicher"][k]
        .as_object()
        .unwrap()
        .clone()
}

fn meldung(app: &App) -> String {
    app.meldung
        .as_ref()
        .map(|m| m.text.clone())
        .unwrap_or_default()
}

// ---------- Ansicht: Einpassen, Zoom, Abbildung ----------

#[test]
fn einpassen_wie_web_app() {
    // Breite 96 %, Rand 2 %, oben die erste Zeile − 0,04 (`einpassen`, pruefen.html:814).
    let bild = Size::new(1800.0, 1200.0);
    let feld = Size::new(900.0, 700.0);
    let a = FotoAnsicht::einpassen(bild, feld, Some(0.13));
    assert!(nah(a.s, 0.48), "{a:?}");
    assert!(nah(a.tx, 18.0), "{a:?}");
    assert!(nah(a.ty, -(0.13 - 0.04) * 1200.0 * 0.48), "{a:?}");
    // Erste Zeile ganz oben: nicht über den Rand hinaus.
    assert_eq!(FotoAnsicht::einpassen(bild, feld, Some(0.02)).ty, 0.0);
    assert_eq!(FotoAnsicht::einpassen(bild, feld, None).ty, 0.0);
    // Kein Bild (Breite 0): nichts Unendliches.
    let leer = FotoAnsicht::einpassen(Size::new(0.0, 0.0), feld, Some(0.5));
    assert!(leer.s > 0.0 && leer.s.is_finite());
}

#[test]
fn zoom_um_punkt_bleibt_stehen() {
    // `zoom(f, cx, cy)` (pruefen.html:822): der Bildpunkt unter dem Mauszeiger bleibt.
    let mut a = FotoAnsicht {
        s: 0.48,
        tx: 18.0,
        ty: -40.0,
    };
    let um = Point::new(300.0, 200.0);
    let vorher = a.feld_zu_bild(um);
    a.zoomen(1.5, um);
    assert!(nah(a.s, 0.72));
    let nachher = a.feld_zu_bild(um);
    assert!(nah(vorher.x, nachher.x) && nah(vorher.y, nachher.y));
    // Mausrad: Faktor exp(−Δy · 0,0015) (pruefen.html:851).
    assert!(nah(FotoAnsicht::rad_faktor(100.0), (-0.15f32).exp()));
    assert!(FotoAnsicht::rad_faktor(-100.0) > 1.0);
    assert_eq!(FotoAnsicht::rad_faktor(0.0), 1.0);
}

#[test]
fn zoom_grenzen() {
    let mut a = FotoAnsicht {
        s: 1.0,
        tx: 0.0,
        ty: 0.0,
    };
    let um = Point::new(100.0, 50.0);
    let vorher = a.feld_zu_bild(um);
    a.zoomen(1000.0, um);
    assert_eq!(a.s, 8.0, "höchstens 8");
    let p = a.feld_zu_bild(um);
    assert!(
        nah(p.x, vorher.x) && nah(p.y, vorher.y),
        "auch an der Grenze"
    );
    a.zoomen(1e-6, um);
    assert!(nah(a.s, 0.08), "mindestens 0,08");
    a.zoomen(f32::NAN, um);
    assert!(nah(a.s, 0.08), "unsinniger Faktor ändert nichts");
}

#[test]
fn rundlauf_bild_feld_beide_richtungen() {
    let a = FotoAnsicht {
        s: 0.37,
        tx: 12.5,
        ty: -301.0,
    };
    for p in [Point::new(0.0, 0.0), Point::new(1799.0, 1201.5)] {
        let q = a.feld_zu_bild(a.bild_zu_feld(p));
        assert!(nah(p.x, q.x) && nah(p.y, q.y), "Bild → Feld → Bild");
        let r = a.bild_zu_feld(a.feld_zu_bild(p));
        assert!(nah(p.x, r.x) && nah(p.y, r.y), "Feld → Bild → Feld");
    }
    // Die Abbildung für die Foto-Ebene der Zusätze entsteht aus der Ansicht und den Größen.
    let ab: Abbildung = a.abbildung(Size::new(800.0, 600.0), Size::new(1800.0, 1200.0));
    assert_eq!((ab.s, ab.tx, ab.ty), (a.s, a.tx, a.ty));
    assert_eq!((ab.breite, ab.hoehe), (800.0, 600.0));
    let (fx, fy) = ab.bruch_zu_feld(0.5, 0.25);
    assert!(nah(fx, 900.0 * 0.37 + 12.5) && nah(fy, 300.0 * 0.37 - 301.0));
    let (bx, by) = ab.feld_zu_bruch(fx, fy);
    assert!((bx - 0.5).abs() < 1e-5 && (by - 0.25).abs() < 1e-5);
    let (x, y) = ab.bild_zu_feld(400.0, 800.0);
    let (x2, y2) = ab.feld_zu_bild(x, y);
    assert!(nah(x2, 400.0) && nah(y2, 800.0));
    // Wächter: Maßstab 0 teilt nie durch 0.
    let kaputt = Abbildung { s: 0.0, ..ab };
    let (x, y) = kaputt.feld_zu_bild(10.0, 10.0);
    assert!(x.is_finite() && y.is_finite());
    let kaputt = FotoAnsicht { s: 0.0, ..a };
    assert!(kaputt.feld_zu_bild(Point::new(5.0, 5.0)).x.is_finite());
}

// ---------- Zeilen, Markierung, Marken ----------

#[test]
fn zeile_bei_naechste() {
    // Nächste Zeile innerhalb 0,6 × Abstand (`zeileBei`, pruefen.html:834).
    let s = seite(
        r#"{"zeilen": [{"n": 1, "y": 0.1}, {"n": 2, "y": 0.14}, {"n": 3}, {"n": 4, "y": 0.2}]}"#,
    );
    let abstand = 0.04;
    assert_eq!(zeile_bei(&s, 0.135, abstand), Some(1));
    assert_eq!(zeile_bei(&s, 0.1, abstand), Some(0));
    assert_eq!(
        zeile_bei(&s, 0.19, abstand),
        Some(3),
        "Zeile ohne y zählt nicht"
    );
    assert_eq!(zeile_bei(&s, 0.1 - 0.0239, abstand), Some(0));
    assert_eq!(
        zeile_bei(&s, 0.1 - 0.0241, abstand),
        None,
        "außerhalb 0,6 × Abstand"
    );
    assert_eq!(zeile_bei(&s, 0.6, abstand), None);
    assert_eq!(zeile_bei(&seite(r#"{"zeilen": []}"#), 0.1, abstand), None);
}

#[test]
fn zeilenmarkierung_band_kurve_bund() {
    let s = seite(
        r#"{"bund": 0.48, "zeilen": [
            {"n": 1, "y": 0.2},
            {"n": 2, "y": 0.3, "seite_teil": "links"},
            {"n": 3, "y": 0.3, "seite_teil": "rechts"},
            {"n": 4, "y": 0.4, "grundlinie": [[0.1, 0.41], [0.9, 0.43]]},
            {"n": 5, "y": 0.5, "seite_teil": "rechts", "grundlinie": [[0.2, 0.5], [0.8, 0.52]]},
            {"n": 6}
        ]}"#,
    );
    let a = 0.05;
    let band = |i| match zeilen_markierung(&s, i, a) {
        Some(Markierung::Band { x0, x1, y0, y1 }) => [x0, x1, y0, y1],
        m => panic!("Band erwartet: {m:?}"),
    };
    // Rechteck: y ± Abstand/2 (`#selL`, pruefen.html:786).
    let b = band(0);
    assert_eq!([b[0], b[1]], [0.0, 1.0]);
    assert!((b[2] - 0.175).abs() < 1e-12 && (b[3] - 0.225).abs() < 1e-12);
    // Doppelseite: links bis zum Bund, rechts ab dem Bund (pruefen.html:788).
    assert_eq!(&band(1)[..2], &[0.0, 0.48]);
    assert_eq!(&band(2)[..2], &[0.48, 1.0]);
    // Ohne `bund` gilt 0,5.
    let ohne = seite(r#"{"zeilen": [{"n": 1, "y": 0.3, "seite_teil": "rechts"}]}"#);
    assert!(matches!(
        zeilen_markierung(&ohne, 0, a),
        Some(Markierung::Band { x0, .. }) if x0 == 0.5
    ));
    // Gebogene Zeile: Kurve um Abstand · 0,32 angehoben, Breite Abstand · 0,85.
    match zeilen_markierung(&s, 3, a) {
        Some(Markierung::Kurve { punkte, breite }) => {
            assert!((breite - 0.85 * a).abs() < 1e-12);
            assert_eq!(punkte.len(), 2);
            assert!((punkte[0][1] - (0.41 - 0.32 * a)).abs() < 1e-12);
        }
        m => panic!("Kurve erwartet: {m:?}"),
    }
    // Kurve auf der rechten Hälfte: erst ab dem Bund.
    match zeilen_markierung(&s, 4, a) {
        Some(Markierung::Kurve { punkte, .. }) => {
            assert!((punkte[0][0] - 0.48).abs() < 1e-12, "{punkte:?}");
            assert!((punkte.last().unwrap()[0] - 0.8).abs() < 1e-12);
        }
        m => panic!("Kurve erwartet: {m:?}"),
    }
    assert_eq!(zeilen_markierung(&s, 5, a), None, "ohne y keine Markierung");
    assert_eq!(zeilen_markierung(&s, 9, a), None);
}

#[test]
fn marken_nur_nummern_ohne_kurzschrift() {
    let (_d, daten, _) = gemeinsam::dickert();
    let s = Seite::aus_bytes(&std::fs::read(daten.join(SAM_9001)).unwrap()).unwrap();
    let a = 0.065;
    // Zeile 3: eine Stelle bei x 0,08 ohne Kasten → Marke über der Zeile.
    let m = marken(&s, 2, a);
    assert_eq!(m.len(), 1);
    assert_eq!(m[0].k, 0);
    assert_eq!(m[0].nummer, "1");
    assert!((m[0].ort[0] - 0.07).abs() < 1e-12, "x − 0,01");
    assert!((m[0].ort[1] - (0.26 - a * 0.45)).abs() < 1e-12);
    assert!(m[0].kasten.is_none());
    // Zeile 4: Stelle 2 ist Kurzschrift (im Foto zeigt sie der Zusatz) → nur Marke 1.
    let m = marken(&s, 3, a);
    assert_eq!(m.iter().map(|m| m.k).collect::<Vec<_>>(), [0]);
    // Mit Kasten: Marke an der Ecke + 0,005.
    let mit = seite(
        r#"{"zeilen": [{"n": 1, "y": 0.3, "text": "[?x]", "unsicher": [{"stelle": "[?x]", "x": 0.2, "kasten": [0.2, 0.28, 0.3, 0.32], "falsch": true, "lesarten": ["Lesung"]}]}]}"#,
    );
    let m = marken(&mit, 0, a);
    assert_eq!(m[0].kasten, Some([0.2, 0.28, 0.3, 0.32]));
    assert!((m[0].ort[0] - 0.205).abs() < 1e-12 && (m[0].ort[1] - 0.28).abs() < 1e-12);
    // Projektregel: Die Marke zeigt nur die Nummer, nie eine Lesung.
    assert_eq!(m[0].nummer, "1");
}

// ---------- App: Seite öffnen, Klick, Rahmen, Spalten, Arbeitskopie ----------

#[test]
fn seite_oeffnen_laedt_frisch_von_der_platte() {
    let (_d, _a, mut app, daten, _) = app_mit_dickert();
    // Die Datei ändert sich nach dem Lesen der Liste: geöffnet wird die neue Fassung.
    let pfad = daten.join("VI/SAM_9002.json");
    let neu = std::fs::read_to_string(&pfad)
        .unwrap()
        .replace("Taufen Februar 1878", "Taufen Februar 1878 (neu)");
    std::fs::write(&pfad, &neu).unwrap();
    oeffnen(&mut app, "VI/SAM_9002.json");
    let o = offen(&app);
    assert_eq!(
        o.seite.text_feld("seite_kopf"),
        Some("Taufen Februar 1878 (neu)")
    );
    assert_eq!(
        o.stand.as_deref(),
        Some(lesepult_kern::format::stand(neu.as_bytes()).as_str())
    );
    assert!(!o.geaendert);
    assert_eq!((o.auswahl, o.stelle), (None, None));
    assert!(o.marken);
    assert_eq!(app.projekt().unwrap().workspace, Workspace::Pruefen);
    // Ein Ergebnis für einen geschlossenen Tab oder eine andere Seite wird verworfen.
    let id = app.projekt().unwrap().id;
    let fremd = Seite::aus_bytes(br#"{"zeilen": []}"#).unwrap();
    let _ = app.update(Message::SeiteGeladen {
        tab: id + 1000,
        rel: "VI/SAM_9002.json".into(),
        ergebnis: Ok((fremd.clone(), "0".repeat(16))),
    });
    let _ = app.update(Message::SeiteGeladen {
        tab: id,
        rel: "VII/SAM_9010.json".into(),
        ergebnis: Ok((fremd, "0".repeat(16))),
    });
    assert_eq!(offen(&app).rel, "VI/SAM_9002.json");
    assert_eq!(offen(&app).seite.zeilen_anzahl(), 5);
}

#[test]
fn seite_nicht_lesbar_meldet_mit_erneut() {
    let (_d, _a, mut app, daten, _) = app_mit_dickert();
    std::fs::write(daten.join("VI/SAM_9002.json"), "{kaputt").unwrap();
    senden(&mut app, Message::SeiteOeffnen("VI/SAM_9002.json".into()));
    assert!(app.projekt().unwrap().offen.is_none());
    let m = app.meldung.as_ref().expect("Meldung");
    assert!(m.fehler);
    assert!(m.text.contains("SAM_9002"), "{}", m.text);
    assert!(
        matches!(&m.aktion, Some((t, Message::SeiteOeffnen(r))) if t == "Erneut versuchen" && r == "VI/SAM_9002.json")
    );
}

#[test]
fn klick_waehlt_zeile() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    // Abstand der Seite: Median 0,065 → Klick bis 0,039 neben der Zeile.
    senden(&mut app, Message::FotoKlick([0.9, 0.25]));
    assert_eq!((offen(&app).auswahl, offen(&app).stelle), (Some(2), None));
    senden(&mut app, Message::FotoKlick([0.3, 0.13 + 0.03]));
    assert_eq!(offen(&app).auswahl, Some(0));
    // Klick daneben (zwischen 0,39 und 0,49, weiter als 0,039): keine Zeile.
    senden(&mut app, Message::FotoKlick([0.3, 0.44]));
    assert_eq!(offen(&app).auswahl, None);
    // Marken stehen nur an der gewählten Zeile: Klick auf ihre Marke wählt die Stelle.
    senden(&mut app, Message::FotoKlick([0.1, 0.25]));
    assert_eq!((offen(&app).auswahl, offen(&app).stelle), (Some(2), None));
    senden(&mut app, Message::FotoKlick([0.1, 0.25]));
    assert_eq!(
        (offen(&app).auswahl, offen(&app).stelle),
        (Some(2), Some(0))
    );
    // Klick daneben in derselben Zeile: wieder nur die Zeile.
    senden(&mut app, Message::FotoKlick([0.5, 0.26]));
    assert_eq!((offen(&app).auswahl, offen(&app).stelle), (Some(2), None));
    // `ZeileWaehlen` setzt die Stelle zurück; nichts ist geändert.
    senden(&mut app, Message::ZeileWaehlen(Some(4)));
    assert_eq!((offen(&app).auswahl, offen(&app).stelle), (Some(4), None));
    senden(&mut app, Message::ZeileWaehlen(Some(99)));
    assert_eq!(offen(&app).auswahl, None, "keine solche Zeile");
    assert!(!offen(&app).geaendert);
}

/// Ereignisse des Foto-Canvas werden zu Nachrichten in Bild-Bruchteilen.
#[test]
fn foto_ereignisse_werden_nachrichten() {
    let s = seite(r#"{"zeilen": [{"n": 1, "y": 0.25}, {"n": 2, "y": 0.5}]}"#);
    let mut o = OffeneSeite::neu("a.json".into(), s, None);
    o.bild = Some((
        iced::widget::image::Handle::from_rgba(1, 1, vec![0; 4]),
        1000,
        2000,
    ));
    o.ansicht = FotoAnsicht {
        s: 0.5,
        tx: 10.0,
        ty: 20.0,
    };
    o.feld = Some(Size::new(600.0, 400.0));
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("projekt.json"), r#"{"muster": "frei"}"#).unwrap();
    let projekt =
        lesepult_kern::ort::projekt_aus_ordner(dir.path(), None, &dir.path().join("arbeit"))
            .unwrap();
    let foto = Foto::neu(&o, &[], &projekt, Workspace::Pruefen);
    let mut z = <Foto<'_> as Program<Message>>::State::default();
    let bounds = Rectangle::new(Point::new(100.0, 50.0), Size::new(600.0, 400.0));
    let bei = |x: f32, y: f32| mouse::Cursor::Available(Point::new(x, y));
    let senden = |z: &mut _, e: iced::Event, c: mouse::Cursor| {
        foto.update(z, &e, bounds, c).and_then(|a| a.into_inner().0)
    };
    let druck = iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
    let los = iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
    // Klick bei Feldpunkt (260, 270) → Bildpunkt (500, 500) → Bruchteil (0,5; 0,25).
    assert!(senden(&mut z, druck.clone(), bei(360.0, 320.0)).is_none());
    match senden(&mut z, los.clone(), bei(360.0, 320.0)) {
        Some(Message::FotoKlick([x, y])) => {
            assert!((x - 0.5).abs() < 1e-6 && (y - 0.25).abs() < 1e-6, "{x} {y}");
        }
        m => panic!("FotoKlick erwartet: {m:?}"),
    }
    // Ziehen über 4 px verschiebt (kein Klick).
    let _ = senden(&mut z, druck.clone(), bei(360.0, 320.0));
    let bewegt = |x, y| {
        iced::Event::Mouse(mouse::Event::CursorMoved {
            position: Point::new(x, y),
        })
    };
    assert!(senden(&mut z, bewegt(362.0, 321.0), bei(362.0, 321.0)).is_none());
    match senden(&mut z, bewegt(380.0, 330.0), bei(380.0, 330.0)) {
        Some(Message::FotoVerschieben(v)) => assert_eq!(v, Vector::new(20.0, 10.0)),
        m => panic!("FotoVerschieben erwartet: {m:?}"),
    }
    match senden(&mut z, bewegt(390.0, 330.0), bei(390.0, 330.0)) {
        Some(Message::FotoVerschieben(v)) => assert_eq!(v, Vector::new(10.0, 0.0)),
        m => panic!("FotoVerschieben erwartet: {m:?}"),
    }
    assert!(senden(&mut z, los.clone(), bei(390.0, 330.0)).is_none());
    // Mausrad zoomt um den Mauspunkt (im Feld).
    let rad = iced::Event::Mouse(mouse::Event::WheelScrolled {
        delta: mouse::ScrollDelta::Pixels { x: 0.0, y: -100.0 },
    });
    match senden(&mut z, rad, bei(360.0, 320.0)) {
        Some(Message::FotoZoom { faktor, um }) => {
            assert!(nah(faktor, (-0.15f32).exp()), "{faktor}");
            assert_eq!(um, Point::new(260.0, 270.0));
        }
        m => panic!("FotoZoom erwartet: {m:?}"),
    }
    // Alt+Klick setzt einen Spaltenanfang.
    let alt = iced::Event::Keyboard(keyboard::Event::ModifiersChanged(keyboard::Modifiers::ALT));
    let _ = senden(&mut z, alt, bei(360.0, 320.0));
    let _ = senden(&mut z, druck.clone(), bei(360.0, 320.0));
    match senden(&mut z, los.clone(), bei(360.0, 320.0)) {
        Some(Message::FotoSpalte(x)) => assert!((x - 0.5).abs() < 1e-6),
        m => panic!("FotoSpalte erwartet: {m:?}"),
    }
    // ⇧+Ziehen: Rahmen in Bruchteilen, geordnet, geklemmt auf 0–1, 4 Stellen.
    let shift = iced::Event::Keyboard(keyboard::Event::ModifiersChanged(
        keyboard::Modifiers::SHIFT,
    ));
    let _ = senden(&mut z, shift, bei(360.0, 320.0));
    let _ = senden(&mut z, druck, bei(360.0, 320.0));
    let _ = senden(&mut z, bewegt(160.0, 60.0), bei(160.0, 60.0));
    match senden(&mut z, los, bei(160.0, 60.0)) {
        Some(Message::FotoRahmen(k)) => {
            // (160, 60) → Feld (60, 10) → Bild (100, −20) → (0,1; 0 geklemmt)
            assert_eq!(k, [0.1, 0.0, 0.5, 0.25]);
        }
        m => panic!("FotoRahmen erwartet: {m:?}"),
    }
}

#[test]
fn kasten_fuer_falsch_gelesene_stelle() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    // Zeile 4, Stelle 2 ist falsch gelesen (mit altem Umriss).
    {
        let o = offen_mut(&mut app);
        o.auswahl = Some(3);
        o.stelle = Some(1);
    }
    senden(&mut app, Message::FotoRahmen([0.6, 0.31, 0.65, 0.34]));
    let u = unsicher(&app, 3, 1);
    assert_eq!(u["kasten"], serde_json::json!([0.6, 0.31, 0.65, 0.34]));
    assert_eq!(u["x"], serde_json::json!(0.6));
    assert!(
        !u.contains_key("umriss"),
        "ein Rechteck ersetzt den alten Umriss"
    );
    assert!(offen(&app).geaendert, "zentral als geändert markiert");
    assert_eq!(meldung(&app), "Zeichen für Stelle 2 eingerahmt");
    assert!(
        offen(&app).seite.doc().get("geprueft") == Some(&Value::Bool(false)),
        "nie als geprüft markiert"
    );

    // Zu kleiner Rahmen (≤ 0,004): nichts.
    let vorher = offen(&app).seite.clone();
    senden(&mut app, Message::FotoRahmen([0.6, 0.31, 0.603, 0.4]));
    assert_eq!(offen(&app).seite, vorher);

    // Stelle 1 derselben Zeile ist nicht falsch gelesen: kein Kasten, Hinweis.
    offen_mut(&mut app).stelle = Some(0);
    senden(&mut app, Message::FotoRahmen([0.1, 0.31, 0.2, 0.34]));
    assert!(!unsicher(&app, 3, 0).contains_key("kasten"));
    assert!(
        meldung(&app).contains("falsch gelesen"),
        "{}",
        meldung(&app)
    );
}

#[test]
fn ohne_stelle_meldung() {
    // Freies Projekt ohne Zusätze: „Erst eine unsichere Stelle wählen …“.
    let (dir, mut app) = leere_app();
    let daten = dir.path().join("Heft");
    std::fs::create_dir_all(&daten).unwrap();
    std::fs::write(
        daten.join("projekt.json"),
        r#"{"muster": "frei", "zusaetze": []}"#,
    )
    .unwrap();
    std::fs::write(
        daten.join("a.json"),
        r#"{"zeilen": [{"n": 1, "y": 0.2, "text": "[?Anna] Muster", "unsicher": [{"stelle": "[?Anna]", "x": 0.1, "falsch": true}]}]}"#,
    )
    .unwrap();
    app.projekt_laden_sofort(&daten, &dir.path().join("arbeit"));
    oeffnen(&mut app, "a.json");
    let vorher = offen(&app).seite.clone();
    senden(&mut app, Message::FotoRahmen([0.1, 0.1, 0.3, 0.3]));
    assert_eq!(
        meldung(&app),
        "Erst eine unsichere Stelle wählen (Nummer anklicken), dann mit ⇧ einrahmen"
    );
    // Zeile gewählt, aber keine Stelle: dieselbe Meldung.
    senden(&mut app, Message::ZeileWaehlen(Some(0)));
    senden(&mut app, Message::FotoRahmen([0.1, 0.1, 0.3, 0.3]));
    assert!(meldung(&app).starts_with("Erst eine unsichere Stelle wählen"));
    assert_eq!(offen(&app).seite, vorher);
    assert!(!offen(&app).geaendert);

    // Dickert (Zusatz Bildausschnitte an): „… oder ein Wortbild …“.
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    senden(&mut app, Message::FotoRahmen([0.1, 0.1, 0.3, 0.3]));
    assert!(
        meldung(&app).starts_with("Erst eine unsichere Stelle wählen"),
        "{}",
        meldung(&app)
    );
    assert!(
        meldung(&app).contains("oder ein Wortbild"),
        "{}",
        meldung(&app)
    );
}

/// Ein Zusatz mit Bildausschnitt-Auswahl, der Rahmen nimmt (`an`) oder nicht.
#[derive(Debug)]
struct Ausschnitt {
    an: bool,
    bekommen: Arc<Mutex<Vec<[f64; 4]>>>,
}

impl Zusatz for Ausschnitt {
    fn id(&self) -> ZusatzId {
        ZusatzId::Bildausschnitte
    }
    fn name(&self) -> &'static str {
        "Ausschnitt"
    }
    fn update(&mut self, _n: ZusatzNachricht, _k: &mut KontextMut<'_>) -> Task<Message> {
        Task::none()
    }
    fn foto_rahmen(&mut self, _k: &mut KontextMut<'_>, rahmen: [f64; 4]) -> Option<Task<Message>> {
        if !self.an {
            return None;
        }
        self.bekommen.lock().unwrap().push(rahmen);
        Some(Task::none())
    }
    fn foto_rahmen_ziel(&self) -> Option<&'static str> {
        Some("ein Wortbild")
    }
}

/// R5: ⇧+Ziehen geht an die aktive Auswahl eines Zusatzes, sonst an die Stelle.
#[test]
fn rahmen_geht_an_zusatz_mit_auswahl() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    let bekommen = Arc::new(Mutex::new(Vec::new()));
    app.projekt_mut().unwrap().zusaetze = vec![Box::new(Ausschnitt {
        an: true,
        bekommen: bekommen.clone(),
    })];
    {
        let o = offen_mut(&mut app);
        o.auswahl = Some(3);
        o.stelle = Some(1);
    }
    let alt = unsicher(&app, 3, 1)["kasten"].clone();
    senden(&mut app, Message::FotoRahmen([0.6, 0.31, 0.65, 0.34]));
    assert_eq!(*bekommen.lock().unwrap(), vec![[0.6, 0.31, 0.65, 0.34]]);
    assert_eq!(
        unsicher(&app, 3, 1)["kasten"],
        alt,
        "die Stelle bekommt ihn nicht"
    );
    assert!(!offen(&app).geaendert);

    // Keine Auswahl im Zusatz: die gewählte Stelle bekommt den Kasten.
    app.projekt_mut().unwrap().zusaetze = vec![Box::new(Ausschnitt {
        an: false,
        bekommen: bekommen.clone(),
    })];
    senden(&mut app, Message::FotoRahmen([0.6, 0.31, 0.65, 0.34]));
    assert_eq!(bekommen.lock().unwrap().len(), 1);
    assert_eq!(
        unsicher(&app, 3, 1)["kasten"],
        serde_json::json!([0.6, 0.31, 0.65, 0.34])
    );
    assert!(offen(&app).geaendert);

    // Weder noch: die Meldung nennt das Ziel des Zusatzes.
    offen_mut(&mut app).stelle = None;
    senden(&mut app, Message::FotoRahmen([0.6, 0.31, 0.65, 0.34]));
    assert_eq!(
        meldung(&app),
        "Erst eine unsichere Stelle wählen (Nummer anklicken) oder ein Wortbild „einrahmen“, dann mit ⇧ einrahmen"
    );
}

#[test]
fn spalte_setzen_verschieben_entfernen() {
    // `stoppSetzen` (pruefen.html:1931): entfernt bei < 0,012, verschiebt bei < 0,07.
    assert_eq!(
        stopp_setzen(&[0.42, 0.62], 0.3),
        (vec![0.3, 0.42, 0.62], "gesetzt")
    );
    assert_eq!(
        stopp_setzen(&[0.42, 0.62], 0.45),
        (vec![0.45, 0.62], "verschoben")
    );
    assert_eq!(stopp_setzen(&[0.62, 0.42], 0.425), (vec![0.62], "entfernt"));
    assert_eq!(stopp_setzen(&[0.42], 0.4141), (vec![], "entfernt"));
    assert_eq!(
        stopp_setzen(&[], 0.123456),
        (vec![0.123], "gesetzt"),
        "3 Stellen"
    );
    // Der erste (sortiert) innerhalb 0,07 wird verschoben, nicht der nächste.
    assert_eq!(
        stopp_setzen(&[0.5, 0.4], 0.46),
        (vec![0.46, 0.5], "verschoben")
    );

    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    let schluessel =
        |app: &App| -> Vec<String> { offen(app).seite.doc().keys().cloned().collect() };
    let reihenfolge = schluessel(&app);
    senden(&mut app, Message::FotoSpalte(0.425));
    assert_eq!(
        offen(&app).seite.doc()["tabstopps"],
        serde_json::json!([0.62])
    );
    assert_eq!(meldung(&app), "Spaltenanfang entfernt");
    assert!(offen(&app).geaendert);
    senden(&mut app, Message::FotoSpalte(0.5));
    assert_eq!(
        offen(&app).seite.doc()["tabstopps"],
        serde_json::json!([0.5, 0.62])
    );
    assert_eq!(meldung(&app), "Spaltenanfang bei 50 % gesetzt");
    senden(&mut app, Message::FotoSpalte(0.55));
    assert_eq!(
        offen(&app).seite.doc()["tabstopps"],
        serde_json::json!([0.55, 0.62])
    );
    assert_eq!(meldung(&app), "Spaltenanfang bei 55 % gesetzt");
    // Seit Task 24 setzt die erste Änderung `status` und `bearbeitet` (hinten angehängt,
    // pruefen.html:1013-1014); die vorhandenen Schlüssel bleiben in ihrer Reihenfolge.
    let mut reihenfolge = reihenfolge;
    reihenfolge.extend(["status".to_string(), "bearbeitet".to_string()]);
    assert_eq!(schluessel(&app), reihenfolge, "Schlüsselreihenfolge bleibt");
    senden(&mut app, Message::FotoSpalte(0.551));
    senden(&mut app, Message::FotoSpalte(0.619));
    assert!(
        !offen(&app).seite.doc().contains_key("tabstopps"),
        "leer → Feld weg"
    );
    let ohne: Vec<String> = reihenfolge
        .iter()
        .filter(|k| *k != "tabstopps")
        .cloned()
        .collect();
    assert_eq!(schluessel(&app), ohne, "entfernt mit `shift_remove`");
}

#[test]
fn marken_umschalten_und_einpassen() {
    let (_d, _a, mut app, _, arbeit) = app_mit_dickert();
    testfoto(
        &arbeit.join("_bilder/VI/SAM_9001.jpg"),
        900,
        1200,
        [240, 235, 220],
    );
    oeffnen(&mut app, SAM_9001);
    assert!(offen(&app).bild.is_some(), "{:?}", offen(&app).bildfehler);
    // Noch kein Feld: Einpassen wartet auf die Größe des Feldes.
    senden(&mut app, Message::FotoFeld(Size::new(450.0, 700.0)));
    let a = offen(&app).ansicht;
    assert!(nah(a.s, 450.0 * 0.96 / 900.0), "{a:?}");
    assert!(nah(a.ty, -(0.13 - 0.04) * 1200.0 * a.s), "{a:?}");
    senden(
        &mut app,
        Message::FotoZoom {
            faktor: 2.0,
            um: Point::new(10.0, 10.0),
        },
    );
    senden(&mut app, Message::FotoVerschieben(Vector::new(5.0, -7.0)));
    assert!(nah(offen(&app).ansicht.s, 2.0 * a.s));
    senden(&mut app, Message::FotoEinpassen);
    assert_eq!(offen(&app).ansicht, a);
    // Markierungen aus und an (Ansicht › Markierungen).
    senden(&mut app, Message::MarkenUmschalten);
    assert!(!offen(&app).marken);
    assert!(meldung(&app).starts_with("Markierungen ausgeblendet"));
    senden(&mut app, Message::MarkenUmschalten);
    assert!(offen(&app).marken);
    assert_eq!(meldung(&app), "Markierungen eingeblendet");
    assert!(!offen(&app).geaendert, "Ansicht ändert die Seite nicht");
    // Die Arbeitskopie liegt im Bildspeicher: erneutes Öffnen decodiert nicht neu.
    let h1 = offen(&app).bild.clone().unwrap().0;
    oeffnen(&mut app, SAM_9001);
    assert_eq!(offen(&app).bild.clone().unwrap().0, h1);
}

#[test]
fn fehlende_arbeitskopie_meldet_und_legt_an() {
    let (d, daten, arbeit) = gemeinsam::dickert();
    let (_a, mut app) = leere_app();
    // Fotoordner wie in der Python-App (sonst gäbe es kein Original).
    let fotos = d.path().join("Fotos");
    testfoto(
        &fotos.join("VI_Matrikel/SAM_9001.JPG"),
        2400,
        1600,
        [235, 230, 215],
    );
    let daten_k = dunce::canonicalize(&daten).unwrap();
    let mut p = lesepult_kern::ort::projekt_aus_ordner(&daten_k, Some(&fotos), &arbeit).unwrap();
    p.name = "Dickert".into();
    app.python = vec![p];
    app.projekt_laden_sofort(&daten, &arbeit);
    let kopie: PathBuf = arbeit.join("_bilder/VI/SAM_9001.jpg");
    assert!(!kopie.exists());

    // Seite öffnen → Seite gelesen → Bild: Arbeitskopie fehlt.
    let n = nachrichten(app.update(Message::SeiteOeffnen(SAM_9001.into())));
    assert!(
        matches!(n.as_slice(), [Message::SeiteGeladen { .. }]),
        "{n:?}"
    );
    let n = nachrichten(app.update(n.into_iter().next().unwrap()));
    assert!(
        matches!(n.as_slice(), [Message::ArbeitskopieFehlt { .. }]),
        "{n:?}"
    );
    // Das Original hängt: So ist sicher, dass die Kopie im Hintergrund entsteht.
    let original = fotos.join("VI_Matrikel/SAM_9001.JPG");
    let bytes = std::fs::read(&original).unwrap();
    std::fs::remove_file(&original).unwrap();
    let haengt = gemeinsam::system::HaengendeDatei::neu(&original, &bytes);
    let anlegen = app.update(n.into_iter().next().unwrap());
    let m = app.meldung.clone().expect("Meldung");
    assert!(m.text.contains("Arbeitskopie fehlt"), "{}", m.text);
    assert!(m.text.contains("angelegt"), "{}", m.text);
    assert!(!m.fehler);
    assert!(!kopie.exists(), "angelegt wird im Hintergrund");
    assert!(offen(&app).bild.is_none());

    haengt.freigeben_und_liegenlassen();
    gemeinsam::ausfuehren(&mut app, anlegen);
    assert!(
        kopie.is_file(),
        "Arbeitskopie aus dem Originalfoto angelegt"
    );
    let (_, w, h) = offen(&app).bild.clone().expect("Bild");
    assert_eq!((w, h), (1800, 1200), "längste Seite 1800");
    assert!(offen(&app).bildfehler.is_none());
    assert!(app.meldung.is_none(), "Foto ist da, nichts wegzuklicken");
    assert_eq!(app.bilder.groesse().1, 1, "im Bildspeicher");

    // Ohne Original: sichtbarer Fehler, kein Absturz.
    senden(&mut app, Message::SeiteOeffnen("VI/SAM_9002.json".into()));
    let f = offen(&app).bildfehler.clone().expect("Bildfehler");
    assert!(f.contains("SAM_9002"), "{f}");
    assert!(app.meldung.as_ref().unwrap().fehler);
}

#[test]
fn kontrast_umschalten() {
    let (_d, _a, mut app, _, arbeit) = app_mit_dickert();
    testfoto(
        &arbeit.join("_bilder/VI/SAM_9001.jpg"),
        300,
        400,
        [180, 175, 160],
    );
    oeffnen(&mut app, SAM_9001);
    assert!(!offen(&app).kontrast);
    senden(&mut app, Message::KontrastUmschalten);
    assert!(offen(&app).kontrast);
    let k = offen(&app)
        .kontrast_bild
        .clone()
        .expect("Bild mit Kontrast");
    assert_ne!(k, offen(&app).bild.clone().unwrap().0);
    senden(&mut app, Message::KontrastUmschalten);
    assert!(!offen(&app).kontrast);
}

#[test]
fn pruefen_zeigt_foto_mit_knoepfen() {
    let (_d, _a, mut app, _, arbeit) = app_mit_dickert();
    testfoto(
        &arbeit.join("_bilder/VI/SAM_9001.jpg"),
        900,
        1200,
        [240, 235, 220],
    );
    oeffnen(&mut app, SAM_9001);
    senden(&mut app, Message::FotoFeld(Size::new(700.0, 760.0)));
    {
        let mut ui = ui(&app);
        for text in ["Anpassen", "Kontrast"] {
            assert!(ui.find(text).is_ok(), "„{text}“ fehlt");
        }
        let prozent = format!("{} %", (offen(&app).ansicht.s * 100.0).round());
        assert!(ui.find(prozent.as_str()).is_ok(), "{prozent}");
        ui.click("Anpassen").unwrap();
        let n: Vec<_> = ui.into_messages().collect();
        assert!(matches!(n.as_slice(), [Message::FotoEinpassen]), "{n:?}");
    }
    // Ohne offene Seite: Hinweis statt Foto.
    let (_d2, _a2, mut leer, _, _) = app_mit_dickert();
    senden(&mut leer, Message::WorkspaceWaehlen(Workspace::Pruefen));
    assert!(ui(&leer).find("Keine Seite offen").is_ok());
}

/// Bildschirmfoto der Prüfen-Ansicht zum Vergleich mit dem Entwurf (nicht im normalen
/// Lauf): `cargo test -p lesepult-app --test foto -- --ignored`; Ausgabe
/// `target/bildschirmfotos/pruefen.png`.
#[test]
#[ignore]
fn bildschirmfoto_pruefen() {
    let (_d, _a, mut app, _, arbeit) = app_mit_dickert();
    testfoto(
        &arbeit.join("_bilder/VI/SAM_9001.jpg"),
        1350,
        1800,
        [236, 230, 214],
    );
    oeffnen(&mut app, SAM_9001);
    senden(&mut app, Message::FotoFeld(Size::new(860.0, 760.0)));
    senden(&mut app, Message::FotoKlick([0.1, 0.25]));
    let ordner = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/bildschirmfotos");
    std::fs::create_dir_all(&ordner).unwrap();
    let mut ui = ui(&app);
    // Bilder über 2 MiB lädt iced_wgpu im Hintergrund hoch und zeichnet sie erst im
    // nächsten Bild (die App zeichnet dann neu); der Simulator braucht daher zwei.
    let _ = ui.snapshot(&iced::Theme::Light).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(500));
    let bild = ui.snapshot(&iced::Theme::Light).unwrap();
    let _ = bild.matches_image(ordner.join("pruefen.png"));
}
