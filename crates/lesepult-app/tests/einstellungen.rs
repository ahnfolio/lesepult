//! Task 34: Einstellungen-Fenster mit den Seiten der Zusätze, Hilfe › Tastenkürzel.
//!
//! Jede App hat ihre Einstellungsdatei unter `tempfile` (nie die echte).

mod gemeinsam;

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use gemeinsam::{app_mit_dickert, app_mit_projekt, leere_app, senden, ui};
use iced::keyboard::{self, Key, Modifiers, key::Named};
use iced::{Event, event, window};
use lesepult_app::app::{self, App, Dialog, Message, Tab};
use lesepult_app::{editor, einstellungen as fenster, hilfe, menueleiste, spiegelseite};
use lesepult_kern::einstellungen::laden;

/// Tastendruck wie vom System: `key` ohne, `modified_key` mit Umschalt.
fn ereignis(key: Key, modified_key: Key, modifiers: Modifiers) -> Event {
    Event::Keyboard(keyboard::Event::KeyPressed {
        key,
        modified_key,
        physical_key: keyboard::key::Physical::Unidentified(
            keyboard::key::NativeCode::Unidentified,
        ),
        location: keyboard::Location::Standard,
        modifiers,
        text: None,
        repeat: false,
    })
}

/// Tastendruck: `modified_key` ist bei Buchstaben mit Umschalt der große Buchstabe.
fn druck(key: Key, modifiers: Modifiers) -> Option<Message> {
    let modified = match key.as_ref() {
        Key::Character(c) if modifiers.shift() && c.chars().all(char::is_alphabetic) => {
            Key::Character(c.to_uppercase().into())
        }
        _ => key.clone(),
    };
    app::taste(
        ereignis(key, modified, modifiers),
        event::Status::Ignored,
        window::Id::unique(),
    )
}

fn gespeichert(app: &App) -> lesepult_kern::einstellungen::AppEinstellungen {
    laden(app.einstellungen_datei.as_deref().unwrap()).unwrap()
}

#[test]
fn strg_komma_oeffnet() {
    let (_d, mut app) = leere_app();
    let m = druck(Key::Character(",".into()), Modifiers::COMMAND);
    assert!(matches!(m, Some(Message::EinstellungenZeigen)), "{m:?}");
    // macOS: Lesepult › Einstellungen … (Cmd+,)
    assert!(matches!(
        menueleiste::nachricht("einstellungen"),
        Some(Message::EinstellungenZeigen)
    ));
    senden(&mut app, m.unwrap());
    assert!(matches!(app.dialog, Some(Dialog::Einstellungen)));
    let mut s = ui(&app);
    for t in [
        "Einstellungen",
        "Allgemein",
        "Ansicht",
        "Projekt",
        "Python-App",
        "Projekte aus der Python-App übernehmen",
        "Arbeitsordner",
        "Nachschlagewerk (alle Projekte)",
        "Frist für den Speicherort",
        "Schließen",
    ] {
        assert!(s.find(t).is_ok(), "„{t}“ fehlt");
    }
    // Kein OK-Knopf: Änderungen gelten sofort.
    assert!(s.find("OK").is_err());
    // („Ansicht“ steht auch im Menü des Fensters, „Projekt“ nur hier.)
    s.click("Projekt").expect("Bereich");
    let n: Vec<_> = s.into_messages().collect();
    assert!(
        matches!(n.as_slice(), [Message::EinstellungenBereich(2)]),
        "{n:?}"
    );
    senden(&mut app, Message::EinstellungenBereich(2));
    assert!(ui(&app).find("Kein Projekt geöffnet.").is_ok());
    senden(&mut app, Message::EinstellungenBereich(1));
    {
        let mut s = ui(&app);
        for t in [
            "Schriftgröße der Abschrift",
            "Markierungen im Foto",
            "Foto und Abschrift gekoppelt",
        ] {
            assert!(s.find(t).is_ok(), "„{t}“ fehlt");
        }
    }
    senden(&mut app, Message::EinstellungenSchliessen);
    assert!(app.dialog.is_none());
}

