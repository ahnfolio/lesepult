//! Task 25: Zeile bearbeiten – die Zeile ist nur das Eingabefeld, Auszeichnungen über die
//! Kontextleiste „Zeile n bearbeiten“ (statt der Werkzeugleiste) und die Mini-Leiste über
//! der Auswahl.
//!
//! Verhalten wie `inPlace`/`schliesseInPlace` in `pruefen.html` (1963–2235): Enter
//! übernimmt, Esc verwirft, Tab setzt eine Spalte, Strg/Cmd+U unterstreicht, Strg/Cmd+F
//! heißt „falsch gelesen“ (R34). Übernommen wird über das Zeilenmodell (Kern) und den
//! zentralen Änderungsweg; das geänderte Wort geht an die Zusätze (`nach_wortaenderung`).
//! Testdaten erfunden (Dickert-Kopie und freie Projekte unter `tempfile`).

mod gemeinsam;

use std::sync::{Arc, Mutex};

use gemeinsam::{app_mit_dickert, leere_app, senden, ui};
use iced::keyboard::{self, Key, Modifiers, key::Named};
use iced::widget::text_editor::{Action, Edit, Motion};
use iced::{Event, Settings, Task, event, window};
use iced_test::simulator::Simulator;
use lesepult_app::app::{self, App, Dialog, Message, Workspace};
use lesepult_app::editor::{EDITOR, ERST_FERTIG, Editor};
use lesepult_app::pruefen::OffeneSeite;
use lesepult_app::speicherdienst::NOTFASSUNG_OFFEN;
use lesepult_app::zusaetze::kontext::{Kontext, KontextMut};
use lesepult_app::zusaetze::{Zusatz, ZusatzNachricht};
use lesepult_app::{band, kontextleiste};
use lesepult_kern::zeilenmodell::FormatArt;
use lesepult_kern::zusatz::ZusatzId;
use serde_json::Value;

const SAM_9001: &str = "VI/SAM_9001.json";
const SAM_9002: &str = "VI/SAM_9002.json";

/// Zeile 3 der Dickert-Testseite (Index 2), mit unsicherer Stelle und Eintrag 1.
const Z3: usize = 2;
/// Zeile 12 (Index 11): „12. Probezeile Anna Muster“, ohne Auszeichnung.
const Z12: usize = 11;

fn oeffnen(app: &mut App, rel: &str) {
    senden(app, Message::SeiteOeffnen(rel.into()));
    assert_eq!(offen(app).rel, rel, "{:?}", app.meldung);
}

fn offen(app: &App) -> &OffeneSeite {
    app.projekt().unwrap().offen.as_ref().expect("Seite offen")
}

fn offen_mut(app: &mut App) -> &mut OffeneSeite {
    app.projekt_mut().unwrap().offen.as_mut().unwrap()
}

fn editor(app: &App) -> &Editor {
    offen(app).editor.as_ref().expect("Editor offen")
}

fn editor_mut(app: &mut App) -> &mut Editor {
    offen_mut(app).editor.as_mut().expect("Editor offen")
}

fn text(app: &App, i: usize) -> String {
    offen(app).seite.zeile(i).unwrap()["text"]
        .as_str()
        .unwrap()
        .to_string()
}

fn meldung(app: &App) -> String {
    app.meldung
        .as_ref()
        .map(|m| m.text.clone())
        .unwrap_or_default()
}

/// Index (Modellzeichen) von `nadel` im Text des Editors.
fn idx(app: &App, nadel: &str) -> usize {
    let m = &editor(app).modell;
    let k = m.klartext();
    m.byte_zu_index(k.find(nadel).unwrap()).unwrap()
}

