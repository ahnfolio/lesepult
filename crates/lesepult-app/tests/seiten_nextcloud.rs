//! Task 20: Drosselung bei hängender Nextcloud.
//!
//! Eigene Testdatei (eigener Prozess), weil der Zähler `datei::haengende()` für den
//! ganzen Prozess gilt: Hängende Leser dieses Tests sollen die übrigen Tests nicht bremsen.

mod gemeinsam;

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use gemeinsam::{leere_app, senden, ui};
use lesepult_app::app::Message;
use lesepult_app::projekt::{HAENGEND_GRENZE, NICHT_GELESEN};
use lesepult_kern::datei;

/// Dickert-Projekt mit `n` erfundenen Seiten `VI/SAM_9100.json` …
fn viele_seiten(wurzel: &Path, n: usize) -> std::path::PathBuf {
    let daten = wurzel.join("Dickert-Abschrift");
    std::fs::create_dir_all(daten.join("VI")).unwrap();
    for i in 0..n {
        std::fs::write(
            daten.join(format!("VI/SAM_{}.json", 9100 + i)),
            format!(
                r#"{{"seite_kopf": "Taufen {}", "zeilen": [{{"n": 1, "text": "Anna Muster"}}]}}"#,
                1878 + i
            ),
        )
        .unwrap();
    }
    daten
}

#[test]
fn haengende_nextcloud_drosselt_und_erneut_versuchen() {
    assert_eq!(HAENGEND_GRENZE, 8);
    let (dir, mut app) = leere_app();
    app.einstellungen.frist_s = 1;
    let daten = viele_seiten(dir.path(), 20);
    // Zwei Seiten kommen sofort (der Leser hängt bei ihnen nicht): eine gute und eine
    // kaputte (echter Lesefehler, Task-20-Review d).
    std::fs::write(
        daten.join("VI/SAM_9098.json"),
        r#"{"arbeitskopie": "_bilder/VI/SAM_9098.jpg", "zeilen": [{"n": 1, "text": "Anna Muster"}]}"#,
    )
    .unwrap();
    std::fs::write(daten.join("VI/SAM_9099.json"), "{kaputt").unwrap();

    // Leser, der hängt, bis `frei` gesetzt ist (höchstens 30 s), und dann wirklich liest.
    let frei = Arc::new(AtomicBool::new(false));
    let aufrufe = Arc::new(AtomicUsize::new(0));
    let (f, a) = (frei.clone(), aufrufe.clone());
    app.leser = Arc::new(move |p: &Path| {
        a.fetch_add(1, Ordering::SeqCst);
        let name = p.file_name().unwrap().to_string_lossy();
        if name == "SAM_9098.json" || name == "SAM_9099.json" {
            return std::fs::read(p);
        }
        let start = Instant::now();
        while !f.load(Ordering::SeqCst) && start.elapsed() < Duration::from_secs(30) {
            std::thread::sleep(Duration::from_millis(20));
        }
        std::fs::read(p)
    });

    senden(&mut app, Message::OeffnenGewaehlt(Some(daten.clone())));
    assert_eq!(app.tabs.len(), 2, "{:?}", app.meldung);
    let tab = app.projekt().unwrap();
    let n = aufrufe.load(Ordering::SeqCst);
    assert!(datei::haengende() >= HAENGEND_GRENZE);
    assert!(
        (HAENGEND_GRENZE + 2..22).contains(&n),
        "Drosselung: nicht alle 22 Seiten angefragt ({n})"
    );
    assert_eq!(tab.laedt, None);
    assert_eq!(tab.ladefehler.len(), 21, "jede Seite gemeldet");
    assert_eq!(tab.seiten.len(), 22);
    let nicht_gelesen = tab
        .ladefehler
        .iter()
        .filter(|(_, t)| t == NICHT_GELESEN.t())
        .count();
    assert_eq!(nicht_gelesen, 22 - n, "die übrigen ohne Leseversuch");
    assert_eq!(
        NICHT_GELESEN.t(),
        "nicht gelesen – der Speicherort antwortet nicht"
    );
    let kaputt = |app: &lesepult_app::app::App| {
        app.projekt()
            .unwrap()
            .ladefehler
            .iter()
            .find(|(r, _)| r == "VI/SAM_9099.json")
            .map(|(_, t)| t.clone())
            .unwrap()
    };
    let echter_fehler = kaputt(&app);
    assert_ne!(echter_fehler, NICHT_GELESEN.t());
    {
        let mut ui = ui(&app);
        assert!(
            ui.find("21 Seiten nicht lesbar – der Speicherort antwortet nicht")
                .is_ok()
        );
        assert!(ui.find("erneut versuchen").is_ok());
    }

    // Vorschau während des Hängens: kein bleibender Fehler an der Seite (Task-20-Review b).
    senden(&mut app, Message::SeiteWaehlen("VI/SAM_9098.json".into()));
    let tab = app.projekt().unwrap();
    assert!(
        !tab.vorschau_fehler.contains_key("VI/SAM_9098.json"),
        "{:?}",
        tab.vorschau_fehler
    );
    assert!(tab.vorschau_gedrosselt.contains("VI/SAM_9098.json"));
    assert!(ui(&app).find("Der Speicherort antwortet nicht").is_ok());

    // Hängt die Nextcloud noch, startet „erneut versuchen“ keine weiteren Leser, und der
    // echte Fehler der kaputten Seite bleibt (Task-20-Review d).
    senden(&mut app, Message::ErneutLesen);
    assert_eq!(aufrufe.load(Ordering::SeqCst), n);
    let tab = app.projekt().unwrap();
    assert_eq!(tab.ladefehler.len(), 21);
    assert_eq!(tab.laedt, None);
    assert_eq!(
        kaputt(&app),
        echter_fehler,
        "Lesefehler nicht überschrieben"
    );
    let nicht_gelesen = tab
        .ladefehler
        .iter()
        .filter(|(_, t)| t == NICHT_GELESEN.t())
        .count();
    assert_eq!(nicht_gelesen, 20, "nur ungelesene und hängende Seiten");

    // Die Nextcloud antwortet wieder: die hängenden Leser enden, der Zähler fällt.
    frei.store(true, Ordering::SeqCst);
    let start = Instant::now();
    while datei::haengende() > 0 && start.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(datei::haengende(), 0);
    senden(&mut app, Message::ErneutLesen);
    let tab = app.projekt().unwrap();
    assert_eq!(
        tab.ladefehler,
        vec![("VI/SAM_9099.json".to_string(), echter_fehler)],
        "nur die kaputte Seite bleibt"
    );
    assert_eq!(tab.bestand.len(), 21);
    assert!(
        tab.vorschau_gedrosselt.is_empty(),
        "erneut versuchen räumt auf"
    );
    assert!(ui(&app).find("1 Seite nicht lesbar").is_ok());
}
