//! Task 20: Projekt im Hintergrund laden, Workspace „Seiten“.
//!
//! Testdaten: Kopie der erfundenen Dickert-Seiten (`gemeinsam::dickert`) und ein freies
//! Leumundsbuch mit erfundenem Inhalt (`gemeinsam::leumundsbuch`), beide unter `tempfile`.

mod gemeinsam;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use gemeinsam::{
    app_mit_dickert, bild_hash, leere_app, leumundsbuch, schweben, senden, testfoto, ui,
};
use lesepult_app::app::{Geoeffnet, Message, Workspace};
use lesepult_app::projekt::VORSCHAU_ZAHL;
use lesepult_app::seiten::{self, SeitenFilter};
use lesepult_kern::ort;
use lesepult_kern::seite::Seite;
use lesepult_kern::zusatz::ZusatzId;

fn sichtbar(app: &lesepult_app::app::App) -> Vec<String> {
    seiten::sichtbare(app.projekt().unwrap())
        .iter()
        .map(|k| k.pfad.clone())
        .collect()
}

#[test]
fn seiten_nach_band_gruppiert() {
    let (_d, _a, app, _daten, _) = app_mit_dickert();
    let tab = app.projekt().unwrap();
    assert_eq!(tab.laedt, None, "fertig gelesen");
    let pfade: Vec<_> = tab.seiten.iter().map(|k| k.pfad.as_str()).collect();
    assert_eq!(
        pfade,
        ["VI/SAM_9001.json", "VI/SAM_9002.json", "VII/SAM_9010.json"]
    );
    assert_eq!(tab.bestand.len(), 3);
    assert_eq!(tab.workspace, Workspace::Seiten);
    // Die erste Seite ist gewählt, ihre Karte steht rechts.
    assert_eq!(tab.gewaehlt.as_deref(), Some("VI/SAM_9001.json"));

    let mut ui = ui(&app);
    for text in [
        "Band VI",
        "Band VII",
        "9001",
        "9002",
        "9010",
        "9001 · Taufen Januar 1878",
        "12 Zeilen",
        "Prüfen",
        "Foto öffnen",
    ] {
        assert!(ui.find(text).is_ok(), "„{text}“ fehlt");
    }
    // Stand der gewählten Seite nur angezeigt
    assert!(ui.find("nicht begonnen").is_ok());
}

#[test]
fn baende_roemisch_sortiert() {
    let titel: Vec<_> = ["X", "IX", "VII", "IV", "VI"]
        .iter()
        .map(|g| seiten::gruppen_folge(g))
        .collect();
    let mut sortiert = titel.clone();
    sortiert.sort();
    assert_eq!(
        sortiert,
        [
            seiten::gruppen_folge("IV"),
            seiten::gruppen_folge("VI"),
            seiten::gruppen_folge("VII"),
            seiten::gruppen_folge("IX"),
            seiten::gruppen_folge("X"),
        ]
    );
    assert_eq!(seiten::gruppen_titel("VI"), "Band VI");
    assert_eq!(seiten::gruppen_titel("Heft 1"), "Heft 1");
}

#[test]
fn filter_geprueft() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    senden(&mut app, Message::SeitenFilter(SeitenFilter::Geprueft));
    assert_eq!(sichtbar(&app), ["VI/SAM_9002.json"]);
    {
        let mut ui = ui(&app);
        assert!(ui.find("9002").is_ok());
        assert!(ui.find("9001").is_err(), "nur geprüfte Kacheln");
        assert!(ui.find("9010").is_err());
    }
    senden(&mut app, Message::SeitenFilter(SeitenFilter::Offen));
    assert_eq!(sichtbar(&app), ["VI/SAM_9001.json"]);
    senden(&mut app, Message::SeitenFilter(SeitenFilter::Bearbeitung));
    assert_eq!(sichtbar(&app), ["VII/SAM_9010.json"]);
    // Hinweis = unsichere Stellen oder `fragen`
    senden(&mut app, Message::SeitenFilter(SeitenFilter::MitHinweis));
    assert_eq!(sichtbar(&app), ["VI/SAM_9001.json", "VII/SAM_9010.json"]);
    senden(&mut app, Message::SeitenFilter(SeitenFilter::Alle));
    assert_eq!(sichtbar(&app).len(), 3);
    // Filter-Chips mit Namen
    let mut ui = ui(&app);
    for text in ["Alle", "Offen", "In Bearbeitung", "Geprüft", "Mit Hinweis"] {
        assert!(ui.find(text).is_ok(), "Chip „{text}“ fehlt");
    }
    ui.click("Geprüft").expect("Chip");
    let n: Vec<_> = ui.into_messages().collect();
    assert!(
        matches!(
            n.as_slice(),
            [Message::SeitenFilter(SeitenFilter::Geprueft)]
        ),
        "{n:?}"
    );
}

