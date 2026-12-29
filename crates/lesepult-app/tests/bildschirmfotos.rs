//! Bildschirmfotos aller Ansichten zum Vergleich mit den Entwürfen (Werkzeug ohne
//! Prüfungen, Ruling R8; wie in house-history).
//! Von Hand: `cargo test -p lesepult-app --test bildschirmfotos -- --ignored`
//! Ausgabe: `target/bildschirmfotos/*.png` (1440×900 Punkte, doppelt aufgelöst).
//! Mit `LESEPULT_ENGLISCH=1` davor: auf Englisch, nach `target/bildschirmfotos-en/`.
//!
//! Alle Seiten sind erfunden (Testdaten aus `lesepult-kern/tests/daten`, Namen wie in
//! `FORMAT.md`), die Fotos werden hier gezeichnet; alles liegt unter `tempfile`.

mod gemeinsam;
#[path = "../../lesepult-kern/tests/aufbereiten_hilfe/mod.rs"]
mod hilfe;

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gemeinsam::{ausfuehren, dickert, leere_app, leumundsbuch, senden};
use gestalt::stil;
use iced::Theme;
use iced_test::simulator::Simulator;
use lesepult_app::app::{App, Menue, Message, Workspace};
use lesepult_app::felder_werkzeug::FeldNachricht;
use lesepult_app::inspektor::InspektorNachricht;
use lesepult_app::speicherdienst::SpeicherStatus;
use lesepult_app::spiegelseite::SpiegelNachricht;
use lesepult_kern::nachschlagen::{Ebene, Nachschlag, speichern};
use lesepult_kern::schreibmarke::Marke;
use serde_json::{Value, json};

fn englisch() -> bool {
    std::env::var_os("LESEPULT_ENGLISCH").is_some()
}

fn ordner() -> PathBuf {
    let name = if englisch() {
        "bildschirmfotos-en"
    } else {
        "bildschirmfotos"
    };
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(name)
}

fn simulator(app: &App, groesse: (f32, f32)) -> Simulator<'_, Message> {
    let settings = iced::Settings {
        fonts: stil::SCHRIFTEN.iter().map(|f| Cow::Borrowed(*f)).collect(),
        default_font: stil::SANS,
        antialiasing: true,
        ..Default::default()
    };
    Simulator::with_size(settings, groesse, app.view())
}

/// Bildschirmfoto `name`. Vorher darf die Ansicht sich einrichten: Die Felder melden
/// beim ersten Zeichnen ihre Größe (Foto, Spiegelseite, Liste), erst dann wird
/// eingepasst; diese Nachrichten gehen an die App, bis keine mehr kommen.
fn foto(app: &mut App, name: &str) {
    foto_bei(app, name, gemeinsam::FENSTER);
}

/// Wie [`foto`] in einem Fenster dieser Größe.
fn foto_bei(app: &mut App, name: &str, groesse: (f32, f32)) {
    if englisch() {
        sprache::setzen(sprache::Sprache::Englisch);
    }
    senden(app, Message::FensterGroesse(groesse.into()));
    for _ in 0..5 {
        let neu: Vec<Message> = {
            let mut ui = simulator(app, groesse);
            let _ = ui.snapshot(&Theme::Light);
            ui.into_messages().collect()
        };
        if neu.is_empty() {
            break;
        }
        for m in neu {
            senden(app, m);
        }
    }
    let mut ui = simulator(app, groesse);
    // Bilder über 2 MiB lädt iced_wgpu im Hintergrund hoch und zeichnet sie erst im
    // nächsten Bild (Task 21): darum zwei Aufnahmen, die zweite zählt.
    let _ = ui.snapshot(&Theme::Light);
    let bild = ui.snapshot(&Theme::Light).unwrap();
    std::fs::create_dir_all(ordner()).unwrap();
    for eintrag in std::fs::read_dir(ordner()).into_iter().flatten().flatten() {
        if eintrag.file_name().to_string_lossy().starts_with(name) {
            let _ = std::fs::remove_file(eintrag.path());
        }
    }
    let _ = bild.matches_image(ordner().join(name));
}

/// Kleiner fester Zufall (keine Abhängigkeit, jedes Mal dasselbe Bild).
struct Zufall(u64);

impl Zufall {
    fn naechste(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 33) as f64) / f64::from(u32::MAX >> 1)
    }
}

/// Zeichnet ein Testfoto, das wie eine beschriebene Seite aussieht: Papier mit Rand und
/// je Zeile „Wörter“ aus Tintenschleifen an ihrer Höhe `y` (von `x0` bis `x1`, sonst
/// 8–88 % der Breite). Nie ein echtes Foto.
fn blatt(pfad: &Path, seite: &Value, breite: u32, hoehe: u32) {
    std::fs::create_dir_all(pfad.parent().unwrap()).unwrap();
    let mut bild = image::RgbImage::from_fn(breite, hoehe, |x, y| {
        let rand = x < 18 || y < 18 || x > breite - 18 || y > hoehe - 18;
        if rand {
            image::Rgb([92, 84, 72])
        } else {
            let k = ((x / 7 + y / 11) % 5) as u8;
            image::Rgb([236 - k, 228 - k, 210 - k])
        }
    });
    let mut z = Zufall(u64::from(breite) * 31 + u64::from(hoehe));
    let w = f64::from(breite);
    let h = f64::from(hoehe);
    let leer = Vec::new();
    for zeile in seite["zeilen"].as_array().unwrap_or(&leer) {
        let Some(y) = zeile["y"].as_f64() else {
            continue;
        };
        let text = zeile["text"].as_str().unwrap_or("");
        if text.trim().is_empty() {
            continue;
        }
        let x0 = zeile["x0"].as_f64().unwrap_or(0.08);
        let x1 = zeile["x1"]
            .as_f64()
            .unwrap_or((0.08 + text.chars().count() as f64 * 0.014).min(0.9));
        let gx = y * h;
        let gross = h * 0.011;
        let mut x = x0 * w;
        while x < x1 * w {
            let laenge = (0.03 + z.naechste() * 0.07) * w;
            let ende = (x + laenge).min(x1 * w);
            let mut t = x;
            while t < ende {
                let phase = (t - x) / (gross * 0.55);
                let yy =
                    gx - gross * (0.5 + 0.5 * phase.sin()) * (0.6 + 0.4 * (phase * 0.37).cos());
                for d in 0..3 {
                    let px = t as i64;
                    let py = yy as i64 + d;
                    if px >= 0 && py >= 0 && (px as u32) < breite && (py as u32) < hoehe {
                        bild.put_pixel(px as u32, py as u32, image::Rgb([48, 40, 34]));
                    }
                }
                t += 0.5;
            }
            x = ende + (0.012 + z.naechste() * 0.01) * w;
        }
    }
    bild.save_with_format(pfad, image::ImageFormat::Jpeg)
        .unwrap();
}

/// Öffnet das Projekt `daten` (Arbeitsordner `arbeit`) und startet seine Zusätze und
/// das Nachschlagewerk, wie beim Öffnen über den Dialog.
fn oeffnen(app: &mut App, daten: &Path, arbeit: &Path) {
    app.projekt_laden_sofort(daten, arbeit);
    assert_eq!(app.tabs.len(), 2, "Projekt geöffnet: {:?}", app.meldung);
    let t = app.projekt_mut().unwrap().zusaetze_starten();
    ausfuehren(app, t);
    let e = app.einstellungen.clone();
    let t = lesepult_app::nachschlagen::starten(app.projekt_mut().unwrap(), &e, None);
    ausfuehren(app, t);
}

fn lesen(pfad: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(pfad).unwrap()).unwrap()
}

/// Fotos für alle Seiten der Dickert-Kopie (Arbeitskopien unter `arbeit/_bilder`).
fn dickert_fotos(daten: &Path, arbeit: &Path) {
    for rel in ["VI/SAM_9001", "VI/SAM_9002", "VII/SAM_9010"] {
        let seite = lesen(&daten.join(format!("{rel}.json")));
        blatt(
            &arbeit.join(format!("_bilder/{rel}.jpg")),
            &seite,
            1000,
            1500,
        );
    }
}

/// Erfundene Seite mit zwei Textfeldern (links Name, rechts Bemerkung) und Zeilen mit
/// Lage, für die Spiegelseite.
fn feldseite() -> Value {
    json!({
        "bild": "SAM_9004.JPG",
        "arbeitskopie": "_bilder/VI/SAM_9004.jpg",
        "seite_kopf": "Taufen März 1878",
        "felder": [
            {"id": "f-kopf", "kasten": [0.08, 0.06, 0.92, 0.12]},
            {"id": "f-links", "kasten": [0.08, 0.14, 0.6, 0.62]},
            {"id": "f-rechts", "kasten": [0.62, 0.14, 0.92, 0.62]}
        ],
        "zeilen": [
            {"n": 1, "y": 0.1, "x0": 0.3, "x1": 0.7, "text": "Taufen im März 1878", "feld": "f-kopf"},
            {"n": 2, "y": 0.2, "x0": 0.1, "x1": 0.55, "text": "Anna Muster, Tochter des", "feld": "f-links"},
            {"n": 3, "y": 0.25, "x0": 0.1, "x1": 0.52, "text": "Georg Beispiel, Bauer", "feld": "f-links"},
            {"n": 4, "y": 0.3, "x0": 0.1, "x1": 0.5, "text": "und der Maria Probe", "feld": "f-links"},
            {"n": 5, "y": 0.2, "x0": 0.64, "x1": 0.88, "text": "geb. 3. März", "feld": "f-rechts"},
            {"n": 6, "y": 0.25, "x0": 0.64, "x1": 0.86, "text": "Haus Nr. 12", "feld": "f-rechts"},
            {"n": 7, "y": 0.4, "x0": 0.1, "x1": 0.56, "text": "Josef Erfunden, Häcker", "feld": "f-links"},
            {"n": 8, "y": 0.45, "x0": 0.1, "x1": 0.5, "text": "Sohn des Johann", "feld": "f-links"},
            {"n": 9, "y": 0.5, "x0": 0.1, "x1": 0.4, "text": "", "feld": "f-links"},
            {"n": 10, "y": 0.3, "x0": 0.64, "x1": 0.86, "text": "ev. getauft", "feld": "f-rechts"}
        ]
    })
}

