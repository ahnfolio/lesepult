//! Namenshilfe in „Prüfen“: Namen aus der Projektdatei der Hausgeschichte zu einem unsicher
//! gelesenen Familiennamen. Alles erfunden, alles unter `tempfile`.

mod gemeinsam;
#[path = "../../lesepult-kern/tests/aufbereiten_hilfe/mod.rs"]
mod hilfe;

use std::path::{Path, PathBuf};

use gemeinsam::{leere_app, senden};
use iced::Settings;
use iced_test::simulator::Simulator;
use lesepult_app::app::{App, Message};
use lesepult_app::aufbereiten::AufbereitenNachricht as N;
use lesepult_app::inspektor::{InspektorNachricht as I, InspektorReiter};
use serde_json::{Value, json};

struct Probe {
    dir: tempfile::TempDir,
    _a: tempfile::TempDir,
    _h: tempfile::TempDir,
    app: App,
    daten: PathBuf,
    haus: PathBuf,
}

const SEITE: &str = "V/SAM_9001.json";

fn projekt(wurzel: &Path) -> PathBuf {
    let daten = wurzel.join("Musterdorf");
    std::fs::create_dir_all(daten.join("V")).unwrap();
    std::fs::write(
        daten.join("projekt.json"),
        json!({"titel": "Musterdorf", "muster": "dickert", "zusaetze": ["eintraege"]}).to_string(),
    )
    .unwrap();
    let vater = |n: i64, haus: &str, name: &str| {
        json!({"id": format!("e-{n}"), "art": "Taufe", "datum": "1809-05-12", "hausnummer": haus,
            "zeilen": [n],
            "personen": [{"rolle": "Vater", "vorname": "Gg.", "name": name, "beruf": "Bauer"}]})
    };
    let zeile = |n: i64, text: &str, stelle: &str| {
        json!({"n": n, "id": format!("z-{n}"), "y": 0.1 * n as f64, "text": text,
            "unsicher": [{"stelle": stelle, "lesarten": []}]})
    };
    let v = json!({
        "zeilen": [
            zeile(1, "Gg. [?Anderer] Bauer 114", "[?Anderer]"),
            zeile(2, "Gg. [?Birkl] Bauer 12", "[?Birkl]"),
        ],
        "eintraege": [vater(1, "114", "[?Anderer]"), vater(2, "12", "[?Birkl]")],
    });
    std::fs::write(daten.join(SEITE), v.to_string()).unwrap();
    daten
}

/// Projekt mit offener Seite; die Hausgeschichte ist noch nicht gewählt.
fn probe() -> Probe {
    let dir = tempfile::tempdir().unwrap();
    let daten = projekt(dir.path());
    let z = "Zählung 1796";
    let (_h, haus) = hilfe::projektdatei(&[
        (z, "114".into(), "Günter", "Brandkataster", Some(1801)),
        (z, "114".into(), "Günter", "Brandkataster", Some(1817)),
        (z, "114".into(), "Anders", "Häuserliste", Some(1808)),
        (z, "31".into(), "Beispiel", "Häuserliste", Some(1808)),
    ]);
    let (_a, mut app) = leere_app();
    app.projekt_laden_sofort(&daten, &dir.path().join("arbeit"));
    senden(&mut app, Message::SeiteOeffnen(SEITE.into()));
    let mut p = Probe {
        dir,
        _a,
        _h,
        app,
        daten,
        haus,
    };
    p.zeile(0);
    p
}

impl Probe {
    fn zeile(&mut self, zi: usize) {
        let o = self.app.projekt_mut().unwrap().offen.as_mut().unwrap();
        o.auswahl = Some(zi);
        o.stelle = None;
        o.inspektor = InspektorReiter::Unsicher;
    }

    fn waehlen(&mut self, pfad: PathBuf) {
        let tab = self.app.projekt().unwrap().id;
        senden(
            &mut self.app,
            Message::Aufbereiten(N::HausGewaehlt(tab, Some(pfad))),
        );
    }

    fn ui(&self) -> Simulator<'_, Message> {
        Simulator::with_size(Settings::default(), (1626.0, 1068.0), self.app.view())
    }

    fn da(&self, text: &str) -> bool {
        self.ui().find(text).is_ok()
    }

    fn klick(&mut self, text: &str) -> usize {
        let neu: Vec<Message> = {
            let mut u = self.ui();
            u.click(text).unwrap_or_else(|e| panic!("„{text}“: {e:?}"));
            u.into_messages().collect()
        };
        let n = neu.len();
        for m in neu {
            senden(&mut self.app, m);
        }
        n
    }

    fn seite(&self) -> Value {
        let o = self.app.projekt().unwrap().offen.as_ref().unwrap();
        serde_json::to_value(o.seite.doc()).unwrap()
    }
}

