//! Hilfe › Tastenkürzel: die eine Liste aller Tastenkürzel ([`KUERZEL`]).
//!
//! Die Liste speist den Dialog „Tastenkürzel“ und die Tooltips, die ein Kürzel nennen
//! ([`taste`], [`mit_taste`]); so steht ein Kürzel nur an einer Stelle. Der Test
//! `tastenkuerzel_vollstaendig` prüft sie gegen die echte Tastenverteilung
//! ([`crate::app::taste`], das Feld [`crate::editor::feldtaste`] und die Spiegelseite
//! [`crate::spiegelseite::befehl_nimmt`]): Jede belegte Taste steht hier, und jede Taste
//! hier ist belegt.
//!
//! Schreibweise der Tasten: Strg (Windows, Linux) bzw. Cmd (macOS), „Umschalt+“, „Alt+“,
//! Pfeile ↑/↓, „Bild↑“/„Bild↓“, „Entf“, „⌫“, „Enter“, „Esc“, „Tab“; Zeichen ohne Strg/Cmd so,
//! wie sie getippt werden („n“, „N“, „/“, „−“). Mehrere Tasten für dasselbe trennt
//! [`ODER`].

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use iced::widget::{Column, button, column, container, row, scrollable, text};
use iced::{Element, Length};

use crate::app::Message;
use gestalt::stil;

/// Trennt mehrere Tasten für denselben Befehl.
pub const ODER: &str = " oder ";

/// Strg/Cmd + zwei Tasten, getrennt durch [`ODER`].
macro_rules! zwei {
    ($a:literal, $b:literal) => {
        if cfg!(target_os = "macos") {
            concat!("Cmd+", $a, " oder Cmd+", $b)
        } else {
            concat!("Strg+", $a, " oder Strg+", $b)
        }
    };
}

pub const SEITEN: &str = "Seiten: alle Seiten mit Stand";
pub const ABSCHREIBEN: &str = "Abschreiben: Foto und Abschrift";
pub const PRUEFEN: &str = "Prüfen: unsichere Stellen der Reihe nach";
pub const AUFBEREITEN: &str = "Aufbereiten: Einträge für die Hausgeschichte vorbereiten";
pub const OEFFNEN: &str = "Öffnen …";
pub const EXPORTIEREN: &str = "Exportieren …";
pub const SCHLIESSEN: &str = "Projekt schließen";
pub const EINSTELLUNGEN: &str = "Einstellungen …";
pub const SPEICHERN: &str = "Jetzt speichern";
pub const RUECKGAENGIG: &str = "Rückgängig";
pub const WIEDERHOLEN: &str = "Wiederholen";
pub const SUCHEN: &str = "Suchen in allen Seiten";
pub const EINTRAG: &str = "+ Eintrag im Nachschlagewerk";
pub const ICH_UNSICHER: &str = "Ich bin mir unsicher (Auswahl oder Wort an der Schreibmarke)";
pub const FALSCH: &str = "Markiertes Wort ist falsch gelesen";
pub const UNTERSTRICHEN: &str = "Unterstrichen";
pub const DARUEBER: &str = "Über der Zeile eingefügt (hochgestellt)";
pub const ZEILE_TEILEN: &str = "Im Feld: Zeile an der Schreibmarke teilen";
pub const SPALTE: &str = "Im Feld: Spalte (Tabulator)";
pub const AUSSCHNEIDEN: &str = "Ausschneiden";
pub const KOPIEREN: &str = "Kopieren";
pub const EINFUEGEN: &str = "Einfügen";
pub const ALLES: &str = "Alles wählen";
pub const ESC: &str = "Menü, Dialog oder Datei-Ansicht schließen; im Feld verwerfen; sonst die Wahl der Zeile aufheben";
pub const ZEILE_WAEHLEN: &str = "Zeile darüber oder darunter wählen";
pub const ZEILE_VERSCHIEBEN: &str = "Zeile nach oben oder unten (Lesereihenfolge, die Lage bleibt)";
pub const BLAETTERN: &str = "Vorige oder nächste Seite im Filter";
pub const BEARBEITEN: &str = "Gewählte Zeile bearbeiten; im Feld: übernehmen";
pub const ZEILE_LOESCHEN: &str = "Zeile löschen (mit Text erst nach Rückfrage); sind die Felder im Foto zu sehen, das gewählte Feld bzw. die Lage der gewählten Zeile";
pub const NAECHSTE: &str = "Nächste unsichere Stelle";
pub const VORIGE: &str = "Vorige unsichere Stelle";
pub const STAND: &str = "Stand der Seite: geprüft ↔ in Bearbeitung";
pub const UEBERSICHT: &str = "Seitenübersicht";
pub const MARKEN: &str = "Markierungen im Foto ein/aus";
pub const EINPASSEN: &str = "Foto einpassen";
pub const GROESSER: &str = "Foto vergrößern";
pub const KLEINER: &str = "Foto verkleinern";
pub const LAGE: &str = "Felder und Zeilen im Foto zeigen, Zeilen anfassen";
pub const FELDER: &str = "Felder und Zeilen im Foto zeigen, Felder anfassen";
pub const DIKTAT: &str = "Diktat: Mikrofon ein/aus (in „Abschreiben“)";
pub const ANTWORT_JA: &str = "In „Aufbereiten“: ja";
pub const ANTWORT_NEIN: &str = "In „Aufbereiten“: nein";
pub const UEBERSPRINGEN: &str = "In „Aufbereiten“: Frage überspringen";
pub const RAHMEN: &str = "Rahmen ziehen: ein Feld im Foto anlegen";

