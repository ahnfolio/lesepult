//! Zeile bearbeiten (Task 25): die Zeile ist **nur das Eingabefeld**. Auszeichnungen kommen
//! von Knöpfen ([`crate::kontextleiste`]), nicht aus getippten Klammern.
//!
//! Hinter dem `text_editor` steht das Zeilenmodell des Kerns ([`Zeilenmodell`], Task 11):
//! Das Feld zeigt [`Zeilenmodell::klartext`], die Formate als Farben ([`Formatfarben`] aus
//! [`Zeilenmodell::bereiche`]). Jede Änderung geht über das Modell ([`Editor::aktion`]):
//! Tippen und Einfügen über [`Zeilenmodell::ersetzen`] (eine Auswahl zu überschreiben ist
//! *ersetzen*, nie Löschen und Einfügen), Rücktaste und Entf über
//! [`Zeilenmodell::loeschen`] (eine Marke `∿`, `○`, Tab fällt ganz). Danach wird der Inhalt
//! neu gesetzt, die Schreibmarke bleibt. Lehnt das Modell ab (es ginge Auszeichnung
//! verloren), bleibt alles, wie es war, und die App meldet es ([`ABGELEHNT`]). Jede
//! Bewegung der Schreibmarke vergisst eine geleerte Stelle
//! ([`Zeilenmodell::anhaengig_vergessen`]).
//!
//! Übernommen wird mit „Fertig“ (Enter) über den zentralen Änderungsweg
//! ([`crate::pruefen::OffeneSeite::aendern_als`], ein Rückgängig-Schritt):
//! `unsicher::feld_uebernehmen` (Text aus dem Modell, Einträge über die Herkunft der
//! Stellen) bzw. im Quelltext `unsicher::quelltext_uebernehmen` (Abgleich über den Text),
//! danach geht das geänderte Wortpaar an `nach_wortaenderung` aller eingeschalteten
//! Zusätze (Einträge zieht die Personen nach). Kommt das alte Wort anderswo vor, bietet
//! das Feld „Fundstellen“ diese Zeilen an ([`crate::fundstellen`], Task 29).
//!
//! Zeilen, die das Modell nicht verlustfrei zeigen kann, öffnen im Quelltext (mit
//! Klammern, als Ausnahme). Ist die Seite gesperrt (eine andere lädt, Notfassung offen,
//! Notablage wird gelesen), beginnt kein Bearbeiten; kommt die Sperre bei offenem Feld,
//! bleibt der Text im Feld, und „Fertig“ wird mit der Meldung der Sperre abgelehnt. Wer die
//! Zeile verlässt (andere Zeile, andere Seite, Tab oder Fenster schließen), übernimmt sie
//! wie die Web-App (`inPlace` beginnt mit `schliesseInPlace(true)`); nie geht getippter
//! Text still verloren.
//!
//! **Kurzschrift liest nur ein Mensch:** „∿ Kurzschrift“ setzt nur den Platzhalter
//! `⟨?⟩`; das Feld setzt nie eine Lesung ein.

use std::ops::Range;

use iced::advanced::text::highlighter;
use iced::font::{self, Font};
use iced::keyboard::{self, key::Named};
use iced::widget::text::Wrapping;
use iced::widget::text_editor::{self, Action, Binding, Content, Cursor, Edit, KeyPress, Position};
use iced::widget::{Id, operation};
use iced::{Border, Element, Length, Task, Theme};
use lesepult_kern::kurzschrift::woerter_ohne_kurzschrift;
use lesepult_kern::seite::Seite;
use lesepult_kern::unsicher::{self, Uebernahme};
use lesepult_kern::zeilenmodell::{FormatArt, Zeilenmodell};
use serde_json::{Map, Value};

use crate::abschrift::SCHRIFT;
use crate::app::{App, Message, SEITE_LAEDT, Tab};
use crate::projekt::ProjektTab;
use crate::zusaetze::kontext::{Kontext, KontextMut};
use crate::zusaetze::{Formatknopf, Zusatz};
use gestalt::stil;

/// Id des Eingabefelds (für den Fokus).
pub const EDITOR: Id = Id::new("zeilen-editor");

/// Meldung, wenn das Modell eine Eingabe ablehnt.
pub const ABGELEHNT: sprache::Wort = sprache::Wort::neu(
    "Nicht übernommen: Hier ginge Auszeichnung verloren. Klammern setzt das Feld nicht – Auszeichnung über die Knöpfe.",
    "Not applied: markup would be lost here. The field does not insert brackets – use the buttons for markup.",
);

/// Meldung, wenn während des Bearbeitens etwas die ganze Seite ändern soll (Rückgängig).
pub const ERST_FERTIG: sprache::Wort = sprache::Wort::neu(
    "Erst die Zeile mit „Fertig“ übernehmen oder „Abbrechen“.",
    "First apply the line with “Done” or choose “Cancel”.",
);

/// Meldung, wenn mit Markierungen des Prüfers in den Quelltext gewechselt werden soll.
pub const MARKIERT: sprache::Wort = sprache::Wort::neu(
    "Erst „Fertig“: Markierungen (ich unsicher, falsch gelesen) kennt nur das Feld, im Quelltext gingen sie verloren.",
    "“Done” first: only the field knows the marks (I’m unsure, misread); they would be lost in the source text.",
);

/// Meldung, wenn die Zeile des Editors nach dem Neuladen fehlt (R55).
pub const ZEILE_WEG: sprache::Wort = sprache::Wort::neu(
    "Diese Zeile gibt es in der geladenen Fassung nicht mehr – nichts übernommen. Dein Text bleibt im Feld; „Abbrechen“ verwirft ihn.",
    "This line no longer exists in the loaded version – nothing applied. Your text stays in the field; “Cancel” discards it.",
);

