//! Task 18: Gerüst, Anwendungsleiste, Menüs, Tasten, Datei-Ansicht.

mod gemeinsam;

use gemeinsam::{app_mit_projekt, bild_hash, leere_app, schweben, senden, ui};
use iced::keyboard::{self, Key, Modifiers};
use iced::{Event, Point, event, window};
use lesepult_app::app::{self, Dialog, Menue, Message, Tab, Workspace};
use lesepult_app::menueleiste;
use lesepult_kern::zeilenmodell::FormatArt;

/// Tastendruck an die Tastenverteilung der App, wie ihn `event::listen_with` liefert.
fn druck(key: Key, modifiers: Modifiers, status: event::Status) -> Option<Message> {
    let ereignis = Event::Keyboard(keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: keyboard::key::Physical::Unidentified(
            keyboard::key::NativeCode::Unidentified,
        ),
        location: keyboard::Location::Standard,
        modifiers,
        text: None,
        repeat: false,
    });
    app::taste(ereignis, status, window::Id::unique())
}

/// Strg (Windows, Linux) bzw. Cmd (macOS) + Zeichen.
fn strg(zeichen: &str) -> Option<Message> {
    druck(
        Key::Character(zeichen.into()),
        Modifiers::COMMAND,
        event::Status::Ignored,
    )
}

#[test]
fn neue_app_hat_start() {
    let (_d, app) = leere_app();
    assert_eq!(app.tabs.len(), 1);
    assert!(matches!(app.tabs[0], Tab::Start));
    assert_eq!(app.aktiv, 0);
    assert!(app.projekt().is_none());

    let mut ui = ui(&app);
    for text in [
        "Start",
        "Lesepult",
        "Neues Projekt …",
        "Öffnen …",
        "Zuletzt geöffnet",
        "Datei",
    ] {
        assert!(ui.find(text).is_ok(), "„{text}“ fehlt");
    }
    // Erklärungen nur als Tooltip
    assert!(ui.find("Aus einem Ordner mit Fotos").is_err());
}

#[test]
fn neues_projekt_tooltip_beim_hover() {
    let (_d, app) = leere_app();
    let mut ui = ui(&app);
    let knopf = ui.find("Neues Projekt …").expect("Knopf").bounds();
    let vorher = bild_hash(&mut ui);
    schweben(&mut ui, knopf.center());
    let nachher = bild_hash(&mut ui);
    assert_ne!(vorher, nachher, "Tooltip wird beim Hover gezeichnet");
}

#[test]
fn oeffnen_knopf_sendet_oeffnen() {
    let (_d, app) = leere_app();
    let mut ui = ui(&app);
    ui.click("Öffnen …").expect("Knopf");
    let n: Vec<_> = ui.into_messages().collect();
    assert!(matches!(n.as_slice(), [Message::Oeffnen]), "{n:?}");
}

#[test]
fn workspace_ohne_projekt_aendert_nichts() {
    let (_d, mut app) = leere_app();
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Pruefen));
    assert_eq!(app.tabs.len(), 1);
    assert_eq!(app.aktiv, 0);
    assert!(app.meldung.is_none());
}

#[test]
fn workspaces_namen_und_reihenfolge() {
    let namen: Vec<_> = Workspace::ALLE.iter().map(|w| w.name()).collect();
    assert_eq!(
        namen,
        [
            "Seiten",
            "Abschreiben",
            "Prüfen",
            "Aufbereiten",
            "Eintragen"
        ]
    );
    assert_eq!(Workspace::Seiten.pfad(), gestalt::pfad::RASTER);
    assert_eq!(Workspace::Abschreiben.pfad(), gestalt::pfad::STIFT);
    assert_eq!(Workspace::Pruefen.pfad(), gestalt::pfad::HAKEN);
}

