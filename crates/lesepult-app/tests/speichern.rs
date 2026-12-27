//! Task 24: Speichern im Hintergrund, Notablage, Konfliktdialog, Stand der Seite,
//! Rückgängig und „erst speichern, dann wechseln oder schließen“ (Regel R38 neu).
//!
//! Zeit ist fest: `App::uhr` wird gestellt, `Takt` bekommt feste `Instant`s. Gespeichert
//! wird über `Takt` (die Aufgabe läuft in `gemeinsam::ausfuehren` wirklich auf einem
//! eigenen Thread und kommt als `Gespeichert` zurück) oder über
//! `App::speichern_sofort()`. Nur erfundene Seiten (`gemeinsam::dickert()`) unter
//! `tempfile`; nie die echte Nextcloud, nie die echten Einstellungen.

mod gemeinsam;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use gemeinsam::system::{HaengendeDatei, UnlesbareDatei};
use gemeinsam::{app_mit_dickert, ausfuehren, leere_app, senden};
use iced::futures::StreamExt;
use iced::{Task, window};
use lesepult_app::app::{App, Dialog, Message, Schliessen, Tab};
use lesepult_app::pruefen::OffeneSeite;
use lesepult_app::speicherdienst::{
    HAENGT, NOTFASSUNG_OFFEN, SpeicherStatus, nicht_gespeichert_text, standard_schreiber,
};
use lesepult_app::verlauf::{GRENZE, Verlauf};
use lesepult_kern::format::stand;
use lesepult_kern::ids::zeile_nach_id;
use lesepult_kern::notablage::Notablage;
use lesepult_kern::ort::Projekt;
use lesepult_kern::seite::{Seite, SeitenStand};
use lesepult_kern::speichern::{SpeicherFehler, speichern, speichern_mit};
use serde_json::{Value, json};

const SAM_9001: &str = "VI/SAM_9001.json";
const SAM_9002: &str = "VI/SAM_9002.json";
const SAM_9010: &str = "VII/SAM_9010.json";

/// Fester Zeitpunkt der Tests (Uhr der App): 4. Dezember 2026, 14:02:05.
const ZEIT: &str = "2026-12-04T14:02:05";
const STEMPEL: &str = "20261204-140205";

fn oeffnen(app: &mut App, rel: &str) {
    senden(app, Message::SeiteOeffnen(rel.into()));
    assert_eq!(offen(app).rel, rel, "{:?} {:?}", app.meldung, app.dialog);
}

fn offen(app: &App) -> &OffeneSeite {
    app.projekt().unwrap().offen.as_ref().expect("Seite offen")
}

fn offen_mut(app: &mut App) -> &mut OffeneSeite {
    app.projekt_mut().unwrap().offen.as_mut().unwrap()
}

fn meldung(app: &App) -> String {
    app.meldung
        .as_ref()
        .map(|m| m.text.clone())
        .unwrap_or_default()
}

fn lesen(pfad: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(pfad).unwrap()).unwrap()
}

/// Stellt die Uhr der App auf `t` und den festen Tag.
fn uhr(app: &App, t: Instant) {
    app.uhr.stellen(t, ZEIT);
}

/// Eine Änderung über den gewöhnlichen Weg (Alt+Klick: Spaltenanfang).
fn aendern(app: &mut App, x: f64) {
    senden(app, Message::FotoSpalte(x));
}

/// Führt `task` aus wie `gemeinsam::ausfuehren`; `true`, wenn dabei `Exit` kam.
fn ausfuehren_beendet(app: &mut App, task: Task<Message>) -> bool {
    let mut beendet = false;
    let mut offen = vec![task];
    while let Some(t) = offen.pop() {
        let Some(strom) = iced_runtime::task::into_stream(t) else {
            continue;
        };
        for aktion in iced::futures::executor::block_on(strom.collect::<Vec<_>>()) {
            match aktion {
                iced_runtime::Action::Output(m) => offen.push(app.update(m)),
                iced_runtime::Action::Exit => beendet = true,
                _ => {}
            }
        }
    }
    beendet
}

/// Schreiber, der beim Umbenennen `n` Mal mit `art` scheitert (Sperre über den Haken
/// `speichern_mit` des Kerns, ohne zu warten), danach normal speichert. Zählt die Aufrufe.
fn scheiternder_schreiber(app: &mut App, n: usize, art: std::io::ErrorKind) -> Arc<AtomicUsize> {
    let aufrufe = Arc::new(AtomicUsize::new(0));
    let zaehler = aufrufe.clone();
    app.schreiber = Arc::new(
        move |p: &Projekt, rel: &str, s: &Seite, erwartet: Option<&str>, zeit: &str| {
            let k = zaehler.fetch_add(1, Ordering::SeqCst);
            speichern_mit(
                p,
                rel,
                s,
                erwartet,
                zeit,
                &mut |von, nach| {
                    if k < n {
                        Err(std::io::Error::from(art))
                    } else {
                        std::fs::rename(von, nach)
                    }
                },
                &mut |_| {},
            )
        },
    );
    aufrufe
}

/// Die unveränderte Testseite im Kern (Quelle der Kopie).
fn app_quelle(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../lesepult-kern/tests/daten/projekte/dickert")
        .join(rel)
}

fn notablage(a: &tempfile::TempDir) -> Notablage {
    Notablage::neu(a.path().join("notablage"))
}

fn sicherung(arbeit: &Path, name: &str) -> PathBuf {
    arbeit.join("_sicherung").join("VI").join(name)
}

// ---------- Speichern nach der Pause ----------

#[test]
fn speichert_nach_pause() {
    let (_d, a, mut app, daten, arbeit) = app_mit_dickert();
    let t0 = Instant::now();
    uhr(&app, t0);
    oeffnen(&mut app, SAM_9001);
    let datei = daten.join(SAM_9001);
    let vorher = std::fs::read(&datei).unwrap();
    assert_eq!(offen(&app).speicher, SpeicherStatus::Sauber);

    // Erste Änderung an einer nicht begonnenen Seite (pruefen.html:1013), über einen Weg
    // ohne eigene Meldung (etwa einen Zusatz).
    offen_mut(&mut app).aendern(|s| {
        s.doc_mut()
            .insert("tabstopps".into(), json!([0.3, 0.42, 0.62]));
    });
    senden(&mut app, Message::ZeileRunter);
    assert!(offen(&app).geaendert);
    assert_eq!(offen(&app).speicher, SpeicherStatus::Offen);
    assert_eq!(
        offen(&app).speicher.text().as_deref(),
        Some("Änderungen offen")
    );
    assert_eq!(meldung(&app), "Seite ist jetzt „in Bearbeitung“");
    assert_eq!(
        offen(&app).seite.stand_der_seite(),
        SeitenStand::Bearbeitung
    );
    // Hat die Aktion eine eigene Meldung, behält sie das letzte Wort (pruefen.html:938).
    senden(&mut app, Message::FotoSpalte(0.3));
    assert_eq!(meldung(&app), "Spaltenanfang entfernt");
    senden(&mut app, Message::FotoSpalte(0.3));
    assert_eq!(
        notablage(&a).liste().len(),
        1,
        "Notablage bei jeder Änderung"
    );

    // Vor 1,2 s wird nicht geschrieben.
    senden(&mut app, Message::Takt(t0 + Duration::from_millis(1000)));
    assert_eq!(std::fs::read(&datei).unwrap(), vorher);
    assert!(offen(&app).geaendert);

    senden(&mut app, Message::Takt(t0 + Duration::from_millis(1250)));
    let bytes = std::fs::read(&datei).unwrap();
    assert_ne!(bytes, vorher);
    let j: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(j["tabstopps"], json!([0.3, 0.42, 0.62]));
    assert_eq!(j["status"], "bearbeitung");
    assert_eq!(j["bearbeitet"], "2026-12-04");
    assert!(!offen(&app).geaendert);
    assert_eq!(
        offen(&app).speicher,
        SpeicherStatus::Gespeichert("14:02".into())
    );
    assert_eq!(
        offen(&app).speicher.text().as_deref(),
        Some("Gespeichert 14:02")
    );
    // R14: neuer `stand` aus den geschriebenen Bytes.
    assert_eq!(offen(&app).stand.as_deref(), Some(stand(&bytes).as_str()));
    assert!(sicherung(&arbeit, &format!("SAM_9001.{STEMPEL}.json")).is_file());
    assert!(notablage(&a).liste().is_empty(), "nach Erfolg entfernt");
    // Die Übersicht kennt den neuen Stand.
    let kurz = app
        .projekt()
        .unwrap()
        .seiten
        .iter()
        .find(|k| k.pfad == SAM_9001)
        .unwrap()
        .clone();
    assert_eq!(kurz.stand, SeitenStand::Bearbeitung);

    // Zweites Speichern: der neue `stand` ist die Erwartung, kein Konflikt.
    let t1 = t0 + Duration::from_secs(10);
    uhr(&app, t1);
    aendern(&mut app, 0.8);
    senden(&mut app, Message::Takt(t1 + Duration::from_secs(2)));
    assert!(!offen(&app).geaendert, "{:?}", offen(&app).speicher);
    assert_eq!(lesen(&datei)["tabstopps"], json!([0.3, 0.42, 0.62, 0.8]));
    assert!(app.dialog.is_none());
}

#[test]
fn ohne_aenderung_kein_schreiben() {
    let (_d, a, mut app, daten, arbeit) = app_mit_dickert();
    let t0 = Instant::now();
    uhr(&app, t0);
    oeffnen(&mut app, SAM_9001);
    let datei = daten.join(SAM_9001);
    let vorher = std::fs::read(&datei).unwrap();
    // Ansehen, wählen, zoomen ist keine Änderung.
    senden(&mut app, Message::ZeileRunter);
    senden(&mut app, Message::NaechsteStelle);
    senden(&mut app, Message::MarkenUmschalten);
    senden(&mut app, Message::Takt(t0 + Duration::from_secs(60)));
    senden(&mut app, Message::JetztSpeichern);
    let t = app.speichern_sofort();
    ausfuehren(&mut app, t);
    assert_eq!(std::fs::read(&datei).unwrap(), vorher);
    assert!(!arbeit.join("_sicherung").exists());
    assert!(notablage(&a).liste().is_empty());
    assert_eq!(offen(&app).speicher, SpeicherStatus::Sauber);
    // Seite wechseln und Tab schließen ohne Änderung schreiben nichts.
    oeffnen(&mut app, SAM_9002);
    senden(&mut app, Message::TabSchliessen(1));
    assert_eq!(app.tabs.len(), 1);
    assert_eq!(std::fs::read(&datei).unwrap(), vorher);
    assert!(!arbeit.join("_sicherung").exists());
}

/// R27: ids gleich nach dem Laden im Speicher, geschrieben nur mit dem Speichern.
#[test]
fn ids_beim_speichern_vergeben() {
    let (_d, _a, mut app, daten, _) = app_mit_dickert();
    let t0 = Instant::now();
    uhr(&app, t0);
    let datei = daten.join(SAM_9001);
    assert!(!std::fs::read_to_string(&datei).unwrap().contains("\"id\""));
    oeffnen(&mut app, SAM_9001);
    let o = offen(&app);
    assert!(!o.geaendert, "ids vergeben ist keine Änderung");
    let ids: Vec<String> = (0..o.seite.zeilen_anzahl())
        .map(|i| o.seite.ansicht(i).unwrap().id.expect("id im Speicher"))
        .collect();
    assert!(ids.iter().all(|id| id.starts_with("z-")));
    assert_eq!(zeile_nach_id(&o.seite, &ids[3]), Some(3));
    assert!(
        !std::fs::read_to_string(&datei).unwrap().contains("\"id\""),
        "Laden allein schreibt nie"
    );

    // Eine neue Zeile ohne id bekommt ihre id beim Speichern.
    offen_mut(&mut app).aendern(|s| {
        s.doc_mut()["zeilen"]
            .as_array_mut()
            .unwrap()
            .push(json!({"n": 13, "text": "Anna Muster"}));
    });
    senden(&mut app, Message::Takt(t0 + Duration::from_secs(2)));
    assert!(!offen(&app).geaendert);
    let j = lesen(&datei);
    let zeilen = j["zeilen"].as_array().unwrap();
    for (i, id) in ids.iter().enumerate() {
        assert_eq!(zeilen[i]["id"], json!(id), "dieselben ids wie im Speicher");
    }
    // Kurzschrift liest nur ein Mensch: `⟨?⟩` und jeder Text bleiben beim Speichern gleich.
    let original: Value =
        serde_json::from_slice(&std::fs::read(app_quelle(SAM_9001)).unwrap()).unwrap();
    for (i, z) in original["zeilen"].as_array().unwrap().iter().enumerate() {
        assert_eq!(zeilen[i]["text"], z["text"]);
    }
    assert!(zeilen[1]["text"].as_str().unwrap().contains("⟨?⟩"));
    let neu = zeilen[12]["id"].as_str().unwrap();
    assert!(neu.starts_with("z-") && !ids.contains(&neu.to_string()));
    // Die id steht vorn, der Rest der Zeile bleibt in seiner Reihenfolge.
    let schluessel: Vec<&String> = zeilen[1].as_object().unwrap().keys().collect();
    assert_eq!(schluessel[0], "id");
    assert_eq!(schluessel[1], "n");
    // Nur diese Seite: die anderen bleiben ohne ids.
    assert!(
        !std::fs::read_to_string(daten.join(SAM_9002))
            .unwrap()
            .contains("\"id\"")
    );
}

// ---------- Konflikt (Review Focus 2) ----------

