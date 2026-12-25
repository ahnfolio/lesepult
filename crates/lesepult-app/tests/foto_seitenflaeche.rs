//! Task 25j: Foto auf die Seite zugeschnitten (Unterlage ausblenden). Fotos im Test
//! gezeichnet (Tisch dunkel, Blatt hell mit Schriftzeilen), Daten erfunden, alles unter
//! `tempfile`; das Foto selbst wird nie beschnitten.

mod gemeinsam;

use std::path::Path;
use std::time::{Duration, SystemTime};

use gemeinsam::{app_mit_dickert, ausfuehren, leere_app, nachrichten, senden, ui};
use iced::Size;
use lesepult_app::app::{App, Message, Workspace};
use lesepult_app::foto::FotoAnsicht;
use lesepult_app::pruefen::OffeneSeite;
use lesepult_kern::bilder::{arbeitskopie_pfad, seitenflaeche_der_seite};

const SAM_9001: &str = "VI/SAM_9001.json";

/// Foto: dunkler Tisch, helles Blatt mit Rand `rand` (Bruchteile je Seite), Schriftzeilen.
fn blatt_foto(pfad: &Path, rand: f64) {
    std::fs::create_dir_all(pfad.parent().unwrap()).unwrap();
    let (b, h) = (900u32, 1200u32);
    let (x0, x1) = (
        (rand * f64::from(b)) as u32,
        ((1.0 - rand) * f64::from(b)) as u32,
    );
    let (y0, y1) = (
        (rand * f64::from(h)) as u32,
        ((1.0 - rand) * f64::from(h)) as u32,
    );
    let bild = image::RgbImage::from_fn(b, h, |x, y| {
        let innen = x >= x0 && x < x1 && y >= y0 && y < y1;
        if !innen {
            image::Rgb([55, 42, 32])
        } else if (y / 30) % 2 == 0 && x > x0 + 60 && x < x1 - 60 && y > y0 + 80 {
            image::Rgb([70, 60, 50])
        } else {
            image::Rgb([225, 218, 200])
        }
    });
    bild.save_with_format(pfad, image::ImageFormat::Jpeg)
        .unwrap();
}

fn offen(app: &App) -> &OffeneSeite {
    app.projekt().unwrap().offen.as_ref().unwrap()
}

fn offen_mut(app: &mut App) -> &mut OffeneSeite {
    app.projekt_mut().unwrap().offen.as_mut().unwrap()
}

fn mit_blatt(
    rand: f64,
) -> (
    tempfile::TempDir,
    tempfile::TempDir,
    App,
    std::path::PathBuf,
) {
    let (d, a, mut app, _, arbeit) = app_mit_dickert();
    blatt_foto(&arbeit.join("_bilder/VI/SAM_9001.jpg"), rand);
    senden(&mut app, Message::SeiteOeffnen(SAM_9001.into()));
    senden(&mut app, Message::FotoFeld(Size::new(700.0, 760.0)));
    (d, a, app, arbeit)
}

#[test]
fn einpassen_auf_seitenflaeche() {
    // Reine Rechnung: Rechteck 0,2–0,8 breit, 2 % Rand je Seite des Rechtecks.
    let bild = Size::new(900.0, 1200.0);
    let feld = Size::new(700.0, 760.0);
    let a = FotoAnsicht::einpassen_auf(bild, feld, None, Some([0.2, 0.1, 0.8, 0.9]));
    let breite = 0.6 * 1.04 * 900.0;
    assert!((a.s - 700.0 * 0.96 / breite).abs() < 1e-3, "{a:?}");
    // Der linke Rand des Rechtecks (mit Rand) liegt 2 % vom Feldrand.
    let links = (0.2 - 0.6 * 0.02) * 900.0 * a.s + a.tx;
    assert!((links - 14.0).abs() < 1e-2, "{a:?}");
    // Ohne Fläche wie bisher.
    assert_eq!(
        FotoAnsicht::einpassen_auf(bild, feld, Some(0.13), None),
        FotoAnsicht::einpassen(bild, feld, Some(0.13))
    );

    // In der App: nach der Berechnung passt „Einpassen“ auf das Blatt.
    let (_d, _a, mut app, _) = mit_blatt(0.15);
    let fl = offen(&app).flaeche.expect("Seitenfläche berechnet");
    assert!(
        fl[0] > 0.1 && fl[0] < 0.2 && fl[2] > 0.8 && fl[2] < 0.9,
        "{fl:?}"
    );
    let ganz = FotoAnsicht::einpassen(
        offen(&app).bildgroesse().unwrap(),
        Size::new(700.0, 760.0),
        Some(0.13),
    );
    assert!(
        offen(&app).ansicht.s > ganz.s * 1.2,
        "{:?} vs {ganz:?}",
        offen(&app).ansicht
    );
    senden(&mut app, Message::FotoEinpassen);
    assert!(offen(&app).ansicht.s > ganz.s * 1.2);
}