/// Dickert-Seite offen (Prüfen), Zeile `i` bearbeiten, das Wort `wort` gewählt.
fn dickert_mit_wort(i: usize, wort: &str) -> (tempfile::TempDir, tempfile::TempDir, App) {
    let (d, a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    let zeile = offen(&app).seite.zeile(i).unwrap().clone();
    let m = lesepult_kern::unsicher::zeilenmodell_lesen(&zeile).unwrap();
    let k = m.klartext();
    let zeichen = m.byte_zu_index(k.find(wort).unwrap()).unwrap();
    senden(&mut app, Message::WortDoppelklick { zeile: i, zeichen });
    assert_eq!(editor(&app).zeile, i);
    (d, a, app)
}

/// Freies Projekt mit einer Seite „Foto 1.json“ mit den Zeilen `zeilen` (Texte).
fn frei_mit(zeilen: &[&str]) -> (tempfile::TempDir, App) {
    let (dir, mut app) = leere_app();
    let ordner = dir.path().join("Leumundsbuch");
    std::fs::create_dir_all(&ordner).unwrap();
    std::fs::write(
        ordner.join("projekt.json"),
        r#"{"muster": "frei", "zusaetze": []}"#,
    )
    .unwrap();
    let zeilen: Vec<Value> = zeilen
        .iter()
        .enumerate()
        .map(|(i, t)| serde_json::json!({"n": i + 1, "text": t}))
        .collect();
    std::fs::write(
        ordner.join("Foto 1.json"),
        serde_json::json!({ "zeilen": zeilen }).to_string(),
    )
    .unwrap();
    senden(&mut app, Message::OeffnenGewaehlt(Some(ordner)));
    oeffnen(&mut app, "Foto 1.json");
    (dir, app)
}

fn taste(key: Key, modifiers: Modifiers, status: event::Status) -> Option<Message> {
    app::taste(druck(key, modifiers), status, window::Id::unique())
}

fn druck(key: Key, modifiers: Modifiers) -> Event {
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
}

/// Klickt ins Feld (Fokus wie beim Nutzer), drückt dann `ereignisse`; gibt die Status
/// der Ereignisse und alle Nachrichten zurück (die App bekommt sie danach, außer dem
/// Klick selbst, der sonst die Auswahl des Tests verschöbe).
fn im_feld(app: &mut App, ereignisse: Vec<Event>) -> (Vec<event::Status>, Vec<Message>) {
    let (status, nachrichten) = {
        let mut ui = ui(app);
        ui.click(EDITOR).expect("Feld sichtbar");
        let status = ui.simulate(ereignisse);
        (status, ui.into_messages().collect::<Vec<_>>())
    };
    // Der Klick dient nur dem Fokus; die Auswahl des Tests bleibt.
    for m in nachrichten.clone() {
        if !matches!(m, Message::EditorAktion(Action::Click(_))) {
            senden(app, m);
        }
    }
    (status, nachrichten)
}

fn schreiben(app: &mut App, s: &str) {
    senden(
        app,
        Message::EditorAktion(Action::Edit(Edit::Paste(Arc::new(s.into())))),
    );
}

// ---------- Öffnen, Übernehmen, Verwerfen ----------

/// Enter auf der gewählten Zeile öffnet das Feld, Enter im Feld übernimmt.
#[test]
fn enter_oeffnet_und_uebernimmt() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    senden(&mut app, Message::ZeileWaehlen(Some(6)));
    let m = taste(
        Key::Named(Named::Enter),
        Modifiers::empty(),
        event::Status::Ignored,
    );
    assert!(matches!(m, Some(Message::ZeileBearbeiten)), "{m:?}");
    senden(&mut app, m.unwrap());
    assert_eq!(editor(&app).zeile, 6);
    assert_eq!(
        editor(&app).modell.klartext(),
        "7. Probezeile Georg Beispiel"
    );
    assert!(!editor(&app).quelltext);

    // „Georg“ wählen und überschreiben (überschreiben ist `ersetzen`, ein Schritt).
    let i = idx(&app, "Georg");
    editor_mut(&mut app).waehlen(i, i + 5);
    schreiben(&mut app, "Jörg");
    assert_eq!(
        editor(&app).modell.klartext(),
        "7. Probezeile Jörg Beispiel"
    );
    assert_eq!(editor(&app).inhalt.text(), "7. Probezeile Jörg Beispiel");
    assert_eq!(text(&app, 6), "7. Probezeile Georg Beispiel", "erst Fertig");

    // Enter im Feld (echter Fokus): die Taste gehört dem Feld, nicht der Liste.
    let (status, n) = im_feld(
        &mut app,
        vec![druck(Key::Named(Named::Enter), Modifiers::empty())],
    );
    assert_eq!(status, vec![event::Status::Captured]);
    assert!(
        n.iter().any(|m| matches!(m, Message::EditorFertig)),
        "{n:?}"
    );
    assert!(
        taste(Key::Named(Named::Enter), Modifiers::empty(), status[0]).is_none(),
        "die Liste bekommt Enter nicht noch einmal"
    );
    assert!(offen(&app).editor.is_none());
    assert_eq!(text(&app, 6), "7. Probezeile Jörg Beispiel");
    assert!(offen(&app).geaendert);
    assert_eq!(
        app.projekt().unwrap().rueckgaengig_text(),
        Some("Zeile 7 bearbeitet")
    );
}

/// Esc verwirft (im Feld und, wenn das Feld den Fokus verloren hat, über die App).
#[test]
fn esc_verwirft() {
    let (_d, _a, mut app) = dickert_mit_wort(Z12, "Anna");
    schreiben(&mut app, "Hanna");
    let (status, n) = im_feld(
        &mut app,
        vec![druck(Key::Named(Named::Escape), Modifiers::empty())],
    );
    assert_eq!(status, vec![event::Status::Captured]);
    assert!(
        n.iter().any(|m| matches!(m, Message::EditorAbbrechen)),
        "{n:?}"
    );
    assert!(offen(&app).editor.is_none());
    assert_eq!(text(&app, Z12), "12. Probezeile Anna Muster");
    assert!(!offen(&app).geaendert);

    // ohne Fokus: Esc der App (`MenueSchliessen`) verwirft ebenso
    senden(&mut app, Message::Bearbeiten(Z12));
    schreiben(&mut app, "x");
    let m = taste(
        Key::Named(Named::Escape),
        Modifiers::empty(),
        event::Status::Ignored,
    )
    .unwrap();
    senden(&mut app, m);
    assert!(offen(&app).editor.is_none());
    assert_eq!(text(&app, Z12), "12. Probezeile Anna Muster");
    assert!(!offen(&app).geaendert);
}

// ---------- Kontextleiste ----------

/// Task 25o: Beim Bearbeiten bleibt das Band (früher ersetzte die Kontextleiste die
/// Werkzeugleiste); „Zeile n bearbeiten“, „Abbrechen“ und „Fertig“ stehen im Kopf der Liste.
#[test]
fn band_bleibt_beim_bearbeiten() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    {
        let mut ui = ui(&app);
        assert!(ui.find(band::BAND).is_ok());
        assert!(ui.find("Zeile 3 bearbeiten").is_err());
    }
    senden(&mut app, Message::Bearbeiten(Z3));
    {
        let mut ui = ui(&app);
        assert!(ui.find("Zeile 3 bearbeiten").is_ok());
        assert!(ui.find("Fertig").is_ok());
        assert!(ui.find("Abbrechen").is_ok());
        for gruppe in ["Lesung", "Schrift", "Lage im Text", "Format entfernen"] {
            assert!(ui.find(gruppe).is_ok(), "{gruppe}");
        }
        assert!(ui.find(band::BAND).is_ok(), "das Band bleibt");
        assert!(ui.find("Prüfen").is_ok(), "der Modus auch");
        ui.click("Fertig").unwrap();
        let n: Vec<_> = ui.into_messages().collect();
        assert!(
            n.iter().any(|m| matches!(m, Message::EditorFertig)),
            "{n:?}"
        );
    }
    senden(&mut app, Message::EditorFertig);
    let mut ui = ui(&app);
    assert!(ui.find(band::BAND).is_ok());
    assert!(ui.find("Zeile 3 bearbeiten").is_err());
}