/// Fremde Änderung auf der Platte: nie überschreiben; „Neu laden“ legt erst meine
/// Fassung als `….meine.json` in `_sicherung`, dann die neue Fassung.
#[test]
fn konflikt_laden_sichert_meine_fassung() {
    let (_d, a, mut app, daten, arbeit) = app_mit_dickert();
    let t0 = Instant::now();
    uhr(&app, t0);
    oeffnen(&mut app, SAM_9001);
    let datei = daten.join(SAM_9001);
    aendern(&mut app, 0.3);
    // Jemand anderes (Python, Nextcloud) schreibt inzwischen.
    let mut fremd = lesen(&datei);
    fremd["seite_kopf"] = json!("Taufen Februar 1878");
    let fremd_text = serde_json::to_string_pretty(&fremd).unwrap();
    std::fs::write(&datei, &fremd_text).unwrap();

    senden(&mut app, Message::Takt(t0 + Duration::from_secs(2)));
    assert_eq!(
        std::fs::read_to_string(&datei).unwrap(),
        fremd_text,
        "nicht überschrieben"
    );
    assert_eq!(offen(&app).speicher, SpeicherStatus::Konflikt);
    assert!(offen(&app).geaendert);
    let tab = app.projekt().unwrap().id;
    assert_eq!(
        app.dialog,
        Some(Dialog::Konflikt {
            tab,
            bestaetigen: false
        })
    );
    let abgelegt = notablage(&a).liste();
    assert_eq!(abgelegt.len(), 1, "Notablage bleibt");
    assert_eq!(
        abgelegt[0].seite.doc()["tabstopps"],
        json!([0.3, 0.42, 0.62])
    );
    // Pausiert: kein weiterer Versuch.
    senden(&mut app, Message::Takt(t0 + Duration::from_secs(30)));
    assert_eq!(std::fs::read_to_string(&datei).unwrap(), fremd_text);

    senden(&mut app, Message::KonfliktNeuLaden);
    let meine = sicherung(&arbeit, &format!("SAM_9001.{STEMPEL}.meine.json"));
    assert!(
        meine.is_file(),
        "meine Fassung gesichert: {:?}",
        app.meldung
    );
    let m = lesen(&meine);
    assert_eq!(m["tabstopps"], json!([0.3, 0.42, 0.62]));
    assert_eq!(m["seite_kopf"], "Taufen Januar 1878");
    // Jetzt die neue Fassung, ohne Änderung, ohne Notablage.
    let o = offen(&app);
    assert_eq!(o.seite.text_feld("seite_kopf"), Some("Taufen Februar 1878"));
    assert!(!o.geaendert);
    assert_eq!(o.speicher, SpeicherStatus::Sauber);
    assert_eq!(
        o.stand.as_deref(),
        Some(stand(fremd_text.as_bytes()).as_str())
    );
    assert!(
        o.verlauf.rueckgaengig_text().is_none(),
        "Verlauf der alten Fassung weg"
    );
    assert!(app.dialog.is_none());
    assert!(notablage(&a).liste().is_empty());
    assert_eq!(std::fs::read_to_string(&datei).unwrap(), fremd_text);
    assert!(meldung(&app).contains("_sicherung"), "{}", meldung(&app));
}

/// „Später“: weiter bearbeiten, Speichern pausiert, Status „Konflikt“. „Meine Fassung
/// behalten“ nur nach zweiter Bestätigung; die fremde Fassung landet in `_sicherung`.
#[test]
fn konflikt_spaeter_und_meine_behalten() {
    let (_d, a, mut app, daten, arbeit) = app_mit_dickert();
    let t0 = Instant::now();
    uhr(&app, t0);
    oeffnen(&mut app, SAM_9001);
    let datei = daten.join(SAM_9001);
    aendern(&mut app, 0.3);
    let mut fremd = lesen(&datei);
    fremd["seite_kopf"] = json!("Fremd");
    let fremd_text = serde_json::to_string_pretty(&fremd).unwrap();
    std::fs::write(&datei, &fremd_text).unwrap();
    senden(&mut app, Message::Takt(t0 + Duration::from_secs(2)));
    let tab = app.projekt().unwrap().id;

    senden(&mut app, Message::KonfliktSpaeter);
    assert!(app.dialog.is_none());
    assert_eq!(offen(&app).speicher, SpeicherStatus::Konflikt);
    assert_eq!(offen(&app).speicher.text().as_deref(), Some("Konflikt"));
    // Weiter bearbeiten geht, gespeichert wird nicht, die Notablage folgt.
    aendern(&mut app, 0.8);
    assert_eq!(offen(&app).speicher, SpeicherStatus::Konflikt);
    senden(&mut app, Message::Takt(t0 + Duration::from_secs(30)));
    assert_eq!(std::fs::read_to_string(&datei).unwrap(), fremd_text);
    assert_eq!(
        notablage(&a).liste()[0].seite.doc()["tabstopps"],
        json!([0.3, 0.42, 0.62, 0.8])
    );
    // Strg+S zeigt den Dialog wieder, statt zu schreiben.
    senden(&mut app, Message::JetztSpeichern);
    assert_eq!(
        app.dialog,
        Some(Dialog::Konflikt {
            tab,
            bestaetigen: false
        })
    );
    assert_eq!(std::fs::read_to_string(&datei).unwrap(), fremd_text);

    // Erster Klick fragt nur nach.
    senden(&mut app, Message::KonfliktMeineBehalten);
    assert_eq!(
        app.dialog,
        Some(Dialog::Konflikt {
            tab,
            bestaetigen: true
        })
    );
    assert_eq!(std::fs::read_to_string(&datei).unwrap(), fremd_text);
    // Zweiter Klick: Stand der Platte neu lesen, meine Fassung schreiben.
    senden(&mut app, Message::KonfliktMeineBehalten);
    assert!(app.dialog.is_none());
    let j = lesen(&datei);
    assert_eq!(j["tabstopps"], json!([0.3, 0.42, 0.62, 0.8]));
    assert_eq!(j["seite_kopf"], "Taufen Januar 1878");
    assert!(!offen(&app).geaendert);
    assert!(matches!(
        offen(&app).speicher,
        SpeicherStatus::Gespeichert(_)
    ));
    let gesichert =
        std::fs::read_to_string(sicherung(&arbeit, &format!("SAM_9001.{STEMPEL}.json"))).unwrap();
    assert_eq!(
        gesichert, fremd_text,
        "die fremde Fassung liegt in _sicherung"
    );
    assert!(notablage(&a).liste().is_empty());
}

// ---------- Fehler und neuer Versuch ----------

#[test]
fn fehler_wiederholt_nach_5_s() {
    let (_d, a, mut app, daten, _) = app_mit_dickert();
    let aufrufe = scheiternder_schreiber(&mut app, 1, std::io::ErrorKind::PermissionDenied);
    let t0 = Instant::now();
    uhr(&app, t0);
    oeffnen(&mut app, SAM_9001);
    let datei = daten.join(SAM_9001);
    let vorher = std::fs::read(&datei).unwrap();
    aendern(&mut app, 0.3);

    let t1 = t0 + Duration::from_secs(2);
    uhr(&app, t1);
    senden(&mut app, Message::Takt(t1));
    assert_eq!(aufrufe.load(Ordering::SeqCst), 1);
    let SpeicherStatus::Fehler {
        text,
        naechster_versuch,
    } = offen(&app).speicher.clone()
    else {
        panic!("{:?}", offen(&app).speicher)
    };
    assert_eq!(text, SpeicherFehler::Gesperrt.to_string());
    assert_eq!(naechster_versuch, t1 + Duration::from_secs(5));
    assert!(
        offen(&app)
            .speicher
            .text()
            .unwrap()
            .starts_with("Nicht gespeichert: Die Datei ist gerade gesperrt")
    );
    assert!(offen(&app).geaendert);
    assert_eq!(std::fs::read(&datei).unwrap(), vorher);
    assert_eq!(notablage(&a).liste().len(), 1, "Notablage bleibt");

    senden(&mut app, Message::Takt(t1 + Duration::from_millis(4900)));
    assert_eq!(aufrufe.load(Ordering::SeqCst), 1, "noch nicht");
    senden(&mut app, Message::Takt(t1 + Duration::from_millis(5000)));
    assert_eq!(aufrufe.load(Ordering::SeqCst), 2, "nach 5 s");
    assert!(!offen(&app).geaendert);
    assert_eq!(lesen(&datei)["tabstopps"], json!([0.3, 0.42, 0.62]));
    assert!(notablage(&a).liste().is_empty());

    // „jetzt versuchen“ (Strg+S) wartet die 5 s nicht ab.
    let aufrufe = scheiternder_schreiber(&mut app, 1, std::io::ErrorKind::Other);
    aendern(&mut app, 0.8);
    senden(&mut app, Message::Takt(t1 + Duration::from_secs(20)));
    assert!(matches!(
        offen(&app).speicher,
        SpeicherStatus::Fehler { .. }
    ));
    senden(&mut app, Message::JetztSpeichern);
    assert_eq!(aufrufe.load(Ordering::SeqCst), 2);
    assert!(!offen(&app).geaendert);
}

/// Revisionszähler: Eine Änderung während des Speicherns bleibt offen und wird danach
/// gespeichert; die Notablage bleibt bis dahin.
#[test]
fn aenderung_waehrend_speichern_bleibt_offen() {
    let (_d, a, mut app, daten, _) = app_mit_dickert();
    let t0 = Instant::now();
    uhr(&app, t0);
    oeffnen(&mut app, SAM_9001);
    let datei = daten.join(SAM_9001);
    aendern(&mut app, 0.3);
    let t1 = t0 + Duration::from_secs(2);
    uhr(&app, t1);
    // Speichern startet, das Ergebnis ist noch unterwegs …
    let laeuft = app.update(Message::Takt(t1));
    assert_eq!(offen(&app).speicher, SpeicherStatus::Laeuft);
    // … höchstens ein Speichervorgang je Seite …
    let nichts = app.update(Message::Takt(t1 + Duration::from_secs(5)));
    assert!(gemeinsam::nachrichten(nichts).is_empty());
    // … und eine neue Änderung kommt dazwischen.
    aendern(&mut app, 0.8);
    ausfuehren(&mut app, laeuft);
    assert_eq!(
        lesen(&datei)["tabstopps"],
        json!([0.3, 0.42, 0.62]),
        "erste Fassung"
    );
    assert!(offen(&app).geaendert, "die neuere Änderung ist noch offen");
    assert_eq!(offen(&app).speicher, SpeicherStatus::Offen);
    assert_eq!(
        notablage(&a).liste()[0].seite.doc()["tabstopps"],
        json!([0.3, 0.42, 0.62, 0.8])
    );
    senden(&mut app, Message::Takt(t1 + Duration::from_secs(3)));
    assert!(!offen(&app).geaendert);
    assert_eq!(lesen(&datei)["tabstopps"], json!([0.3, 0.42, 0.62, 0.8]));
    assert!(notablage(&a).liste().is_empty());
}

// ---------- Notablage ----------

#[test]
fn notablage_beim_start_angeboten() {
    let (_d, a, mut app, daten, _) = app_mit_dickert();
    let t0 = Instant::now();
    uhr(&app, t0);
    oeffnen(&mut app, SAM_9001);
    aendern(&mut app, 0.3);
    let datei = daten.join(SAM_9001);
    let vorher = std::fs::read(&datei).unwrap();
    // Absturz: die App ist weg, ohne zu speichern.
    drop(app);
    assert_eq!(std::fs::read(&datei).unwrap(), vorher);

    let mut app = App::mit_einstellungen(Some(a.path().join("einstellungen.json")));
    uhr(&app, t0);
    let t = app.notablage_lesen();
    ausfuehren(&mut app, t);
    assert_eq!(app.dialog, Some(Dialog::Notablage));
    assert_eq!(app.notablage_angebot.len(), 1);
    assert_eq!(app.notablage_angebot[0].rel, SAM_9001);

    senden(&mut app, Message::NotablageWiederherstellen(0));
    assert!(app.dialog.is_none());
    assert_eq!(offen(&app).rel, SAM_9001, "{:?}", app.meldung);
    assert!(offen(&app).geaendert, "als Änderung übernommen");
    assert_eq!(
        offen(&app).seite.doc()["tabstopps"],
        json!([0.3, 0.42, 0.62])
    );
    // Erwartung ist der abgelegte `stand`, nicht der frisch gelesene.
    assert_eq!(offen(&app).stand.as_deref(), Some(stand(&vorher).as_str()));
    // Gespeichert wird mit Konfliktprüfung gegen den abgelegten `stand`.
    let t = app.speichern_sofort();
    ausfuehren(&mut app, t);
    assert!(!offen(&app).geaendert, "{:?}", offen(&app).speicher);
    assert_eq!(lesen(&datei)["tabstopps"], json!([0.3, 0.42, 0.62]));
    assert!(notablage(&a).liste().is_empty());
}

