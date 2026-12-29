//! Task 30: Suche in der Werkzeugleiste, Trefferliste, Ersetzen in ausgewählten Zeilen.
//! Alle Seiten sind erfunden (freies Projekt unter `tempfile`), die Fotos werden im Test
//! gezeichnet.

mod gemeinsam;

use std::path::{Path, PathBuf};

use gemeinsam::{ausfuehren, leere_app, senden, testfoto, ui};
use iced::keyboard::{self, Key, Modifiers, key::Named};
use iced::{Event, event};
use lesepult_app::app::{App, Dialog, Message};
use lesepult_app::fundstellen::FundArt;
use lesepult_app::inspektor::{InspektorNachricht as N, InspektorReiter};
use lesepult_app::pruefen::OffeneSeite;
use lesepult_app::suche::{self, SUCHFELD, Trefferliste};
use serde_json::{Value, json};

const A: &str = "A.json";
const B: &str = "B.json";
const C: &str = "C.json";

/// Projekt „Kirchenbuch“ mit drei erfundenen Seiten (C ist geprüft) und, mit `kaputt`,
/// einer nicht lesbaren Seite D. A ist offen (Prüfen).
fn projekt(kaputt: bool) -> (tempfile::TempDir, tempfile::TempDir, App, PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let daten = d.path().join("Kirchenbuch");
    let arbeit = d.path().join("arbeit");
    std::fs::create_dir_all(&daten).unwrap();
    std::fs::write(
        daten.join("projekt.json"),
        json!({"muster": "frei", "zusaetze": []}).to_string(),
    )
    .unwrap();
    let seite = |name: &str, geprueft: bool, zeilen: Value| {
        json!({
            "bild": format!("{name}.JPG"),
            "arbeitskopie": format!("_bilder/{name}.jpg"),
            "geprueft": geprueft,
            "zeilen": zeilen
        })
    };
    let a = seite(
        "A",
        false,
        json!([
            {"n": 1, "y": 0.2, "text": "Anna [?Muster] Probe", "unsicher": [
                {"stelle": "[?Muster]", "x": 0.3, "lesarten": ["Muster", "Mustre"],
                 "zeichen": null, "grund": "e oder re"}]},
            {"n": 2, "y": 0.3, "text": "_Muster_ und Georg"},
            {"n": 3, "y": 0.4, "text": "Johann Musterfrau Bauer"},
            {"n": 4, "y": 0.5, "text": "Kind [?Treudlein] Häcker", "unsicher": [
                {"stelle": "[?Treudlein]", "x": 0.3, "lesarten": ["Treudlein"],
                 "zeichen": null, "grund": "Kurzschrift, Hochstellung"}]}
        ]),
    );
    let b = seite(
        "B",
        false,
        json!([
            {"n": 1, "y": 0.2, "text": "Maria Muster\tHäcker"},
            {"n": 2, "y": 0.3, "text": "Peter Probe"},
            {"n": 3, "y": 0.4, "text": "Eva muster Bauer"},
            {"n": 4, "y": 0.5, "text": "Hans Treudlein [?Treudlein] Bauer", "unsicher": [
                {"stelle": "[?Treudlein]", "x": 0.5, "lesarten": ["Treudlein"],
                 "zeichen": null, "grund": "Kurzschrift", "kurzschrift": true}]}
        ]),
    );
    let c = seite(
        "C",
        true,
        json!([{"n": 1, "y": 0.2, "text": "Georg Muster Bauer"}]),
    );
    for (name, s) in [("A", a), ("B", b), ("C", c)] {
        std::fs::write(daten.join(format!("{name}.json")), s.to_string()).unwrap();
        testfoto(
            &arbeit.join(format!("_bilder/{name}.jpg")),
            600,
            800,
            [236, 230, 214],
        );
    }
    if kaputt {
        std::fs::write(daten.join("D.json"), b"{kaputt").unwrap();
    }
    let (a_dir, mut app) = leere_app();
    app.projekt_laden_sofort(&daten, &arbeit);
    assert_eq!(app.tabs.len(), 2, "Projekt geöffnet: {:?}", app.meldung);
    senden(&mut app, Message::SeiteOeffnen(A.into()));
    assert_eq!(offen(&app).rel, A, "{:?}", app.meldung);
    (d, a_dir, app, daten)
}