#[test]
fn frist_wird_gespeichert() {
    let (_d, mut app, _ordner) = app_mit_projekt();
    senden(&mut app, Message::EinstellungenZeigen);
    senden(&mut app, Message::FristGeaendert("45".into()));
    assert_eq!(app.einstellungen.frist_s, 45);
    assert_eq!(gespeichert(&app).frist_s, 45, "sofort gespeichert");
    // Sofort wirksam, auch im offenen Projekt.
    let Tab::Projekt(t) = &app.tabs[1] else {
        panic!("Projekt-Tab");
    };
    assert_eq!(t.frist, Duration::from_secs(45));
    assert!(app.einstellungen_fenster.frist_fehler.is_none());

    // Ansicht: ebenso sofort gespeichert.
    senden(&mut app, Message::SchriftgroesseGeaendert(18));
    senden(&mut app, Message::MarkenStandard(false));
    senden(&mut app, Message::KopplungStandard(false));
    let e = gespeichert(&app);
    assert_eq!(e.schriftgroesse, 18);
    assert!(!e.marken);
    assert!(!e.gekoppelt);
    // Außerhalb 13–20 bleibt die Schriftgröße.
    senden(&mut app, Message::SchriftgroesseGeaendert(40));
    assert_eq!(app.einstellungen.schriftgroesse, 18);

    // Programmordner gewählt: gemerkt und gespeichert; abgebrochen: nichts.
    let programm = _d.path().join("programm");
    std::fs::create_dir_all(&programm).unwrap();
    senden(&mut app, Message::ProgrammordnerGewaehlt(None));
    assert_eq!(gespeichert(&app).programmordner, None);
    senden(
        &mut app,
        Message::ProgrammordnerGewaehlt(Some(programm.clone())),
    );
    assert_eq!(app.einstellungen.programmordner, Some(programm.clone()));
    assert_eq!(gespeichert(&app).programmordner, Some(programm));
}

#[test]
fn ungueltige_frist_abgelehnt() {
    let (_d, mut app) = leere_app();
    senden(&mut app, Message::EinstellungenZeigen);
    let datei = app.einstellungen_datei.clone().unwrap();
    for falsch in ["abc", "", "0", "-3", "2.5", "601", "99999999999999999999"] {
        senden(&mut app, Message::FristGeaendert(falsch.into()));
        assert_eq!(app.einstellungen.frist_s, 20, "„{falsch}“ abgelehnt");
        assert!(!datei.exists(), "„{falsch}“ nicht gespeichert");
        // Sichtbar abgelehnt, die Eingabe bleibt stehen.
        assert_eq!(app.einstellungen_fenster.frist_eingabe, falsch);
        let fehler = app.einstellungen_fenster.frist_fehler.clone();
        assert_eq!(fehler.as_deref(), Some(fenster::FRIST_UNGUELTIG.t()));
        assert!(
            ui(&app).find(fenster::FRIST_UNGUELTIG.t()).is_ok(),
            "Fehler sichtbar"
        );
    }
    // Grenzen gelten noch.
    senden(&mut app, Message::FristGeaendert(" 600 ".into()));
    assert_eq!(app.einstellungen.frist_s, 600);
    senden(&mut app, Message::FristGeaendert("1".into()));
    assert_eq!(app.einstellungen.frist_s, 1);
    assert!(app.einstellungen_fenster.frist_fehler.is_none());
    assert!(ui(&app).find(fenster::FRIST_UNGUELTIG.t()).is_err());
    assert_eq!(gespeichert(&app).frist_s, 1);
}

#[test]
fn zusatzseiten_im_fenster() {
    let (_d, _a, mut app, _daten, _arbeit) = app_mit_dickert();
    senden(&mut app, Message::EinstellungenZeigen);
    assert_eq!(
        fenster::bereiche(&app),
        [
            "Allgemein",
            "Ansicht",
            "Projekt",
            "Bildausschnitte",
            "Einträge",
            "Diktat"
        ]
    );
    // Projekt: die Zusätze als Schalter, nur Anzeige. Das Diktat steht
    // nur links, nicht noch einmal als Schalter.
    senden(&mut app, Message::EinstellungenBereich(2));
    {
        let mut s = ui(&app);
        for t in ["KI-Lesung", "Zeichenkatalog"] {
            assert!(s.find(t).is_ok(), "„{t}“ fehlt");
        }
        s.click("Zeichenkatalog").ok();
        assert_eq!(s.into_messages().count(), 0, "nur Anzeige");
    }
    // Bildausschnitte: die Arten.
    senden(&mut app, Message::EinstellungenBereich(3));
    assert!(ui(&app).find("Kurzschrift-Wortbild").is_ok());
    // Einträge: die Arten und der Weg zum Fenster.
    senden(&mut app, Message::EinstellungenBereich(4));
    for t in ["Eintragsarten", "Taufe", "Buchbeschreibung", "Bearbeiten …"] {
        assert!(ui(&app).find(t).is_ok(), "„{t}“ fehlt");
    }
    // Ein freies Projekt ohne Zusätze hat die drei Bereiche des Kerns und das Diktat.
    let (_d2, mut frei, _o) = app_mit_projekt();
    senden(&mut frei, Message::EinstellungenZeigen);
    assert_eq!(
        fenster::bereiche(&frei),
        ["Allgemein", "Ansicht", "Projekt", "Diktat"]
    );
    // Ein Bereich, den es (nicht mehr) gibt, zeigt „Allgemein“.
    senden(&mut frei, Message::EinstellungenBereich(4));
    assert!(ui(&frei).find("Python-App").is_ok());
}