/// Wiederherstellen, wenn die Seite inzwischen anderswo geändert wurde: Konfliktdialog,
/// nichts wird überschrieben.
#[test]
fn notablage_wiederherstellen_mit_konflikt() {
    let (_d, a, mut app, daten, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    aendern(&mut app, 0.3);
    drop(app);
    let datei = daten.join(SAM_9001);
    let mut fremd = lesen(&datei);
    fremd["seite_kopf"] = json!("Fremd");
    let fremd_text = serde_json::to_string_pretty(&fremd).unwrap();
    std::fs::write(&datei, &fremd_text).unwrap();

    let mut app = App::mit_einstellungen(Some(a.path().join("einstellungen.json")));
    let t = app.notablage_lesen();
    ausfuehren(&mut app, t);
    senden(&mut app, Message::NotablageWiederherstellen(0));
    let t = app.speichern_sofort();
    ausfuehren(&mut app, t);
    assert_eq!(std::fs::read_to_string(&datei).unwrap(), fremd_text);
    assert_eq!(offen(&app).speicher, SpeicherStatus::Konflikt);
    assert!(matches!(app.dialog, Some(Dialog::Konflikt { .. })));
    assert_eq!(notablage(&a).liste().len(), 1);
}

/// „Verwerfen“ entfernt nur den Eintrag der Notablage, nie eine Seite.
#[test]
fn notablage_verwerfen_entfernt_nur_den_eintrag() {
    let (_d, a, mut app, daten, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    aendern(&mut app, 0.3);
    drop(app);
    let datei = daten.join(SAM_9001);
    let vorher = std::fs::read(&datei).unwrap();
    let mut app = App::mit_einstellungen(Some(a.path().join("einstellungen.json")));
    let t = app.notablage_lesen();
    ausfuehren(&mut app, t);
    senden(&mut app, Message::NotablageVerwerfen(0));
    assert!(app.dialog.is_none());
    assert!(app.notablage_angebot.is_empty());
    assert!(notablage(&a).liste().is_empty());
    assert_eq!(std::fs::read(&datei).unwrap(), vorher);
    assert!(daten.join(SAM_9002).is_file());
}

/// Ohne Notablage-Einträge kein Dialog beim Start.
#[test]
fn ohne_notablage_kein_angebot() {
    let (_a, mut app) = leere_app();
    let t = app.notablage_lesen();
    ausfuehren(&mut app, t);
    assert!(app.dialog.is_none());
}

// ---------- Stand der Seite ----------

#[test]
fn g_schaltet_geprueft() {
    let (_d, a, mut app, daten, _) = app_mit_dickert();
    let t0 = Instant::now();
    uhr(&app, t0);
    oeffnen(&mut app, SAM_9001);
    let datei = daten.join(SAM_9001);
    assert_eq!(offen(&app).seite.stand_der_seite(), SeitenStand::Offen);

    senden(&mut app, Message::StandUmschalten);
    assert_eq!(offen(&app).seite.stand_der_seite(), SeitenStand::Geprueft);
    assert_eq!(meldung(&app), "Seite: geprüft");
    assert!(offen(&app).geaendert, "über den zentralen Änderungsweg");
    assert_eq!(notablage(&a).liste().len(), 1);
    assert!(offen(&app).verlauf.rueckgaengig_text().is_some());
    // Wie pruefen.html:1009 sofort gespeichert (nächster Takt).
    senden(&mut app, Message::Takt(t0));
    let j = lesen(&datei);
    assert_eq!(j["status"], "geprueft");
    assert_eq!(j["geprueft"], true);
    assert!(
        j.get("bearbeitet").is_none(),
        "Stand setzen ist kein Bearbeiten"
    );

    senden(&mut app, Message::StandUmschalten);
    assert_eq!(
        offen(&app).seite.stand_der_seite(),
        SeitenStand::Bearbeitung
    );
    assert_eq!(meldung(&app), "Seite: in Bearbeitung");
    senden(&mut app, Message::Takt(t0));
    assert_eq!(lesen(&datei)["status"], "bearbeitung");
    assert_eq!(lesen(&datei)["geprueft"], false);

    senden(&mut app, Message::StandSetzen(SeitenStand::Offen));
    assert_eq!(offen(&app).seite.stand_der_seite(), SeitenStand::Offen);
    senden(&mut app, Message::Takt(t0));
    assert_eq!(lesen(&datei)["status"], "offen");
    // Derselbe Stand noch einmal ist keine Änderung.
    senden(&mut app, Message::StandSetzen(SeitenStand::Offen));
    assert!(!offen(&app).geaendert);

    // R40: während eine andere Seite lädt, ändert g nichts.
    let laden = app.update(Message::SeiteOeffnen(SAM_9010.into()));
    senden(&mut app, Message::StandUmschalten);
    assert_eq!(offen(&app).seite.stand_der_seite(), SeitenStand::Offen);
    ausfuehren(&mut app, laden);
    assert_eq!(offen(&app).rel, SAM_9010);
}

// ---------- Rückgängig ----------

#[test]
fn rueckgaengig_und_wiederholen() {
    let (_d, _a, mut app, daten, _) = app_mit_dickert();
    let t0 = Instant::now();
    uhr(&app, t0);
    oeffnen(&mut app, SAM_9001);
    assert!(app.projekt().unwrap().rueckgaengig_text().is_none());
    let original = offen(&app).seite.clone();

    aendern(&mut app, 0.3);
    // Ein zweiter Klick im selben Augenblick gehört zum selben Schritt.
    uhr(&app, t0 + Duration::from_millis(300));
    aendern(&mut app, 0.85);
    uhr(&app, t0 + Duration::from_secs(5));
    aendern(&mut app, 0.2);
    let tab = app.projekt().unwrap();
    assert_eq!(tab.rueckgaengig_text(), Some("Spaltenanfang"));
    assert!(tab.wiederholen_text().is_none());
    assert_eq!(offen(&app).verlauf.zurueck.len(), 2);

    senden(&mut app, Message::Rueckgaengig);
    assert_eq!(offen(&app).tabstopps(), vec![0.3, 0.42, 0.62, 0.85]);
    assert!(
        offen(&app).geaendert,
        "Rückgängig ist eine Änderung (Speichern, Notablage)"
    );
    assert_eq!(
        app.projekt().unwrap().wiederholen_text(),
        Some("Spaltenanfang")
    );
    senden(&mut app, Message::Rueckgaengig);
    assert_eq!(
        offen(&app).seite,
        original,
        "auch der Stand ist wieder „nicht begonnen“"
    );
    assert!(app.projekt().unwrap().rueckgaengig_text().is_none());
    senden(&mut app, Message::Rueckgaengig); // nichts mehr
    assert_eq!(offen(&app).seite, original);

    senden(&mut app, Message::Wiederholen);
    assert_eq!(offen(&app).tabstopps(), vec![0.3, 0.42, 0.62, 0.85]);
    senden(&mut app, Message::Wiederholen);
    assert_eq!(offen(&app).tabstopps(), vec![0.2, 0.3, 0.42, 0.62, 0.85]);
    senden(&mut app, Message::Rueckgaengig);
    // Eine neue Änderung löscht „Wiederholen“.
    uhr(&app, t0 + Duration::from_secs(20));
    aendern(&mut app, 0.95);
    assert!(app.projekt().unwrap().wiederholen_text().is_none());

    // Gespeichert wird, was zuletzt gilt.
    senden(&mut app, Message::Takt(t0 + Duration::from_secs(30)));
    assert_eq!(
        lesen(&daten.join(SAM_9001))["tabstopps"],
        json!([0.3, 0.42, 0.62, 0.85, 0.95])
    );
    // Eine andere Seite öffnen leert den Verlauf (wie pruefen.html: je Seite).
    oeffnen(&mut app, SAM_9002);
    assert!(app.projekt().unwrap().rueckgaengig_text().is_none());
    oeffnen(&mut app, SAM_9001);
    assert!(app.projekt().unwrap().rueckgaengig_text().is_none());
}

#[test]
fn verlauf_hoechstens_100() {
    let mut v = Verlauf::default();
    let t0 = Instant::now();
    let seite =
        |i: usize| Seite::aus_bytes(format!("{{\"zeilen\": [], \"i\": {i}}}").as_bytes()).unwrap();
    for i in 0..150 {
        v.merken(
            seite(i),
            "Änderung",
            t0 + Duration::from_secs(10 * i as u64),
        );
    }
    assert_eq!(GRENZE, 100);
    assert_eq!(v.zurueck.len(), 100);
    assert_eq!(v.zurueck[0].seite, seite(50), "die ältesten fallen weg");
    // Innerhalb der Bündelzeit und mit gleichem Text kein neuer Schritt.
    let mut w = Verlauf::default();
    w.merken(seite(0), "Text", t0);
    w.merken(seite(1), "Text", t0 + Duration::from_millis(500));
    w.merken(seite(2), "Text", t0 + Duration::from_millis(900));
    assert_eq!(w.zurueck.len(), 1);
    w.merken(seite(3), "Stand", t0 + Duration::from_millis(1000));
    assert_eq!(w.zurueck.len(), 2, "anderer Text: neuer Schritt");
    w.merken(seite(4), "Stand", t0 + Duration::from_millis(5000));
    assert_eq!(w.zurueck.len(), 3, "nach einer Pause: neuer Schritt");
}

// ---------- Erst speichern, dann wechseln oder schließen (R38 neu) ----------

#[test]
fn wechsel_und_schliessen_speichern_vorher() {
    let (_d, _a, mut app, daten, _) = app_mit_dickert();
    let t0 = Instant::now();
    uhr(&app, t0);
    let datei = daten.join(SAM_9001);
    oeffnen(&mut app, SAM_9001);

    // Seite wechseln: erst gespeichert, dann die neue Seite.
    aendern(&mut app, 0.3);
    oeffnen(&mut app, SAM_9002);
    assert_eq!(lesen(&datei)["tabstopps"], json!([0.3, 0.42, 0.62]));
    assert!(app.dialog.is_none());

    // Dieselbe Seite neu öffnen: gespeichert und frisch geladen.
    oeffnen(&mut app, SAM_9001);
    aendern(&mut app, 0.8);
    oeffnen(&mut app, SAM_9001);
    assert!(!offen(&app).geaendert);
    assert_eq!(offen(&app).tabstopps(), vec![0.3, 0.42, 0.62, 0.8]);
    assert_eq!(lesen(&datei)["tabstopps"], json!([0.3, 0.42, 0.62, 0.8]));

    // Blättern.
    aendern(&mut app, 0.9);
    senden(&mut app, Message::Blaettern(1));
    assert_ne!(offen(&app).rel, SAM_9001);
    assert_eq!(
        lesen(&datei)["tabstopps"],
        json!([0.3, 0.42, 0.62, 0.8, 0.9])
    );

    // Tab schließen.
    oeffnen(&mut app, SAM_9001);
    aendern(&mut app, 0.15);
    senden(&mut app, Message::TabSchliessen(1));
    assert_eq!(app.tabs.len(), 1);
    assert_eq!(
        lesen(&datei)["tabstopps"],
        json!([0.15, 0.3, 0.42, 0.62, 0.8, 0.9])
    );
}

#[test]
fn fenster_schliessen_speichert_vorher() {
    for m in [
        Message::FensterSchliessen(window::Id::unique()),
        Message::Beenden,
    ] {
        let (_d, _a, mut app, daten, _) = app_mit_dickert();
        uhr(&app, Instant::now());
        oeffnen(&mut app, SAM_9001);
        aendern(&mut app, 0.3);
        let t = app.update(m);
        // Erst nach dem Speichern wird beendet.
        assert!(ausfuehren_beendet(&mut app, t), "beendet");
        assert_eq!(
            lesen(&daten.join(SAM_9001))["tabstopps"],
            json!([0.3, 0.42, 0.62])
        );
    }
    // Ohne Änderung sofort.
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    let t = app.update(Message::FensterSchliessen(window::Id::unique()));
    assert!(ausfuehren_beendet(&mut app, t));
    // macOS „Lesepult beenden“ geht denselben Weg (R41).
    assert_eq!(
        lesepult_app::menueleiste::nachricht("beenden").map(|m| matches!(m, Message::Beenden)),
        Some(true)
    );
}

/// Speichern scheitert vor dem Wechsel: Dialog „Nicht gespeichert – trotzdem wechseln?“;
/// „Verwerfen und wechseln“ wechselt, die Notablage bleibt, die Datei ist unberührt.
#[test]
fn wechsel_bei_fehler_fragt() {
    let (_d, a, mut app, daten, _) = app_mit_dickert();
    scheiternder_schreiber(&mut app, usize::MAX, std::io::ErrorKind::PermissionDenied);
    uhr(&app, Instant::now());
    oeffnen(&mut app, SAM_9001);
    let datei = daten.join(SAM_9001);
    let vorher = std::fs::read(&datei).unwrap();
    aendern(&mut app, 0.3);
    let tab = app.projekt().unwrap().id;

    senden(&mut app, Message::SeiteOeffnen(SAM_9002.into()));
    assert_eq!(offen(&app).rel, SAM_9001, "nicht gewechselt");
    let was = Schliessen::Wechseln {
        tab,
        rel: SAM_9002.into(),
    };
    let Some(Dialog::NichtGespeichert { was: w, fehler }) = app.dialog.clone() else {
        panic!("{:?}", app.dialog)
    };
    assert_eq!(w, was);
    assert!(fehler.contains("gesperrt"), "{fehler}");
    assert_eq!(
        nicht_gespeichert_text(&was),
        "Nicht gespeichert – trotzdem wechseln? Die Änderungen bleiben in der Notablage."
    );
    // Abbrechen: alles bleibt.
    senden(&mut app, Message::MenueSchliessen);
    assert!(app.dialog.is_none());
    assert!(offen(&app).geaendert);

    senden(&mut app, Message::SeiteOeffnen(SAM_9002.into()));
    senden(&mut app, Message::VerwerfenUndSchliessen(was));
    assert_eq!(offen(&app).rel, SAM_9002);
    assert!(app.dialog.is_none());
    assert_eq!(std::fs::read(&datei).unwrap(), vorher);
    let abgelegt = notablage(&a).liste();
    assert_eq!(abgelegt.len(), 1, "die Änderungen bleiben in der Notablage");
    assert_eq!(abgelegt[0].rel, SAM_9001);
}

/// Tab und Fenster: „Nicht gespeichert – trotzdem schließen?“ mit „Verwerfen und
/// schließen“ (R41).
#[test]
fn schliessen_bei_fehler_fragt() {
    let (_d, a, mut app, _, _) = app_mit_dickert();
    scheiternder_schreiber(&mut app, usize::MAX, std::io::ErrorKind::Other);
    uhr(&app, Instant::now());
    oeffnen(&mut app, SAM_9001);
    aendern(&mut app, 0.3);
    let tab = app.projekt().unwrap().id;

    senden(&mut app, Message::TabSchliessen(1));
    assert_eq!(app.tabs.len(), 2, "Tab bleibt");
    assert!(matches!(
        app.dialog.clone(),
        Some(Dialog::NichtGespeichert { was: Schliessen::Tab(t), .. }) if t == tab
    ));
    assert_eq!(
        nicht_gespeichert_text(&Schliessen::Tab(tab)),
        "Nicht gespeichert – trotzdem schließen? Die Änderungen bleiben in der Notablage."
    );
    senden(
        &mut app,
        Message::VerwerfenUndSchliessen(Schliessen::Tab(tab)),
    );
    assert_eq!(app.tabs.len(), 1);
    assert_eq!(notablage(&a).liste().len(), 1);

    for m in [
        Message::FensterSchliessen(window::Id::unique()),
        Message::Beenden,
    ] {
        let (_d, _a, mut app, _, _) = app_mit_dickert();
        scheiternder_schreiber(&mut app, usize::MAX, std::io::ErrorKind::Other);
        oeffnen(&mut app, SAM_9001);
        aendern(&mut app, 0.3);
        let t = app.update(m);
        assert!(!ausfuehren_beendet(&mut app, t), "bleibt offen");
        assert!(matches!(
            app.dialog,
            Some(Dialog::NichtGespeichert {
                was: Schliessen::Fenster,
                ..
            })
        ));
        let t = app.update(Message::VerwerfenUndSchliessen(Schliessen::Fenster));
        assert!(ausfuehren_beendet(&mut app, t), "beendet");
    }
}

/// Konflikt vor dem Wechsel: erst der Konfliktdialog, kein Wechsel.
#[test]
fn wechsel_bei_konflikt_zeigt_dialog() {
    let (_d, _a, mut app, daten, _) = app_mit_dickert();
    uhr(&app, Instant::now());
    oeffnen(&mut app, SAM_9001);
    aendern(&mut app, 0.3);
    let datei = daten.join(SAM_9001);
    std::fs::write(&datei, "{\"zeilen\": []}\n").unwrap();
    senden(&mut app, Message::SeiteOeffnen(SAM_9002.into()));
    assert_eq!(offen(&app).rel, SAM_9001);
    assert!(matches!(app.dialog, Some(Dialog::Konflikt { .. })));
    assert_eq!(
        std::fs::read_to_string(&datei).unwrap(),
        "{\"zeilen\": []}\n"
    );
    // Später: der Wechsel bleibt gesperrt, solange der Konflikt offen ist.
    senden(&mut app, Message::KonfliktSpaeter);
    senden(&mut app, Message::SeiteOeffnen(SAM_9002.into()));
    assert_eq!(offen(&app).rel, SAM_9001);
    assert!(matches!(app.dialog, Some(Dialog::Konflikt { .. })));
}

// ---------- Fix-Runde 1 ----------

/// Schreiber, der bei jedem Aufruf auf ein Freigabezeichen wartet (der Speicherort hängt) und
/// dann wirklich speichert. Zählt die Aufrufe.
fn haengender_schreiber(app: &mut App) -> (Arc<AtomicUsize>, mpsc::Sender<()>) {
    let (tx, rx) = mpsc::channel::<()>();
    let rx = Arc::new(Mutex::new(rx));
    let aufrufe = Arc::new(AtomicUsize::new(0));
    let zaehler = aufrufe.clone();
    app.schreiber = Arc::new(
        move |p: &Projekt, rel: &str, s: &Seite, erwartet: Option<&str>, zeit: &str| {
            zaehler.fetch_add(1, Ordering::SeqCst);
            // Nie ewig warten (ein falscher zweiter Schreiber ließe den Test sonst hängen).
            let _ = rx.lock().unwrap().recv_timeout(Duration::from_secs(5));
            speichern(p, rel, s, erwartet, zeit)
        },
    );
    (aufrufe, tx)
}

/// Aktionen einer Aufgabe, ohne ihre Nachrichten an die App zu geben: (Nachrichten, Exit?).
fn aktionen(task: Task<Message>) -> (Vec<Message>, bool) {
    let Some(strom) = iced_runtime::task::into_stream(task) else {
        return (Vec::new(), false);
    };
    let mut aus = (Vec::new(), false);
    for a in iced::futures::executor::block_on(strom.collect::<Vec<_>>()) {
        match a {
            iced_runtime::Action::Output(m) => aus.0.push(m),
            iced_runtime::Action::Exit => aus.1 = true,
            _ => {}
        }
    }
    aus
}

/// R44 a/b: Solange der erste Schreiber lebt, startet kein zweiter (auch nicht nach der
/// Frist); sein spätes `Ok` wird übernommen, die neuere Änderung bleibt offen.
#[test]
fn haengender_schreiber_kein_zweiter() {
    let (_d, a, mut app, daten, _) = app_mit_dickert();
    let (aufrufe, frei) = haengender_schreiber(&mut app);
    let t0 = Instant::now();
    uhr(&app, t0);
    oeffnen(&mut app, SAM_9001);
    let datei = daten.join(SAM_9001);
    aendern(&mut app, 0.3);
    let t1 = t0 + Duration::from_secs(2);
    uhr(&app, t1);
    let laeuft = app.update(Message::Takt(t1));
    aendern(&mut app, 0.8);
    for s in [10, 60, 120] {
        let t = app.update(Message::Takt(t1 + Duration::from_secs(s)));
        assert!(gemeinsam::nachrichten(t).is_empty());
    }
    assert_eq!(aufrufe.load(Ordering::SeqCst), 1, "kein zweiter Schreiber");
    assert_eq!(offen(&app).speicher, SpeicherStatus::Haengt);
    assert_eq!(offen(&app).speicher.text().as_deref(), Some(HAENGT.t()));
    assert_eq!(
        HAENGT.t(),
        "Speichern dauert … (der Speicherort antwortet nicht)"
    );
    assert!(
        !app.speichern_wartet(),
        "kein Takt, solange der Schreiber hängt"
    );
    // Strg+S startet auch keinen zweiten.
    senden(&mut app, Message::JetztSpeichern);
    assert_eq!(aufrufe.load(Ordering::SeqCst), 1);

    // Das späte Ergebnis kommt: übernommen, die neuere Änderung bleibt offen.
    frei.send(()).unwrap();
    ausfuehren(&mut app, laeuft);
    let bytes = std::fs::read(&datei).unwrap();
    assert_eq!(lesen(&datei)["tabstopps"], json!([0.3, 0.42, 0.62]));
    assert_eq!(offen(&app).stand.as_deref(), Some(stand(&bytes).as_str()));
    assert!(offen(&app).geaendert);
    assert_eq!(offen(&app).speicher, SpeicherStatus::Offen);
    assert_eq!(notablage(&a).liste().len(), 1);
    // Danach wird die neuere Fassung ohne Konflikt gespeichert.
    frei.send(()).unwrap();
    senden(&mut app, Message::Takt(t1 + Duration::from_secs(121)));
    assert_eq!(aufrufe.load(Ordering::SeqCst), 2);
    assert!(!offen(&app).geaendert, "{:?}", offen(&app).speicher);
    assert_eq!(lesen(&datei)["tabstopps"], json!([0.3, 0.42, 0.62, 0.8]));
    assert!(notablage(&a).liste().is_empty());
}

/// R44 b: Spätes `Ok` ohne neue Änderung: gespeichert, Notablage weg.
#[test]
fn spaetes_ok_wird_uebernommen() {
    let (_d, a, mut app, daten, _) = app_mit_dickert();
    let (_aufrufe, frei) = haengender_schreiber(&mut app);
    let t0 = Instant::now();
    uhr(&app, t0);
    oeffnen(&mut app, SAM_9001);
    aendern(&mut app, 0.3);
    let laeuft = app.update(Message::Takt(t0 + Duration::from_secs(2)));
    let _ = app.update(Message::Takt(t0 + Duration::from_secs(300)));
    assert_eq!(offen(&app).speicher, SpeicherStatus::Haengt);
    frei.send(()).unwrap();
    ausfuehren(&mut app, laeuft);
    assert!(!offen(&app).geaendert);
    assert!(matches!(
        offen(&app).speicher,
        SpeicherStatus::Gespeichert(_)
    ));
    assert_eq!(
        lesen(&daten.join(SAM_9001))["tabstopps"],
        json!([0.3, 0.42, 0.62])
    );
    assert!(notablage(&a).liste().is_empty());
}

/// R44 c: Hat ein Versuch geschrieben, aber einen Fehler gemeldet, ist der Konflikt beim
/// nächsten Versuch keiner: die Platte hat genau die Bytes eines Versuchs.
#[test]
fn eigene_bytes_kein_konflikt() {
    let (_d, a, mut app, daten, _) = app_mit_dickert();
    let aufrufe = Arc::new(AtomicUsize::new(0));
    let zaehler = aufrufe.clone();
    app.schreiber = Arc::new(
        move |p: &Projekt, rel: &str, s: &Seite, erwartet: Option<&str>, zeit: &str| {
            let r = speichern(p, rel, s, erwartet, zeit);
            if zaehler.fetch_add(1, Ordering::SeqCst) == 0 {
                r?;
                return Err(SpeicherFehler::Io("nach dem Umbenennen abgebrochen".into()));
            }
            r
        },
    );
    let t0 = Instant::now();
    uhr(&app, t0);
    oeffnen(&mut app, SAM_9001);
    let datei = daten.join(SAM_9001);
    aendern(&mut app, 0.3);
    senden(&mut app, Message::Takt(t0 + Duration::from_secs(2)));
    assert!(matches!(
        offen(&app).speicher,
        SpeicherStatus::Fehler { .. }
    ));
    let bytes = std::fs::read(&datei).unwrap();
    senden(&mut app, Message::Takt(t0 + Duration::from_secs(8)));
    assert_eq!(aufrufe.load(Ordering::SeqCst), 2);
    assert!(
        app.dialog.is_none(),
        "kein falscher Konflikt: {:?}",
        app.dialog
    );
    assert!(!offen(&app).geaendert, "{:?}", offen(&app).speicher);
    assert_eq!(offen(&app).stand.as_deref(), Some(stand(&bytes).as_str()));
    assert_eq!(std::fs::read(&datei).unwrap(), bytes);
    assert!(notablage(&a).liste().is_empty());
}

/// R44 d und Klein f: Schließen, während der Schreiber hängt: erst „Wird vor dem
/// Schließen gespeichert …“, nach der Frist der Dialog; die Notablage bleibt.
#[test]
fn schliessen_waehrend_haengen_fragt() {
    let (_d, a, mut app, _, _) = app_mit_dickert();
    let (_aufrufe, frei) = haengender_schreiber(&mut app);
    let t0 = Instant::now();
    uhr(&app, t0);
    oeffnen(&mut app, SAM_9001);
    aendern(&mut app, 0.3);
    let laeuft = app.update(Message::Takt(t0 + Duration::from_secs(2)));
    let t = app.update(Message::FensterSchliessen(window::Id::unique()));
    assert!(!ausfuehren_beendet(&mut app, t), "wartet");
    assert_eq!(meldung(&app), "Wird vor dem Schließen gespeichert …");
    assert!(app.dialog.is_none());
    let _ = app.update(Message::Takt(t0 + Duration::from_secs(300)));
    let Some(Dialog::NichtGespeichert { was, fehler }) = app.dialog.clone() else {
        panic!("{:?}", app.dialog)
    };
    assert_eq!(was, Schliessen::Fenster);
    assert_eq!(fehler, HAENGT.t());
    assert_eq!(notablage(&a).liste().len(), 1);
    let t = app.update(Message::VerwerfenUndSchliessen(Schliessen::Fenster));
    assert!(ausfuehren_beendet(&mut app, t));
    assert_eq!(notablage(&a).liste().len(), 1, "die Notablage bleibt");
    frei.send(()).unwrap();
    ausfuehren(&mut app, laeuft);
}

/// Klein f: Ein neuer Wunsch ersetzt den wartenden, mit Meldung.
#[test]
fn neuer_wunsch_ersetzt_den_wartenden() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    let (_aufrufe, frei) = haengender_schreiber(&mut app);
    uhr(&app, Instant::now());
    oeffnen(&mut app, SAM_9001);
    aendern(&mut app, 0.3);
    let tab = app.projekt().unwrap().id;
    let laeuft = app.update(Message::TabSchliessen(1));
    assert_eq!(meldung(&app), "Wird vor dem Schließen gespeichert …");
    let _ = app.update(Message::SeiteOeffnen(SAM_9002.into()));
    assert_eq!(
        meldung(&app),
        "Der vorige Wunsch ist ersetzt – wird vor dem Wechseln gespeichert …"
    );
    assert_eq!(
        app.warten,
        Some(Schliessen::Wechseln {
            tab,
            rel: SAM_9002.into()
        })
    );
    frei.send(()).unwrap();
    ausfuehren(&mut app, laeuft);
    assert_eq!(app.tabs.len(), 2, "der Tab bleibt (ersetzt)");
    assert_eq!(offen(&app).rel, SAM_9002);
    assert!(
        !meldung(&app).contains("gespeichert …"),
        "die Wartemeldung geht mit dem Wechsel"
    );
}

/// R45: Nach „Verwerfen und wechseln“ wird die Notfassung beim Wiederöffnen angeboten;
/// bis zur Entscheidung sind Änderungen gesperrt, nichts wird still überschrieben.
#[test]
fn notfassung_beim_oeffnen_angeboten() {
    for wiederherstellen in [true, false] {
        let (_d, a, mut app, daten, _) = app_mit_dickert();
        scheiternder_schreiber(&mut app, usize::MAX, std::io::ErrorKind::Other);
        uhr(&app, Instant::now());
        oeffnen(&mut app, SAM_9001);
        aendern(&mut app, 0.3);
        let tab = app.projekt().unwrap().id;
        senden(&mut app, Message::SeiteOeffnen(SAM_9002.into()));
        senden(
            &mut app,
            Message::VerwerfenUndSchliessen(Schliessen::Wechseln {
                tab,
                rel: SAM_9002.into(),
            }),
        );
        app.schreiber = standard_schreiber();
        oeffnen(&mut app, SAM_9001);
        assert_eq!(app.dialog, Some(Dialog::Notablage));
        let i = app
            .notablage_angebot
            .iter()
            .position(|e| e.rel == SAM_9001)
            .expect("angeboten");
        assert!(offen(&app).notfassung);
        // Gesperrt: keine Änderung, auch kein Stand, die Notfassung bleibt.
        senden(&mut app, Message::FotoSpalte(0.8));
        assert_eq!(meldung(&app), NOTFASSUNG_OFFEN.t());
        senden(&mut app, Message::StandUmschalten);
        assert!(!offen(&app).geaendert);
        assert_eq!(offen(&app).tabstopps(), vec![0.42, 0.62]);
        assert_eq!(
            notablage(&a).liste()[0].seite.doc()["tabstopps"],
            json!([0.3, 0.42, 0.62])
        );
        if wiederherstellen {
            senden(&mut app, Message::NotablageWiederherstellen(i));
            assert_eq!(offen(&app).tabstopps(), vec![0.3, 0.42, 0.62]);
            assert!(offen(&app).geaendert);
            assert!(!offen(&app).notfassung);
            let t = app.speichern_sofort();
            ausfuehren(&mut app, t);
            assert_eq!(
                lesen(&daten.join(SAM_9001))["tabstopps"],
                json!([0.3, 0.42, 0.62])
            );
        } else {
            senden(&mut app, Message::NotablageVerwerfen(i));
            assert!(!offen(&app).notfassung);
            assert!(notablage(&a).liste().is_empty());
            aendern(&mut app, 0.8);
            assert!(offen(&app).geaendert, "wieder änderbar");
        }
    }
}

/// R46: Nach erfolgreichem Speichern wartet das Schließen, bis die Notablage aufgeräumt
/// ist; erst dann kommt `exit`.
#[test]
fn schliessen_wartet_auf_notablage() {
    let (_d, a, mut app, _, _) = app_mit_dickert();
    uhr(&app, Instant::now());
    oeffnen(&mut app, SAM_9001);
    aendern(&mut app, 0.3);
    let t = app.update(Message::FensterSchliessen(window::Id::unique()));
    let (n, exit) = aktionen(t);
    assert!(!exit);
    let gespeichert = n
        .into_iter()
        .find(|m| matches!(m, Message::Gespeichert { .. }))
        .expect("gespeichert");
    let (n, exit) = aktionen(app.update(gespeichert));
    assert!(!exit, "kein exit, solange die Notablage noch aufräumt");
    assert!(
        n.iter()
            .any(|m| matches!(m, Message::NotablageGeschrieben { .. }))
    );
    let mut beendet = false;
    for m in n {
        let t = app.update(m);
        beendet |= ausfuehren_beendet(&mut app, t);
    }
    assert!(beendet);
    assert!(notablage(&a).liste().is_empty());
}

/// Klein a: Unlesbare Notfassungen erscheinen im Startdialog und lassen sich verwerfen.
#[test]
fn unlesbare_notfassung_angeboten() {
    let (a, _) = leere_app();
    let ordner = a.path().join("notablage");
    std::fs::create_dir_all(&ordner).unwrap();
    let kaputt = ordner.join("0123456789abcdef.json");
    std::fs::write(&kaputt, "{kaputt").unwrap();
    let mut app = App::mit_einstellungen(Some(a.path().join("einstellungen.json")));
    let t = app.notablage_lesen();
    ausfuehren(&mut app, t);
    assert_eq!(app.dialog, Some(Dialog::Notablage));
    assert_eq!(app.notablage_unlesbar, vec![kaputt.clone()]);
    senden(&mut app, Message::NotablageUnlesbarVerwerfen(0));
    assert!(!kaputt.exists());
    assert!(app.dialog.is_none());
}

/// Klein b: Eine Notfassung ohne `erwartet` wird beim Wiederherstellen nie ungeprüft
/// geschrieben, sondern ist ein Konflikt.
#[test]
fn notfassung_ohne_erwartet_ist_konflikt() {
    let (_d, daten, _) = gemeinsam::dickert();
    let (a, _) = leere_app();
    let datei = daten.join(SAM_9001);
    let vorher = std::fs::read(&datei).unwrap();
    let mut seite = Seite::aus_bytes(&vorher).unwrap();
    seite.doc_mut().insert("tabstopps".into(), json!([0.3]));
    let name = dunce::canonicalize(&daten)
        .unwrap()
        .to_string_lossy()
        .into_owned();
    notablage(&a)
        .ablegen(&name, SAM_9001, &seite, None)
        .unwrap();
    let mut app = App::mit_einstellungen(Some(a.path().join("einstellungen.json")));
    let t = app.notablage_lesen();
    ausfuehren(&mut app, t);
    senden(&mut app, Message::NotablageWiederherstellen(0));
    assert_eq!(offen(&app).speicher, SpeicherStatus::Konflikt);
    assert!(matches!(app.dialog, Some(Dialog::Konflikt { .. })));
    let t = app.speichern_sofort();
    ausfuehren(&mut app, t);
    assert_eq!(std::fs::read(&datei).unwrap(), vorher);
}

/// Klein d/e: Im Konflikt tickt kein Takt ins Leere; ein Tab im Hintergrund zeigt die
/// Warnung, und der Dialog nennt Projekt und Seite.
#[test]
fn konflikt_ohne_takt_mit_warnung_am_tab() {
    let (_d, _a, mut app, daten, _) = app_mit_dickert();
    let t0 = Instant::now();
    uhr(&app, t0);
    oeffnen(&mut app, SAM_9001);
    aendern(&mut app, 0.3);
    std::fs::write(daten.join(SAM_9001), "{\"zeilen\": []}\n").unwrap();
    senden(&mut app, Message::Takt(t0 + Duration::from_secs(2)));
    senden(&mut app, Message::KonfliktSpaeter);
    aendern(&mut app, 0.8);
    assert!(!app.speichern_wartet(), "pausiert: kein Takt");
    let tab = app.projekt().unwrap().id;
    let titel = app.projekt().unwrap().anzeigename().to_string();
    let ort = lesepult_app::konflikt::ort_text(&app, tab);
    assert!(ort.contains(&titel) && ort.contains(SAM_9001), "{ort}");
    senden(&mut app, Message::TabWaehlen(0));
    let Tab::Projekt(p) = &app.tabs[1] else {
        panic!()
    };
    assert!(p.warnung(), "Warnung am Tab");
}

// ---------- Fix-Runde 2 ----------

const FRUEHER: &str = "Ein früherer Speichervorgang dieser Seite läuft noch …";
const LIEST: &str = "Die Notablage wird noch gelesen …";

/// Hängender Schreiber, „Verwerfen und wechseln“, zurück zur Seite: (Aufrufe, Freigabe,
/// Aufgabe des ersten Schreibers).
fn verworfen_waehrend_haengen(
    app: &mut App,
) -> (Arc<AtomicUsize>, mpsc::Sender<()>, Task<Message>) {
    let (aufrufe, frei) = haengender_schreiber(app);
    let t0 = Instant::now();
    uhr(app, t0);
    oeffnen(app, SAM_9001);
    aendern(app, 0.3);
    let laeuft = app.update(Message::Takt(t0 + Duration::from_secs(2)));
    let tab = app.projekt().unwrap().id;
    senden(app, Message::SeiteOeffnen(SAM_9002.into()));
    senden(app, Message::Takt(t0 + Duration::from_secs(300)));
    assert!(
        matches!(app.dialog, Some(Dialog::NichtGespeichert { .. })),
        "{:?}",
        app.dialog
    );
    senden(
        app,
        Message::VerwerfenUndSchliessen(Schliessen::Wechseln {
            tab,
            rel: SAM_9002.into(),
        }),
    );
    oeffnen(app, SAM_9001);
    assert_eq!(app.dialog, Some(Dialog::Notablage));
    (aufrufe, frei, laeuft)
}

fn angebot(app: &App, rel: &str) -> usize {
    app.notablage_angebot
        .iter()
        .position(|e| e.rel == rel)
        .expect("angeboten")
}

/// R49: Nach „Verwerfen und wechseln“ läuft der hängende Schreiber weiter; „Wiederherstellen“
/// wartet auf ihn (kein zweiter Schreiber), danach geht es normal und ohne Konflikt.
#[test]
fn frueherer_schreiber_sperrt_wiederherstellen() {
    let (_d, a, mut app, daten, _) = app_mit_dickert();
    let (aufrufe, frei, laeuft) = verworfen_waehrend_haengen(&mut app);
    {
        let i = angebot(&app, SAM_9001);
        senden(&mut app, Message::NotablageWiederherstellen(i))
    };
    assert_eq!(meldung(&app), FRUEHER);
    for s in [400, 500] {
        senden(
            &mut app,
            Message::Takt(Instant::now() + Duration::from_secs(s)),
        );
    }
    assert_eq!(aufrufe.load(Ordering::SeqCst), 1, "kein zweiter Schreiber");
    assert_eq!(app.notablage_angebot.len(), 1, "das Angebot bleibt");

    frei.send(()).unwrap();
    ausfuehren(&mut app, laeuft);
    frei.send(()).unwrap();
    {
        let i = angebot(&app, SAM_9001);
        senden(&mut app, Message::NotablageWiederherstellen(i))
    };
    assert!(offen(&app).geaendert);
    let t = app.speichern_sofort();
    ausfuehren(&mut app, t);
    assert_eq!(aufrufe.load(Ordering::SeqCst), 2);
    assert!(app.dialog.is_none(), "{:?}", app.dialog);
    assert!(!offen(&app).geaendert, "{:?}", offen(&app).speicher);
    assert_eq!(
        lesen(&daten.join(SAM_9001))["tabstopps"],
        json!([0.3, 0.42, 0.62])
    );
    assert!(notablage(&a).liste().is_empty());
}

/// R49/R51, Abfolge B: Nach „Verwerfen“ der Notfassung und einer neuen Änderung (auf der
/// wieder geöffneten, älteren Fassung C0) startet kein zweiter Schreiber, solange der erste
/// lebt. Schreibt der erste danach C_W, ist das Speichern von C0+E ein Konflikt; die Platte
/// bleibt bei C_W.
#[test]
fn frueherer_schreiber_sperrt_neue_aenderung() {
    let (_d, _a, mut app, daten, _) = app_mit_dickert();
    let (aufrufe, frei, laeuft) = verworfen_waehrend_haengen(&mut app);
    let i = angebot(&app, SAM_9001);
    senden(&mut app, Message::NotablageVerwerfen(i));
    aendern(&mut app, 0.8);
    assert!(offen(&app).geaendert);
    for s in [10, 400] {
        senden(
            &mut app,
            Message::Takt(Instant::now() + Duration::from_secs(s)),
        );
    }
    senden(&mut app, Message::JetztSpeichern);
    assert_eq!(aufrufe.load(Ordering::SeqCst), 1, "kein zweiter Schreiber");
    assert_eq!(offen(&app).speicher.text().as_deref(), Some(FRUEHER));
    assert!(!app.speichern_wartet(), "kein Takt ins Leere");

    frei.send(()).unwrap();
    frei.send(()).unwrap();
    ausfuehren(&mut app, laeuft);
    let c_w = std::fs::read(daten.join(SAM_9001)).unwrap();
    assert_eq!(
        lesen(&daten.join(SAM_9001))["tabstopps"],
        json!([0.3, 0.42, 0.62])
    );
    assert!(app.speichern_wartet(), "es wird erneut versucht");
    senden(
        &mut app,
        Message::Takt(Instant::now() + Duration::from_secs(600)),
    );
    assert_eq!(aufrufe.load(Ordering::SeqCst), 2);
    assert_eq!(offen(&app).speicher, SpeicherStatus::Konflikt);
    assert!(
        matches!(app.dialog, Some(Dialog::Konflikt { .. })),
        "{:?}",
        app.dialog
    );
    assert_eq!(
        std::fs::read(daten.join(SAM_9001)).unwrap(),
        c_w,
        "C_W bleibt"
    );
}

/// R51, Abfolge A: Der frühere Schreiber landet, während die wieder geöffnete Seite (C0)
/// noch gesperrt ist; danach „Verwerfen“ der Notfassung und eine Änderung: Konflikt, die
/// Platte bleibt bei C_W.
#[test]
fn spaetes_ok_dann_aenderung_ist_konflikt() {
    let (_d, _a, mut app, daten, _) = app_mit_dickert();
    let (aufrufe, frei, laeuft) = verworfen_waehrend_haengen(&mut app);
    frei.send(()).unwrap();
    ausfuehren(&mut app, laeuft);
    let c_w = std::fs::read(daten.join(SAM_9001)).unwrap();
    let i = angebot(&app, SAM_9001);
    senden(&mut app, Message::NotablageVerwerfen(i));
    aendern(&mut app, 0.8);
    frei.send(()).unwrap();
    let t = app.speichern_sofort();
    ausfuehren(&mut app, t);
    assert_eq!(aufrufe.load(Ordering::SeqCst), 2);
    assert_eq!(offen(&app).speicher, SpeicherStatus::Konflikt);
    assert!(
        matches!(app.dialog, Some(Dialog::Konflikt { .. })),
        "{:?}",
        app.dialog
    );
    assert_eq!(
        std::fs::read(daten.join(SAM_9001)).unwrap(),
        c_w,
        "C_W bleibt"
    );
}

/// Notfassung für SAM_9001 auf der Platte (erwartet: `stand` der Seite) und eine App, die
/// die Notablage gelesen hat.
fn app_mit_notfassung() -> (tempfile::TempDir, tempfile::TempDir, App, PathBuf) {
    let (d, a, mut app, daten, _) = app_mit_dickert();
    let datei = daten.join(SAM_9001);
    let bytes = std::fs::read(&datei).unwrap();
    let mut seite = Seite::aus_bytes(&bytes).unwrap();
    seite
        .doc_mut()
        .insert("tabstopps".into(), json!([0.3, 0.42, 0.62]));
    let name = app.projekt().unwrap().notablage_name();
    notablage(&a)
        .ablegen(&name, SAM_9001, &seite, Some(&stand(&bytes)))
        .unwrap();
    let t = app.notablage_lesen();
    ausfuehren(&mut app, t);
    assert_eq!(app.notablage_angebot.len(), 1);
    (d, a, app, daten)
}

/// R50: Scheitert das Laden beim Wiederherstellen, bleibt das Angebot; die Seite ist beim
/// nächsten Öffnen gesperrt, die Notfassung wird nicht überschrieben.
#[test]
fn wiederherstellen_ladefehler_behaelt_angebot() {
    let (_d, a, mut app, daten) = app_mit_notfassung();
    let datei = daten.join(SAM_9001);
    let bytes = std::fs::read(&datei).unwrap();
    std::fs::write(&datei, "{kaputt").unwrap();
    senden(&mut app, Message::NotablageWiederherstellen(0));
    assert_eq!(app.notablage_angebot.len(), 1, "das Angebot kommt zurück");
    std::fs::write(&datei, &bytes).unwrap();
    oeffnen(&mut app, SAM_9001);
    assert!(offen(&app).notfassung);
    aendern(&mut app, 0.8);
    assert!(!offen(&app).geaendert);
    assert_eq!(
        notablage(&a).liste()[0].seite.doc()["tabstopps"],
        json!([0.3, 0.42, 0.62])
    );
    senden(&mut app, Message::NotablageWiederherstellen(0));
    assert_eq!(offen(&app).tabstopps(), vec![0.3, 0.42, 0.62]);
    assert!(app.notablage_angebot.is_empty());
}

/// R50: Ersetzt ein zweites „Wiederherstellen“ das erste, bleibt das erste angeboten.
#[test]
fn wiederherstellen_ersetzt_behaelt_angebot() {
    let (_d, a, mut app, daten) = app_mit_notfassung();
    let bytes = std::fs::read(daten.join(SAM_9002)).unwrap();
    let mut seite = Seite::aus_bytes(&bytes).unwrap();
    seite.doc_mut().insert("tabstopps".into(), json!([0.2]));
    let name = app.projekt().unwrap().notablage_name();
    notablage(&a)
        .ablegen(&name, SAM_9002, &seite, Some(&stand(&bytes)))
        .unwrap();
    let t = app.notablage_lesen();
    ausfuehren(&mut app, t);
    assert_eq!(app.notablage_angebot.len(), 2);
    // Das erste Laden kommt nie an (die Aufgabe wird verworfen).
    let i = angebot(&app, SAM_9001);
    let _ = app.update(Message::NotablageWiederherstellen(i));
    {
        let i = angebot(&app, SAM_9002);
        senden(&mut app, Message::NotablageWiederherstellen(i))
    };
    assert_eq!(offen(&app).rel, SAM_9002);
    assert_eq!(offen(&app).tabstopps(), vec![0.2]);
    assert_eq!(app.notablage_angebot.len(), 1);
    assert_eq!(app.notablage_angebot[0].rel, SAM_9001);
    let t = app.speichern_sofort();
    ausfuehren(&mut app, t);
    oeffnen(&mut app, SAM_9001);
    assert!(
        offen(&app).notfassung,
        "SAM_9001 bleibt angeboten und gesperrt"
    );
}

/// R50: Bis die Notablage beim Start gelesen ist, sind Änderungen gesperrt; danach gilt
/// die Notfassung (Sperre, Angebot), nichts wurde überschrieben.
#[test]
fn start_rennen_notablage() {
    let (_d, a, mut app, daten, _) = app_mit_dickert();
    let datei = daten.join(SAM_9001);
    let bytes = std::fs::read(&datei).unwrap();
    let mut seite = Seite::aus_bytes(&bytes).unwrap();
    seite
        .doc_mut()
        .insert("tabstopps".into(), json!([0.3, 0.42, 0.62]));
    let name = app.projekt().unwrap().notablage_name();
    notablage(&a)
        .ablegen(&name, SAM_9001, &seite, Some(&stand(&bytes)))
        .unwrap();
    let liste = app.notablage_lesen();
    oeffnen(&mut app, SAM_9001);
    aendern(&mut app, 0.8);
    assert_eq!(meldung(&app), LIEST);
    assert!(!offen(&app).geaendert);
    ausfuehren(&mut app, liste);
    assert!(offen(&app).notfassung);
    assert_eq!(app.dialog, Some(Dialog::Notablage));
    assert_eq!(
        notablage(&a).liste()[0].seite.doc()["tabstopps"],
        json!([0.3, 0.42, 0.62])
    );
}

/// Klein a: Das „Nicht gespeichert“ nach dem Hängen ersetzt keinen offenen Dialog, es
/// kommt danach.
#[test]
fn nicht_gespeichert_wird_eingereiht() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    let (_aufrufe, frei) = haengender_schreiber(&mut app);
    let t0 = Instant::now();
    uhr(&app, t0);
    oeffnen(&mut app, SAM_9001);
    aendern(&mut app, 0.3);
    let laeuft = app.update(Message::Takt(t0 + Duration::from_secs(2)));
    let _ = app.update(Message::FensterSchliessen(window::Id::unique()));
    senden(&mut app, Message::EinstellungenZeigen);
    let _ = app.update(Message::Takt(t0 + Duration::from_secs(300)));
    assert_eq!(app.dialog, Some(Dialog::Einstellungen), "nicht ersetzt");
    senden(&mut app, Message::MenueSchliessen);
    assert!(
        matches!(app.dialog, Some(Dialog::NichtGespeichert { .. })),
        "{:?}",
        app.dialog
    );
    frei.send(()).unwrap();
    ausfuehren(&mut app, laeuft);
}