/// Projekt „Kirchenbuch“ für die Fundstellen: dieselbe unsichere Stelle auf drei
/// erfundenen Seiten.
fn kirchenbuch(wurzel: &Path) -> (PathBuf, PathBuf) {
    let daten = wurzel.join("Kirchenbuch");
    let arbeit = wurzel.join("arbeit-kirchenbuch");
    std::fs::create_dir_all(&daten).unwrap();
    std::fs::write(
        daten.join("projekt.json"),
        json!({"titel": "Kirchenbuch", "muster": "frei", "zusaetze": []}).to_string(),
    )
    .unwrap();
    let seite = |name: &str, zeilen: Value| {
        json!({
            "bild": format!("{name}.JPG"),
            "arbeitskopie": format!("_bilder/{name}.jpg"),
            "seite_kopf": format!("Taufen, Blatt {name}"),
            "zeilen": zeilen
        })
    };
    let a = seite(
        "A",
        json!([
            {"n": 1, "y": 0.2, "x0": 0.1, "x1": 0.62, "text": "Anna [?Treudlein] Muster", "unsicher": [
                {"stelle": "[?Treudlein]", "x": 0.3, "lesarten": ["Treudlein", "Träudlein"],
                 "zeichen": null, "grund": "e oder ä"}]},
            {"n": 2, "y": 0.245, "x0": 0.1, "x1": 0.6, "text": "Georg Beispiel, Bauer"},
            {"n": 3, "y": 0.29, "x0": 0.1, "x1": 0.62, "text": "Johann Muster, Häcker"},
            {"n": 4, "y": 0.335, "x0": 0.1, "x1": 0.7, "text": "Tochter des Peter Probe"}
        ]),
    );
    let b = seite(
        "B",
        json!([
            {"n": 1, "y": 0.2, "x0": 0.1, "x1": 0.65, "text": "Maria [?Treudlein] Beispiel", "unsicher": [
                {"stelle": "[?Treudlein]", "x": 0.3, "lesarten": ["Treudlein", "Trendlein"],
                 "zeichen": null, "grund": "u oder n"}]},
            {"n": 2, "y": 0.245, "x0": 0.1, "x1": 0.55, "text": "Kind des Peter Probe"},
            {"n": 3, "y": 0.29, "x0": 0.1, "x1": 0.62, "text": "Eva [?Treudlein] Erfunden", "unsicher": [
                {"stelle": "[?Treudlein]", "x": 0.25, "lesarten": ["Treudlein"],
                 "zeichen": null, "grund": ""}]}
        ]),
    );
    let c = seite(
        "C",
        json!([
            {"n": 1, "y": 0.25, "x0": 0.1, "x1": 0.6, "text": "Josef [?Treudlein] Muster", "unsicher": [
                {"stelle": "[?Treudlein]", "x": 0.3, "lesarten": ["Treudlein"],
                 "zeichen": null, "grund": "Schleife unklar"}]}
        ]),
    );
    for (name, s) in [("A", a), ("B", b), ("C", c)] {
        std::fs::write(daten.join(format!("{name}.json")), s.to_string()).unwrap();
        blatt(&arbeit.join(format!("_bilder/{name}.jpg")), &s, 900, 1200);
    }
    (daten, arbeit)
}

fn eintrag(id: &str, stichwort: &str, art: &str, bedeutung: &str) -> Nachschlag {
    Nachschlag {
        id: id.into(),
        stichwort: stichwort.into(),
        art: art.into(),
        bedeutung: bedeutung.into(),
        geaendert: "2026-12-01".into(),
        ..Nachschlag::default()
    }
}