/// Alle Tastenkürzel: (Taste, Bedeutung), in der Reihenfolge des Dialogs.
pub const KUERZEL: &[(&str, &str)] = &[
    // Arbeitsbereiche und Datei
    (kuerzel!("1"), SEITEN),
    (kuerzel!("2"), ABSCHREIBEN),
    (kuerzel!("3"), PRUEFEN),
    (kuerzel!("4"), AUFBEREITEN),
    (kuerzel!("O"), OEFFNEN),
    (kuerzel!("E"), EXPORTIEREN),
    (kuerzel!("W"), SCHLIESSEN),
    (kuerzel!("S"), SPEICHERN),
    (kuerzel!(","), EINSTELLUNGEN),
    (kuerzel!("Z"), RUECKGAENGIG),
    (zwei!("Umschalt+Z", "Y"), WIEDERHOLEN),
    (
        if cfg!(target_os = "macos") {
            "/ oder Cmd+Umschalt+F"
        } else {
            "/ oder Strg+Umschalt+F"
        },
        SUCHEN,
    ),
    (kuerzel!("L"), EINTRAG),
    // Aufbereiten
    ("j", ANTWORT_JA),
    ("n", ANTWORT_NEIN),
    ("→", UEBERSPRINGEN),
    // Seite und Zeilen
    ("↑ oder ↓", ZEILE_WAEHLEN),
    ("Alt+↑ oder Alt+↓", ZEILE_VERSCHIEBEN),
    ("Bild↑ oder Bild↓", BLAETTERN),
    ("Enter", BEARBEITEN),
    ("Esc", ESC),
    ("Entf oder ⌫", ZEILE_LOESCHEN),
    ("n", NAECHSTE),
    ("N", VORIGE),
    ("g", STAND),
    ("s", UEBERSICHT),
    // Foto und Werkzeuge
    ("m", MARKEN),
    ("0", EINPASSEN),
    ("+ oder =", GROESSER),
    ("−", KLEINER),
    ("l", LAGE),
    ("f", FELDER),
    ("r", RAHMEN),
    // Im Feld und auf der Spiegelseite
    ("F2", DIKTAT),
    (kuerzel!("I"), ICH_UNSICHER),
    (kuerzel!("F"), FALSCH),
    (kuerzel!("U"), UNTERSTRICHEN),
    (zwei!("Umschalt+=", "Umschalt++"), DARUEBER),
    (kuerzel!("Umschalt+Enter"), ZEILE_TEILEN),
    ("Tab", SPALTE),
    (kuerzel!("X"), AUSSCHNEIDEN),
    (kuerzel!("C"), KOPIEREN),
    (kuerzel!("V"), EINFUEGEN),
    (kuerzel!("A"), ALLES),
];

/// Die Taste(n) zu einer Bedeutung aus [`KUERZEL`] (etwa „Cmd+O“); unbekannt: leer.
pub fn taste(bedeutung: &str) -> &'static str {
    KUERZEL
        .iter()
        .find(|(_, b)| *b == bedeutung)
        .map_or("", |(t, _)| *t)
}

/// Die `nr`-te von mehreren Tasten einer Bedeutung („Alt+↑ oder Alt+↓“, 1 → „Alt+↓“).
pub fn taste_nr(bedeutung: &str, nr: usize) -> &'static str {
    taste(bedeutung).split(ODER).nth(nr).unwrap_or("")
}

/// Tooltip „text (Taste)“ mit der Taste aus [`KUERZEL`]. Der Text lebt so lange wie das
/// Programm (je Paar einmal angelegt), damit er auch dort passt, wo `&'static str`
/// verlangt ist.
pub fn mit_taste(text: &'static str, bedeutung: &'static str) -> &'static str {
    static FERTIG: OnceLock<Mutex<HashMap<(&'static str, &'static str), &'static str>>> =
        OnceLock::new();
    let mut fertig = FERTIG
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    fertig.entry((text, bedeutung)).or_insert_with(|| {
        let t = taste(bedeutung);
        if t.is_empty() {
            text
        } else {
            Box::leak(format!("{text} ({t})").into_boxed_str())
        }
    })
}

/// Tooltip `text` mit der `nr`-ten Taste der Bedeutung: „text (Taste)“.
pub fn mit_taste_nr(text: &str, bedeutung: &str, nr: usize) -> String {
    format!("{text} ({})", taste_nr(bedeutung, nr))
}

/// Dialog „Tastenkürzel“ (Hilfe › Tastenkürzel): je Kürzel eine Zeile, die Taste in
/// Mono links.
pub fn dialog<'a>() -> Element<'a, Message> {
    let liste = KUERZEL.iter().fold(Column::new().spacing(6), |c, (t, b)| {
        c.push(
            row![
                text(*t)
                    .size(13)
                    .font(stil::MONO)
                    .color(stil::BLAU_DUNKEL)
                    .width(230),
                text(*b).size(13).width(Length::Fill),
            ]
            .spacing(12),
        )
    });
    gestalt::dialog(
        "Tastenkürzel",
        None,
        column![
            container(scrollable(container(liste).padding([0, 12])).height(440))
                .width(Length::Fill)
        ]
        .into(),
        vec![
            button(gestalt::t("Schließen"))
                .padding([7, 14])
                .style(stil::knopf)
                .on_press(Message::TastenkuerzelSchliessen)
                .into(),
        ],
        620.0,
        Message::TastenkuerzelSchliessen,
    )
}
