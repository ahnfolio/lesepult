//! Zusätze: Registry, Werkzeug-Filter und Verteilung der Nachrichten.

mod gemeinsam;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use gemeinsam::{app_mit_projekt, senden};
use iced::Task;
use lesepult_app::app::{App, Message, Workspace};
use lesepult_app::zusaetze::kontext::{Kontext, KontextMut};
use lesepult_app::zusaetze::{self, Zusatz, ZusatzNachricht, ki_lesung};
use lesepult_kern::ort;
use lesepult_kern::zusatz::ZusatzId;

fn ids(z: &[Box<dyn Zusatz>]) -> Vec<&'static str> {
    z.iter().map(|z| z.id().id()).collect()
}

/// Projekt aus einem Ordner mit der gegebenen `projekt.json` (oder ohne).
fn projekt_mit(json: Option<&str>) -> (tempfile::TempDir, ort::Projekt) {
    let dir = tempfile::tempdir().unwrap();
    let daten = dir.path().join("Abschrift");
    std::fs::create_dir_all(&daten).unwrap();
    if let Some(j) = json {
        std::fs::write(daten.join("projekt.json"), j).unwrap();
    }
    let p = ort::projekt_aus_ordner(&daten, None, &dir.path().join("arbeit")).unwrap();
    (dir, p)
}

#[test]
fn dickert_hat_vier_zusaetze_und_das_diktat() {
    let (_d, p) = projekt_mit(None);
    let z = zusaetze::fuer_projekt(&p.zusaetze_ein());
    assert_eq!(
        ids(&z),
        [
            "ki-lesung",
            "bildausschnitte",
            "zeichenkatalog",
            "eintraege",
            "diktat"
        ]
    );
    assert_eq!(ids(&zusaetze::alle()).len(), 5);
}