#[test]
fn strg_zahlen_waehlen_workspaces() {
    let (_d, mut app, _) = app_mit_projekt();
    assert_eq!(app.projekt().unwrap().workspace, Workspace::Seiten);
    for (zeichen, ws) in [
        ("2", Workspace::Abschreiben),
        ("3", Workspace::Pruefen),
        ("1", Workspace::Seiten),
    ] {
        let m = strg(zeichen).expect("Kürzel");
        assert!(
            matches!(m, Message::WorkspaceWaehlen(w) if w == ws),
            "{m:?}"
        );
        senden(&mut app, m);
        assert_eq!(app.projekt().unwrap().workspace, ws);
    }
    // ohne Strg/Cmd keine Wahl, und nie, wenn ein Feld den Tastendruck genommen hat
    assert!(
        druck(
            Key::Character("2".into()),
            Modifiers::empty(),
            event::Status::Ignored
        )
        .is_none()
    );
    assert!(
        druck(
            Key::Character("2".into()),
            Modifiers::COMMAND,
            event::Status::Captured
        )
        .is_none()
    );
}

#[test]
fn tastenkuerzel() {
    assert!(matches!(strg("o"), Some(Message::Oeffnen)));
    assert!(matches!(strg("w"), Some(Message::AktivenTabSchliessen)));
    assert!(matches!(strg("z"), Some(Message::Rueckgaengig)));
    assert!(matches!(strg("y"), Some(Message::Wiederholen)));
    assert!(matches!(
        druck(
            Key::Character("z".into()),
            Modifiers::COMMAND | Modifiers::SHIFT,
            event::Status::Ignored
        ),
        Some(Message::Wiederholen)
    ));
    assert!(matches!(strg("s"), Some(Message::JetztSpeichern)));
    assert!(matches!(strg(","), Some(Message::EinstellungenZeigen)));
    assert!(matches!(strg("e"), Some(Message::ExportZeigen)));
    assert!(matches!(strg("l"), Some(Message::NachschlagNeu)));
    assert!(matches!(
        druck(
            Key::Named(keyboard::key::Named::Escape),
            Modifiers::empty(),
            event::Status::Ignored
        ),
        Some(Message::MenueSchliessen)
    ));
}

#[test]
fn esc_schliesst_menue_dann_dialog() {
    let (_d, mut app) = leere_app();
    senden(&mut app, Message::MenueUmschalten(Menue::Bearbeiten));
    assert_eq!(app.menue, Some(Menue::Bearbeiten));
    senden(&mut app, Message::MenueUmschalten(Menue::Bearbeiten));
    assert_eq!(app.menue, None, "zweiter Klick schließt");
    senden(&mut app, Message::MenueUmschalten(Menue::Hilfe));
    senden(&mut app, Message::MenueSchliessen);
    assert_eq!(app.menue, None);

    senden(&mut app, Message::EinstellungenZeigen);
    assert!(matches!(app.dialog, Some(Dialog::Einstellungen)));
    assert!(ui(&app).find("Einstellungen").is_ok());
    senden(&mut app, Message::MenueSchliessen);
    assert!(app.dialog.is_none());
}

#[test]
fn menues_im_fenster_ohne_systemleiste() {
    // In Tests ist die Systemleiste nie eingerichtet: Menüs stehen im Fenster.
    assert!(!menueleiste::aktiv());
    let (_d, mut app) = leere_app();
    let mut s = ui(&app);
    for text in ["Datei", "Bearbeiten", "Ansicht", "Hilfe"] {
        assert!(s.find(text).is_ok(), "„{text}“ fehlt");
    }
    // ohne Systemleiste steht „Einstellungen …“ unter Datei (in der Datei-Ansicht)
    assert!(s.find("Einstellungen …").is_ok());
    s.click("Ansicht").expect("Menü");
    let n: Vec<_> = s.into_messages().collect();
    assert!(
        matches!(n.as_slice(), [Message::MenueUmschalten(Menue::Ansicht)]),
        "{n:?}"
    );
    senden(&mut app, Message::MenueUmschalten(Menue::Ansicht));
    let mut s = ui(&app);
    for text in [
        "Seiten",
        "Abschreiben",
        "Prüfen",
        "Markierungen",
        "Gekoppelt",
        "Einpassen",
    ] {
        assert!(s.find(text).is_ok(), "„{text}“ fehlt im Menü Ansicht");
    }
}