fn offen(app: &App) -> &OffeneSeite {
    app.projekt().unwrap().offen.as_ref().expect("Seite offen")
}

fn liste(app: &App) -> &Trefferliste {
    app.projekt()
        .unwrap()
        .suche
        .liste
        .as_ref()
        .expect("Trefferliste")
}

/// Sucht und öffnet die ganze Trefferliste (Task 25o: Enter zeigt erst die Ergebnisse unter
/// dem Suchfeld, „alle n Treffer zeigen …“ dann die Liste).
fn suchen(app: &mut App, q: &str) {
    senden(app, Message::Suche(q.into()));
    senden(app, Message::SucheAbschicken);
    senden(app, Message::SucheAlle);
}

/// (Seite, Zeile) der Treffer.
fn orte(app: &App) -> Vec<(String, i64)> {
    liste(app)
        .reihen
        .iter()
        .map(|r| (r.treffer.pfad.clone(), r.treffer.n))
        .collect()
}

/// Index des Treffers (`pfad`, `n`).
fn treffer(app: &App, pfad: &str, n: i64) -> usize {
    liste(app)
        .reihen
        .iter()
        .position(|r| r.treffer.pfad == pfad && r.treffer.n == n)
        .unwrap_or_else(|| panic!("kein Treffer {pfad} {n}"))
}

fn platte(daten: &Path, rel: &str) -> Value {
    serde_json::from_slice(&std::fs::read(daten.join(rel)).unwrap()).unwrap()
}