#[test]
#[ignore]
fn bildschirmfotos() {
    // 01: Start ohne Projekt.
    {
        let (_a, mut app) = leere_app();
        foto(&mut app, "01-start");
    }

    // 02, 04, 05, 08–11, 13: Dickert-Kopie mit gezeichneten Fotos.
    {
        let (d, daten, arbeit) = dickert();
        dickert_fotos(&daten, &arbeit);
        // Nachschlagewerk: Projekt-Ebene und „Alle Projekte“.
        let alle = d.path().join("Nachschlagewerk");
        for (wurzel, liste) in [
            (
                daten.join("_nachschlagen"),
                vec![
                    eintrag("n-0000000a", "dto", "abkuerzung", "dito, ebenso"),
                    eintrag("n-0000000b", "Pfarrhof", "ausdruck", "Haus des Pfarrers"),
                    eintrag("n-0000000c", "unehel.", "abkuerzung", "unehelich"),
                ],
            ),
            (
                alle.clone(),
                vec![
                    eintrag("n-0000000d", "obiit", "ausdruck", "ist gestorben (lat.)"),
                    eintrag("n-0000000e", "Kd", "abkuerzung", "Kind"),
                ],
            ),
        ] {
            for n in &liste {
                speichern(&wurzel, n, None, "20261218-101500").unwrap();
            }
        }
        let (_a, mut app) = leere_app();
        app.einstellungen.nachschlagewerk = Some(alle.clone());
        oeffnen(&mut app, &daten, &arbeit);
        senden(&mut app, Message::SeiteWaehlen("VI/SAM_9001.json".into()));
        senden(&mut app, Message::SeitenKarten(true));
        foto(&mut app, "02-seiten-dickert");
        // „Datei“ über dem Projekt: Übersicht mit dem Umfang.
        senden(&mut app, Message::DateiAnsicht);
        foto(&mut app, "03-datei");
        senden(&mut app, Message::ZurueckZumProjekt);

        // 04: Prüfen mit Spiegelseite, eine unsichere Stelle gewählt.
        senden(&mut app, Message::WorkspaceWaehlen(Workspace::Pruefen));
        senden(&mut app, Message::SeiteOeffnen("VI/SAM_9001.json".into()));
        senden(&mut app, Message::FotoEinpassen);
        senden(&mut app, Message::NaechsteStelle);
        foto(&mut app, "04-pruefen");

        // 05: Zeile bearbeiten mit der Kontextleiste.
        senden(&mut app, Message::Bearbeiten(2));
        foto(&mut app, "05-pruefen-kontextleiste");
        senden(&mut app, Message::EditorAbbrechen);

        // 10: Nachschlagen.
        senden(&mut app, Message::NachschlagenZeigen);
        foto(&mut app, "10-nachschlagen");

        // 13: Werkzeug „Felder“ mit „Zuschnitt …“.
        senden(&mut app, Message::Feld(FeldNachricht::Umschalten));
        senden(&mut app, Message::Lupe(0.8));
        senden(&mut app, Message::Feld(FeldNachricht::ZuschnittBeginnen));
        senden(
            &mut app,
            Message::Feld(FeldNachricht::ZuschnittGezogen([0.04, 0.05, 0.96, 0.95])),
        );
        foto(&mut app, "13-felder-zuschnitt");
        senden(&mut app, Message::Feld(FeldNachricht::ZuschnittAbbrechen));
        senden(&mut app, Message::Feld(FeldNachricht::Umschalten));
        senden(&mut app, Message::FotoEinpassen);

        // 09: Einstellungen.
        senden(&mut app, Message::EinstellungenZeigen);
        foto(&mut app, "09-einstellungen");
        senden(&mut app, Message::EinstellungenSchliessen);

        // 11: Export.
        senden(&mut app, Message::ExportZeigen);
        foto(&mut app, "11-export");
        senden(&mut app, Message::ExportSchliessen);

        // 08: Konflikt – die Seite wurde anderswo geändert, während sie hier offen ist.
        let t0 = Instant::now();
        app.uhr.stellen(t0, "2026-12-04T14:02:05");
        senden(&mut app, Message::FotoSpalte(0.3));
        let datei = daten.join("VI/SAM_9001.json");
        let mut fremd = lesen(&datei);
        fremd["seite_kopf"] = json!("Taufen Februar 1878");
        std::fs::write(&datei, serde_json::to_string_pretty(&fremd).unwrap()).unwrap();
        senden(&mut app, Message::Takt(t0 + Duration::from_secs(2)));
        foto(&mut app, "08-konflikt");
    }

    // 03, 06: Leumundsbuch (freies Projekt), 06 auf einer leeren Seite.
    {
        let d = tempfile::tempdir().unwrap();
        let daten = leumundsbuch(d.path(), false);
        let arbeit = d.path().join("arbeit");
        for nr in 4588..=4612 {
            let rel = format!("Heft 1/DSC0{nr}");
            let mut seite = lesen(&daten.join(format!("{rel}.json")));
            seite["arbeitskopie"] = json!(format!("_bilder/DSC0{nr}.jpg"));
            seite["zeilen"][0]["y"] = json!(0.2);
            seite["zeilen"][1]["y"] = json!(0.245);
            // Das Foto ist beschrieben, auch wenn die Seite (DSC04590) noch leer ist.
            let mut foto = seite.clone();
            for i in 3..=14 {
                foto["zeilen"].as_array_mut().unwrap().push(
                    json!({"y": 0.2 + 0.045 * f64::from(i - 1), "text": "Zeile mit Schrift"}),
                );
            }
            blatt(
                &arbeit.join(format!("_bilder/DSC0{nr}.jpg")),
                &foto,
                900,
                1300,
            );
            if nr == 4590 {
                seite["zeilen"] = json!([]);
            }
            std::fs::write(daten.join(format!("{rel}.json")), seite.to_string()).unwrap();
        }
        let (_a, mut app) = leere_app();
        oeffnen(&mut app, &daten, &arbeit);
        senden(
            &mut app,
            Message::SeiteWaehlen("Heft 1/DSC04588.json".into()),
        );
        foto(&mut app, "03-seiten-leumund");
        senden(&mut app, Message::WorkspaceWaehlen(Workspace::Abschreiben));
        senden(
            &mut app,
            Message::SeiteOeffnen("Heft 1/DSC04590.json".into()),
        );
        foto(&mut app, "06-abschreiben");
    }

    // 07: Fundstellen nach dem Übernehmen einer Lesart.
    {
        let d = tempfile::tempdir().unwrap();
        let (daten, arbeit) = kirchenbuch(d.path());
        let (_a, mut app) = leere_app();
        oeffnen(&mut app, &daten, &arbeit);
        senden(&mut app, Message::WorkspaceWaehlen(Workspace::Pruefen));
        senden(&mut app, Message::SeiteOeffnen("A.json".into()));
        senden(&mut app, Message::FotoEinpassen);
        senden(&mut app, Message::ZeileWaehlen(Some(0)));
        senden(
            &mut app,
            Message::Inspektor(InspektorNachricht::StelleWaehlen(0)),
        );
        senden(
            &mut app,
            Message::Inspektor(InspektorNachricht::LesartUebernehmen(1)),
        );
        foto(&mut app, "07-fundstellen");
    }

    // 12: Spiegelseite mit Feldern neben dem gezeichneten Foto.
    {
        let (_d, daten, arbeit) = dickert();
        dickert_fotos(&daten, &arbeit);
        let seite = feldseite();
        std::fs::write(daten.join("VI/SAM_9004.json"), seite.to_string()).unwrap();
        blatt(&arbeit.join("_bilder/VI/SAM_9004.jpg"), &seite, 1000, 1500);
        let (_a, mut app) = leere_app();
        oeffnen(&mut app, &daten, &arbeit);
        senden(&mut app, Message::WorkspaceWaehlen(Workspace::Pruefen));
        senden(&mut app, Message::SeiteOeffnen("VI/SAM_9004.json".into()));
        senden(&mut app, Message::FotoEinpassen);
        senden(&mut app, Message::Spiegel(SpiegelNachricht::Hover(Some(2))));
        foto(&mut app, "12-spiegelseite");

        // 14–17: das Band (Task 25o) neben dem Entwurf „Variante A“: Ergebnisse der Suche
        // und die Auswahl „Ansicht“ offen, dann schmale Fenster und ein aktives Werkzeug.
        senden(&mut app, Message::Spiegel(SpiegelNachricht::Hover(None)));
        let mut n = eintrag("n-0000001a", "Beispiel", "name", "Familienname, Zellingen");
        n.belege = (1..=3)
            .map(|z| json!({"seite": "VI/SAM_9004.json", "zeile": z}))
            .collect();
        speichern(&daten.join("_nachschlagen"), &n, None, "20261218-101500").unwrap();
        senden(&mut app, Message::NachschlagenNeuLaden(Ebene::Projekt));
        senden(
            &mut app,
            Message::Spiegel(SpiegelNachricht::Doppelklick(Marke { zeile: 2, pos: 8 })),
        );
        for (breite, name) in [
            (1440.0, "14-band-1440"),
            (1280.0, "14-band-1280"),
            (1024.0, "14-band-1024"),
        ] {
            foto_bei(&mut app, name, (breite, 860.0));
        }
        // Die Titelzeile mit Status, im schmalen Fenster.
        let status = |app: &mut App, s: SpeicherStatus| {
            app.projekt_mut().unwrap().offen.as_mut().unwrap().speicher = s;
        };
        status(&mut app, SpeicherStatus::Gespeichert("14:02".into()));
        foto_bei(&mut app, "19-titel-gespeichert-1024", (1024.0, 860.0));
        status(
            &mut app,
            SpeicherStatus::Fehler {
                text: "Der Ordner antwortet nicht".into(),
                naechster_versuch: Instant::now(),
            },
        );
        foto_bei(&mut app, "19-titel-fehler-1024", (1024.0, 860.0));
        foto_bei(&mut app, "19-titel-fehler-800", (800.0, 860.0));
        status(&mut app, SpeicherStatus::Sauber);
        senden(&mut app, Message::Suche("Beispiel".into()));
        senden(&mut app, Message::SucheAbschicken);
        foto_bei(&mut app, "15-band-suche", (1440.0, 860.0));
        foto_bei(&mut app, "15-band-suche-1024", (1024.0, 860.0));
        senden(&mut app, Message::SucheSchliessen);
        senden(&mut app, Message::MenueUmschalten(Menue::AnsichtFuss));
        foto_bei(&mut app, "16-band-ansicht", (1440.0, 860.0));
        foto_bei(&mut app, "16-band-ansicht-1024", (1024.0, 860.0));
        senden(&mut app, Message::MenueUmschalten(Menue::Workspace));
        foto_bei(&mut app, "16-band-modus", (1440.0, 860.0));
        senden(&mut app, Message::MenueSchliessen);
        senden(&mut app, Message::Feld(FeldNachricht::RahmenModus));
        foto_bei(&mut app, "17-band-werkzeug", (1440.0, 860.0));
        senden(&mut app, Message::MenueSchliessen);
        senden(&mut app, Message::WorkspaceWaehlen(Workspace::Abschreiben));
        foto_bei(&mut app, "17-band-abschreiben-1024", (1024.0, 860.0));
        let gruppe = Menue::Gruppe(lesepult_app::band::GruppeArt::Felder);
        senden(&mut app, Message::MenueUmschalten(gruppe));
        foto_bei(&mut app, "17-band-560", (560.0, 860.0));
        senden(&mut app, Message::MenueSchliessen);

        // Der Tooltip „unterstrichen“ (nur beim Darüberfahren zu sehen).
        senden(
            &mut app,
            Message::FensterGroesse(iced::Size::new(1440.0, 860.0)),
        );
        let mut ui = simulator(&app, (1440.0, 860.0));
        let _ = ui.snapshot(&Theme::Light);
        let ort = ui
            .find(lesepult_app::band::knopf_id(if englisch() {
                "underlined"
            } else {
                "unterstrichen"
            }))
            .unwrap()
            .bounds()
            .center();
        gemeinsam::schweben(&mut ui, ort);
        let bild = ui.snapshot(&Theme::Light).unwrap();
        let ziel = ordner().join("18-band-tooltip-wgpu.png");
        let _ = std::fs::remove_file(&ziel);
        let _ = bild.matches_image(ordner().join("18-band-tooltip"));
    }
}

#[test]
#[ignore = "Werkzeug: zeichnet Bildschirmfotos"]
fn neues_projekt() {
    use lesepult_app::neu::NeuNachricht as N;
    use lesepult_app::weitergabe::WeitergabeNachricht as W;
    let (d, mut app) = leere_app();
    foto(&mut app, "neu-1-start");
    let fotos = d.path().join("Fotos");
    for i in 1..=6 {
        gemeinsam::testfoto(&fotos.join(format!("S{i}.jpg")), 600, 800, [235, 230, 215]);
    }
    std::fs::write(fotos.join("IMG_7.HEIC"), b"x").unwrap();
    std::fs::write(fotos.join("S8.jpg"), b"x").unwrap();
    senden(&mut app, Message::Neu(N::Zeigen));
    senden(&mut app, Message::Neu(N::FotosGewaehlt(Some(fotos))));
    senden(&mut app, Message::Neu(N::Name("Tagebuch 1899".into())));
    foto(&mut app, "neu-2-dialog");
    let t = app.update(Message::Neu(N::Anlegen));
    for m in gemeinsam::nachrichten(t) {
        let lauf = app.update(m);
        let _ = app.update(Message::Neu(N::Fortschritt(
            app.lauf.as_ref().unwrap().nr,
            3,
            7,
        )));
        foto(&mut app, "neu-3-lauf");
        ausfuehren(&mut app, lauf);
    }
    foto(&mut app, "neu-4-bericht");
    senden(&mut app, Message::Neu(N::BerichtSchliessen));
    foto(&mut app, "neu-5-seiten");
    senden(&mut app, Message::Weitergabe(W::Zeigen));
    foto(&mut app, "neu-6-weitergeben");
    let datei = d.path().join("Tagebuch.lesepult");
    senden(
        &mut app,
        Message::Weitergabe(W::ZielGewaehlt(Some(datei.clone()))),
    );
    senden(&mut app, Message::Neu(N::BerichtSchliessen));
    senden(&mut app, Message::Weitergabe(W::DateiGewaehlt(Some(datei))));
    foto(&mut app, "neu-7-einlesen");
}

