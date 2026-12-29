//! Task 28: Zusätze KI-Lesung (Anzeige) und Zeichenkatalog (Glossarzeichen, Grundstufe).
//! Alle Seiten sind erfunden (Dickert-Kopie und freie Projekte unter `tempfile`).

mod gemeinsam;

use gemeinsam::{app_mit_dickert, ausfuehren, leere_app, senden, ui};
use lesepult_app::app::{App, Message};
use lesepult_app::inspektor::{InspektorNachricht as N, InspektorReiter};
use lesepult_app::pruefen::OffeneSeite;
use lesepult_app::zusaetze::kontext::Kontext;
use lesepult_app::zusaetze::{ZusatzNachricht, ki_lesung, zeichenkatalog};
use lesepult_kern::seite::Seite;
use lesepult_kern::zusatz::ZusatzId;
use serde_json::{Value, json};

const SAM_9001: &str = "VI/SAM_9001.json";

fn offen(app: &App) -> &OffeneSeite {
    app.projekt().unwrap().offen.as_ref().expect("Seite offen")
}

fn offen_mut(app: &mut App) -> &mut OffeneSeite {
    app.projekt_mut()
        .unwrap()
        .offen
        .as_mut()
        .expect("Seite offen")
}

fn oeffnen(app: &mut App, rel: &str) {
    senden(app, Message::SeiteOeffnen(rel.into()));
    assert_eq!(offen(app).rel, rel, "{:?}", app.meldung);
}

fn stelle(app: &mut App, i: usize, k: usize) {
    senden(app, Message::ZeileWaehlen(Some(i)));
    senden(app, Message::Inspektor(N::StelleWaehlen(k)));
    assert_eq!(offen(app).stelle, Some(k));
}

fn zeile(app: &App, i: usize) -> Value {
    Value::Object(offen(app).seite.zeile(i).unwrap().clone())
}

fn ki(n: ki_lesung::Nachricht) -> Message {
    Message::Zusatz(ZusatzNachricht::KiLesung(n))
}

fn katalog(n: zeichenkatalog::Nachricht) -> Message {
    Message::Zusatz(ZusatzNachricht::Zeichenkatalog(n))
}

fn glossar() -> Vec<zeichenkatalog::Glossarzeichen> {
    zeichenkatalog::glossar_aus_json(&json!([
        {"id": "kreismarke", "zeichen": "◯", "bedeutung": "Kreismarke", "sicherheit": "sicher"},
        {"id": "s-kind", "name": "Kind", "beschreibung": "Sigel für Kind", "sicherheit": 2}
    ]))
}

/// Glossar im Hintergrund laden, wie beim Öffnen des Projekts.
fn glossar_laden(app: &mut App) {
    let t = app.projekt_mut().unwrap().zusaetze_starten();
    ausfuehren(app, t);
}

/// Freies Projekt `Leumundsbuch` (ohne Zusätze), Seite geöffnet.
fn frei(seite: &Value) -> (tempfile::TempDir, App) {
    let (dir, mut app) = leere_app();
    let ordner = dir.path().join("Leumundsbuch");
    std::fs::create_dir_all(&ordner).unwrap();
    std::fs::write(
        ordner.join("projekt.json"),
        r#"{"muster": "frei", "zusaetze": []}"#,
    )
    .unwrap();
    std::fs::write(ordner.join("DSC1.json"), seite.to_string()).unwrap();
    senden(&mut app, Message::OeffnenGewaehlt(Some(ordner)));
    oeffnen(&mut app, "DSC1.json");
    (dir, app)
}