fn text_n(s: &Value, n: i64) -> String {
    s["zeilen"]
        .as_array()
        .unwrap()
        .iter()
        .find(|z| z["n"] == n)
        .unwrap()["text"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn o(p: &[(&str, i64)]) -> Vec<(String, i64)> {
    p.iter().map(|(a, n)| (a.to_string(), *n)).collect()
}

// ---------- Suchen ----------

#[test]
fn suche_findet_ohne_auszeichnung() {
    let (_d, _a, mut app, _) = projekt(false);
    {
        let mut u = ui(&app);
        assert!(u.find(SUCHFELD).is_ok(), "Suchfeld in der Titelzeile");
    }
    // `/` setzt den Fokus (über eine Aufgabe, keine Meldung).
    senden(&mut app, Message::SucheFokus);
    assert!(app.meldung.is_none());
    assert!(app.projekt().unwrap().suche.liste.is_none());
    // „muster“ trifft ohne Auszeichnung und ohne Groß/Klein (auch als Teil eines Wortes).
    suchen(&mut app, "muster");
    assert_eq!(
        orte(&app),
        o(&[(A, 1), (A, 2), (A, 3), (B, 1), (B, 3), (C, 1)])
    );
    let l = liste(&app);
    assert_eq!(l.q, "muster");
    assert!(!l.voll);
    assert_eq!(l.nicht_durchsucht, 0);
    assert_eq!(l.reihen[0].ort, "A · Zeile 1");
    // Spalten als Abstand, geprüfte Seite markiert.
    assert_eq!(l.reihen[3].text, "Maria Muster   Häcker");
    assert!(l.reihen[5].treffer.geprueft);
    // Über die Auszeichnung hinweg: „Muster Probe“ steht nur im schlichten Text.
    suchen(&mut app, "  Muster Probe ");
    assert_eq!(orte(&app), o(&[(A, 1)]));
    assert_eq!(liste(&app).q, "Muster Probe");
    let mut u = ui(&app);
    assert!(u.find("Suche „Muster Probe“").is_ok());
    assert!(u.find("1 Zeile").is_ok());
    assert!(u.find("ersetzen durch").is_ok());
    assert!(u.find("in ausgewählten Zeilen ersetzen").is_ok());
    for tipp in suche::TIPPS.iter().map(|w| w.t()) {
        assert!(u.find(tipp).is_err(), "nur Tooltip: {tipp}");
    }
}

/// Höchstens 400 Zeilen: „die ersten 400“.
#[test]
fn suche_grenze_400() {
    let (_d, _a, app, _) = projekt(false);
    let zeilen: Vec<Value> = (1..=450)
        .map(|n| json!({"n": n, "text": format!("Zeile {n} Anna Muster")}))
        .collect();
    std::fs::write(
        app.projekt().unwrap().projekt.daten.join("E.json"),
        json!({"bild": "E.JPG", "zeilen": zeilen}).to_string(),
    )
    .unwrap();
    // Die Seite kommt über das Öffnen des Projekts in den Bestand.
    let daten = app.projekt().unwrap().projekt.daten.clone();
    let arbeit = daten.parent().unwrap().join("arbeit");
    let (_b, mut app) = leere_app();
    app.projekt_laden_sofort(&daten, &arbeit);
    suchen(&mut app, "Anna Muster");
    let l = liste(&app);
    assert_eq!(l.reihen.len(), suche::GRENZE);
    assert!(l.voll);
    let mut u = ui(&app);
    assert!(u.find("400 Zeilen (die ersten 400)").is_ok());
}

#[test]
fn leere_suche_keine_treffer() {
    let (_d, _a, mut app, _) = projekt(false);
    suchen(&mut app, "   ");
    assert!(app.projekt().unwrap().suche.liste.is_none());
    // Auch eine frühere Liste geht weg.
    suchen(&mut app, "muster");
    assert!(app.projekt().unwrap().suche.liste.is_some());
    suchen(&mut app, "");
    assert!(app.projekt().unwrap().suche.liste.is_none());
    let mut u = ui(&app);
    assert!(u.find("ersetzen durch").is_err(), "keine Liste");
}

#[test]
fn nicht_durchsucht_gemeldet() {
    let (_d, _a, mut app, _) = projekt(true);
    assert_eq!(app.projekt().unwrap().ladefehler.len(), 1);
    suchen(&mut app, "muster");
    let l = liste(&app);
    assert_eq!(l.nicht_durchsucht, 1);
    assert_eq!(l.reihen.len(), 6);
    let mut u = ui(&app);
    assert!(u.find("1 Seite nicht durchsucht").is_ok());
    assert!(u.find("erneut versuchen").is_ok());
}

/// R82: Kurzschrift-Stellen der Maschine werden weder durchsucht noch gezeigt, und
/// ersetzt wird nie darin.
#[test]
fn kurzschrift_nicht_durchsucht() {
    let (_d, _a, mut app, daten) = projekt(false);
    // „Treudlein“ steht in A Zeile 4 nur als Lesung der Maschine: kein Treffer dort.
    suchen(&mut app, "Treudlein");
    assert_eq!(orte(&app), o(&[(B, 4)]));
    let r = &liste(&app).reihen[0];
    assert_eq!(r.text, "Hans Treudlein ∿ Bauer");
    assert_eq!(r.treffer.unsicher, vec![(0, "∿".to_string(), Vec::new())]);
    assert!(r.ersetzbar);
    {
        let mut u = ui(&app);
        assert!(
            u.find("[?Treudlein]").is_err(),
            "nie die Lesung der Maschine"
        );
        assert!(
            u.find("Kurzschrift, Hochstellung").is_err(),
            "nie der Grund"
        );
    }
    // Die Zeile mit der Kurzschrift-Stelle zeigt sie als ∿.
    suchen(&mut app, "Kind");
    assert_eq!(orte(&app), o(&[(A, 4)]));
    assert_eq!(liste(&app).reihen[0].text, "Kind ∿ Häcker");
    // Ersetzen außerhalb, nie in der Kurzschrift-Stelle.
    suchen(&mut app, "Treudlein");
    senden(&mut app, Message::TrefferAlle(true));
    senden(&mut app, Message::Ersatz("Treidlein".into()));
    senden(&mut app, Message::ErsetzenAusgewaehlt);
    senden(&mut app, Message::ErsetzenBestaetigt);
    let b = platte(&daten, B);
    assert_eq!(text_n(&b, 4), "Hans Treidlein [?Treudlein] Bauer");
    assert_eq!(
        b["zeilen"][3]["unsicher"][0]["stelle"], "[?Treudlein]",
        "Kurzschrift-Stelle unverändert"
    );
}

// ---------- Öffnen ----------

#[test]
fn treffer_oeffnet_zeile() {
    let (_d, _a, mut app, _) = projekt(false);
    suchen(&mut app, "muster");
    // Eine andere Seite: erst laden, dann die Zeile wählen.
    let i = treffer(&app, B, 3);
    senden(&mut app, Message::TrefferOeffnen(i));
    assert_eq!(offen(&app).rel, B, "{:?}", app.meldung);
    assert_eq!(offen(&app).auswahl, Some(2));
    assert!(app.projekt().unwrap().zeile_nach_oeffnen.is_none());
    // Die Liste bleibt offen; ein Treffer der offenen Seite wählt nur die Zeile.
    let i = treffer(&app, B, 1);
    senden(&mut app, Message::TrefferOeffnen(i));
    assert_eq!(
        (offen(&app).rel.as_str(), offen(&app).auswahl),
        (B, Some(0))
    );
    // Aus der Seitenübersicht in Prüfen.
    senden(
        &mut app,
        Message::WorkspaceWaehlen(lesepult_app::app::Workspace::Seiten),
    );
    let i = treffer(&app, A, 2);
    senden(&mut app, Message::TrefferOeffnen(i));
    assert_eq!(
        app.projekt().unwrap().workspace,
        lesepult_app::app::Workspace::Pruefen
    );
    assert_eq!(
        (offen(&app).rel.as_str(), offen(&app).auswahl),
        (A, Some(1))
    );
    // Esc schließt die Liste.
    senden(&mut app, Message::MenueSchliessen);
    assert!(app.projekt().unwrap().suche.liste.is_none());
}

/// Ein Feld der Suche mit Fokus fängt Pfeile (auch Alt+↑/↓), Bild↑/↓ und Enter ab; die
/// Abschrift bekommt sie nicht. Kürzel mit Strg/Cmd bleiben frei.
#[test]
fn suchfeld_faengt_tasten() {
    let (_d, _a, mut app, _) = projekt(false);
    senden(&mut app, Message::ZeileWaehlen(Some(1)));
    let druck = |key: Key, modifiers: Modifiers| {
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key: keyboard::key::Physical::Unidentified(
                keyboard::key::NativeCode::Unidentified,
            ),
            location: keyboard::Location::Standard,
            modifiers,
            text: None,
            repeat: false,
        })
    };
    let (status, nachrichten) = {
        let mut u = ui(&app);
        u.click(SUCHFELD).expect("Suchfeld");
        let status = u.simulate([
            druck(Key::Named(Named::ArrowUp), Modifiers::ALT),
            druck(Key::Named(Named::ArrowDown), Modifiers::empty()),
            druck(Key::Named(Named::PageDown), Modifiers::empty()),
            druck(Key::Named(Named::Enter), Modifiers::empty()),
            druck(Key::Character("1".into()), Modifiers::COMMAND),
        ]);
        (status, u.into_messages().collect::<Vec<_>>())
    };
    assert_eq!(
        status,
        [
            event::Status::Captured,
            event::Status::Captured,
            event::Status::Captured,
            event::Status::Captured,
            event::Status::Ignored,
        ]
    );
    // Enter im Suchfeld sucht.
    assert!(
        nachrichten
            .iter()
            .any(|m| matches!(m, Message::SucheAbschicken))
    );
    // Ohne Fokus gehen die Pfeile an die Abschrift.
    let mut u = ui(&app);
    let status = u.simulate([druck(Key::Named(Named::ArrowDown), Modifiers::empty())]);
    assert_eq!(status, [event::Status::Ignored]);
    assert_eq!(offen(&app).auswahl, Some(1));
}

