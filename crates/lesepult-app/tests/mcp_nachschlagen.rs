//! `namen_nachschlagen` und `name_vorschlagen`: Die KI sieht zu einem unsicheren Namen in der
//! Hausgeschichte nach. Alles erfunden, alles unter `tempfile`.

mod gemeinsam;
#[path = "../../lesepult-kern/tests/aufbereiten_hilfe/mod.rs"]
mod hilfe;

use std::path::PathBuf;

use gemeinsam::{leere_app, senden};
use iced::Settings;
use iced_test::simulator::Simulator;
use lesepult_app::app::{App, Message};
use lesepult_app::aufbereiten::AufbereitenNachricht as N;
use lesepult_app::inspektor::InspektorReiter;
use lesepult_app::mcp::{Quellen, antwort};
use serde_json::{Value, json};

const SEITE: &str = "V/SAM_9001.json";

struct Probe {
    dir: tempfile::TempDir,
    _h: tempfile::TempDir,
    q: Quellen,
    daten: PathBuf,
    haus: PathBuf,
}

/// Zeile 1: unsicherer Name in Haus 114. Zeile 2: sicher gelesen, im Haus heißt man anders.
/// Zeile 3: Kurzschrift.
fn probe() -> Probe {
    let dir = tempfile::tempdir().unwrap();
    // Wie die App; `std` schriebe unter Windows `\\?\C:\…`.
    let daten = dunce::canonicalize(dir.path()).unwrap().join("Musterdorf");
    std::fs::create_dir_all(daten.join("V")).unwrap();
    std::fs::write(
        daten.join("projekt.json"),
        json!({"titel": "Musterdorf", "muster": "dickert", "zusaetze": ["eintraege"]}).to_string(),
    )
    .unwrap();
    let vater = |n: i64, name: &str| {
        json!({"id": format!("e-{n}"), "art": "Taufe", "datum": "1809-05-12", "hausnummer": "114",
            "zeilen": [n], "personen": [{"rolle": "Vater", "vorname": "Gg.", "name": name}]})
    };
    let v = json!({
        "zeilen": [
            {"n": 1, "id": "z-1", "y": 0.1, "text": "Gg. [?Anderer] 114",
                "unsicher": [{"stelle": "[?Anderer]", "lesarten": ["Anderer"]}]},
            {"n": 2, "id": "z-2", "y": 0.2, "text": "Gg. Birkl 114"},
            {"n": 3, "id": "z-3", "y": 0.3, "text": "Gg. [?Geheimwort] 114", "unsicher": [
                {"stelle": "[?Geheimwort]", "lesarten": ["Geheimwort"], "kurzschrift": {"zeichen": ["k-k"]}}]},
        ],
        "eintraege": [vater(1, "[?Anderer]"), vater(2, "Birkl"), vater(3, "Geheimwort")],
    });
    std::fs::write(daten.join(SEITE), v.to_string()).unwrap();
    let z = "Zählung 1796";
    let (_h, haus) = hilfe::projektdatei(&[
        (z, "114".into(), "Günter", "Brandkataster", Some(1801)),
        (z, "114".into(), "Günter", "Brandkataster", Some(1817)),
        (z, "31".into(), "Beispiel", "Häuserliste", Some(1808)),
    ]);
    let q = Quellen {
        einstellungen: Some(dir.path().join("einstellungen.json")),
        heim: None,
        arbeit_wurzel: dir.path().join("arbeit"),
        programm: Default::default(),
    };
    let p = Probe {
        dir,
        _h,
        q,
        daten,
        haus,
    };
    p.erlauben(true);
    p
}

impl Probe {
    fn erlauben(&self, an: bool) {
        let schluessel = self.daten.to_string_lossy();
        let mut e =
            json!({"zuletzt": [self.daten], "hausgeschichte": {schluessel.clone(): self.haus}});
        if an {
            e["ki_nachschlagen"] = json!([schluessel]);
        }
        std::fs::write(self.q.einstellungen.as_ref().unwrap(), e.to_string()).unwrap();
    }

    fn rufen(&self, name: &str, mut a: Value) -> (bool, String) {
        a["projekt"] = json!("Musterdorf");
        let m = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": {"name": name, "arguments": a}});
        let r = antwort(&self.q, m.to_string().as_bytes()).unwrap();
        let r = &r["result"];
        let text = r["content"][0]["text"].as_str().unwrap_or_default();
        (r["isError"] == false, text.to_owned())
    }

    fn nachschlagen(&self, zeile: i64) -> (bool, String) {
        self.rufen(
            "namen_nachschlagen",
            json!({"seite": SEITE, "zeile": zeile}),
        )
    }

    fn vorschlagen(&self, zeile: i64, name: &str) -> (bool, String) {
        let (_, t) = self.rufen("seite_lesen", json!({"seite": SEITE}));
        let fassung = t.split("Fassung ").nth(1).unwrap().lines().next().unwrap();
        self.rufen(
            "name_vorschlagen",
            json!({"seite": SEITE, "fassung": fassung, "zeile": zeile, "stelle": 1, "name": name,
                "grund": "Der erste Buchstabe ist ein G."}),
        )
    }

    fn datei(&self) -> Value {
        serde_json::from_slice(&std::fs::read(self.daten.join(SEITE)).unwrap()).unwrap()
    }

    fn app(&self) -> (tempfile::TempDir, App) {
        let (a, mut app) = leere_app();
        app.projekt_laden_sofort(&self.daten, &self.dir.path().join("arbeit"));
        senden(&mut app, Message::SeiteOeffnen(SEITE.into()));
        let o = app.projekt_mut().unwrap().offen.as_mut().unwrap();
        (o.auswahl, o.inspektor) = (Some(0), InspektorReiter::Unsicher);
        let tab = app.projekt().unwrap().id;
        let n = N::HausGewaehlt(tab, Some(self.haus.clone()));
        senden(&mut app, Message::Aufbereiten(n));
        (a, app)
    }
}