#[test]
fn suche_nach_kopf_jahr_und_nummer() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    senden(&mut app, Message::SeitenSuche("februar".into()));
    assert_eq!(sichtbar(&app), ["VI/SAM_9002.json"]);
    senden(&mut app, Message::SeitenSuche("1879".into()));
    assert_eq!(sichtbar(&app), ["VII/SAM_9010.json"]);
    senden(&mut app, Message::SeitenSuche("9001".into()));
    assert_eq!(sichtbar(&app), ["VI/SAM_9001.json"]);
    senden(&mut app, Message::SeitenSuche("taufen 1878".into()));
    assert_eq!(sichtbar(&app), ["VI/SAM_9001.json", "VI/SAM_9002.json"]);
    senden(&mut app, Message::SeitenSuche(String::new()));
    assert_eq!(sichtbar(&app).len(), 3);
}

/// Badge „n zu prüfen“ = offene unsichere Stellen auf ungeprüften Seiten
/// (`uebersicht::zu_pruefen`): SAM_9001 hat 3, SAM_9010 hat 1, SAM_9002 ist geprüft.
/// Der Plan nannte „3 zu prüfen“; das zählte SAM_9010 nicht mit (siehe Bericht).
#[test]
fn badge_zu_pruefen() {
    let (_d, _a, app, _, _) = app_mit_dickert();
    let tab = app.projekt().unwrap();
    assert_eq!(lesepult_kern::uebersicht::zu_pruefen(&tab.seiten), 4);
    let mut ui = ui(&app);
    assert!(ui.find("4 zu prüfen").is_ok());
}