/// Meldung, wenn im Quelltext ein Formatknopf gedrückt wird.
pub const IM_QUELLTEXT: sprache::Wort = sprache::Wort::neu(
    "Im Quelltext gibt es die Knöpfe nicht – Auszeichnung dort mit Klammern schreiben.",
    "The buttons are not available in the source text – write markup there with brackets.",
);

/// Die Knöpfe, die der Kern selbst hat (Lesung, Schrift, Lage). Alle anderen
/// ([`FormatArt::Kurzschrift`], [`FormatArt::AusKurzschrift`]) bringt ein Zusatz mit
/// (`Zusatz::kontextknoepfe`); ohne ihn gibt es sie nicht.
pub const KERN_FORMATE: [FormatArt; 11] = [
    FormatArt::IchUnsicher,
    FormatArt::Falsch,
    FormatArt::Unterstrichen,
    FormatArt::Doppelt,
    FormatArt::Blei,
    FormatArt::Rot,
    FormatArt::Gestrichen,
    FormatArt::Darueber,
    FormatArt::Darunter,
    FormatArt::Umrahmt,
    FormatArt::Kreis,
];

/// Name eines Knopfs (wie `#editleiste`, pruefen.html:351-367).
pub fn knopf_name(art: FormatArt) -> &'static str {
    match art {
        FormatArt::IchUnsicher => tr!("ich unsicher", "I’m unsure"),
        FormatArt::Falsch => tr!("falsch gelesen", "misread"),
        FormatArt::Unterstrichen => tr!("unterstrichen", "underlined"),
        FormatArt::Doppelt => tr!("doppelt", "double"),
        FormatArt::Blei => tr!("Bleistift", "pencil"),
        FormatArt::Rot => tr!("rote Tinte", "red ink"),
        FormatArt::Kurzschrift => tr!("∿ Kurzschrift", "∿ shorthand"),
        FormatArt::AusKurzschrift => tr!("aus Kurzschrift", "from shorthand"),
        FormatArt::Gestrichen => tr!("gestrichen", "struck out"),
        FormatArt::Darueber => tr!("darüber", "above"),
        FormatArt::Darunter => tr!("darunter", "below"),
        FormatArt::Umrahmt => tr!("umrahmt", "framed"),
        FormatArt::Kreis => tr!("eingekreist", "circled"),
    }
}

/// Eine Zeile im Feld.
#[derive(Debug, Clone)]
pub struct Editor {
    /// Index der Zeile in `zeilen`.
    pub zeile: usize,
    /// Das Modell der Zeile (im Quelltext unbenutzt).
    pub modell: Zeilenmodell,
    /// Was das Feld zeigt: der Klartext des Modells, im Quelltext die Auszeichnung.
    pub inhalt: Content,
    /// Quelltext (mit Klammern) statt Feld.
    pub quelltext: bool,
    /// Text der Zeile beim Öffnen (zum Erkennen, ob sie inzwischen anders geändert wurde).
    pub alt_text: String,
    /// id der Zeile (R55): Nach „Neu laden“ findet der Editor seine Zeile darüber, nicht
    /// über den Index; fehlt sie, wird nichts übernommen.
    pub id: Option<String>,
    /// Die Zeile gibt es nach „Neu laden“ nicht mehr (R55): Das Feld steht dann nicht in
    /// der Liste (dort stünde es an einer fremden Zeile), sondern darüber; der Text bleibt,
    /// bis „Abbrechen“ (Task 25a).
    pub verwaist: bool,
    /// `unsicher` der Zeile beim Öffnen: damit eine Meldung mit dem Text des Felds jede
    /// Kurzschrift-Stelle verdeckt, auch wenn die Zeile inzwischen fehlt (R94).
    unsicher_alt: Option<Value>,
}

/// Die Zeile hat eine Kurzschrift-Stelle der Maschine (`[?…]`, nach
/// `kurzschrift::klammern`, im Zweifel Kurzschrift). Das Feld und der Quelltext der Liste
/// zeigten ihren Text; solche Zeilen bearbeitet die Spiegelseite, die die Stelle nur als
/// `∿` zeigt (hart: Kurzschrift liest nur ein Mensch).
pub fn mit_kurzschrift(z: &Map<String, Value>) -> bool {
    lesepult_kern::kurzschrift::klammern(z)
        .iter()
        .any(|k| k.kurz)
}

/// Meldung, wenn die Liste eine Zeile mit Kurzschrift nicht öffnet.
pub const KURZ_NICHT_IN_LISTE: sprache::Wort = sprache::Wort::neu(
    "Diese Zeile hat Kurzschrift – sie lässt sich nur auf der Spiegelseite bearbeiten, dort bleibt ∿ geschützt.",
    "This line contains shorthand – it can only be edited on the facing page, where ∿ stays protected.",
);

impl Editor {
    /// Feld für Zeile `zeile` mit dem Inhalt `z`: Modell frisch aus der Seite
    /// (`unsicher::zeilenmodell_lesen`, mit den Vermerken), Schreibmarke am Ende. Kann
    /// das Modell die Zeile nicht verlustfrei zeigen, öffnet der Quelltext.
    pub fn oeffnen(zeile: usize, z: &Map<String, Value>) -> Editor {
        let alt_text = z
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let id = z.get("id").and_then(Value::as_str).map(str::to_owned);
        match unsicher::zeilenmodell_lesen(z) {
            Ok(modell) => {
                let mut e = Editor {
                    zeile,
                    inhalt: Content::with_text(&modell.klartext()),
                    modell,
                    quelltext: false,
                    alt_text,
                    id,
                    verwaist: false,
                    unsicher_alt: z.get("unsicher").cloned(),
                };
                let n = e.modell.len();
                e.marke(n, n);
                e
            }
            Err(_) => Editor {
                zeile,
                inhalt: Content::with_text(&alt_text),
                modell: Zeilenmodell::default(),
                quelltext: true,
                alt_text,
                id,
                verwaist: false,
                unsicher_alt: z.get("unsicher").cloned(),
            },
        }
    }

