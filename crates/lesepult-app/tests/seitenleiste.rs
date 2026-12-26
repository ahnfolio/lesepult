//! Seitenleiste „Seiten“ neben „Aufbereiten“, „Prüfen“ und „Abschreiben“. Alles erfunden.

mod gemeinsam;

use gemeinsam::{leere_app, senden};
use iced::{Settings, Size};
use iced_test::simulator::Simulator;
use lesepult_app::app::{App, Menue, Message, Workspace};
use lesepult_app::aufbereiten::{Ansicht, AufbereitenNachricht as N, Umfang};
use lesepult_app::seitenleiste::LeisteNachricht as L;
use serde_json::{Value, json};

struct Probe {
    _d: tempfile::TempDir,
    _a: tempfile::TempDir,
    app: App,
    breite: f32,
}

fn eintrag(vorname: &str, datum: &str) -> Value {
    json!({"art": "Taufe", "datum": datum, "hausnummer": "3", "zeilen": [1],
        "personen": [{"rolle": "Vater", "vorname": vorname, "name": "Muster"}]})
}

fn probe(breite: f32) -> Probe {
    let d = tempfile::tempdir().unwrap();
    let daten = d.path().join("Musterdorf");
    let schreiben = |rel: &str, v: Value| {
        let p = daten.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, v.to_string()).unwrap();
    };
    schreiben(
        "projekt.json",
        json!({"titel": "Musterdorf", "muster": "frei", "zusaetze": ["eintraege"]}),
    );
    let seite = |text: &str, stand: &str, e: Vec<Value>| {
        json!({"zeilen": [{"n": 1, "y": 0.1, "text": text}], "status": stand,
            "geprueft": stand == "geprueft", "eintraege": e})
    };
    schreiben(
        "V/SAM_9001.json",
        seite("Joh. Muster", "geprueft", vec![eintrag("Joh.", "")]),
    );
    schreiben(
        "V/SAM_9002.json",
        seite(
            "Eva Ahorner",
            "geprueft",
            vec![eintrag("Eva", "1809-01-01")],
        ),
    );
    schreiben(
        "V/SAM_9003.json",
        seite("Haus am Bach", "bearbeitung", vec![]),
    );
    schreiben("VI/SAM_9004.json", seite("Weinberg", "offen", vec![]));
    let (a, mut app) = leere_app();
    senden(&mut app, Message::FensterGroesse(Size::new(breite, 900.0)));
    app.projekt_laden_sofort(&daten, &d.path().join("arbeit"));
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Aufbereiten));
    Probe {
        _d: d,
        _a: a,
        app,
        breite,
    }
}

impl Probe {
    fn ui(&self) -> Simulator<'_, Message> {
        Simulator::with_size(Settings::default(), (self.breite, 900.0), self.app.view())
    }

    fn da(&self, text: &str) -> bool {
        self.ui().find(text).is_ok()
    }

    fn klick(&mut self, text: &str) {
        let neu: Vec<Message> = {
            let mut u = self.ui();
            u.click(text).unwrap_or_else(|e| panic!("„{text}“: {e:?}"));
            u.into_messages().collect()
        };
        assert!(!neu.is_empty(), "„{text}“ tut nichts");
        for m in neu {
            senden(&mut self.app, m);
        }
    }

    fn umfang(&self) -> Umfang {
        self.app.projekt().unwrap().aufbereiten.umfang.clone()
    }
}