#[test]
fn schildchen_maschine_pruefer() {
    let u = |v: Value| v.as_object().unwrap().clone();
    assert_eq!(ki_lesung::schildchen(&u(json!({}))), ["Maschine"]);
    assert_eq!(
        ki_lesung::schildchen(&u(json!({"pruefer": true}))),
        ["Maschine", "Prüfer"]
    );
    assert_eq!(
        ki_lesung::schildchen(&u(json!({"pruefer": true, "maschine": false}))),
        ["Prüfer"]
    );

    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    stelle(&mut app, 2, 0);
    {
        let mut v = ui(&app);
        assert!(v.find("Maschine").is_ok(), "Schildchen Maschine");
        assert!(v.find("Prüfer").is_err());
        assert!(v.find("Begründung der Maschine").is_ok());
        for tipp in ki_lesung::TIPPS.iter().chain([
            &zeichenkatalog::GLOSSAR_INFO_LEER,
            &zeichenkatalog::FELD_TIPP,
        ]) {
            assert!(v.find(tipp.t()).is_err(), "nur Tooltip: {}", tipp.t());
        }
    }
    // Stelle des Prüfers (`maschine: false`): nur „Prüfer“.
    stelle(&mut app, 3, 0);
    {
        let mut v = ui(&app);
        assert!(v.find("Prüfer").is_ok());
        assert!(v.find("Maschine").is_err());
    }
}

#[test]
fn grund_bearbeiten_ein_schritt_und_kurzschrift_verdeckt() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    stelle(&mut app, 2, 0);
    senden(&mut app, ki(ki_lesung::Nachricht::GrundUmschalten));
    {
        let mut v = ui(&app);
        assert!(
            v.find("Schleife mit Querstrich, nicht Kreis").is_ok(),
            "Begründung aufgeklappt"
        );
    }
    senden(
        &mut app,
        ki(ki_lesung::Nachricht::GrundGeaendert(
            "Kreis, nicht Schleife".into(),
        )),
    );
    assert_eq!(
        zeile(&app, 2)["unsicher"][0]["grund"],
        json!("Kreis, nicht Schleife")
    );
    assert!(offen(&app).geaendert);
    // Leer wird wie in der Web-App `null`.
    senden(
        &mut app,
        ki(ki_lesung::Nachricht::GrundGeaendert(String::new())),
    );
    assert_eq!(zeile(&app, 2)["unsicher"][0]["grund"], Value::Null);
    // Ein Rückgängig-Schritt für das ganze Tippen.
    senden(&mut app, Message::Rueckgaengig);
    assert_eq!(
        zeile(&app, 2)["unsicher"][0]["grund"],
        json!("Schleife mit Querstrich, nicht Kreis")
    );

    // Kurzschrift-Stelle (Zeile 4, zweite Stelle): nur der Hinweis, nie Lesung oder Grund.
    stelle(&mut app, 3, 1);
    {
        let mut v = ui(&app);
        assert!(v.find("Kurzschrift-Stelle").is_ok());
        assert!(
            v.find("Kurzschrift, Hochstellung").is_err(),
            "Grund bleibt verdeckt"
        );
        assert!(v.find("Ehefrau").is_err(), "keine Maschinenlesung");
        assert!(v.find("Begründung der Maschine").is_err());
    }
    let vorher = zeile(&app, 3);
    senden(
        &mut app,
        ki(ki_lesung::Nachricht::GrundGeaendert("Ehemann".into())),
    );
    assert_eq!(zeile(&app, 3), vorher, "bei Kurzschrift ändert sich nichts");
}

#[test]
fn fremdlesung_im_notiz_reiter() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    senden(&mut app, Message::ZeileWaehlen(Some(2)));
    senden(
        &mut app,
        Message::Inspektor(N::Reiter(InspektorReiter::Zeile)),
    );
    {
        // R93: Zeile 3 hat Kurzschrift (`⟨Kind⟩`): die Fremdlesung bleibt verborgen.
        let mut v = ui(&app);
        assert!(v.find("Transkribus Beispiel").is_err(), "Quelle");
        assert!(
            v.find("unehel. Kind der ledig Anna Muster").is_err(),
            "Text"
        );
    }
    // Ohne Kurzschrift wird sie gezeigt.
    if let Some(z) = offen_mut(&mut app).seite.zeile_mut(2) {
        z.insert(
            "text".into(),
            json!("[?unehel.] Kind der [^ledig.^] Anna Muster"),
        );
    }
    offen_mut(&mut app).revision += 1;
    {
        let mut v = ui(&app);
        assert!(v.find("Transkribus Beispiel").is_ok(), "Quelle");
        assert!(v.find("unehel. Kind der ledig Anna Muster").is_ok(), "Text");
        assert!(v.find(ki_lesung::FREMD_TIPP.t()).is_err(), "nur Tooltip");
    }
    assert_eq!(
        ki_lesung::FREMD_TIPP.t(),
        "Maschinelle Lesung des ganzen Zeilenbilds – nur ein Hinweis"
    );
    // Zeile ohne Fremdlesung: nichts.
    senden(&mut app, Message::ZeileWaehlen(Some(5)));
    assert!(ui(&app).find("Transkribus Beispiel").is_err());
}

