//! Task 29: Dialog „Fundstellen“ – nach dem Auflösen einer unsicheren Stelle dieselbe
//! Stelle anderswo, nach einer Wortänderung dieselbe Zeichenfolge in anderen Zeilen.
//! Alle Seiten sind erfunden (freies Projekt unter `tempfile`), die Fotos werden im Test
//! gezeichnet.

mod gemeinsam;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gemeinsam::{ausfuehren, leere_app, senden, testfoto, ui};
use iced::widget::text_editor::{Action, Edit};
use lesepult_app::app::{App, Message};
use lesepult_app::fundstellen::{FundArt, FundstellenDialog, NICHT_GESPEICHERT, wort_treffer};
use lesepult_app::inspektor::InspektorNachricht as N;
use lesepult_app::pruefen::OffeneSeite;
use serde_json::{Value, json};

const A: &str = "A.json";
const B: &str = "B.json";
const C: &str = "C.json";

/// Projekt „Kirchenbuch“ mit drei erfundenen Seiten; C ist geprüft. `zusaetze` wie in
/// `projekt.json`. Fotos gezeichnet unter `arbeit/_bilder`.
fn projekt(zusaetze: &[&str]) -> (tempfile::TempDir, tempfile::TempDir, App, PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let daten = d.path().join("Kirchenbuch");
    let arbeit = d.path().join("arbeit");
    std::fs::create_dir_all(&daten).unwrap();
    std::fs::write(
        daten.join("projekt.json"),
        json!({"muster": "frei", "zusaetze": zusaetze}).to_string(),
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
            {"n": 1, "y": 0.2, "text": "Anna [?Treudlein] Muster", "unsicher": [
                {"stelle": "[?Treudlein]", "x": 0.3, "lesarten": ["Treudlein", "Träudlein"],
                 "zeichen": "s-kind", "grund": "e oder ä"}]},
            {"n": 2, "y": 0.3, "text": "Georg [?Treudlein] Probe", "unsicher": [
                {"stelle": "[?Treudlein]", "x": 0.3, "lesarten": ["Treudlein"], "zeichen": null,
                 "grund": ""}]},
            {"n": 3, "y": 0.4, "text": "Johann Mustre Bauer"},
            {"n": 4, "y": 0.5, "text": "Eva Mustre Häcker"}
        ]),
    );
    let b = seite(
        "B",
        false,
        json!([
            {"n": 1, "y": 0.2, "text": "Maria [?Treudlein] Beispiel", "unsicher": [
                {"stelle": "[?Treudlein]", "x": 0.3, "lesarten": ["Treudlein", "Trendlein"],
                 "zeichen": null, "grund": "u oder n"}]},
            {"n": 2, "y": 0.3, "text": "Kind [?Kd] Muster", "unsicher": [
                {"stelle": "[?Kd]", "x": 0.3, "lesarten": ["Kd"], "zeichen": "s-kind",
                 "grund": ""}]},
            {"n": 3, "y": 0.4, "text": "Anton [?Treudlein] Probe", "unsicher": [
                {"stelle": "[?Treudlein]", "x": 0.3, "lesarten": ["Treudlein"],
                 "zeichen": null, "grund": "Kurzschrift, Hochstellung", "kurzschrift": true}]},
            {"n": 4, "y": 0.5, "text": "Peter Mustre Häcker"},
            {"n": 5, "y": 0.6, "text": "Hans [?Mustre] Bauer", "unsicher": [
                {"stelle": "[?Mustre]", "x": 0.3, "lesarten": ["Mustre"], "zeichen": null,
                 "grund": "Kurzschrift", "kurzschrift": true}]},
            {"n": 6, "y": 0.7, "text": "[?Mustre] Kind", "unsicher": [
                {"stelle": "[?Mustre]", "x": 0.1, "lesarten": ["Mustre", "Mustri"],
                 "zeichen": null, "grund": "r oder ri"}]}
        ]),
    );
    let c = seite(
        "C",
        true,
        json!([
            {"n": 1, "y": 0.2, "text": "Eva [?Treudlein] Mustre", "unsicher": [
                {"stelle": "[?Treudlein]", "x": 0.2, "lesarten": ["Treudlein"], "zeichen": null,
                 "grund": ""}]}
        ]),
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

/// Das Feld „Fundstellen“ (nicht modal: kein Dialog der App).
fn dialog(app: &App) -> &FundstellenDialog {
    assert_eq!(app.dialog, None, "nicht modal");
    app.fundstellen.as_ref().expect("Fundstellen")
}

fn meldung(app: &App) -> String {
    app.meldung
        .as_ref()
        .map(|m| m.text.clone())
        .unwrap_or_default()
}

fn platte(daten: &Path, rel: &str) -> Value {
    serde_json::from_slice(&std::fs::read(daten.join(rel)).unwrap()).unwrap()
}

/// Zeile mit Nummer `n` einer Seite (JSON).
fn zeile_n(s: &Value, n: i64) -> Value {
    s["zeilen"]
        .as_array()
        .unwrap()
        .iter()
        .find(|z| z["n"] == n)
        .cloned()
        .unwrap()
}

/// Index der Reihe für (`pfad`, `n`).
fn reihe(app: &App, pfad: &str, n: i64) -> usize {
    dialog(app)
        .reihen
        .iter()
        .position(|r| r.pfad == pfad && r.n == n)
        .unwrap_or_else(|| panic!("keine Reihe {pfad} {n}"))
}

/// Lesart „Träudlein“ der ersten Stelle von A, Zeile 1, im Inspektor übernehmen.
fn treudlein_aufloesen(app: &mut App) {
    senden(app, Message::ZeileWaehlen(Some(0)));
    senden(app, Message::Inspektor(N::StelleWaehlen(0)));
    senden(app, Message::Inspektor(N::LesartUebernehmen(1)));
    assert_eq!(
        offen(app).seite.zeile(0).unwrap()["text"],
        "Anna Träudlein Muster"
    );
}

// ---------- Gleiche Stelle ----------

#[test]
fn gleiche_stelle_auf_ungeprueften_seiten() {
    let (_d, _a, mut app, daten) = projekt(&[]);
    treudlein_aufloesen(&mut app);
    let d = dialog(&app);
    assert_eq!(d.titel, "„Treudlein“ steht noch an 3 Stellen");
    assert_eq!(
        d.art,
        FundArt::GleicheStelle {
            stelle: "[?Treudlein]".into(),
            lesung: "Träudlein".into()
        }
    );
    let orte: Vec<(&str, i64)> = d.reihen.iter().map(|r| (r.pfad.as_str(), r.n)).collect();
    // C ist geprüft; B Zeile 2 hat nur dasselbe Glossarzeichen (ohne Zeichenkatalog nicht).
    assert_eq!(orte, [(A, 2), (B, 1), (B, 3)]);
    assert!(d.reihen.iter().all(|r| !r.geprueft));
    let b1 = &d.reihen[1];
    assert_eq!(b1.ort, "B · Zeile 1");
    assert_eq!(b1.k, Some(0));
    assert_eq!(b1.wahl, ["Träudlein", "Treudlein", "Trendlein"]);
    // Kurzschrift: weder Text noch Lesarten, nur ∿.
    let kurz = &d.reihen[2];
    assert_eq!(kurz.text, "∿");
    assert!(kurz.wahl.is_empty());
    // Die Ausschnitte sind im Hintergrund geladen (auch der Kurzschrift-Stelle).
    assert!(
        d.reihen.iter().all(|r| r.ausschnitt.is_some()),
        "{:?}",
        d.reihen.iter().map(|r| &r.fehler).collect::<Vec<_>>()
    );
    {
        let mut u = ui(&app);
        assert!(u.find("„Treudlein“ steht noch an 3 Stellen").is_ok());
        assert!(
            u.find("Kurzschrift, Hochstellung").is_err(),
            "nie der Grund"
        );
        assert!(u.find("lassen").is_ok());
    }
    // Lesung setzen ist an der Kurzschrift-Stelle nicht möglich.
    let i = reihe(&app, B, 3);
    senden(&mut app, Message::FundEigene(i, "Treudlein".into()));
    senden(&mut app, Message::FundEigeneUebernehmen(i));
    senden(&mut app, Message::FundLesart(i, 0));
    assert!(dialog(&app).reihen[i].erledigt.is_none());
    assert_eq!(
        zeile_n(&platte(&daten, B), 3)["text"],
        "Anton [?Treudlein] Probe"
    );
}

#[test]
fn gleiches_glossarzeichen_mit_zusatz() {
    let (_d, _a, mut app, _) = projekt(&["zeichenkatalog"]);
    treudlein_aufloesen(&mut app);
    let d = dialog(&app);
    assert_eq!(d.titel, "„Treudlein“ steht noch an 4 Stellen");
    let orte: Vec<(&str, i64, bool)> = d
        .reihen
        .iter()
        .map(|r| (r.pfad.as_str(), r.n, r.gleich))
        .collect();
    assert_eq!(
        orte,
        [(A, 2, true), (B, 1, true), (B, 3, true), (B, 2, false)]
    );
    // Gleiches Zeichen, anders gelesen: die eben gewählte Lesung zuerst.
    assert_eq!(d.reihen[3].wahl, ["Träudlein", "Kd"]);
}

#[test]
fn lesart_in_anderer_seite_gespeichert() {
    let (_d, _a, mut app, daten) = projekt(&[]);
    treudlein_aufloesen(&mut app);
    let i = reihe(&app, B, 1);
    senden(&mut app, Message::FundLesart(i, 0));
    // Vor der ersten Änderung ist die offene Seite gespeichert.
    assert_eq!(
        zeile_n(&platte(&daten, A), 1)["text"],
        "Anna Träudlein Muster"
    );
    let b = platte(&daten, B);
    let z = zeile_n(&b, 1);
    assert_eq!(z["text"], "Maria Träudlein Beispiel");
    assert!(z.get("unsicher").is_none());
    assert_eq!(z["aufgeloest"][0]["lesung"], "Träudlein");
    assert_eq!(z["aufgeloest"][0]["von"], "Prüfer");
    assert_eq!(b["geprueft"], false, "nie als geprüft markiert");
    let r = &dialog(&app).reihen[i];
    assert_eq!(
        r.erledigt.as_deref(),
        Some("✓ hier als „Träudlein“ übernommen")
    );
    assert_eq!(meldung(&app), "„Träudlein“ in B, Zeile 1 übernommen");
    // Der Suchbestand kennt die neue Fassung.
    let bestand = &app.projekt().unwrap().bestand[B];
    assert_eq!(
        bestand.zeile(0).unwrap()["text"],
        "Maria Träudlein Beispiel"
    );

    // Auf der offenen Seite: direkt geändert, ein Rückgängig-Schritt, gespeichert später.
    let j = reihe(&app, A, 2);
    senden(&mut app, Message::FundEigene(j, "Treidlein".into()));
    senden(&mut app, Message::FundEigeneUebernehmen(j));
    assert_eq!(
        offen(&app).seite.zeile(1).unwrap()["text"],
        "Georg Treidlein Probe"
    );
    assert!(offen(&app).geaendert);
    assert_eq!(
        zeile_n(&platte(&daten, A), 2)["text"],
        "Georg [?Treudlein] Probe"
    );
    assert_eq!(
        dialog(&app).reihen[j].erledigt.as_deref(),
        Some("✓ hier als „Treidlein“ übernommen")
    );
    senden(&mut app, Message::FundSchliessen);
    assert!(app.fundstellen.is_none() && app.dialog.is_none());
    senden(&mut app, Message::Rueckgaengig);
    assert_eq!(
        offen(&app).seite.zeile(1).unwrap()["text"],
        "Georg [?Treudlein] Probe"
    );
    assert_eq!(
        offen(&app).seite.zeile(0).unwrap()["text"],
        "Anna Träudlein Muster",
        "nur der Schritt des Dialogs"
    );
}

#[test]
fn unsicher_markiert_violett() {
    let (_d, _a, mut app, daten) = projekt(&[]);
    treudlein_aufloesen(&mut app);
    // Andere Seite: „Prüfer unsicher“ (violetter Rand), die Stelle bleibt offen.
    let i = reihe(&app, B, 1);
    senden(&mut app, Message::FundUnsicher(i));
    let u = zeile_n(&platte(&daten, B), 1)["unsicher"][0].clone();
    assert_eq!(u["pruefer"], true);
    assert_eq!(u["grund"], "u oder n", "ein vorhandener Grund bleibt");
    assert_eq!(
        dialog(&app).reihen[i].erledigt.as_deref(),
        Some("◐ als unsicher gekennzeichnet")
    );
    // Kurzschrift: „unsicher“ geht (keine Lesung).
    let k = reihe(&app, B, 3);
    senden(&mut app, Message::FundUnsicher(k));
    let u = zeile_n(&platte(&daten, B), 3)["unsicher"][0].clone();
    assert_eq!(u["pruefer"], true);
    assert_eq!(u["stelle"], "[?Treudlein]");
    // Offene Seite, Ersetzen ohne Stelle: neue Stelle des Prüfers (`maschine: false`).
    senden(&mut app, Message::FundSchliessen);
    wort_aendern(&mut app, 2, "Mustre", "Muster");
    let j = reihe(&app, A, 4);
    senden(&mut app, Message::FundUnsicher(j));
    let z = offen(&app).seite.zeile(3).unwrap().clone();
    assert_eq!(z["text"], "Eva [?Mustre] Häcker");
    assert_eq!(z["unsicher"][0]["maschine"], false);
    assert_eq!(z["unsicher"][0]["pruefer"], true);
}

#[test]
fn alle_erledigt_schliesst() {
    let (_d, _a, mut app, _) = projekt(&[]);
    treudlein_aufloesen(&mut app);
    {
        let mut u = ui(&app);
        assert!(u.find("noch 3 offen").is_ok());
    }
    let i = reihe(&app, A, 2);
    senden(&mut app, Message::FundLassen(i));
    assert_eq!(
        dialog(&app).reihen[i].erledigt.as_deref(),
        Some("– gelassen")
    );
    {
        let mut u = ui(&app);
        assert!(u.find("noch 2 offen").is_ok());
    }
    // Alle übrigen lassen: der Dialog bleibt erst stehen, nach 0,7 s schließt er sich.
    let t = app.update(Message::FundAlleLassen);
    assert!(dialog(&app).reihen.iter().all(|r| r.erledigt.is_some()));
    assert!(app.fundstellen.is_some());
    ausfuehren(&mut app, t);
    assert!(app.fundstellen.is_none());
    assert_eq!(app.dialog, None);
    assert_eq!(meldung(&app), "Alle Fundstellen erledigt");
}

// ---------- Ersetzen ----------

/// Wort `alt` der Zeile (Index) `zi` der offenen Seite im Feld durch `neu` ersetzen.
fn wort_aendern(app: &mut App, zi: usize, alt: &str, neu: &str) {
    let zeile = offen(app).seite.zeile(zi).unwrap().clone();
    let m = lesepult_kern::unsicher::zeilenmodell_lesen(&zeile).unwrap();
    let k = m.klartext();
    let zeichen = m.byte_zu_index(k.find(alt).unwrap()).unwrap();
    senden(app, Message::WortDoppelklick { zeile: zi, zeichen });
    senden(
        app,
        Message::EditorAktion(Action::Edit(Edit::Paste(Arc::new(neu.into())))),
    );
    senden(app, Message::EditorFertig);
}

#[test]
fn ersetzen_nach_wortaenderung() {
    let (_d, _a, mut app, daten) = projekt(&[]);
    wort_aendern(&mut app, 2, "Mustre", "Muster");
    assert_eq!(
        offen(&app).seite.zeile(2).unwrap()["text"],
        "Johann Muster Bauer"
    );
    let d = dialog(&app);
    assert_eq!(
        d.art,
        FundArt::Ersetzen {
            alt: "Mustre".into(),
            neu: "Muster".into()
        }
    );
    // B Zeile 5 hat „Mustre“ nur in einer Kurzschrift-Stelle: nicht angeboten. Die geprüfte
    // Seite C steht am Ende.
    let orte: Vec<(&str, i64, bool)> = d
        .reihen
        .iter()
        .map(|r| (r.pfad.as_str(), r.n, r.geprueft))
        .collect();
    assert_eq!(
        orte,
        [(A, 4, false), (B, 4, false), (B, 6, false), (C, 1, true)]
    );
    assert_eq!(d.titel, "„Mustre“ steht noch an 4 Stellen");
    assert_eq!(d.reihen[1].text, "Peter Mustre Häcker");
    assert_eq!(d.reihen[1].wahl, ["Muster"]);
    assert_eq!(d.reihen[2].wahl, ["Muster", "Mustre", "Mustri"]);

    // Andere Seite, Wort im Text: ersetzt.
    let i = reihe(&app, B, 4);
    senden(&mut app, Message::FundLesart(i, 0));
    assert_eq!(
        zeile_n(&platte(&daten, B), 4)["text"],
        "Peter Muster Häcker"
    );
    assert_eq!(
        dialog(&app).reihen[i].erledigt.as_deref(),
        Some("✓ hier „Muster“")
    );
    assert_eq!(meldung(&app), "„Muster“ in B, Zeile 4 eingesetzt");
    // Die ganze unsichere Stelle ist das Wort: aufgelöst (mit Beleg).
    let j = reihe(&app, B, 6);
    senden(&mut app, Message::FundLesart(j, 0));
    let z = zeile_n(&platte(&daten, B), 6);
    assert_eq!(z["text"], "Muster Kind");
    assert_eq!(z["aufgeloest"][0]["stelle"], "[?Mustre]");
    // Die Kurzschrift-Stelle in Zeile 5 bleibt, wie sie ist.
    assert_eq!(
        zeile_n(&platte(&daten, B), 5)["text"],
        "Hans [?Mustre] Bauer"
    );
}

#[test]
fn fehler_bleibt_reihe_offen() {
    let (_d, _a, mut app, daten) = projekt(&[]);
    treudlein_aufloesen(&mut app);
    let i = reihe(&app, B, 1);
    // Die Seite ist inzwischen nicht lesbar (kaputt): nichts wird geschrieben.
    let vorher = std::fs::read(daten.join(B)).unwrap();
    std::fs::write(daten.join(B), b"{kaputt").unwrap();
    senden(&mut app, Message::FundLesart(i, 0));
    let r = &dialog(&app).reihen[i];
    assert!(r.erledigt.is_none());
    assert_eq!(r.fehler.as_deref(), Some(NICHT_GESPEICHERT.t()));
    assert!(!r.laeuft);
    {
        let mut u = ui(&app);
        assert!(u.find(NICHT_GESPEICHERT.t()).is_ok(), "Fehler sichtbar");
    }
    // Noch einmal, nachdem die Seite wieder lesbar ist: gelingt.
    std::fs::write(daten.join(B), vorher).unwrap();
    senden(&mut app, Message::FundLesart(i, 0));
    let r = &dialog(&app).reihen[i];
    assert!(r.erledigt.is_some());
    assert!(r.fehler.is_none());
    assert_eq!(
        zeile_n(&platte(&daten, B), 1)["text"],
        "Maria Träudlein Beispiel"
    );
}

/// Schließt der Dialog, während Änderungen anderer Seiten laufen oder warten, gehen sie
/// nicht verloren; ihre Meldung kommt trotzdem.
#[test]
fn schliessen_behaelt_gewaehlte_aenderungen() {
    let (_d, _a, mut app, daten) = projekt(&[]);
    treudlein_aufloesen(&mut app);
    let i = reihe(&app, B, 1);
    let k = reihe(&app, B, 3);
    // beide gewählt (die zweite wartet auf die erste), dann sofort „Schließen“
    let t1 = app.update(Message::FundLesart(i, 0));
    let t2 = app.update(Message::FundUnsicher(k));
    assert!(dialog(&app).reihen[k].laeuft, "wartet");
    senden(&mut app, Message::FundSchliessen);
    assert!(app.fundstellen.is_none());
    ausfuehren(&mut app, t1);
    ausfuehren(&mut app, t2);
    let b = platte(&daten, B);
    assert_eq!(zeile_n(&b, 1)["text"], "Maria Träudlein Beispiel");
    assert_eq!(zeile_n(&b, 3)["unsicher"][0]["pruefer"], true);
    assert_eq!(zeile_n(&b, 3)["text"], "Anton [?Treudlein] Probe");
}

/// R81: nur ganze Wörter.
#[test]
fn nur_ganze_woerter() {
    assert_eq!(wort_treffer("Musterfrau Muster", "Muster"), [11]);
    assert!(wort_treffer("Mustermann", "Muster").is_empty());
    assert_eq!(wort_treffer("[?Muster] Kind", "Muster"), [2]);
    assert_eq!(wort_treffer("Anna Muster!", "Muster!"), [5]);
}

/// R81: Das Feld nimmt keinen Fokus; Esc schließt es nur, wenn die letzte Aktion dort war.
#[test]
fn esc_nur_mit_fokus() {
    let (_d, _a, mut app, _) = projekt(&[]);
    treudlein_aufloesen(&mut app);
    assert!(app.fundstellen.is_some());
    senden(&mut app, Message::MenueSchliessen);
    assert!(app.fundstellen.is_some(), "Esc gehört der Liste");
    // Die Liste bleibt bedienbar, während das Feld steht.
    senden(&mut app, Message::ZeileWaehlen(Some(2)));
    assert_eq!(offen(&app).auswahl, Some(2));
    senden(&mut app, Message::FundGross(0));
    senden(&mut app, Message::MenueSchliessen);
    assert!(app.fundstellen.is_none(), "Esc im Feld schließt es");
}

// ---------- Bildschirmfoto ----------

/// Bildschirmfoto des Dialogs (kein Test der Funktion): `FUNDSTELLEN_BILD=<pfad.png> cargo
/// test -p lesepult-app --test fundstellen bildschirmfoto_fundstellen -- --ignored`.
#[test]
#[ignore]
fn bildschirmfoto_fundstellen() {
    use std::borrow::Cow;
    let (_d, _a, mut app, _) = projekt(&["zeichenkatalog"]);
    senden(
        &mut app,
        Message::FensterGroesse(iced::Size::new(1440.0, 900.0)),
    );
    treudlein_aufloesen(&mut app);
    let i = reihe(&app, A, 2);
    senden(&mut app, Message::FundLassen(i));
    let settings = iced::Settings {
        fonts: gestalt::stil::SCHRIFTEN
            .iter()
            .map(|f| Cow::Borrowed(*f))
            .collect(),
        default_font: gestalt::stil::SANS,
        antialiasing: true,
        ..Default::default()
    };
    let ziel = std::env::var("FUNDSTELLEN_BILD").map_or_else(
        |_| {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/bildschirmfotos/fundstellen.png")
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

/// Führt `task` aus; `true`, wenn dabei das Fenster schloss (`Exit`).
fn ausfuehren_beendet(app: &mut App, task: iced::Task<Message>) -> bool {
    use iced::futures::StreamExt;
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

/// Schluss-Review D-I2: Das Fenster schließt erst, wenn die laufende Änderung einer
/// anderen Seite geschrieben ist (sie ginge sonst verloren).
#[test]
fn fenster_wartet_auf_aenderung_anderer_seite() {
    let (_d, _a, mut app, daten) = projekt(&[]);
    treudlein_aufloesen(&mut app);
    // A ist gespeichert; nur die Änderung von B steht noch aus.
    let t = app.speichern_sofort();
    ausfuehren(&mut app, t);
    let i = reihe(&app, B, 1);
    let lauf = app.update(Message::FundLesart(i, 0));
    let t = app.update(Message::FensterSchliessen(iced::window::Id::unique()));
    assert!(
        !ausfuehren_beendet(&mut app, t),
        "wartet auf die Änderung von B"
    );
    assert!(ausfuehren_beendet(&mut app, lauf), "danach schließt es");
    assert_eq!(
        zeile_n(&platte(&daten, B), 1)["text"],
        "Maria Träudlein Beispiel"
    );
}

/// Schluss-Review D-I4: Solange die Änderung von B im Hintergrund läuft, startet für die
/// geöffnete Seite B kein zweiter Schreiber (R49 „Früher läuft“); danach wird gespeichert,
/// und die Änderung der Fundstellen geht nicht verloren.
#[test]
fn kein_zweiter_schreiber_neben_fundstellen() {
    use lesepult_app::speicherdienst::SpeicherStatus;
    let (_d, _a, mut app, daten) = projekt(&[]);
    treudlein_aufloesen(&mut app);
    // A ist gespeichert, bevor die Änderung von B beginnt.
    let t = app.speichern_sofort();
    ausfuehren(&mut app, t);
    let i = reihe(&app, B, 1);
    let lauf = app.update(Message::FundLesart(i, 0));
    senden(&mut app, Message::SeiteOeffnen(B.into()));
    assert_eq!(offen(&app).rel, B, "{:?}", app.meldung);
    senden(&mut app, Message::FotoSpalte(0.3));
    assert!(offen(&app).geaendert);
    let t = app.speichern_sofort();
    ausfuehren(&mut app, t);
    assert_eq!(offen(&app).speicher, SpeicherStatus::FrueherLaeuft);
    assert!(
        platte(&daten, B).get("tabstopps").is_none(),
        "noch nichts geschrieben"
    );
    ausfuehren(&mut app, lauf);
    assert_eq!(
        zeile_n(&platte(&daten, B), 1)["text"],
        "Maria Träudlein Beispiel",
        "die Änderung der Fundstellen steht auf der Platte"
    );
    assert_ne!(offen(&app).speicher, SpeicherStatus::FrueherLaeuft);
}
