//! Task 25o: Werkzeugleiste als Band mit Symbolen, Fußleiste, ein Suchfeld. Alle Seiten sind
//! erfunden, die Fotos gezeichnet, alles liegt unter `tempfile`.

mod gemeinsam;

use std::collections::BTreeSet;

use gemeinsam::{app_mit_dickert, leere_app, senden, testfoto, ui};
use gestalt::{stil, symbole};
use iced::widget::Id;
use iced::{Point, Rectangle, Settings, Size};
use iced_test::simulator::Simulator;
use lesepult_app::app::{App, Menue, Message, Workspace};
use lesepult_app::band::{self, GruppeArt, Stufe};
use lesepult_app::felder_werkzeug::{FOTO_UNGEPRUEFT, FeldNachricht};
use lesepult_app::inspektor::InspektorReiter;
use lesepult_app::layout_vorschau::VorschauNachricht;
use lesepult_app::pruefen::{self, OffeneSeite};
use lesepult_app::spiegelseite::SpiegelNachricht;
use lesepult_app::suche::SUCHFELD;
use lesepult_app::{fussleiste, hilfe};
use lesepult_kern::nachschlagen::{Ebene, Nachschlag, speichern};
use lesepult_kern::seite::SeitenStand;
use lesepult_kern::zeilenmodell::FormatArt;
use serde_json::{Value, json};

const SAM_9001: &str = "VI/SAM_9001.json";

/// Alle Knöpfe des Bands (Projekt mit allen Zusätzen) in der Reihenfolge des Entwurfs.
const KNOEPFE: &[(&str, &[&str])] = &[
    ("Lesung", &["ich unsicher", "falsch gelesen", "Quelltext"]),
    (
        "Schrift",
        &[
            "unterstrichen",
            "doppelt",
            "gestrichen",
            "Bleistift",
            "rote Tinte",
            "Format entfernen",
        ],
    ),
    (
        "Lage im Text",
        &["darüber", "darunter", "Spalte", "umrahmt", "eingekreist"],
    ),
    (
        "Zusätze",
        &[
            "Kurzschrift",
            "aus Kurzschrift",
            "Nächste Maschinen-Stelle",
            "Eintrag hinzufügen",
        ],
    ),
    (
        "Felder und Zeilen",
        &[
            "Rahmen ziehen",
            "Zuschnitt …",
            "Aus dem Foto erkennen …",
            "Zeile nachzeichnen",
            "Löschen",
            "Foto drehen",
        ],
    ),
];

fn alle_worte() -> impl Iterator<Item = &'static str> {
    KNOEPFE.iter().flat_map(|(_, k)| k.iter().copied())
}

fn offen(app: &App) -> &OffeneSeite {
    app.projekt().unwrap().offen.as_ref().expect("Seite offen")
}

fn offen_mut(app: &mut App) -> &mut OffeneSeite {
    app.projekt_mut().unwrap().offen.as_mut().unwrap()
}

fn feld(m: FeldNachricht) -> Message {
    Message::Feld(m)
}

fn ui_bei(app: &App, breite: f32) -> Simulator<'_, Message> {
    Simulator::with_size(Settings::default(), (breite, 900.0), app.view())
}

fn rechteck(u: &mut Simulator<'_, Message>, id: Id) -> Rectangle {
    let name = format!("{id:?}");
    u.find(id)
        .unwrap_or_else(|e| panic!("{name} fehlt: {e:?}"))
        .bounds()
}

/// Klick auf `id` bei der Fensterbreite `breite`: die Nachrichten.
fn klick_bei(app: &App, breite: f32, id: Id) -> Vec<Message> {
    let name = format!("{id:?}");
    let mut u = ui_bei(app, breite);
    u.click(id)
        .unwrap_or_else(|e| panic!("{name} nicht anklickbar: {e:?}"));
    u.into_messages()
        .filter(|m| {
            !matches!(
                m,
                Message::FotoFeld(_) | Message::Spiegel(SpiegelNachricht::Feld(_))
            )
        })
        .collect()
}

/// Klick wie ein Nutzer: die Nachrichten gehen an die App.
fn klick(app: &mut App, id: Id) {
    for m in klick_bei(app, 1440.0, id) {
        senden(app, m);
    }
}

fn knopf(app: &mut App, wort: &'static str) {
    klick(app, band::knopf_id(wort));
}

/// Eintrag der Auswahl „Ansicht“ anklicken.
fn ansicht(app: &mut App, eintrag: &'static str) {
    klick(app, fussleiste::ANSICHT);
    assert_eq!(app.menue, Some(Menue::AnsichtFuss));
    let n: Vec<_> = {
        let mut u = ui(app);
        u.click(eintrag)
            .unwrap_or_else(|e| panic!("„{eintrag}“ fehlt: {e:?}"));
        u.into_messages().collect()
    };
    for m in n {
        senden(app, m);
    }
}

/// Dickert-Kopie mit Foto, SAM_9001 in Prüfen offen, Zeile 6 (Index 5) gewählt.
fn app_offen() -> (tempfile::TempDir, tempfile::TempDir, App) {
    let (d, a, mut app, _, arbeit) = app_mit_dickert();
    testfoto(
        &arbeit.join("_bilder/VI/SAM_9001.jpg"),
        900,
        1200,
        [240, 235, 220],
    );
    senden(&mut app, Message::SeiteOeffnen(SAM_9001.into()));
    assert_eq!(offen(&app).rel, SAM_9001, "{:?}", app.meldung);
    assert!(offen(&app).bild.is_some(), "{:?}", app.meldung);
    (d, a, app)
}

/// Freies Projekt mit `n` Seiten `S01.json` …, die erste offen.
fn app_frei(n: usize, zeilen: Value) -> (tempfile::TempDir, App) {
    let (dir, mut app) = leere_app();
    let ordner = dir.path().join("Leumundsbuch");
    std::fs::create_dir_all(&ordner).unwrap();
    std::fs::write(
        ordner.join("projekt.json"),
        r#"{"muster": "frei", "zusaetze": []}"#,
    )
    .unwrap();
    for i in 1..=n {
        std::fs::write(
            ordner.join(format!("S{i:02}.json")),
            json!({"bild": format!("S{i:02}.JPG"), "zeilen": zeilen}).to_string(),
        )
        .unwrap();
    }
    senden(&mut app, Message::OeffnenGewaehlt(Some(ordner)));
    senden(&mut app, Message::SeiteOeffnen("S01.json".into()));
    assert_eq!(offen(&app).rel, "S01.json", "{:?}", app.meldung);
    (dir, app)
}

