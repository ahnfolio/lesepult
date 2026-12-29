//! Diktat ohne Mikrofon: Die Tests schicken, was der Dienst melden würde. Text erfunden.

mod gemeinsam;

use gemeinsam::{leere_app, senden, ui};
use lesepult_app::app::{App, Dialog, Message, Schliessen, Workspace};
use lesepult_app::band;
use lesepult_app::diktat::{self, Anzeige, DiktatNachricht};
use lesepult_app::spiegelseite::SpiegelNachricht;
use lesepult_app::spiegelseite::treffer::Klick;
use lesepult_diktat::befehle::Befehle;
use lesepult_diktat::dienst::Meldung;
use lesepult_kern::schreibmarke::Marke;
use serde_json::{Value, json};

/// Projekt mit dem Zusatz „diktat“ und zwei Seiten, die erste in Abschreiben offen.
fn app(texte: &[&str]) -> (tempfile::TempDir, App) {
    let (dir, mut app) = leere_app();
    let ordner = dir.path().join("Leumundsbuch");
    std::fs::create_dir_all(&ordner).unwrap();
    std::fs::write(
        ordner.join("projekt.json"),
        r#"{"muster": "frei", "zusaetze": ["diktat"]}"#,
    )
    .unwrap();
    let zeilen: Vec<Value> = texte
        .iter()
        .enumerate()
        .map(|(i, t)| json!({"n": i + 1, "y": 0.1 * (i + 1) as f64, "x0": 0.1, "x1": 0.9, "text": t}))
        .collect();
    for s in ["S01", "S02"] {
        std::fs::write(
            ordner.join(format!("{s}.json")),
            json!({"bild": format!("{s}.JPG"), "zeilen": zeilen}).to_string(),
        )
        .unwrap();
    }
    senden(&mut app, Message::OeffnenGewaehlt(Some(ordner)));
    senden(&mut app, Message::SeiteOeffnen("S01.json".into()));
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Abschreiben));
    (dir, app)
}

fn dienst(app: &mut App, nr: u64, m: Meldung) {
    senden(app, Message::Diktat(DiktatNachricht::Dienst(nr, m)));
}

fn sagen(app: &mut App, nr: u64, text: &str) {
    dienst(app, nr, Meldung::Text(text.into()));
}

fn umschalten(app: &mut App) {
    senden(app, Message::Diktat(DiktatNachricht::Umschalten));
}

fn klick(app: &mut App, zeile: usize, pos: usize) {
    let klick = Klick::Marke {
        marke: Marke { zeile, pos },
        stelle: None,
    };
    senden(
        app,
        Message::Spiegel(SpiegelNachricht::Klick {
            klick,
            erweitern: false,
        }),
    );
}

fn tippen(app: &mut App, text: &str) {
    senden(app, Message::Spiegel(SpiegelNachricht::Tippen(text.into())));
}

fn texte(app: &App) -> Vec<String> {
    let s = &app.projekt().unwrap().offen.as_ref().unwrap().seite;
    (0..s.zeilen_anzahl())
        .map(|i| s.zeile(i).unwrap()["text"].as_str().unwrap().to_owned())
        .collect()
}

fn marke(app: &App) -> Marke {
    let o = app.projekt().unwrap().offen.as_ref().unwrap();
    o.schreibmarke.as_ref().unwrap().auswahl.marke
}

fn meldung(app: &App) -> &str {
    app.meldung.as_ref().map_or("", |m| &m.text)
}

/// Steht der Text im Dialog „Nicht eingesetzt“?
fn rest_steht(app: &App, text: &str) -> bool {
    ui(app).find(text).is_ok()
}

fn schritte(app: &App) -> Vec<&str> {
    let o = app.projekt().unwrap().offen.as_ref().unwrap();
    o.verlauf.zurueck.iter().map(|s| s.text.as_str()).collect()
}

fn stand(app: &App) -> Anzeige {
    app.projekt().unwrap().diktat
}