/// Review-Schwerpunkt 2: eine kaputte Seite bricht das Laden nicht ab.
#[test]
fn seitenliste_mit_ladefehler() {
    let (_d, daten, arbeit) = gemeinsam::dickert();
    let kaputt = daten.join("VII/SAM_9011.json");
    std::fs::write(&kaputt, "{kaputt").unwrap();
    let (_a, mut app) = leere_app();
    app.projekt_laden_sofort(&daten, &arbeit);
    let tab = app.projekt().unwrap();
    assert_eq!(
        tab.seiten.len(),
        4,
        "auch die kaputte Seite steht in der Liste"
    );
    assert_eq!(tab.ladefehler.len(), 1);
    assert_eq!(tab.ladefehler[0].0, "VII/SAM_9011.json");
    assert!(
        tab.ladefehler[0].1.contains("JSON"),
        "{}",
        tab.ladefehler[0].1
    );
    let k = tab
        .seiten
        .iter()
        .find(|k| k.pfad == "VII/SAM_9011.json")
        .unwrap();
    assert_eq!(k.fehler.as_deref(), Some(tab.ladefehler[0].1.as_str()));
    assert!(!tab.bestand.contains_key("VII/SAM_9011.json"));
    assert_eq!(tab.bestand.len(), 3, "der Rest bleibt nutzbar");

    {
        let mut ui = ui(&app);
        assert!(ui.find("1 Seite nicht lesbar").is_ok());
        assert!(ui.find("9011").is_ok(), "Kachel der kaputten Seite");
        // Tooltip mit dem Fehler beim Darüberfahren
        let kachel = ui.find("9011").unwrap().bounds();
        let vorher = bild_hash(&mut ui);
        schweben(&mut ui, kachel.center());
        assert_ne!(vorher, bild_hash(&mut ui), "Tooltip mit Fehler");
    }
    {
        let mut ui = ui(&app);
        ui.click("erneut versuchen").expect("Aktion");
        let n: Vec<_> = ui.into_messages().collect();
        assert!(matches!(n.as_slice(), [Message::ErneutLesen]), "{n:?}");
    }
    // Die übrigen Seiten lassen sich öffnen.
    senden(&mut app, Message::SeiteOeffnen("VI/SAM_9001.json".into()));
    assert_eq!(app.projekt().unwrap().workspace, Workspace::Pruefen);
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Seiten));

    // Repariert: „erneut versuchen“ liest nur die kaputte Seite.
    std::fs::copy(daten.join("VII/SAM_9010.json"), &kaputt).unwrap();
    let gelesen: Arc<Mutex<Vec<PathBuf>>> = Arc::default();
    let g = gelesen.clone();
    app.projekt_mut().unwrap().leser = Arc::new(move |p: &Path| {
        g.lock().unwrap().push(p.to_path_buf());
        std::fs::read(p)
    });
    senden(&mut app, Message::ErneutLesen);
    // Pfade über den kanonischen Projektordner (R36)
    assert_eq!(
        *gelesen.lock().unwrap(),
        [dunce::canonicalize(&kaputt).unwrap()]
    );
    let tab = app.projekt().unwrap();
    assert!(tab.ladefehler.is_empty());
    assert_eq!(tab.laedt, None);
    assert!(tab.seiten.iter().all(|k| k.fehler.is_none()));
    assert_eq!(tab.seiten.len(), 4);
    assert_eq!(
        tab.seiten[3].pfad, "VII/SAM_9011.json",
        "Reihenfolge bleibt"
    );
    assert!(ui(&app).find("1 Seite nicht lesbar").is_err());
}

#[test]
fn mehrere_ladefehler_in_der_mehrzahl() {
    let (_d, daten, arbeit) = gemeinsam::dickert();
    std::fs::write(daten.join("VII/SAM_9011.json"), "{kaputt").unwrap();
    std::fs::write(daten.join("VII/SAM_9012.json"), "[]").unwrap();
    let (_a, mut app) = leere_app();
    app.projekt_laden_sofort(&daten, &arbeit);
    assert_eq!(app.projekt().unwrap().ladefehler.len(), 2);
    assert!(ui(&app).find("2 Seiten nicht lesbar").is_ok());
}

#[test]
fn konfliktkopie_gemeldet() {
    let (_d, daten, arbeit) = gemeinsam::dickert();
    let name = "VI/SAM_9001 (conflicted copy 2026-12-01 093000).json";
    std::fs::copy(daten.join("VI/SAM_9001.json"), daten.join(name)).unwrap();
    let (_a, mut app) = leere_app();
    app.projekt_laden_sofort(&daten, &arbeit);
    let tab = app.projekt().unwrap();
    assert_eq!(tab.konfliktkopien, [name]);
    assert_eq!(tab.seiten.len(), 3, "nie als Seite geladen");
    assert!(!tab.bestand.contains_key(name));
    assert!(tab.ladefehler.is_empty());
    let mut ui = ui(&app);
    assert!(ui.find("1 Konfliktkopie gefunden").is_ok());
    ui.click("Im Ordner zeigen").expect("Aktion");
    let n: Vec<_> = ui.into_messages().collect();
    assert!(
        matches!(n.as_slice(), [Message::ImOrdnerZeigen(o)] if *o == tab.projekt.daten.join("VI")),
        "{n:?}"
    );
}