// ---------- Tastenkürzel ----------

/// Zeichen, die probiert werden (ohne und mit Umschalt, Strg/Cmd, Alt).
/// (`key` ist die Taste ohne Umschalt, Buchstaben also klein.)
const ZEICHEN: &str = "abcdefghijklmnopqrstuvwxyz0123456789+-=/,.;:#*?!<>'\"()[]{}&%$§^~`\\|@_";

const BENANNT: [Named; 17] = [
    Named::ArrowUp,
    Named::ArrowDown,
    Named::ArrowLeft,
    Named::ArrowRight,
    Named::PageUp,
    Named::PageDown,
    Named::Enter,
    Named::Escape,
    Named::Delete,
    Named::Backspace,
    Named::Tab,
    Named::Home,
    Named::End,
    Named::Space,
    Named::Insert,
    Named::F1,
    Named::F2,
];

fn umschaltungen() -> [Modifiers; 7] {
    [
        Modifiers::empty(),
        Modifiers::SHIFT,
        Modifiers::COMMAND,
        Modifiers::COMMAND | Modifiers::SHIFT,
        Modifiers::ALT,
        Modifiers::ALT | Modifiers::SHIFT,
        Modifiers::COMMAND | Modifiers::ALT,
    ]
}

/// Schreibweise einer Taste wie in `hilfe::KUERZEL`.
fn bezeichnung(key: &Key, m: Modifiers) -> String {
    let mut s = String::new();
    let befehl = m.command();
    if befehl {
        s.push_str(if cfg!(target_os = "macos") {
            "Cmd+"
        } else {
            "Strg+"
        });
    }
    if m.alt() {
        s.push_str("Alt+");
    }
    match key {
        Key::Character(c) => {
            if befehl || m.alt() {
                if m.shift() {
                    s.push_str("Umschalt+");
                }
                s.push_str(&c.to_uppercase());
            } else if c.as_str() == "-" {
                s.push('−');
            } else if m.shift() && c.chars().all(char::is_alphabetic) {
                s.push_str(&c.to_uppercase());
            } else {
                s.push_str(c);
            }
        }
        Key::Named(n) => {
            if m.shift() {
                s.push_str("Umschalt+");
            }
            s.push_str(match n {
                Named::ArrowUp => "↑",
                Named::ArrowDown => "↓",
                Named::ArrowRight => "→",
                Named::PageUp => "Bild↑",
                Named::PageDown => "Bild↓",
                Named::Enter => "Enter",
                Named::Escape => "Esc",
                Named::Delete => "Entf",
                Named::Backspace => "⌫",
                Named::Tab => "Tab",
                Named::F2 => "F2",
                _ => "?",
            });
        }
        _ => s.push('?'),
    }
    s
}

/// Alle Tasten, die ein Verteiler belegt: Bezeichnung → Wirkung. Eine Umschaltung, die
/// an der Wirkung nichts ändert (Umschalt+1 wie 1), zählt nicht als eigenes Kürzel.
fn belegt(verteiler: impl Fn(&Key, Modifiers) -> Option<String>) -> BTreeMap<String, String> {
    let mut tasten: Vec<Key> = ZEICHEN
        .chars()
        .map(|c| Key::Character(c.to_string().into()))
        .collect();
    tasten.extend(BENANNT.iter().map(|n| Key::Named(*n)));
    let mut aus = BTreeMap::new();
    for key in &tasten {
        for m in umschaltungen() {
            let Some(wirkung) = verteiler(key, m) else {
                continue;
            };
            let schon = umschaltungen().into_iter().any(|weniger| {
                weniger != m
                    && m.contains(weniger)
                    && verteiler(key, weniger) == Some(wirkung.clone())
            });
            if !schon {
                aus.insert(bezeichnung(key, m), wirkung);
            }
        }
    }
    aus
}