/// Projekt für „Aufbereiten“, Namen wie im Entwurf (erfunden).
fn musterdorf(wurzel: &Path) -> (PathBuf, PathBuf) {
    let daten = wurzel.join("Musterdorf");
    let arbeit = wurzel.join("arbeit-musterdorf");
    std::fs::create_dir_all(&daten).unwrap();
    std::fs::write(
        daten.join("projekt.json"),
        json!({"titel": "Musterdorf, Kirchenbücher", "muster": "frei", "zusaetze": ["eintraege"]})
            .to_string(),
    )
    .unwrap();
    type E = (
        &'static str,
        &'static str,
        &'static str,
        &'static [(&'static str, &'static str, &'static str, &'static str)],
    );
    let seite = |rel: &str, stand: &str, eintraege: &[E]| {
        let mut zeilen = Vec::new();
        let mut liste = Vec::new();
        for (art, datum, haus, personen) in eintraege {
            let n = zeilen.len() + 1;
            for (i, (_, vor, name, beruf)) in personen.iter().enumerate() {
                let haus = if i == 0 { *haus } else { "" };
                let y = 0.08 + 0.045 * zeilen.len() as f64;
                let text = format!("{vor} {name} {beruf} {haus}").trim().to_owned();
                zeilen.push(json!({"n": zeilen.len() + 1, "y": y, "x0": 0.1, "text": text}));
            }
            let nummern: Vec<usize> = (n..=zeilen.len()).collect();
            let p: Vec<Value> = personen
                .iter()
                .map(|(rolle, vor, name, beruf)| {
                    json!({"rolle": rolle, "vorname": vor, "name": name, "beruf": beruf})
                })
                .collect();
            liste.push(json!({"art": art, "datum": datum, "hausnummer": haus,
                "zeilen": nummern, "personen": p}));
        }
        let v = json!({"arbeitskopie": format!("_bilder/{rel}.jpg"), "status": stand,
            "geprueft": stand == "geprueft",
            "zeilen": zeilen, "eintraege": liste});
        let pfad = daten.join(format!("{rel}.json"));
        std::fs::create_dir_all(pfad.parent().unwrap()).unwrap();
        std::fs::write(pfad, v.to_string()).unwrap();
        blatt(&arbeit.join(format!("_bilder/{rel}.jpg")), &v, 1000, 1400);
    };
    seite(
        "V/SAM_9001",
        "geprueft",
        &[
            (
                "Taufe",
                "1808-03-03",
                "114",
                &[
                    ("Vater", "Mich.", "Günther", "Müller"),
                    ("Mutter", "Eva", "Ahorner", ""),
                ],
            ),
            (
                "Taufe",
                "1808-03-19",
                "90",
                &[("Vater", "Mich.", "Beispiel", "Häcker")],
            ),
            (
                "Taufe",
                "1808-05-12",
                "12",
                &[("Vater", "Joh.", "Muster", "Bauer")],
            ),
            (
                "Taufe",
                "1808-07-02",
                "114",
                &[
                    ("Vater", "Jos.", "Muster", "Bauer"),
                    ("Mutter", "Barb.", "Ahorner", ""),
                ],
            ),
        ],
    );
    seite(
        "V/SAM_9002",
        "geprueft",
        &[
            (
                "Taufe",
                "1809-05-12",
                "114",
                &[("Vater", "Gg.", "[?Anderer]", "Bauer")],
            ),
            (
                "Taufe",
                "1809-05-30",
                "",
                &[
                    ("Vater", "Jos.", "Muster", "Bauer"),
                    ("Mutter", "Barb.", "Ahorner", ""),
                ],
            ),
            (
                "Taufe",
                "1809-06-08",
                "31",
                &[("Vater", "Joh.", "Beispiel", "Weber")],
            ),
        ],
    );
    seite(
        "V/SAM_9003",
        "geprueft",
        &[
            (
                "Tod",
                "1809-08-01",
                "7",
                &[("Verstorbener", "Joh.", "Ahorner", "Wagner")],
            ),
            (
                "Taufe",
                "1810-02-09",
                "12",
                &[("Vater", "Mart.", "Ahorner", "Wagner")],
            ),
        ],
    );
    seite(
        "V/SAM_9004",
        "bearbeitung",
        &[
            (
                "Tod",
                "1810-02-02",
                "87",
                &[("Verstorbener", "Hsgg.", "Muster", "Häcker")],
            ),
            (
                "Taufe",
                "1810-04-09",
                "23",
                &[("Vater", "Joh.", "Muster", "Schmied")],
            ),
        ],
    );
    seite(
        "VI/SAM_9010",
        "offen",
        &[(
            "Taufe",
            "1812-01-01",
            "5",
            &[("Vater", "Gg.", "Ahorner", "")],
        )],
    );
    (daten, arbeit)
}

/// Bereich „Aufbereiten“ neben den Bildern in `docs/superpowers/bilder/aufbereiten`.
#[test]
#[ignore = "Werkzeug: schreibt Bildschirmfotos"]
fn aufbereiten() {
    use lesepult_app::aufbereiten::abkuerzungen::KurzNachricht as K;
    use lesepult_app::aufbereiten::{Ansicht, AufbereitenNachricht as N};
    use lesepult_app::seitenleiste::LeisteNachricht as L;
    use lesepult_kern::aufbereiten::regelwerk::KurzArt;
    let d = tempfile::tempdir().unwrap();
    let (daten, arbeit) = musterdorf(d.path());
    // Eine unbekannte Abkürzung mit Vorschlag der KI und ein abgekürzter Beruf.
    let datei = daten.join("V/SAM_9004.json");
    let mut s: Value = serde_json::from_slice(&std::fs::read(&datei).unwrap()).unwrap();
    s["eintraege"][0]["id"] = json!("e-0a1b2c3d");
    s["eintraege"][0]["personen"][0]["beruf"] = json!("Häck.");
    std::fs::write(&datei, s.to_string()).unwrap();
    let datei = daten.join("_aufbereitung/vorschlaege/V/SAM_9004.json");
    std::fs::create_dir_all(datei.parent().unwrap()).unwrap();
    let ki = json!({"eintrag": "e-0a1b2c3d", "person": [0, "Verstorbener"], "feld": "vorname",
        "wert": "Hans Georg", "geschrieben": "Hsgg.",
        "grund": "„Hs.“ steht im selben Band oft für Hans, „gg.“ für Georg."});
    std::fs::write(datei, json!({"vorschlaege": [ki]}).to_string()).unwrap();
    let (_a, mut app) = leere_app();
    app.projekt_laden_sofort(&daten, &arbeit);
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Aufbereiten));
    let kurz = |k| Message::Aufbereiten(N::Kurz(k));
    let gross = (1626.0, 1068.0);
    senden(&mut app, Message::Leiste(L::Gruppe("V".into())));
    foto_bei(&mut app, "40-aufbereiten-abkuerzungen", gross);
    let hsgg = (KurzArt::Vorname, "Hsgg.".to_owned());
    senden(&mut app, kurz(K::Waehlen(hsgg)));
    foto_bei(&mut app, "41-aufbereiten-abkuerzung-ki", gross);
    let joh = (KurzArt::Vorname, "Joh.".to_owned());
    senden(&mut app, kurz(K::Festlegen(joh, "Johann".into())));
    let a = &app.projekt().unwrap().aufbereiten;
    let ort = a.kurz.auswahl().unwrap().stellen[2].person.clone();
    senden(&mut app, kurz(K::Stelle(ort, Some("Johannes".into()))));
    senden(&mut app, Message::MeldungSchliessen);
    foto_bei(&mut app, "41-aufbereiten-abkuerzung-festgelegt", gross);
    senden(&mut app, kurz(K::Neu));
    senden(&mut app, kurz(K::NeuKurz("Häck".into())));
    senden(&mut app, kurz(K::NeuArt(KurzArt::Beruf)));
    foto_bei(&mut app, "41-aufbereiten-abkuerzung-neu", gross);
    senden(&mut app, kurz(K::NeuAbbrechen));
    foto_bei(&mut app, "41-aufbereiten-abkuerzung-klein", (1100.0, 720.0));
    senden(&mut app, Message::Aufbereiten(N::Ansicht(Ansicht::Fehlt)));
    foto_bei(&mut app, "42-aufbereiten-fehlende-angaben", gross);
    let klein = (1100.0, 720.0);
    foto_bei(&mut app, "43-aufbereiten-klein", klein);
    senden(&mut app, Message::Leiste(L::Umschalten));
    foto_bei(&mut app, "44-aufbereiten-klein-leiste", klein);
    senden(&mut app, Message::SeiteOeffnen("V/SAM_9002.json".into()));
    senden(&mut app, Message::Leiste(L::Umschalten));
    foto_bei(&mut app, "45-pruefen-leiste", gross);
    senden(&mut app, Message::MenueUmschalten(Menue::Workspace));
    foto_bei(&mut app, "46-pruefen-bereichswahl", gross);
}

