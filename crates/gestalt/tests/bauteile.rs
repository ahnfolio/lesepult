use gestalt::{dialog, einstellungen, hinweis, klein, tab_knopf};
use iced::widget::{button, text};
use iced_test::simulator;

#[derive(Debug, Clone, PartialEq)]
enum Nachricht {
    TabWaehlen(usize),
    TabSchliessen(usize),
    Abbrechen,
    Anlegen,
    Allgemein,
    Ansicht,
    Zu,
}

#[test]
fn hinweis_text_nicht_dauerhaft() {
    let mut ui = simulator(hinweis(
        button("Seiten").on_press(Nachricht::Zu),
        "Alle Seiten mit Stand",
    ));
    assert!(ui.find("Seiten").is_ok());
    assert!(ui.find("Alle Seiten mit Stand").is_err());
}

#[test]
fn dialog_zeigt_titel_und_knoepfe() {
    let ansicht = dialog(
        "Neues Projekt",
        Some("Fotoordner wählen"),
        klein("Inhalt").into(),
        vec![
            button("Abbrechen").on_press(Nachricht::Abbrechen).into(),
            button("Projekt anlegen")
                .on_press(Nachricht::Anlegen)
                .into(),
        ],
        480.0,
        Nachricht::Zu,
    );
    let mut ui = simulator(ansicht);
    assert!(ui.find("Neues Projekt").is_ok());
    assert!(ui.find("Projekt anlegen").is_ok());
    assert!(ui.find("Fotoordner wählen").is_err());
    ui.click("Abbrechen").expect("Knopf vorhanden");
    let nachrichten: Vec<_> = ui.into_messages().collect();
    assert_eq!(nachrichten, vec![Nachricht::Abbrechen]);
}

#[test]
fn einstellungen_bereich_klick() {
    let ansicht = einstellungen(
        &[
            ("Allgemein", Nachricht::Allgemein),
            ("Ansicht", Nachricht::Ansicht),
        ],
        0,
        text("Inhalt").into(),
        Nachricht::Zu,
    );
    let mut ui = simulator(ansicht);
    ui.click("Ansicht").expect("Bereich vorhanden");
    let nachrichten: Vec<_> = ui.into_messages().collect();
    assert_eq!(nachrichten, vec![Nachricht::Ansicht]);
}

/// Gegenprobe: `find` sieht dauerhaften Text, also ist das Fehlen beim Tooltip aussagekräftig.
#[test]
fn find_sieht_dauerhaften_text() {
    let mut ui = simulator(iced::Element::<Nachricht>::from(text(
        "Alle Seiten mit Stand",
    )));
    assert!(ui.find("Alle Seiten mit Stand").is_ok());
}

#[test]
fn info_text_nicht_dauerhaft() {
    let mut ui = simulator(gestalt::info::<Nachricht>("Nur beim Darüberfahren"));
    assert!(ui.find("Nur beim Darüberfahren").is_err());
}

fn beispiel_dialog<'a>() -> iced::Element<'a, Nachricht> {
    dialog(
        "Neues Projekt",
        Some("Fotoordner wählen"),
        klein("Inhalt").into(),
        vec![
            button("Abbrechen").on_press(Nachricht::Abbrechen).into(),
            button("Projekt anlegen")
                .on_press(Nachricht::Anlegen)
                .into(),
        ],
        480.0,
        Nachricht::Zu,
    )
}

fn mitte(r: iced::Rectangle) -> iced::Point {
    r.center()
}

#[test]
fn dialog_knopfreihe_rechtsbuendig() {
    let mut ui = simulator(beispiel_dialog());
    let anlegen = ui.find("Projekt anlegen").expect("Knopf").bounds();
    let titel = ui.find("Neues Projekt").expect("Titel").bounds();
    // Karte 480 breit, mittig im 1024er Fenster, Innenabstand 20: rechter Rand bei 732.
    // Der Textrand des Knopfs liegt innerhalb seines Innenabstands davor.
    assert!(anlegen.x + anlegen.width > 732.0 - 20.0, "{anlegen:?}");
    assert!(anlegen.x + anlegen.width <= 732.0, "{anlegen:?}");
    assert!(anlegen.x > titel.x + 100.0, "{anlegen:?} {titel:?}");
}

#[test]
fn klick_auf_abdunklung_schliesst() {
    let mut ui = simulator(beispiel_dialog());
    ui.point_at(iced::Point::new(10.0, 10.0));
    let _ = ui.simulate(iced_test::simulator::click());
    let nachrichten: Vec<_> = ui.into_messages().collect();
    assert_eq!(nachrichten, vec![Nachricht::Zu]);
}