    /// Warum die Zeile nur im Quelltext geht (`None`, wenn das Modell sie zeigt).
    pub fn nicht_darstellbar(&self) -> Option<String> {
        Zeilenmodell::aus_auszeichnung(&self.alt_text)
            .err()
            .map(|e| e.grund)
    }

    /// Die Auswahl in **Modellzeichen** (`von <= bis`; ohne Auswahl die Schreibmarke).
    pub fn auswahl(&self) -> (usize, usize) {
        let c = self.inhalt.cursor();
        let a = self.index(c.position);
        let b = c.selection.map_or(a, |p| self.index(p));
        (a.min(b), a.max(b))
    }

    /// Die Schreibmarke als Byte-Stelle im Text der Zeile nach dem Übernehmen (Task 25a,
    /// „Zeile teilen“): im Feld über [`Zeilenmodell::index_zu_text_byte`], im Quelltext die
    /// Stelle im Quelltext.
    pub fn schreibmarke_im_text(&self) -> usize {
        if self.quelltext {
            let t = self.inhalt.text();
            let p = self.inhalt.cursor().position;
            if p.line > 0 {
                return t.len();
            }
            let mut b = p.column.min(t.len());
            while !t.is_char_boundary(b) {
                b -= 1;
            }
            return b;
        }
        self.modell.index_zu_text_byte(self.schreibmarke())
    }

    /// Der Text im Feld als Auszeichnung (zum Kopieren, wenn die Zeile fehlt).
    pub fn text_mit_auszeichnung(&self) -> String {
        if self.quelltext {
            self.inhalt.text()
        } else {
            self.modell.zu_auszeichnung()
        }
    }

    /// [`Editor::text_mit_auszeichnung`] für Meldungen: jede Kurzschrift-Stelle als `⟨?⟩`
    /// (R94, beurteilt mit `unsicher` der Zeile beim Öffnen).
    pub fn text_fuer_meldung(&self) -> String {
        let mut z = Map::new();
        if let Some(u) = &self.unsicher_alt {
            z.insert("unsicher".into(), u.clone());
        }
        lesepult_kern::kurzschrift::anderer_text_verdeckt(&self.text_mit_auszeichnung(), &z)
    }

    /// Die Schreibmarke selbst (bei einer Auswahl das bewegte Ende).
    fn schreibmarke(&self) -> usize {
        self.index(self.inhalt.cursor().position)
    }

    /// Feldstelle → Modellzeichen (auf die nächste Zeichengrenze darunter).
    fn index(&self, p: Position) -> usize {
        if p.line > 0 {
            return self.modell.len();
        }
        let mut b = p.column;
        loop {
            if let Some(i) = self.modell.byte_zu_index(b) {
                return i;
            }
            if b == 0 {
                return 0;
            }
            b -= 1;
        }
    }

    /// Auswahl `von..bis` (Modellzeichen) setzen, `von == bis` ist die Schreibmarke. Eine
    /// Bewegung: vergisst eine geleerte Stelle.
    pub fn waehlen(&mut self, von: usize, bis: usize) {
        self.marke(von, bis);
        self.modell.anhaengig_vergessen();
    }

    /// Wie [`Editor::waehlen`], aber nach einer Bearbeitung (die geleerte Stelle bleibt).
    fn marke(&mut self, von: usize, bis: usize) {
        let n = self.modell.len();
        let (von, bis) = (von.min(n), bis.min(n));
        let pos = |i: usize| Position {
            line: 0,
            column: self.modell.index_zu_byte(i),
        };
        let cursor = Cursor {
            position: pos(bis),
            selection: (von != bis).then(|| pos(von)),
        };
        self.inhalt.move_to(cursor);
    }

    /// Das Wort ab Modellzeichen `zeichen` wählen (Doppelklick in der Liste).
    pub fn wort_waehlen(&mut self, zeichen: usize) {
        let k: Vec<char> = self.modell.klartext().chars().collect();
        let von = zeichen.min(k.len());
        let bis = (von..k.len())
            .find(|&i| k[i].is_whitespace())
            .unwrap_or(k.len());
        self.waehlen(von, bis);
    }

    /// Welche Knöpfe gedrückt sind (an der Auswahl bzw. Schreibmarke).
    pub fn gedrueckt(&self) -> Vec<FormatArt> {
        if self.quelltext {
            return Vec::new();
        }
        let (von, bis) = self.auswahl();
        self.modell.formate_bei(von, bis)
    }

    /// Den Inhalt nach einer Änderung des Modells neu setzen, Schreibmarke bzw. Auswahl
    /// `von..bis`. Bleibt der Klartext gleich (nur Formate), bleibt auch der Inhalt.
    fn neu_setzen(&mut self, von: usize, bis: usize) {
        let k = self.modell.klartext();
        if self.inhalt.text() != k {
            self.inhalt = Content::with_text(&k);
        }
        self.marke(von, bis);
    }