#[test]
fn oeffnen_gewaehlt_falscher_ordner_meldet() {
    let (dir, mut app) = leere_app();
    let leer = dir.path().join("Leer");
    std::fs::create_dir_all(&leer).unwrap();
    senden(&mut app, Message::OeffnenGewaehlt(Some(leer.clone())));
    assert_eq!(app.tabs.len(), 1, "kein Tab");
    let m = app.meldung.as_ref().expect("Meldung");
    assert!(m.fehler);
    assert!(m.text.contains("keine Seiten"), "{}", m.text);
    assert!(app.einstellungen.zuletzt.is_empty());
    assert!(ui(&app).find(m.text.as_str()).is_ok(), "Meldung sichtbar");

    // abgebrochene Auswahl: nichts geschieht
    senden(&mut app, Message::MeldungSchliessen);
    senden(&mut app, Message::OeffnenGewaehlt(None));
    assert!(app.meldung.is_none());
    assert_eq!(app.tabs.len(), 1);
}

/// Regel R12: kaputte `projekt.json` → Fehler mit „Im Ordner zeigen“, kein Tab.
#[test]
fn kaputte_projekt_json_meldet_mit_aktion() {
    let (dir, mut app) = leere_app();
    let ordner = gemeinsam::freies_projekt(dir.path(), "Kaputt");
    std::fs::write(ordner.join("projekt.json"), "{kaputt").unwrap();
    senden(&mut app, Message::OeffnenGewaehlt(Some(ordner.clone())));
    assert_eq!(app.tabs.len(), 1, "kein Tab");
    let m = app.meldung.as_ref().expect("Meldung");
    assert!(m.fehler);
    assert!(m.text.contains("projekt.json nicht lesbar"), "{}", m.text);
    let (titel, aktion) = m.aktion.as_ref().expect("Aktion");
    assert_eq!(titel, "Im Ordner zeigen");
    assert!(
        matches!(aktion, Message::ImOrdnerZeigen(p) if *p == ordner),
        "{aktion:?}"
    );
    // die Aktion steht als Knopf in der Meldung (nicht klicken: startet den Finder)
    assert!(ui(&app).find("Im Ordner zeigen").is_ok());
}

#[test]
fn oeffnen_merkt_zuletzt_und_waehlt_vorhandenen_tab() {
    let (dir, mut app, ordner) = app_mit_projekt();
    let ordner = dunce::canonicalize(&ordner).unwrap();
    assert_eq!(app.aktiv, 1);
    assert!(app.meldung.is_none(), "{:?}", app.meldung);
    assert_eq!(app.einstellungen.zuletzt, vec![ordner.clone()]);
    // gespeichert (im Hintergrund) in der Einstellungsdatei unter tempfile
    let gespeichert =
        lesepult_kern::einstellungen::laden(&dir.path().join("einstellungen.json")).unwrap();
    assert_eq!(gespeichert.zuletzt, vec![ordner.clone()]);

    // zweites Öffnen desselben Ordners wählt den vorhandenen Tab
    senden(&mut app, Message::TabWaehlen(0));
    senden(&mut app, Message::ZuletztOeffnen(ordner.clone()));
    assert_eq!(app.tabs.len(), 2);
    assert_eq!(app.aktiv, 1);
}

#[test]
fn python_projekte_uebernehmen() {
    let (dir, mut app) = leere_app();
    // Programmordner-Attrappe der Python-App; alle Orte ausdrücklich, damit nichts in
    // einer Nextcloud gesucht wird.
    let programm = dir.path().join("programm");
    std::fs::create_dir_all(&programm).unwrap();
    let daten = dir.path().join("Dickert-Abschrift");
    std::fs::create_dir_all(&daten).unwrap();
    let kanonisch = dunce::canonicalize(&daten).unwrap();
    let einstellungen = serde_json::json!({
        "daten": daten,
        "fotos": dir.path().join("Fotos"),
    });
    std::fs::write(
        programm.join("einstellungen.json"),
        serde_json::to_string(&einstellungen).unwrap(),
    )
    .unwrap();
    app.einstellungen.programmordner = Some(programm.clone());

    // der Knopf steht über der Liste, sobald der Programmordner bekannt ist
    let mut s = ui(&app);
    s.click("Aus der Python-App übernehmen").expect("Knopf");
    let n: Vec<_> = s.into_messages().collect();
    assert!(
        matches!(n.as_slice(), [Message::PythonProjekteUebernehmen]),
        "{n:?}"
    );

    senden(&mut app, Message::PythonProjekteUebernehmen);
    assert_eq!(app.einstellungen.zuletzt, vec![kanonisch.clone()]);
    assert!(
        ui(&app).find("Dickert").is_ok(),
        "„Zuletzt geöffnet“ enthält Dickert"
    );
    let gespeichert =
        lesepult_kern::einstellungen::laden(&dir.path().join("einstellungen.json")).unwrap();
    assert_eq!(gespeichert.zuletzt, vec![kanonisch]);
    assert_eq!(gespeichert.programmordner, Some(programm));
}