fn drei_zeilen() -> Value {
    json!([
        {"n": 1, "y": 0.1, "x0": 0.1, "x1": 0.9, "text": "Anna Mülle"},
        {"n": 2, "y": 0.2, "x0": 0.1, "x1": 0.9, "text": "Georg Mülle"},
        {"n": 3, "y": 0.3, "x0": 0.1, "x1": 0.9, "text": "Maria Probe"}
    ])
}

// ---------- Band ----------

/// Das Band ist in Prüfen und Abschreiben immer da, an derselben Stelle: ohne Seite, mit
/// Seite, beim Tippen, im Feld der Liste, im Quelltext und mit aktivem Werkzeug.
#[test]
fn band_immer_sichtbar() {
    let (_d, _a, mut app) = app_offen();
    let pruefe = |app: &App, wann: &str| {
        let mut u = ui(app);
        let b = rechteck(&mut u, band::BAND);
        assert_eq!((b.x, b.width), (0.0, 1440.0), "{wann}");
        assert_eq!(b.height, band::HOEHE, "{wann}");
        for (gruppe, knoepfe) in KNOEPFE {
            assert!(u.find(*gruppe).is_ok(), "{wann}: Gruppe {gruppe}");
            for k in *knoepfe {
                let r = rechteck(&mut u, band::knopf_id(k));
                assert!(
                    r.y >= b.y && r.y + r.height <= b.y + b.height,
                    "{wann}: {k}"
                );
            }
        }
        b.y
    };
    let y = pruefe(&app, "Prüfen");
    senden(&mut app, Message::ZeileWaehlen(Some(11)));
    senden(&mut app, feld(FeldNachricht::RahmenModus));
    assert_eq!(pruefe(&app, "Werkzeug"), y);
    senden(&mut app, feld(FeldNachricht::ZuschnittBeginnen));
    assert_eq!(pruefe(&app, "Zuschnitt"), y);
    senden(&mut app, Message::MenueSchliessen);
    senden(&mut app, Message::Bearbeiten(11));
    assert!(offen(&app).editor.is_some());
    assert_eq!(pruefe(&app, "Zeile im Feld"), y);
    senden(&mut app, Message::QuelltextUmschalten);
    assert_eq!(pruefe(&app, "Quelltext"), y);
    senden(&mut app, Message::EditorAbbrechen);
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Abschreiben));
    assert_eq!(pruefe(&app, "Abschreiben"), y);
    senden(
        &mut app,
        Message::Spiegel(SpiegelNachricht::Tippen("x".into())),
    );
    assert!(offen(&app).spiegel.zeile.is_some(), "{:?}", app.meldung);
    assert_eq!(pruefe(&app, "beim Tippen"), y);

    // Ohne offene Seite: da, aber aus (mit Grund).
    let (_d2, _a2, mut leer, _, _) = app_mit_dickert();
    senden(&mut leer, Message::WorkspaceWaehlen(Workspace::Pruefen));
    pruefe(&leer, "ohne Seite");
    for g in band::gruppen(leer.projekt().unwrap()) {
        for k in g.knoepfe {
            assert!(k.grund.is_some(), "{}", k.wort);
        }
    }
}

/// Reihenfolge und Gruppen wie im Entwurf.
#[test]
fn gruppen_wie_im_entwurf() {
    let (_d, _a, app) = app_offen();
    let ist: Vec<(&str, Vec<&str>)> = band::gruppen(app.projekt().unwrap())
        .into_iter()
        .map(|g| (g.art.name(), g.knoepfe.iter().map(|k| k.wort).collect()))
        .collect();
    let soll: Vec<(&str, Vec<&str>)> = KNOEPFE.iter().map(|(g, k)| (*g, k.to_vec())).collect();
    assert_eq!(ist, soll);
    // Ein Projekt ohne Zusätze hat die Gruppe nicht.
    let (_d, frei) = app_frei(1, drei_zeilen());
    assert!(
        band::gruppen(frei.projekt().unwrap())
            .iter()
            .all(|g| g.art != GruppeArt::Zusaetze)
    );
    // Kein „Exportieren“ im Band.
    assert!(ui(&app).find("Exportieren").is_err());
    assert!(ui(&app).find("Exportieren …").is_err());
}

#[test]
fn modus_als_auswahl() {
    let (_d, _a, mut app) = app_offen();
    assert!(ui(&app).find("Prüfen").is_ok());
    assert!(ui(&app).find("Abschreiben").is_err(), "nur in der Auswahl");
    klick(&mut app, band::MODUS);
    assert_eq!(app.menue, Some(Menue::Workspace));
    let mut u = ui(&app);
    for t in ["Seiten", "Abschreiben"] {
        assert!(u.find(t).is_ok(), "{t}");
    }
    u.click("Abschreiben").unwrap();
    let n: Vec<_> = u.into_messages().collect();
    for m in n {
        senden(&mut app, m);
    }
    assert_eq!(app.projekt().unwrap().workspace, Workspace::Abschreiben);
    assert_eq!(app.menue, None);
    // zweiter Klick schließt die Auswahl wieder
    klick(&mut app, band::MODUS);
    klick(&mut app, band::MODUS);
    assert_eq!(app.menue, None);
    // auch in „Seiten“ steht sie da
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Seiten));
    let mut u = ui(&app);
    rechteck(&mut u, band::MODUS);
}

/// „Seiten“ und der Modus stehen in jedem Bereich gleich: nebeneinander und gleich hoch. Die
/// Auswahl klappt direkt unter ihrem Knopf auf.
#[test]
fn seiten_und_modus_nebeneinander() {
    let (_d, _a, mut app) = app_offen();
    let mut breiten = Vec::new();
    for ws in [Workspace::Pruefen, Workspace::Abschreiben] {
        senden(&mut app, Message::WorkspaceWaehlen(ws));
        let (s, m) = {
            let mut u = ui(&app);
            (
                rechteck(&mut u, lesepult_app::seitenleiste::KNOPF),
                rechteck(&mut u, band::MODUS),
            )
        };
        assert_eq!((s.y, s.height), (m.y, m.height), "{ws:?}");
        assert!(
            s.x + s.width <= m.x && m.x - (s.x + s.width) < 12.0,
            "{ws:?}"
        );
        klick(&mut app, band::MODUS);
        let wahl = rechteck(&mut ui(&app), lesepult_app::shell::MENUE);
        assert!((wahl.x - m.x).abs() < 2.0, "{ws:?}: {wahl:?} {m:?}");
        assert!(
            (0.0..8.0).contains(&(wahl.y - m.y - m.height)),
            "{ws:?}: {wahl:?} {m:?}"
        );
        klick(&mut app, band::MODUS);
        breiten.push((s.x, s.width, m.x, m.width));
    }
    assert_eq!(breiten[0], breiten[1], "nichts springt");
}

