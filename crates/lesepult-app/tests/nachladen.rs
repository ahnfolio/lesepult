//! Die offene Seite wird nachgeladen, wenn sie anderswo geändert wurde. Text erfunden.

mod gemeinsam;

use gemeinsam::{leere_app, senden};
use iced::widget::text_editor::{Action, Edit, Motion};
use lesepult_app::app::{App, Message, Workspace};
use lesepult_app::inspektor::{InspektorNachricht as N, InspektorReiter};
use lesepult_app::nachladen::NACHGELADEN;
use lesepult_app::spiegelseite::SpiegelNachricht;
use lesepult_app::spiegelseite::treffer::Klick;
use lesepult_kern::schreibmarke::Marke;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

fn schreiben(p: &PathBuf, texte: [&str; 2]) {
    let zeilen: Vec<_> = (0..2)
        .map(|i| {
            let mut z = json!({"n": i + 1, "y": 0.1 * (i + 1) as f64, "x0": 0.1, "x1": 0.9, "text": texte[i]});
            let u: Vec<_> = texte[i]
                .split("[?")
                .skip(1)
                .map(|t| t.split(']').next().unwrap())
                .map(|w| json!({"stelle": format!("[?{w}]"), "x": 0.1, "lesarten": [w], "zeichen": null, "grund": ""}))
                .collect();
            if !u.is_empty() {
                z["unsicher"] = json!(u);
            }
            z
        })
        .collect();
    std::fs::write(p, json!({"bild": "S01.JPG", "zeilen": zeilen}).to_string()).unwrap();
}

fn app() -> (tempfile::TempDir, PathBuf, App) {
    let (dir, mut app) = leere_app();
    let ordner = dir.path().join("Heftchen");
    std::fs::create_dir_all(&ordner).unwrap();
    std::fs::write(ordner.join("projekt.json"), r#"{"muster": "frei"}"#).unwrap();
    let p = ordner.join("S01.json");
    schreiben(&p, ["Anna", ""]);
    senden(&mut app, Message::OeffnenGewaehlt(Some(ordner)));
    senden(&mut app, Message::SeiteOeffnen("S01.json".into()));
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Abschreiben));
    (dir, p, app)
}

fn text(app: &App, i: usize) -> String {
    let s = &app.projekt().unwrap().offen.as_ref().unwrap().seite;
    s.zeile(i).unwrap()["text"].as_str().unwrap().to_owned()
}

fn nachgeladen(app: &App) -> bool {
    app.meldung
        .as_ref()
        .is_some_and(|m| m.text == NACHGELADEN.t())
}

#[test]
fn fremde_aenderung_erscheint() {
    let (_d, p, mut app) = app();
    // Das erfundene Projekt hat kein Foto; diese Meldung ist hier nicht gemeint.
    app.meldung = None;
    senden(&mut app, Message::PlattePruefen);
    assert!(!nachgeladen(&app), "unverändert");
    schreiben(&p, ["Anna", "Georg"]);
    senden(&mut app, Message::PlattePruefen);
    assert_eq!(text(&app, 1), "Georg");
    assert!(nachgeladen(&app));
    // halb geschrieben oder weg: bleibt stehen, der nächste Blick geht wieder
    std::fs::write(&p, "{").unwrap();
    senden(&mut app, Message::PlattePruefen);
    assert_eq!(text(&app, 1), "Georg");
    schreiben(&p, ["Anna", "Maria"]);
    senden(&mut app, Message::PlattePruefen);
    assert_eq!(text(&app, 1), "Maria");
}

#[test]
fn getipptes_bleibt() {
    let (_d, p, mut app) = app();
    let klick = Klick::Marke {
        marke: Marke { zeile: 0, pos: 4 },
        stelle: None,
    };
    senden(
        &mut app,
        Message::Spiegel(SpiegelNachricht::Klick {
            klick,
            erweitern: false,
        }),
    );
    senden(
        &mut app,
        Message::Spiegel(SpiegelNachricht::Tippen(" Maria".into())),
    );
    schreiben(&p, ["Fremd", "Fremd"]);
    senden(&mut app, Message::PlattePruefen);
    assert!(!nachgeladen(&app));
    assert_eq!(text(&app, 1), "");
}

fn insp(app: &mut App, n: N) {
    senden(app, Message::Inspektor(n));
}