    /// Eine Aktion des Felds. Bewegungen gehen ans Feld (und vergessen eine geleerte
    /// Stelle), Änderungen über das Modell. `Err(ABGELEHNT)`, wenn das Modell ablehnt;
    /// dann bleibt alles.
    pub fn aktion(&mut self, a: Action) -> Result<(), &'static str> {
        if self.quelltext {
            // Eine Zeile: kein Zeilenumbruch (Enter heißt „Fertig“), Eingefügtes ohne.
            match a {
                Action::Edit(Edit::Enter) => {}
                Action::Edit(Edit::Paste(t)) if t.contains(['\n', '\r']) => {
                    let t = t.replace(['\n', '\r'], " ");
                    self.inhalt
                        .perform(Action::Edit(Edit::Paste(std::sync::Arc::new(t))));
                }
                a => self.inhalt.perform(a),
            }
            return Ok(());
        }
        match a {
            Action::Edit(e) => self.bearbeiten(e),
            Action::Scroll { .. } => {
                self.inhalt.perform(a);
                Ok(())
            }
            _ => {
                self.inhalt.perform(a);
                self.modell.anhaengig_vergessen();
                Ok(())
            }
        }
    }

    fn bearbeiten(&mut self, e: Edit) -> Result<(), &'static str> {
        let (von, bis) = self.auswahl();
        let vorher = self.modell.len();
        let (ok, marke) = match e {
            Edit::Insert(c) => (self.modell.ersetzen(von, bis, &c.to_string()), None),
            Edit::Paste(t) => (self.modell.ersetzen(von, bis, &t), None),
            Edit::Backspace if von < bis => (self.modell.loeschen(von, bis), Some(von)),
            Edit::Backspace if von > 0 => (self.modell.loeschen(von - 1, von), Some(von - 1)),
            Edit::Delete if von < bis => (self.modell.loeschen(von, bis), Some(von)),
            Edit::Delete if von < vorher => (self.modell.loeschen(von, von + 1), Some(von)),
            // Enter heißt „Fertig“ (eigene Taste), Einrücken gibt es nicht.
            _ => return Ok(()),
        };
        if !ok {
            return Err(ABGELEHNT.t());
        }
        // Eingefügtes: hinter das Eingefügte (`bis` plus die Änderung der Länge).
        let marke = marke.unwrap_or_else(|| (bis + self.modell.len()).saturating_sub(vorher));
        self.neu_setzen(marke, marke);
        Ok(())
    }

    /// Knopf `art` auf die Auswahl (ohne Auswahl das Wort an der Schreibmarke). `false`,
    /// wenn das Modell ablehnt oder sich nichts ändert.
    pub fn formatieren(&mut self, art: FormatArt) -> bool {
        let (von, bis) = self.auswahl();
        let vorher = self.modell.len();
        if !self.modell.umschalten(von, bis, art) {
            return false;
        }
        self.nach_format(von, bis, vorher);
        true
    }

    /// „Format entfernen“ an der Auswahl (bzw. am Wort).
    pub fn format_entfernen(&mut self) -> bool {
        let (von, bis) = self.auswahl();
        let vorher = self.modell.len();
        if !self.modell.formatierung_entfernen(von, bis) {
            return false;
        }
        self.nach_format(von, bis, vorher);
        true
    }

    /// Nach einem Knopf: gleicher Text → gleiche Auswahl; sonst (Kurzschrift ersetzt die
    /// Auswahl, Kreismarke) die Schreibmarke hinter die Änderung.
    fn nach_format(&mut self, von: usize, bis: usize, vorher: usize) {
        let n = self.modell.len();
        if n == vorher {
            self.neu_setzen(von, bis);
        } else {
            let marke = (bis + n).saturating_sub(vorher);
            self.neu_setzen(marke, marke);
        }
    }

    /// Kreismarke `(○)` an der Schreibmarke.
    pub fn kreismarke(&mut self) -> bool {
        let p = self.schreibmarke();
        self.modell.kreismarke_einfuegen(p) && {
            self.neu_setzen(p + 1, p + 1);
            true
        }
    }

    /// Spaltentrenner (Tab) an der Schreibmarke.
    pub fn tab(&mut self) -> bool {
        let p = self.schreibmarke();
        self.modell.tab_einfuegen(p) && {
            self.neu_setzen(p + 1, p + 1);
            true
        }
    }

    /// Feld ↔ Quelltext. Zurück ins Feld geht nur, wenn sich der Quelltext ohne Klammern
    /// zeigen lässt und seit dem Umschalten nicht geändert wurde (sonst erst „Fertig“: die
    /// Einträge der Stellen ordnet dann der Text zu, nicht das Modell).
    pub fn quelltext_umschalten(&mut self) -> Result<(), String> {
        if !self.quelltext && unsicher::markiert(&self.modell) {
            return Err(MARKIERT.t().into());
        }
        if !self.quelltext {
            self.quelltext = true;
            self.inhalt = Content::with_text(&self.modell.zu_auszeichnung());
            return Ok(());
        }
        let text = self.inhalt.text();
        if let Err(e) = Zeilenmodell::aus_auszeichnung(&text) {
            return Err(trf!(
                "Diese Zeile lässt sich nicht ohne Klammern zeigen ({}) – sie bleibt im Quelltext.",
                "This line cannot be shown without brackets ({}) – it stays in the source text.",
                e.grund
            ));
        }
        if text != self.modell.zu_auszeichnung() {
            return Err(
                tr!("Im Quelltext geändert – erst mit „Fertig“ übernehmen, dann ohne Klammern weiter.", "Changed in the source text – apply with “Done” first, then continue without brackets.")
                    .into(),
            );
        }
        self.quelltext = false;
        let n = self.modell.len();
        self.inhalt = Content::with_text(&self.modell.klartext());
        self.marke(n, n);
        Ok(())
    }

    /// Neuer Quelltext (wie eine Eingabe im Quelltextfeld; ohne Zeilenumbrüche).
    pub fn quelltext_setzen(&mut self, s: &str) {
        if self.quelltext {
            self.inhalt = Content::with_text(&s.replace(['\n', '\r'], " "));
            self.inhalt
                .perform(Action::Move(text_editor::Motion::DocumentEnd));
        }
    }

    /// Ist der Quelltext unverändert die Auszeichnung des Modells (darstellbare Zeile)?
    /// Dann übernimmt „Fertig“ über das Modell (mit der Herkunft der Stellen).
    fn quelltext_wie_modell(&self) -> bool {
        self.nicht_darstellbar().is_none() && self.inhalt.text() == self.modell.zu_auszeichnung()
    }

    /// Wie weit die Auswahl vom linken Rand des Felds beginnt (Festbreitenschrift), für
    /// die Mini-Leiste; das Feld ist `feld_breite` breit. Passt die Zeile nicht ganz ins
    /// Feld, kann es waagerecht verschoben sein (die Verschiebung gibt iced nicht heraus):
    /// dann `FELD_RAND` (Feldanfang) statt einer falschen Stelle.
    pub fn auswahl_x(&self, feld_breite: f32) -> f32 {
        self.auswahl_x_bei(feld_breite, SCHRIFT)
    }

    /// [`Editor::auswahl_x`] in der Schriftgröße `schrift`.
    pub fn auswahl_x_bei(&self, feld_breite: f32, schrift: f32) -> f32 {
        let zeichen = crate::abschrift::ZEICHEN_BREITE * schrift;
        let ganz = 2.0 * FELD_RAND + self.modell.len() as f32 * zeichen;
        if ganz > feld_breite {
            return FELD_RAND;
        }
        let (von, _) = self.auswahl();
        FELD_RAND + von as f32 * zeichen
    }

    /// Das Feld: `text_editor` mit den Formaten als Farben. Im Quelltext derselbe
    /// `text_editor` mit denselben Tasten (↑/↓/Bild gehören dem Feld, Enter = Fertig,
    /// Esc = Abbrechen), ohne Farben.
    pub fn ansicht(&self) -> Element<'_, Message> {
        self.ansicht_bei(SCHRIFT)
    }

    /// [`Editor::ansicht`] in der Schriftgröße `schrift` der Liste (auch im Quelltext);
    /// das Feld ist so hoch wie die Zeile ([`feld_hoehe`]).
    pub fn ansicht_bei(&self, schrift: f32) -> Element<'_, Message> {
        let (klartext, bereiche) = if self.quelltext {
            (self.inhalt.text(), Vec::new())
        } else {
            let b = self
                .modell
                .bereiche()
                .into_iter()
                .map(|(r, arten)| {
                    (
                        self.modell.index_zu_byte(r.start)..self.modell.index_zu_byte(r.end),
                        Formate(arten),
                    )
                })
                .collect();
            (self.modell.klartext(), b)
        };
        iced::widget::text_editor(&self.inhalt)
            .id(EDITOR)
            .on_action(Message::EditorAktion)
            .key_binding(tasten)
            .font(stil::MONO)
            .size(schrift)
            .padding([3.0, FELD_RAND])
            .height(Length::Fixed(feld_hoehe(schrift)))
            .wrapping(Wrapping::None)
            .style(feld_stil)
            .highlight_with::<Formatfarben>((klartext, bereiche), formatfarbe)
            .into()
    }
}