#[test]
fn kein_felder_und_lage_knopf() {
    let (_d, _a, mut app) = app_offen();
    for ws in [Workspace::Pruefen, Workspace::Abschreiben] {
        senden(&mut app, Message::WorkspaceWaehlen(ws));
        let mut u = ui(&app);
        for t in ["Felder", "Lage", "Gekoppelt", "Nachschlagen …"] {
            assert!(u.find(t).is_err(), "{ws:?}: {t}");
        }
    }
}

/// Ein Werkzeug der Gruppe „Felder und Zeilen“ blendet die Felder selbst ein; Esc, ein
/// zweiter Klick oder ein anderes Werkzeug (Schrift …) blenden sie wieder aus.
#[test]
fn werkzeug_blendet_felder_ein_und_esc_aus() {
    let (_d, _a, mut app) = app_offen();
    senden(&mut app, Message::ZeileWaehlen(Some(11)));
    let felder = |app: &App| app.projekt().unwrap().felder;
    assert!(!felder(&app));
    for wort in [
        "Rahmen ziehen",
        "Zuschnitt …",
        "Zeile nachzeichnen",
        "Löschen",
        "Foto drehen",
    ] {
        knopf(&mut app, wort);
        assert!(felder(&app), "{wort} blendet ein: {:?}", app.meldung);
        assert!(gedrueckt(&app, wort), "{wort}: Zustand sichtbar");
        senden(&mut app, Message::MenueSchliessen);
        assert!(!felder(&app), "Esc nach {wort}");
        assert!(!gedrueckt(&app, wort), "{wort}");
        // zweiter Klick geht zurück
        knopf(&mut app, wort);
        assert!(felder(&app), "{wort}");
        knopf(&mut app, wort);
        assert!(!felder(&app), "zweiter Klick auf {wort}");
    }
    // Ein Werkzeug löst das andere ab.
    knopf(&mut app, "Rahmen ziehen");
    knopf(&mut app, "Zuschnitt …");
    assert!(felder(&app) && !gedrueckt(&app, "Rahmen ziehen"));
    knopf(&mut app, "Löschen");
    assert!(offen(&app).zuschnitt_entwurf.is_none());
    assert!(gedrueckt(&app, "Löschen"));
    // Schrift ist ein anderes Werkzeug.
    senden(&mut app, Message::Formatieren(FormatArt::Unterstrichen));
    assert!(!felder(&app));
    // Taste r: Rahmen ziehen, auch ohne dass die Felder schon zu sehen sind.
    senden(&mut app, feld(FeldNachricht::RahmenModus));
    assert!(felder(&app) && offen(&app).rahmen_modus);
}

fn gedrueckt(app: &App, wort: &str) -> bool {
    band_knopf(app, wort).gedrueckt
}

fn band_knopf(app: &App, wort: &str) -> band::BandKnopf {
    band::gruppen(app.projekt().unwrap())
        .into_iter()
        .flat_map(|g| g.knoepfe)
        .find(|k| k.wort == wort)
        .unwrap_or_else(|| panic!("{wort}"))
}

/// „Löschen“: ein gewähltes Feld geht sofort; sonst wählt der Klick ins Foto, was wegfällt.
/// Die Zeile der Schreibmarke verliert ihre Lage nie durch den Knopf allein.
#[test]
fn loeschen_im_foto() {
    let (_d, _a, mut app) = app_offen();
    senden(&mut app, Message::ZeileWaehlen(Some(11)));
    let vorher = offen(&app).seite.clone();
    knopf(&mut app, "Löschen");
    assert_eq!(offen(&app).seite, vorher, "der Knopf allein löscht nichts");
    let y = vorher.zeile(5).unwrap()["y"].as_f64().unwrap();
    senden(&mut app, feld(FeldNachricht::LoeschenBei([0.3, y])));
    let s = &offen(&app).seite;
    assert!(s.zeile(5).unwrap().get("y").is_none(), "ohne Lage");
    assert_eq!(
        s.zeile(5).unwrap()["text"],
        vorher.zeile(5).unwrap()["text"]
    );
    assert!(s.zeile(11).unwrap().get("y").is_some());
    assert!(offen(&app).loeschen_modus, "bleibt an für die nächste");
    // I3: auch wenn die Zeilen anzufassen sind (Taste l), nimmt der Knopf allein keine Lage –
    // in Abschreiben ist immer die Zeile der Schreibmarke gewählt.
    senden(&mut app, Message::MenueSchliessen);
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Abschreiben));
    senden(&mut app, Message::LageUmschalten);
    assert!(app.projekt().unwrap().lage && offen(&app).auswahl.is_some());
    let vorher = offen(&app).seite.clone();
    knopf(&mut app, "Löschen");
    assert_eq!(offen(&app).seite, vorher);
    assert!(offen(&app).loeschen_modus, "wartet auf den Klick");
    senden(&mut app, Message::MenueSchliessen);
    senden(&mut app, Message::LageUmschalten);
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Pruefen));
    // ein gewähltes Feld: sofort
    senden(&mut app, Message::MenueSchliessen);
    senden(&mut app, feld(FeldNachricht::Umschalten));
    senden(&mut app, feld(FeldNachricht::Neu([0.1, 0.9, 0.5, 0.97])));
    let n = lesepult_kern::felder::felder(&offen(&app).seite).len();
    assert!(offen(&app).feld_auswahl.is_some());
    knopf(&mut app, "Löschen");
    assert_eq!(
        lesepult_kern::felder::felder(&offen(&app).seite).len(),
        n - 1
    );
    assert!(!offen(&app).loeschen_modus);
}