/// Vorschläge der KI, neben `3-eintraege-ki.png`.
#[test]
#[ignore = "Werkzeug: schreibt Bildschirmfotos"]
fn ki() {
    use lesepult_app::aufbereiten::{Ansicht, AufbereitenNachricht as N, Taste};
    use lesepult_app::inspektor::InspektorReiter;
    use lesepult_app::seitenleiste::LeisteNachricht as L;
    let d = tempfile::tempdir().unwrap();
    let (daten, arbeit) = musterdorf(d.path());
    let aendern = |rel: &str, f: &dyn Fn(&mut Value)| {
        let datei = daten.join(rel);
        let mut v: Value = serde_json::from_slice(&std::fs::read(&datei).unwrap()).unwrap();
        f(&mut v);
        std::fs::write(&datei, v.to_string()).unwrap();
    };
    aendern("projekt.json", &|p| p["muster"] = json!("dickert"));
    aendern("V/SAM_9004.json", &|s| {
        s["eintraege"][0]["id"] = json!("e-0a1b2c3d");
    });
    aendern("V/SAM_9002.json", &|s| {
        s["zeilen"][0]["unsicher"] = json!([{"stelle": "[?Anderer]", "lesarten": [],
            "ki_vorschlag": {"name": "Günter", "grund": "Der erste Buchstabe ist eher ein G als ein A."}}]);
        s["eintraege"][1]["id"] = json!("e-1b2c3d4e");
    });
    let vorschlagen = |rel: &str, v: Value| {
        let datei = daten.join("_aufbereitung/vorschlaege").join(rel);
        std::fs::create_dir_all(datei.parent().unwrap()).unwrap();
        std::fs::write(datei, json!({"vorschlaege": [v]}).to_string()).unwrap();
    };
    vorschlagen(
        "V/SAM_9004.json",
        json!({"eintrag": "e-0a1b2c3d", "person": [0, "Verstorbener"], "feld": "vorname", "wert": "Hans Georg",
            "grund": "„Hs.“ steht im selben Band oft für Hans, „gg.“ für Georg.", "geschrieben": "Hsgg."}),
    );
    vorschlagen(
        "V/SAM_9002.json",
        json!({"eintrag": "e-1b2c3d4e", "feld": "hausnummer", "wert": "114",
            "grund": "Dieselben Eltern stehen auf SAM_9001 in Haus 114.", "geschrieben": ""}),
    );
    let z = "Zählung 1796";
    let (_h, haus) = hilfe::projektdatei(&[
        (z, "114".into(), "Günter", "Brandkataster", Some(1801)),
        (z, "114".into(), "Günter", "Brandkataster", Some(1817)),
        (z, "114".into(), "Anders", "Häuserliste", Some(1808)),
    ]);
    let (_a, mut app) = leere_app();
    app.projekt_laden_sofort(&daten, &arbeit);
    let gross = (1626.0, 1068.0);
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Aufbereiten));
    senden(&mut app, Message::Leiste(L::Gruppe("V".into())));
    let ki_waehlen = |app: &mut lesepult_app::app::App, teil: &str| {
        for _ in 0..30 {
            let a = &app.projekt().unwrap().aufbereiten;
            let punkt = a.gewaehlt.as_ref().and_then(|g| g.punkt.clone());
            if punkt.is_some_and(|p| p.starts_with("ki:") && p.contains(teil)) {
                return;
            }
            senden(app, Message::Aufbereiten(N::Taste(Taste::Weiter)));
        }
        panic!("kein Vorschlag „{teil}“");
    };
    senden(&mut app, Message::Aufbereiten(N::Ansicht(Ansicht::Fehlt)));
    ki_waehlen(&mut app, "SAM_9002");
    foto_bei(&mut app, "57-aufbereiten-ki-haus", gross);
    let tab = app.projekt().unwrap().id;
    senden(&mut app, Message::SeiteOeffnen("V/SAM_9002.json".into()));
    let n = N::HausGewaehlt(tab, Some(haus));
    senden(&mut app, Message::Aufbereiten(n));
    senden(&mut app, Message::MeldungSchliessen);
    let o = app.projekt_mut().unwrap().offen.as_mut().unwrap();
    (o.auswahl, o.inspektor) = (Some(0), InspektorReiter::Unsicher);
    foto_bei(&mut app, "58-pruefen-ki-name", gross);
    senden(&mut app, Message::EinstellungenZeigen);
    senden(&mut app, Message::EinstellungenBereich(2));
    foto_bei(&mut app, "59-einstellungen-ki", gross);
}

/// Namenshilfe in „Prüfen“, neben `2-pruefen-namenshilfe.png`.
#[test]
#[ignore = "Werkzeug: schreibt Bildschirmfotos"]
fn namenshilfe() {
    use lesepult_app::aufbereiten::AufbereitenNachricht as N;
    use lesepult_app::inspektor::InspektorReiter;
    use lesepult_app::seitenleiste::LeisteNachricht as L;
    let d = tempfile::tempdir().unwrap();
    let (daten, arbeit) = musterdorf(d.path());
    let beschreibung = daten.join("projekt.json");
    let mut p: Value = serde_json::from_slice(&std::fs::read(&beschreibung).unwrap()).unwrap();
    p["muster"] = json!("dickert");
    std::fs::write(&beschreibung, p.to_string()).unwrap();
    let datei = daten.join("V/SAM_9002.json");
    let mut s: Value = serde_json::from_slice(&std::fs::read(&datei).unwrap()).unwrap();
    s["zeilen"][0]["unsicher"] = json!([{"stelle": "[?Anderer]", "lesarten": []}]);
    std::fs::write(&datei, s.to_string()).unwrap();
    let z = "Zählung 1796";
    let (_h, haus) = hilfe::projektdatei(&[
        (z, "114".into(), "Günter", "Brandkataster", Some(1801)),
        (z, "114".into(), "Günter", "Brandkataster", Some(1817)),
        (z, "114".into(), "Anders", "Häuserliste", Some(1808)),
    ]);
    let (_a, mut app) = leere_app();
    app.projekt_laden_sofort(&daten, &arbeit);
    let tab = app.projekt().unwrap().id;
    senden(&mut app, Message::SeiteOeffnen("V/SAM_9002.json".into()));
    senden(
        &mut app,
        Message::Aufbereiten(N::HausGewaehlt(tab, Some(haus))),
    );
    senden(&mut app, Message::MeldungSchliessen);
    senden(&mut app, Message::Leiste(L::Umschalten));
    senden(&mut app, Message::Leiste(L::Gruppe("V".into())));
    let o = app.projekt_mut().unwrap().offen.as_mut().unwrap();
    o.auswahl = Some(0);
    o.inspektor = InspektorReiter::Unsicher;
    foto_bei(&mut app, "47-pruefen-namenshilfe", (1626.0, 1068.0));
    senden(&mut app, Message::EinstellungenZeigen);
    senden(&mut app, Message::EinstellungenBereich(2));
    foto_bei(
        &mut app,
        "48-einstellungen-hausgeschichte",
        (1626.0, 1068.0),
    );
}