/// Klein b: Ist eine unlesbare Datei inzwischen lesbar, löscht „Verwerfen“ sie nicht.
#[test]
fn unlesbar_verwerfen_prueft_erneut() {
    let (a, _) = leere_app();
    let ordner = a.path().join("notablage");
    std::fs::create_dir_all(&ordner).unwrap();
    let kaputt = ordner.join("0123456789abcdef.json");
    std::fs::write(&kaputt, "{kaputt").unwrap();
    let mut app = App::mit_einstellungen(Some(a.path().join("einstellungen.json")));
    let t = app.notablage_lesen();
    ausfuehren(&mut app, t);
    assert_eq!(app.notablage_unlesbar, vec![kaputt.clone()]);
    // Inzwischen liegt dort eine lesbare Notfassung.
    let (_d, daten, _) = gemeinsam::dickert();
    let seite = Seite::aus_bytes(&std::fs::read(daten.join(SAM_9001)).unwrap()).unwrap();
    let n = notablage(&a);
    n.ablegen("p", SAM_9001, &seite, Some("x")).unwrap();
    let gut = n
        .liste()
        .into_iter()
        .next()
        .map(|_| {
            std::fs::read_dir(&ordner)
                .unwrap()
                .flatten()
                .map(|e| e.path())
                .find(|p| *p != kaputt)
                .unwrap()
        })
        .unwrap();
    std::fs::rename(&gut, &kaputt).unwrap();
    senden(&mut app, Message::NotablageUnlesbarVerwerfen(0));
    assert!(kaputt.exists(), "lesbar: nicht gelöscht");
    assert!(app.meldung.as_ref().is_some_and(|m| m.fehler));
}