#[test]
fn ansicht_haekchen_haelt_felder() {
    let (_d, _a, mut app) = app_offen();
    ansicht(&mut app, "Felder und Zeilen im Foto zeigen");
    assert!(app.projekt().unwrap().felder_zeigen && app.projekt().unwrap().felder);
    knopf(&mut app, "Rahmen ziehen");
    senden(&mut app, Message::MenueSchliessen);
    assert!(!offen(&app).rahmen_modus);
    assert!(app.projekt().unwrap().felder, "angehakt: bleibt");
    // wieder aus
    ansicht(&mut app, "Felder und Zeilen im Foto zeigen");
    assert!(!app.projekt().unwrap().felder && !app.projekt().unwrap().felder_zeigen);
    // Tasten f und l schalten dieselbe Anzeige (f: Felder anfassen, l: Zeilen anfassen).
    for (an, taste) in [
        (true, feld(FeldNachricht::Umschalten)),
        (false, feld(FeldNachricht::Umschalten)),
        (true, Message::LageUmschalten),
        (false, Message::LageUmschalten),
    ] {
        senden(&mut app, taste);
        assert_eq!(app.projekt().unwrap().felder_zeigen, an);
        let t = app.projekt().unwrap();
        assert_eq!(t.felder || t.lage, an);
    }
    // Nach einem Werkzeug fasst man wieder die Zeilen an, wenn das vorher galt.
    senden(&mut app, Message::LageUmschalten);
    knopf(&mut app, "Rahmen ziehen");
    assert!(app.projekt().unwrap().felder);
    senden(&mut app, Message::MenueSchliessen);
    assert!(app.projekt().unwrap().lage && !app.projekt().unwrap().felder);
}

/// R102: Auf einem ungeprüften Foto sind die Werkzeuge aus, der Grund steht im Tooltip.
#[test]
fn ungeprueftes_foto_grund_am_knopf() {
    let (_d, _a, mut app) = app_offen();
    offen_mut(&mut app).foto_ungeprueft = Some("nicht erreichbar".into());
    for wort in [
        "Rahmen ziehen",
        "Zuschnitt …",
        "Aus dem Foto erkennen …",
        "Zeile nachzeichnen",
        "Foto drehen",
    ] {
        let k = band_knopf(&app, wort);
        assert_eq!(k.grund.as_deref(), Some(FOTO_UNGEPRUEFT.t()), "{wort}");
        assert!(k.tipp().contains(FOTO_UNGEPRUEFT.t()), "{wort}");
        assert!(
            klick_bei(&app, 1440.0, band::knopf_id(wort)).is_empty(),
            "{wort} ist aus"
        );
    }
}

/// Ein Knopf im Band nimmt der Spiegelseite weder Fokus noch Auswahl: „unterstrichen“
/// formatiert die Auswahl dort, auch ein Klick auf einen ausgeschalteten Knopf stört nicht.
#[test]
fn band_nimmt_die_schreibmarke_nicht() {
    let (_d, mut app) = app_frei(1, drei_zeilen());
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Abschreiben));
    senden(
        &mut app,
        Message::Spiegel(SpiegelNachricht::Tippen(" x".into())),
    );
    offen_mut(&mut app).foto_ungeprueft = Some("x".into());
    let marke = offen(&app).schreibmarke.clone();
    assert!(offen(&app).spiegel.fokus);
    for id in [
        band::knopf_id("Rahmen ziehen"),
        fussleiste::BLAETTERN,
        band::knopf_id("unterstrichen"),
    ] {
        let n = klick_bei(&app, 1440.0, id);
        assert!(
            !n.iter()
                .any(|m| matches!(m, Message::Spiegel(SpiegelNachricht::FokusWeg))),
            "{n:?}"
        );
    }
    assert_eq!(offen(&app).schreibmarke, marke);
    knopf(&mut app, "unterstrichen");
    assert!(offen(&app).spiegel.fokus);
    knopf(&mut app, "ich unsicher");
    assert!(offen(&app).spiegel.fokus);
    let text = offen(&app).seite.zeile(0).unwrap()["text"].clone();
    assert_eq!(text, "Anna Mülle _[?x]_");
}

// ---------- Fußleiste ----------

#[test]
fn ansicht_liste_und_zurueck() {
    let (_d, _a, mut app) = app_offen();
    assert!(ui(&app).find("Ansicht: Spiegelseite · gekoppelt").is_ok());
    ansicht(&mut app, "Liste");
    assert!(!app.projekt().unwrap().spiegel);
    assert!(ui(&app).find("Ansicht: Liste · gekoppelt").is_ok());
    // zweiter Klick auf „Liste“ geht zurück
    ansicht(&mut app, "Liste");
    assert!(app.projekt().unwrap().spiegel);
    ansicht(&mut app, "Liste");
    ansicht(&mut app, "Spiegelseite");
    assert!(app.projekt().unwrap().spiegel);
    // „Spiegelseite“, wenn sie schon da ist: bleibt
    ansicht(&mut app, "Spiegelseite");
    assert!(app.projekt().unwrap().spiegel);
    // Häkchen
    ansicht(&mut app, "Foto und Text gekoppelt");
    assert!(!app.projekt().unwrap().gekoppelt);
    assert!(ui(&app).find("Ansicht: Spiegelseite").is_ok());
    ansicht(&mut app, "Foto und Text gekoppelt");
    assert!(app.projekt().unwrap().gekoppelt);
    ansicht(&mut app, "Foto durchscheinen");
    assert!(app.projekt().unwrap().durchscheinen);
    ansicht(&mut app, "Foto durchscheinen");
    assert!(!app.projekt().unwrap().durchscheinen);
}

/// Mitte von `r` in der Waagerechten.
fn mitte(r: Rectangle) -> f32 {
    r.x + r.width / 2.0
}

#[test]
fn blaettern_in_fussleiste_unter_der_fuge() {
    let (_d, _a, mut app) = app_offen();
    for breite in [1440.0, 1280.0, 1024.0] {
        for anteil in [0.3, 0.48, 0.6] {
            app.projekt_mut().unwrap().foto_anteil = anteil;
            for ws in [Workspace::Pruefen, Workspace::Abschreiben] {
                senden(&mut app, Message::WorkspaceWaehlen(ws));
                let mut u = ui_bei(&app, breite);
                let fuge = rechteck(&mut u, pruefen::TEILER);
                let b = rechteck(&mut u, fussleiste::BLAETTERN);
                let fuss = rechteck(&mut u, fussleiste::FUSS);
                assert!(
                    (mitte(b) - mitte(fuge)).abs() <= 1.5,
                    "{breite} {anteil} {ws:?}: {b:?} {fuge:?}"
                );
                assert_eq!(fuss.y + fuss.height, 900.0, "ganz unten");
                assert!(fuge.y + fuge.height <= fuss.y);
                assert!(b.y >= fuss.y);
                // nichts überlappt
                let zoom = rechteck(&mut u, fussleiste::ZOOM);
                let rechts = rechteck(&mut u, fussleiste::RECHTS);
                assert!(
                    zoom.x >= 0.0 && zoom.x + zoom.width <= b.x,
                    "{breite} {anteil}"
                );
                assert!(
                    rechts.x >= b.x + b.width && rechts.x + rechts.width <= fuss.x + fuss.width,
                    "{breite} {anteil} {ws:?}: {rechts:?} {b:?} {fuss:?}"
                );
            }
        }
    }
    // Blättern über die Knöpfe
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Pruefen));
    assert!(ui(&app).find("Seite 1 / 3").is_ok());
    klick(&mut app, fussleiste::WEITER);
    assert_ne!(offen(&app).rel, SAM_9001);
    klick(&mut app, fussleiste::ZURUECK);
    assert_eq!(offen(&app).rel, SAM_9001);
}