#[test]
fn titel_mit_projekt() {
    let (_d, app) = leere_app();
    assert_eq!(app.titel(), "Lesepult");
    let (_d, mut app, _) = app_mit_projekt();
    assert_eq!(app.titel(), "Leumundsbuch – Lesepult");
    senden(&mut app, Message::TabWaehlen(0));
    assert_eq!(app.titel(), "Lesepult");
}

/// Das Kreuz im Projekt-Tab schließt den Tab, statt ihn zu wählen.
#[test]
fn tab_kreuz_schliesst() {
    let (_d, mut app, _) = app_mit_projekt();
    senden(&mut app, Message::TabWaehlen(0));
    let mut s = ui(&app);
    let name = s.find("Leumundsbuch").expect("Tab").bounds();
    s.point_at(Point::new(
        name.x + name.width + 8.0 + 8.0,
        name.y + name.height / 2.0,
    ));
    let _ = s.simulate(iced_test::simulator::click());
    let n: Vec<_> = s.into_messages().collect();
    assert!(matches!(n.as_slice(), [Message::TabSchliessen(1)]), "{n:?}");
    senden(&mut app, Message::TabSchliessen(1));
    assert_eq!(app.tabs.len(), 1);
    assert_eq!(app.aktiv, 0);
}

#[test]
fn aktiven_tab_schliessen_laesst_start() {
    let (_d, mut app, _) = app_mit_projekt();
    senden(&mut app, Message::AktivenTabSchliessen);
    assert_eq!(app.tabs.len(), 1);
    senden(&mut app, Message::AktivenTabSchliessen);
    assert_eq!(app.tabs.len(), 1, "der Start-Tab bleibt");
}

#[test]
fn datei_ansicht_ueber_projekt() {
    let (_d, mut app, _) = app_mit_projekt();
    senden(&mut app, Message::DateiAnsicht);
    assert!(app.datei_offen);
    assert!(ui(&app).find("Zurück zu Leumundsbuch").is_ok());
    // Die Projektkarte zeigt den Umfang.
    assert!(ui(&app).find("zu prüfen").is_ok());
    // Esc führt zurück zum Projekt
    senden(&mut app, Message::MenueSchliessen);
    assert!(!app.datei_offen);
    senden(&mut app, Message::DateiAnsicht);
    senden(&mut app, Message::ZurueckZumProjekt);
    assert!(!app.datei_offen);
}

#[test]
fn spaetere_nachrichten_tun_noch_nichts() {
    let (_d, mut app, _) = app_mit_projekt();
    for m in [
        Message::Rueckgaengig,
        Message::Wiederholen,
        Message::JetztSpeichern,
        // „Exportieren …“ öffnet seit Task 33 den Dialog (tests/export.rs).
        // Ohne offene Seite tut „+ Eintrag“ nichts (Task 32, tests/nachschlagen.rs).
        Message::NachschlagNeu,
        Message::SucheFokus,
        Message::MarkenUmschalten,
        // KopplungUmschalten wirkt seit Task 23 (tests/kopplung.rs).
        Message::FotoEinpassen,
        // TastenkuerzelZeigen öffnet seit Task 34 den Dialog (tests/einstellungen.rs).
    ] {
        senden(&mut app, m);
    }
    assert_eq!(app.tabs.len(), 2);
    assert!(app.meldung.is_none());
    assert!(app.dialog.is_none());
}