// ---------- Fix-Runde 3 ----------

/// Klein b: Hängt das Lesen der Notablage beim Start, hebt die Frist die Sperre auf (mit
/// Meldung); die Einträge werden angeboten, sobald das Lesen doch klappt.
#[test]
fn notablage_lesen_mit_frist() {
    let (_d, a, mut app, daten, _) = app_mit_dickert();
    app.einstellungen.frist_s = 1;
    // Notfassung für SAM_9002 und eine Datei, deren Lesen hängt.
    let bytes = std::fs::read(daten.join(SAM_9002)).unwrap();
    let mut seite = Seite::aus_bytes(&bytes).unwrap();
    seite.doc_mut().insert("tabstopps".into(), json!([0.2]));
    let name = app.projekt().unwrap().notablage_name();
    notablage(&a)
        .ablegen(&name, SAM_9002, &seite, Some(&stand(&bytes)))
        .unwrap();
    let halter = haengende_datei(&a.path().join("notablage").join("haengt.json"));
    let liste = app.notablage_lesen();
    oeffnen(&mut app, SAM_9001);
    aendern(&mut app, 0.8);
    assert!(!offen(&app).geaendert, "gesperrt, solange gelesen wird");

    // Nach 3 s klappt das Lesen doch ; die Frist ist 1 s.
    let schreiber = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(3));
        halter.freigeben();
    });
    let mut strom = iced_runtime::task::into_stream(liste).expect("Aufgabe");
    let erste = iced::futures::executor::block_on(strom.next());
    let Some(iced_runtime::Action::Output(m)) = erste else {
        panic!("keine Nachricht")
    };
    senden(&mut app, m);
    assert!(
        meldung(&app)
            .starts_with("Die Notablage ist gerade nicht lesbar (der Speicherort antwortet nicht)"),
        "{}",
        meldung(&app)
    );
    aendern(&mut app, 0.8);
    assert!(offen(&app).geaendert, "nach der Frist wieder änderbar");

    // Das Lesen klappt doch: angeboten.
    while let Some(a) = iced::futures::executor::block_on(strom.next()) {
        if let iced_runtime::Action::Output(m) = a {
            senden(&mut app, m);
        }
    }
    schreiber.join().unwrap();
    assert!(app.notablage_angebot.iter().any(|e| e.rel == SAM_9002));
    assert_eq!(app.dialog, Some(Dialog::Notablage));
}