#[test]
fn naechste_maschine_ueberspringt_pruefer_stellen() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    stelle(&mut app, 2, 0);
    // Zeile 3 hat nur eine Stelle des Prüfers (`maschine: false`) und Kurzschrift.
    senden(&mut app, ki(ki_lesung::Nachricht::NaechsteMaschine));
    assert_eq!(
        (offen(&app).auswahl, offen(&app).stelle),
        (Some(5), Some(0))
    );
    // Rundum.
    senden(&mut app, ki(ki_lesung::Nachricht::NaechsteMaschine));
    assert_eq!(
        (offen(&app).auswahl, offen(&app).stelle),
        (Some(2), Some(0))
    );
    // Werkzeug in Prüfen vorhanden.
    let t = app.projekt().unwrap();
    let k = Kontext {
        projekt: &t.projekt,
        seite: t.offen.as_ref(),
        workspace: t.workspace,
    };
    let w = lesepult_app::zusaetze::werkzeuge_fuer(&t.zusaetze, &k);
    assert!(w.iter().any(|w| w.name == "Nächste Maschinen-Stelle"));
}

#[test]
fn glossarzeichen_setzen() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    glossar_laden(&mut app);
    senden(
        &mut app,
        katalog(zeichenkatalog::Nachricht::GlossarGeladen(Ok(glossar()))),
    );
    stelle(&mut app, 3, 0);
    {
        let mut v = ui(&app);
        assert!(v.find("Glossarzeichen").is_ok());
    }
    senden(
        &mut app,
        katalog(zeichenkatalog::Nachricht::ZeichenGewaehlt("s-kind".into())),
    );
    assert_eq!(zeile(&app, 3)["unsicher"][0]["zeichen"], json!("s-kind"));
    // Unbekannte Eingaben (halb getippt) ändern nichts.
    senden(
        &mut app,
        katalog(zeichenkatalog::Nachricht::ZeichenGewaehlt("s-ki".into())),
    );
    assert_eq!(zeile(&app, 3)["unsicher"][0]["zeichen"], json!("s-kind"));
    // Ein Rückgängig-Schritt.
    senden(&mut app, Message::Rueckgaengig);
    assert_eq!(zeile(&app, 3)["unsicher"][0]["zeichen"], Value::Null);
    // Leer löscht (null wie die Web-App).
    senden(
        &mut app,
        katalog(zeichenkatalog::Nachricht::ZeichenGewaehlt(
            "kreismarke".into(),
        )),
    );
    senden(
        &mut app,
        katalog(zeichenkatalog::Nachricht::ZeichenEntfernen),
    );
    assert_eq!(zeile(&app, 3)["unsicher"][0]["zeichen"], Value::Null);
    // Unbekannte Felder der Stelle bleiben.
    assert_eq!(zeile(&app, 3)["unsicher"][0]["pruefer"], json!(true));
    // Kurzschrift-Stelle (R80): Feld da, Wahl setzt `zeichen` in einem Schritt, keine Lesung.
    stelle(&mut app, 3, 1);
    {
        let mut v = ui(&app);
        assert!(v.find("Glossarzeichen").is_ok());
        assert!(v.find("Kurzschrift, Hochstellung").is_err());
        assert!(v.find("Ehefrau").is_err());
    }
    senden(
        &mut app,
        katalog(zeichenkatalog::Nachricht::ZeichenGewaehlt("s-kind".into())),
    );
    assert_eq!(zeile(&app, 3)["unsicher"][1]["zeichen"], json!("s-kind"));
    assert_eq!(
        zeile(&app, 3)["unsicher"][1]["grund"],
        json!("Kurzschrift, Hochstellung")
    );
    senden(&mut app, Message::Rueckgaengig);
    assert_eq!(zeile(&app, 3)["unsicher"][1]["zeichen"], Value::Null);
}