#[test]
fn leumundsbuch_gruppen_und_kopf() {
    let (dir, mut app) = leere_app();
    let daten = leumundsbuch(dir.path(), false);
    app.projekt_laden_sofort(&daten, &dir.path().join("arbeit"));
    let tab = app.projekt().unwrap();
    assert!(
        tab.zusaetze.iter().all(|z| z.id() == ZusatzId::Diktat),
        "freies Projekt ohne Zusätze"
    );
    assert_eq!(tab.seiten.len(), 25);
    assert_eq!(seiten::fotonummer(&tab.seiten[0]), "4588");
    senden(
        &mut app,
        Message::SeiteWaehlen("Heft 1/DSC04594.json".into()),
    );
    let mut ui = ui(&app);
    for text in [
        "Leumundsbuch 1846–1858",
        "25 Seiten",
        "Heft 1 · 4588–4599",
        "Heft 1 · 4600–4612",
        "4588",
        "4612",
        "4594 · Seite 7",
        "2 Zeilen",
    ] {
        assert!(ui.find(text).is_ok(), "„{text}“ fehlt");
    }
    // Ohne Zusatz Bildausschnitte keine Platzhalterzahl.
    assert!(ui.find("∿").is_err());
}

#[test]
fn platzhalter_zahl_vom_zusatz_bildausschnitte() {
    let (_d, _a, app, _, _) = app_mit_dickert();
    let tab = app.projekt().unwrap();
    let seite = &tab.bestand["VI/SAM_9001.json"];
    let zahlen: Vec<_> = tab
        .zusaetze
        .iter()
        .flat_map(|z| z.seiten_zahlen(seite))
        .collect();
    // Ungelesene Kurzschrift wie `kurz` der Python-App (pruefen.py:64-65, Task 31): ⟨?⟩
    // in Zeile 2 einmal und Zeile 5 zweimal, dazu die unsichere Kurzschrift-Stelle in
    // Zeile 4.
    assert_eq!(zahlen.len(), 1);
    assert_eq!((zahlen[0].zeichen, zahlen[0].zahl), ("∿", 4));
    let mut ui = ui(&app);
    assert!(ui.find("∿ 4").is_ok(), "Zahl in der Vorschau-Karte");
}

#[test]
fn doppelklick_oeffnet_pruefen() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    {
        let mut ui = ui(&app);
        ui.click("9002").expect("Kachel");
        ui.click("9002").expect("Kachel");
        let n: Vec<_> = ui.into_messages().collect();
        assert!(
            n.iter()
                .any(|m| matches!(m, Message::SeiteWaehlen(r) if r == "VI/SAM_9002.json")),
            "{n:?}"
        );
        assert!(
            n.iter()
                .any(|m| matches!(m, Message::SeiteOeffnen(r) if r == "VI/SAM_9002.json")),
            "Doppelklick öffnet: {n:?}"
        );
    }
    senden(&mut app, Message::SeiteOeffnen("VI/SAM_9002.json".into()));
    let tab = app.projekt().unwrap();
    assert_eq!(tab.workspace, Workspace::Pruefen);
    assert_eq!(tab.gewaehlt.as_deref(), Some("VI/SAM_9002.json"));
    assert_eq!(
        tab.offen.as_ref().map(|o| o.rel.as_str()),
        Some("VI/SAM_9002.json"),
        "frisch von der Platte geladen"
    );
    // „Prüfen“ in der Vorschau-Karte öffnet ebenso.
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Seiten));
    let mut ui = ui(&app);
    ui.click("Prüfen").expect("Knopf");
    let n: Vec<_> = ui.into_messages().collect();
    assert!(
        matches!(n.as_slice(), [Message::SeiteOeffnen(r)] if r == "VI/SAM_9002.json"),
        "{n:?}"
    );

    // Projekt mit leeren Seiten → Abschreiben.
    let (dir, mut app) = leere_app();
    let daten = leumundsbuch(dir.path(), true);
    app.projekt_laden_sofort(&daten, &dir.path().join("arbeit"));
    senden(
        &mut app,
        Message::SeiteOeffnen("Heft 1/DSC04600.json".into()),
    );
    assert_eq!(app.projekt().unwrap().workspace, Workspace::Abschreiben);
}