#[test]
fn unterlage_ausblenden_abschaltbar() {
    let (_d, _a, mut app, _) = mit_blatt(0.15);
    assert!(app.projekt().unwrap().unterlage_ausblenden, "Standard an");
    assert!(offen(&app).flaeche_sichtbar().is_some());
    let mit = offen(&app).ansicht;
    senden(&mut app, Message::UnterlageUmschalten);
    assert!(!app.projekt().unwrap().unterlage_ausblenden);
    assert!(offen(&app).flaeche_sichtbar().is_none(), "nichts überdeckt");
    assert!(offen(&app).flaeche.is_some(), "berechnet bleibt");
    senden(&mut app, Message::FotoEinpassen);
    let ganz = offen(&app).ansicht;
    assert!(ganz.s < mit.s, "ganzes Foto: {ganz:?} vs {mit:?}");
    senden(&mut app, Message::UnterlageUmschalten);
    assert!(offen(&app).flaeche_sichtbar().is_some());
    senden(&mut app, Message::FotoEinpassen);
    assert_eq!(offen(&app).ansicht, mit);
    // Das Foto selbst bleibt unverändert.
    let (_, w, h) = offen(&app).bild.clone().unwrap();
    assert_eq!((w, h), (900, 1200));
}

#[test]
fn gemerkt_je_projekt() {
    let (d, daten, arbeit) = gemeinsam::dickert();
    let (a, mut app) = leere_app();
    app.projekt_laden_sofort(&daten, &arbeit);
    blatt_foto(&arbeit.join("_bilder/VI/SAM_9001.jpg"), 0.15);
    senden(&mut app, Message::UnterlageUmschalten);
    assert!(!app.projekt().unwrap().unterlage_ausblenden);
    let name = app.projekt().unwrap().projekt.name.clone();
    assert_eq!(
        app.einstellungen.ansicht[&name].unterlage_ausblenden,
        Some(false)
    );
    // Neue App mit denselben Einstellungen: aus gemerkt.
    let datei = a.path().join("einstellungen.json");
    let mut neu = App::mit_einstellungen(Some(datei));
    neu.projekt_laden_sofort(&daten, &arbeit);
    assert!(!neu.projekt().unwrap().unterlage_ausblenden);
    drop(d);
}

#[test]
fn ohne_flaeche_ganzes_foto() {
    let (_d, _a, mut app, _, arbeit) = app_mit_dickert();
    blatt_foto(&arbeit.join("_bilder/VI/SAM_9001.jpg"), 0.15);
    // Beim Öffnen läuft die Berechnung im Hintergrund; bis dahin ist nichts überdeckt.
    let t = app.update(Message::SeiteOeffnen(SAM_9001.into()));
    ausfuehren(&mut app, t);
    senden(&mut app, Message::FotoFeld(Size::new(700.0, 760.0)));
    offen_mut(&mut app).flaeche = None;
    assert!(offen(&app).flaeche_sichtbar().is_none());
    senden(&mut app, Message::FotoEinpassen);
    let a = offen(&app).ansicht;
    let ganz = FotoAnsicht::einpassen(
        offen(&app).bildgroesse().unwrap(),
        Size::new(700.0, 760.0),
        Some(0.13),
    );
    assert_eq!(a, ganz, "ohne Fläche das ganze Foto");
    // Kommt die Fläche, passt die noch unberührte Ansicht von selbst auf das Blatt.
    let (tab, rel) = (app.projekt().unwrap().id, SAM_9001.to_string());
    senden(
        &mut app,
        Message::FlaecheBerechnet {
            tab,
            rel,
            drehung: 0,
            ergebnis: Ok([0.2, 0.1, 0.8, 0.9]),
        },
    );
    assert!(offen(&app).ansicht.s > a.s);
    assert_eq!(offen(&app).flaeche, Some([0.2, 0.1, 0.8, 0.9]));
}

#[test]
fn fehler_zeigt_ganzes_foto_mit_meldung() {
    let (_d, _a, mut app, _) = mit_blatt(0.15);
    let (tab, rel) = (app.projekt().unwrap().id, SAM_9001.to_string());
    senden(
        &mut app,
        Message::FlaecheBerechnet {
            tab,
            rel,
            drehung: 0,
            ergebnis: Err("Zeit abgelaufen".into()),
        },
    );
    assert!(offen(&app).flaeche_sichtbar().is_none());
    senden(&mut app, Message::FotoEinpassen);
    let m = app.meldung.clone().expect("Meldung");
    assert!(m.fehler && m.text.contains("Zeit abgelaufen"), "{}", m.text);
    let (text, nachricht) = m.aktion.expect("erneut versuchen");
    assert_eq!(text, "Erneut versuchen");
    assert!(matches!(nachricht, Message::FlaecheErneut(t) if t == tab));
    // „Erneut versuchen“ rechnet wirklich neu.
    senden(&mut app, nachricht);
    assert!(offen(&app).flaeche.is_some());
    // Ergebnis einer anderen Seite oder eines geschlossenen Tabs wird verworfen.
    let n = nachrichten(app.update(Message::FlaecheBerechnet {
        tab: tab + 99,
        rel: "x".into(),
        drehung: 0,
        ergebnis: Err("egal".into()),
    }));
    assert!(n.is_empty());
}