/// R80: Unbekannte gespeicherte id steht roh da; Tippen im Feld ändert nichts.
#[test]
fn unbekannte_id_roh_und_tippen_aendert_nichts() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    glossar_laden(&mut app);
    senden(
        &mut app,
        katalog(zeichenkatalog::Nachricht::GlossarGeladen(Ok(
            zeichenkatalog::glossar_aus_json(&json!([
                {"id": "s", "name": "S"}, {"id": "s-kind", "name": "Kind"}
            ])),
        ))),
    );
    // Zeile 3 (Index 2) hat „kreismarke“, das hier nicht im Glossar steht.
    stelle(&mut app, 2, 0);
    assert!(ui(&app).find("kreismarke").is_ok(), "roh, nicht leer");
    // Halb Getipptes („s“ passt auf „s“ und „s-kind“) ändert nichts.
    for t in ["s-", "  "] {
        senden(
            &mut app,
            katalog(zeichenkatalog::Nachricht::ZeichenGewaehlt(t.into())),
        );
    }
    assert_eq!(
        zeile(&app, 2)["unsicher"][0]["zeichen"],
        json!("kreismarke")
    );
    // Löschen nur ausdrücklich („entfernen“).
    assert!(ui(&app).find("entfernen").is_ok());
    senden(
        &mut app,
        katalog(zeichenkatalog::Nachricht::ZeichenEntfernen),
    );
    assert_eq!(zeile(&app, 2)["unsicher"][0]["zeichen"], Value::Null);
}

#[test]
fn glossar_laedt_im_hintergrund_und_liefert_nachschlagen() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    glossar_laden(&mut app);
    let t = app.projekt().unwrap();
    let k = Kontext {
        projekt: &t.projekt,
        seite: t.offen.as_ref(),
        workspace: t.workspace,
    };
    let z = t
        .zusaetze
        .iter()
        .find(|z| z.id() == ZusatzId::Zeichenkatalog)
        .unwrap();
    let n = z.nachschlagen(
        &k,
        &lesepult_app::zusaetze::NachschlagQuelle {
            bestand: &[],
            schreiber: &[],
        },
    );
    assert_eq!(n.len(), 1);
    assert_eq!(n[0].0, lesepult_kern::nachschlagen::Ebene::Projekt);
    let stichwoerter: Vec<&str> = n[0].1.iter().map(|e| e.stichwort.as_str()).collect();
    assert_eq!(stichwoerter, ["Kreismarke", "Kind"]);
    assert!(n[0].1.iter().all(|e| e.art == "zeichen"));
}

#[test]
fn glossar_fehlt_kein_absturz() {
    let (_d, daten, arbeit) = gemeinsam::dickert();
    std::fs::remove_file(daten.join("glossar.json")).unwrap();
    let (_a, mut app) = leere_app();
    app.projekt_laden_sofort(&daten, &arbeit);
    oeffnen(&mut app, SAM_9001);
    app.meldung = None; // (die fehlende Arbeitskopie des Fotos ist hier nicht das Thema)
    glossar_laden(&mut app);
    assert!(app.meldung.is_none(), "keine Meldung: {:?}", app.meldung);
    stelle(&mut app, 3, 0);
    {
        let mut v = ui(&app);
        assert!(v.find("Glossarzeichen").is_ok(), "Feld bleibt, ist leer");
        assert!(v.find("Glossar nicht gelesen").is_err());
    }
    assert!(!daten.join("glossar.json").exists(), "nichts angelegt");

    // Kaputte Datei: sichtbar im Abschnitt, keine Fehler-Meldung, Seite unverändert.
    std::fs::write(daten.join("glossar.json"), "{kaputt").unwrap();
    glossar_laden(&mut app);
    assert!(app.meldung.is_none());
    let mut v = ui(&app);
    assert!(v.find("Erneut versuchen").is_ok());
    assert!(!offen(&app).geaendert);
}