/// Die Gruppe „Zusätze“ zeigt die Knöpfe der eingeschalteten Zusätze (Dickert: „∿
/// Kurzschrift“ von Bildausschnitte); ohne Zusätze fehlt sie.
#[test]
fn band_mit_zusatzknoepfen() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    senden(&mut app, Message::Bearbeiten(Z3));
    {
        let mut ui = ui(&app);
        assert!(ui.find("Zusätze").is_ok());
        assert!(ui.find("Kurzschrift").is_ok());
        assert!(ui.find("aus Kurzschrift").is_ok());
    }

    let (_dir, mut app) = frei_mit(&["Anna Muster"]);
    senden(&mut app, Message::Bearbeiten(0));
    let mut ui = ui(&app);
    assert!(ui.find("Zeile 1 bearbeiten").is_ok());
    assert!(ui.find("unterstrichen").is_ok());
    assert!(ui.find("Zusätze").is_err());
    assert!(ui.find("Kurzschrift").is_err());
}

/// Die Mini-Leiste gibt es nur über einer nicht leeren Auswahl; sie hat unsicher,
/// falsch, gestrichen und die Knöpfe der Zusätze für die Mini-Leiste (∿).
#[test]
fn minileiste_nur_bei_auswahl() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    senden(&mut app, Message::Bearbeiten(Z12));
    let mini = |app: &App| {
        let t = app.projekt().unwrap();
        let k = Kontext {
            projekt: &t.projekt,
            seite: t.offen.as_ref(),
            workspace: t.workspace,
        };
        let e = t.offen.as_ref().unwrap().editor.as_ref().unwrap();
        kontextleiste::minileiste(e, &t.zusaetze, &k).is_some()
    };
    assert_eq!(
        editor(&app).auswahl().0,
        editor(&app).auswahl().1,
        "nur Schreibmarke"
    );
    assert!(!mini(&app));
    assert!(ui(&app).find("∿").is_err());

    let i = idx(&app, "Anna");
    editor_mut(&mut app).waehlen(i, i + 4);
    assert!(mini(&app));
    {
        let t = app.projekt().unwrap();
        let k = Kontext {
            projekt: &t.projekt,
            seite: t.offen.as_ref(),
            workspace: t.workspace,
        };
        let e = t.offen.as_ref().unwrap().editor.as_ref().unwrap();
        let leiste = kontextleiste::minileiste(e, &t.zusaetze, &k).unwrap();
        let mut ui = Simulator::with_size(Settings::default(), (600.0, 80.0), leiste);
        for k in ["unsicher", "falsch", "gestrichen", "∿"] {
            assert!(ui.find(k).is_ok(), "{k}");
        }
        ui.click("gestrichen").unwrap();
        let n: Vec<_> = ui.into_messages().collect();
        assert!(
            n.iter()
                .any(|m| matches!(m, Message::Formatieren(FormatArt::Gestrichen))),
            "{n:?}"
        );
    }
    // In der App schwebt sie über der Zeile (nicht in einem Overlay: findbar).
    assert!(ui(&app).find("∿").is_ok());

    // Schreibmarke ohne Auswahl: weg.
    editor_mut(&mut app).waehlen(i, i);
    assert!(!mini(&app));

    // freies Projekt ohne Zusätze: kein ∿
    let (_dir, mut app) = frei_mit(&["Anna Muster"]);
    senden(&mut app, Message::Bearbeiten(0));
    editor_mut(&mut app).waehlen(0, 4);
    let t = app.projekt().unwrap();
    let k = Kontext {
        projekt: &t.projekt,
        seite: t.offen.as_ref(),
        workspace: t.workspace,
    };
    let e = t.offen.as_ref().unwrap().editor.as_ref().unwrap();
    let leiste = kontextleiste::minileiste(e, &t.zusaetze, &k).unwrap();
    let mut ui = Simulator::with_size(Settings::default(), (600.0, 80.0), leiste);
    assert!(ui.find("gestrichen").is_ok());
    assert!(ui.find("∿").is_err());
}

// ---------- Formate ----------

/// Knopf „unterstrichen“ (Kontextleiste) unterstreicht die Auswahl; Fertig schreibt es.
#[test]
fn formatleiste_unterstreicht() {
    let (_d, _a, mut app) = dickert_mit_wort(Z12, "Anna");
    let n: Vec<Message> = {
        let mut ui = ui(&app);
        ui.click("unterstrichen").unwrap();
        ui.into_messages().collect()
    };
    assert!(
        n.iter()
            .any(|m| matches!(m, Message::Formatieren(FormatArt::Unterstrichen))),
        "{n:?}"
    );
    for m in n {
        senden(&mut app, m);
    }
    assert_eq!(
        editor(&app).modell.zu_auszeichnung(),
        "12. Probezeile _Anna_ Muster"
    );
    assert_eq!(editor(&app).inhalt.text(), "12. Probezeile Anna Muster");
    // die Auswahl bleibt (gleicher Text)
    let i = idx(&app, "Anna");
    assert_eq!(editor(&app).auswahl(), (i, i + 4));
    assert!(editor(&app).gedrueckt().contains(&FormatArt::Unterstrichen));
    senden(&mut app, Message::EditorFertig);
    assert_eq!(text(&app, Z12), "12. Probezeile _Anna_ Muster");

    // Strg/Cmd+U im Feld
    senden(&mut app, Message::Bearbeiten(Z12));
    let i = idx(&app, "Muster");
    editor_mut(&mut app).waehlen(i, i + 6);
    let (status, n) = im_feld(
        &mut app,
        vec![druck(Key::Character("u".into()), Modifiers::COMMAND)],
    );
    assert_eq!(status, vec![event::Status::Captured]);
    assert!(
        n.iter()
            .any(|m| matches!(m, Message::Formatieren(FormatArt::Unterstrichen))),
        "{n:?}"
    );
}