#[test]
fn tastenkuerzel_vollstaendig() {
    // Die echten Verteiler: App, das Feld der Zeile, die Spiegelseite.
    let app_tasten = belegt(|k, m| druck(k.clone(), m).map(|n| format!("{n:?}")));
    let feld_tasten = belegt(|k, m| editor::feldtaste(k, m).map(|n| format!("{n:?}")));
    let spiegel_tasten =
        belegt(|k, m| spiegelseite::befehl_nimmt(k, m).then(|| "Spiegelseite".to_string()));
    assert!(app_tasten.len() > 25, "{app_tasten:?}");

    let dokumentiert: BTreeSet<&str> = hilfe::KUERZEL
        .iter()
        .flat_map(|(t, _)| t.t().split(hilfe::ODER.t()))
        .collect();
    let mut alle = BTreeSet::new();
    for (wer, tasten) in [
        ("App", &app_tasten),
        ("Feld", &feld_tasten),
        ("Spiegelseite", &spiegel_tasten),
    ] {
        for (taste, wirkung) in tasten {
            assert!(
                dokumentiert.contains(taste.as_str()),
                "{wer}: „{taste}“ ({wirkung}) fehlt in hilfe::KUERZEL"
            );
            alle.insert(taste.clone());
        }
    }
    // Umgekehrt: Was die Liste nennt, ist belegt.
    for t in &dokumentiert {
        assert!(
            alle.contains(*t),
            "„{t}“ steht in hilfe::KUERZEL, ist aber nicht belegt"
        );
    }
    // Jede Bedeutung einmal; Tooltips finden ihre Taste.
    let bedeutungen: BTreeSet<&str> = hilfe::KUERZEL.iter().map(|(_, b)| b.t()).collect();
    assert_eq!(bedeutungen.len(), hilfe::KUERZEL.len());
    let englisch: BTreeSet<&str> = hilfe::KUERZEL.iter().map(|(_, b)| b.en).collect();
    assert_eq!(englisch.len(), hilfe::KUERZEL.len());
    assert_eq!(
        hilfe::mit_taste("Öffnen", hilfe::OEFFNEN.t()),
        if cfg!(target_os = "macos") {
            "Öffnen (Cmd+O)"
        } else {
            "Öffnen (Strg+O)"
        }
    );
    assert_eq!(hilfe::taste_nr(hilfe::ZEILE_VERSCHIEBEN.t(), 1), "Alt+↓");
    assert_eq!(
        app::Workspace::Pruefen.kuerzel(),
        hilfe::taste(hilfe::PRUEFEN.t())
    );

    // Hilfe › Tastenkürzel: der Dialog aus derselben Liste.
    assert!(matches!(
        menueleiste::nachricht(menueleiste::ID_TASTENKUERZEL),
        Some(Message::TastenkuerzelZeigen)
    ));
    let (_d, mut app) = leere_app();
    senden(&mut app, Message::TastenkuerzelZeigen);
    assert!(matches!(app.dialog, Some(Dialog::Tastenkuerzel)));
    {
        let mut s = ui(&app);
        for t in [
            "Tastenkürzel",
            hilfe::NAECHSTE.t(),
            hilfe::taste(hilfe::SUCHEN.t()),
        ] {
            assert!(s.find(t).is_ok(), "„{t}“ fehlt");
        }
    }
    senden(&mut app, Message::TastenkuerzelSchliessen);
    assert!(app.dialog.is_none());
}