#[test]
fn jeder_menueeintrag_hat_eine_nachricht() {
    for id in menueleiste::IDS {
        assert!(menueleiste::nachricht(id).is_some(), "{id}");
    }
    assert!(menueleiste::nachricht("gibt-es-nicht").is_none());
    assert!(matches!(
        menueleiste::nachricht("ansicht-abschreiben"),
        Some(Message::WorkspaceWaehlen(Workspace::Abschreiben))
    ));
    assert!(matches!(
        menueleiste::nachricht("einstellungen"),
        Some(Message::EinstellungenZeigen)
    ));
}

#[test]
fn einstellungen_datei_wird_nur_gelesen_wenn_gegeben() {
    let dir = tempfile::tempdir().unwrap();
    let datei = dir.path().join("einstellungen.json");
    std::fs::write(
        &datei,
        r#"{"zuletzt": ["/gibt/es/nicht/Anna"], "frist_s": 7}"#,
    )
    .unwrap();
    let app = app::App::mit_einstellungen(Some(datei.clone()));
    assert_eq!(app.einstellungen.frist_s, 7);
    assert_eq!(app.einstellungen_datei, Some(datei));
    assert!(
        ui(&app).find("Anna").is_ok(),
        "zuletzt geöffnet: Ordnername"
    );
    let ohne = app::App::mit_einstellungen(None);
    assert!(ohne.einstellungen.zuletzt.is_empty());
}

/// Bildschirmfotos zum Vergleich mit dem Entwurf „Start“ (Regel R8: nur von Hand).
/// `cargo test -p lesepult-app --test geruest -- --ignored`; Ausgabe `target/bildschirmfotos/`.
#[test]
#[ignore]
fn bildschirmfotos() {
    use std::borrow::Cow;
    let ordner =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/bildschirmfotos");
    let foto = |app: &app::App, name: &str| {
        let settings = iced::Settings {
            fonts: gestalt::stil::SCHRIFTEN
                .iter()
                .map(|f| Cow::Borrowed(*f))
                .collect(),
            default_font: gestalt::stil::SANS,
            ..Default::default()
        };
        let mut s =
            iced_test::simulator::Simulator::with_size(settings, gemeinsam::FENSTER, app.view());
        let bild = s.snapshot(&iced::Theme::Light).unwrap();
        for e in std::fs::read_dir(&ordner).into_iter().flatten().flatten() {
            if e.file_name().to_string_lossy().starts_with(name) {
                let _ = std::fs::remove_file(e.path());
            }
        }
        assert!(bild.matches_image(ordner.join(name)).unwrap());
    };
    let (_d, app) = leere_app();
    foto(&app, "18-start");
    let (_d, mut app, _) = app_mit_projekt();
    foto(&app, "18-projekt");
    senden(&mut app, Message::MenueUmschalten(Menue::Workspace));
    foto(&app, "18-menue-workspace");
    senden(&mut app, Message::DateiAnsicht);
    foto(&app, "18-datei-im-projekt");
    senden(&mut app, Message::EinstellungenZeigen);
    foto(&app, "18-einstellungen");
    // Task 34: Ansicht, Projekt, Tastenkürzel; Dickert mit den Seiten der Zusätze.
    senden(&mut app, Message::EinstellungenBereich(1));
    foto(&app, "34-einstellungen-ansicht");
    senden(&mut app, Message::EinstellungenBereich(2));
    foto(&app, "34-einstellungen-projekt");
    senden(&mut app, Message::TastenkuerzelZeigen);
    foto(&app, "34-tastenkuerzel");
    let (_d, _a, mut app, _, _) = gemeinsam::app_mit_dickert();
    senden(&mut app, Message::EinstellungenZeigen);
    senden(&mut app, Message::EinstellungenBereich(3));
    foto(&app, "34-einstellungen-bildausschnitte");
    senden(&mut app, Message::EinstellungenBereich(4));
    foto(&app, "34-einstellungen-eintraege");
    // Schriftgröße 20: Liste und Feld beim Bearbeiten.
    senden(&mut app, Message::EinstellungenSchliessen);
    senden(&mut app, Message::SeiteOeffnen("VI/SAM_9001.json".into()));
    senden(
        &mut app,
        Message::Spiegel(lesepult_app::spiegelseite::SpiegelNachricht::Umschalten),
    );
    senden(&mut app, Message::SchriftgroesseGeaendert(20));
    senden(&mut app, Message::Bearbeiten(2));
    foto(&app, "34-schrift-20");
}