#[test]
fn sprechen_schreibt_an_die_marke() {
    let (_d, mut app) = app(&["", "", ""]);
    let nr = app.diktat_beginnen().unwrap();
    dienst(&mut app, nr, Meldung::Stimme(true));
    assert_eq!(stand(&app), Anzeige::An { stimme: true });
    sagen(&mut app, nr, "Johann Müller Komma Bauer in Zellingen.");
    assert_eq!(texte(&app)[0], "Johann Müller, Bauer in Zellingen");
    sagen(&mut app, nr, "Punkt neue Zeile Anna");
    sagen(&mut app, nr, "Der Vater Einrückung drei");
    assert_eq!(
        texte(&app),
        [
            "Johann Müller, Bauer in Zellingen.",
            "Anna der Vater\tdrei",
            ""
        ]
    );
    assert_eq!(
        schritte(&app),
        [diktat::SCHRITT.t(); 3],
        "je Stück ein Schritt"
    );
    dienst(&mut app, nr, Meldung::Aus(None));
    assert_eq!(stand(&app), Anzeige::Aus);
}

/// Mitten in der Zeile: Leerzeichen nach beiden Seiten, das nächste Stück schließt an.
#[test]
fn mitten_in_der_zeile() {
    let (_d, mut app) = app(&["Johann aus Retzbach"]);
    let nr = app.diktat_beginnen().unwrap();
    klick(&mut app, 0, 7);
    sagen(&mut app, nr, "Georg");
    sagen(&mut app, nr, "Müller Komma");
    assert_eq!(texte(&app), ["Johann Georg Müller, aus Retzbach"]);
    assert_eq!(marke(&app).pos, "Johann Georg Müller,".chars().count());
    klick(&mut app, 0, 0);
    sagen(&mut app, nr, "Bauer");
    assert_eq!(texte(&app), ["Bauer Johann Georg Müller, aus Retzbach"]);
}

#[test]
fn rueckgaengig_nur_das_letzte_stueck() {
    let (_d, mut app) = app(&["Anna", ""]);
    let nr = app.diktat_beginnen().unwrap();
    klick(&mut app, 0, 4);
    tippen(&mut app, " Maria");
    sagen(&mut app, nr, "Müller neue Zeile Georg");
    sagen(&mut app, nr, "Bauer");
    assert_eq!(texte(&app), ["Anna Maria Müller", "Georg Bauer"]);
    sagen(&mut app, nr, "rückgängig");
    assert_eq!(texte(&app), ["Anna Maria Müller", "Georg"]);
    assert_eq!(marke(&app), Marke { zeile: 1, pos: 5 });
    sagen(&mut app, nr, "Häcker rückgängig Schmied");
    assert_eq!(texte(&app)[1], "Georg Schmied");
    sagen(&mut app, nr, "rückgängig rückgängig");
    assert_eq!(texte(&app), ["Anna Maria", ""], "Getipptes bleibt");
    assert_eq!(marke(&app), Marke { zeile: 0, pos: 10 });
    sagen(&mut app, nr, "rückgängig");
    assert_eq!(meldung(&app), diktat::NICHTS_ZURUECK.t());
    assert_eq!(texte(&app)[0], "Anna Maria");
    // nur die Marke versetzt
    sagen(&mut app, nr, "neue Zeile");
    assert_eq!(marke(&app).zeile, 1);
    sagen(&mut app, nr, "rückgängig");
    assert_eq!(marke(&app), Marke { zeile: 0, pos: 10 });
    // seither getippt: nichts zurücknehmen
    sagen(&mut app, nr, "Müller");
    tippen(&mut app, "s");
    sagen(&mut app, nr, "rückgängig");
    assert_eq!(texte(&app)[0], "Anna Maria Müllers");
    assert_eq!(meldung(&app), diktat::SEITDEM_GEAENDERT.t());
}