#[test]
fn namen_im_haus_ohne_vorauswahl() {
    let mut p = probe();
    assert!(!p.da("In Haus 114 bekannt"));
    p.waehlen(p.haus.clone());
    for text in [
        "In Haus 114 bekannt",
        "Günter",
        "Brandkataster, 1801–1817",
        "Anders",
        "Häuserliste, 1808",
    ] {
        assert!(p.da(text), "„{text}“ fehlt: {:?}", p.app.meldung);
    }
    assert!(!p.da("Beispiel"));
    // Nichts ist vorausgewählt: Der Knopf geht noch nicht.
    let vorher = p.seite();
    assert_eq!(p.klick("Diesen Namen übernehmen"), 0);
    assert_eq!(p.seite(), vorher);
    // Haus 12 kennt die Hausgeschichte nicht.
    p.zeile(1);
    assert!(!p.da("Diesen Namen übernehmen"));
}

#[test]
fn name_uebernehmen_mit_vermerk_und_rueckgaengig() {
    let mut p = probe();
    p.waehlen(p.haus.clone());
    let vorher = p.seite();
    p.klick("Anders");
    assert_eq!(p.seite(), vorher, "erst der Knopf übernimmt");
    p.klick("Diesen Namen übernehmen");
    let s = p.seite();
    assert_eq!(s["zeilen"][0]["text"], "Gg. Anders Bauer 114");
    assert_eq!(s["zeilen"][0]["aufgeloest"][0]["namenshilfe"], true);
    assert_eq!(s["eintraege"][0]["personen"][0]["name"], "Anders");
    senden(&mut p.app, Message::Rueckgaengig);
    assert_eq!(p.seite()["zeilen"][0]["text"], "Gg. [?Anderer] Bauer 114");
}

#[test]
fn wahl_gilt_nur_fuer_ihre_stelle() {
    let mut p = probe();
    p.waehlen(p.haus.clone());
    p.klick("Anders");
    let vorher = p.seite();
    p.zeile(1);
    senden(&mut p.app, Message::Inspektor(I::HausnameUebernehmen));
    assert_eq!(p.seite(), vorher);
}

#[test]
fn projektdatei_wird_je_projekt_gemerkt() {
    let mut p = probe();
    p.waehlen(p.haus.clone());
    let e = p.app.einstellungen.clone();
    assert_eq!(
        e.hausgeschichte(&p.app.projekt().unwrap().projekt.daten),
        Some(&p.haus)
    );
    // Beim nächsten Öffnen ist die Hilfe ohne weiteres Zutun da.
    let (_a, mut app) = leere_app();
    app.einstellungen = e;
    app.projekt_laden_sofort(&p.daten, &p.dir.path().join("arbeit2"));
    senden(&mut app, Message::SeiteOeffnen(SEITE.into()));
    p.app = app;
    p.zeile(0);
    assert!(p.da("In Haus 114 bekannt"));
}

#[test]
fn falsche_datei_wird_nicht_gemerkt() {
    let mut p = probe();
    p.waehlen(p.haus.clone());
    let falsch = p.dir.path().join("Notizen.hausgeschichte");
    std::fs::write(&falsch, "kein Projekt").unwrap();
    p.waehlen(falsch);
    assert!(p.app.meldung.as_ref().unwrap().fehler);
    let daten = p.app.projekt().unwrap().projekt.daten.clone();
    assert_eq!(p.app.einstellungen.hausgeschichte(&daten), Some(&p.haus));
    assert!(p.da("In Haus 114 bekannt"), "die bisherige gilt weiter");
}

#[test]
fn verschwundene_datei_wird_gemeldet() {
    let mut p = probe();
    let daten = p.app.projekt().unwrap().projekt.daten.clone();
    p.app
        .einstellungen
        .hausgeschichte_merken(&daten, Some(p.dir.path().join("weg.hausgeschichte")));
    p.app.meldung = None;
    senden(&mut p.app, Message::MarkenUmschalten);
    assert!(p.app.meldung.as_ref().is_some_and(|m| m.fehler));
    // Nur einmal, nicht nach jedem Klick.
    p.app.meldung = None;
    senden(&mut p.app, Message::MarkenUmschalten);
    assert!(!p.app.meldung.as_ref().is_some_and(|m| m.fehler));
}

#[test]
fn einstellungen_zeigen_und_entfernen_die_datei() {
    let mut p = probe();
    p.waehlen(p.haus.clone());
    senden(&mut p.app, Message::EinstellungenZeigen);
    senden(&mut p.app, Message::EinstellungenBereich(2));
    assert!(p.da("Hausgeschichte"));
    assert!(p.da(&p.haus.display().to_string()));
    p.klick("Entfernen");
    senden(&mut p.app, Message::EinstellungenSchliessen);
    assert!(!p.da("In Haus 114 bekannt"));
}