/// Regel R34: Cmd/Strg+F gehört im Zeileneditor zu „falsch gelesen“; „Suchen“ ist
/// Cmd/Strg+Umschalt+F, und die Leiste beansprucht Cmd+F ohne Umschalt nicht.
#[test]
fn suchen_ist_umschalt_f() {
    assert!(!menueleiste::von_leiste("f", false));
    assert!(menueleiste::von_leiste("f", true));
    assert!(menueleiste::von_leiste("z", false));
    assert!(menueleiste::von_leiste("z", true));
    assert!(!menueleiste::von_leiste("l", false));
    // Jeder Bereich hat Eintrag und Kürzel in der Leiste.
    for n in 1..=Workspace::ALLE.len() {
        assert!(menueleiste::von_leiste(&n.to_string(), false), "{n}");
    }
    let bereiche = menueleiste::IDS
        .iter()
        .filter(|i| i.starts_with("ansicht-"));
    assert_eq!(bereiche.count(), Workspace::ALLE.len());
    // Seit Task 25: Cmd+F ist „falsch gelesen“ im Zeileneditor (auch ohne Fokus im Feld;
    // ohne offenes Feld wirkt es nicht), nie Suchen.
    assert!(
        matches!(strg("f"), Some(Message::Formatieren(FormatArt::Falsch))),
        "Cmd+F bleibt dem Editor"
    );
    assert!(matches!(
        druck(
            Key::Character("F".into()),
            Modifiers::COMMAND | Modifiers::SHIFT,
            event::Status::Ignored
        ),
        Some(Message::SucheFokus)
    ));
    let (_d, mut app, _) = app_mit_projekt();
    senden(&mut app, Message::MenueUmschalten(Menue::Bearbeiten));
    let k = if cfg!(target_os = "macos") {
        "Cmd+Umschalt+F"
    } else {
        "Strg+Umschalt+F"
    };
    assert!(ui(&app).find(k).is_ok(), "Beschriftung {k}");
}

/// Regel R35: kaputte Einstellungen werden nie überschrieben; die Meldung bleibt.
#[test]
fn kaputte_einstellungen_bleiben_unberuehrt() {
    let dir = tempfile::tempdir().unwrap();
    let datei = dir.path().join("einstellungen.json");
    std::fs::write(&datei, "{kaputt").unwrap();
    let mut app = app::App::mit_einstellungen(Some(datei.clone()));
    assert!(app.einstellungen_fehler.is_some());
    assert!(app.einstellungen.zuletzt.is_empty(), "Vorgaben im Speicher");

    // Öffnen merkt das Projekt im Speicher, schreibt aber nichts
    let ordner = gemeinsam::freies_projekt(dir.path(), "Leumundsbuch");
    senden(&mut app, Message::OeffnenGewaehlt(Some(ordner)));
    assert_eq!(app.tabs.len(), 2);
    senden(&mut app, Message::ZuletztEntfernen(dir.path().join("x")));
    assert_eq!(std::fs::read_to_string(&datei).unwrap(), "{kaputt");

    // die Meldung bleibt, auch nach dem Schließen anderer Meldungen
    senden(&mut app, Message::MeldungSchliessen);
    let mut s = ui(&app);
    let text = app.einstellungen_fehler.clone().unwrap();
    assert!(text.contains("Einstellungen nicht lesbar"), "{text}");
    assert!(s.find(text.as_str()).is_ok(), "Meldung sichtbar");
    assert!(s.find("Im Ordner zeigen").is_ok());

    // auch beim Laden im Hintergrund (App::neu)
    let (_d, mut app) = leere_app();
    senden(
        &mut app,
        Message::EinstellungenGeladen(Err("Einstellungen nicht lesbar: x".into()), false, None),
    );
    assert!(app.einstellungen_fehler.is_some());
    let ordner = gemeinsam::freies_projekt(_d.path(), "Tagebuch");
    senden(&mut app, Message::OeffnenGewaehlt(Some(ordner)));
    assert!(
        !_d.path().join("einstellungen.json").exists(),
        "nichts geschrieben"
    );
}

