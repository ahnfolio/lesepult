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

use iced::Element;

use crate::app::Message;
use sprache::Wort;

/// Trennt mehrere Tasten für denselben Befehl.
pub const ODER: Wort = Wort::neu(" oder ", " or ");

/// Strg/Cmd + zwei Tasten, getrennt durch [`ODER`].
macro_rules! zwei {
    ($a:literal, $b:literal; $a_en:literal, $b_en:literal) => {
        if cfg!(target_os = "macos") {
            Wort::neu(
                concat!("Cmd+", $a, " oder Cmd+", $b),
                concat!("Cmd+", $a_en, " or Cmd+", $b_en),
            )
        } else {
            Wort::neu(
                concat!("Strg+", $a, " oder Strg+", $b),
                concat!("Ctrl+", $a_en, " or Ctrl+", $b_en),
            )
        }
    };
}

pub const SEITEN: Wort = Wort::neu(
    "Seiten: alle Seiten mit Stand",
    "Pages: all pages with their status",
);
pub const ABSCHREIBEN: Wort = Wort::neu(
    "Abschreiben: Foto und Abschrift",
    "Transcribe: photo and transcription",
);
pub const PRUEFEN: Wort = Wort::neu(
    "Prüfen: unsichere Stellen der Reihe nach",
    "Review: unclear passages one after another",
);
pub const AUFBEREITEN: Wort = Wort::neu(
    "Aufbereiten: Abkürzungen auflösen",
    "Prepare: resolve abbreviations",
);
pub const EINTRAGEN: Wort = Wort::neu(
    "Eintragen: Einträge zu den Zeilen",
    "Add entries: entries for the lines",
);
pub const OEFFNEN: Wort = Wort::neu("Öffnen …", "Open …");
pub const EXPORTIEREN: Wort = Wort::neu("Exportieren …", "Export …");
pub const SCHLIESSEN: Wort = Wort::neu("Projekt schließen", "Close project");
pub const EINSTELLUNGEN: Wort = Wort::neu("Einstellungen …", "Settings …");
pub const SPEICHERN: Wort = Wort::neu("Jetzt speichern", "Save now");
pub const RUECKGAENGIG: Wort = Wort::neu("Rückgängig", "Undo");
pub const WIEDERHOLEN: Wort = Wort::neu("Wiederholen", "Redo");
pub const SUCHEN: Wort = Wort::neu("Suchen in allen Seiten", "Search in all pages");
pub const EINTRAG: Wort = Wort::neu("+ Eintrag im Nachschlagewerk", "+ Entry in the reference");
pub const ICH_UNSICHER: Wort = Wort::neu(
    "Ich bin mir unsicher (Auswahl oder Wort an der Schreibmarke)",
    "I’m unsure (selection or word at the cursor)",
);
pub const FALSCH: Wort = Wort::neu(
    "Markiertes Wort ist falsch gelesen",
    "Selected word is misread",
);
pub const UNTERSTRICHEN: Wort = Wort::neu("Unterstrichen", "Underlined");
pub const DARUEBER: Wort = Wort::neu(
    "Über der Zeile eingefügt (hochgestellt)",
    "Inserted above the line (superscript)",
);
pub const ZEILE_TEILEN: Wort = Wort::neu(
    "Im Feld: Zeile an der Schreibmarke teilen",
    "In the field: split the line at the cursor",
);
pub const SPALTE: Wort = Wort::neu("Im Feld: Spalte (Tabulator)", "In the field: column (tab)");
pub const UEBERNEHMEN: Wort = Wort::neu(
    "Markierten Text (oder das Wort an der Schreibmarke) als Angabe übernehmen; dann eine Zahl für das Feld",
    "Use the selected text (or the word at the cursor) as a detail; then a number for the field",
);
pub const AUSSCHNEIDEN: Wort = Wort::neu("Ausschneiden", "Cut");
pub const KOPIEREN: Wort = Wort::neu("Kopieren", "Copy");
pub const EINFUEGEN: Wort = Wort::neu("Einfügen", "Paste");
pub const ALLES: Wort = Wort::neu("Alles wählen", "Select all");
pub const ESC: Wort = Wort::neu(
    "Menü, Dialog oder Datei-Ansicht schließen; im Feld verwerfen; sonst die Wahl der Zeile aufheben",
    "Close menu, dialog or file view; in the field, discard; otherwise clear the line selection",
);
pub const ZEILE_WAEHLEN: Wort = Wort::neu(
    "Zeile darüber oder darunter wählen",
    "Select the line above or below",
);
pub const ZEILE_VERSCHIEBEN: Wort = Wort::neu(
    "Zeile nach oben oder unten (Lesereihenfolge, die Lage bleibt)",
    "Move line up or down (reading order, the position stays)",
);
pub const BLAETTERN: Wort = Wort::neu(
    "Vorige oder nächste Seite im Filter",
    "Previous or next page within the filter",
);
pub const BEARBEITEN: Wort = Wort::neu(
    "Gewählte Zeile bearbeiten; im Feld: übernehmen",
    "Edit the selected line; in the field: apply",
);
pub const ZEILE_LOESCHEN: Wort = Wort::neu(
    "Zeile löschen (mit Text erst nach Rückfrage); sind die Felder im Foto zu sehen, das gewählte Feld bzw. die Lage der gewählten Zeile",
    "Delete line (with text only after asking); if the regions are visible in the photo, the selected region or the position of the selected line",
);
pub const NAECHSTE: Wort = Wort::neu("Nächste unsichere Stelle", "Next unclear passage");
pub const VORIGE: Wort = Wort::neu("Vorige unsichere Stelle", "Previous unclear passage");
pub const STAND: Wort = Wort::neu(
    "Stand der Seite: geprüft ↔ in Bearbeitung",
    "Status of the page: reviewed ↔ in progress",
);
pub const UEBERSICHT: Wort = Wort::neu("Seitenübersicht", "Page overview");
pub const MARKEN: Wort = Wort::neu(
    "Markierungen im Foto ein/aus",
    "Markers in the photo on/off",
);
pub const EINPASSEN: Wort = Wort::neu("Foto einpassen", "Fit photo");
pub const GROESSER: Wort = Wort::neu("Foto vergrößern", "Zoom in on the photo");
pub const KLEINER: Wort = Wort::neu("Foto verkleinern", "Zoom out of the photo");
pub const LAGE: Wort = Wort::neu(
    "Felder und Zeilen im Foto zeigen, Zeilen anfassen",
    "Show regions and lines in the photo, handle lines",
);
pub const FELDER: Wort = Wort::neu(
    "Felder und Zeilen im Foto zeigen, Felder anfassen",
    "Show regions and lines in the photo, handle regions",
);
pub const DIKTAT: Wort = Wort::neu(
    "Diktat: Mikrofon ein/aus (in „Abschreiben“)",
    "Dictation: microphone on/off (in “Transcribe”)",
);
pub const ANTWORT_JA: Wort = Wort::neu(
    "In „Aufbereiten“ und „Fehlende Angaben“: ja",
    "In “Prepare” and “Missing details”: yes",
);
pub const ANTWORT_NEIN: Wort = Wort::neu(
    "In „Aufbereiten“ und „Fehlende Angaben“: nein",
    "In “Prepare” and “Missing details”: no",
);
pub const UEBERSPRINGEN: Wort = Wort::neu(
    "In „Aufbereiten“ und „Fehlende Angaben“: überspringen",
    "In “Prepare” and “Missing details”: skip",
);
pub const RAHMEN: Wort = Wort::neu(
    "Rahmen ziehen: ein Feld im Foto anlegen",
    "Drag a frame: create a region in the photo",
);