// ---------- Ersetzen ----------

#[test]
fn ersetzen_ausgewaehlte() {
    let (_d, _a, mut app, daten) = projekt(false);
    let c_vorher = std::fs::read(daten.join(C)).unwrap();
    suchen(&mut app, "Muster");
    // Wählbar nur, wo „Muster“ genau so als ganzes Wort steht.
    let waehlbar: Vec<bool> = liste(&app).reihen.iter().map(|r| r.ersetzbar).collect();
    assert_eq!(waehlbar, [true, true, false, true, false, true]);
    // Ohne Ersatz ist nichts vorausgewählt.
    assert!(liste(&app).reihen.iter().all(|r| !r.gewaehlt));
    senden(&mut app, Message::ErsetzenAusgewaehlt);
    assert_eq!(
        app.meldung.as_ref().unwrap().text,
        suche::KEINE_AUSGEWAEHLT.t()
    );
    assert!(app.dialog.is_none());
    senden(&mut app, Message::TrefferAlle(true));
    let gewaehlt: Vec<bool> = liste(&app).reihen.iter().map(|r| r.gewaehlt).collect();
    assert_eq!(gewaehlt, waehlbar);
    // Nicht wählbar bleibt nicht gewählt; die geprüfte Seite C abwählen.
    let (a3, c1) = (treffer(&app, A, 3), treffer(&app, C, 1));
    senden(&mut app, Message::TrefferAuswahl(a3, true));
    assert!(!liste(&app).reihen[a3].gewaehlt);
    senden(&mut app, Message::TrefferAuswahl(c1, false));
    assert!(!liste(&app).alle);
    senden(&mut app, Message::Ersatz("Probst".into()));
    senden(&mut app, Message::ErsetzenAusgewaehlt);
    let Some(Dialog::Ersetzen {
        frage, alt, neu, ..
    }) = app.dialog.clone()
    else {
        panic!("Rückfrage erwartet: {:?}", app.dialog);
    };
    assert_eq!(frage, "„Muster“ in 3 Zeilen durch „Probst“ ersetzen?");
    assert_eq!((alt.as_str(), neu.as_str()), ("Muster", "Probst"));
    {
        let mut u = ui(&app);
        assert!(u.find(frage.as_str()).is_ok());
        assert!(u.find("Ersetzen").is_ok());
    }
    // Nach der Rückfrage: Feld „Fundstellen“ mit `FundArt::Ersetzen`.
    let aufgabe = app.update(Message::ErsetzenBestaetigt);
    assert!(app.dialog.is_none());
    assert!(app.projekt().unwrap().suche.liste.is_none());
    let d = app.fundstellen.as_ref().expect("Fundstellen");
    assert_eq!(
        d.art,
        FundArt::Ersetzen {
            alt: "Muster".into(),
            neu: "Probst".into()
        }
    );
    let reihen: Vec<(&str, i64)> = d.reihen.iter().map(|r| (r.pfad.as_str(), r.n)).collect();
    assert_eq!(reihen, [(A, 1), (A, 2), (B, 1)]);
    ausfuehren(&mut app, aufgabe);
    // Die offene Seite direkt (Rückgängig holt es zurück), B im Hintergrund gespeichert.
    let a = &offen(&app).seite;
    assert_eq!(a.zeile(0).unwrap()["text"], "Anna [?Probst] Probe");
    assert_eq!(a.zeile(0).unwrap()["unsicher"][0]["stelle"], "[?Probst]");
    assert_eq!(a.zeile(1).unwrap()["text"], "_Probst_ und Georg");
    assert_eq!(a.zeile(2).unwrap()["text"], "Johann Musterfrau Bauer");
    let b = platte(&daten, B);
    assert_eq!(text_n(&b, 1), "Maria Probst\tHäcker");
    assert_eq!(text_n(&b, 3), "Eva muster Bauer", "nur genau so");
    assert_eq!(
        std::fs::read(daten.join(C)).unwrap(),
        c_vorher,
        "C nicht gewählt"
    );
    // Sicherung der vorigen Fassung von B.
    let sicherung = daten.parent().unwrap().join("arbeit/_sicherung");
    let gesichert: Vec<_> = walk(&sicherung)
        .into_iter()
        .filter(|p| p.file_name().unwrap().to_string_lossy().starts_with("B."))
        .collect();
    assert_eq!(gesichert.len(), 1, "{sicherung:?}");
    // Alle Zeilen erledigt: das Feld schließt sich.
    assert!(app.fundstellen.is_none(), "{:?}", app.fundstellen);
}