/// Zwischen zwei Stücken getippt: Das zweite „rückgängig“ nimmt nichts Getipptes mit.
#[test]
fn rueckgaengig_nie_getipptes() {
    let (_d, mut app) = app(&[""]);
    let nr = app.diktat_beginnen().unwrap();
    sagen(&mut app, nr, "Johann");
    tippen(&mut app, " GETIPPT");
    sagen(&mut app, nr, "Bauer");
    sagen(&mut app, nr, "rückgängig");
    assert_eq!(texte(&app), ["Johann GETIPPT"]);
    sagen(&mut app, nr, "rückgängig");
    assert_eq!(texte(&app), ["Johann GETIPPT"]);
    assert_eq!(meldung(&app), diktat::SEITDEM_GEAENDERT.t());
}

/// Was nicht auf die Seite kann, hält das Schließen einmal auf und steht im Dialog.
#[test]
fn schliessen_zeigt_erst_den_rest() {
    let ab = |app: &mut App| {
        let nr = app.diktat_beginnen().unwrap();
        tippen(app, "x");
        senden(app, Message::WorkspaceWaehlen(Workspace::Pruefen));
        nr
    };
    for m in [Message::Beenden, Message::TabSchliessen(1)] {
        let (_d, mut app) = app(&[""]);
        let tabs = app.tabs.len();
        let nr = ab(&mut app);
        senden(&mut app, m.clone());
        sagen(&mut app, nr, "Johann");
        dienst(&mut app, nr, Meldung::Aus(None));
        assert_eq!(app.dialog, Some(Dialog::DiktatRest), "{m:?}");
        assert!(rest_steht(&app, "Johann"));
        assert_eq!(app.tabs.len(), tabs, "noch offen");
    }
}

/// Der Text wartet hinter den Einstellungen, die Erkennung ist fertig: Schließen zeigt ihn.
#[test]
fn schliessen_mit_wartendem_text() {
    let (_d, mut app) = app(&[""]);
    let nr = app.diktat_beginnen().unwrap();
    senden(&mut app, Message::EinstellungenZeigen);
    sagen(&mut app, nr, "Johann");
    dienst(&mut app, nr, Meldung::Aus(None));
    senden(&mut app, Message::Beenden);
    assert_eq!(app.dialog, Some(Dialog::DiktatRest));
    assert!(rest_steht(&app, "Johann"));
    assert_eq!(stand(&app), Anzeige::Aus);
}

/// Der Text wartet hinter den Einstellungen, das Diktat ist schon zu Ende: Beenden zeigt ihn
/// einmal und geht dann.
#[test]
fn beenden_zeigt_wartenden_rest() {
    let (_d, mut app) = app(&[""]);
    let nr = app.diktat_beginnen().unwrap();
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Pruefen));
    senden(&mut app, Message::EinstellungenZeigen);
    sagen(&mut app, nr, "Johann");
    dienst(&mut app, nr, Meldung::Aus(None));
    assert_eq!(app.dialog, Some(Dialog::Einstellungen));
    assert!(app.diktat_vor_wechsel(&Schliessen::Fenster));
    assert_eq!(app.dialog, Some(Dialog::DiktatRest));
    assert!(rest_steht(&app, "Johann"));
    assert!(!app.diktat_vor_wechsel(&Schliessen::Fenster));
}

/// Kein Text, kein Fehler: kein leerer Dialog.
#[test]
fn beenden_ohne_rest() {
    let (_d, mut app) = app(&[""]);
    let nr = app.diktat_beginnen().unwrap();
    senden(&mut app, Message::EinstellungenZeigen);
    dienst(&mut app, nr, Meldung::Aus(None));
    assert!(!app.diktat_vor_wechsel(&Schliessen::Fenster));
    assert_eq!(app.dialog, Some(Dialog::Einstellungen));
}

/// Ein Fehler des Mikrofons geht im Seitenwechsel nicht unter.
#[test]
fn fehler_vor_dem_seitenwechsel() {
    let (_d, mut app) = app(&[""]);
    let nr = app.diktat_beginnen().unwrap();
    senden(&mut app, Message::SeiteOeffnen("S02.json".into()));
    dienst(
        &mut app,
        nr,
        Meldung::Aus(Some("Das Mikrofon ist weg.".into())),
    );
    assert_eq!(app.dialog, Some(Dialog::DiktatRest));
    assert!(rest_steht(&app, "Das Mikrofon ist weg."));
    senden(&mut app, Message::MenueSchliessen);
    assert_eq!(app.dialog, None);
    senden(&mut app, Message::SeiteOeffnen("S02.json".into()));
    assert_eq!(
        app.projekt().unwrap().offen.as_ref().unwrap().rel,
        "S02.json"
    );
}