/// Ein gedrückter Knopf (Format liegt schon auf der Auswahl) nimmt es weg.
#[test]
fn gedrueckter_knopf_nimmt_weg() {
    let (_d, _a, mut app) = dickert_mit_wort(0, "1878.");
    assert_eq!(editor(&app).modell.zu_auszeichnung(), "__1878.__");
    assert!(editor(&app).gedrueckt().contains(&FormatArt::Doppelt));
    senden(&mut app, Message::Formatieren(FormatArt::Doppelt));
    assert_eq!(editor(&app).modell.zu_auszeichnung(), "1878.");
    assert!(!editor(&app).gedrueckt().contains(&FormatArt::Doppelt));
    // „Format entfernen“ nimmt das innerste Format
    senden(&mut app, Message::Formatieren(FormatArt::Rot));
    assert_eq!(editor(&app).modell.zu_auszeichnung(), "{rot:1878.}");
    senden(&mut app, Message::FormatEntfernen);
    assert_eq!(editor(&app).modell.zu_auszeichnung(), "1878.");
    senden(&mut app, Message::EditorFertig);
    assert_eq!(text(&app, 0), "1878.");
}

/// Strg/Cmd+F im Feld heißt „falsch gelesen“ (R34), auch wenn das Feld den Fokus nicht
/// hat; Suchen bleibt Strg/Cmd+⇧F.
#[test]
fn strg_f_falsch_gelesen() {
    let (_d, _a, mut app) = dickert_mit_wort(Z3, "unehel.");
    let (status, n) = im_feld(
        &mut app,
        vec![druck(Key::Character("f".into()), Modifiers::COMMAND)],
    );
    assert_eq!(status, vec![event::Status::Captured]);
    assert!(
        n.iter()
            .any(|m| matches!(m, Message::Formatieren(FormatArt::Falsch))),
        "{n:?}"
    );
    assert!(editor(&app).gedrueckt().contains(&FormatArt::Falsch));
    // ohne Fokus über die App
    assert!(matches!(
        taste(
            Key::Character("f".into()),
            Modifiers::COMMAND,
            event::Status::Ignored
        ),
        Some(Message::Formatieren(FormatArt::Falsch))
    ));
    assert!(matches!(
        taste(
            Key::Character("f".into()),
            Modifiers::COMMAND | Modifiers::SHIFT,
            event::Status::Ignored
        ),
        Some(Message::SucheFokus)
    ));
    senden(&mut app, Message::EditorFertig);
    let u = &offen(&app).seite.zeile(Z3).unwrap()["unsicher"][0];
    assert_eq!(u["falsch"], true);
    assert_eq!(u["bisher"], "unehel.");
    assert_eq!(
        u["grund"],
        "Prüfer: falsch gelesen · Schleife mit Querstrich, nicht Kreis"
    );
}

/// „∿ Kurzschrift“ mitten in einer unsicheren Stelle teilt sie; der linke Teil behält
/// den Eintrag. Die App setzt nur den Platzhalter `⟨?⟩`, nie eine Lesung. Ohne den
/// Zusatz (freies Projekt) gibt es den Knopf nicht, und die Nachricht wird abgelehnt.
#[test]
fn ks_in_unsicherer_stelle_teilt() {
    let (_d, _a, mut app) = dickert_mit_wort(Z3, "unehel.");
    let i = idx(&app, "ehel");
    editor_mut(&mut app).waehlen(i, i + 4);
    senden(&mut app, Message::Formatieren(FormatArt::Kurzschrift));
    assert!(
        editor(&app).modell.klartext().starts_with("un∿."),
        "{}",
        editor(&app).modell.klartext()
    );
    senden(&mut app, Message::EditorFertig);
    let z = offen(&app).seite.zeile(Z3).unwrap().clone();
    let t = z["text"].as_str().unwrap();
    assert!(t.starts_with("[?un]⟨?⟩[?.] "), "{t}");
    let u = z["unsicher"].as_array().unwrap();
    assert_eq!(u.len(), 2);
    assert_eq!(u[0]["stelle"], "[?un]");
    assert_eq!(u[0]["grund"], "Schleife mit Querstrich, nicht Kreis");
    assert_eq!(u[1]["stelle"], "[?.]");

    let (_dir, mut app) = frei_mit(&["Anna Muster"]);
    senden(&mut app, Message::Bearbeiten(0));
    editor_mut(&mut app).waehlen(0, 4);
    senden(&mut app, Message::Formatieren(FormatArt::Kurzschrift));
    assert_eq!(editor(&app).modell.zu_auszeichnung(), "Anna Muster");
    assert!(meldung(&app).contains("Kurzschrift"), "{}", meldung(&app));
}