/// Eine andere Lesung ist halb eingegeben: Sie darf nicht an einer anderen Stelle landen.
#[test]
fn andere_lesung_bleibt_an_ihrer_stelle() {
    let (_d, p, mut app) = app();
    let zwei = "[?Anna] und [?Bert]";
    schreiben(&p, [zwei, ""]);
    senden(&mut app, Message::PlattePruefen);
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Pruefen));
    senden(&mut app, Message::ZeileWaehlen(Some(0)));
    insp(&mut app, N::StelleWaehlen(1));
    // nur gewählt: lädt nach, die Stelle bleibt gewählt
    schreiben(&p, [zwei, "Georg"]);
    senden(&mut app, Message::PlattePruefen);
    assert_eq!(text(&app, 1), "Georg");
    insp(&mut app, N::EigeneLesung("Bernd".into()));
    schreiben(&p, [zwei, "Maria"]);
    senden(&mut app, Message::PlattePruefen);
    assert_eq!(text(&app, 1), "Georg", "wartet");
    insp(&mut app, N::EigeneUebernehmen);
    assert_eq!(text(&app, 0), "[?Anna] und Bernd");
}

#[test]
fn halber_quelltext_bleibt() {
    let (_d, p, mut app) = app();
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Pruefen));
    senden(&mut app, Message::ZeileWaehlen(Some(0)));
    insp(&mut app, N::Reiter(InspektorReiter::Notiz));
    insp(&mut app, N::QuelltextUmschalten);
    // offen, aber nichts getippt: lädt nach
    schreiben(&p, ["Anna", "Georg"]);
    senden(&mut app, Message::PlattePruefen);
    assert_eq!(text(&app, 1), "Georg");
    insp(&mut app, N::Quelltext(Action::Move(Motion::DocumentStart)));
    for c in "[?".chars() {
        insp(&mut app, N::Quelltext(Action::Edit(Edit::Insert(c))));
    }
    schreiben(&p, ["Anna", "Maria"]);
    senden(&mut app, Message::PlattePruefen);
    assert_eq!(text(&app, 1), "Georg");
    let o = app.projekt().unwrap().offen.as_ref().unwrap();
    let q = o.inspektor_zustand.quelltext.as_ref().unwrap();
    assert!(q.inhalt.text().starts_with("[?Anna"));
}

/// Nachladen ist ein eigener Schritt; auch schon Zurückgenommenes bleibt erreichbar.
#[test]
fn rueckgaengig_ueber_das_nachladen() {
    let (_d, p, mut app) = app();
    for t in ["eins", "zwei"] {
        let o = app.projekt_mut().unwrap().offen.as_mut().unwrap();
        let vorher = o.seite.clone();
        o.seite.zeile_mut(0).unwrap()["text"] = json!(t);
        o.verlauf.merken(vorher, t, std::time::Instant::now());
    }
    let o = app.projekt_mut().unwrap().offen.as_mut().unwrap();
    let jetzt = o.seite.clone();
    o.seite = o.verlauf.rueckgaengig(jetzt).unwrap();
    assert_eq!(text(&app, 0), "eins");
    schreiben(&p, ["eins", "Georg"]);
    senden(&mut app, Message::PlattePruefen);
    assert_eq!(
        (text(&app, 0), text(&app, 1)),
        ("eins".into(), "Georg".into())
    );
    let mut gesehen = Vec::new();
    for _ in 0..3 {
        senden(&mut app, Message::Rueckgaengig);
        gesehen.push((text(&app, 0), text(&app, 1)));
    }
    let g: Vec<_> = gesehen
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    assert_eq!(g, [("eins", ""), ("zwei", ""), ("Anna", "")]);
}

/// Anderswo kam oben eine Zeile dazu: Die Auswahl bleibt bei „Anna“.
#[test]
fn auswahl_bleibt_bei_ihrer_zeile() {
    let (_d, p, mut app) = app();
    senden(&mut app, Message::ZeileWaehlen(Some(0)));
    let zeilen = json!([{"n": 1, "text": "Neu"}, {"n": 2, "text": "Anna"}, {"n": 3, "text": ""}]);
    std::fs::write(&p, json!({"bild": "S01.JPG", "zeilen": zeilen}).to_string()).unwrap();
    senden(&mut app, Message::PlattePruefen);
    let o = app.projekt().unwrap().offen.as_ref().unwrap();
    assert_eq!((o.auswahl, text(&app, 1).as_str()), (Some(1), "Anna"));
}