/// Waagerechter Innenrand des Felds.
pub const FELD_RAND: f32 = 6.0;
/// Höhe des Felds (in der Zeile der Liste) in der Standardschrift.
pub const FELD_HOEHE: f32 = 28.0;

/// Höhe des Felds bei der Schriftgröße `schrift`: 4 weniger als die Zeile
/// ([`crate::abschrift::zeile_hoehe`]; 14 → [`FELD_HOEHE`]).
pub fn feld_hoehe(schrift: f32) -> f32 {
    crate::abschrift::zeile_hoehe(schrift) - 4.0
}

fn feld_stil(_: &Theme, s: text_editor::Status) -> text_editor::Style {
    let fokus = matches!(s, text_editor::Status::Focused { .. });
    text_editor::Style {
        background: stil::FLAECHE.into(),
        border: Border {
            color: if fokus { stil::BLAU } else { stil::RAND },
            width: 1.0,
            radius: 4.0.into(),
        },
        placeholder: stil::GEDAEMPFT,
        value: stil::TINTE,
        selection: stil::WASSER,
    }
}

/// Tasten im Feld (pruefen.html:1987-1995): Enter = Fertig, Cmd/Strg+⇧+Enter = Zeile an der
/// Schreibmarke teilen (Task 25a), Esc = Abbrechen, Tab = Spalte,
/// Strg/Cmd+U = unterstrichen, Strg/Cmd+F = falsch gelesen (R34). Kopieren, Ausschneiden,
/// Einfügen und Alles wählen wie üblich; andere Strg/Cmd-Kürzel (Speichern, Rückgängig …)
/// nimmt das Feld nicht, sie gehen an die App. Sonst die Tasten des `text_editor` (auch
/// ↑/↓/Bild↑/Bild↓: mit Fokus gehören sie dem Feld, nicht der Liste).
fn tasten(k: KeyPress) -> Option<Binding<Message>> {
    if !matches!(k.status, text_editor::Status::Focused { .. }) {
        return None;
    }
    if let Some(m) = feldtaste(&k.key, k.modifiers) {
        return Some(Binding::Custom(m));
    }
    match k.key.as_ref() {
        keyboard::Key::Character(c) if k.modifiers.command() => match c.to_lowercase().as_str() {
            "c" | "x" | "v" | "a" => Binding::from_key_press(k),
            _ => None,
        },
        _ => Binding::from_key_press(k),
    }
}