/// Regel R36: Identität eines Projekts ist der kanonische `daten`-Pfad.
#[test]
fn symlink_oeffnet_dasselbe_projekt() {
    let (dir, mut app) = leere_app();
    let echt = gemeinsam::freies_projekt(dir.path(), "Leumundsbuch");
    let verweis = dir.path().join("Verweis");
    gemeinsam::system::ordner_verknuepfen(&echt, &verweis);
    // ein alter, nicht kanonischer Eintrag in der Liste
    app.einstellungen.zuletzt = vec![verweis.clone()];

    senden(&mut app, Message::OeffnenGewaehlt(Some(verweis.clone())));
    senden(&mut app, Message::TabWaehlen(0));
    senden(&mut app, Message::OeffnenGewaehlt(Some(echt.clone())));
    assert_eq!(app.tabs.len(), 2, "kein zweiter Tab");
    assert_eq!(app.aktiv, 1);
    assert_eq!(
        app.einstellungen.zuletzt,
        vec![dunce::canonicalize(&echt).unwrap()]
    );
    assert_eq!(
        app.projekt().unwrap().projekt.daten,
        dunce::canonicalize(&echt).unwrap()
    );
}

/// Ergebnisse aus dem Hintergrund schließen ein offenes Menü nicht.
#[test]
fn hintergrund_schliesst_menue_nicht() {
    let (_d, mut app) = leere_app();
    senden(&mut app, Message::MenueUmschalten(Menue::Bearbeiten));
    for m in [
        Message::EinstellungenGespeichert(Ok(())),
        Message::OrdnerGezeigt(Ok(())),
        Message::FensterOffen(iced::window::Id::unique()),
        Message::PythonProjekteGelesen {
            uebernehmen: false,
            ergebnis: Ok(None),
        },
    ] {
        let _ = app.update(m);
        assert_eq!(app.menue, Some(Menue::Bearbeiten));
    }
    senden(&mut app, Message::TabWaehlen(0));
    assert_eq!(app.menue, None, "Nutzeraktion schließt");
}

/// Fehlt ein Eintrag aus „Zuletzt geöffnet“: „Aus der Liste entfernen“ statt
/// „Im Ordner zeigen“.
#[test]
fn fehlender_eintrag_aus_liste_entfernen() {
    let (dir, mut app) = leere_app();
    let weg = dir.path().join("gibt-es-nicht");
    app.einstellungen.zuletzt = vec![weg.clone()];
    senden(&mut app, Message::ZuletztOeffnen(weg.clone()));
    assert_eq!(app.tabs.len(), 1);
    let m = app.meldung.as_ref().expect("Meldung");
    assert!(m.fehler);
    let (titel, aktion) = m.aktion.as_ref().expect("Aktion");
    assert_eq!(titel, "Aus der Liste entfernen");
    assert!(matches!(aktion, Message::ZuletztEntfernen(p) if *p == weg));
    let aktion = aktion.clone();
    senden(&mut app, aktion);
    assert!(app.einstellungen.zuletzt.is_empty());
    assert!(app.meldung.is_none());
    let gespeichert =
        lesepult_kern::einstellungen::laden(&dir.path().join("einstellungen.json")).unwrap();
    assert!(gespeichert.zuletzt.is_empty());
    // gewählter Ordner, der fehlt: keine Aktion „Im Ordner zeigen“
    senden(&mut app, Message::OeffnenGewaehlt(Some(weg)));
    assert!(app.meldung.as_ref().unwrap().aktion.is_none());
}

/// Speichern der Einstellungen ist geordnet: die neueste Fassung gewinnt, auch wenn ein
/// älterer Auftrag zuletzt läuft.
#[test]
fn neueste_einstellungen_gewinnen() {
    let (dir, mut app) = leere_app();
    let a = dir.path().join("A");
    let b = dir.path().join("B");
    app.einstellungen.zuletzt = vec![a.clone(), b.clone()];
    let alt = app.update(Message::ZuletztEntfernen(a));
    let neu = app.update(Message::ZuletztEntfernen(b));
    gemeinsam::ausfuehren(&mut app, neu);
    gemeinsam::ausfuehren(&mut app, alt);
    let gespeichert =
        lesepult_kern::einstellungen::laden(&dir.path().join("einstellungen.json")).unwrap();
    assert!(gespeichert.zuletzt.is_empty(), "{:?}", gespeichert.zuletzt);
}