/// Eine Zeile, die das Modell nicht verlustfrei zeigt, öffnet im Quelltext.
#[test]
fn nicht_darstellbar_oeffnet_quelltext() {
    let (_dir, mut app) = frei_mit(&["Anna [?a [-b]"]);
    senden(&mut app, Message::Bearbeiten(0));
    assert!(editor(&app).quelltext);
    assert_eq!(editor(&app).inhalt.text(), "Anna [?a [-b]");
    {
        let mut ui = ui(&app);
        assert!(ui.find("Zeile 1 bearbeiten").is_ok());
        assert!(ui.find("Quelltext").is_ok());
    }
    // zurück ohne Klammern geht nicht (sichtbar)
    senden(&mut app, Message::QuelltextUmschalten);
    assert!(editor(&app).quelltext);
    assert!(!meldung(&app).is_empty());
    // Formate gibt es im Quelltext nicht
    senden(&mut app, Message::Formatieren(FormatArt::Unterstrichen));
    assert_eq!(editor(&app).inhalt.text(), "Anna [?a [-b]");

    senden(
        &mut app,
        Message::QuelltextGeaendert("Anna [?a] [-b-]".into()),
    );
    senden(&mut app, Message::EditorFertig);
    assert!(offen(&app).editor.is_none());
    let z = offen(&app).seite.zeile(0).unwrap().clone();
    assert_eq!(z["text"], "Anna [?a] [-b-]");
    assert_eq!(z["unsicher"][0]["stelle"], "[?a]");

    // Eine darstellbare Zeile kann in den Quelltext und zurück.
    senden(&mut app, Message::Bearbeiten(0));
    assert!(!editor(&app).quelltext);
    senden(&mut app, Message::QuelltextUmschalten);
    assert!(editor(&app).quelltext);
    assert_eq!(editor(&app).inhalt.text(), "Anna [?a] [-b-]");
    senden(&mut app, Message::QuelltextUmschalten);
    assert!(!editor(&app).quelltext);
    assert_eq!(editor(&app).modell.zu_auszeichnung(), "Anna [?a] [-b-]");
}

// ---------- Übernehmen: Zusätze ----------

/// Zeichnet `nach_wortaenderung` auf (als dritter Zusatz im Projekt).
#[derive(Debug)]
struct Schreiber(Arc<Mutex<Vec<(String, String)>>>);

impl Zusatz for Schreiber {
    fn id(&self) -> ZusatzId {
        ZusatzId::Diktat
    }
    fn name(&self) -> &'static str {
        "Schreiber"
    }
    fn update(&mut self, _n: ZusatzNachricht, _k: &mut KontextMut<'_>) -> Task<Message> {
        Task::none()
    }
    fn nach_wortaenderung(&mut self, _k: &mut KontextMut<'_>, alt: &str, neu: &str) {
        self.0.lock().unwrap().push((alt.into(), neu.into()));
    }
}

/// Ein geändertes Wort geht an alle Zusätze; Einträge zieht die Personen nach. Alles ist
/// ein Rückgängig-Schritt. Kommt das alte Wort anderswo vor, bietet das Feld
/// „Fundstellen“ diese Zeilen an (Task 29).
#[test]
fn wort_geaendert_ruft_zusaetze() {
    let (_d, _a, mut app) = dickert_mit_wort(Z3, "Anna");
    let protokoll = Arc::new(Mutex::new(Vec::new()));
    app.projekt_mut()
        .unwrap()
        .zusaetze
        .push(Box::new(Schreiber(protokoll.clone())));
    schreiben(&mut app, "Anne");
    senden(&mut app, Message::EditorFertig);
    assert!(text(&app, Z3).contains("Anne Muster"), "{}", text(&app, Z3));
    assert_eq!(
        *protokoll.lock().unwrap(),
        vec![("Anna".to_string(), "Anne".to_string())]
    );
    let mutter = &offen(&app).seite.doc()["eintraege"][0]["personen"][1];
    assert_eq!(mutter["vorname"], "Anne");
    // Zeile 12 enthält „Anna“ noch: Feld „Fundstellen“ (Task 29, nicht modal)
    let d = app.fundstellen.as_ref().expect("Fundstellen");
    assert_eq!(
        d.art,
        lesepult_app::fundstellen::FundArt::Ersetzen {
            alt: "Anna".into(),
            neu: "Anne".into()
        }
    );
    assert!(d.reihen.iter().any(|r| r.pfad == SAM_9001 && r.n == 12));

    senden(&mut app, Message::Rueckgaengig);
    assert!(text(&app, Z3).contains("Anna Muster"));
    assert_eq!(
        offen(&app).seite.doc()["eintraege"][0]["personen"][1]["vorname"],
        "Anna"
    );
}

// ---------- Sperren, Fokus, Seitenwechsel ----------

/// Gesperrt (Notfassung offen): Bearbeiten beginnt nicht; kommt die Sperre bei offenem
/// Feld, bleibt der Text im Feld und „Fertig“ wird mit der Meldung abgelehnt.
#[test]
fn gesperrt_behaelt_text() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    offen_mut(&mut app).notfassung = true;
    senden(&mut app, Message::Bearbeiten(Z12));
    assert!(offen(&app).editor.is_none());
    assert_eq!(meldung(&app), NOTFASSUNG_OFFEN.t());

    offen_mut(&mut app).notfassung = false;
    senden(&mut app, Message::Bearbeiten(Z12));
    schreiben(&mut app, " Ende");
    offen_mut(&mut app).notfassung = true;
    app.meldung = None;
    senden(&mut app, Message::EditorFertig);
    assert_eq!(meldung(&app), NOTFASSUNG_OFFEN.t());
    assert!(editor(&app).modell.klartext().ends_with(" Ende"));
    assert_eq!(text(&app, Z12), "12. Probezeile Anna Muster");
    assert!(!offen(&app).geaendert);
    // Sperre weg: jetzt geht es
    offen_mut(&mut app).notfassung = false;
    senden(&mut app, Message::EditorFertig);
    assert_eq!(text(&app, Z12), "12. Probezeile Anna Muster Ende");
}