/// Die eigenen Tasten des Feldes (ohne die üblichen des `text_editor`): Nachricht der App
/// oder `None`. Auch für Hilfe › Tastenkürzel ([`crate::hilfe`]).
pub fn feldtaste(key: &keyboard::Key, modifiers: keyboard::Modifiers) -> Option<Message> {
    let befehl = modifiers.command();
    let umschalt = modifiers.shift();
    match key.as_ref() {
        // Task 25a: Zeile an der Schreibmarke teilen.
        keyboard::Key::Named(Named::Enter) if befehl && umschalt => Some(Message::ZeileTeilen),
        keyboard::Key::Named(Named::Enter) => Some(Message::EditorFertig),
        keyboard::Key::Named(Named::Escape) => Some(Message::EditorAbbrechen),
        keyboard::Key::Named(Named::Tab) if !befehl && !umschalt => Some(Message::TabEinfuegen),
        keyboard::Key::Character(c) if befehl => match c.to_lowercase().as_str() {
            "u" if !umschalt => Some(Message::Formatieren(FormatArt::Unterstrichen)),
            "f" if !umschalt => Some(Message::Formatieren(FormatArt::Falsch)),
            "i" if !umschalt => Some(Message::Formatieren(FormatArt::IchUnsicher)),
            _ => None,
        },
        _ => None,
    }
}

/// Formate eines Bereichs (Ausgabe von [`Formatfarben`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Formate(pub Vec<FormatArt>);

/// Highlighter des Felds: die Bereiche aus [`Zeilenmodell::bereiche`] (Byte-Bereiche im
/// Klartext) als Farben, wie die Liste (Task 22): unsicher bernsteinfarben, falsch gelesen
/// und rote Tinte rot, Kurzschrift violett, aus Kurzschrift kursiv blau, Bleistift und
/// gestrichen gedämpft, darüber/darunter dunkelblau, umrahmt/eingekreist dunkler;
/// unterstrichen und doppelt halbfett. Die Einstellungen tragen den Klartext mit: Jede
/// Änderung des Texts färbt neu.
#[derive(Debug)]
pub struct Formatfarben {
    bereiche: Vec<(Range<usize>, Formate)>,
    zeile: usize,
}

impl highlighter::Highlighter for Formatfarben {
    type Settings = (String, Vec<(Range<usize>, Formate)>);
    type Highlight = Formate;
    type Iterator<'a> = std::vec::IntoIter<(Range<usize>, Formate)>;

    fn new(settings: &Self::Settings) -> Self {
        Formatfarben {
            bereiche: settings.1.clone(),
            zeile: 0,
        }
    }

    fn update(&mut self, settings: &Self::Settings) {
        self.bereiche = settings.1.clone();
        self.zeile = 0;
    }

    fn change_line(&mut self, line: usize) {
        self.zeile = self.zeile.min(line);
    }

    fn highlight_line(&mut self, _line: &str) -> Self::Iterator<'_> {
        let aus = if self.zeile == 0 {
            self.bereiche.clone()
        } else {
            Vec::new()
        };
        self.zeile += 1;
        aus.into_iter()
    }

    fn current_line(&self) -> usize {
        self.zeile
    }
}

/// Farbe und Schrift eines Bereichs (siehe [`Formatfarben`]).
pub fn formatfarbe(f: &Formate, _: &Theme) -> highlighter::Format<Font> {
    use FormatArt::*;
    let hat = |a: FormatArt| f.0.contains(&a);
    let color = if hat(Falsch) || hat(Rot) {
        Some(stil::ROT)
    } else if hat(IchUnsicher) {
        Some(stil::BERNSTEIN)
    } else if hat(Kurzschrift) {
        Some(stil::VIOLETT)
    } else if hat(AusKurzschrift) {
        Some(stil::BLAU)
    } else if hat(Blei) || hat(Gestrichen) {
        Some(stil::GEDAEMPFT)
    } else if hat(Darueber) || hat(Darunter) {
        Some(stil::BLAU_DUNKEL)
    } else if hat(Umrahmt) || hat(Kreis) {
        Some(stil::TEXT2)
    } else {
        None
    };
    let fett = hat(Unterstrichen) || hat(Doppelt);
    let kursiv = hat(AusKurzschrift);
    let font = (fett || kursiv).then_some(Font {
        weight: if fett {
            font::Weight::Semibold
        } else {
            font::Weight::Normal
        },
        style: if kursiv {
            font::Style::Italic
        } else {
            font::Style::Normal
        },
        ..stil::MONO
    });
    highlighter::Format { color, font }
}

/// Nummer `n` der Zeile `zi` für Titel und Rückgängig (sonst `zi + 1`).
pub fn zeilen_nummer(seite: &Seite, zi: usize) -> String {
    seite
        .zeile(zi)
        .and_then(|z| z.get("n"))
        .map(|n| match n {
            Value::String(s) => s.clone(),
            n => n.to_string(),
        })
        .unwrap_or_else(|| (zi + 1).to_string())
}

/// Knöpfe der eingeschalteten Zusätze für das Band und die Mini-Leiste.
pub fn zusatz_knoepfe(zusaetze: &[Box<dyn Zusatz>], k: &Kontext<'_>) -> Vec<Formatknopf> {
    zusaetze.iter().flat_map(|z| z.kontextknoepfe(k)).collect()
}

fn fokus() -> Task<Message> {
    operation::focus(EDITOR)
}

impl App {
    /// Der offene Editor im aktiven Tab, unabhängig vom Workspace (der Wechsel nach
    /// „Seiten“ übernimmt ihn; scheitert das, bleibt der Workspace).
    pub fn editor(&self) -> Option<&Editor> {
        self.projekt()?.offen.as_ref()?.editor.as_ref()
    }

    fn editor_mut(&mut self) -> Option<&mut Editor> {
        self.projekt_mut()?.offen.as_mut()?.editor.as_mut()
    }

