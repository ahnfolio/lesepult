//! Erster Aufruf auf dem zweiten Rechner: Es gibt noch keine Arbeitskopien, und die Nextcloud
//! liefert die Originale langsamer als die Frist oder gar nicht. Langsam ist nicht gescheitert:
//! Jedes Foto erscheint von selbst, auf der Seite und in der Übersicht. Alles erfunden, unter
//! `tempfile`; hängende Dateien sind echt (`gemeinsam::system`).

mod gemeinsam;

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use gemeinsam::leere_app;
use gemeinsam::system::HaengendeDatei;
use iced::Task;
use iced::futures::StreamExt;
use lesepult_app::app::{App, FOTO_DAUERT, Message};
use lesepult_app::projekt::{HAENGEND_GRENZE, VORSCHAU_ZAHL};
use lesepult_kern::datei;
use lesepult_kern::ort::projekt_aus_ordner;
use serde_json::json;

/// Die Tests zählen hängende Zugriffe des ganzen Prozesses: nacheinander.
static NACHEINANDER: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Führt Aufgaben aus wie die Laufzeit: Jede Nachricht geht sofort an die App, auch wenn die
/// Aufgabe, von der sie kommt, noch läuft.
struct Laufzeit {
    sender: mpsc::Sender<Message>,
    strom: mpsc::Receiver<Message>,
}

impl Laufzeit {
    fn neu() -> Self {
        let (sender, strom) = mpsc::channel();
        Laufzeit { sender, strom }
    }

    fn starten(&self, task: Task<Message>) {
        let Some(mut strom) = iced_runtime::task::into_stream(task) else {
            return;
        };
        let sender = self.sender.clone();
        std::thread::spawn(move || {
            while let Some(a) = iced::futures::executor::block_on(strom.next()) {
                if let iced_runtime::Action::Output(m) = a
                    && sender.send(m).is_err()
                {
                    return;
                }
            }
        });
    }

    fn senden(&self, app: &mut App, m: Message) {
        let task = app.update(m);
        self.starten(task);
    }

    /// Läuft, bis `fertig` stimmt; nach 30 s ein Fehler.
    fn bis(&self, app: &mut App, was: &str, fertig: impl Fn(&App) -> bool) {
        let ende = Instant::now() + Duration::from_secs(30);
        while !fertig(app) {
            let rest = ende.saturating_duration_since(Instant::now());
            let m = self.strom.recv_timeout(rest);
            self.senden(app, m.unwrap_or_else(|_| panic!("kommt nicht: {was}")));
        }
    }

    /// Läuft `dauer` lang weiter.
    fn eine_weile(&self, app: &mut App, dauer: Duration) {
        let ende = Instant::now() + dauer;
        while let Ok(m) = self
            .strom
            .recv_timeout(ende.saturating_duration_since(Instant::now()))
        {
            self.senden(app, m);
        }
    }
}

struct Aufbau {
    _d: tempfile::TempDir,
    app: App,
    originale: Vec<PathBuf>,
}

/// Dickert-förmiges Projekt mit `n` Seiten ohne Arbeitskopie; `frist` für jeden Zugriff.
fn aufbau(n: usize, frist: Duration) -> Aufbau {
    let (d, mut app) = leere_app();
    let wurzel = dunce::canonicalize(d.path()).unwrap();
    let (daten, fotos) = (wurzel.join("Daten"), wurzel.join("Fotos/VI_Probe"));
    let arbeit = wurzel.join("arbeit");
    std::fs::create_dir_all(daten.join("VI")).unwrap();
    std::fs::create_dir_all(&fotos).unwrap();
    let mut originale = Vec::new();
    for i in 1..=n {
        let name = format!("SAM_9{i:03}");
        let seite = json!({
            "bild": format!("{name}.JPG"),
            "band": "VI",
            "arbeitskopie": format!("_bilder/VI/{name}.jpg"),
            "zeilen": [{"n": 1, "y": 0.2, "text": "Anna Muster"}],
        });
        std::fs::write(daten.join(format!("VI/{name}.json")), seite.to_string()).unwrap();
        originale.push(fotos.join(format!("{name}.JPG")));
    }
    let mut projekt = projekt_aus_ordner(&daten, Some(&fotos), &arbeit).unwrap();
    projekt.name = "Dickert".into();
    app.python = vec![projekt];
    app.projekt_laden_sofort(&daten, &arbeit);
    app.projekt_mut().unwrap().frist = frist;
    Aufbau {
        _d: d,
        app,
        originale,
    }
}