/// Die Python-App antwortet nicht: sichtbare Meldung.
#[test]
fn python_frist_meldet() {
    let (_d, mut app) = leere_app();
    senden(
        &mut app,
        Message::PythonProjekteGelesen {
            uebernehmen: false,
            ergebnis: Err("Die Python-App antwortet nicht.".into()),
        },
    );
    assert!(app.meldung.as_ref().is_some_and(|m| m.fehler));
}

/// Schließen eines anderen Tabs lässt die Datei-Ansicht offen.
#[test]
fn tab_schliessen_laesst_datei_ansicht() {
    let (dir, mut app, _) = app_mit_projekt();
    let zwei = gemeinsam::freies_projekt(dir.path(), "Tagebuch");
    senden(&mut app, Message::OeffnenGewaehlt(Some(zwei)));
    assert_eq!(app.aktiv, 2);
    senden(&mut app, Message::DateiAnsicht);
    senden(&mut app, Message::TabSchliessen(1));
    assert!(app.datei_offen);
    assert_eq!(app.aktiv, 1);
    assert_eq!(app.projekt().unwrap().anzeigename(), "Tagebuch");
}

/// Regel R35: „Aus der Python-App übernehmen“ bei kaputten Einstellungen schreibt nichts.
#[test]
fn python_uebernehmen_bei_kaputten_einstellungen_schreibt_nichts() {
    let dir = tempfile::tempdir().unwrap();
    let datei = dir.path().join("einstellungen.json");
    std::fs::write(&datei, "{kaputt").unwrap();
    let mut app = app::App::mit_einstellungen(Some(datei.clone()));
    assert!(app.einstellungen_fehler.is_some());
    // Programmordner-Attrappe der Python-App mit einem Projekt
    let programm = dir.path().join("programm");
    std::fs::create_dir_all(&programm).unwrap();
    let daten = dir.path().join("Dickert-Abschrift");
    std::fs::create_dir_all(&daten).unwrap();
    std::fs::write(
        programm.join("einstellungen.json"),
        serde_json::to_string(&serde_json::json!({"daten": daten})).unwrap(),
    )
    .unwrap();
    app.einstellungen.programmordner = Some(programm.clone());

    senden(&mut app, Message::PythonProjekteUebernehmen);
    // im Speicher übernommen, aber nichts geschrieben
    assert_eq!(app.einstellungen.zuletzt.len(), 1);
    assert_eq!(std::fs::read_to_string(&datei).unwrap(), "{kaputt");
    let namen: Vec<String> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        !namen.iter().any(|n| n.starts_with('~')),
        "keine Zwischendatei: {namen:?}"
    );
    assert!(app.einstellungen_fehler.is_some(), "Meldung bleibt");
}

/// Ein freies Projekt der Python-App ohne `projekt.json` öffnet sich mit seinen Seiten.
#[test]
fn freies_projekt_ohne_projekt_json_oeffnet_sich() {
    let (dir, mut app) = leere_app();
    let daten = gemeinsam::freies_projekt(dir.path(), "Tagebuch – Abschrift");
    std::fs::remove_file(daten.join("projekt.json")).unwrap();
    let programm = dir.path().join("programm");
    std::fs::create_dir_all(&programm).unwrap();
    let e = serde_json::json!({"projekte": [{"name": "Tagebuch", "daten": daten}]});
    std::fs::write(programm.join("einstellungen.json"), e.to_string()).unwrap();
    app.einstellungen.programmordner = Some(programm);
    senden(&mut app, Message::PythonProjekteUebernehmen);
    senden(&mut app, Message::OeffnenGewaehlt(Some(daten)));
    let tab = app.projekt().expect("offen");
    assert_eq!(tab.projekt.name, "Tagebuch");
    assert_eq!(tab.projekt.muster, lesepult_kern::ort::Muster::Frei);
    assert_eq!(tab.seiten.len(), 1);
}