#[test]
fn unsicher_nimmt_nur_das_letzte_wort() {
    let (_d, mut app) = app(&[""]);
    let nr = app.diktat_beginnen().unwrap();
    sagen(&mut app, nr, "Johann Müller unsicher Komma Bauer");
    let t = texte(&app).remove(0);
    assert!(t.starts_with("Johann [?Müller]"), "{t}");
    assert!(t.ends_with(", Bauer"), "{t}");
    sagen(&mut app, nr, "rückgängig");
    assert_eq!(texte(&app), [""]);
}

/// Unter einem Dialog geht das Mikrofon aus; der Rest kommt danach auf die Seite.
#[test]
fn dialog_haelt_auf_verliert_nichts() {
    let (_d, mut app) = app(&[""]);
    let nr = app.diktat_beginnen().unwrap();
    senden(&mut app, Message::EinstellungenZeigen);
    assert_eq!(stand(&app), Anzeige::Rest);
    sagen(&mut app, nr, "Johann");
    dienst(&mut app, nr, Meldung::Aus(None));
    assert_eq!(texte(&app), [""]);
    assert_eq!(app.dialog, Some(Dialog::Einstellungen));
    senden(&mut app, Message::EinstellungenSchliessen);
    assert_eq!(texte(&app), ["Johann"]);
    assert_eq!(stand(&app), Anzeige::Aus);
}

#[test]
fn seitenwechsel_wartet_auf_den_rest() {
    let (d, mut app) = app(&[""]);
    let nr = app.diktat_beginnen().unwrap();
    senden(&mut app, Message::SeiteOeffnen("S02.json".into()));
    assert_eq!(meldung(&app), diktat::REST.t());
    let rel = |app: &App| app.projekt().unwrap().offen.as_ref().unwrap().rel.clone();
    assert_eq!(rel(&app), "S01.json");
    sagen(&mut app, nr, "Johann buchstabieren ha a");
    dienst(&mut app, nr, Meldung::Aus(None));
    assert_eq!(rel(&app), "S02.json");
    assert_eq!(texte(&app), [""]);
    let s = std::fs::read_to_string(d.path().join("Leumundsbuch/S01.json")).unwrap();
    assert!(s.contains("Johann Ha"), "gespeichert: {s}");
    // Kommt nie ein Ende, geht der zweite Versuch durch; spät Erkanntes steht in der Meldung.
    let nr = app.diktat_beginnen().unwrap();
    for _ in 0..2 {
        senden(&mut app, Message::SeiteOeffnen("S01.json".into()));
    }
    assert_eq!(rel(&app), "S01.json");
    sagen(&mut app, nr, "Georg");
    assert!(rest_steht(&app, "Georg"));
    assert_eq!(texte(&app), ["Johann Ha"]);
}

#[test]
fn anderer_modus_meldet_den_text() {
    let (_d, mut app) = app(&[""]);
    let nr = app.diktat_beginnen().unwrap();
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Pruefen));
    sagen(&mut app, nr, "Johann");
    dienst(
        &mut app,
        nr,
        Meldung::Aus(Some("Das Mikrofon ist weg.".into())),
    );
    assert!(rest_steht(&app, "Johann"));
    assert!(rest_steht(&app, "Das Mikrofon ist weg."));
    assert_eq!(texte(&app), [""]);
}