/// Der Speicherort hängt: Es wartet immer nur ein Leser, auch nach Ablauf der Frist.
#[test]
fn nur_ein_haengender_leser() {
    let (_d, _p, mut app) = app();
    let (zahl, frei) = (
        Arc::new(AtomicUsize::new(0)),
        Arc::new(AtomicBool::new(false)),
    );
    let (z, f) = (zahl.clone(), frei.clone());
    let t = app.projekt_mut().unwrap();
    t.frist = Duration::from_millis(20);
    t.leser = Arc::new(move |p: &Path| {
        z.fetch_add(1, Ordering::SeqCst);
        while !f.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(2));
        }
        std::fs::read(p)
    });
    for _ in 0..5 {
        senden(&mut app, Message::PlattePruefen);
    }
    assert_eq!(zahl.load(Ordering::SeqCst), 1);
    frei.store(true, Ordering::SeqCst);
    // Der Speicherort ist wieder da: Es wird wieder nachgesehen.
    for _ in 0..500 {
        senden(&mut app, Message::PlattePruefen);
        if zahl.load(Ordering::SeqCst) > 1 {
            return;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    panic!("sieht nicht mehr nach");
}

#[test]
fn schreibmarke_ohne_getipptes_sperrt_nicht() {
    let (_d, p, mut app) = app();
    app.meldung = None;
    let klick = Klick::Marke {
        marke: Marke { zeile: 0, pos: 4 },
        stelle: None,
    };
    senden(
        &mut app,
        Message::Spiegel(SpiegelNachricht::Klick {
            klick,
            erweitern: false,
        }),
    );
    schreiben(&p, ["Anna", "Georg"]);
    senden(&mut app, Message::PlattePruefen);
    assert_eq!(text(&app, 1), "Georg");
}

/// Text der ersten Zeile im Suchbestand.
fn im_bestand(app: &App, rel: &str) -> Option<String> {
    let s = app.projekt().unwrap().bestand.get(rel)?;
    Some(s.zeile(0)?["text"].as_str()?.to_owned())
}

#[test]
fn andere_seiten_kommen_nach() {
    let (_d, p, mut app) = app();
    let zwei = p.with_file_name("S02.json");
    schreiben(&zwei, ["Neu", ""]);
    senden(&mut app, Message::ProjektPruefen);
    assert_eq!(im_bestand(&app, "S02.json").as_deref(), Some("Neu"));
    assert_eq!(app.projekt().unwrap().seiten.len(), 2);

    schreiben(&zwei, ["Geändert", ""]);
    senden(&mut app, Message::ProjektPruefen);
    assert_eq!(im_bestand(&app, "S02.json").as_deref(), Some("Geändert"));

    // unverändert: kein neues Rechnen
    let nr = app.projekt().unwrap().bestand_nr();
    senden(&mut app, Message::ProjektPruefen);
    assert_eq!(app.projekt().unwrap().bestand_nr(), nr);

    // halb geschrieben: Der alte Stand bleibt, der nächste Blick geht wieder.
    std::fs::write(&zwei, "{").unwrap();
    senden(&mut app, Message::ProjektPruefen);
    assert_eq!(im_bestand(&app, "S02.json").as_deref(), Some("Geändert"));
    schreiben(&zwei, ["Fertig", ""]);
    senden(&mut app, Message::ProjektPruefen);
    assert_eq!(im_bestand(&app, "S02.json").as_deref(), Some("Fertig"));
}

#[test]
fn offene_seite_bleibt_ihrem_eigenen_nachladen() {
    let (_d, p, mut app) = app();
    schreiben(&p, ["Fremd", ""]);
    senden(&mut app, Message::ProjektPruefen);
    assert_eq!(text(&app, 0), "Anna");
    assert_eq!(im_bestand(&app, "S01.json").as_deref(), Some("Anna"));
}

#[test]
fn verschwundener_ordner_leert_nichts() {
    let (d, p, mut app) = app();
    schreiben(&p.with_file_name("S02.json"), ["Neu", ""]);
    senden(&mut app, Message::ProjektPruefen);
    let (hier, weg) = (d.path().join("Heftchen"), d.path().join("weg"));
    std::fs::rename(&hier, &weg).unwrap();
    senden(&mut app, Message::ProjektPruefen);
    assert_eq!(app.projekt().unwrap().seiten.len(), 2);
    assert_eq!(im_bestand(&app, "S02.json").as_deref(), Some("Neu"));
    std::fs::rename(&weg, &hier).unwrap();
}