    /// Nachrichten des Bearbeitens (siehe Moduldoku).
    pub(crate) fn editor_nachricht(&mut self, m: Message) -> Task<Message> {
        match m {
            Message::Bearbeiten(i) => self.bearbeiten(i, None),
            Message::WortDoppelklick { zeile, zeichen } => self.bearbeiten(zeile, Some(zeichen)),
            Message::EditorFertig => {
                self.editor_uebernehmen();
                Task::none()
            }
            Message::EditorAbbrechen => {
                if let Some(o) = self.projekt_mut().and_then(|t| t.offen.as_mut()) {
                    o.editor = None;
                }
                Task::none()
            }
            Message::EditorAktion(a) => {
                if let Some(e) = self.editor_mut()
                    && let Err(text) = e.aktion(a)
                {
                    self.melden(text, false, None);
                }
                Task::none()
            }
            Message::Formatieren(art) => self.formatieren_knopf(art),
            // Task 25h: ohne Zeileneditor wirken die Knöpfe auf der Spiegelseite.
            Message::FormatEntfernen if self.editor().is_none() => {
                self.spiegel_formatieren(None);
                Task::none()
            }
            Message::KreismarkeEinfuegen | Message::TabEinfuegen if self.editor().is_none() => {
                self.spiegel_zeichen(matches!(m, Message::KreismarkeEinfuegen));
                Task::none()
            }
            Message::FormatEntfernen => self.knopf(
                |e| e.format_entfernen(),
                tr!(
                    "Hier ist keine Formatierung.",
                    "There is no formatting here."
                ),
            ),
            Message::KreismarkeEinfuegen => self.knopf(Editor::kreismarke, ABGELEHNT.t()),
            Message::TabEinfuegen => self.knopf(Editor::tab, ABGELEHNT.t()),
            Message::QuelltextUmschalten => {
                let Some(e) = self.editor_mut() else {
                    return Task::none();
                };
                if let Err(text) = e.quelltext_umschalten() {
                    self.melden(text, false, None);
                }
                fokus()
            }
            Message::QuelltextGeaendert(s) => {
                if let Some(e) = self.editor_mut() {
                    e.quelltext_setzen(&s);
                }
                Task::none()
            }
            _ => Task::none(),
        }
    }

    /// Zeile `i` bearbeiten (Doppelklick, Enter); mit `wort` das Wort ab diesem
    /// Modellzeichen gewählt. Ist schon eine andere Zeile offen, wird sie erst übernommen.
    fn bearbeiten(&mut self, i: usize, wort: Option<usize>) -> Task<Message> {
        let Some(o) = self.navigierbar() else {
            return Task::none();
        };
        if i >= o.seite.zeilen_anzahl() {
            return Task::none();
        }
        if let Some(e) = o.editor.as_mut().filter(|e| e.zeile == i) {
            if let Some(z) = wort.filter(|_| !e.quelltext) {
                e.wort_waehlen(z);
            }
            return fokus();
        }
        if !self.editor_uebernehmen() || self.laedt_sperrt() {
            return Task::none();
        }
        let Some(o) = self.navigierbar() else {
            return Task::none();
        };
        let Some(z) = o.seite.zeile(i) else {
            return Task::none();
        };
        if mit_kurzschrift(z) {
            o.zeile_waehlen(Some(i));
            self.melden(KURZ_NICHT_IN_LISTE.t(), false, None);
            return Task::none();
        }
        let mut e = Editor::oeffnen(i, z);
        if let Some(zeichen) = wort.filter(|_| !e.quelltext) {
            e.wort_waehlen(zeichen);
        }
        o.zeile_waehlen(Some(i));
        o.editor = Some(e);
        let liste = o.sichtbar_halten();
        Task::batch([fokus(), liste])
    }

    /// Ein Knopf, der nur das Modell braucht; lehnt es ab, die Meldung `nein`.
    fn knopf(&mut self, f: impl FnOnce(&mut Editor) -> bool, nein: &str) -> Task<Message> {
        let Some(e) = self.editor_mut() else {
            return Task::none();
        };
        if e.quelltext {
            self.melden(IM_QUELLTEXT.t(), false, None);
        } else if !f(e) {
            self.melden(nein, false, None);
        }
        fokus()
    }

    /// Knopf „art“ (Band, Mini-Leiste, Strg/Cmd+U/F, Kontextmenü der
    /// Spiegelseite). Knöpfe, die nicht zum Kern gehören ([`KERN_FORMATE`]), gibt es nur,
    /// wenn ein eingeschalteter Zusatz sie anbietet (`Zusatz::kontextknoepfe`). Ohne
    /// Zeileneditor wirkt er auf der Spiegelseite (Task 25h), wenn sie eine Schreibmarke hat.
    pub(crate) fn formatieren_knopf(&mut self, art: FormatArt) -> Task<Message> {
        let spiegel = self.editor().is_none();
        if spiegel
            && self.navigierbar().is_none_or(|o| {
                o.schreibmarke
                    .as_ref()
                    .is_none_or(|s| s.schwebend.is_some())
            })
        {
            return Task::none();
        }
        if !KERN_FORMATE.contains(&art) {
            let angeboten = self.projekt().is_some_and(|t| {
                let k = Kontext {
                    projekt: &t.projekt,
                    seite: t.offen.as_ref(),
                    workspace: t.workspace,
                };
                zusatz_knoepfe(&t.zusaetze, &k).iter().any(|b| b.art == art)
            });
            if !angeboten {
                self.melden(
                    trf!(
                        "„{}“ ist in diesem Projekt nicht eingeschaltet.",
                        "“{}” is not turned on in this project.",
                        knopf_name(art)
                    ),
                    false,
                    None,
                );
                return if spiegel { Task::none() } else { fokus() };
            }
        }
        if spiegel {
            self.spiegel_formatieren(Some(art));
            return Task::none();
        }
        let nein = trf!(
            "„{}“ geht hier nicht, ohne Auszeichnung zu verlieren.",
            "“{}” is not possible here without losing markup.",
            knopf_name(art)
        );
        self.knopf(|e| e.formatieren(art), &nein)
    }