/// Ohne Strg/Cmd zählt das Zeichen mit Umschalt: ⇧N ist „N“ (vorige Stelle), auf der
/// deutschen Tastatur ⇧7 „/“ (Suchen).
#[test]
fn zeichen_mit_umschalt() {
    let m = app::taste(
        ereignis(
            Key::Character("n".into()),
            Key::Character("N".into()),
            Modifiers::SHIFT,
        ),
        event::Status::Ignored,
        window::Id::unique(),
    );
    assert!(matches!(m, Some(Message::VorigeStelle)), "{m:?}");
    let m = app::taste(
        ereignis(
            Key::Character("7".into()),
            Key::Character("/".into()),
            Modifiers::SHIFT,
        ),
        event::Status::Ignored,
        window::Id::unique(),
    );
    assert!(matches!(m, Some(Message::SucheFokus)), "{m:?}");
}

/// Feststelltaste: der Buchstabe kommt groß (auch als `key`), ohne Umschalt; die Tasten
/// wirken wie klein („n“ bleibt die nächste Stelle, g/s/m/l/f/r bleiben).
#[test]
fn feststelltaste_wie_klein() {
    for key in ["n", "N"] {
        let m = app::taste(
            ereignis(
                Key::Character(key.into()),
                Key::Character("N".into()),
                Modifiers::empty(),
            ),
            event::Status::Ignored,
            window::Id::unique(),
        );
        assert!(matches!(m, Some(Message::NaechsteStelle)), "{key}: {m:?}");
    }
    for c in ["g", "s", "m", "l", "f", "r"] {
        let gross = c.to_uppercase();
        let klein = druck(Key::Character(c.into()), Modifiers::empty());
        let fest = app::taste(
            ereignis(
                Key::Character(gross.clone().into()),
                Key::Character(gross.into()),
                Modifiers::empty(),
            ),
            event::Status::Ignored,
            window::Id::unique(),
        );
        assert!(klein.is_some(), "{c}");
        assert_eq!(format!("{klein:?}"), format!("{fest:?}"), "{c}");
    }
    // Mit Umschalt (und Feststelltaste) bleibt ⇧N die vorige Stelle.
    let m = app::taste(
        ereignis(
            Key::Character("n".into()),
            Key::Character("n".into()),
            Modifiers::SHIFT,
        ),
        event::Status::Ignored,
        window::Id::unique(),
    );
    assert!(matches!(m, Some(Message::VorigeStelle)), "{m:?}");
}

/// Task 34 (R90): Die Schriftgröße der Abschrift wirkt sofort: auf der offenen Seite
/// (Schrift und Zeilenhöhe der Liste, Feld beim Bearbeiten) und auf jeder neu geöffneten.
/// Standard 14 (das bisherige Aussehen).
#[test]
fn schriftgroesse_wirkt_sofort() {
    use lesepult_app::abschrift::{SCHRIFT, ZEILE_HOEHE, zeile_hoehe};
    use lesepult_app::editor::{FELD_HOEHE, feld_hoehe};
    assert_eq!(
        lesepult_kern::einstellungen::AppEinstellungen::default().schriftgroesse,
        14
    );
    assert_eq!(SCHRIFT, 14.0);
    assert_eq!(zeile_hoehe(SCHRIFT), ZEILE_HOEHE);
    assert_eq!(feld_hoehe(SCHRIFT), FELD_HOEHE);
    assert_eq!(feld_hoehe(20.0), 38.0);

    let (_d, _a, mut app, _daten, _arbeit) = app_mit_dickert();
    senden(&mut app, Message::SeiteOeffnen("VI/SAM_9001.json".into()));
    let schrift = |app: &App| {
        let o = app.projekt().unwrap().offen.as_ref().unwrap();
        (o.schrift, o.zeile_hoehe())
    };
    assert_eq!(schrift(&app), (14.0, 32.0), "Standard");
    senden(&mut app, Message::SchriftgroesseGeaendert(18));
    assert_eq!(schrift(&app), (18.0, 39.0), "sofort auf der offenen Seite");
    assert_eq!(gespeichert(&app).schriftgroesse, 18);
    // Die Zeile der Liste ist in der neuen Größe gesetzt.
    let o = app.projekt().unwrap().offen.as_ref().unwrap();
    let z = o.seite.ansicht(0).unwrap();
    let teile = lesepult_kern::auszeichnung::zerlegen(&z.text);
    let klein = lesepult_app::abschrift::darstellung_bei(&z, &teile, false, &[], 2000.0, &[], 14.0);
    let gross = lesepult_app::abschrift::darstellung_bei(&z, &teile, false, &[], 2000.0, &[], 18.0);
    assert_eq!((klein.hoehe, gross.hoehe), (32.0, 39.0));
    assert!(gross.abschnitte[0].breite > klein.abschnitte[0].breite);
    // Eine andere Seite öffnet in derselben Größe.
    senden(&mut app, Message::SeiteOeffnen("VI/SAM_9002.json".into()));
    assert_eq!(schrift(&app), (18.0, 39.0));
    // Die Ansicht zeichnet sich anders (Liste statt Spiegelseite, in größerer Schrift).
    senden(
        &mut app,
        Message::Spiegel(lesepult_app::spiegelseite::SpiegelNachricht::Umschalten),
    );
    assert!(!app.projekt().unwrap().spiegel, "Liste");
    let vorher = {
        senden(&mut app, Message::SchriftgroesseGeaendert(13));
        gemeinsam::bild_hash(&mut ui(&app))
    };
    senden(&mut app, Message::SchriftgroesseGeaendert(20));
    assert_ne!(gemeinsam::bild_hash(&mut ui(&app)), vorher);
}