/// Ansicht „Personen“, neben `10-personen.png` und `11-gleicher-name.png`.
#[test]
#[ignore = "Werkzeug: schreibt Bildschirmfotos"]
fn personen() {
    use hilfe::Hp;
    use lesepult_app::aufbereiten::personen::PersonenNachricht as P;
    use lesepult_app::aufbereiten::{Ansicht, AufbereitenNachricht as N};
    use lesepult_kern::aufbereiten::vergleich::FallArt;
    let d = tempfile::tempdir().unwrap();
    let (daten, arbeit) = musterdorf(d.path());
    let taufe = |n: i64, datum: &str, haus: &str, v: [&str; 3], mutter: &str, kind: &str| {
        json!({"art": "Taufe", "datum": datum, "hausnummer": haus, "zeilen": [n], "personen": [
            {"rolle": "Vater", "vorname": v[0], "name": v[1], "beruf": v[2]},
            {"rolle": "Mutter", "vorname": mutter},
            {"rolle": "Täufling", "vorname": kind}]})
    };
    let mueller = ["Johann", "Muster", "Müller"];
    let schmied = ["Johann", "Muster", "Schmied"];
    let ahorner = ["Georg", "Ahorner", "Bauer"];
    for (seite, eintraege) in [
        (
            "9001",
            vec![
                taufe(1, "1806-02-01", "87", mueller, "Barbara", "Anna"),
                taufe(2, "1807-02-01", "23", schmied, "Margaretha", "Georg"),
                taufe(
                    4,
                    "1808-03-03",
                    "114",
                    ["Mich.", "Güntter", "Müller"],
                    "Eva",
                    "Kaspar",
                ),
            ],
        ),
        (
            "9002",
            vec![
                taufe(1, "1808-06-01", "87", mueller, "Barbara", "Peter"),
                taufe(2, "1809-02-01", "23", schmied, "Margaretha", "Maria"),
                taufe(3, "1809-05-01", "5", ahorner, "Anna", "Franz"),
                taufe(
                    4,
                    "1810-05-01",
                    "31",
                    ["Michael", "Beispiel", "Weber"],
                    "Eva",
                    "Paul",
                ),
            ],
        ),
        (
            "9004",
            vec![
                taufe(1, "1811-05-01", "5", ahorner, "Anna", "Paul"),
                taufe(
                    2,
                    "1811-07-09",
                    "114",
                    ["Michael", "Günter", "Müller"],
                    "Eva",
                    "Joseph",
                ),
                taufe(
                    3,
                    "1812-05-01",
                    "31",
                    ["Michael", "Beispiel", "Weber"],
                    "Ursula",
                    "Eva",
                ),
            ],
        ),
    ] {
        let datei = daten.join(format!("V/SAM_{seite}.json"));
        let mut s: Value = serde_json::from_slice(&std::fs::read(&datei).unwrap()).unwrap();
        s["eintraege"] = json!(eintraege);
        std::fs::write(&datei, s.to_string()).unwrap();
    }
    let z = "Zählung 1796";
    let hp = |vorname, name, beruf, genannt| Hp {
        vorname,
        name,
        beruf,
        genannt,
        ..Hp::default()
    };
    let (h, haus) = hilfe::hausgeschichte(
        &[
            hp(
                "Michael",
                "Günter",
                Some("Müller"),
                &[
                    (z, "114", "Brandkataster", (1801, 1817)),
                    (z, "114", "Steuerliste", (1810, 1810)),
                ],
            ),
            Hp {
                vater: Some(1),
                ..hp("Kaspar", "Günter", None, &[])
            },
            hp("Peter", "Muster", None, &[]),
            Hp {
                vater: Some(3),
                ..hp(
                    "Johann",
                    "Muster",
                    Some("Müller"),
                    &[(z, "87", "Brandkataster", (1801, 1817))],
                )
            },
            hp(
                "Johann",
                "Muster",
                Some("Schmied"),
                &[
                    (z, "23", "Brandkataster", (1805, 1817)),
                    (z, "23", "Steuerliste", (1810, 1810)),
                ],
            ),
        ],
        &[],
    );
    let datei = h.path().join("Musterdorf.hausgeschichte");
    std::fs::rename(haus, &datei).unwrap();
    let (_a, mut app) = leere_app();
    app.projekt_laden_sofort(&daten, &arbeit);
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Aufbereiten));
    let tab = app.projekt().unwrap().id;
    let n = |app: &mut App, n: N| senden(app, Message::Aufbereiten(n));
    n(&mut app, N::HausGewaehlt(tab, Some(datei)));
    n(&mut app, N::Ansicht(Ansicht::Personen));
    senden(&mut app, Message::MeldungSchliessen);
    let waehlen = |app: &mut App, art: FallArt, titel: &str| {
        let k = app.projekt().unwrap().aufbereiten.karten(art);
        let k = k.iter().find(|k| k.titel.starts_with(titel)).unwrap();
        let s = k.schluessel.clone();
        n(app, N::Person(P::Waehlen(s)));
    };
    let (gross, klein) = ((1626.0, 1068.0), (1024.0, 700.0));
    waehlen(&mut app, FallArt::Vergleichen, "Michael Gün");
    foto_bei(&mut app, "49-personen-vergleich", gross);
    foto_bei(&mut app, "50-personen-klein", klein);
    waehlen(&mut app, FallArt::Verschieden, "Johann Muster");
    foto_bei(&mut app, "51-personen-gleicher-name", gross);
    waehlen(&mut app, FallArt::Erledigt, "Johann Muster");
    foto_bei(&mut app, "52-personen-erledigt", gross);
    n(&mut app, N::Person(P::SelbstBeginnen));
    n(&mut app, N::Person(P::Suchen("mus".into())));
    foto_bei(&mut app, "53-personen-selbst", gross);
    use lesepult_app::aufbereiten::regeln::{RegelNachricht as R, Seite};
    n(&mut app, N::Person(P::WeissNicht));
    waehlen(&mut app, FallArt::Vergleichen, "Michael Gün");
    n(&mut app, N::Person(P::Regeln(R::Oeffnen)));
    n(
        &mut app,
        N::Person(P::Regeln(R::Waehlen(Seite::Hausgeschichte, 1))),
    );
    foto_bei(&mut app, "54-personen-regeln", gross);
    foto_bei(&mut app, "55-personen-regeln-klein", klein);
}

/// Übergabe an die Hausgeschichte, neben `5-uebergabe.png`.
#[test]
#[ignore = "Werkzeug: schreibt Bildschirmfotos"]
fn uebergabe() {
    use hilfe::Hp;
    use lesepult_app::aufbereiten::AufbereitenNachricht as N;
    use lesepult_app::aufbereiten::uebergeben::UebergabeNachricht as U;
    use lesepult_app::seitenleiste::LeisteNachricht as L;
    let d = tempfile::tempdir().unwrap();
    let (daten, arbeit) = musterdorf(d.path());
    let (h, haus) = hilfe::hausgeschichte(&[Hp::default()], &[]);
    drop(hilfe::auf_schema_6(&haus));
    let datei = h.path().join("Musterdorf.hausgeschichte");
    std::fs::rename(haus, &datei).unwrap();
    let (_a, mut app) = leere_app();
    app.uebergabe_ruhe = std::time::Duration::ZERO;
    app.projekt_laden_sofort(&daten, &arbeit);
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Aufbereiten));
    senden(&mut app, Message::Leiste(L::Gruppe("V".into())));
    let u = |app: &mut App, u: U| senden(app, Message::Aufbereiten(N::Uebergabe(u)));
    let (gross, klein) = ((1626.0, 1068.0), (1024.0, 700.0));
    u(&mut app, U::Oeffnen);
    foto_bei(&mut app, "60-uebergabe-einrichten", gross);
    let tab = app.projekt().unwrap().id;
    u(&mut app, U::HausGewaehlt(tab, Some(datei)));
    senden(&mut app, Message::MeldungSchliessen);
    foto_bei(&mut app, "61-uebergabe-automatisch", gross);
    foto_bei(&mut app, "62-uebergabe-klein", klein);
    u(&mut app, U::Abbrechen);

    // Ein Vater heißt nach der Übergabe anders.
    let rel = "V/SAM_9002.json";
    let mut v: Value = serde_json::from_slice(&std::fs::read(daten.join(rel)).unwrap()).unwrap();
    let p = &mut v["eintraege"][0]["personen"][0];
    (p["vorname"], p["name"]) = (json!("Paul"), json!("Probst"));
    std::fs::write(daten.join(rel), v.to_string()).unwrap();
    let seite = lesepult_kern::seite::Seite::aus_bytes(v.to_string().as_bytes()).unwrap();
    app.projekt_mut()
        .unwrap()
        .uebersicht_auffrischen(rel, &seite);
    senden(&mut app, Message::MeldungSchliessen);
    let a = &app.projekt().unwrap().aufbereiten;
    let (ort, punkt) = (a.zeilen().iter())
        .find_map(|z| {
            let p = z.punkte.iter();
            let p = p
                .map(|p| &p.schluessel)
                .find(|s| s.starts_with("nennung:"))?;
            Some((z.ort.clone(), p.clone()))
        })
        .unwrap();
    let punkt = Some(punkt);
    senden(&mut app, Message::Aufbereiten(N::Waehlen { ort, punkt }));
    foto_bei(&mut app, "63-uebergabe-frage", gross);
    foto_bei(&mut app, "64-uebergabe-leiste-klein", klein);
}

/// Eine Abschrift ohne Foto in allen drei Bereichen.
#[test]
#[ignore = "Werkzeug: schreibt Bildschirmfotos"]
fn ohne_foto() {
    let d = tempfile::tempdir().unwrap();
    let daten = d.path().join("Kataster");
    std::fs::create_dir_all(daten.join("Quelle")).unwrap();
    std::fs::write(
        daten.join("projekt.json"),
        json!({"titel": "Musterkataster", "muster": "frei", "zusaetze": ["eintraege"]}).to_string(),
    )
    .unwrap();
    let texte = [
        ("114", "Joh.", "Muster", "Häck."),
        ("31", "Mich.", "Beispiel", "Bauer"),
        ("7", "Joh.", "Ahorner", "Häck."),
        ("90", "Joh.", "Probe", "Weber"),
    ];
    let (mut zeilen, mut eintraege) = (Vec::new(), Vec::new());
    for ((haus, vor, name, beruf), n) in texte.into_iter().zip(1..) {
        let text = format!("{haus}\t{vor} {name}, {beruf}, Wohnhaus und Scheune, 400 fl.");
        zeilen.push(json!({"n": n, "text": text}));
        eintraege.push(
            json!({"id": format!("e-{n}"), "art": "Notiz", "datum": "1808",
            "hausnummer": haus, "zeilen": [n],
            "personen": [{"rolle": "Besitzer", "vorname": vor, "name": name, "beruf": beruf}]}),
        );
    }
    for n in 5..90 {
        let text = if n % 9 == 0 {
            "12\tAnna Muster, Witwe, ein zweistöckiges Wohnhaus samt Stallung, Scheune, Backofen und Hofraum am unteren Tor, dazu ein Garten hinter dem Haus, zusammen 1250 fl."
        } else {
            "40\tPeter Beispiel, Schneider, Wohnhaus, 300 fl."
        };
        zeilen.push(json!({"n": n, "text": text}));
    }
    let seite = json!({"seite_kopf": "Teil 1", "zeilen": zeilen, "eintraege": eintraege});
    std::fs::write(daten.join("Quelle/Teil 001.json"), seite.to_string()).unwrap();
    let (_a, mut app) = leere_app();
    app.projekt_laden_sofort(&daten, &d.path().join("arbeit"));
    let gross = (1626.0, 1068.0);
    senden(
        &mut app,
        Message::SeiteOeffnen("Quelle/Teil 001.json".into()),
    );
    foto_bei(&mut app, "50-ohne-foto-pruefen", gross);
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Abschreiben));
    foto_bei(&mut app, "51-ohne-foto-abschreiben", gross);
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Aufbereiten));
    foto_bei(&mut app, "52-ohne-foto-aufbereiten", gross);
    assert!(app.meldung.is_none(), "{:?}", app.meldung);
}