    /// Übernimmt den Editor des aktiven Tabs (siehe [`App::editor_uebernehmen_in`]).
    pub(crate) fn editor_uebernehmen(&mut self) -> bool {
        match self.projekt().map(|t| t.id) {
            Some(id) => self.editor_uebernehmen_in(id),
            None => true,
        }
    }

    /// „Fertig“ im Tab `tab`: `true`, wenn danach kein Editor mehr offen ist (übernommen
    /// oder nichts zu übernehmen). Gesperrt (eine andere Seite lädt, Notfassung offen,
    /// Notablage wird gelesen) oder die Zeile inzwischen anders geändert: Meldung, der
    /// Editor bleibt mit seinem Text, `false`.
    pub(crate) fn editor_uebernehmen_in(&mut self, tab: u64) -> bool {
        // Task 25h: auch die offene Zeile der Spiegelseite.
        if !self.spiegel_uebernehmen_in(tab) {
            return false;
        }
        let Some(t) = self.tab_mit_id(tab) else {
            return true;
        };
        let laedt = t.oeffnet.is_some();
        let Some(o) = t.offen.as_mut() else {
            return true;
        };
        let Some(e) = o.editor.as_ref() else {
            return true;
        };
        if laedt {
            self.melden(SEITE_LAEDT.t(), false, None);
            return false;
        }
        if o.gesperrt() {
            self.notfassung_melden();
            return false;
        }
        // R55: die Zeile über ihre id (nach „Neu laden“ kann der Index ein anderer sein)
        let zi = match &e.id {
            Some(id) => (0..o.seite.zeilen_anzahl()).find(|&i| {
                o.seite
                    .zeile(i)
                    .and_then(|z| z.get("id"))
                    .and_then(Value::as_str)
                    == Some(id.as_str())
            }),
            None => Some(e.zeile),
        };
        let Some(zi) = zi else {
            let text = e.text_fuer_meldung();
            self.melden(
                trf!(
                    "{ZEILE_WEG} Dein Text: „{text}“",
                    "{ZEILE_WEG} Your text: “{text}”"
                ),
                true,
                None,
            );
            return false;
        };
        let mut probe = o.seite.clone();
        let mut getippt = Vec::new();
        let ergebnis = if e.quelltext && !e.quelltext_wie_modell() {
            unsicher::quelltext_uebernehmen(&mut probe, zi, &e.alt_text, &e.inhalt.text())
        } else {
            let z_alt = o.seite.zeile(zi).cloned().unwrap_or_default();
            let vorher = unsicher::stellen_vorher(&e.alt_text, z_alt.get("unsicher"));
            let stellen = unsicher::stellen_mitnehmen(&vorher, &e.modell);
            unsicher::feld_uebernehmen(&mut probe, zi, &e.alt_text, &e.modell).map(|mut u| {
                if u.geaendert {
                    getippt = unsicher::getippte_uebernehmen(&mut probe, zi, &stellen);
                }
                if !getippt.is_empty() && u.woerter.is_some() {
                    let text = probe.zeile(zi).and_then(|z| z.get("text"));
                    u.woerter = text
                        .and_then(Value::as_str)
                        .and_then(|t| woerter_ohne_kurzschrift(&z_alt, t));
                }
                u
            })
        };
        match ergebnis {
            Err(text) => {
                self.melden(text, true, None);
                false
            }
            Ok(Uebernahme {
                geaendert: false, ..
            }) => {
                o.editor = None;
                true
            }
            Ok(Uebernahme { woerter, .. }) => {
                let n = zeilen_nummer(&o.seite, zi);
                o.editor = None;
                // Die Zusätze finden die bearbeitete Zeile als gewählte.
                o.zeile_waehlen(Some(zi));
                o.aendern_als(&trf!("Zeile {n} bearbeitet", "Line {n} edited"), |s| {
                    *s = probe
                });
                if let Some((alt, neu)) = woerter {
                    self.wort_geaendert(tab, zi, &alt, &neu);
                }
                self.gelesene_anbieten(tab, &getippt);
                true
            }
        }
    }

    /// Das Wortpaar an `nach_wortaenderung` aller eingeschalteten Zusätze (über den
    /// zentralen Änderungsweg, also im selben Rückgängig-Schritt); steht das alte Wort
    /// anderswo, bietet der Dialog „Fundstellen“ diese Zeilen an (Task 29).
    pub(crate) fn wort_geaendert(&mut self, tab: u64, zi: usize, alt: &str, neu: &str) {
        let Some(t) = self.tab_mit_id(tab) else {
            return;
        };
        let workspace = t.workspace;
        let ProjektTab {
            projekt,
            zusaetze,
            offen,
            ..
        } = &mut *t;
        for z in zusaetze.iter_mut() {
            let mut k = KontextMut::neu(projekt, offen.as_mut(), workspace);
            z.nach_wortaenderung(&mut k, alt, neu);
        }
        self.ersetzen_anbieten(tab, zi, alt, neu);
    }

    /// Vor dem Wechseln oder Schließen (R38): offene Editoren der betroffenen Tabs
    /// übernehmen. `false`, wenn einer nicht übernommen werden konnte (Meldung steht).
    pub(crate) fn editoren_uebernehmen(&mut self, tabs: &[u64]) -> bool {
        tabs.iter().all(|&id| self.editor_uebernehmen_in(id))
    }

    /// Ids aller Projekt-Tabs.
    pub(crate) fn tab_ids(&self) -> Vec<u64> {
        self.tabs
            .iter()
            .filter_map(|t| match t {
                Tab::Projekt(p) => Some(p.id),
                Tab::Start => None,
            })
            .collect()
    }
}
