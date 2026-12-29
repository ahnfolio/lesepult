//! Gemeinsame Helfer der App-Tests.
//!
//! * Jede App bekommt ihre Einstellungsdatei unter `tempfile` (nie die echte, nie die
//!   echte Nextcloud): [`leere_app`].
//! * [`ausfuehren`] führt die `Task`s aus, die `App::update` liefert, so wie es die
//!   Laufzeit täte (die Arbeit läuft dabei wirklich auf eigenen Threads), und gibt jede
//!   Nachricht zurück an die App.
//! * Der Selektor von `iced_test` durchsucht keine Overlays; ein Tooltip ist also auch
//!   beim Hover nicht findbar. Nachweis über den Hash des gezeichneten Bildes
//!   ([`bild_hash`], wie in `gestalt/tests/bauteile.rs`).

#![allow(dead_code)]

#[path = "../../../lesepult-kern/tests/gemeinsam/system.rs"]
pub mod system;

use std::path::{Path, PathBuf};

use iced::futures::StreamExt;
use iced::{Point, Settings, Task, Theme};
use iced_test::simulator::Simulator;
use lesepult_app::app::{App, Message};

/// Größe des Testfensters wie das Fenster der App.
pub const FENSTER: (f32, f32) = (1440.0, 900.0);

/// App mit leerer Einstellungsdatei in einem eigenen Ordner.
pub fn leere_app() -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let app = App::mit_einstellungen(Some(dir.path().join("einstellungen.json")));
    (dir, app)
}

/// Führt `task` und alle Folgetasks aus; jede Nachricht geht an `app.update`.
///
/// Tasks, die einen Dialog des Systems öffnen (`Oeffnen`) oder den Finder starten
/// (`ImOrdnerZeigen`), dürfen hier nie ankommen.
pub fn ausfuehren(app: &mut App, task: Task<Message>) {
    let mut offen = vec![task];
    while let Some(t) = offen.pop() {
        let Some(mut strom) = iced_runtime::task::into_stream(t) else {
            continue;
        };
        // Jede Aktion gleich fallen lassen: Fragen an ein Fenster beantwortet hier niemand.
        while let Some(aktion) = iced::futures::executor::block_on(strom.next()) {
            if let iced_runtime::Action::Output(m) = aktion {
                offen.push(app.update(m));
            }
        }
    }
}

/// `app.update(m)` und alles, was daraus folgt.
pub fn senden(app: &mut App, m: Message) {
    let t = app.update(m);
    ausfuehren(app, t);
}

/// Freies Projekt `<wurzel>/<name>` mit einer erfundenen Seite.
pub fn freies_projekt(wurzel: &Path, name: &str) -> PathBuf {
    let ordner = wurzel.join(name);
    std::fs::create_dir_all(&ordner).unwrap();
    std::fs::write(
        ordner.join("projekt.json"),
        r#"{"muster": "frei", "zusaetze": []}"#,
    )
    .unwrap();
    std::fs::write(
        ordner.join("Foto 1.json"),
        r#"{"zeilen": [{"n": 1, "text": "Anna Muster"}]}"#,
    )
    .unwrap();
    ordner
}

/// App mit geöffnetem freiem Projekt „Leumundsbuch“ (Tab 1, aktiv).
pub fn app_mit_projekt() -> (tempfile::TempDir, App, PathBuf) {
    let (dir, mut app) = leere_app();
    let ordner = freies_projekt(dir.path(), "Leumundsbuch");
    senden(&mut app, Message::OeffnenGewaehlt(Some(ordner.clone())));
    assert_eq!(app.tabs.len(), 2, "Projekt geöffnet: {:?}", app.meldung);
    (dir, app, ordner)
}

/// Kopiert einen Ordner mit allen Unterordnern.
pub fn ordner_kopieren(von: &Path, nach: &Path) {
    std::fs::create_dir_all(nach).unwrap();
    for e in std::fs::read_dir(von).unwrap() {
        let e = e.unwrap();
        let ziel = nach.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            ordner_kopieren(&e.path(), &ziel);
        } else {
            std::fs::copy(e.path(), &ziel).unwrap();
        }
    }
}

/// Kopie der Dickert-Testseiten (`lesepult-kern/tests/daten/projekte/dickert`, erfunden)
/// in einem eigenen Ordner unter `tempfile`: (Ordner, `daten`, `arbeit`).
pub fn dickert() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let quelle =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../lesepult-kern/tests/daten/projekte/dickert");
    let daten = dir.path().join("Dickert-Abschrift");
    ordner_kopieren(&quelle, &daten);
    let arbeit = dir.path().join("arbeit");
    (dir, daten, arbeit)
}

/// App (Einstellungen unter `tempfile`) mit der Dickert-Kopie, geöffnet über
/// `projekt_laden_sofort`: (Ordner der Kopie, Ordner der App, App, `daten`, `arbeit`).
pub fn app_mit_dickert() -> (tempfile::TempDir, tempfile::TempDir, App, PathBuf, PathBuf) {
    let (d, daten, arbeit) = dickert();
    let (a, mut app) = leere_app();
    app.projekt_laden_sofort(&daten, &arbeit);
    assert_eq!(app.tabs.len(), 2, "Projekt geöffnet: {:?}", app.meldung);
    (d, a, app, daten, arbeit)
}