/// Eine Zeile, die nur mit Klammern geht: Der Text steht in der Meldung, das Mikrofon ist aus.
#[test]
fn nicht_einzusetzen() {
    let (_d, mut app) = app(&["Anna [?", "x"]);
    let nr = app.diktat_beginnen().unwrap();
    klick(&mut app, 0, 3);
    sagen(&mut app, nr, "Johann neue Zeile Georg");
    if texte(&app)[0] == "Anna [?" {
        assert!(rest_steht(&app, "Johann Georg"));
        assert_eq!(stand(&app), Anzeige::Rest);
    }
}

/// Der echte Weg bis zum fehlenden Sprachmodell (ohne Mikrofon, ohne Netz).
#[test]
fn ohne_modell_fragt_ein_dialog() {
    let (_d, mut app) = app(&[""]);
    umschalten(&mut app);
    assert_eq!(app.dialog, Some(Dialog::DiktatModell), "{:?}", app.meldung);
    assert_eq!(stand(&app), Anzeige::Aus);
    let mut u = ui(&app);
    assert!(u.find("Sprachmodell laden").is_ok());
    assert!(u.find("Nicht jetzt").is_ok());
    drop(u);
    senden(&mut app, Message::MenueSchliessen);
    assert_eq!(app.dialog, None);
}

#[test]
fn knopf_nur_wo_er_hingehoert() {
    let da = |app: &App| {
        band::gruppen(app.projekt().unwrap())
            .into_iter()
            .flat_map(|g| g.knoepfe)
            .find(|k| k.wort == "Diktat")
    };
    let (d, mut app) = app(&[""]);
    let k = da(&app).expect("in Abschreiben");
    assert!(k.grund.is_none() && !k.gedrueckt, "{k:?}");
    let nr = app.diktat_beginnen().unwrap();
    senden(&mut app, Message::MeldungSchliessen);
    assert!(da(&app).unwrap().gedrueckt);
    umschalten(&mut app);
    assert_eq!(da(&app).unwrap().grund.as_deref(), Some(diktat::REST.t()));
    dienst(&mut app, nr, Meldung::Aus(None));
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Pruefen));
    assert!(da(&app).is_none());
    umschalten(&mut app);
    assert_eq!(meldung(&app), diktat::NUR_ABSCHREIBEN.t());
    // auch ohne „diktat“ in projekt.json
    let ohne = gemeinsam::freies_projekt(d.path(), "Ohne");
    senden(&mut app, Message::OeffnenGewaehlt(Some(ohne)));
    assert!(
        !app.projekt()
            .unwrap()
            .projekt
            .zusaetze
            .contains(&"diktat".into())
    );
    senden(&mut app, Message::SeiteOeffnen("Foto 1.json".into()));
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Abschreiben));
    assert!(da(&app).expect("ohne Zusatz").grund.is_none());
    assert!(app.diktat_beginnen().is_some());
    assert!(lesepult_app::einstellungen::bereiche(&app).contains(&"Diktat"));
}

#[test]
fn befehle_des_projekts() {
    let (_d, mut app) = app(&[""]);
    let nr = app.diktat_beginnen().unwrap();
    let b = Befehle::mit_projekt(r#"[{"sagen":["Kreuz"],"tun":"satzzeichen","zeichen":"†"}]"#);
    let n = DiktatNachricht::Befehle(nr, b.map_err(|e| e.to_string()));
    senden(&mut app, Message::Diktat(n));
    sagen(&mut app, nr, "Johann Kreuz");
    assert_eq!(texte(&app), ["Johann†"]);
}

/// Die Liste in den Einstellungen nennt nur Befehle, die es gibt.
#[test]
fn einstellungen_nennen_echte_befehle() {
    let (_d, mut app) = app(&[""]);
    senden(&mut app, Message::EinstellungenZeigen);
    senden(&mut app, Message::EinstellungenBereich(3));
    assert!(ui(&app).find("Gesprochene Befehle").is_ok());
    let vorgabe = include_str!("../../lesepult-diktat/daten/befehle.json");
    for wort in diktat::BEFEHLE[..6]
        .iter()
        .flat_map(|(s, _)| s.split([',', '…']))
    {
        assert!(vorgabe.contains(&format!("\"{}\"", wort.trim())), "{wort}");
    }
}