/// Klein c: Ein Konflikt aus `gespeichert` ersetzt keinen offenen Dialog, er kommt danach.
#[test]
fn konflikt_wird_eingereiht() {
    let (_d, _a, mut app, daten, _) = app_mit_dickert();
    let t0 = Instant::now();
    uhr(&app, t0);
    oeffnen(&mut app, SAM_9001);
    aendern(&mut app, 0.3);
    std::fs::write(daten.join(SAM_9001), "{\"zeilen\": []}\n").unwrap();
    senden(&mut app, Message::EinstellungenZeigen);
    senden(&mut app, Message::Takt(t0 + Duration::from_secs(2)));
    assert_eq!(offen(&app).speicher, SpeicherStatus::Konflikt);
    assert_eq!(app.dialog, Some(Dialog::Einstellungen), "nicht ersetzt");
    senden(&mut app, Message::MenueSchliessen);
    assert!(
        matches!(app.dialog, Some(Dialog::Konflikt { .. })),
        "{:?}",
        app.dialog
    );

    // Und aus `weiter_warten` (Schließen im Konflikt).
    senden(&mut app, Message::KonfliktSpaeter);
    senden(&mut app, Message::EinstellungenZeigen);
    let _ = app.update(Message::FensterSchliessen(window::Id::unique()));
    assert_eq!(app.dialog, Some(Dialog::Einstellungen), "nicht ersetzt");
    senden(&mut app, Message::MenueSchliessen);
    assert!(
        matches!(app.dialog, Some(Dialog::Konflikt { .. })),
        "{:?}",
        app.dialog
    );
}

// ---------- Fix-Runde 4 (R52) ----------

/// Tabstopps einer Notfassung im Angebot oder auf der Platte.
fn tabstopps_von(e: &lesepult_kern::notablage::NotablageEintrag) -> Value {
    e.seite.doc()["tabstopps"].clone()
}

/// Schreibt eine Notfassung einer früheren Sitzung von Hand (Schreibweise der Notablage)
/// unter `name` in den Ordner der Notablage; Änderungszeit `alter` vor jetzt.
fn notfassung_von_hand(
    a: &tempfile::TempDir,
    name: &str,
    projekt: &str,
    rel: &str,
    seite: &Seite,
    erwartet: &str,
    alter: Duration,
) -> PathBuf {
    let ordner = a.path().join("notablage");
    std::fs::create_dir_all(&ordner).unwrap();
    let pfad = ordner.join(name);
    let inhalt = json!({
        "projekt": projekt,
        "rel": rel,
        "erwartet": erwartet,
        "seite_text": String::from_utf8_lossy(&seite.zu_bytes()),
    });
    std::fs::write(&pfad, serde_json::to_vec_pretty(&inhalt).unwrap()).unwrap();
    std::fs::File::options()
        .write(true)
        .open(&pfad)
        .unwrap()
        .set_modified(std::time::SystemTime::now() - alter)
        .unwrap();
    pfad
}

/// Legt eine Datei an, deren Lesen hängt, bis sie freigegeben wird (Inhalt danach „x“).
fn haengende_datei(pfad: &Path) -> HaengendeDatei {
    HaengendeDatei::neu(pfad, b"x")
}

/// Nächste Nachricht eines Stroms, höchstens `grenze` gewartet (sonst `None`).
fn naechste_mit_grenze(
    strom: &mut Option<iced::futures::stream::BoxStream<'static, iced_runtime::Action<Message>>>,
    grenze: Duration,
) -> Option<Message> {
    let mut s = strom.take()?;
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        loop {
            match iced::futures::executor::block_on(s.next()) {
                Some(iced_runtime::Action::Output(m)) => {
                    let _ = tx.send(Some((m, s)));
                    return;
                }
                Some(_) => continue,
                None => {
                    let _ = tx.send(None);
                    return;
                }
            }
        }
    });
    let (m, s) = rx.recv_timeout(grenze).ok()??;
    *strom = Some(s);
    Some(m)
}

/// R52 (Befund): Die Frist des Lesens beim Start läuft ab, während eine Notfassung der
/// vorigen Sitzung noch nicht gelesen ist; dann ändern die Nutzer die Seite. Die Fassung
/// der vorigen Sitzung wird nicht ersetzt: Beide liegen in der Notablage, die vorige wird
/// angeboten, und beim nächsten Start werden beide angeboten.
#[test]
fn frist_dann_aenderung_behaelt_vorige_notfassung() {
    let (_d, a, mut app, daten, _) = app_mit_dickert();
    app.einstellungen.frist_s = 1;
    let bytes = std::fs::read(daten.join(SAM_9001)).unwrap();
    let mut vorige = Seite::aus_bytes(&bytes).unwrap();
    vorige
        .doc_mut()
        .insert("tabstopps".into(), json!([0.3, 0.42, 0.62]));
    let name = app.projekt().unwrap().notablage_name();
    notablage(&a)
        .ablegen(&name, SAM_9001, &vorige, Some(&stand(&bytes)))
        .unwrap();
    let haengt = a.path().join("notablage").join("haengt.json");
    let halter = haengende_datei(&haengt);

    let liste = app.notablage_lesen();
    oeffnen(&mut app, SAM_9001);
    let mut strom = iced_runtime::task::into_stream(liste);
    let frist = naechste_mit_grenze(&mut strom, Duration::from_secs(10)).expect("Frist");
    assert!(
        matches!(
            frist,
            Message::NotablageFrist {
                abgelaufen: true,
                ..
            }
        ),
        "{frist:?}"
    );
    senden(&mut app, frist);
    aendern(&mut app, 0.8);
    assert!(offen(&app).geaendert, "nach der Frist änderbar");
    assert_eq!(offen(&app).tabstopps(), vec![0.42, 0.62, 0.8]);

    // Jetzt kommt das Lesen doch durch.
    halter.freigeben();
    while let Some(m) = naechste_mit_grenze(&mut strom, Duration::from_secs(10)) {
        senden(&mut app, m);
    }
    std::fs::remove_file(&haengt).unwrap();

    // In dieser Sitzung angeboten: genau die Fassung der vorigen Sitzung (die eigene ist
    // die offene Seite).
    let angeboten: Vec<Value> = app
        .notablage_angebot
        .iter()
        .filter(|e| e.rel == SAM_9001)
        .map(tabstopps_von)
        .collect();
    assert_eq!(angeboten, vec![json!([0.3, 0.42, 0.62])]);
    assert_eq!(app.dialog, Some(Dialog::Notablage));
    assert_eq!(offen(&app).tabstopps(), vec![0.42, 0.62, 0.8]);

    // Auf der Platte: beide Fassungen.
    let mut platte: Vec<String> = notablage(&a)
        .liste()
        .iter()
        .filter(|e| e.rel == SAM_9001)
        .map(|e| tabstopps_von(e).to_string())
        .collect();
    platte.sort();
    assert_eq!(platte, vec!["[0.3,0.42,0.62]", "[0.42,0.62,0.8]"]);

    // Absturz; beim nächsten Start werden beide angeboten.
    drop(app);
    let mut app = App::mit_einstellungen(Some(a.path().join("einstellungen.json")));
    let t = app.notablage_lesen();
    ausfuehren(&mut app, t);
    let mut angeboten: Vec<String> = app
        .notablage_angebot
        .iter()
        .filter(|e| e.rel == SAM_9001)
        .map(|e| tabstopps_von(e).to_string())
        .collect();
    angeboten.sort();
    assert_eq!(angeboten, vec!["[0.3,0.42,0.62]", "[0.42,0.62,0.8]"]);
    assert_eq!(app.dialog, Some(Dialog::Notablage));
}