/// Freies Testprojekt wie ein Leumundsbuch, Inhalt erfunden: `Heft 1/DSC04588.json` bis
/// `DSC04612.json` (25 Seiten, Kopf „Seite 1“ bis „Seite 25“), Titel
/// „Leumundsbuch 1846–1858“. Mit `leer` haben die Seiten keine Zeilen.
pub fn leumundsbuch(wurzel: &Path, leer: bool) -> PathBuf {
    let daten = wurzel.join("Leumundsbuch");
    let heft = daten.join("Heft 1");
    std::fs::create_dir_all(&heft).unwrap();
    std::fs::write(
        daten.join("projekt.json"),
        r#"{"titel": "Leumundsbuch 1846–1858", "muster": "frei", "zusaetze": []}"#,
    )
    .unwrap();
    for (i, nr) in (4588..=4612).enumerate() {
        let zeilen = if leer {
            String::new()
        } else {
            format!(
                r#"{{"n": 1, "text": "Leumundszeugnis für Anna Muster"}}, {{"n": 2, "text": "Seite {} Zeile 2"}}"#,
                i + 1
            )
        };
        std::fs::write(
            heft.join(format!("DSC0{nr}.json")),
            format!(
                r#"{{"foto": "Heft 1/DSC0{nr}.JPG", "seite_kopf": "Seite {}", "zeilen": [{zeilen}]}}"#,
                i + 1
            ),
        )
        .unwrap();
    }
    daten
}

/// Simulator in Fenstergröße für die Ansicht der App.
pub fn ui(app: &App) -> Simulator<'_, Message> {
    Simulator::with_size(Settings::default(), FENSTER, app.view())
}

/// Hash der Pixel des gezeichneten Bildes.
pub fn bild_hash(ui: &mut Simulator<'_, Message>) -> String {
    let ordner = tempfile::tempdir().expect("Ordner");
    let datei = ordner.path().join("bild");
    ui.snapshot(&Theme::Light)
        .expect("Bild")
        .matches_hash(&datei)
        .expect("Hash schreiben");
    let geschrieben = ordner
        .path()
        .read_dir()
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    std::fs::read_to_string(geschrieben).expect("Hash lesen")
}

/// Bewegt die Maus über `ort` (für Tooltips).
pub fn schweben(ui: &mut Simulator<'_, Message>, ort: Point) {
    ui.point_at(ort);
    let _ = ui.simulate([iced::Event::Mouse(iced::mouse::Event::CursorMoved {
        position: ort,
    })]);
}

/// Führt `task` aus und gibt seine Nachrichten zurück, **ohne** sie an die App zu geben
/// (für Abläufe, deren Zwischenschritte der Test prüfen will).
pub fn nachrichten(task: Task<Message>) -> Vec<Message> {
    let Some(strom) = iced_runtime::task::into_stream(task) else {
        return Vec::new();
    };
    iced::futures::executor::block_on(strom.collect::<Vec<_>>())
        .into_iter()
        .filter_map(|a| match a {
            iced_runtime::Action::Output(m) => Some(m),
            _ => None,
        })
        .collect()
}

/// Zeichnet ein Testfoto (keine echten Fotos im Repo): waagerechte dunkle Streifen wie
/// Schriftzeilen auf hellem Grund. Immer JPEG, auch bei der Endung `.JPG`.
pub fn testfoto(pfad: &Path, breite: u32, hoehe: u32, farbe: [u8; 3]) {
    std::fs::create_dir_all(pfad.parent().unwrap()).unwrap();
    let bild = image::RgbImage::from_fn(breite, hoehe, |x, y| {
        if (y / 40) % 2 == 0 && x > 40 && x < breite - 40 {
            image::Rgb([60, 50, 40])
        } else {
            image::Rgb(farbe)
        }
    });
    bild.save_with_format(pfad, image::ImageFormat::Jpeg)
        .unwrap();
}

/// Eine Fassung im öffentlichen Repository, wie [`quelle::aus_antwort`] sie liefert.
///
/// [`quelle::aus_antwort`]: lesepult_app::aktualisierung::quelle::aus_antwort
pub fn fassung(version: &str) -> lesepult_kern::einstellungen::Fassung {
    use lesepult_app::aktualisierung::quelle::{DATEI, SEITE};
    lesepult_kern::einstellungen::Fassung {
        version: version.into(),
        seite: format!("{SEITE}/tag/v{version}"),
        url: format!("{SEITE}/download/v{version}/{}", DATEI.unwrap_or("x")),
        sha256: "a1".repeat(32),
        groesse: 46_200_000,
    }
}

/// Lage des Widgets `id` im Hauptfenster.
pub fn rechteck(app: &App, id: iced::widget::Id) -> iced::Rectangle {
    ui(app).find(id).expect("Widget da").bounds()
}

/// Mit gedrückter linker Maustaste von `von` nach `nach`. Nach jedem Ereignis zeichnet die App
/// neu, wie im Programm; der Zustand der Widgets bleibt.
pub fn ziehen(app: &mut App, von: iced::Point, nach: iced::Point) {
    use iced::mouse::{Button, Event as Maus};
    let mitte = iced::Point::new((von.x + nach.x) / 2.0, (von.y + nach.y) / 2.0);
    let bewegt = |position| Maus::CursorMoved { position };
    let nachrichten: Vec<Message> = {
        let mut u = ui(app);
        for (p, e) in [
            (von, Maus::ButtonPressed(Button::Left)),
            (mitte, bewegt(mitte)),
            (nach, bewegt(nach)),
            (nach, Maus::ButtonReleased(Button::Left)),
        ] {
            u.point_at(p);
            u.simulate([iced::Event::Mouse(e)]);
        }
        u.into_messages().collect()
    };
    for m in nachrichten {
        senden(app, m);
    }
}