#[test]
fn klick_auf_karte_schliesst_nicht() {
    let mut ui = simulator(beispiel_dialog());
    let titel = ui.find("Neues Projekt").expect("Titel").bounds();
    ui.point_at(mitte(titel));
    let _ = ui.simulate(iced_test::simulator::click());
    let nachrichten: Vec<_> = ui.into_messages().collect();
    assert!(nachrichten.is_empty(), "{nachrichten:?}");
}

#[test]
fn einstellungen_schliessen_knopf() {
    let mut ui = simulator(einstellungen(
        &[("Allgemein", Nachricht::Allgemein)],
        0,
        text("Inhalt").into(),
        Nachricht::Zu,
    ));
    ui.click("Schließen").expect("Knopf");
    let nachrichten: Vec<_> = ui.into_messages().collect();
    assert_eq!(nachrichten, vec![Nachricht::Zu]);
}

/// Der Selektor von `iced_test` durchsucht keine Overlays, ein Tooltip ist dort also auch beim
/// Hover nicht findbar. Nachweis stattdessen über gezeichnete Bilder (Hash der Pixel).
fn bild_hash(ui: &mut iced_test::simulator::Simulator<'_, Nachricht>) -> String {
    let ordner = tempfile::tempdir().expect("Ordner");
    let datei = ordner.path().join("bild");
    ui.snapshot(&iced::Theme::Light)
        .expect("Bild")
        .matches_hash(&datei)
        .expect("Hash schreiben");
    std::fs::read_to_string(
        ordner
            .path()
            .read_dir()
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path(),
    )
    .expect("Hash lesen")
}

#[test]
fn info_symbol_ist_gezeichnet_wenn_unterzeile_da_ist() {
    let mit = bild_hash(&mut simulator(beispiel_dialog()));
    let ohne = bild_hash(&mut simulator(dialog(
        "Neues Projekt",
        None,
        klein("Inhalt").into(),
        vec![
            button("Abbrechen").on_press(Nachricht::Abbrechen).into(),
            button("Projekt anlegen")
                .on_press(Nachricht::Anlegen)
                .into(),
        ],
        480.0,
        Nachricht::Zu,
    )));
    assert_ne!(mit, ohne);
}

#[test]
fn unterzeile_erscheint_beim_hover_ueber_info() {
    let mut ui = simulator(beispiel_dialog());
    let titel = ui.find("Neues Projekt").expect("Titel").bounds();
    let vorher = bild_hash(&mut ui);
    // ⓘ (14 px) sitzt 8 px rechts neben dem Titel.
    let ort = iced::Point::new(
        titel.x + titel.width + 8.0 + 7.0,
        titel.y + titel.height / 2.0,
    );
    ui.point_at(ort);
    let _ = ui.simulate([iced::Event::Mouse(iced::mouse::Event::CursorMoved {
        position: ort,
    })]);
    let nachher = bild_hash(&mut ui);
    assert_ne!(vorher, nachher, "Tooltip wird beim Hover gezeichnet");
}

/// Klick auf das Kreuz im Tab schließt ihn und wählt ihn nicht zugleich (das Kreuz liegt
/// im Tab-Knopf; der innere Knopf fängt den Klick).
#[test]
fn tab_kreuz_schliesst_statt_zu_waehlen() {
    let tab = || {
        tab_knopf(
            "Leumundsbuch",
            false,
            Nachricht::TabWaehlen(2),
            Some(Nachricht::TabSchliessen(2)),
        )
    };
    let mut ui = simulator(tab());
    let name = ui.find("Leumundsbuch").expect("Name").bounds();
    // Abstand 8, dann der Kreuzknopf: 12 px Symbol + 2 px Innenabstand je Seite.
    ui.point_at(iced::Point::new(
        name.x + name.width + 8.0 + 8.0,
        name.y + name.height / 2.0,
    ));
    let _ = ui.simulate(iced_test::simulator::click());
    let nachrichten: Vec<_> = ui.into_messages().collect();
    assert_eq!(nachrichten, vec![Nachricht::TabSchliessen(2)]);

    // Klick auf den Namen wählt den Tab
    let mut ui = simulator(tab());
    ui.click("Leumundsbuch").expect("Name");
    let nachrichten: Vec<_> = ui.into_messages().collect();
    assert_eq!(nachrichten, vec![Nachricht::TabWaehlen(2)]);
}