/// Erklärtexte, die Tasten nennen, nehmen sie aus `hilfe::KUERZEL`.
#[test]
fn erklaertexte_nehmen_tasten_aus_kuerzel() {
    use lesepult_app::{abschrift, felder_werkzeug, zeilenlage};
    let texte = [
        (
            abschrift::VERWAIST_TIPP.as_str(),
            vec![hilfe::ALLES.t(), hilfe::KOPIEREN.t(), hilfe::ESC.t()],
        ),
        (
            zeilenlage::TEILEN_WIE.as_str(),
            vec![hilfe::ZEILE_TEILEN.t()],
        ),
        (
            zeilenlage::LOESCHEN_TIPP.as_str(),
            vec![hilfe::RUECKGAENGIG.t()],
        ),
        (
            felder_werkzeug::FELD_LOESCHEN_TIPP.as_str(),
            vec![hilfe::RUECKGAENGIG.t()],
        ),
    ];
    for (text, bedeutungen) in texte {
        for b in bedeutungen {
            let t = hilfe::taste(b);
            assert!(!t.is_empty() && text.contains(t), "„{text}“ ohne „{t}“");
        }
        for alt in ["Cmd/Strg+A", "Cmd/Strg+C", "Cmd/Strg+Z", "Cmd/Strg+⇧"] {
            assert!(!text.contains(alt), "„{text}“ nennt noch „{alt}“");
        }
    }
}

#[test]
fn eintraege_lassen_sich_je_projekt_einschalten() {
    let (_d, mut app, ordner) = app_mit_projekt();
    let datei = ordner.join("projekt.json");
    let mut j: serde_json::Value = serde_json::from_slice(&std::fs::read(&datei).unwrap()).unwrap();
    j["zusaetze"] = serde_json::json!(["diktat"]);
    j["eigenes"] = serde_json::json!(1);
    std::fs::write(&datei, j.to_string()).unwrap();

    let da = |app: &App| {
        app.projekt()
            .unwrap()
            .zusaetze
            .iter()
            .any(|z| z.name() == "Einträge")
    };
    assert!(!da(&app));
    senden(&mut app, Message::EintraegeSchalten(true));
    assert!(da(&app), "{:?}", app.meldung);
    let gelesen = || -> serde_json::Value {
        serde_json::from_slice(&std::fs::read(&datei).unwrap()).unwrap()
    };
    assert_eq!(
        gelesen()["zusaetze"],
        serde_json::json!(["diktat", "eintraege"])
    );
    assert_eq!(gelesen()["eigenes"], 1);

    // Ausgeschaltet verschwindet auch „Aufbereiten“, wenn man gerade dort ist.
    senden(
        &mut app,
        Message::WorkspaceWaehlen(app::Workspace::Aufbereiten),
    );
    senden(&mut app, Message::EintraegeSchalten(false));
    assert!(!da(&app));
    assert_eq!(app.projekt().unwrap().workspace, app::Workspace::Seiten);
    assert_eq!(gelesen()["zusaetze"], serde_json::json!(["diktat"]));

    // Eine kaputte Datei bleibt, wie sie ist.
    std::fs::write(&datei, "{").unwrap();
    senden(&mut app, Message::EintraegeSchalten(true));
    assert!(!da(&app) && app.meldung.as_ref().unwrap().fehler);
    assert_eq!(std::fs::read_to_string(&datei).unwrap(), "{");
}