/// Mit Fokus im Feld gehören ↑/↓/Bild↓ dem Feld (Status `Captured`), die Liste springt
/// nicht.
#[test]
fn fokus_im_feld_faengt_tasten() {
    let (_d, _a, mut app) = dickert_mit_wort(Z12, "Anna");
    let (status, n) = im_feld(
        &mut app,
        vec![
            druck(Key::Named(Named::ArrowUp), Modifiers::empty()),
            druck(Key::Named(Named::PageDown), Modifiers::empty()),
        ],
    );
    assert_eq!(status, vec![event::Status::Captured; 2]);
    for (s, k) in status.iter().zip([Named::ArrowUp, Named::PageDown]) {
        assert!(taste(Key::Named(k), Modifiers::empty(), *s).is_none());
    }
    assert!(
        !n.iter()
            .any(|m| matches!(m, Message::ZeileHoch | Message::Blaettern(_))),
        "{n:?}"
    );
    assert!(
        n.iter()
            .any(|m| matches!(m, Message::EditorAktion(Action::Move(Motion::Up)))),
        "{n:?}"
    );
    assert_eq!(offen(&app).auswahl, Some(Z12));
    assert!(offen(&app).editor.is_some());
}

/// Tab setzt eine Spalte, Rücktaste an einer Marke entfernt sie ganz.
#[test]
fn tab_und_ruecktaste_an_marke() {
    let (_d, _a, mut app) = dickert_mit_wort(Z12, "Anna");
    let i = idx(&app, "Anna");
    editor_mut(&mut app).waehlen(i, i);
    let (status, n) = im_feld(
        &mut app,
        vec![druck(Key::Named(Named::Tab), Modifiers::empty())],
    );
    assert_eq!(status, vec![event::Status::Captured]);
    assert!(
        n.iter().any(|m| matches!(m, Message::TabEinfuegen)),
        "{n:?}"
    );
    assert_eq!(
        editor(&app).modell.zu_auszeichnung(),
        "12. Probezeile \tAnna Muster"
    );
    assert_eq!(editor(&app).auswahl(), (i + 1, i + 1));
    senden(&mut app, Message::KreismarkeEinfuegen);
    assert_eq!(
        editor(&app).modell.zu_auszeichnung(),
        "12. Probezeile \t(○)Anna Muster"
    );
    senden(
        &mut app,
        Message::EditorAktion(Action::Edit(Edit::Backspace)),
    );
    assert_eq!(
        editor(&app).modell.zu_auszeichnung(),
        "12. Probezeile \tAnna Muster"
    );
    senden(
        &mut app,
        Message::EditorAktion(Action::Edit(Edit::Backspace)),
    );
    assert_eq!(
        editor(&app).modell.zu_auszeichnung(),
        "12. Probezeile Anna Muster"
    );
}

/// Abgelehnte Eingaben (Klammern sind Auszeichnung) zeigen eine Meldung.
#[test]
fn abgelehnte_eingabe_meldet() {
    let (_d, _a, mut app) = dickert_mit_wort(Z12, "Anna");
    let i = idx(&app, "Anna");
    editor_mut(&mut app).waehlen(i, i);
    senden(
        &mut app,
        Message::EditorAktion(Action::Edit(Edit::Insert('['))),
    );
    assert_eq!(editor(&app).modell.klartext(), "12. Probezeile Anna Muster");
    assert!(!meldung(&app).is_empty());
    // Schreibmarke bewegen vergisst eine geleerte Stelle (anhängig) und ändert nichts
    senden(&mut app, Message::EditorAktion(Action::Move(Motion::Right)));
    assert_eq!(editor(&app).modell.klartext(), "12. Probezeile Anna Muster");
}

/// Wer die Zeile verlässt (andere Seite, andere Zeile bearbeiten), übernimmt sie wie die
/// Web-App (`inPlace` beginnt mit `schliesseInPlace(true)`); Rückgängig wartet auf
/// „Fertig“.
#[test]
fn verlassen_uebernimmt() {
    let (_d, _a, mut app) = dickert_mit_wort(Z12, "Anna");
    schreiben(&mut app, "Hanna");
    senden(&mut app, Message::Rueckgaengig);
    assert_eq!(meldung(&app), ERST_FERTIG.t());
    assert!(offen(&app).editor.is_some());

    senden(&mut app, Message::Bearbeiten(6));
    assert_eq!(text(&app, Z12), "12. Probezeile Hanna Muster");
    assert_eq!(editor(&app).zeile, 6);
    editor_mut(&mut app).waehlen(0, 0);
    schreiben(&mut app, "Neu ");
    senden(&mut app, Message::SeiteOeffnen(SAM_9002.into()));
    assert_eq!(offen(&app).rel, SAM_9002);
    let t = app.projekt().unwrap();
    let alt = &t.bestand[SAM_9001];
    let z = alt.zeile(6).unwrap()["text"].as_str().unwrap();
    assert!(z.starts_with("Neu "), "{z}");
}

/// Ein Feld, das über ein Speichern offen bleibt, behält sein Modell nicht veraltet:
/// Bearbeiten liest es immer neu aus der Seite (`zeilenmodell_lesen`).
#[test]
fn bearbeiten_liest_modell_neu() {
    let (_d, _a, mut app) = dickert_mit_wort(Z12, "Anna");
    schreiben(&mut app, "Hanna");
    senden(&mut app, Message::EditorFertig);
    senden(&mut app, Message::JetztSpeichern);
    senden(&mut app, Message::Bearbeiten(Z12));
    assert_eq!(
        editor(&app).modell.klartext(),
        "12. Probezeile Hanna Muster"
    );
    assert_eq!(editor(&app).alt_text, "12. Probezeile Hanna Muster");
}