fn foto() -> Vec<u8> {
    let bild = image::RgbImage::from_pixel(60, 40, image::Rgb([235, 230, 215]));
    let mut bytes = std::io::Cursor::new(Vec::new());
    bild.write_to(&mut bytes, image::ImageFormat::Jpeg).unwrap();
    bytes.into_inner()
}

fn haengend(p: &Path) -> HaengendeDatei {
    HaengendeDatei::neu(p, &foto())
}

fn bild_da(app: &App) -> bool {
    app.projekt()
        .unwrap()
        .offen
        .as_ref()
        .is_some_and(|o| o.bild.is_some())
}

fn bildfehler(app: &App) -> Option<String> {
    app.projekt().unwrap().offen.as_ref()?.bildfehler.clone()
}

/// Zahl der Vorschaubilder im Speicher.
fn vorschauen(app: &App) -> usize {
    let t = app.projekt().unwrap();
    t.seiten
        .iter()
        .filter(|k| app.bilder.vorschau(t.id, &k.pfad).is_some())
        .count()
}

#[test]
fn seite_zeigt_ein_langsames_foto_von_selbst() {
    let _g = NACHEINANDER.lock().unwrap_or_else(|e| e.into_inner());
    let mut a = aufbau(1, Duration::from_millis(100));
    let haengt = haengend(&a.originale[0]);
    let l = Laufzeit::neu();
    l.senden(&mut a.app, Message::SeiteOeffnen("VI/SAM_9001.json".into()));
    l.bis(&mut a.app, "Hinweis nach der Frist", |app| {
        bildfehler(app).as_deref() == Some(FOTO_DAUERT.t())
    });
    let m = a.app.meldung.as_ref().expect("Meldung");
    assert!(!m.fehler && m.text == FOTO_DAUERT.t(), "{}", m.text);
    haengt.freigeben();
    l.bis(&mut a.app, "Foto ohne Klick", bild_da);
    assert_eq!(bildfehler(&a.app), None);
}

#[test]
fn uebersicht_mit_40_langsamen_originalen_wird_voll() {
    let _g = NACHEINANDER.lock().unwrap_or_else(|e| e.into_inner());
    let mut a = aufbau(40, Duration::from_millis(30));
    let haengend: Vec<_> = a.originale.iter().map(|p| haengend(p)).collect();
    // Eines nach dem anderen kommt an, jedes erst nach der Frist.
    let speicherort = std::thread::spawn(move || {
        for h in haengend {
            std::thread::sleep(Duration::from_millis(50));
            h.freigeben();
        }
    });
    let l = Laufzeit::neu();
    l.senden(
        &mut a.app,
        Message::FensterGroesse(iced::Size::new(1400.0, 9000.0)),
    );
    l.senden(&mut a.app, Message::SeitenKarten(true));
    l.bis(&mut a.app, "alle 40 Vorschauen", |app| {
        vorschauen(app) == 40
    });
    speicherort.join().unwrap();
    let t = a.app.projekt().unwrap();
    assert!(t.vorschau_fehler.is_empty(), "{:?}", t.vorschau_fehler);
    assert!(t.vorschau_gedrosselt.is_empty());
}

/// Kommt wirklich nichts, sammeln sich keine Threads an; Übersicht und offene Seite füllen sich,
/// sobald der Speicherort wieder antwortet.
#[test]
fn haengender_ordner_begrenzt_und_dann_alles_da() {
    let _g = NACHEINANDER.lock().unwrap_or_else(|e| e.into_inner());
    let mut a = aufbau(20, Duration::from_millis(30));
    let haengend: Vec<_> = a.originale.iter().map(|p| haengend(p)).collect();
    let l = Laufzeit::neu();
    l.senden(
        &mut a.app,
        Message::FensterGroesse(iced::Size::new(1400.0, 9000.0)),
    );
    l.senden(&mut a.app, Message::SeitenKarten(true));
    l.eine_weile(&mut a.app, Duration::from_millis(500));
    // Vor der Grenze gestartete dürfen sie noch überschreiten, danach startet nichts mehr.
    let n = datei::haengende();
    assert!(
        (HAENGEND_GRENZE..HAENGEND_GRENZE + VORSCHAU_ZAHL).contains(&n),
        "{n}"
    );
    assert_eq!(a.app.projekt().unwrap().vorschau_gedrosselt.len(), 20 - n);
    assert_eq!(vorschauen(&a.app), 0);
    // Die offene Seite bekommt jetzt auch keinen Platz …
    l.senden(&mut a.app, Message::SeiteOeffnen("VI/SAM_9020.json".into()));
    l.bis(&mut a.app, "Seite offen", |app| bildfehler(app).is_some());
    assert!(!bild_da(&a.app));
    // … bis der Speicherort wieder liefert.
    let speicherort = std::thread::spawn(move || {
        for h in haengend {
            h.freigeben();
        }
    });
    l.bis(&mut a.app, "alles da", |app| {
        vorschauen(app) == 20 && bild_da(app)
    });
    speicherort.join().unwrap();
}