fn da(app: &App, text: &str) -> bool {
    Simulator::with_size(Settings::default(), (1626.0, 1068.0), app.view())
        .find(text)
        .is_ok()
}

fn klick(app: &mut App, text: &str) {
    let neu: Vec<Message> = {
        let mut u = Simulator::with_size(Settings::default(), (1626.0, 1068.0), app.view());
        u.click(text).unwrap_or_else(|e| panic!("„{text}“: {e:?}"));
        u.into_messages().collect()
    };
    for m in neu {
        senden(app, m);
    }
}

#[test]
fn nachschlagen_anfangs_aus() {
    let p = probe();
    p.erlauben(false);
    let vorher = p.datei();
    for (gut, t) in [p.nachschlagen(1), p.vorschlagen(1, "Günter")] {
        assert!(!gut && t.contains("Einstellungen"), "{t}");
        assert!(!t.contains("Günter") && !t.contains("Brandkataster"), "{t}");
    }
    assert_eq!(p.datei(), vorher);
}

#[test]
fn nachschlagen_nur_bei_gespeicherter_unsicherer_stelle() {
    let p = probe();
    let vorher = p.datei();
    let (gut, t) = p.nachschlagen(1);
    assert!(
        gut && t.contains("Stelle 1 „[?Anderer]“, Haus 114: Günter (Brandkataster, 1801–1817)"),
        "{t}"
    );
    assert!(!t.contains("Beispiel"), "nur dieses Haus: {t}");
    // Sicher Gelesenes wird nie angeglichen.
    let (gut, t) = p.nachschlagen(2);
    assert!(!gut && !t.contains("Günter"), "{t}");
    assert!(!p.vorschlagen(2, "Günter").0);
    assert!(!p.nachschlagen(9).0);
    assert_eq!(p.datei(), vorher);
}

#[test]
fn nachschlagen_nie_bei_kurzschrift() {
    let p = probe();
    let vorher = p.datei();
    for (gut, t) in [p.nachschlagen(3), p.vorschlagen(3, "Günter")] {
        assert!(!gut, "{t}");
        assert!(!t.contains("Günter") && !t.contains("Geheimwort"), "{t}");
    }
    assert_eq!(p.datei(), vorher);
}

#[test]
fn nur_bekannte_namen_und_nie_auf_geprueften_seiten() {
    let p = probe();
    let vorher = p.datei();
    let (gut, t) = p.vorschlagen(1, "Beispiel");
    assert!(!gut && t.contains("nicht bekannt"), "{t}");
    let (gut, t) = p.rufen(
        "name_vorschlagen",
        json!({"seite": SEITE, "fassung": "alt", "zeile": 1, "stelle": 1, "name": "Günter", "grund": "x"}),
    );
    assert!(!gut && t.contains("inzwischen"), "{t}");
    assert_eq!(p.datei(), vorher);
    let mut d = vorher;
    d["geprueft"] = json!(true);
    std::fs::write(p.daten.join(SEITE), d.to_string()).unwrap();
    let (gut, t) = p.vorschlagen(1, "Günter");
    assert!(!gut && t.contains("geprüft"), "{t}");
    assert_eq!(p.datei(), d);
}

#[test]
fn nachgeschlagenes_bleibt_unsicher_bis_mensch_entscheidet() {
    let p = probe();
    let mut vorher = p.datei();
    let (gut, t) = p.vorschlagen(1, "Günter");
    assert!(gut, "{t}");
    let d = p.datei();
    vorher["zeilen"][0]["unsicher"][0]["ki_vorschlag"] =
        json!({"name": "Günter", "grund": "Der erste Buchstabe ist ein G."});
    assert_eq!(d["zeilen"], vorher["zeilen"], "Text und Lesarten bleiben");
    assert_eq!(d["eintraege"], vorher["eintraege"]);
    // In „Prüfen“ steht der Vorschlag beim Namen, gewählt ist nichts.
    let (_a, mut app) = p.app();
    assert!(da(&app, "KI schlägt vor"));
    assert!(da(&app, "Der erste Buchstabe ist ein G."));
    let seite = |app: &App| {
        let o = app.projekt().unwrap().offen.as_ref().unwrap();
        serde_json::to_value(o.seite.doc()).unwrap()
    };
    let offen = seite(&app);
    klick(&mut app, "Diesen Namen übernehmen");
    assert_eq!(seite(&app), offen, "nichts ist vorausgewählt");
    klick(&mut app, "Günter");
    klick(&mut app, "Diesen Namen übernehmen");
    let s = seite(&app);
    assert_eq!(s["zeilen"][0]["text"], "Gg. Günter 114");
    assert_eq!(s["zeilen"][0]["aufgeloest"][0]["namenshilfe"], true);
}

#[test]
fn schalter_in_den_einstellungen() {
    let p = probe();
    let (_a, mut app) = p.app();
    let an = |app: &App| {
        let daten = &app.projekt().unwrap().projekt.daten;
        app.einstellungen.ki_darf_nachschlagen(daten)
    };
    assert!(!an(&app), "anfangs aus");
    senden(&mut app, Message::EinstellungenZeigen);
    senden(&mut app, Message::EinstellungenBereich(2));
    assert!(da(&app, "KI darf Namen nachschlagen"));
    senden(&mut app, Message::Aufbereiten(N::KiNachschlagen(true)));
    assert!(an(&app));
    // Ohne Hausgeschichte gilt auch die Erlaubnis nicht mehr.
    klick(&mut app, "Entfernen");
    assert!(!an(&app) && !da(&app, "KI darf Namen nachschlagen"));
}