// ---------- Fix-Runde 1 ----------

/// Auch im Quelltext gehören ↑/↓/Bild↓ und Esc dem Feld: keine Navigation (die halb
/// getippte Auszeichnung übernähme), Esc verwirft beim ersten Druck.
#[test]
fn quelltext_feld_faengt_tasten() {
    let (_dir, mut app) = frei_mit(&["Anna [?a [-b]", "Zweite Zeile"]);
    senden(&mut app, Message::Bearbeiten(0));
    assert!(editor(&app).quelltext);
    let (status, n) = im_feld(
        &mut app,
        vec![
            druck(Key::Named(Named::ArrowDown), Modifiers::empty()),
            druck(Key::Named(Named::PageDown), Modifiers::empty()),
        ],
    );
    assert_eq!(status, vec![event::Status::Captured; 2], "{n:?}");
    assert!(
        !n.iter()
            .any(|m| matches!(m, Message::ZeileRunter | Message::Blaettern(_))),
        "{n:?}"
    );
    assert_eq!(offen(&app).auswahl, Some(0));
    assert!(offen(&app).editor.is_some());
    // Esc im Quelltextfeld: gleich verworfen
    let (status, n) = im_feld(
        &mut app,
        vec![druck(Key::Named(Named::Escape), Modifiers::empty())],
    );
    assert_eq!(status, vec![event::Status::Captured], "{n:?}");
    assert!(
        n.iter().any(|m| matches!(m, Message::EditorAbbrechen)),
        "{n:?}"
    );
    assert!(offen(&app).editor.is_none());
}

/// Halb getippte Auszeichnung im Quelltext wird nicht übernommen, auch nicht beim
/// Verlassen der Zeile: Meldung, der Text bleibt im Feld.
#[test]
fn quelltext_kaputt_wird_nicht_uebernommen() {
    let (_dir, mut app) = frei_mit(&["Anna Muster", "Zweite Zeile"]);
    senden(&mut app, Message::Bearbeiten(0));
    senden(&mut app, Message::QuelltextUmschalten);
    assert!(editor(&app).quelltext);
    senden(
        &mut app,
        Message::QuelltextGeaendert("Anna [?Muster".into()),
    );
    senden(&mut app, Message::EditorFertig);
    assert_eq!(editor(&app).inhalt.text(), "Anna [?Muster");
    assert!(meldung(&app).contains("unvollständig"), "{}", meldung(&app));
    assert_eq!(text(&app, 0), "Anna Muster");
    senden(&mut app, Message::ZeileRunter);
    assert_eq!(editor(&app).inhalt.text(), "Anna [?Muster");
    assert_eq!(text(&app, 0), "Anna Muster");
    assert!(!offen(&app).geaendert);
}

/// Markierungen des Prüfers (ich unsicher, falsch gelesen) kennt nur das Feld: In den
/// Quelltext geht es dann nicht (Meldung), „Fertig“ behält sie – an einer vorhandenen
/// Stelle (a) und als neue Stelle des Prüfers (b).
#[test]
fn quelltext_verweigert_bei_markierung() {
    // a) vorhandene Stelle
    let (_d, _a, mut app) = dickert_mit_wort(Z3, "unehel.");
    senden(&mut app, Message::Formatieren(FormatArt::Falsch));
    senden(&mut app, Message::QuelltextUmschalten);
    assert!(!editor(&app).quelltext);
    assert!(meldung(&app).contains("Markierung"), "{}", meldung(&app));
    senden(&mut app, Message::EditorFertig);
    assert!(offen(&app).editor.is_none());
    assert_eq!(
        offen(&app).seite.zeile(Z3).unwrap()["unsicher"][0]["falsch"],
        true
    );

    // b) neue Stelle des Prüfers
    let (_dir, mut app) = frei_mit(&["Anna Muster"]);
    senden(&mut app, Message::Bearbeiten(0));
    editor_mut(&mut app).waehlen(0, 4);
    senden(&mut app, Message::Formatieren(FormatArt::IchUnsicher));
    senden(&mut app, Message::QuelltextUmschalten);
    assert!(!editor(&app).quelltext);
    assert!(meldung(&app).contains("Markierung"), "{}", meldung(&app));
    senden(&mut app, Message::EditorFertig);
    let z = offen(&app).seite.zeile(0).unwrap().clone();
    assert_eq!(z["text"], "[?Anna] Muster");
    assert_eq!(z["unsicher"][0]["pruefer"], true, "{z:?}");
}

/// Der Wechsel nach „Seiten“ übernimmt die Zeile; geht das nicht, bleibt der Workspace.
/// Rückgängig bleibt gesperrt, solange ein Editor offen ist, egal wo.
#[test]
fn rueckgaengig_in_seiten_mit_offenem_editor() {
    let (_d, _a, mut app) = dickert_mit_wort(Z12, "Anna");
    schreiben(&mut app, "Hanna");
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Seiten));
    assert_eq!(app.projekt().unwrap().workspace, Workspace::Seiten);
    assert!(offen(&app).editor.is_none());
    assert_eq!(text(&app, Z12), "12. Probezeile Hanna Muster");

    // ungültig (Zeile inzwischen anders geändert): Workspace bleibt, Text bleibt
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Pruefen));
    senden(&mut app, Message::Bearbeiten(Z12));
    schreiben(&mut app, "X");
    offen_mut(&mut app)
        .seite
        .zeile_mut(Z12)
        .unwrap()
        .insert("text".into(), "fremd".into());
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Seiten));
    assert_eq!(app.projekt().unwrap().workspace, Workspace::Pruefen);
    assert!(offen(&app).editor.is_some());
    assert!(!meldung(&app).is_empty());
    // auch wenn der Workspace anders gesetzt würde: Rückgängig gesperrt
    app.projekt_mut().unwrap().workspace = Workspace::Seiten;
    senden(&mut app, Message::Rueckgaengig);
    assert_eq!(meldung(&app), ERST_FERTIG.t());
    assert_eq!(text(&app, Z12), "fremd");
}