/// Seiten kommen einzeln zurück, die Liste füllt sich nach und nach in der Reihenfolge
/// der Seitendateien.
#[test]
fn seiten_kommen_einzeln() {
    let (_d, daten, arbeit) = gemeinsam::dickert();
    let (_a, mut app) = leere_app();
    let projekt = ort::projekt_aus_ordner(&daten, None, &arbeit).unwrap();
    let dateien = ort::seitendateien(&projekt).unwrap();
    let g: Geoeffnet = (projekt, dateien.clone(), Vec::new());
    // Der Task (die Lese-Arbeit) wird hier nicht ausgeführt; die Ergebnisse kommen von Hand.
    let _ = app.update(Message::ProjektGeoeffnet(daten.clone(), Ok(Box::new(g))));
    let tab = app.projekt().unwrap();
    let id = tab.id;
    assert_eq!(tab.laedt, Some((0, 3)));
    assert!(tab.seiten.is_empty());
    assert!(ui(&app).find("Seiten werden gelesen: 0 von 3").is_ok());

    let lesen = |rel: &str| {
        let pfad = &dateien.iter().find(|(r, _)| r == rel).unwrap().1;
        let bytes = std::fs::read(pfad).unwrap();
        Ok((
            Seite::aus_bytes(&bytes).unwrap(),
            lesepult_kern::format::stand(&bytes),
        ))
    };
    let _ = app.update(Message::SeiteGelesen {
        tab: id,
        rel: "VII/SAM_9010.json".into(),
        ergebnis: lesen("VII/SAM_9010.json"),
    });
    let tab = app.projekt().unwrap();
    assert_eq!(tab.laedt, Some((1, 3)));
    assert_eq!(tab.seiten.len(), 1);
    assert!(ui(&app).find("9010").is_ok(), "erste Kachel schon sichtbar");
    let _ = app.update(Message::SeiteGelesen {
        tab: id,
        rel: "VI/SAM_9001.json".into(),
        ergebnis: lesen("VI/SAM_9001.json"),
    });
    let _ = app.update(Message::SeiteGelesen {
        tab: id,
        rel: "VI/SAM_9002.json".into(),
        ergebnis: Err("Der Speicherort liefert VI/SAM_9002.json nicht (nach 20 s)".into()),
    });
    let tab = app.projekt().unwrap();
    assert_eq!(tab.laedt, None);
    let pfade: Vec<_> = tab.seiten.iter().map(|k| k.pfad.as_str()).collect();
    assert_eq!(
        pfade,
        ["VI/SAM_9001.json", "VI/SAM_9002.json", "VII/SAM_9010.json"]
    );
    assert_eq!(tab.ladefehler.len(), 1);
    // Ein Ergebnis für einen anderen (geschlossenen) Tab ändert nichts.
    let _ = app.update(Message::SeiteGelesen {
        tab: id + 1000,
        rel: "VI/SAM_9002.json".into(),
        ergebnis: lesen("VI/SAM_9002.json"),
    });
    assert_eq!(app.projekt().unwrap().ladefehler.len(), 1);
}