#[test]
fn fussleiste_verschiebt_sich_nicht() {
    let (_d, mut app) = app_frei(12, drei_zeilen());
    senden(&mut app, Message::SeiteOeffnen("S09.json".into()));
    let orte = |app: &App| -> Vec<Rectangle> {
        let mut u = ui(app);
        [
            fussleiste::ZOOM,
            fussleiste::ZURUECK,
            fussleiste::WEITER,
            fussleiste::BLAETTERN,
            fussleiste::ANSICHT,
            fussleiste::STAND,
        ]
        .into_iter()
        .map(|id| rechteck(&mut u, id))
        .collect()
    };
    assert!(ui(&app).find("Seite 9 / 12").is_ok());
    let vorher = orte(&app);
    senden(&mut app, Message::Blaettern(1));
    assert!(ui(&app).find("Seite 10 / 12").is_ok());
    assert_eq!(orte(&app), vorher, "Seite 9 → 10");
    for st in [
        SeitenStand::Bearbeitung,
        SeitenStand::Geprueft,
        SeitenStand::Offen,
    ] {
        senden(&mut app, Message::StandSetzen(st));
        assert_eq!(orte(&app), vorher, "{st:?}");
    }
}

// ---------- Suchen und nachschlagen ----------

fn eintrag(id: &str, stichwort: &str, bedeutung: &str) -> Nachschlag {
    Nachschlag {
        id: id.into(),
        stichwort: stichwort.into(),
        bedeutung: bedeutung.into(),
        belege: vec![json!({"seite": "S01.json", "zeile": 1})],
        geaendert: "2026-12-01".into(),
        ..Nachschlag::default()
    }
}

fn suchen(app: &mut App, q: &str) {
    senden(app, Message::Suche(q.into()));
    senden(app, Message::SucheAbschicken);
}

#[test]
fn suche_zeigt_nachschlagewerk_und_seiten() {
    let (_d, mut app) = app_frei(4, drei_zeilen());
    let daten = app.projekt().unwrap().projekt.daten.clone();
    speichern(
        &daten.join("_nachschlagen"),
        &eintrag("n-0000000a", "Mülle", "Familienname, Zellingen"),
        None,
        "20261218-101500",
    )
    .unwrap();
    senden(&mut app, Message::NachschlagenNeuLaden(Ebene::Projekt));

    assert!(ui(&app).find(SUCHFELD).is_ok());
    assert!(ui(&app).find("Suchen und nachschlagen").is_ok());
    suchen(&mut app, "mülle");
    {
        let mut u = ui(&app);
        for t in [
            "„mülle“",
            "Im Nachschlagewerk · 1",
            "Mülle – Familienname, Zellingen",
            "Projekt · 1 Beleg",
            "In den Seiten · 8",
            "alle 8 Treffer zeigen …",
        ] {
            assert!(u.find(t).is_ok(), "{t}");
        }
        assert!(
            u.find("ersetzen durch").is_err(),
            "noch nicht die Trefferliste"
        );
        // rechts oben unter dem Suchfeld, ganz im Fenster
        let k = rechteck(&mut u, lesepult_app::suche::ERGEBNISSE);
        let f = rechteck(&mut u, SUCHFELD);
        assert!(k.y >= f.y + f.height && k.x + k.width <= 1440.0);
    }
    // Eintrag: öffnet ihn im Inspektor-Reiter „Nachschlagen“.
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Abschreiben));
    suchen(&mut app, "mülle");
    klick(&mut app, Id::new("suche-eintrag-0"));
    let t = app.projekt().unwrap();
    assert_eq!(offen(&app).inspektor, InspektorReiter::Nachschlagen);
    assert!(lesepult_app::inspektor::sichtbar(t));
    assert_eq!(
        t.nachschlagen.karte.as_ref().unwrap().entwurf.stichwort,
        "Mülle"
    );
    assert!(t.suche.liste.is_none(), "die Ergebnisse gehen zu");
    // Treffer: springt zur Zeile.
    suchen(&mut app, "mülle");
    klick(&mut app, Id::new("suche-treffer-1"));
    assert_eq!(
        (offen(&app).rel.as_str(), offen(&app).auswahl),
        ("S01.json", Some(1))
    );
    // „alle … zeigen“: die Trefferliste mit Ersetzen.
    suchen(&mut app, "mülle");
    klick(&mut app, Id::new("suche-alle"));
    let mut u = ui(&app);
    assert!(u.find("ersetzen durch").is_ok());
    assert!(u.find("Im Nachschlagewerk · 1").is_err());
    drop(u);
    // Esc schließt.
    senden(&mut app, Message::MenueSchliessen);
    suchen(&mut app, "mülle");
    senden(&mut app, Message::MenueSchliessen);
    assert!(app.projekt().unwrap().suche.liste.is_none());
    // `/` setzt den Fokus.
    let n = gemeinsam::nachrichten(app.update(Message::SucheFokus));
    assert!(n.is_empty());
}

/// Esc im Suchfeld schließt die Ergebnisse, obwohl das Feld die Taste selbst nimmt.
#[test]
fn esc_im_suchfeld_schliesst_die_ergebnisse() {
    let (_d, mut app) = app_frei(2, drei_zeilen());
    suchen(&mut app, "mülle");
    let n: Vec<_> = {
        let mut u = ui(&app);
        u.click(SUCHFELD).unwrap();
        u.tap_key(iced::keyboard::Key::Named(
            iced::keyboard::key::Named::Escape,
        ));
        u.into_messages().collect()
    };
    for m in n {
        senden(&mut app, m);
    }
    assert!(app.projekt().unwrap().suche.liste.is_none());
}