#[test]
fn ohne_zusatz_keine_abschnitte() {
    let (_d, mut app) = frei(
        &json!({"zeilen": [{"n": 1, "y": 0.1, "text": "Anna [?Muster]",
        "fremdlesungen": [{"quelle": "Modell", "text": "Anna Muster"}],
        "unsicher": [{"stelle": "[?Muster]", "x": 0.3, "lesarten": ["Muster"],
                      "zeichen": "s-kind", "grund": "u oder n"}]}]}),
    );
    senden(&mut app, Message::ZeileWaehlen(Some(0)));
    {
        let mut v = ui(&app);
        assert!(v.find("Maschine").is_err());
        assert!(v.find("Glossarzeichen").is_err());
        assert!(v.find("Begründung der Maschine").is_err());
    }
    senden(
        &mut app,
        Message::Inspektor(N::Reiter(InspektorReiter::Zeile)),
    );
    assert!(ui(&app).find("Modell").is_err());
    // Nachrichten an ausgeschaltete Zusätze ändern nichts; die Felder bleiben erhalten.
    let vorher = zeile(&app, 0);
    senden(
        &mut app,
        ki(ki_lesung::Nachricht::GrundGeaendert("x".into())),
    );
    senden(
        &mut app,
        katalog(zeichenkatalog::Nachricht::ZeichenGewaehlt("s-kind".into())),
    );
    assert_eq!(zeile(&app, 0), vorher);
    assert_eq!(vorher["fremdlesungen"][0]["quelle"], json!("Modell"));
}

#[test]
fn vorkommen_mit_gleichem_zeichen() {
    let seite = |u: Value| {
        Seite::aus_bytes(
            json!({"bild": "x.jpg", "zeilen": [{"n": 1, "y": 0.1, "text": "A [?b]", "unsicher": u}]})
                .to_string()
                .as_bytes(),
        )
        .unwrap()
    };
    let bestand = vec![
        (
            "VI/A.json".to_string(),
            seite(json!([{"stelle": "[?b]", "zeichen": "s-kind", "lesarten": []}])),
        ),
        (
            "VI/B.json".to_string(),
            seite(json!([{"stelle": "[?c]", "zeichen": "s-kind", "lesarten": []}])),
        ),
        (
            "VI/C.json".to_string(),
            seite(json!([{"stelle": "[?d]", "zeichen": "kreismarke", "lesarten": []}])),
        ),
        (
            // Kurzschrift zählt mit (R80).
            "VI/D.json".to_string(),
            seite(
                json!([{"stelle": "[?⟨x⟩]", "zeichen": "s-kind", "grund": "Kurzschrift Hochstellung"}]),
            ),
        ),
    ];
    let v = zeichenkatalog::vorkommen(&bestand, None, Some("s-kind"), 50);
    let pfade: Vec<&str> = v.iter().map(|f| f.pfad.as_str()).collect();
    assert_eq!(pfade, ["VI/A.json", "VI/B.json", "VI/D.json"]);
    assert!(
        v.iter().all(|f| !f.gleich),
        "gleiche Stelle nur über den Text"
    );
    // Beides: Text und Zeichen.
    let v = zeichenkatalog::vorkommen(&bestand, Some("[?d]"), Some("s-kind"), 50);
    assert_eq!(v.len(), 4);
    // Ohne Zeichen und ohne Text nichts.
    assert!(zeichenkatalog::vorkommen(&bestand, None, None, 50).is_empty());
}