/// Alle Dateien unter `ordner`.
fn walk(ordner: &Path) -> Vec<PathBuf> {
    let mut aus = Vec::new();
    if let Ok(l) = std::fs::read_dir(ordner) {
        for e in l.flatten() {
            let p = e.path();
            if p.is_dir() {
                aus.extend(walk(&p));
            } else {
                aus.push(p);
            }
        }
    }
    aus
}

#[test]
fn ersetzen_in_zeilen_aus_notiz() {
    let (_d, _a, mut app, _) = projekt(false);
    senden(&mut app, Message::ZeileWaehlen(Some(0)));
    senden(&mut app, Message::Inspektor(N::StelleWaehlen(0)));
    senden(
        &mut app,
        Message::Inspektor(N::Reiter(InspektorReiter::Zeile)),
    );
    // Der Knopf ist an.
    let nachrichten = {
        let mut u = ui(&app);
        u.click("Ersetzen in Zeilen …").expect("Knopf");
        u.into_messages().collect::<Vec<_>>()
    };
    assert!(
        nachrichten
            .iter()
            .any(|m| matches!(m, Message::Inspektor(N::ErsetzenInZeilen))),
        "{nachrichten:?}"
    );
    for m in nachrichten {
        senden(&mut app, m);
    }
    // Das Wort der Stelle steht im Suchfeld, die Liste ist da.
    let t = app.projekt().unwrap();
    assert_eq!(t.suche.eingabe, "Muster");
    assert_eq!(liste(&app).q, "Muster");
    assert_eq!(liste(&app).reihen.len(), 6);
    // An einer Kurzschrift-Stelle gibt es kein Wort (nur den Fokus ins Suchfeld).
    senden(&mut app, Message::SucheSchliessen);
    senden(&mut app, Message::Suche(String::new()));
    senden(&mut app, Message::ZeileWaehlen(Some(3)));
    senden(&mut app, Message::Inspektor(N::StelleWaehlen(0)));
    senden(&mut app, Message::Inspektor(N::ErsetzenInZeilen));
    let t = app.projekt().unwrap();
    assert_eq!(t.suche.eingabe, "");
    assert!(t.suche.liste.is_none());
}