/// R82/R85/R94: Die Lesung der Maschine an einer Kurzschrift-Stelle wird weder gefunden noch
/// gezeigt.
#[test]
fn suche_kurzschrift_verdeckt() {
    let kurz = |stelle: &str| {
        json!([{"stelle": stelle, "x": 0.3, "lesarten": ["Treudlein"], "zeichen": null,
                "grund": "Kurzschrift", "kurzschrift": true}])
    };
    let (_d, mut app) = app_frei(
        1,
        json!([
            {"n": 1, "y": 0.1, "text": "Kind [?Treudlein] Häcker", "unsicher": kurz("[?Treudlein]")},
            {"n": 2, "y": 0.2, "text": "Hans Treudlein [?Treudlein] Bauer", "unsicher": kurz("[?Treudlein]")}
        ]),
    );
    suchen(&mut app, "Treudlein");
    {
        let mut u = ui(&app);
        assert!(u.find("In den Seiten · 1").is_ok(), "nur außerhalb");
    }
    suchen(&mut app, "Kind");
    let r = &app.projekt().unwrap().suche.liste.as_ref().unwrap().reihen;
    assert_eq!(r.len(), 1);
    let zeile = lesepult_app::suche::ergebnis_text(&r[0], "Kind");
    assert_eq!(zeile, "S01, Zeile 1: Kind ∿ Häcker");
}

// ---------- Umschalten Abschreiben / Prüfen ----------

/// Beim Wechsel zwischen Abschreiben und Prüfen geht nichts auf (Fundstellen, Lesarten,
/// Menü, Zeile im Feld), und die Schreibmarke bleibt samt Getipptem, wo sie war.
#[test]
fn wechsel_abschreiben_pruefen_ohne_popup() {
    let (_d, mut app) = app_frei(2, drei_zeilen());
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Abschreiben));
    senden(
        &mut app,
        Message::Spiegel(SpiegelNachricht::Tippen("r".into())),
    );
    let marke = offen(&app).schreibmarke.clone();
    assert!(marke.is_some());
    app.meldung = None; // das Testprojekt hat kein Foto
    let ruhig = |app: &App, wann: &str| {
        assert!(app.fundstellen.is_none(), "{wann}: Fundstellen");
        assert!(app.menue.is_none() && app.dialog.is_none(), "{wann}");
        assert!(app.meldung.is_none(), "{wann}: {:?}", app.meldung);
        assert!(offen(app).editor.is_none(), "{wann}: Feld");
        assert!(
            ui(app).find("Zeile 1 bearbeiten").is_err(),
            "{wann}: Zeile bearbeiten"
        );
    };
    for ws in [
        Workspace::Pruefen,
        Workspace::Abschreiben,
        Workspace::Pruefen,
    ] {
        senden(&mut app, Message::WorkspaceWaehlen(ws));
        ruhig(&app, &format!("{ws:?}"));
        assert_eq!(offen(&app).schreibmarke, marke, "{ws:?}");
        assert!(offen(&app).spiegel.fokus, "{ws:?}");
    }
    // Weiter tippen, wo man war.
    senden(
        &mut app,
        Message::Spiegel(SpiegelNachricht::Tippen("!".into())),
    );
    senden(&mut app, Message::JetztSpeichern);
    assert_eq!(offen(&app).seite.zeile(0).unwrap()["text"], "Anna Müller!");

    // In Prüfen mit Liste: das Getippte ist übernommen, das Feld der Liste geht nicht mit.
    app.fundstellen = None;
    app.meldung = None;
    app.projekt_mut().unwrap().spiegel = false;
    senden(&mut app, Message::ZeileWaehlen(Some(2)));
    senden(&mut app, Message::Bearbeiten(2));
    assert!(offen(&app).editor.is_some());
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Abschreiben));
    ruhig(&app, "aus dem Feld der Liste");
    let m = offen(&app).schreibmarke.as_ref().unwrap().auswahl.marke;
    assert_eq!(m.zeile, 2, "die gewählte Zeile, nicht die erste");
}

// ---------- Symbole und Tooltips ----------

#[test]
fn jeder_knopf_hat_symbol_und_tooltip() {
    let (_d, _a, mut app) = app_offen();
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Abschreiben));
    let mut gesehen = BTreeSet::new();
    for g in band::gruppen(app.projekt().unwrap()) {
        for k in g.knoepfe {
            assert!(k.symbol.contains('<'), "{}: Symbol", k.wort);
            assert!(gesehen.insert(k.symbol), "{}: eigenes Symbol", k.wort);
            assert!(!k.erklaerung.is_empty(), "{}: Erklärung", k.wort);
            assert!(
                k.tipp()
                    .contains(k.grund.as_deref().unwrap_or(&k.erklaerung))
            );
            for grund in [stil::GRUND_HELL, stil::HELLBLAU, stil::SCHWEBE] {
                let f = k
                    .farbe
                    .unwrap_or(symbole::farbe(true, grund == stil::HELLBLAU));
                assert!(
                    symbole::kontrast(f, grund) >= 4.5,
                    "{}: Kontrast {}",
                    k.wort,
                    symbole::kontrast(f, grund)
                );
            }
        }
    }
    assert!(gesehen.len() >= 20);
    // Die Tasten kommen aus `hilfe::KUERZEL`.
    for (wort, bedeutung) in [
        ("ich unsicher", hilfe::ICH_UNSICHER.t()),
        ("falsch gelesen", hilfe::FALSCH.t()),
        ("unterstrichen", hilfe::UNTERSTRICHEN.t()),
        ("darüber", hilfe::DARUEBER.t()),
        ("Spalte", hilfe::SPALTE.t()),
        ("Rahmen ziehen", hilfe::RAHMEN.t()),
        ("Löschen", hilfe::ZEILE_LOESCHEN.t()),
    ] {
        let mut k = band_knopf(&app, wort);
        k.grund = None;
        let taste = hilfe::taste(bedeutung);
        assert!(!taste.is_empty(), "{wort}");
        assert!(
            k.tipp().contains(&format!("Taste: {taste}")),
            "{wort}: {}",
            k.tipp()
        );
    }
    // Der Tooltip steht nicht dauerhaft da, sondern beim Darüberfahren.
    let k = band_knopf(&app, "unterstrichen");
    let mut u = ui(&app);
    assert!(u.find(k.tipp().as_str()).is_err());
    let r = rechteck(&mut u, band::knopf_id("unterstrichen"));
    let ohne = gemeinsam::bild_hash(&mut u);
    gemeinsam::schweben(&mut u, Point::new(mitte(r), r.y + r.height / 2.0));
    assert_ne!(gemeinsam::bild_hash(&mut u), ohne);
}