/// Zwei Notfassungen derselben Seite (ältere und neuere) auf der Platte und eine App, die
/// die Notablage gelesen hat. Beide bauen auf dem `stand` der Seite auf.
fn app_mit_zwei_notfassungen() -> (tempfile::TempDir, tempfile::TempDir, App, PathBuf) {
    let (d, a, mut app, daten, _) = app_mit_dickert();
    let bytes = std::fs::read(daten.join(SAM_9001)).unwrap();
    let name = app.projekt().unwrap().notablage_name();
    for (datei, tabstopps, alter) in [
        ("aeltere.json", json!([0.3, 0.42, 0.62]), 120),
        ("neuere.json", json!([0.2, 0.42, 0.62]), 60),
    ] {
        let mut seite = Seite::aus_bytes(&bytes).unwrap();
        seite.doc_mut().insert("tabstopps".into(), tabstopps);
        notfassung_von_hand(
            &a,
            datei,
            &name,
            SAM_9001,
            &seite,
            &stand(&bytes),
            Duration::from_secs(alter),
        );
    }
    let t = app.notablage_lesen();
    ausfuehren(&mut app, t);
    (d, a, app, daten)
}

/// R52: Mehrere Notfassungen einer Seite werden alle angeboten (die neueste zuerst) und
/// einzeln entschieden; solange eine offen ist, bleibt die Seite gesperrt.
#[test]
fn mehrere_notfassungen_einzeln_entscheiden() {
    let (_d, a, mut app, daten) = app_mit_zwei_notfassungen();
    let angeboten: Vec<Value> = app.notablage_angebot.iter().map(tabstopps_von).collect();
    assert_eq!(
        angeboten,
        vec![json!([0.2, 0.42, 0.62]), json!([0.3, 0.42, 0.62])],
        "beide, die neueste zuerst"
    );
    assert_eq!(app.dialog, Some(Dialog::Notablage));
    senden(&mut app, Message::MenueSchliessen);
    oeffnen(&mut app, SAM_9001);
    assert!(offen(&app).notfassung);
    assert_eq!(app.dialog, Some(Dialog::Notablage));

    // Die neueste verwerfen: die ältere bleibt angeboten, die Seite gesperrt.
    let i = angebot(&app, SAM_9001);
    senden(&mut app, Message::NotablageVerwerfen(i));
    assert_eq!(app.notablage_angebot.len(), 1);
    assert_eq!(
        tabstopps_von(&app.notablage_angebot[0]),
        json!([0.3, 0.42, 0.62])
    );
    assert!(offen(&app).notfassung, "die ältere ist noch offen");
    aendern(&mut app, 0.8);
    assert!(!offen(&app).geaendert);
    let platte = notablage(&a).liste();
    assert_eq!(platte.len(), 1);
    assert_eq!(tabstopps_von(&platte[0]), json!([0.3, 0.42, 0.62]));

    // Die ältere wiederherstellen und speichern: nichts bleibt in der Notablage.
    let i = angebot(&app, SAM_9001);
    senden(&mut app, Message::NotablageWiederherstellen(i));
    assert_eq!(offen(&app).tabstopps(), vec![0.3, 0.42, 0.62]);
    assert!(!offen(&app).notfassung);
    let t = app.speichern_sofort();
    ausfuehren(&mut app, t);
    assert!(!offen(&app).geaendert, "{:?}", offen(&app).speicher);
    assert_eq!(
        lesen(&daten.join(SAM_9001))["tabstopps"],
        json!([0.3, 0.42, 0.62])
    );
    assert!(app.notablage_angebot.is_empty());
    assert!(notablage(&a).liste().is_empty());
}

/// R52: Erst die neuere wiederherstellen und speichern, dann die ältere: ehrlicher
/// Konflikt, die Platte behält die neuere; die ältere bleibt in der Notablage.
#[test]
fn aeltere_notfassung_danach_ist_konflikt() {
    let (_d, a, mut app, daten) = app_mit_zwei_notfassungen();
    senden(&mut app, Message::NotablageWiederherstellen(0));
    assert_eq!(offen(&app).tabstopps(), vec![0.2, 0.42, 0.62]);
    let t = app.speichern_sofort();
    ausfuehren(&mut app, t);
    assert!(!offen(&app).geaendert, "{:?}", offen(&app).speicher);
    let neuere = std::fs::read(daten.join(SAM_9001)).unwrap();
    assert_eq!(
        app.notablage_angebot.len(),
        1,
        "die ältere bleibt angeboten"
    );

    let i = angebot(&app, SAM_9001);
    senden(&mut app, Message::NotablageWiederherstellen(i));
    assert_eq!(offen(&app).tabstopps(), vec![0.3, 0.42, 0.62]);
    let t = app.speichern_sofort();
    ausfuehren(&mut app, t);
    assert_eq!(offen(&app).speicher, SpeicherStatus::Konflikt);
    assert!(
        matches!(app.dialog, Some(Dialog::Konflikt { .. })),
        "{:?}",
        app.dialog
    );
    assert_eq!(std::fs::read(daten.join(SAM_9001)).unwrap(), neuere);
    let platte = notablage(&a).liste();
    assert_eq!(platte.len(), 1, "{platte:?}");
    assert_eq!(tabstopps_von(&platte[0]), json!([0.3, 0.42, 0.62]));
}

/// Klein a (Runde 4): Das Angebot nach dem Lesen der Notablage ersetzt keinen offenen
/// Dialog, es kommt danach.
#[test]
fn notablage_angebot_wird_eingereiht() {
    let (_d, a, mut app, daten, _) = app_mit_dickert();
    let bytes = std::fs::read(daten.join(SAM_9001)).unwrap();
    let seite = Seite::aus_bytes(&bytes).unwrap();
    let name = app.projekt().unwrap().notablage_name();
    notablage(&a)
        .ablegen(&name, SAM_9001, &seite, Some(&stand(&bytes)))
        .unwrap();
    senden(&mut app, Message::EinstellungenZeigen);
    let t = app.notablage_lesen();
    ausfuehren(&mut app, t);
    assert_eq!(app.dialog, Some(Dialog::Einstellungen), "nicht ersetzt");
    senden(&mut app, Message::MenueSchliessen);
    assert_eq!(app.dialog, Some(Dialog::Notablage));
}

/// Klein b (Runde 4): Die Frist des Lesens beim Start folgt den Einstellungen der Nutzer,
/// auch wenn das Lesen begann, bevor sie geladen waren.
#[test]
fn notablage_frist_aus_geladenen_einstellungen() {
    let (_d, a, mut app, _, _) = app_mit_dickert();
    app.einstellungen.frist_s = 600; // wie vor dem Laden: eine andere Frist
    std::fs::create_dir_all(a.path().join("notablage")).unwrap();
    let haengt = a.path().join("notablage").join("haengt.json");
    let halter = haengende_datei(&haengt);
    let liste = app.notablage_lesen();
    let geladen = lesepult_kern::einstellungen::AppEinstellungen {
        frist_s: 1,
        ..app.einstellungen.clone()
    };
    senden(
        &mut app,
        Message::EinstellungenGeladen(Ok(Box::new(geladen)), false, None),
    );
    let mut strom = iced_runtime::task::into_stream(liste);
    let frist = naechste_mit_grenze(&mut strom, Duration::from_secs(10));
    halter.freigeben();
    assert!(
        matches!(
            frist,
            Some(Message::NotablageFrist {
                abgelaufen: true,
                ..
            })
        ),
        "die Frist der geladenen Einstellungen (1 s) gilt: {frist:?}"
    );
    senden(&mut app, frist.unwrap());
    assert!(meldung(&app).starts_with("Die Notablage ist gerade nicht lesbar"));
    while let Some(m) = naechste_mit_grenze(&mut strom, Duration::from_secs(10)) {
        senden(&mut app, m);
    }
}

/// R52, die andere Reihenfolge: Das späte Lesen hat die Notfassung der vorigen Sitzung noch
/// unter dem Namen der Hauptdatei gelesen, bevor die Änderung sie beiseitelegte, und das
/// Nachlesen ist noch nicht da. Sie wird einmal angeboten, und „Verwerfen“ entfernt genau
/// sie unter ihrem neuen Namen, nie die Hauptdatei dieser Sitzung. Kommt das Nachlesen
/// danach doch noch an, wird die verworfene Notfassung nicht wieder angeboten.
#[test]
fn frist_dann_aenderung_veralteter_name() {
    let (_d, a, mut app, daten, _) = app_mit_dickert();
    app.einstellungen.frist_s = 1;
    let bytes = std::fs::read(daten.join(SAM_9001)).unwrap();
    let mut vorige = Seite::aus_bytes(&bytes).unwrap();
    vorige
        .doc_mut()
        .insert("tabstopps".into(), json!([0.3, 0.42, 0.62]));
    let name = app.projekt().unwrap().notablage_name();
    notablage(&a)
        .ablegen(&name, SAM_9001, &vorige, Some(&stand(&bytes)))
        .unwrap();
    // So hat das späte Lesen sie gesehen (Name der Hauptdatei).
    let gelesen = notablage(&a).liste();
    let haupt = gelesen[0].datei.clone();
    let haengt = a.path().join("notablage").join("haengt.json");
    let halter = haengende_datei(&haengt);

    let liste = app.notablage_lesen();
    oeffnen(&mut app, SAM_9001);
    let mut strom = iced_runtime::task::into_stream(liste);
    let frist = naechste_mit_grenze(&mut strom, Duration::from_secs(10)).expect("Frist");
    senden(&mut app, frist);
    // Ändern; das Nachlesen der beiseitegelegten Datei kommt erst ganz am Ende an.
    let t = app.update(Message::FotoSpalte(0.8));
    let (nachrichten, _) = aktionen(t);
    let mut spaet = Vec::new();
    for m in nachrichten {
        let (folgen, _) = aktionen(app.update(m));
        assert!(
            folgen
                .iter()
                .all(|m| matches!(m, Message::NotablageNachgelesen { .. })),
            "{folgen:?}"
        );
        spaet.extend(folgen);
    }
    assert_eq!(spaet.len(), 1, "beiseitegelegt und nachgelesen");
    assert!(offen(&app).geaendert);
    senden(
        &mut app,
        Message::NotablageGelesen(Ok((gelesen, Vec::new()))),
    );
    halter.freigeben();
    while let Some(m) = naechste_mit_grenze(&mut strom, Duration::from_secs(10)) {
        senden(&mut app, m);
    }
    std::fs::remove_file(&haengt).unwrap();
    assert_eq!(app.notablage_angebot.len(), 1, "einmal angeboten");
    assert_eq!(
        tabstopps_von(&app.notablage_angebot[0]),
        json!([0.3, 0.42, 0.62])
    );
    assert_eq!(notablage(&a).liste().len(), 2);

    senden(&mut app, Message::NotablageVerwerfen(0));
    let platte = notablage(&a).liste();
    assert_eq!(platte.len(), 1, "{platte:?}");
    assert_eq!(
        platte[0].datei, haupt,
        "die Hauptdatei dieser Sitzung bleibt"
    );
    assert_eq!(tabstopps_von(&platte[0]), json!([0.42, 0.62, 0.8]));
    assert!(offen(&app).geaendert);
    for m in spaet {
        senden(&mut app, m);
    }
    assert!(
        app.notablage_angebot.is_empty(),
        "verworfen bleibt verworfen"
    );
}

/// R52: Eine unlesbare Hauptdatei einer früheren Sitzung wird beim ersten Ablegen nicht
/// ersetzt, sondern beiseitegelegt; sie bleibt unter ihrem neuen Namen gelistet und wird
/// nur auf „Verwerfen“ gelöscht.
#[test]
fn unlesbare_hauptdatei_wird_beiseitegelegt() {
    let (_d, a, mut app, _, _) = app_mit_dickert();
    let name = app.projekt().unwrap().notablage_name();
    let haupt = notablage(&a).datei(&name, SAM_9001);
    std::fs::create_dir_all(haupt.parent().unwrap()).unwrap();
    std::fs::write(&haupt, "{kaputt").unwrap();
    let t = app.notablage_lesen();
    ausfuehren(&mut app, t);
    assert_eq!(app.notablage_unlesbar, vec![haupt.clone()]);
    senden(&mut app, Message::MenueSchliessen);
    oeffnen(&mut app, SAM_9001);
    aendern(&mut app, 0.8);
    assert!(offen(&app).geaendert);

    assert_eq!(
        app.notablage_unlesbar.len(),
        1,
        "{:?}",
        app.notablage_unlesbar
    );
    let neben = app.notablage_unlesbar[0].clone();
    assert_ne!(neben, haupt);
    assert_eq!(std::fs::read_to_string(&neben).unwrap(), "{kaputt");
    let platte = notablage(&a).liste();
    assert_eq!(platte.len(), 1);
    assert_eq!(platte[0].datei, haupt);

    senden(&mut app, Message::NotablageUnlesbarVerwerfen(0));
    assert!(!neben.exists());
    assert!(haupt.exists());
}

// ---------- Fix-Runde 5 ----------