#[test]
fn zwischenspeicher_neu_bei_neuerer_arbeitskopie() {
    let (_d, _a, app, arbeit) = mit_blatt(0.15);
    let p = &app.projekt().unwrap().projekt;
    let s = &offen(&app).seite;
    let kopie = arbeitskopie_pfad(p, s).unwrap();
    let cache = arbeit.join("_bilder/seitenflaeche.json");
    assert!(cache.is_file(), "Zwischenspeicher geschrieben");
    let vorher = std::fs::read(&kopie).unwrap();

    let a = seitenflaeche_der_seite(p, s).unwrap();
    assert!(a[0] > 0.1 && a[0] < 0.2, "{a:?}");
    // Ein Eintrag mit demselben Stand gilt, auch wenn er (hier von Hand) anders lautet;
    // fremde Schlüssel bleiben erhalten.
    let mut j: serde_json::Value = serde_json::from_slice(&std::fs::read(&cache).unwrap()).unwrap();
    let obj = j.as_object_mut().unwrap();
    assert_eq!(obj.len(), 1);
    let schluessel = obj.keys().next().unwrap().clone();
    obj[&schluessel]["kasten"] = serde_json::json!([0.05, 0.05, 0.95, 0.95]);
    obj.insert(
        "fremd.jpg".into(),
        serde_json::json!({"kasten": [0, 0, 1, 1], "stand": 1}),
    );
    std::fs::write(&cache, serde_json::to_vec(&j).unwrap()).unwrap();
    assert_eq!(
        seitenflaeche_der_seite(p, s).unwrap(),
        [0.05, 0.05, 0.95, 0.95]
    );

    // Neuere Arbeitskopie: neu gerechnet, Eintrag ersetzt, Fremdes bleibt.
    blatt_foto(&kopie, 0.3);
    let f = std::fs::File::options().write(true).open(&kopie).unwrap();
    f.set_modified(SystemTime::now() + Duration::from_secs(120))
        .unwrap();
    drop(f);
    let b = seitenflaeche_der_seite(p, s).unwrap();
    assert!(b[0] > 0.25 && b[0] < 0.35, "{b:?}");
    let j: serde_json::Value = serde_json::from_slice(&std::fs::read(&cache).unwrap()).unwrap();
    assert!(j.get("fremd.jpg").is_some(), "unbekannte Schlüssel bleiben");
    assert_ne!(
        j[&schluessel]["kasten"],
        serde_json::json!([0.05, 0.05, 0.95, 0.95])
    );

    // Ein Eintrag einer älteren Erkennung (ohne `fassung`, vor Task 25m) gilt nicht mehr.
    let mut j: serde_json::Value = serde_json::from_slice(&std::fs::read(&cache).unwrap()).unwrap();
    j[&schluessel]["kasten"] = serde_json::json!([0.05, 0.05, 0.95, 0.95]);
    j[&schluessel].as_object_mut().unwrap().remove("fassung");
    std::fs::write(&cache, serde_json::to_vec(&j).unwrap()).unwrap();
    let neu = seitenflaeche_der_seite(p, s).unwrap();
    assert!((neu[0] - b[0]).abs() < 1e-9, "{neu:?}");

    // Kaputter Zwischenspeicher: ignoriert und neu geschrieben.
    std::fs::write(&cache, b"{kaputt").unwrap();
    let c = seitenflaeche_der_seite(p, s).unwrap();
    assert!((c[0] - b[0]).abs() < 1e-9);
    serde_json::from_slice::<serde_json::Value>(&std::fs::read(&cache).unwrap()).unwrap();
    assert_ne!(
        vorher,
        std::fs::read(&kopie).unwrap(),
        "Test hat die Kopie ersetzt"
    );
}

/// Bildschirmfoto der Prüfen-Ansicht mit ausgeblendeter Unterlage:
/// `cargo test -p lesepult-app --test foto_seitenflaeche -- --ignored`
#[test]
#[ignore]
fn bildschirmfoto_unterlage() {
    let (_d, _a, mut app, _) = mit_blatt(0.15);
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Pruefen));
    let ordner = std::path::PathBuf::from(
        std::env::var("BILD_AUS").unwrap_or_else(|_| "/tmp/bildschirmfotos".into()),
    );
    std::fs::create_dir_all(&ordner).unwrap();
    let mut u = ui(&app);
    // iced_wgpu zeichnet große Bilder erst im zweiten Bild (siehe tests/foto.rs).
    let _ = u.snapshot(&iced::Theme::Light).unwrap();
    std::thread::sleep(Duration::from_millis(500));
    let bild = u.snapshot(&iced::Theme::Light).unwrap();
    let _ = bild.matches_image(ordner.join("unterlage.png"));
}