/// R80 Punkt 3 über den echten Eingabeweg: Tippen im Feld („s“ ist selbst eine id) ändert
/// `zeichen` nicht und macht keinen Rückgängig-Schritt; erst die Wahl setzt es.
#[test]
fn tippen_im_feld_aendert_nichts_erst_die_wahl() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    senden(
        &mut app,
        katalog(zeichenkatalog::Nachricht::GlossarGeladen(Ok(
            zeichenkatalog::glossar_aus_json(&json!([
                {"id": "s", "name": "S"}, {"id": "s-kind", "name": "Kind"}
            ])),
        ))),
    );
    stelle(&mut app, 3, 0);
    app.meldung = None;
    let nachrichten: Vec<Message> = {
        let mut u = ui(&app);
        // Das Suchfeld liegt unter der Überschrift „Glossarzeichen“ (die combo_box zeigt ihr
        // Eingabefeld nicht den Auswahloperationen); ein Klick dorthin gibt ihm den Fokus.
        let b = u.find("Glossarzeichen").expect("Überschrift").bounds();
        u.point_at(iced::Point::new(b.x + 20.0, b.y + b.height + 14.0));
        u.simulate(iced_test::simulator::click());
        u.typewrite("s");
        u.into_messages().collect()
    };
    assert!(
        nachrichten.iter().all(|m| !matches!(m, Message::Zusatz(_))),
        "Tippen sendet keine Zusatz-Nachricht: {nachrichten:?}"
    );
    for m in nachrichten {
        senden(&mut app, m);
    }
    assert_eq!(zeile(&app, 3)["unsicher"][0]["zeichen"], Value::Null);
    assert!(!offen(&app).geaendert, "kein Schritt, nichts geändert");
    // Die ausdrückliche Wahl setzt es.
    senden(
        &mut app,
        katalog(zeichenkatalog::Nachricht::ZeichenGewaehlt("s-kind".into())),
    );
    assert_eq!(zeile(&app, 3)["unsicher"][0]["zeichen"], json!("s-kind"));
}

/// Schluss-Review D-I3/F-I1: Das gelesene Glossar kommt mit der Id seines Tabs zurück
/// (nie im gerade aktiven Tab, keine Nutzeraktion, R81).
#[test]
fn glossar_kommt_mit_tab_id() {
    use iced::futures::StreamExt;
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    let tab = app.projekt().unwrap().id;
    let t = app.projekt_mut().unwrap().zusaetze_starten();
    let strom = iced_runtime::task::into_stream(t).expect("Glossar wird gelesen");
    let mut gesehen = 0;
    for a in iced::futures::executor::block_on(strom.collect::<Vec<_>>()) {
        if let iced_runtime::Action::Output(m) = a {
            match m {
                Message::ZusatzVon { tab: t, n } => {
                    assert_eq!(t, tab);
                    assert!(matches!(
                        n,
                        ZusatzNachricht::Zeichenkatalog(zeichenkatalog::Nachricht::GlossarGeladen(
                            _
                        ))
                    ));
                    gesehen += 1;
                }
                m => panic!("ohne Tab: {m:?}"),
            }
        }
    }
    assert_eq!(gesehen, 1);
}

/// Schluss-Review F-I2: „Nächste Maschinen-Stelle“ steht in der Werkzeugleiste und wirkt.
#[test]
fn naechste_maschine_aus_der_werkzeugleiste() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    stelle(&mut app, 2, 0);
    let klick = {
        let mut u = ui(&app);
        u.click(lesepult_app::band::knopf_id("Nächste Maschinen-Stelle"))
            .expect("in der Werkzeugleiste");
        u.into_messages().collect::<Vec<_>>()
    };
    assert!(!klick.is_empty());
    for m in klick {
        senden(&mut app, m);
    }
    assert_eq!(
        (offen(&app).auswahl, offen(&app).stelle),
        (Some(5), Some(0))
    );
}