/// Zwei Projekte sind offen: Im einen bekam wegen hängender Zugriffe des anderen nichts einen
/// Platz. Kommt im anderen etwas an (`vorschau`: in der Übersicht, sonst das Foto der offenen
/// Seite), geht es auch hier von selbst weiter.
fn gebremstes_projekt_geht_weiter(vorschau: bool) {
    let _g = NACHEINANDER.lock().unwrap_or_else(|e| e.into_inner());
    let mut a = aufbau(3, Duration::from_millis(30));
    let b = aufbau(HAENGEND_GRENZE, Duration::from_millis(30));
    for p in &a.originale {
        std::fs::write(p, foto()).unwrap();
    }
    // `a` wird gebremst; `b` kommt danach als zweiter Tab dazu, seine Originale hängen.
    let gebremst = a.app.aktiv;
    let gebremst_id = a.app.projekt().unwrap().id;
    let haengend: Vec<_> = b.originale.iter().map(|p| haengend(p)).collect();
    let mut warten = Vec::new();
    for p in &b.originale {
        let p = p.clone();
        warten.push(std::thread::spawn(move || {
            datei::mit_frist(Duration::from_millis(10), move || {
                std::fs::read(p).map(|_| ())
            })
        }));
    }
    for w in warten {
        let _ = w.join().unwrap();
    }
    assert!(datei::haengende() >= HAENGEND_GRENZE);
    let l = Laufzeit::neu();
    l.senden(
        &mut a.app,
        Message::FensterGroesse(iced::Size::new(1400.0, 9000.0)),
    );
    l.senden(&mut a.app, Message::SeitenKarten(true));
    l.senden(&mut a.app, Message::SeiteOeffnen("VI/SAM_9001.json".into()));
    l.bis(&mut a.app, "Seite gedrosselt", |app| {
        bildfehler(app).is_some()
    });
    assert!(!bild_da(&a.app));
    assert_eq!(a.app.projekt().unwrap().vorschau_gedrosselt.len(), 3);

    let (daten, arbeit) = {
        let p = &b.app.projekt().unwrap().projekt;
        (p.daten.clone(), p.arbeit.clone())
    };
    a.app.python = b.app.python.clone();
    a.app.projekt_laden_sofort(&daten, &arbeit);
    let anderer = a.app.projekt().unwrap().id;
    assert_ne!(anderer, gebremst_id);
    for h in haengend {
        h.freigeben();
    }
    let ende = Instant::now() + Duration::from_secs(10);
    while datei::haengende() >= HAENGEND_GRENZE && Instant::now() < ende {
        std::thread::sleep(Duration::from_millis(5));
    }
    let rel = "VI/SAM_9001.json".to_string();
    let m = if vorschau {
        Message::VorschauGeladen {
            tab: anderer,
            rel,
            ergebnis: Err("erfunden".into()),
        }
    } else {
        Message::BildGeladen {
            tab: anderer,
            rel,
            drehung: 0,
            ungeprueft: None,
            ergebnis: Err("erfunden".into()),
        }
    };
    l.senden(&mut a.app, m);
    a.app.aktiv = gebremst;
    l.bis(&mut a.app, "gebremstes Projekt", |app| {
        vorschauen(app) == 3 && bild_da(app)
    });
}

#[test]
fn vorschau_im_einen_projekt_laesst_das_andere_weitermachen() {
    gebremstes_projekt_geht_weiter(true);
}

#[test]
fn seitenfoto_im_einen_projekt_laesst_das_andere_weitermachen() {
    gebremstes_projekt_geht_weiter(false);
}