/// Navigation aus „Seiten“ übernimmt nichts still.
#[test]
fn navigieren_aus_seiten_uebernimmt_nicht() {
    let (_d, _a, mut app) = dickert_mit_wort(Z12, "Anna");
    schreiben(&mut app, "Hanna");
    app.projekt_mut().unwrap().workspace = Workspace::Seiten;
    senden(&mut app, Message::ZeileRunter);
    assert!(offen(&app).editor.is_some());
    assert_eq!(text(&app, Z12), "12. Probezeile Anna Muster");
}

/// R55: Vor „Neu laden“ wird die Zeile übernommen; geht das nicht, wartet das Neuladen
/// (Meldung, Editor bleibt). Nach dem Laden hängt der Editor an der Zeilen-id.
#[test]
fn neu_laden_uebernimmt_erst() {
    let (_d, _a, mut app) = dickert_mit_wort(Z12, "Anna");
    schreiben(&mut app, "Hanna");
    offen_mut(&mut app)
        .seite
        .zeile_mut(Z12)
        .unwrap()
        .insert("text".into(), "fremd".into());
    let tab = app.projekt().unwrap().id;
    app.dialog = Some(Dialog::Konflikt {
        tab,
        bestaetigen: false,
    });
    senden(&mut app, Message::KonfliktNeuLaden);
    assert!(offen(&app).editor.is_some(), "Editor bleibt");
    assert!(
        meldung(&app).contains("anders geändert"),
        "{}",
        meldung(&app)
    );
    assert_eq!(editor(&app).inhalt.text(), "12. Probezeile Hanna Muster");

    // Die neue Fassung hat eine Zeile mehr davor: der Editor folgt der id.
    let id = offen(&app).seite.zeile(Z12).unwrap()["id"].clone();
    assert!(id.is_string());
    let mut neu = offen(&app).seite.clone();
    neu.zeile_mut(Z12)
        .unwrap()
        .insert("text".into(), "12. Probezeile Anna Muster".into());
    let mut doc = neu.doc().clone();
    doc["zeilen"].as_array_mut().unwrap().insert(
        0,
        serde_json::json!({"n": 0, "text": "neu davor", "id": "z-00000000"}),
    );
    let neu = lesepult_kern::seite::Seite::aus_bytes(&serde_json::to_vec(&doc).unwrap()).unwrap();
    assert!(offen_mut(&mut app).neu_geladen(neu.clone(), "stand".into()));
    assert_eq!(editor(&app).zeile, Z12 + 1);
    senden(&mut app, Message::EditorFertig);
    assert_eq!(text(&app, Z12 + 1), "12. Probezeile Hanna Muster");

    // Ohne die id: Meldung beim Laden, der Text bleibt im Feld, „Fertig“ lehnt ab.
    senden(&mut app, Message::Bearbeiten(Z12 + 1));
    schreiben(&mut app, "Y");
    let mut doc = neu.doc().clone();
    doc["zeilen"].as_array_mut().unwrap().remove(Z12 + 1);
    let ohne = lesepult_kern::seite::Seite::aus_bytes(&serde_json::to_vec(&doc).unwrap()).unwrap();
    assert!(!offen_mut(&mut app).neu_geladen(ohne, "stand2".into()));
    assert!(editor(&app).inhalt.text().contains('Y'));
    senden(&mut app, Message::EditorFertig);
    assert!(offen(&app).editor.is_some());
    assert!(meldung(&app).contains("nicht mehr"), "{}", meldung(&app));
}

/// Die Mini-Leiste steht am Anfang der Auswahl, solange die Zeile ganz ins Feld passt;
/// sonst (das Feld kann waagerecht verschoben sein) am Feldanfang.
#[test]
fn minileiste_lage_bei_langer_zeile() {
    let (_d, _a, mut app) = dickert_mit_wort(Z12, "Muster");
    let e = editor(&app);
    let i = idx(&app, "Muster") as f32;
    let zeichen = lesepult_app::abschrift::ZEICHEN_BREITE * lesepult_app::abschrift::SCHRIFT;
    assert_eq!(
        e.auswahl_x(2000.0),
        lesepult_app::editor::FELD_RAND + i * zeichen
    );
    assert_eq!(e.auswahl_x(100.0), lesepult_app::editor::FELD_RAND);
    editor_mut(&mut app).waehlen(0, 0);
}

/// In einer unsicheren Stelle getippt, dann „Fertig“: Das ist die Lesung.
#[test]
fn getipptes_in_unsicherer_stelle_ist_die_lesung() {
    let (_dir, mut app) = frei_mit(&["Anna [?Mustr] ledig"]);
    senden(&mut app, Message::Bearbeiten(0));
    editor_mut(&mut app).waehlen(5, 10);
    senden(
        &mut app,
        Message::EditorAktion(Action::Edit(Edit::Paste(std::sync::Arc::new(
            "Muster".into(),
        )))),
    );
    senden(&mut app, Message::EditorFertig);
    let z = offen(&app).seite.zeile(0).unwrap().clone();
    assert_eq!(z["text"], "Anna Muster ledig");
    assert_eq!(z["aufgeloest"][0]["stelle"], "[?Mustr]");
    assert_eq!(z["aufgeloest"][0]["von"], "Prüfer");
}