#[test]
fn alias_kurzschrift_ergibt_bildausschnitte_und_katalog() {
    let (_d, p) = projekt_mit(Some(r#"{"muster": "frei", "zusaetze": ["kurzschrift"]}"#));
    let z = zusaetze::fuer_projekt(&p.zusaetze_ein());
    assert_eq!(ids(&z), ["bildausschnitte", "zeichenkatalog", "diktat"]);
}

/// Alias „kurzschrift“ und ausdrücklich „bildausschnitte“: jeder Zusatz nur einmal.
#[test]
fn alias_und_id_ohne_doppelte() {
    let (_d, p) = projekt_mit(Some(
        r#"{"muster": "frei", "zusaetze": ["kurzschrift", "bildausschnitte", "zeichenkatalog"]}"#,
    ));
    let z = zusaetze::fuer_projekt(&p.zusaetze_ein());
    assert_eq!(ids(&z), ["bildausschnitte", "zeichenkatalog", "diktat"]);
}

#[test]
fn freies_projekt_hat_nur_das_diktat() {
    let (_d, p) = projekt_mit(Some(r#"{"muster": "frei", "zusaetze": []}"#));
    assert_eq!(ids(&zusaetze::fuer_projekt(&p.zusaetze_ein())), ["diktat"]);
}

#[test]
fn werkzeuge_nur_eingeschaltete() {
    let (_d, mit) = projekt_mit(None);
    let (_e, ohne) = projekt_mit(Some(r#"{"muster": "frei", "zusaetze": []}"#));
    let namen = |p: &ort::Projekt, ws: Workspace| {
        let z = zusaetze::fuer_projekt(&p.zusaetze_ein());
        let k = Kontext {
            projekt: p,
            seite: None,
            workspace: ws,
        };
        zusaetze::werkzeuge_fuer(&z, &k)
            .iter()
            .map(|w| w.name)
            .collect::<Vec<_>>()
    };
    assert!(namen(&mit, Workspace::Abschreiben).contains(&"Nächste Maschinen-Stelle"));
    // nur in den Workspaces, für die das Werkzeug gilt
    assert!(!namen(&mit, Workspace::Seiten).contains(&"Nächste Maschinen-Stelle"));
    // Einträge macht man in „Eintragen“, nicht beim Abschreiben.
    assert!(!namen(&mit, Workspace::Abschreiben).contains(&"Eintrag hinzufügen"));
    assert!(namen(&ohne, Workspace::Abschreiben).is_empty());
    assert!(namen(&ohne, Workspace::Pruefen).is_empty());
}

#[derive(Debug)]
struct Zaehler(Arc<AtomicUsize>);

impl Zusatz for Zaehler {
    fn id(&self) -> ZusatzId {
        ZusatzId::KiLesung
    }
    fn name(&self) -> &'static str {
        "Zähler"
    }
    fn update(&mut self, _n: ZusatzNachricht, _k: &mut KontextMut<'_>) -> Task<Message> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Task::none()
    }
}

fn platzhalter() -> Message {
    Message::Zusatz(ZusatzNachricht::KiLesung(
        ki_lesung::Nachricht::GrundUmschalten,
    ))
}

#[test]
fn zusatz_nachricht_erreicht_zusatz() {
    let (_d, mut app, _) = app_mit_projekt();
    let zaehler = Arc::new(AtomicUsize::new(0));
    app.projekt_mut().unwrap().zusaetze = vec![Box::new(Zaehler(zaehler.clone()))];
    senden(&mut app, platzhalter());
    senden(&mut app, platzhalter());
    assert_eq!(zaehler.load(Ordering::SeqCst), 2);
    // Eine Nachricht für einen nicht eingeschalteten Zusatz geht ins Leere.
    senden(
        &mut app,
        Message::Zusatz(ZusatzNachricht::Eintraege(
            lesepult_app::zusaetze::eintraege::Nachricht::Neu,
        )),
    );
    assert_eq!(zaehler.load(Ordering::SeqCst), 2);
}

#[test]
fn nachricht_ohne_projekt_tut_nichts() {
    let (_d, mut app) = gemeinsam::leere_app();
    senden(&mut app, platzhalter());
    assert!(app.tabs.len() == 1 && app.meldung.is_none());
}

/// Ein Zusatz ändert die offene Seite; das Kennzeichen `geaendert` steht danach.
#[derive(Debug)]
struct Aender;

impl Zusatz for Aender {
    fn id(&self) -> ZusatzId {
        ZusatzId::KiLesung
    }
    fn name(&self) -> &'static str {
        "Ändern"
    }
    fn update(&mut self, _n: ZusatzNachricht, k: &mut KontextMut<'_>) -> Task<Message> {
        let ging = k.seite_aendern(|_s| {});
        assert_eq!(ging, k.seite().is_some());
        Task::none()
    }
}

#[test]
fn seite_aendern_markiert_zentral() {
    use lesepult_app::pruefen::OffeneSeite;
    let (_d, mut app, _) = app_mit_projekt();
    let tab = app.projekt_mut().unwrap();
    tab.zusaetze = vec![Box::new(Aender)];
    // ohne offene Seite passiert nichts (und es stürzt nichts ab)
    senden(&mut app, platzhalter());
    let tab = app.projekt_mut().unwrap();
    tab.offen = Some(OffeneSeite::neu(
        "Foto 1.json".into(),
        lesepult_kern::seite::Seite::aus_bytes(br#"{"zeilen": []}"#).unwrap(),
        None,
    ));
    senden(&mut app, platzhalter());
    assert!(app.projekt().unwrap().offen.as_ref().unwrap().geaendert);
}

/// Ein Zusatz darf in seinen Ansichten aus Projekt und Seite borgen (Lebensdauer `'a`
/// von `Kontext<'a>`).
#[derive(Debug)]
struct Borgt;

impl Zusatz for Borgt {
    fn id(&self) -> ZusatzId {
        ZusatzId::KiLesung
    }
    fn name(&self) -> &'static str {
        "Borgt"
    }
    fn update(&mut self, _n: ZusatzNachricht, _k: &mut KontextMut<'_>) -> Task<Message> {
        Task::none()
    }
    fn ansicht<'a>(&'a self, k: &Kontext<'a>) -> Option<iced::Element<'a, Message>> {
        Some(iced::widget::text(k.projekt.titel.as_str()).into())
    }
    fn inspektor<'a>(&'a self, k: &Kontext<'a>) -> Option<zusaetze::InspektorTab<'a>> {
        let seite = k.seite?;
        Some(zusaetze::InspektorTab {
            symbol: gestalt::symbole::UMRAHMT,
            titel: seite.rel.clone(),
            inhalt: iced::widget::text(seite.rel.as_str()).into(),
        })
    }
    fn einstellungen<'a>(&'a self, k: &Kontext<'a>) -> Option<iced::Element<'a, Message>> {
        Some(iced::widget::text(k.projekt.name.as_str()).into())
    }
    fn inspektor_abschnitt<'a>(
        &'a self,
        _reiter: lesepult_app::inspektor::InspektorReiter,
        k: &Kontext<'a>,
    ) -> Option<iced::Element<'a, Message>> {
        Some(iced::widget::text(k.projekt.titel.as_str()).into())
    }
}

#[test]
fn ansichten_borgen_aus_dem_kontext() {
    let (_d, p) = projekt_mit(Some(
        r#"{"titel": "Heft", "muster": "frei", "zusaetze": []}"#,
    ));
    let offen = lesepult_app::pruefen::OffeneSeite::neu(
        "Foto 1.json".into(),
        lesepult_kern::seite::Seite::aus_bytes(br#"{"zeilen": []}"#).unwrap(),
        None,
    );
    let k = Kontext {
        projekt: &p,
        seite: Some(&offen),
        workspace: Workspace::Seiten,
    };
    let z = Borgt;
    assert!(z.ansicht(&k).is_some());
    assert!(z.einstellungen(&k).is_some());
    assert_eq!(z.inspektor(&k).unwrap().titel, "Foto 1.json");
}

#[allow(dead_code)]
fn _app_typ(_: &App) {}