// ---------- Schmale Fenster ----------

/// Bei 1440, 1280 und 1024 px ist jeder Knopf ganz im Fenster, keiner überlappt einen
/// anderen, und jeder lässt sich anklicken (oder nennt seinen Grund).
#[test]
fn schmales_fenster_alle_knoepfe_erreichbar() {
    let (_d, _a, mut app) = app_offen();
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Abschreiben));
    for breite in [1440.0_f32, 1280.0, 1024.0] {
        senden(&mut app, Message::FensterGroesse(Size::new(breite, 900.0)));
        let mut orte = Vec::new();
        {
            let mut u = ui_bei(&app, breite);
            for id in [
                band::MODUS,
                SUCHFELD,
                fussleiste::ZOOM,
                fussleiste::BLAETTERN,
                fussleiste::ANSICHT,
                fussleiste::STAND,
            ]
            .into_iter()
            .chain(alle_worte().map(band::knopf_id))
            {
                let r = rechteck(&mut u, id.clone());
                assert!(
                    r.x >= 0.0 && r.x + r.width <= breite && r.width > 0.0,
                    "{breite}: {id:?} {r:?}"
                );
                orte.push((id, r));
            }
        }
        for (i, (a, r)) in orte.iter().enumerate() {
            for (b, s) in &orte[i + 1..] {
                let schnitt = r.intersection(s).map_or(0.0, |x| x.width * x.height);
                assert!(schnitt < 1.0, "{breite}: {a:?} und {b:?} überlappen");
            }
        }
        for wort in alle_worte() {
            let k = band_knopf(&app, wort);
            assert_eq!(k.grund, None, "{wort}");
            assert!(
                !klick_bei(&app, breite, band::knopf_id(wort)).is_empty(),
                "{breite}: {wort}"
            );
        }
    }
    // Bei 1520 px steht jedes Wort da, auch mit allen Zusätzen.
    let mut u = ui_bei(&app, 1520.0);
    for wort in alle_worte() {
        assert!(u.find(wort).is_ok(), "{wort} mit Wort");
    }
    drop(u);
    // Noch schmaler: eine Auswahl je Gruppe, in ihr jeder Knopf mit Wort.
    let stufen = band::stufen_bei(app.projekt().unwrap(), 530.0);
    assert!(stufen.iter().any(|(_, s)| *s == Stufe::Auswahl));
    for (art, s) in stufen {
        if s != Stufe::Auswahl {
            continue;
        }
        app.menue = None;
        let n = klick_bei(&app, 530.0, band::gruppe_id(art));
        assert!(
            matches!(n.as_slice(), [Message::MenueUmschalten(Menue::Gruppe(a))] if *a == art),
            "{n:?}"
        );
        app.menue = Some(Menue::Gruppe(art));
        let (_, worte) = KNOEPFE.iter().find(|(g, _)| *g == art.name()).unwrap();
        for wort in *worte {
            let mut u = ui_bei(&app, 530.0);
            let r = u
                .find(*wort)
                .unwrap_or_else(|e| panic!("{wort}: {e:?}"))
                .bounds();
            assert!(r.x >= 0.0 && r.x + r.width <= 530.0, "{wort} {r:?}");
        }
    }
}

/// Die Stufen rücken der Reihe nach zusammen und wachsen nie über die Breite.
#[test]
fn stufen_rechnen() {
    let (_d, _a, app) = app_offen();
    let t = app.projekt().unwrap();
    // Mit allen Zusätzen zugleich verliert bei 1440 px nur eine Gruppe ihre Wörter.
    let ohne_wort = |breite| -> Vec<_> {
        let mut v = band::stufen_bei(t, breite);
        v.retain(|(_, s)| *s != Stufe::Voll);
        v
    };
    assert_eq!(ohne_wort(1520.0), []);
    assert_eq!(ohne_wort(1440.0), [(GruppeArt::Lage, Stufe::Symbole)]);
    for breite in [1400.0, 1280.0, 1150.0, 1024.0, 900.0, 800.0, 600.0] {
        assert!(band::breite_bei(t, breite) <= breite, "{breite}");
    }
    assert!(
        band::stufen_bei(t, 1024.0)
            .iter()
            .all(|(_, s)| *s != Stufe::Auswahl),
        "bei 1024 px noch kein Aufklappen nötig"
    );
}

/// Erkennen aus dem Band; ein zweiter Klick verwirft.
#[test]
fn erkennen_aus_dem_band() {
    let (_d, _a, mut app) = app_offen();
    app.projekt_mut().unwrap().erkenner = std::sync::Arc::new(|_, _| {
        Ok(lesepult_kern::layout::Layout {
            bloecke: vec![lesepult_kern::layout::Block {
                kasten: [0.1, 0.2, 0.6, 0.4],
                zeilen: vec![],
            }],
            doppelseite: false,
            bund: None,
        })
    });
    let n = klick_bei(&app, 1440.0, band::knopf_id("Aus dem Foto erkennen …"));
    assert!(
        matches!(
            n.as_slice(),
            [Message::Vorschau(VorschauNachricht::Erkennen)]
        ),
        "{n:?}"
    );
    knopf(&mut app, "Aus dem Foto erkennen …");
    assert!(offen(&app).felder_vorschau.is_some(), "{:?}", app.meldung);
    assert!(gedrueckt(&app, "Aus dem Foto erkennen …"));
    knopf(&mut app, "Aus dem Foto erkennen …");
    assert!(offen(&app).felder_vorschau.is_none());
}

// ---------- Titelzeile ----------