#[test]
fn vorschau_aus_arbeitskopie_im_bildspeicher() {
    let (_d, _a, mut app, _, arbeit) = app_mit_dickert();
    let kopie = arbeit.join("_bilder/VI/SAM_9001.jpg");
    testfoto(&kopie, 900, 1200, [240, 235, 220]);
    let id = app.projekt().unwrap().id;
    senden(&mut app, Message::SeiteWaehlen("VI/SAM_9001.json".into()));
    let (h1, groesse) = {
        let v = app
            .bilder
            .vorschau(id, "VI/SAM_9001.json")
            .expect("Vorschau");
        (v.bild.clone(), (v.breite, v.hoehe))
    };
    assert_eq!(groesse, (315, 420), "wie `thumbnail((320, 420))`");
    // Gleiche Datei, gleiche Änderungszeit: aus dem Speicher.
    senden(&mut app, Message::SeiteWaehlen("VI/SAM_9001.json".into()));
    let h2 = app
        .bilder
        .vorschau(id, "VI/SAM_9001.json")
        .unwrap()
        .bild
        .clone();
    assert_eq!(h1, h2, "nicht neu decodiert");
    // Neue Arbeitskopie (andere Änderungszeit) → neues Bild.
    testfoto(&kopie, 600, 600, [200, 200, 200]);
    let spaeter = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
    std::fs::File::options()
        .write(true)
        .open(&kopie)
        .unwrap()
        .set_modified(spaeter)
        .unwrap();
    senden(&mut app, Message::SeiteWaehlen("VI/SAM_9001.json".into()));
    let v = app.bilder.vorschau(id, "VI/SAM_9001.json").unwrap();
    assert_ne!(h1, v.bild);
    assert_eq!((v.breite, v.hoehe), (320, 320));
    // Ohne Arbeitskopie und ohne Fotoordner: Fehler an der Karte, kein Absturz.
    senden(&mut app, Message::SeiteWaehlen("VII/SAM_9010.json".into()));
    let tab = app.projekt().unwrap();
    assert!(app.bilder.vorschau(id, "VII/SAM_9010.json").is_none());
    let f = tab
        .vorschau_fehler
        .get("VII/SAM_9010.json")
        .expect("Fehler");
    assert!(f.contains("Fotoordner"), "{f}");
}

#[test]
fn karten_mit_vorschaubild_umschaltbar() {
    let (_d, _a, mut app, _, arbeit) = app_mit_dickert();
    testfoto(
        &arbeit.join("_bilder/VI/SAM_9002.jpg"),
        400,
        600,
        [230, 230, 220],
    );
    let id = app.projekt().unwrap().id;
    assert!(!app.projekt().unwrap().karten);
    {
        let mut ui = ui(&app);
        ui.click("Karten").expect("Umschalter");
        let n: Vec<_> = ui.into_messages().collect();
        assert!(
            matches!(n.as_slice(), [Message::SeitenKarten(true)]),
            "{n:?}"
        );
    }
    senden(&mut app, Message::SeitenKarten(true));
    assert!(app.projekt().unwrap().karten);
    // Vorschauen der sichtbaren Karten werden geladen.
    assert!(app.bilder.vorschau(id, "VI/SAM_9002.json").is_some());
    let mut ui = ui(&app);
    for text in [
        "Taufen Februar 1878",
        "Sterbefälle 1879",
        "geprüft",
        "in Bearbeitung",
    ] {
        assert!(ui.find(text).is_ok(), "„{text}“ fehlt");
    }
}

/// Vorschauen laufen über eine kleine Warteschlange (Task-20-Review a): nie mehr als
/// `VORSCHAU_ZAHL` zugleich, jede fertige stößt die nächste an.
#[test]
fn vorschauen_ueber_warteschlange() {
    let (dir, mut app) = leere_app();
    let daten = leumundsbuch(dir.path(), false);
    app.projekt_laden_sofort(&daten, &dir.path().join("arbeit"));
    let task = app.update(Message::SeitenKarten(true));
    let tab = app.projekt().unwrap();
    assert_eq!(tab.vorschauen_unterwegs(), VORSCHAU_ZAHL);
    assert_eq!(VORSCHAU_ZAHL, 4);
    assert_eq!(
        tab.vorschauen_wartend(),
        24 - VORSCHAU_ZAHL,
        "die ersten 24 Karten"
    );
    gemeinsam::ausfuehren(&mut app, task);
    let tab = app.projekt().unwrap();
    assert_eq!(
        (tab.vorschauen_unterwegs(), tab.vorschauen_wartend()),
        (0, 0)
    );
    // Ohne Arbeitskopie: jede der 24 Karten mit Fehler, die 25. noch nicht angefragt.
    assert_eq!(tab.vorschau_fehler.len(), 24);
    assert!(!tab.vorschau_fehler.contains_key("Heft 1/DSC04612.json"));
}