/// Reiter „Einträge“ in Prüfen: erst leer, dann mit einem Eintrag.
#[test]
#[ignore = "zeichnet Bildschirmfotos nach target/bildschirmfotos"]
fn eintraege() {
    use lesepult_app::inspektor::InspektorReiter;
    use lesepult_app::zusaetze::ZusatzNachricht;
    use lesepult_app::zusaetze::eintraege::{Nachricht as N, Ort};
    let feld = |e, f: &str, t: String| N::Wert(e, Ort::Eintrag, f.into(), t);
    let pfeld = |e, p, f: &str, t: String| N::Wert(e, Ort::Person(p), f.into(), t);
    use lesepult_kern::zusatz::ZusatzId;
    let d = tempfile::tempdir().unwrap();
    let (daten, arbeit) = kirchenbuch(d.path());
    std::fs::write(
        daten.join("projekt.json"),
        json!({"titel": "Kirchenbuch", "muster": "frei", "zusaetze": ["eintraege"]}).to_string(),
    )
    .unwrap();
    // Fließtext über mehrere Zeilen.
    let mut a = lesen(&daten.join("A.json"));
    a["zeilen"] = json!([
        {"n": 1, "y": 0.2, "x0": 0.1, "x1": 0.75, "text": "Den 4ten Jänner 1878 ist dem Georg Beispiel,"},
        {"n": 2, "y": 0.245, "x0": 0.1, "x1": 0.75, "text": "Bauer in No. 114, und der Anna geb. Muster"},
        {"n": 3, "y": 0.29, "x0": 0.1, "x1": 0.75, "text": "eine Tochter getauft worden. Pathin war"},
        {"n": 4, "y": 0.335, "x0": 0.1, "x1": 0.5, "text": "Eva Probe aus Musterdorf."}
    ]);
    std::fs::write(daten.join("A.json"), a.to_string()).unwrap();
    let (_a, mut app) = leere_app();
    oeffnen(&mut app, &daten, &arbeit);
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Pruefen));
    senden(&mut app, Message::SeiteOeffnen("A.json".into()));
    senden(&mut app, Message::ZeileWaehlen(Some(0)));
    let reiter = InspektorReiter::Zusatz(ZusatzId::Eintraege);
    senden(
        &mut app,
        Message::Inspektor(InspektorNachricht::Reiter(reiter)),
    );
    foto(&mut app, "60-eintraege-leer");
    let mut e = |n| senden(&mut app, Message::Zusatz(ZusatzNachricht::Eintraege(n)));
    e(N::Neu);
    e(N::Art(0, "Taufe".into()));
    e(feld(0, "datum", "1878-01-04".into()));
    e(feld(0, "hausnummer", "114".into()));
    e(feld(0, "zeilen", "1, 2, 3, 4".into()));
    let personen = [
        vec![
            ("rolle", "Vater"),
            ("vorname", "Georg"),
            ("name", "Beispiel"),
            ("beruf", "Bauer"),
        ],
        vec![("rolle", "Mutter"), ("vorname", "Anna"), ("name", "Muster")],
        vec![
            ("rolle", "Patin"),
            ("vorname", "Eva"),
            ("name", "Probe"),
            ("herkunft", "Musterdorf"),
        ],
    ];
    for (i, p) in personen.iter().enumerate() {
        if i > 0 {
            e(N::PersonNeu(0));
        }
        for (f, w) in p {
            e(pfeld(0, i, f, (*w).into()));
        }
    }
    let mut e = |n| senden(&mut app, Message::Zusatz(ZusatzNachricht::Eintraege(n)));
    e(N::Oeffnen(0, Some(1)));
    foto_bei(&mut app, "61-eintraege", (1440.0, 1100.0));

    // „Übernehmen als“ an einem markierten Wort.
    use lesepult_app::spiegelseite::{SpiegelNachricht as S, treffer::Klick};
    use lesepult_kern::schreibmarke::Marke;
    for (pos, erweitern) in [(14, false), (24, true)] {
        let klick = Klick::Marke {
            marke: Marke { zeile: 3, pos },
            stelle: None,
        };
        senden(&mut app, Message::Spiegel(S::Klick { klick, erweitern }));
    }
    let menue = S::Kontextmenue {
        ort: iced::Point::new(180.0, 330.0),
        marke: None,
    };
    senden(&mut app, Message::Spiegel(menue));
    foto(&mut app, "65-uebernehmen-menue");
    senden(&mut app, Message::Spiegel(S::UebernehmenAls(None)));
    foto(&mut app, "66-uebernehmen-als");
    senden(&mut app, Message::Spiegel(S::MenueZu));
    // Leeres Suchfeld: das Wort an der Schreibmarke; die rechte Spalte breiter gezogen.
    app.meldung = None;
    senden(&mut app, Message::SucheWort);
    foto(&mut app, "67-suche-wort");
    senden(&mut app, Message::SucheSchliessen);
    app.projekt_mut().unwrap().rechte_spalte = 500.0;
    foto(&mut app, "68-spalte-breit");
    app.projekt_mut().unwrap().rechte_spalte = 340.0;

    use lesepult_app::eintragsarten::{ArtenNachricht as A, Teil};
    let mut a = |n| senden(&mut app, Message::Eintragsarten(n));
    a(A::Oeffnen);
    a(A::Vorlage("Brandkataster".into()));
    foto(&mut app, "62-eintragsarten");
    let mut a = |n| senden(&mut app, Message::Eintragsarten(n));
    a(A::Waehlen(1));
    a(A::Weg(Teil::Art));
    a(A::Name(Teil::Rolle(0), String::new()));
    foto(&mut app, "63-eintragsarten-taufe");

    // Ein Eintrag mit eigener Art.
    let mut a = |n| senden(&mut app, Message::Eintragsarten(n));
    a(A::Abbrechen);
    a(A::Oeffnen);
    a(A::Vorlage("Brandkataster".into()));
    a(A::Speichern);
    let mut e = |n| senden(&mut app, Message::Zusatz(ZusatzNachricht::Eintraege(n)));
    e(N::LoeschenBestaetigt(0));
    e(N::Loeschen(0));
    e(N::LoeschenBestaetigt(0));
    e(N::Neu);
    e(feld(0, "datum", "1808".into()));
    e(feld(0, "hausnummer", "114".into()));
    e(pfeld(0, 0, "vorname", "Joh.".into()));
    e(pfeld(0, 0, "name", "Muster".into()));
    e(pfeld(0, 0, "beruf", "Häck.".into()));
    e(N::PersonNeu(0));
    e(pfeld(0, 1, "vorname", "Gg.".into()));
    e(pfeld(0, 1, "name", "Muster".into()));
    e(pfeld(0, 1, "folge", "danach".into()));
    for (i, (g, w)) in [("Wohnhaus", "400 fl."), ("Scheune", "150 fl.")]
        .into_iter()
        .enumerate()
    {
        e(N::ListeNeu(0, "l-gebaeude".into()));
        let z =
            |k: &str, w: &str| N::Wert(0, Ort::Zeile("l-gebaeude".into(), i), k.into(), w.into());
        e(z("f-gebaeude", g));
        e(z("f-anschlag", w));
    }
    foto(&mut app, "64-eintrag-brandkataster");
}

/// Seite ohne Foto anlegen, abschreiben (auch neben dem Browser im schmalen Fenster), Quelle
/// und Projekt ohne Fotos.
#[test]
#[ignore = "Werkzeug: schreibt Bildschirmfotos"]
fn ohne_foto_anlegen() {
    use lesepult_app::neu::NeuNachricht;
    use lesepult_app::ohne_foto::{Angabe, OhneFotoNachricht as N};
    let d = tempfile::tempdir().unwrap();
    let daten = d.path().join("Pfarrei Musterdorf");
    std::fs::create_dir_all(daten.join("Taufbuch 1790–1812")).unwrap();
    std::fs::write(
        daten.join("projekt.json"),
        json!({"titel": "Pfarrei Musterdorf", "muster": "frei"}).to_string(),
    )
    .unwrap();
    let zeilen: Vec<Value> = [
        "Den 4ten Jänner 1791 ist getauft worden",
        "Anna Maria, Tochter des Georg Beispiel,",
        "Häckers dahier, und der Eva geb. Muster.",
        "Pathin war Anna Probe von Beispielheim.",
    ]
    .iter()
    .zip(1..)
    .map(|(t, n)| json!({"n": n, "text": t}))
    .collect();
    let quelle = json!({"archiv": "Pfarrarchiv Musterdorf", "signatur": "KB 004-01",
        "link": "https://example.org/musterdorf/004-01/?pg=13"});
    std::fs::write(
        daten.join("Taufbuch 1790–1812/013.json"),
        json!({"zeilen": zeilen, "status": "offen", "fundort": quelle}).to_string(),
    )
    .unwrap();
    let (_a, mut app) = leere_app();
    senden(&mut app, Message::OeffnenGewaehlt(Some(daten)));
    foto(&mut app, "53-ohne-foto-uebersicht");
    senden(
        &mut app,
        Message::SeiteOeffnen("Taufbuch 1790–1812/013.json".into()),
    );
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Abschreiben));
    foto(&mut app, "54-ohne-foto-quelle");
    for breite in [640.0, 720.0, 800.0] {
        let name = format!("55-ohne-foto-schmal-{breite}");
        foto_bei(&mut app, &name, (breite, 900.0));
    }
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Seiten));
    foto_bei(&mut app, "56-schmal-uebersicht", (640.0, 900.0));
    foto_bei(&mut app, "56-mittel-uebersicht", (1000.0, 700.0));
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Pruefen));
    foto_bei(&mut app, "56-schmal-pruefen", (640.0, 900.0));
    senden(&mut app, Message::OhneFoto(N::Quelle));
    foto(&mut app, "57-ohne-foto-inspektor");
    foto_bei(&mut app, "57-ohne-foto-inspektor-schmal", (640.0, 900.0));
    senden(&mut app, Message::OhneFoto(N::Naechste));
    foto(&mut app, "58-ohne-foto-dialog");
    foto_bei(&mut app, "58-ohne-foto-dialog-schmal", (640.0, 900.0));
    senden(&mut app, Message::MenueSchliessen);
    senden(&mut app, Message::Neu(NeuNachricht::Zeigen));
    senden(&mut app, Message::Neu(NeuNachricht::OhneFotos(true)));
    senden(
        &mut app,
        Message::Neu(NeuNachricht::ErsteSeite(Angabe::Seite, "001".into())),
    );
    foto(&mut app, "59-projekt-ohne-fotos");
    assert!(app.meldung.is_none(), "{:?}", app.meldung);
}