#[test]
fn band_und_seite_waehlen_den_umfang() {
    let mut p = probe(1440.0);
    assert!(p.da("Ganzes Projekt") && p.da("Band V") && p.da("Band VI"));
    assert!(!p.da("SAM_9001"), "zugeklappt");
    p.klick("Band V");
    assert_eq!(p.umfang(), Umfang::Ordner("V".into()));
    assert!(p.da("SAM_9001") && p.da("geprüft") && p.da("in Arbeit"));
    // Wie viel fehlt, steht nur neben „Fehlende Angaben“ und „Personen“.
    assert!(!p.da("1 Frage"));
    senden(&mut p.app, Message::Aufbereiten(N::Ansicht(Ansicht::Fehlt)));
    for text in ["SAM_9001", "1 Frage", "geklärt", "in Arbeit"] {
        assert!(p.da(text), "„{text}“ fehlt");
    }
    p.klick("SAM_9001");
    assert_eq!(p.umfang(), Umfang::Seite("V/SAM_9001.json".into()));
    assert_eq!(
        p.app.projekt().unwrap().workspace,
        Workspace::Aufbereiten,
        "bleibt im Bereich"
    );
    // Noch ein Klick auf das gewählte Band klappt es zu.
    p.klick("Band V");
    p.klick("Band V");
    assert!(!p.da("SAM_9001"));
    p.klick("Ganzes Projekt");
    assert_eq!(p.umfang(), Umfang::Alles);
}

#[test]
fn seiten_knopf_klappt_die_leiste_auf_und_zu() {
    let mut p = probe(1440.0);
    assert!(p.da("Übersicht"));
    p.klick("Seiten");
    assert!(!p.da("Übersicht"));
    // „Prüfen“ beginnt ohne Leiste und merkt sich seine eigene Wahl.
    senden(&mut p.app, Message::SeiteOeffnen("V/SAM_9001.json".into()));
    assert!(!p.da("Übersicht"));
    p.klick("Seiten");
    assert!(p.da("Übersicht"));
    assert!(!p.da("Ganzes Projekt"), "nur in „Aufbereiten“");
    p.klick("Band V");
    if !p.da("SAM_9002") {
        p.klick("Band V");
    }
    p.klick("SAM_9002");
    let t = p.app.projekt().unwrap();
    assert_eq!(t.offen.as_ref().unwrap().rel, "V/SAM_9002.json");
    p.klick("Übersicht");
    assert_eq!(p.app.projekt().unwrap().workspace, Workspace::Seiten);
}

#[test]
fn suche_findet_seite_und_wort() {
    let mut p = probe(1440.0);
    senden(&mut p.app, Message::Leiste(L::Suche("ahorner".into())));
    assert!(p.da("SAM_9002") && !p.da("SAM_9001") && !p.da("Band VI"));
    senden(&mut p.app, Message::Leiste(L::Suche("9004".into())));
    assert!(p.da("SAM_9004") && !p.da("SAM_9002"));
    senden(&mut p.app, Message::Leiste(L::Suche("nirgends".into())));
    assert!(p.da("Keine Seite passt."));
}

#[test]
fn filter_nach_stand() {
    let mut p = probe(1440.0);
    p.klick("In Arbeit");
    assert!(p.da("Band V") && !p.da("Band VI"));
    p.klick("Band V");
    assert!(p.da("SAM_9003") && !p.da("SAM_9001"));
}

#[test]
fn schmales_fenster_beginnt_zu_und_schliesst_nach_der_wahl() {
    let mut p = probe(1100.0);
    assert!(!p.da("Übersicht"));
    p.klick("Seiten");
    p.klick("Band V");
    p.klick("SAM_9002");
    assert_eq!(p.umfang(), Umfang::Seite("V/SAM_9002.json".into()));
    assert!(!p.da("Übersicht"));
}

#[test]
fn seiten_steht_nicht_in_der_bereichswahl() {
    let mut p = probe(1440.0);
    p.klick("Seiten");
    senden(&mut p.app, Message::MenueUmschalten(Menue::Workspace));
    for text in ["Abschreiben", "Prüfen"] {
        assert!(p.da(text), "„{text}“ fehlt");
    }
    // Nur der Knopf, der die Leiste öffnet, heißt so.
    p.klick("Prüfen");
    assert_eq!(p.app.projekt().unwrap().workspace, Workspace::Pruefen);
}