/// Treibt einen Strom, bis `fertig` stimmt (höchstens 10 s je Nachricht); was dabei aus
/// `update` folgt, bleibt unausgeführt in `spaeter`.
fn treiben_bis(
    app: &mut App,
    strom: &mut Option<iced::futures::stream::BoxStream<'static, iced_runtime::Action<Message>>>,
    spaeter: &mut Vec<Task<Message>>,
    fertig: impl Fn(&Message) -> bool,
) {
    loop {
        let m = naechste_mit_grenze(strom, Duration::from_secs(10)).expect("Nachricht");
        let ende = fertig(&m);
        spaeter.push(app.update(m));
        if ende {
            return;
        }
    }
}

/// Wichtig (Runde 5): „Verwerfen und wechseln“ legt die Seite in ihre eigene Datei, auch
/// wenn danach (bei beschäftigter Notablage) schon ein neuerer Auftrag für dieselbe Seite
/// ansteht: Wiederherstellen eines anderen Eintrags, Speichern scheitert, „Verwerfen und
/// wechseln“, die Seite wird neu geladen und der Eintrag angewendet.
#[test]
fn auslagern_wird_nie_uebersprungen() {
    let (_d, a, mut app, _daten) = app_mit_zwei_notfassungen();
    senden(&mut app, Message::MenueSchliessen);
    scheiternder_schreiber(&mut app, usize::MAX, std::io::ErrorKind::Other);
    uhr(&app, Instant::now());
    // Die neuere wiederherstellen und weiter ändern: das ist E_mem.
    let i = angebot(&app, SAM_9001);
    senden(&mut app, Message::NotablageWiederherstellen(i));
    aendern(&mut app, 0.8);
    assert_eq!(offen(&app).tabstopps(), vec![0.2, 0.42, 0.62, 0.8]);
    let tab = app.projekt().unwrap().id;

    // Die Notablage ist beschäftigt: Ein Auftrag hängt an einer Datei, deren Lesen hängt.
    let haengt = a.path().join("notablage").join("haengt.json");
    let halter = haengende_datei(&haengt);
    let seite = offen(&app).seite.clone();
    app.notablage_angebot
        .push(lesepult_kern::notablage::NotablageEintrag {
            projekt: "fremd".into(),
            rel: "x.json".into(),
            seite,
            erwartet: None,
            zeit: std::time::SystemTime::now(),
            id: None,
            datei: haengt.clone(),
        });
    let halt = app.update(Message::NotablageVerwerfen(app.notablage_angebot.len() - 1));
    let mut spaeter = vec![halt];

    // Die ältere wiederherstellen: erst speichern, das scheitert.
    let t = app.update(Message::NotablageWiederherstellen(angebot(&app, SAM_9001)));
    let mut strom = iced_runtime::task::into_stream(t);
    treiben_bis(&mut app, &mut strom, &mut spaeter, |m| {
        matches!(m, Message::Gespeichert { .. })
    });
    assert!(
        matches!(app.dialog, Some(Dialog::NichtGespeichert { .. })),
        "{:?}",
        app.dialog
    );
    // „Verwerfen und wechseln“: auslagern(E_mem) steht an; die Seite wird neu geladen und
    // die ältere angewendet, also steht danach ablegen(r) an.
    let t = app.update(Message::VerwerfenUndSchliessen(Schliessen::Wechseln {
        tab,
        rel: SAM_9001.into(),
    }));
    let mut strom2 = iced_runtime::task::into_stream(t);
    treiben_bis(&mut app, &mut strom2, &mut spaeter, |m| {
        matches!(m, Message::SeiteGeladen { .. })
    });
    assert_eq!(offen(&app).tabstopps(), vec![0.3, 0.42, 0.62]);

    // Jetzt wird die Notablage frei.
    halter.freigeben();
    while let Some(m) = naechste_mit_grenze(&mut strom2, Duration::from_secs(10)) {
        senden(&mut app, m);
    }
    for t in spaeter {
        ausfuehren(&mut app, t);
    }
    std::fs::remove_file(&haengt).unwrap();

    let e_mem = json!([0.2, 0.42, 0.62, 0.8]);
    assert!(
        app.notablage_angebot
            .iter()
            .any(|e| tabstopps_von(e) == e_mem)
    );
    let platte: Vec<Value> = notablage(&a).liste().iter().map(tabstopps_von).collect();
    assert!(
        platte.contains(&e_mem),
        "E_mem liegt in der Notablage: {platte:?}"
    );
    assert!(platte.contains(&json!([0.3, 0.42, 0.62])), "{platte:?}");
}

/// Klein b (Runde 5): Ein spätes `Ok` eines Schreibers rückt nur eigene Notfassungen nach,
/// die entstanden sind, während er lief; eine ältere eigene mit gleichem `erwartet` bleibt.
#[test]
fn spaetes_ok_rueckt_nur_neuere_eigene_nach() {
    let (_d, a, mut app, daten, _) = app_mit_dickert();
    scheiternder_schreiber(&mut app, usize::MAX, std::io::ErrorKind::Other);
    let t0 = Instant::now();
    uhr(&app, t0);
    let s0 = stand(&std::fs::read(daten.join(SAM_9001)).unwrap());
    oeffnen(&mut app, SAM_9001);
    aendern(&mut app, 0.3);
    let tab = app.projekt().unwrap().id;
    senden(&mut app, Message::SeiteOeffnen(SAM_9002.into()));
    senden(
        &mut app,
        Message::VerwerfenUndSchliessen(Schliessen::Wechseln {
            tab,
            rel: SAM_9002.into(),
        }),
    );
    // E1: eigene, ältere Notfassung, erwartet S0.
    assert_eq!(app.notablage_angebot.len(), 1);
    assert_eq!(
        app.notablage_angebot[0].erwartet.as_deref(),
        Some(s0.as_str())
    );

    // Y: Notfassung einer früheren Sitzung, auch auf S0.
    let mut y = Seite::aus_bytes(&std::fs::read(daten.join(SAM_9001)).unwrap()).unwrap();
    y.doc_mut()
        .insert("tabstopps".into(), json!([0.2, 0.42, 0.62]));
    let name = app.projekt().unwrap().notablage_name();
    notfassung_von_hand(
        &a,
        "fremd.json",
        &name,
        SAM_9001,
        &y,
        &s0,
        Duration::from_secs(60),
    );
    senden(
        &mut app,
        Message::NotablageGelesen(Ok((notablage(&a).liste(), Vec::new()))),
    );
    assert_eq!(app.notablage_angebot.len(), 2);

    // Y wiederherstellen; der Schreiber W hängt; „Verwerfen und wechseln“ ergibt E2.
    let (_aufrufe, frei) = haengender_schreiber(&mut app);
    oeffnen(&mut app, SAM_9001);
    let iy = app
        .notablage_angebot
        .iter()
        .position(|e| tabstopps_von(e) == json!([0.2, 0.42, 0.62]))
        .unwrap();
    senden(&mut app, Message::NotablageWiederherstellen(iy));
    assert!(offen(&app).geaendert);
    let laeuft = app.update(Message::Takt(t0 + Duration::from_secs(2)));
    senden(&mut app, Message::SeiteOeffnen(SAM_9002.into()));
    senden(&mut app, Message::Takt(t0 + Duration::from_secs(300)));
    senden(
        &mut app,
        Message::VerwerfenUndSchliessen(Schliessen::Wechseln {
            tab,
            rel: SAM_9002.into(),
        }),
    );
    frei.send(()).unwrap();
    ausfuehren(&mut app, laeuft);
    let c_w = stand(&std::fs::read(daten.join(SAM_9001)).unwrap());
    assert_ne!(c_w, s0, "W hat geschrieben");

    let erwartet = |t: Value| {
        app.notablage_angebot
            .iter()
            .find(|e| tabstopps_von(e) == t)
            .and_then(|e| e.erwartet.clone())
    };
    assert_eq!(
        erwartet(json!([0.3, 0.42, 0.62])),
        Some(s0.clone()),
        "E1 bleibt"
    );
    assert_eq!(
        erwartet(json!([0.2, 0.42, 0.62])),
        Some(c_w.clone()),
        "E2 rückt nach"
    );
    let platte = notablage(&a).liste();
    let e1 = platte
        .iter()
        .find(|e| tabstopps_von(e) == json!([0.3, 0.42, 0.62]))
        .unwrap();
    assert_eq!(e1.erwartet.as_deref(), Some(s0.as_str()));
}

/// Klein a (Runde 5): Lässt sich eine unlesbare Datei gerade nicht lesen (Plattenfehler),
/// löscht „Verwerfen“ sie nicht; sie bleibt gelistet, und eine Meldung sagt es.
#[test]
fn unlesbar_verwerfen_bei_plattenfehler_bleibt() {
    let (a, _) = leere_app();
    let ordner = a.path().join("notablage");
    std::fs::create_dir_all(&ordner).unwrap();
    let gesperrt = ordner.join("0123456789abcdef.json");
    std::fs::write(&gesperrt, "{kaputt").unwrap();
    let Some(sperre) = UnlesbareDatei::neu(&gesperrt) else {
        return; // Rechte, die jede Sperre übergehen
    };
    let mut app = App::mit_einstellungen(Some(a.path().join("einstellungen.json")));
    let t = app.notablage_lesen();
    ausfuehren(&mut app, t);
    assert_eq!(app.notablage_unlesbar, vec![gesperrt.clone()]);
    senden(&mut app, Message::NotablageUnlesbarVerwerfen(0));
    drop(sperre);
    assert!(gesperrt.exists(), "nicht gelöscht");
    assert_eq!(
        app.notablage_unlesbar,
        vec![gesperrt.clone()],
        "bleibt gelistet"
    );
    assert!(
        meldung(&app).contains("gerade nicht lesbar – später erneut versuchen"),
        "{}",
        meldung(&app)
    );
}

// ---------- Schluss-Review: Schließen, Notablage, „in Bearbeitung“ ----------

/// D-C1: Hängt die Notablage, wartet das Schließen nicht ewig: nach der Frist fragt der
/// Dialog „Die Notablage antwortet nicht – trotzdem schließen?“; „Weiter warten“ wartet
/// weiter, „Trotzdem schließen“ schließt.
#[test]
fn schliessen_fragt_wenn_notablage_haengt() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    let t0 = Instant::now();
    uhr(&app, t0);
    oeffnen(&mut app, SAM_9001);
    aendern(&mut app, 0.3);
    let (n, exit) = aktionen(app.update(Message::FensterSchliessen(window::Id::unique())));
    assert!(!exit);
    let gespeichert = n
        .into_iter()
        .find(|m| matches!(m, Message::Gespeichert { .. }))
        .expect("gespeichert");
    // Die Ergebnisse der Notablage kommen nie (sie hängt).
    let (_haengt, exit) = aktionen(app.update(gespeichert));
    assert!(!exit);
    let (_, exit) = aktionen(app.update(Message::Takt(t0 + Duration::from_secs(2))));
    assert!(!exit && app.dialog.is_none(), "vor der Frist kein Dialog");
    let (_, exit) = aktionen(app.update(Message::Takt(t0 + Duration::from_secs(60))));
    assert!(!exit);
    assert!(
        matches!(app.dialog, Some(Dialog::Haengt { .. })),
        "{:?}",
        app.dialog
    );
    let (_, exit) = aktionen(app.update(Message::SchliessenWeiterWarten));
    assert!(!exit && app.dialog.is_none());
    let (_, exit) = aktionen(app.update(Message::Takt(t0 + Duration::from_secs(120))));
    assert!(!exit);
    assert!(matches!(app.dialog, Some(Dialog::Haengt { .. })));
    let (_, exit) = aktionen(app.update(Message::SchliessenTrotzdem(Schliessen::Fenster)));
    assert!(exit, "trotzdem geschlossen");
}

/// D-I1: Übernimmt das Schließen eine Zeile und speichert gleich, steht „in Bearbeitung“
/// und `bearbeitet` in der gespeicherten Datei (wie in der Web-App).
#[test]
fn uebernehmen_und_speichern_mit_bearbeitet() {
    let (_d, _a, mut app, daten, _) = app_mit_dickert();
    uhr(&app, Instant::now());
    oeffnen(&mut app, SAM_9001);
    assert!(lesen(&daten.join(SAM_9001)).get("bearbeitet").is_none());
    let i = (0..offen(&app).seite.zeilen_anzahl())
        .find(|&i| {
            senden(&mut app, Message::Bearbeiten(i));
            offen(&app).editor.as_ref().is_some_and(|e| !e.quelltext)
        })
        .expect("eine Zeile im Feld");
    let e = offen_mut(&mut app).editor.as_mut().unwrap();
    assert!(e.modell.einfuegen(0, "X"));
    let t = app.update(Message::FensterSchliessen(window::Id::unique()));
    assert!(ausfuehren_beendet(&mut app, t));
    let w = lesen(&daten.join(SAM_9001));
    assert!(w["zeilen"][i]["text"].as_str().unwrap().starts_with('X'));
    assert_eq!(w["bearbeitet"], json!("2026-12-04"), "{w}");
    assert_eq!(
        Seite::aus_bytes(&std::fs::read(daten.join(SAM_9001)).unwrap())
            .unwrap()
            .stand_der_seite(),
        SeitenStand::Bearbeitung
    );
}

/// Ruling R110: Bleiben Notablage oder Einstellungen gesperrt, steht der Grund sichtbar da.
#[test]
fn gesperrte_notablage_und_einstellungen_melden_sich() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    let grund = "Die Datei ist gerade gesperrt";
    let schluessel = (
        app.projekt().unwrap().notablage_name(),
        SAM_9001.to_string(),
    );
    senden(
        &mut app,
        Message::NotablageGeschrieben {
            schluessel,
            beiseite: None,
            ergebnis: Err(grund.into()),
        },
    );
    assert_eq!(
        meldung(&app),
        format!("Notablage nicht geschrieben: {grund}")
    );
    assert!(app.meldung.as_ref().unwrap().fehler);
    senden(
        &mut app,
        Message::EinstellungenGespeichert(Err(grund.into())),
    );
    assert_eq!(
        meldung(&app),
        format!("Einstellungen nicht gespeichert: {grund}")
    );
    assert!(app.meldung.as_ref().unwrap().fehler);
}