/// Merkzettel in „Prüfen“ und die Übersicht.
#[test]
#[ignore = "Werkzeug: schreibt Bildschirmfotos"]
fn merkzettel() {
    use lesepult_app::inspektor::InspektorReiter;
    use lesepult_app::merkzettel::MerkNachricht as N;
    use lesepult_kern::merkzettel::{KI, Ort, Zettel, speichern};
    let d = tempfile::tempdir().unwrap();
    let (daten, arbeit) = musterdorf(d.path());
    let rel = "V/SAM_9002.json";
    let datei = daten.join(rel);
    let mut s: Value = serde_json::from_slice(&std::fs::read(&datei).unwrap()).unwrap();
    s["zeilen"][0]["unsicher"] = json!([]);
    std::fs::write(&datei, s.to_string()).unwrap();
    let s = lesepult_kern::seite::Seite::aus_bytes(s.to_string().as_bytes()).unwrap();
    let text = s.zeile(0).unwrap()["text"].as_str().unwrap().to_owned();
    let zettel = |text: &str, ort: Ort, von: &str| Zettel::neu(text, ort, von, "2026-12-29");
    let mut haus = zettel("Dieselbe Familie auch auf Seite 9001?", Ort::seite(rel), "");
    haus.ki_schreibt(
        "Dieselbe Familie auch auf Seite 9001? Ja, dort in Zeile 2, mit anderem Haus.",
    )
    .unwrap();
    let wort = text
        .split(|c: char| !c.is_alphanumeric())
        .find(|w| w.len() > 3)
        .unwrap();
    let ort = Ort {
        wort: Some(wort.into()),
        ..Ort::zeile(rel, &s, 0)
    };
    for z in [
        zettel(
            "Das Ende ist verwischt, könnte auch „Anders“ heißen.",
            ort,
            "",
        ),
        haus,
        zettel(
            "Der Schreiber lässt am Zeilenende oft die Punkte weg.",
            Ort::default(),
            "",
        ),
        zettel(
            "Ab Zeile 3 ist die Tinte blasser, vielleicht ein Nachtrag.",
            Ort::zeile(rel, &s, 2),
            KI,
        ),
    ] {
        speichern(&daten, &z, None, "2026-12-29T00:00:00Z").unwrap();
    }
    let (_a, mut app) = leere_app();
    app.projekt_laden_sofort(&daten, &arbeit);
    let t = lesepult_app::merkzettel::laden(app.projekt().unwrap());
    gemeinsam::ausfuehren(&mut app, t);
    senden(&mut app, Message::SeiteOeffnen(rel.into()));
    senden(&mut app, Message::MeldungSchliessen);
    let o = app.projekt_mut().unwrap().offen.as_mut().unwrap();
    o.auswahl = Some(0);
    o.inspektor = InspektorReiter::Merkzettel;
    foto_bei(&mut app, "49-merkzettel", (1626.0, 1068.0));
    senden(&mut app, Message::Merkzettel(N::Alle(true)));
    foto_bei(&mut app, "50-alle-merkzettel", (1626.0, 1068.0));
}

/// Foto, Text und Reiter umgestellt, das Menü am Namen und ein eigenes Fenster.
#[test]
#[ignore = "Werkzeug: schreibt Bildschirmfotos"]
fn anordnen() {
    use lesepult_app::anordnung::{AnordnungNachricht as N, FensterArt};
    use lesepult_kern::anordnung::{Bereich, Seite};
    let d = tempfile::tempdir().unwrap();
    let (daten, arbeit) = musterdorf(d.path());
    let (_a, mut app) = leere_app();
    oeffnen(&mut app, &daten, &arbeit);
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Pruefen));
    senden(&mut app, Message::SeiteOeffnen("V/SAM_9002.json".into()));
    senden(&mut app, Message::ZeileWaehlen(Some(0)));
    let groesse = (1626.0, 1068.0);
    foto_bei(&mut app, "80-anordnung-standard", groesse);
    // Der Testzeichner schneidet das Foto oben nicht ab, es deckte sonst den Griff zu.
    let runter = iced::Vector::new(0.0, 40.0);
    senden(&mut app, Message::FotoVerschieben(runter));
    foto_bei(&mut app, "80-anordnung-standard", groesse);
    let a = |app: &mut App, n| senden(app, Message::Anordnung(n));
    a(&mut app, N::Menue(Some(Bereich::Text)));
    foto_bei(&mut app, "81-anordnung-menue", groesse);
    a(
        &mut app,
        N::Stellen {
            bereich: Bereich::Reiter,
            an: Bereich::Text,
            seite: Seite::Unten,
        },
    );
    foto_bei(&mut app, "82-anordnung-unten", groesse);
    a(
        &mut app,
        N::Loesen {
            bereich: Bereich::Foto,
            punkt: None,
            groesse: None,
        },
    );
    foto_bei(&mut app, "83-anordnung-ohne-foto", groesse);
    let settings = iced::Settings {
        fonts: stil::SCHRIFTEN.iter().map(|f| Cow::Borrowed(*f)).collect(),
        default_font: stil::SANS,
        antialiasing: true,
        ..Default::default()
    };
    // Das eigene Fenster wird über das Hauptfenster gezogen: Der Platz leuchtet blau.
    let haupt = iced::window::Id::unique();
    let ort = |x, y| FensterArt::Ort(iced::Point::new(x, y));
    let id = app.fenster_id(Bereich::Foto).unwrap();
    senden(&mut app, Message::Fenster(id, ort(1700.0, 0.0)));
    senden(&mut app, Message::Fenster(haupt, ort(0.0, 0.0)));
    let punkt = iced::Point::new(-1500.0, 350.0);
    let zug = N::ZugAussen {
        bereich: Bereich::Foto,
        punkt,
    };
    a(&mut app, zug);
    foto_bei(&mut app, "85-anordnung-ziehen", groesse);
    let inhalt = app.fenster_ansicht(Bereich::Foto, 1.0);
    let mut ui = Simulator::with_size(settings, (900.0, 800.0), inhalt);
    let _ = ui.snapshot(&Theme::Light);
    let bild = ui.snapshot(&Theme::Light).unwrap();
    let _ = bild.matches_image(ordner().join("84-eigenes-fenster"));
}

/// „Beispiel öffnen“: Startseite und das Beispiel in allen Bereichen. Zwei Teile, damit sie
/// nebeneinander laufen.
fn beispiel_app() -> (tempfile::TempDir, App) {
    let (d, mut app) = leere_app();
    app.heim = Some(d.path().to_path_buf());
    app.arbeit_wurzel = d.path().join("arbeit");
    (d, app)
}

#[test]
#[ignore = "Werkzeug: schreibt Bildschirmfotos"]
fn beispiel_start_und_aufbereiten() {
    let (_d, mut app) = beispiel_app();
    let groesse = (1626.0, 1068.0);
    foto_bei(&mut app, "90-beispiel-start", groesse);
    senden(&mut app, Message::BeispielOeffnen);
    foto_bei(&mut app, "91-beispiel-offen", groesse);
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Aufbereiten));
    foto_bei(&mut app, "98-beispiel-abkuerzungen", groesse);
}

#[test]
#[ignore = "Werkzeug: schreibt Bildschirmfotos"]
fn beispiel_seiten() {
    use lesepult_app::inspektor::{InspektorNachricht, InspektorReiter as T};

    let (_d, mut app) = beispiel_app();
    senden(&mut app, Message::BeispielOeffnen);
    let groesse = (1626.0, 1068.0);
    for (name, bereich, seite, zeile, reiter) in [
        (
            "92-beispiel-abschreiben",
            Workspace::Abschreiben,
            "Sterbebuch/Seite 1",
            3,
            T::Merkzettel,
        ),
        (
            "93-beispiel-pruefen",
            Workspace::Pruefen,
            "Taufbuch/Seite 2",
            7,
            T::Merkzettel,
        ),
        (
            "94-beispiel-haeuser",
            Workspace::Pruefen,
            "Häuserverzeichnis/Seite 1",
            3,
            T::Zusatz(lesepult_kern::zusatz::ZusatzId::Eintraege),
        ),
    ] {
        senden(&mut app, Message::WorkspaceWaehlen(bereich));
        senden(&mut app, Message::SeiteOeffnen(format!("{seite}.json")));
        senden(&mut app, Message::ZeileWaehlen(Some(zeile)));
        senden(
            &mut app,
            Message::Inspektor(InspektorNachricht::Reiter(reiter)),
        );
        foto_bei(&mut app, name, groesse);
    }
}