/// Karten hinter den ersten 24 laden ihre Vorschau, sobald sie ins Bild scrollen
/// (Task-20-Review c).
#[test]
fn karten_laden_beim_scrollen() {
    let (dir, mut app) = leere_app();
    let daten = leumundsbuch(dir.path(), false);
    app.projekt_laden_sofort(&daten, &dir.path().join("arbeit"));
    senden(&mut app, Message::SeitenKarten(true));
    assert!(
        !app.projekt()
            .unwrap()
            .vorschau_fehler
            .contains_key("Heft 1/DSC04612.json")
    );
    senden(
        &mut app,
        Message::SeitenGescrollt {
            oben: 1200.0,
            hoehe: 800.0,
            breite: 1000.0,
        },
    );
    assert!(
        app.projekt()
            .unwrap()
            .vorschau_fehler
            .contains_key("Heft 1/DSC04612.json")
    );
    // Das Fenster der sichtbaren Karten: Reihen zu 4 Karten (1000 px breit).
    assert_eq!(seiten::karten_fenster(0.0, 800.0, 1000.0, 100), 0..20);
    let f = seiten::karten_fenster(3000.0, 800.0, 1000.0, 100);
    assert!(
        f.start > 20 && f.start < 44 && f.end > 52 && f.end <= 72,
        "{f:?}"
    );
    assert_eq!(seiten::karten_fenster(1e9, 800.0, 1000.0, 30), 30..30);
    assert_eq!(
        seiten::karten_fenster(0.0, 0.0, 0.0, 3),
        0..3,
        "ohne Maße: Anfang"
    );
}

/// Bildschirmfotos zum Vergleich mit dem Entwurf „Seiten“ (nicht im normalen Lauf):
/// `cargo test -p lesepult-app --test seiten -- --ignored`; Ausgabe `target/bildschirmfotos/`.
#[test]
#[ignore]
fn bildschirmfotos() {
    use std::borrow::Cow;
    let ordner = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/bildschirmfotos");
    let foto = |app: &lesepult_app::app::App, name: &str| {
        let settings = iced::Settings {
            fonts: gestalt::stil::SCHRIFTEN
                .iter()
                .map(|f| Cow::Borrowed(*f))
                .collect(),
            default_font: gestalt::stil::SANS,
            ..Default::default()
        };
        let mut s =
            iced_test::simulator::Simulator::with_size(settings, gemeinsam::FENSTER, app.view());
        let bild = s.snapshot(&iced::Theme::Light).unwrap();
        let _ = std::fs::remove_file(ordner.join(format!("{name}.png")));
        assert!(bild.matches_image(ordner.join(name)).unwrap());
    };
    let (_d, daten, arbeit) = gemeinsam::dickert();
    std::fs::write(daten.join("VII/SAM_9011.json"), "{kaputt").unwrap();
    std::fs::copy(
        daten.join("VI/SAM_9001.json"),
        daten.join("VI/SAM_9001 (conflicted copy 2026-12-01 093000).json"),
    )
    .unwrap();
    testfoto(
        &arbeit.join("_bilder/VI/SAM_9001.jpg"),
        900,
        1200,
        [240, 235, 220],
    );
    testfoto(
        &arbeit.join("_bilder/VI/SAM_9002.jpg"),
        900,
        1200,
        [230, 232, 236],
    );
    let (_a, mut app) = leere_app();
    app.projekt_laden_sofort(&daten, &arbeit);
    senden(&mut app, Message::SeiteWaehlen("VI/SAM_9001.json".into()));
    foto(&app, "20-seiten-dickert");
    senden(&mut app, Message::SeitenKarten(true));
    foto(&app, "20-seiten-karten");

    let (dir, mut app) = leere_app();
    let daten = leumundsbuch(dir.path(), false);
    app.projekt_laden_sofort(&daten, &dir.path().join("arbeit"));
    senden(
        &mut app,
        Message::SeiteWaehlen("Heft 1/DSC04594.json".into()),
    );
    foto(&app, "20-seiten-leumundsbuch");
}