/// Alle Tastenkürzel: (Taste, Bedeutung), in der Reihenfolge des Dialogs.
pub const KUERZEL: &[(Wort, Wort)] = &[
    // Arbeitsbereiche und Datei
    (kuerzel!("1"), SEITEN),
    (kuerzel!("2"), ABSCHREIBEN),
    (kuerzel!("3"), PRUEFEN),
    (kuerzel!("4"), AUFBEREITEN),
    (kuerzel!("5"), EINTRAGEN),
    (kuerzel!("O"), OEFFNEN),
    (kuerzel!("E"), EXPORTIEREN),
    (kuerzel!("W"), SCHLIESSEN),
    (kuerzel!("S"), SPEICHERN),
    (kuerzel!(","), EINSTELLUNGEN),
    (kuerzel!("Z"), RUECKGAENGIG),
    (zwei!("Umschalt+Z", "Y"; "Shift+Z", "Y"), WIEDERHOLEN),
    (
        if cfg!(target_os = "macos") {
            Wort::neu("/ oder Cmd+Umschalt+F", "/ or Cmd+Shift+F")
        } else {
            Wort::neu("/ oder Strg+Umschalt+F", "/ or Ctrl+Shift+F")
        },
        SUCHEN,
    ),
    (kuerzel!("L"), EINTRAG),
    // Aufbereiten
    (Wort::neu("j", "y"), ANTWORT_JA),
    (Wort::gleich("n"), ANTWORT_NEIN),
    (Wort::gleich("→"), UEBERSPRINGEN),
    // Seite und Zeilen
    (Wort::neu("↑ oder ↓", "↑ or ↓"), ZEILE_WAEHLEN),
    (
        Wort::neu("Alt+↑ oder Alt+↓", "Alt+↑ or Alt+↓"),
        ZEILE_VERSCHIEBEN,
    ),
    (
        Wort::neu("Bild↑ oder Bild↓", "Page Up or Page Down"),
        BLAETTERN,
    ),
    (Wort::gleich("Enter"), BEARBEITEN),
    (Wort::gleich("Esc"), ESC),
    (Wort::neu("Entf oder ⌫", "Delete or ⌫"), ZEILE_LOESCHEN),
    (Wort::gleich("n"), NAECHSTE),
    (Wort::gleich("N"), VORIGE),
    (Wort::gleich("g"), STAND),
    (Wort::gleich("s"), UEBERSICHT),
    // Foto und Werkzeuge
    (Wort::gleich("m"), MARKEN),
    (Wort::gleich("0"), EINPASSEN),
    (Wort::neu("+ oder =", "+ or ="), GROESSER),
    (Wort::gleich("−"), KLEINER),
    (Wort::gleich("l"), LAGE),
    (Wort::gleich("f"), FELDER),
    (Wort::gleich("r"), RAHMEN),
    // Im Feld und auf der Spiegelseite
    (Wort::gleich("F2"), DIKTAT),
    (kuerzel!("I"), ICH_UNSICHER),
    (kuerzel!("F"), FALSCH),
    (kuerzel!("U"), UNTERSTRICHEN),
    (
        zwei!("Umschalt+=", "Umschalt++"; "Shift+=", "Shift++"),
        DARUEBER,
    ),
    (kuerzel!("Umschalt+Enter", "Shift+Enter"), ZEILE_TEILEN),
    (Wort::gleich("Tab"), SPALTE),
    (kuerzel!("K"), UEBERNEHMEN),
    (kuerzel!("X"), AUSSCHNEIDEN),
    (kuerzel!("C"), KOPIEREN),
    (kuerzel!("V"), EINFUEGEN),
    (kuerzel!("A"), ALLES),
];

/// Die Taste(n) zu einer Bedeutung aus [`KUERZEL`] (etwa „Cmd+O“); unbekannt: leer.
pub fn taste(bedeutung: &str) -> &'static str {
    KUERZEL
        .iter()
        .find(|(_, b)| b.t() == bedeutung)
        .map_or("", |(t, _)| t.t())
}

/// Die `nr`-te von mehreren Tasten einer Bedeutung („Alt+↑ oder Alt+↓“, 1 → „Alt+↓“).
pub fn taste_nr(bedeutung: &str, nr: usize) -> &'static str {
    taste(bedeutung).split(ODER.t()).nth(nr).unwrap_or("")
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

/// Dialog „Tastenkürzel“ (Hilfe › Tastenkürzel).
pub fn dialog<'a>() -> Element<'a, Message> {
    gestalt::menue::tastenkuerzel(
        KUERZEL.iter().map(|(t, b)| (t.t(), b.t())),
        440.0,
        Message::TastenkuerzelSchliessen,
    )
}