// ---------- Bildschirmfoto ----------

/// Bildschirmfoto der Trefferliste (kein Test der Funktion): `SUCHE_BILD=<pfad.png> cargo
/// test -p lesepult-app --test suche bildschirmfoto_suche -- --ignored`.
#[test]
#[ignore]
fn bildschirmfoto_suche() {
    use std::borrow::Cow;
    let (_d, _a, mut app, _) = projekt(true);
    senden(
        &mut app,
        Message::FensterGroesse(iced::Size::new(1440.0, 900.0)),
    );
    suchen(&mut app, "Muster");
    senden(&mut app, Message::Ersatz("Probst".into()));
    senden(&mut app, Message::TrefferAlle(true));
    let settings = iced::Settings {
        fonts: gestalt::stil::SCHRIFTEN
            .iter()
            .map(|f| Cow::Borrowed(*f))
            .collect(),
        default_font: gestalt::stil::SANS,
        antialiasing: true,
        ..Default::default()
    };
    let ziel = std::env::var("SUCHE_BILD").map_or_else(
        |_| {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/bildschirmfotos/suche.png")
        },
        std::path::PathBuf::from,
    );
    std::fs::create_dir_all(ziel.parent().unwrap()).unwrap();
    let mut ui =
        iced_test::simulator::Simulator::with_size(settings, gemeinsam::FENSTER, app.view());
    let _ = ui.snapshot(&iced::Theme::Light).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(500));
    let bild = ui.snapshot(&iced::Theme::Light).unwrap();
    let _ = std::fs::remove_file(&ziel);
    let _ = bild.matches_image(ziel.with_extension(""));
}

/// Task 35/25o: Das Suchfeld wird schmaler, wenn die Titelzeile voll ist (sonst schöbe sie es
/// aus dem Fenster), aber nie breiter als [`suche::SUCHFELD_BREITE`] und nie unbrauchbar.
#[test]
fn suchfeld_schrumpft_in_voller_leiste() {
    use lesepult_app::titel::{Masse, SUCHE_MIN, plan};
    let m = Masse {
        links: 400.0,
        links_eng: 300.0,
        tabs: 220.0,
        tab: 160.0,
        tab_rahmen: 50.0,
        rechts: true,
        status: 110.0,
        status_kurz: 24.0,
        marke: 130.0,
        marke_kurz: 50.0,
        ..Masse::default()
    };
    assert_eq!(plan(1440.0, &m).suche, suche::SUCHFELD_BREITE);
    let mitte = plan(1024.0, &m);
    assert!(mitte.suche < suche::SUCHFELD_BREITE && mitte.suche >= 140.0);
    assert!(mitte.status_kurz && !mitte.nur_aktiver, "zuerst der Status");
    for breite in [1200.0, 1000.0, 900.0, 800.0, 700.0] {
        let p = plan(breite, &m);
        assert!(p.suche >= SUCHE_MIN && p.suche <= suche::SUCHFELD_BREITE);
        assert!(p.tab >= m.tab_rahmen);
    }
}