/// I1: Bei 800, 1024 und 1280 px sind der aktive Tab mit ✕, das Suchfeld und ein
/// Speicherfehler mit „jetzt versuchen“ immer ganz zu sehen, mit den Menüs im Fenster.
#[test]
fn titelzeile_mit_status_passt_immer() {
    use lesepult_app::speicherdienst::SpeicherStatus;
    use lesepult_app::titel;
    let (_d, _a, mut app) = app_offen();
    let zustaende = [
        SpeicherStatus::Sauber,
        SpeicherStatus::Offen,
        SpeicherStatus::Gespeichert("14:02".into()),
        SpeicherStatus::Haengt,
        SpeicherStatus::Konflikt,
        SpeicherStatus::Fehler {
            text: "Der Ordner antwortet nicht, die Datei ist gesperrt (Versuch 25 von 25)".into(),
            naechster_versuch: std::time::Instant::now(),
        },
    ];
    // Auch mit dem Knopf „Neue Fassung“.
    let faelle = [800.0_f32, 1024.0, 1280.0, 1440.0]
        .into_iter()
        .flat_map(|b| [(b, false), (b, true)]);
    for (breite, neu) in faelle {
        senden(&mut app, Message::FensterGroesse(Size::new(breite, 900.0)));
        app.einstellungen.aktualisierung.gefunden = neu.then(|| gemeinsam::fassung("99.0.0"));
        for zustand in &zustaende {
            offen_mut(&mut app).speicher = zustand.clone();
            let wo = format!("{breite} {neu} {zustand:?}");
            let mut u = ui_bei(&app, breite);
            let mut ids = vec![titel::TAB_AKTIV, titel::ZU_PRUEFEN, SUCHFELD];
            if !matches!(zustand, SpeicherStatus::Sauber) {
                ids.push(titel::STATUS);
            }
            let fehler = matches!(zustand, SpeicherStatus::Fehler { .. });
            if fehler {
                ids.push(titel::JETZT);
            }
            // Neben Fehler und Konflikt ist im schmalsten Fenster kein Platz.
            let voll = fehler || matches!(zustand, SpeicherStatus::Konflikt);
            if neu && !(voll && breite == 800.0) {
                ids.push(titel::NEUE_FASSUNG);
            }
            let mut orte = Vec::new();
            for id in ids {
                let ziel = u.find(id.clone()).unwrap_or_else(|e| panic!("{wo}: {e:?}"));
                let (r, sichtbar) = (ziel.bounds(), ziel.visible_bounds().unwrap_or_default());
                assert!(
                    (r.width - sichtbar.width).abs() < 0.5 && r.width > 8.0,
                    "{wo}: {id:?} abgeschnitten: {r:?} sichtbar {sichtbar:?}"
                );
                assert!(r.x >= 0.0 && r.x + r.width <= breite, "{wo}: {id:?} {r:?}");
                assert!(r.y >= 0.0 && r.y + r.height <= 49.0, "{wo}: {id:?} {r:?}");
                orte.push((id, r));
            }
            for (i, (a, r)) in orte.iter().enumerate() {
                for (b, s) in &orte[i + 1..] {
                    assert!(
                        r.intersection(s).is_none_or(|x| x.width < 0.5),
                        "{wo}: {a:?} {b:?}"
                    );
                }
            }
            // vom Namen bleibt mehr als „…“ (Rahmen 50 px)
            assert!(orte[0].1.width >= 78.0, "{wo}: {:?}", orte[0].1);
            let suche = orte[2].1;
            assert!(suche.width >= titel::SUCHE_MIN - 0.5, "{wo}: {suche:?}");
            // Das ✕ am rechten Ende des aktiven Tabs wirkt.
            let tab = orte[0].1;
            u.point_at(Point::new(
                tab.x + tab.width - 20.0,
                tab.y + tab.height / 2.0,
            ));
            let _ = u.simulate(iced_test::simulator::click());
            let n: Vec<_> = u.into_messages().collect();
            assert!(
                n.iter().any(|m| matches!(m, Message::TabSchliessen(1))),
                "{wo}: {n:?}"
            );
            if fehler {
                let n = klick_bei(&app, breite, titel::JETZT);
                assert!(
                    matches!(n.as_slice(), [Message::JetztSpeichern]),
                    "{wo}: {n:?}"
                );
            }
        }
    }
    // Der andere Tab bleibt erreichbar, wenn nur der aktive dasteht.
    let n = klick_bei(&app, 800.0, titel::TAB_AUSWAHL);
    assert!(
        matches!(n.as_slice(), [Message::MenueUmschalten(Menue::Tabs)]),
        "{n:?}"
    );
    app.menue = Some(Menue::Tabs);
    let mut u = ui_bei(&app, 800.0);
    u.click("Start").unwrap();
    assert!(
        u.into_messages()
            .any(|m| matches!(m, Message::TabWaehlen(0)))
    );
}

/// I2: Auch eine passende Seite („In den Seiten“) schließt beim Klick die Ergebnisse, wie
/// Zeile und Eintrag.
#[test]
fn seite_in_den_ergebnissen_schliesst_sie() {
    let (_d, mut app) = app_frei(4, drei_zeilen());
    suchen(&mut app, "S03");
    assert_eq!(
        app.projekt()
            .unwrap()
            .suche
            .liste
            .as_ref()
            .unwrap()
            .seiten
            .len(),
        1
    );
    klick(&mut app, Id::new("suche-seite-0"));
    assert_eq!(offen(&app).rel, "S03.json");
    assert!(app.projekt().unwrap().suche.liste.is_none());
    let mut u = ui(&app);
    assert!(u.find(lesepult_app::suche::ERGEBNISSE).is_err());
}

/// M1: Ein scharfes Werkzeug im Foto endet beim Verlassen von Modus, Seite und Tab.
#[test]
fn werkzeug_endet_beim_verlassen() {
    let (_d, mut app) = app_frei(3, drei_zeilen());
    let werkzeuge = [
        FeldNachricht::LoeschenKnopf,
        FeldNachricht::RahmenModus,
        FeldNachricht::NachzeichnenModus,
        FeldNachricht::ZuschnittBeginnen,
        FeldNachricht::DrehenZeigen,
    ];
    let aktiv = |app: &App| lesepult_app::felder_werkzeug::werkzeug_aktiv(offen(app));
    for w in werkzeuge {
        for weg in [
            vec![
                Message::WorkspaceWaehlen(Workspace::Seiten),
                Message::WorkspaceWaehlen(Workspace::Pruefen),
            ],
            vec![Message::WorkspaceWaehlen(Workspace::Abschreiben)],
            vec![Message::TabWaehlen(0), Message::TabWaehlen(1)],
            vec![Message::Blaettern(1), Message::Blaettern(-1)],
        ] {
            senden(&mut app, Message::WorkspaceWaehlen(Workspace::Pruefen));
            senden(&mut app, feld(w.clone()));
            assert!(aktiv(&app), "{w:?}: {:?}", app.meldung);
            let wie = format!("{w:?} {weg:?}");
            for m in weg {
                senden(&mut app, m);
            }
            assert!(!aktiv(&app), "{wie}");
            assert!(!app.projekt().unwrap().felder, "{wie}");
        }
    }
}
