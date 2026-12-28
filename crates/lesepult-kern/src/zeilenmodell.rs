//! Zeilenmodell für das Bearbeiten ohne Klammern.
//!
//! Eine Zeile als Folge von Zeichen, jedes mit seinen Formaten (außen zuerst). Die
//! Formate kommen im Editor von Knöpfen (`#editleiste` in `pruefen.html:367-389`),
//! nicht aus getippten Klammern. Das Modell wandelt **verlustfrei** in die
//! Auszeichnung (`FORMAT.md`, „Auszeichnung im Text“) und zurück:
//!
//! * [`aus_auszeichnung`] nimmt nur Zeilen an, für die
//!   `zu_auszeichnung(aus_auszeichnung(t)) == t` gilt; sonst kommt
//!   [`NichtDarstellbar`] und die Oberfläche öffnet die Zeile im Quelltext.
//! * Jede Bearbeitung prüft ihr Ergebnis: Ließe sich die neue Auszeichnung nicht
//!   wieder genau so lesen, bleibt das Modell unverändert und die Methode gibt
//!   `false` zurück. So kann keine Bearbeitung Auszeichnung verlieren.
//!
//! **Stellen (Einheit):** Alle Positionen (`pos`, `von`, `bis`, die Bereiche aus
//! [`Zeilenmodell::bereiche`]) zählen **Modellzeichen**, nicht Bytes. Ein
//! Modellzeichen ist ein Zeichen von [`Zeilenmodell::klartext`]; `\t` (Spalte),
//! `∿` (Kurzschrift, ungelesen, `⟨?⟩`) und `○` (Kreismarke, `(○)`) sind je
//! **ein** unteilbares Zeichen, `[?]` ist ein `?`. Für Byte-Offsets (sonst
//! überall im Kern) gibt es [`Zeilenmodell::index_zu_byte`] und
//! [`Zeilenmodell::byte_zu_index`]. Zu große Stellen werden auf das Zeilenende
//! geklemmt, vertauschte `von`/`bis` getauscht; keine Methode stürzt ab.
//!
//! Kurzschrift wird nie gelesen: `∿` steht für ein ungelesenes Wortbild, das Modell
//! trägt es nur mit.

use crate::auszeichnung::{Format, Teil, zerlegen};
use regex::Regex;
use std::ops::Range;
use std::sync::LazyLock;

/// Knöpfe der Formatleiste, Reihenfolge wie `#editleiste` (`pruefen.html:371-384`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FormatArt {
    /// „ich unsicher“ (`data-f="unsicher"`): `[?…]`, Vermerk `pruefer`.
    IchUnsicher,
    /// „falsch gelesen“ (`data-f="falsch"`): ebenfalls `[?…]` im Text; „falsch“
    /// steht nur im `unsicher`-Eintrag (`falsch: true`, siehe [`Vermerk`]).
    Falsch,
    /// „unterstrichen“ (`u1`): `_…_`.
    Unterstrichen,
    /// „doppelt“ (`u2`): `__…__`.
    Doppelt,
    /// „Bleistift“ (`blei`): `{blei:…}`.
    Blei,
    /// „rot“ (`rot`): `{rot:…}`.
    Rot,
    /// „∿ Kurzschrift“ (`ks`): ersetzt die Auswahl durch `⟨?⟩` (`∿`).
    Kurzschrift,
    /// „aus Kurzschrift“ (`aufl`): `⟨…⟩`.
    AusKurzschrift,
    /// „gestrichen“ (`s`): `[-…-]`.
    Gestrichen,
    /// „darüber“ (`ein`): `[^…^]`.
    Darueber,
    /// „darunter“ (`unter`): `[v…v]`.
    Darunter,
    /// „umrahmt“ (`rahmen`): `[□…]`.
    Umrahmt,
    /// „K“ eingekreist (`kreis`): `(○…)`; ohne Auswahl Kreismarke `(○)`.
    Kreis,
}

impl FormatArt {
    /// Alle Knöpfe in der Reihenfolge der Leiste.
    pub const ALLE: [FormatArt; 13] = [
        FormatArt::IchUnsicher,
        FormatArt::Falsch,
        FormatArt::Unterstrichen,
        FormatArt::Doppelt,
        FormatArt::Blei,
        FormatArt::Rot,
        FormatArt::Kurzschrift,
        FormatArt::AusKurzschrift,
        FormatArt::Gestrichen,
        FormatArt::Darueber,
        FormatArt::Darunter,
        FormatArt::Umrahmt,
        FormatArt::Kreis,
    ];
}

/// Die Zeile lässt sich im Feld ohne Klammern nicht verlustfrei zeigen; sie wird
/// im Quelltext bearbeitet.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{}", trf!("Zeile nicht ohne Klammern darstellbar: {grund}", "Line cannot be shown without brackets: {grund}", grund = .grund))]
pub struct NichtDarstellbar {
    /// Was nicht geht (für die Meldung).
    pub grund: String,
}

/// Was der Prüfer an einer unsicheren Stelle `[?…]` vermerkt hat. Es steht nicht im
/// Text, sondern im `unsicher`-Eintrag der Stelle (`FORMAT.md`); [`aus_auszeichnung`]
/// setzt alle auf „nur die Maschine“ (`Default`). Mit den Vermerken der Seite liest
/// `unsicher::zeilenmodell_lesen` (Task 12); sie gelten dann zugleich als
/// Anfangs-Vermerke ([`Stelle::vermerk_start`]). Danach ändert sie nur
/// [`Zeilenmodell::umschalten`] (der Knopf, wie in der Web-App); es gibt keinen
/// öffentlichen Setter, der den Anfang berühren könnte (R26):
///
/// ```compile_fail
/// let mut m = lesepult_kern::zeilenmodell::aus_auszeichnung("[?a]").unwrap();
/// m.vermerk_laden(0, Default::default());
/// ```
///
/// Nach dem Bearbeiten liefert [`Zeilenmodell::stellen`] Vermerk, Anfang und Herkunft
/// je Stelle für den Abgleich.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Vermerk {
    /// `pruefer: true`: auch der Prüfer ist unsicher (Klasse `mensch`).
    pub pruefer: bool,
    /// `maschine: false`: nur der Prüfer hat die Stelle angelegt (`nurmensch`).
    pub nur_pruefer: bool,
    /// `falsch: true`: vom Prüfer als falsch gelesen markiert.
    pub falsch: bool,
}

impl Vermerk {
    /// Die Regel der Knöpfe „ich unsicher“ ([`FormatArt::IchUnsicher`]) und „falsch
    /// gelesen“ ([`FormatArt::Falsch`]) an einer **vorhandenen** Stelle
    /// (`pruefen.html:2063-2085`). Gibt `true` zurück, wenn die Stelle nach der Regel
    /// ganz wegfallen soll (sie war nur dafür angelegt):
    /// * „falsch gelesen“: an → `falsch`; aus → nicht mehr `falsch`, weg, wenn nur der
    ///   Prüfer die Stelle angelegt hat und nicht selbst unsicher ist;
    /// * „ich unsicher“: an → `pruefer`; aus → nicht mehr `pruefer`, außer die Stelle
    ///   hat nur der Prüfer angelegt: dann weg (der Vermerk bleibt unverändert).
    ///
    /// Andere Knöpfe ändern nichts (`false`). Einzige Fassung der Regel: das Modell
    /// ([`Zeilenmodell::umschalten`]) und die Knöpfe der Stelle (`unsicher`, Task 12)
    /// rufen beide diese Methode auf.
    pub fn umschalten(&mut self, art: FormatArt) -> bool {
        match art {
            FormatArt::Falsch if self.falsch => {
                self.falsch = false;
                self.nur_pruefer && !self.pruefer
            }
            FormatArt::Falsch => {
                self.falsch = true;
                false
            }
            FormatArt::IchUnsicher if !self.pruefer => {
                self.pruefer = true;
                false
            }
            FormatArt::IchUnsicher if self.nur_pruefer => true,
            FormatArt::IchUnsicher => {
                self.pruefer = false;
                false
            }
            _ => false,
        }
    }
}

/// Ergebnis von [`Zeilenmodell::teilstelle`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Teilstelle {
    /// **Modellzeichen**-Stelle der Teilung (`≤ pos`; vor einer Stelle, in der `pos` lag).
    pub pos: usize,
    /// Die Auszeichnung ohne die Formate, die über die Teilstelle reichen.
    pub ohne_formate: String,
    /// Byte-Stelle der Teilung in `ohne_formate`.
    pub byte: usize,
}

/// Eine Stelle `[?…]` der Zeile, wie [`Zeilenmodell::stellen`] sie liefert.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stelle {
    /// **Modellzeichen**-Bereich der Stelle.
    pub bereich: Range<usize>,
    /// Vermerke des Prüfers.
    pub vermerk: Vermerk,
    /// Index `k` der Stelle in der gelesenen Zeile ([`aus_auszeichnung`]), durch alle
    /// Bearbeitungen mitgetragen; `None` für neu angelegte Stellen und den rechten
    /// Teil einer Teilung (bleibt links nichts, behält der rechte Rest die Herkunft,
    /// R25). Darüber ordnet der Abgleich (Task 12) die
    /// `unsicher`-Einträge zu, nicht über den Text.
    pub herkunft: Option<usize>,
    /// Vermerk beim Öffnen (aus `unsicher::zeilenmodell_lesen`, sonst `Default`);
    /// der Abgleich schreibt nur Vermerke, die sich dagegen geändert haben (R23).
    pub vermerk_start: Vermerk,
}

/// Merker für eine durch [`Zeilenmodell::loeschen`] geleerte Stelle `[?…]` oder ein
/// geleertes `⟨…⟩`: das nächste [`Zeilenmodell::einfuegen`] an derselben Stelle
/// schreibt darin weiter (wie der Browser den Schreibstil hält).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Anhaengig {
    pos: usize,
    /// Formate des ersten gelöschten Zeichens; verschwundene Stellen tragen eine
    /// Platzhalternummer aus `verschwunden`.
    formate: Vec<Fmt>,
    /// Platzhalternummer, Vermerk, Herkunft und Anfangs-Vermerk verschwundener Stellen.
    verschwunden: Vec<(usize, Vermerk, Option<usize>, Vermerk)>,
}

/// Eine Auszeichnung auf einem Modellzeichen.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Fmt {
    /// `[?…]`; `stelle` zählt die Stellen in Textreihenfolge ab 0 (= Index in
    /// `unsicher`), `leer` bei `[?]` (Inhalt ist dann genau ein `?`).
    Unsicher {
        stelle: usize,
        leer: bool,
    },
    AusKurzschrift,
    Gestrichen,
    Darueber,
    Darunter,
    Umrahmt,
    Kreis,
    Unterstrichen,
    Doppelt,
    Rot,
    Blei,
    /// `[vorher→…]`; nur übernommen, kein Knopf legt es an.
    Ueberschrieben {
        vorher: String,
    },
}

impl Fmt {
    fn oeffnen(&self) -> String {
        match self {
            Fmt::Unsicher { .. } => "[?".into(),
            Fmt::AusKurzschrift => "⟨".into(),
            Fmt::Gestrichen => "[-".into(),
            Fmt::Darueber => "[^".into(),
            Fmt::Darunter => "[v".into(),
            Fmt::Umrahmt => "[□".into(),
            Fmt::Kreis => "(○".into(),
            Fmt::Unterstrichen => "_".into(),
            Fmt::Doppelt => "__".into(),
            Fmt::Rot => "{rot:".into(),
            Fmt::Blei => "{blei:".into(),
            Fmt::Ueberschrieben { vorher } => format!("[{vorher}→"),
        }
    }

    fn schliessen(&self) -> &'static str {
        match self {
            Fmt::Unsicher { .. } | Fmt::Umrahmt | Fmt::Ueberschrieben { .. } => "]",
            Fmt::AusKurzschrift => "⟩",
            Fmt::Gestrichen => "-]",
            Fmt::Darueber => "^]",
            Fmt::Darunter => "v]",
            Fmt::Kreis => ")",
            Fmt::Unterstrichen => "_",
            Fmt::Doppelt => "__",
            Fmt::Rot | Fmt::Blei => "}",
        }
    }

    /// Knopf, der dieses Format setzt (ohne Unsicher und Überschrieben).
    fn knopf(&self) -> Option<FormatArt> {
        Some(match self {
            Fmt::AusKurzschrift => FormatArt::AusKurzschrift,
            Fmt::Gestrichen => FormatArt::Gestrichen,
            Fmt::Darueber => FormatArt::Darueber,
            Fmt::Darunter => FormatArt::Darunter,
            Fmt::Umrahmt => FormatArt::Umrahmt,
            Fmt::Kreis => FormatArt::Kreis,
            Fmt::Unterstrichen => FormatArt::Unterstrichen,
            Fmt::Doppelt => FormatArt::Doppelt,
            Fmt::Rot => FormatArt::Rot,
            Fmt::Blei => FormatArt::Blei,
            Fmt::Unsicher { .. } | Fmt::Ueberschrieben { .. } => return None,
        })
    }

    /// Einfaches Format eines Knopfs (nicht Unsicher, Falsch, Kurzschrift).
    fn von_knopf(art: FormatArt) -> Option<Fmt> {
        Some(match art {
            FormatArt::AusKurzschrift => Fmt::AusKurzschrift,
            FormatArt::Gestrichen => Fmt::Gestrichen,
            FormatArt::Darueber => Fmt::Darueber,
            FormatArt::Darunter => Fmt::Darunter,
            FormatArt::Umrahmt => Fmt::Umrahmt,
            FormatArt::Kreis => Fmt::Kreis,
            FormatArt::Unterstrichen => Fmt::Unterstrichen,
            FormatArt::Doppelt => Fmt::Doppelt,
            FormatArt::Rot => Fmt::Rot,
            FormatArt::Blei => Fmt::Blei,
            FormatArt::IchUnsicher | FormatArt::Falsch | FormatArt::Kurzschrift => return None,
        })
    }

    fn gleiche_art(&self, anderes: &Fmt) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(anderes)
    }
}

/// Was ein Modellzeichen ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Inhalt {
    Text(char),
    /// `\t`
    Tab,
    /// `⟨?⟩`, gezeigt als `∿`
    KurzOffen,
    /// `(○)`, gezeigt als `○`
    Kreismarke,
}

impl Inhalt {
    fn zeichen(self) -> char {
        match self {
            Inhalt::Text(c) => c,
            Inhalt::Tab => '\t',
            Inhalt::KurzOffen => '∿',
            Inhalt::Kreismarke => '○',
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Zeichen {
    inhalt: Inhalt,
    /// außen zuerst; ein Tab trägt nie Formate (`zerlegen` gibt ihm keine)
    formate: Vec<Fmt>,
}

/// Zeichen, die im Modell nie als Text stehen: sie gehören zur Auszeichnung oder
/// sind Platzhalter der Einheiten (und U+E000–U+E003, Platzhalter von `zerlegen`).
fn verboten(c: char) -> bool {
    matches!(
        c,
        '[' | ']' | '⟨' | '⟩' | '{' | '}' | '_' | '○' | '∿' | '\u{E000}'..='\u{E003}'
    )
}

/// Eingabe bereinigen wie beim Einfügen: `\r\n\t`-Folgen werden ein Leerzeichen,
/// Zeichen der Auszeichnung fallen weg.
fn bereinigen(s: &str) -> Vec<Inhalt> {
    let mut aus = Vec::new();
    let mut umbruch = false;
    for c in s.chars() {
        if matches!(c, '\r' | '\n' | '\t') {
            if !umbruch {
                aus.push(Inhalt::Text(' '));
            }
            umbruch = true;
            continue;
        }
        umbruch = false;
        if !verboten(c) {
            aus.push(Inhalt::Text(c));
        }
    }
    aus
}

fn mit_formaten<'a>(
    inhalte: &'a [Inhalt],
    formate: &'a [Fmt],
) -> impl Iterator<Item = Zeichen> + 'a {
    inhalte.iter().map(move |&inhalt| Zeichen {
        inhalt,
        formate: formate.to_vec(),
    })
}

fn gemeinsam(a: &[Fmt], b: &[Fmt]) -> usize {
    a.iter().zip(b).take_while(|(x, y)| x == y).count()
}

/// Eine Zeile als Zeichen mit Formaten. Siehe Moduldoku: alle Stellen sind
/// **Modellzeichen-Indizes**, keine Bytes.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Zeilenmodell {
    zeichen: Vec<Zeichen>,
    /// je Stelle `[?…]` (Index = Stelle in Textreihenfolge)
    vermerke: Vec<Vermerk>,
    /// je Stelle: `k` beim Lesen (siehe [`Stelle::herkunft`])
    herkunft: Vec<Option<usize>>,
    /// je Stelle: Vermerk beim Öffnen (siehe [`Stelle::vermerk_start`])
    start: Vec<Vermerk>,
    /// geleerte Stelle, bis zur nächsten Bearbeitung
    anhaengig: Option<Anhaengig>,
}

/// Liest eine Zeile (wie [`Zeilenmodell::aus_auszeichnung`]).
pub fn aus_auszeichnung(text: &str) -> Result<Zeilenmodell, NichtDarstellbar> {
    Zeilenmodell::aus_auszeichnung(text)
}

fn nicht(grund: impl Into<String>) -> NichtDarstellbar {
    NichtDarstellbar {
        grund: grund.into(),
    }
}

impl Zeilenmodell {
    /// Liest eine Zeile aus der Auszeichnung (über [`zerlegen`], Task 10).
    ///
    /// `Ok` nur, wenn [`Zeilenmodell::zu_auszeichnung`] genau `text` zurückgibt.
    /// Sonst [`NichtDarstellbar`]: überkreuzte oder unvollständige Auszeichnung
    /// (`"[?a [-b]"`, `"_a [?b_ c]"`), lose Klammer- und Platzhalterzeichen als Text
    /// (`[ ] ⟨ ⟩ { } _ ○ ∿`), leere Auszeichnung (`[--]`, `[x→]`), Tabulator innerhalb
    /// einer Auszeichnung, Auszeichnung im alten Teil von `[alt→neu]` und zwei
    /// gleiche Auszeichnungen ohne Grenze (`_a__b_`, `[4→5][4→6]`). Nie wird still
    /// vereinheitlicht. Alle Vermerke sind `Default`.
    pub fn aus_auszeichnung(text: &str) -> Result<Zeilenmodell, NichtDarstellbar> {
        let m = Self::lesen(text)?;
        if m.zu_auszeichnung() != text {
            return Err(nicht(tr!(
                "Auszeichnung überkreuzt, leer, unvollständig oder ohne Grenze wiederholt",
                "Markup overlapping, empty, incomplete or repeated without a boundary"
            )));
        }
        Ok(m)
    }

    /// Zerlegen und in Modellzeichen umsetzen, ohne Rundlaufprüfung.
    fn lesen(text: &str) -> Result<Zeilenmodell, NichtDarstellbar> {
        let mut zeichen = Vec::new();
        for teil in zerlegen(text) {
            let (text, mut formate) = match teil {
                Teil::Tab => {
                    zeichen.push(Zeichen {
                        inhalt: Inhalt::Tab,
                        formate: Vec::new(),
                    });
                    continue;
                }
                Teil::Text { text, formate } => (text, formate),
            };
            let einheit = if text == "∿"
                && formate.ends_with(&[Format::AusKurzschrift, Format::KurzOffen])
            {
                Some(Inhalt::KurzOffen)
            } else if text.is_empty() && formate.ends_with(&[Format::Kreis, Format::Kreismarke]) {
                Some(Inhalt::Kreismarke)
            } else {
                None
            };
            if einheit.is_some() {
                formate.truncate(formate.len() - 2);
            }
            let mut fm = Vec::with_capacity(formate.len());
            for f in formate {
                fm.push(match f {
                    Format::Unsicher { k, leer } => Fmt::Unsicher { stelle: k, leer },
                    Format::AusKurzschrift => Fmt::AusKurzschrift,
                    Format::Gestrichen => Fmt::Gestrichen,
                    Format::Darueber => Fmt::Darueber,
                    Format::Darunter => Fmt::Darunter,
                    Format::Umrahmt => Fmt::Umrahmt,
                    Format::Kreis => Fmt::Kreis,
                    Format::Unterstrichen => Fmt::Unterstrichen,
                    Format::Doppelt => Fmt::Doppelt,
                    Format::Rot => Fmt::Rot,
                    Format::Blei => Fmt::Blei,
                    Format::Ueberschrieben { vorher } => Fmt::Ueberschrieben { vorher },
                    Format::KurzOffen | Format::Kreismarke => {
                        return Err(nicht(tr!(
                            "Kurzschrift oder Kreismarke in anderer Auszeichnung",
                            "Shorthand or circle mark inside other markup"
                        )));
                    }
                });
            }
            match einheit {
                Some(inhalt) => zeichen.push(Zeichen {
                    inhalt,
                    formate: fm,
                }),
                None => {
                    for c in text.chars() {
                        if verboten(c) {
                            return Err(nicht(trf!(
                                "„{c}“ steht als Text, nicht als Auszeichnung",
                                "“{c}” stands as text, not as markup"
                            )));
                        }
                        zeichen.push(Zeichen {
                            inhalt: Inhalt::Text(c),
                            formate: fm.clone(),
                        });
                    }
                }
            }
        }
        let mut m = Zeilenmodell {
            zeichen,
            ..Zeilenmodell::default()
        };
        m.ordnen();
        m.herkunft = (0..m.vermerke.len()).map(Some).collect();
        Ok(m)
    }

    /// Die Auszeichnung der Zeile (Format wie `FORMAT.md`).
    pub fn zu_auszeichnung(&self) -> String {
        self.auszeichnung_mit_stellen().0
    }

    /// **Modellzeichen-Index → Byte-Offset in [`Zeilenmodell::zu_auszeichnung`]**: hinter
    /// den Klammern, die vor Zeichen `i` schließen, und vor denen, die mit ihm öffnen
    /// (Task 25a: „Zeile teilen“ an der Schreibmarke). Liegt `i` in einer Auszeichnung,
    /// steht die Stelle in ihr. Hinter dem Ende: Länge der Auszeichnung.
    pub fn index_zu_text_byte(&self, i: usize) -> usize {
        let (text, stellen) = self.auszeichnung_mit_stellen();
        stellen.get(i).copied().unwrap_or(text.len())
    }

    /// Auszeichnung und je Modellzeichen die Byte-Stelle vor seinen neuen Klammern.
    fn auszeichnung_mit_stellen(&self) -> (String, Vec<usize>) {
        let mut aus = String::new();
        let mut stellen = Vec::with_capacity(self.zeichen.len());
        let mut offen: Vec<&Fmt> = Vec::new();
        for z in &self.zeichen {
            let g = offen
                .iter()
                .zip(&z.formate)
                .take_while(|(a, b)| **a == *b)
                .count();
            while offen.len() > g {
                if let Some(f) = offen.pop() {
                    aus.push_str(f.schliessen());
                }
            }
            stellen.push(aus.len());
            for f in &z.formate[g..] {
                aus.push_str(&f.oeffnen());
                offen.push(f);
            }
            match z.inhalt {
                // `[?]`: das gezeigte `?` steht nicht im Text
                Inhalt::Text('?')
                    if matches!(z.formate.last(), Some(Fmt::Unsicher { leer: true, .. })) => {}
                Inhalt::Text(c) => aus.push(c),
                Inhalt::Tab => aus.push('\t'),
                Inhalt::KurzOffen => aus.push_str("⟨?⟩"),
                Inhalt::Kreismarke => aus.push_str("(○)"),
            }
        }
        while let Some(f) = offen.pop() {
            aus.push_str(f.schliessen());
        }
        (aus, stellen)
    }

    /// Der sichtbare Text: ein `char` je Modellzeichen (`\t`, `∿`, `○`, `?` für `[?]`).
    pub fn klartext(&self) -> String {
        self.zeichen.iter().map(|z| z.inhalt.zeichen()).collect()
    }

    /// Anzahl der **Modellzeichen** (= `klartext().chars().count()`).
    pub fn len(&self) -> usize {
        self.zeichen.len()
    }

    /// Leere Zeile?
    pub fn is_empty(&self) -> bool {
        self.zeichen.is_empty()
    }

    /// **Modellzeichen-Index → Byte-Offset** in [`Zeilenmodell::klartext`]. Hinter dem
    /// Ende: Länge des Klartexts in Bytes.
    pub fn index_zu_byte(&self, i: usize) -> usize {
        self.zeichen
            .iter()
            .take(i)
            .map(|z| z.inhalt.zeichen().len_utf8())
            .sum()
    }

    /// **Byte-Offset in [`Zeilenmodell::klartext`] → Modellzeichen-Index**. `None`,
    /// wenn `b` keine Zeichengrenze ist oder hinter dem Ende liegt.
    pub fn byte_zu_index(&self, b: usize) -> Option<usize> {
        let mut byte = 0;
        for (i, z) in self.zeichen.iter().enumerate() {
            if byte == b {
                return Some(i);
            }
            byte += z.inhalt.zeichen().len_utf8();
        }
        (byte == b).then_some(self.zeichen.len())
    }

    /// Stellen `[?…]` in Textreihenfolge: **Modellzeichen**-Bereich, Vermerk und
    /// Herkunft. Welcher `unsicher`-Eintrag dazugehört, sagt [`Stelle::herkunft`].
    pub fn stellen(&self) -> Vec<Stelle> {
        let mut bereiche: Vec<Option<Range<usize>>> = vec![None; self.vermerke.len()];
        for (i, z) in self.zeichen.iter().enumerate() {
            for f in &z.formate {
                if let Fmt::Unsicher { stelle, .. } = f
                    && let Some(b) = bereiche.get_mut(*stelle)
                {
                    match b {
                        Some(r) => r.end = i + 1,
                        None => *b = Some(i..i + 1),
                    }
                }
            }
        }
        bereiche
            .into_iter()
            .zip(self.vermerke.iter().zip(&self.herkunft).zip(&self.start))
            .filter_map(|(b, ((v, h), st))| {
                b.map(|bereich| Stelle {
                    bereich,
                    vermerk: *v,
                    herkunft: *h,
                    vermerk_start: *st,
                })
            })
            .collect()
    }

    /// Den Merker einer geleerten Stelle (siehe [`Zeilenmodell::loeschen`]) vergessen,
    /// z. B. wenn die Schreibmarke woandershin springt: das nächste
    /// [`Zeilenmodell::einfuegen`] schreibt dann nicht mehr in der Stelle weiter.
    pub fn anhaengig_vergessen(&mut self) {
        self.anhaengig = None;
    }

    /// Vermerke je Stelle (Index = Stelle in Textreihenfolge).
    pub fn vermerke(&self) -> &[Vermerk] {
        &self.vermerke
    }

    /// Vermerk der Stelle `k` aus dem `unsicher`-Eintrag laden (nur beim Öffnen, durch
    /// `unsicher::zeilenmodell_lesen`): setzt aktuellen **und** Anfangs-Vermerk
    /// ([`Stelle::vermerk_start`]). Nicht öffentlich (R26): eine Änderung der Nutzer
    /// darüber gälte als Anfang und würde nie geschrieben. `false`, wenn es die Stelle
    /// nicht gibt.
    pub(crate) fn vermerk_laden(&mut self, k: usize, v: Vermerk) -> bool {
        self.anhaengig = None;
        match (self.vermerke.get_mut(k), self.start.get_mut(k)) {
            (Some(x), Some(st)) => {
                *x = v;
                *st = v;
                true
            }
            _ => false,
        }
    }

    /// Überschriebene Stücke `[alt→neu]`: **Modellzeichen**-Bereich des Neuen und
    /// das Alte (für den Highlighter; kein Knopf legt sie an).
    pub fn ueberschrieben(&self) -> Vec<(Range<usize>, String)> {
        let mut aus: Vec<(Range<usize>, String)> = Vec::new();
        for (i, z) in self.zeichen.iter().enumerate() {
            let Some(vorher) = z.formate.iter().find_map(|f| match f {
                Fmt::Ueberschrieben { vorher } => Some(vorher),
                _ => None,
            }) else {
                continue;
            };
            match aus.last_mut() {
                Some((r, v)) if r.end == i && v == vorher => r.end = i + 1,
                _ => aus.push((i..i + 1, vorher.clone())),
            }
        }
        aus
    }

    /// Gleiche Zeichen und Formate (Vermerke zählen nicht, sie stehen nicht im Text).
    pub fn gleicher_aufbau(&self, anderes: &Zeilenmodell) -> bool {
        self.zeichen == anderes.zeichen
    }

    /// Sichtbare Formate je Bereich für den Highlighter, **Modellzeichen**-Bereiche,
    /// nur formatierte, aufsteigend. Jede Stelle `[?…]` zeigt [`FormatArt::IchUnsicher`]
    /// (das Aussehen „unsicher“, gleich wer unsicher ist; Einzelheiten in
    /// [`Zeilenmodell::stellen`]), dazu [`FormatArt::Falsch`] bei `falsch`; `∿` ist
    /// [`FormatArt::Kurzschrift`], `○` [`FormatArt::Kreis`]. `[alt→neu]` steht in
    /// [`Zeilenmodell::ueberschrieben`].
    pub fn bereiche(&self) -> Vec<(Range<usize>, Vec<FormatArt>)> {
        let mut aus: Vec<(Range<usize>, Vec<FormatArt>)> = Vec::new();
        for (i, z) in self.zeichen.iter().enumerate() {
            let mut arten = Vec::new();
            for f in &z.formate {
                match f {
                    Fmt::Unsicher { stelle, .. } => {
                        arten.push(FormatArt::IchUnsicher);
                        if self.vermerke.get(*stelle).is_some_and(|v| v.falsch) {
                            arten.push(FormatArt::Falsch);
                        }
                    }
                    _ => arten.extend(f.knopf()),
                }
            }
            match z.inhalt {
                Inhalt::KurzOffen => arten.push(FormatArt::Kurzschrift),
                Inhalt::Kreismarke => arten.push(FormatArt::Kreis),
                _ => {}
            }
            arten.sort();
            arten.dedup();
            if arten.is_empty() {
                continue;
            }
            match aus.last_mut() {
                Some((r, a)) if r.end == i && *a == arten => r.end = i + 1,
                _ => aus.push((i..i + 1, arten)),
            }
        }
        aus
    }

    /// Welche Knöpfe gedrückt sind (`leisteZustand`/`FORMAT_PASST`,
    /// `pruefen.html:1986-1992`, `2115-2124`). `von`/`bis` sind **Modellzeichen**.
    /// Ohne Auswahl (`von == bis`) die Formate an der Schreibmarke, also des Zeichens
    /// links davon (am Zeilenanfang des ersten), wie `anchorNode` dort; mit Auswahl
    /// die Formate, die die ganze Auswahl umschließen (Rand ohne Leerraum, `,`, `;`,
    /// `:`). [`FormatArt::IchUnsicher`] nur bei Vermerk `pruefer`,
    /// [`FormatArt::Falsch`] nur bei `falsch`; [`FormatArt::Kurzschrift`] ist nie
    /// gedrückt.
    pub fn formate_bei(&self, von: usize, bis: usize) -> Vec<FormatArt> {
        let (v, b) = self.grenzen(von, bis);
        let formate = if v == b {
            v.checked_sub(1)
                .or((v < self.len()).then_some(v))
                .map(|i| self.zeichen[i].formate.clone())
                .unwrap_or_default()
        } else {
            let (a, b) = self.auswahl(v, b);
            self.praefix(a, b)
        };
        let mut arten = Vec::new();
        for f in formate {
            match f {
                Fmt::Unsicher { stelle, .. } => {
                    let v = self.vermerke.get(stelle).copied().unwrap_or_default();
                    if v.pruefer {
                        arten.push(FormatArt::IchUnsicher);
                    }
                    if v.falsch {
                        arten.push(FormatArt::Falsch);
                    }
                }
                f => arten.extend(f.knopf()),
            }
        }
        arten.sort();
        arten.dedup();
        arten
    }

    /// Text an der **Modellzeichen**-Stelle `pos` einfügen (Tippen und Einfügen).
    ///
    /// Eingefügtes bringt nie Formate mit: `\r`, `\n`, `\t` (auch mehrere) werden
    /// ein Leerzeichen (wie der `paste`-Handler, `pruefen.html:2166-2170`), Zeichen
    /// der Auszeichnung `[ ] ⟨ ⟩ { } _ ○ ∿` fallen weg. Der Text erbt die Formate des
    /// Zeichens links davon, wie der Browser im Textknoten weiterschreibt (R21):
    /// * Am rechten Rand einer Stelle `[?…]` oder eines `⟨…⟩` bleibt er drin, wenn
    ///   er mit einem Nicht-Leerzeichen beginnt (`[?Must]` + `er` → `[?Muster]`);
    ///   beginnt er mit Leerraum, kommt er außen hin (`[?x]` + ` ` → `[?x] `).
    /// * Hat das vorige [`Zeilenmodell::loeschen`] genau hier eine Stelle oder ein
    ///   `⟨…⟩` geleert, schreibt er darin weiter (dieselbe Stelle, Vermerk und
    ///   Herkunft bleiben).
    ///
    /// Ließe sich das so nicht verlustfrei schreiben (z. B. `)` in `(○…)`), werden von
    /// innen her Formate weggelassen. `false`, wenn nichts eingefügt wurde.
    pub fn einfuegen(&mut self, pos: usize, s: &str) -> bool {
        let anhaengig = self.anhaengig.take();
        let inhalte = bereinigen(s);
        let pos = pos.min(self.len());
        if let Some(anh) = anhaengig.filter(|a| a.pos == pos && !inhalte.is_empty())
            && self.versuch(|m| {
                let formate = m.wiederbeleben(&anh);
                m.zeichen.splice(pos..pos, mit_formaten(&inhalte, &formate));
                true
            })
        {
            return true;
        }
        self.einheiten_einfuegen(pos, &inhalte)
    }

    /// Die **Modellzeichen** `von..bis` durch `s` ersetzen (Überschreiben einer
    /// Auswahl). Der Ersatz übernimmt die Formate des ersten ersetzten Zeichens,
    /// auch dieselbe Stelle `[?…]` (Vermerk und Herkunft bleiben) und `⟨…⟩`; aus
    /// `[?]` wird eine gewöhnliche Stelle. `s` wird bereinigt wie bei
    /// [`Zeilenmodell::einfuegen`]; bleibt nichts übrig, ist es Löschen. Ohne Auswahl
    /// ist es Einfügen. Geht es so nicht verlustfrei, werden von innen her Formate
    /// weggelassen. `false`, wenn sich nichts ändert.
    pub fn ersetzen(&mut self, von: usize, bis: usize, s: &str) -> bool {
        let (a, b) = self.grenzen(von, bis);
        if a == b {
            return self.einfuegen(a, s);
        }
        let inhalte = bereinigen(s);
        if inhalte.is_empty() {
            return self.loeschen(a, b);
        }
        self.anhaengig = None;
        let mut formate = self.zeichen[a].formate.clone();
        for f in &mut formate {
            if let Fmt::Unsicher { leer, .. } = f {
                *leer = false;
            }
        }
        (0..=formate.len()).rev().any(|l| {
            self.versuch(|m| {
                m.zeichen
                    .splice(a..b, mit_formaten(&inhalte, &formate[..l]));
                true
            })
        })
    }

    /// Wo eine Zeile an der **Modellzeichen**-Stelle `pos` geteilt wird (Enter in der
    /// Spiegelseite, Task 25f, R69).
    ///
    /// Eine Stelle `[?…]`, ein `⟨…⟩` oder ein `[alt→neu]` wird nie geteilt: liegt `pos`
    /// darin, gilt der Anfang der äußersten solchen (die Stelle geht ganz in die neue
    /// Zeile). Reine Formate (unterstrichen, hochgestellt, gestrichen …) werden dagegen an
    /// `pos` geteilt: sie schließen links und öffnen rechts neu.
    ///
    /// Für `zeile_teilen` (Lage, Listen, Spalten der beiden Teile) kommt dazu die
    /// Auszeichnung **ohne** die Formate, die über die Teilstelle reichen, und die
    /// Byte-Stelle der Teilung darin; dort liegt dann keine Auszeichnung über der
    /// Schnittstelle, Stellen `[?…]` und `⟨?⟩` stehen unverändert darin.
    pub fn teilstelle(&self, pos: usize) -> Teilstelle {
        let n = self.len();
        let stelle = |f: &Fmt| {
            matches!(
                f,
                Fmt::Unsicher { .. } | Fmt::AusKurzschrift | Fmt::Ueberschrieben { .. }
            )
        };
        let mut q = pos.min(n);
        while q > 0 && q < n {
            let (l, r) = (&self.zeichen[q - 1].formate, &self.zeichen[q].formate);
            if l[..gemeinsam(l, r)].iter().any(stelle) {
                q -= 1;
            } else {
                break;
            }
        }
        let mut ohne = self.clone();
        if q > 0 && q < n {
            let g = gemeinsam(&ohne.zeichen[q - 1].formate, &ohne.zeichen[q].formate);
            for t in (0..g).rev() {
                let kopf = ohne.zeichen[q].formate[..=t].to_vec();
                ohne.auspacken(q, q, &kopf);
            }
        }
        let (text, stellen) = ohne.auszeichnung_mit_stellen();
        let byte = stellen.get(q).copied().unwrap_or(text.len());
        Teilstelle {
            pos: q,
            ohne_formate: text,
            byte,
        }
    }

    /// **Auszeichnung** an der **Modellzeichen**-Stelle `pos` einsetzen (Einfügen aus der
    /// Zwischenablage, Task 25f): `text` wird wie [`Zeilenmodell::aus_auszeichnung`]
    /// gelesen, seine Formate, `\t`, `∿` und `○` bleiben. Seine Stellen `[?…]` sind neu
    /// (ohne Herkunft, Vermerke `Default`). Wie bei [`Zeilenmodell::einfuegen`] erbt das
    /// Eingesetzte die Formate links davon (beginnt es mit Leerraum, nicht die am rechten
    /// Rand einer Stelle oder eines `⟨…⟩` endenden); geht das nicht verlustfrei, werden
    /// von innen her geerbte Formate weggelassen. Ab dem ersten `\t` (neue Spalte) wird
    /// nichts mehr geerbt. `false` (Modell unverändert), wenn `text` leer oder nicht
    /// darstellbar ist oder das Ergebnis nicht verlustfrei schreibbar wäre.
    pub fn auszeichnung_einfuegen(&mut self, pos: usize, text: &str) -> bool {
        self.auszeichnung_einfuegen_mit(pos, text, false)
    }

    /// Wie [`Zeilenmodell::auszeichnung_einfuegen`], aber nie **in** eine Stelle `[?…]`
    /// oder ein `⟨…⟩`, die links an `pos` enden (wie [`Zeilenmodell::einfuegen_aussen`]):
    /// hinter einem Kurzschrift-Platzhalter `∿` gerät Eingefügtes nie unsichtbar in die
    /// Stelle (E-I1).
    pub fn auszeichnung_einfuegen_aussen(&mut self, pos: usize, text: &str) -> bool {
        self.auszeichnung_einfuegen_mit(pos, text, true)
    }

    fn auszeichnung_einfuegen_mit(&mut self, pos: usize, text: &str, draussen: bool) -> bool {
        self.anhaengig = None;
        let Ok(neu) = Self::aus_auszeichnung(text) else {
            return false;
        };
        if neu.is_empty() {
            return false;
        }
        let pos = pos.min(self.len());
        let basis = self.vermerke.len();
        let stellen = neu.vermerke.len();
        let zeichen: Vec<Zeichen> = neu
            .zeichen
            .into_iter()
            .map(|mut z| {
                for f in &mut z.formate {
                    if let Fmt::Unsicher { stelle, .. } = f {
                        *stelle += basis;
                    }
                }
                z
            })
            .collect();
        let aussen = draussen || matches!(zeichen[0].inhalt, Inhalt::Text(c) if c.is_whitespace());
        let geerbt = self.geerbt(pos, aussen);
        (0..=geerbt.len()).rev().any(|l| {
            self.versuch(|m| {
                for _ in 0..stellen {
                    m.vermerke.push(Vermerk::default());
                    m.herkunft.push(None);
                    m.start.push(Vermerk::default());
                }
                // geerbt wird nur bis zum ersten Tab (eine neue Spalte beginnt frei)
                let mut spalte = false;
                let eingesetzt = zeichen.iter().map(|z| {
                    spalte |= z.inhalt == Inhalt::Tab;
                    let mut formate = if spalte {
                        Vec::new()
                    } else {
                        geerbt[..l].to_vec()
                    };
                    formate.extend(z.formate.iter().cloned());
                    Zeichen {
                        inhalt: z.inhalt,
                        formate,
                    }
                });
                m.zeichen.splice(pos..pos, eingesetzt);
                true
            })
        })
    }

    /// Spaltentrenner `\t` an der **Modellzeichen**-Stelle `pos` (Knopf „⇥ Spalte“,
    /// Tab-Taste). Ein Tab trägt kein Format. `false`, wenn das hier nicht geht
    /// (z. B. mitten in einer Stelle `[?…]`).
    pub fn tab_einfuegen(&mut self, pos: usize) -> bool {
        self.anhaengig = None;
        let pos = pos.min(self.len());
        self.versuch(|m| {
            m.zeichen.insert(
                pos,
                Zeichen {
                    inhalt: Inhalt::Tab,
                    formate: Vec::new(),
                },
            );
            true
        })
    }

    /// Kreismarke `(○)` an der **Modellzeichen**-Stelle `pos` (Knopf „K“ ohne
    /// Auswahl, `pruefen.html:2046-2048`); Formate wie bei [`Zeilenmodell::einfuegen`].
    pub fn kreismarke_einfuegen(&mut self, pos: usize) -> bool {
        self.anhaengig = None;
        self.einheiten_einfuegen(pos, &[Inhalt::Kreismarke])
    }

    /// Kreismarke wie [`Zeilenmodell::kreismarke_einfuegen`], aber nie in eine links an
    /// `pos` endende Stelle (hinter `∿`, E-I1).
    pub fn kreismarke_einfuegen_aussen(&mut self, pos: usize) -> bool {
        self.anhaengig = None;
        self.einheiten_einfuegen_mit(pos, &[Inhalt::Kreismarke], true)
    }

    /// Wie [`Zeilenmodell::einfuegen`], aber nie **in** eine Stelle `[?…]` oder ein
    /// `⟨…⟩`, die links an `pos` enden (wie Text, der mit Leerraum beginnt), und ohne eine
    /// geleerte Stelle wiederzubeleben. Für die Spiegelseite (Task 25h): hinter einem
    /// Kurzschrift-Platzhalter `∿` (eine Stelle, die nur als Kästchen gezeigt wird) darf
    /// Getipptes nie unsichtbar in die Stelle geraten. Reine Formate erbt es wie Tippen.
    /// `false`, wenn nichts eingefügt wurde.
    pub fn einfuegen_aussen(&mut self, pos: usize, s: &str) -> bool {
        self.anhaengig = None;
        let inhalte = bereinigen(s);
        self.einheiten_einfuegen_mit(pos, &inhalte, true)
    }

    fn einheiten_einfuegen(&mut self, pos: usize, inhalte: &[Inhalt]) -> bool {
        let aussen = matches!(inhalte.first(), Some(Inhalt::Text(c)) if c.is_whitespace());
        self.einheiten_einfuegen_mit(pos, inhalte, aussen)
    }

    fn einheiten_einfuegen_mit(&mut self, pos: usize, inhalte: &[Inhalt], aussen: bool) -> bool {
        if inhalte.is_empty() {
            return false;
        }
        let pos = pos.min(self.len());
        let geerbt = self.geerbt(pos, aussen);
        (0..=geerbt.len()).rev().any(|l| {
            self.versuch(|m| {
                m.zeichen
                    .splice(pos..pos, mit_formaten(inhalte, &geerbt[..l]));
                true
            })
        })
    }

    /// Formate links von `pos`; mit `aussen` ohne die am rechten Rand einer Stelle
    /// oder eines `⟨…⟩` endenden.
    fn geerbt(&self, pos: usize, aussen: bool) -> Vec<Fmt> {
        let Some(links) = pos.checked_sub(1).and_then(|i| self.zeichen.get(i)) else {
            return Vec::new();
        };
        let rechts: &[Fmt] = self.zeichen.get(pos).map_or(&[], |z| &z.formate);
        let l = &links.formate;
        if !aussen {
            return l.clone();
        }
        let ende = l
            .iter()
            .enumerate()
            .find(|(i, f)| {
                matches!(f, Fmt::Unsicher { .. } | Fmt::AusKurzschrift)
                    && !rechts.starts_with(&l[..=*i])
            })
            .map_or(l.len(), |(i, _)| i);
        l[..ende].to_vec()
    }

    /// Die **Modellzeichen** `von..bis` löschen (`\t`, `∿`, `○` nur ganz). Leer
    /// gewordene Auszeichnung fällt weg; nie entsteht dabei ein `[?]`. Leert das
    /// Löschen eine Stelle `[?…]` oder ein `⟨…⟩`, merkt sich das Modell sie als
    /// „anhängig“ für genau das nächste [`Zeilenmodell::einfuegen`] an `von`; jede
    /// andere Bearbeitung vergisst sie. `false`, wenn nichts gelöscht wurde oder das
    /// Ergebnis nicht verlustfrei schreibbar wäre (z. B. `_a_ __b__` → `_a___b__`).
    pub fn loeschen(&mut self, von: usize, bis: usize) -> bool {
        self.anhaengig = None;
        let (a, b) = self.grenzen(von, bis);
        if a >= b {
            return false;
        }
        let mut neu = self.clone();
        neu.zeichen.drain(a..b);
        let zuordnung = neu.ordnen();
        if !neu.darstellbar() {
            return false;
        }
        // Formate des ersten gelöschten Zeichens in den neuen Nummern
        let mut verschwunden = Vec::new();
        let formate: Vec<Fmt> = self.zeichen[a]
            .formate
            .iter()
            .map(|f| match f {
                Fmt::Unsicher { stelle, leer } => {
                    let stelle = match zuordnung.iter().find(|(alt, _)| alt == stelle) {
                        Some(&(_, n)) => n,
                        None => {
                            let platzhalter = usize::MAX - verschwunden.len();
                            verschwunden.push((
                                platzhalter,
                                self.vermerke.get(*stelle).copied().unwrap_or_default(),
                                self.herkunft.get(*stelle).copied().flatten(),
                                self.start.get(*stelle).copied().unwrap_or_default(),
                            ));
                            platzhalter
                        }
                    };
                    Fmt::Unsicher {
                        stelle,
                        leer: *leer,
                    }
                }
                f => f.clone(),
            })
            .collect();
        let teilt = |i: usize, d: usize| {
            neu.zeichen
                .get(i)
                .is_some_and(|z| z.formate.starts_with(&formate[..=d]))
        };
        let geleert = !verschwunden.is_empty()
            || formate.iter().enumerate().any(|(d, f)| {
                *f == Fmt::AusKurzschrift && !(a > 0 && teilt(a - 1, d)) && !teilt(a, d)
            });
        if geleert {
            neu.anhaengig = Some(Anhaengig {
                pos: a,
                formate,
                verschwunden,
            });
        }
        *self = neu;
        true
    }

    /// Formate einer anhängigen Stelle zum Weiterschreiben: verschwundene Stellen
    /// bekommen wieder eine Nummer mit ihrem Vermerk und ihrer Herkunft; geschrieben
    /// wird nie `[?]`.
    fn wiederbeleben(&mut self, anh: &Anhaengig) -> Vec<Fmt> {
        let mut formate = anh.formate.clone();
        for f in &mut formate {
            if let Fmt::Unsicher { stelle, leer } = f {
                *leer = false;
                if let Some(&(_, v, h, st)) = anh.verschwunden.iter().find(|(p, ..)| p == stelle) {
                    *stelle = self.vermerke.len();
                    self.vermerke.push(v);
                    self.herkunft.push(h);
                    self.start.push(st);
                }
            }
        }
        formate
    }

    /// Knopf `art` auf **Modellzeichen** `von..bis` (`formatieren`,
    /// `pruefen.html:2039-2093`).
    ///
    /// Ohne Auswahl gilt das Wort an der Stelle; Leerzeichen, `,`, `;`, `:` am Rand
    /// der Auswahl zählen nicht (`editAuswahl`). Liegt die Auswahl schon ganz in
    /// diesem Format, nimmt der Knopf es weg, und zwar das ganze Element
    /// (`auspacken`); sonst wird die Auswahl eingehüllt. Besonderheiten wie in der
    /// Web-App:
    /// * [`FormatArt::Kreis`] ohne Auswahl fügt eine Kreismarke ein.
    /// * [`FormatArt::Kurzschrift`] ersetzt die Auswahl durch `∿`; in einer Stelle
    ///   `[?…]` wird diese geteilt (`alsKurzschrift`). Wegnehmen gibt es nicht.
    /// * [`FormatArt::AusKurzschrift`] auf eine Auswahl mit `∿` wird abgelehnt (kein
    ///   `⟨⟨?⟩⟩`).
    /// * [`FormatArt::IchUnsicher`]/[`FormatArt::Falsch`] legen eine Stelle nur des
    ///   Prüfers an oder schalten an einer vorhandenen Stelle den [`Vermerk`] um;
    ///   eine nur dafür angelegte Stelle verschwindet wieder.
    ///
    /// `false`, wenn sich nichts ändert oder das Ergebnis nicht verlustfrei
    /// schreibbar wäre (z. B. `[-…-]` mitten in `[?…]`).
    pub fn umschalten(&mut self, von: usize, bis: usize, art: FormatArt) -> bool {
        self.anhaengig = None;
        let (v, b) = self.grenzen(von, bis);
        if art == FormatArt::Kreis && v == b {
            return self.kreismarke_einfuegen(v);
        }
        let (a, b) = self.auswahl(v, b);
        match art {
            FormatArt::Kurzschrift => a < b && self.versuch(|m| m.als_kurzschrift(a, b)),
            FormatArt::IchUnsicher | FormatArt::Falsch => {
                let falsch = art == FormatArt::Falsch;
                self.versuch(|m| m.unsicher_umschalten(a, b, falsch, false))
                    || self.versuch(|m| m.unsicher_umschalten(a, b, falsch, true))
            }
            _ => {
                let Some(f) = Fmt::von_knopf(art) else {
                    return false;
                };
                let an = self.praefix(a, b).iter().any(|x| x.gleiche_art(&f));
                if art == FormatArt::AusKurzschrift
                    && !an
                    && self.zeichen[a..b]
                        .iter()
                        .any(|z| z.inhalt == Inhalt::KurzOffen)
                {
                    return false;
                }
                self.versuch(|m| m.einfach_umschalten(a, b, &f, false))
                    || self.versuch(|m| m.einfach_umschalten(a, b, &f, true))
            }
        }
    }

    /// „Formatierung entfernen“ (`klar`, `pruefen.html:2058-2062`): das innerste
    /// Element, das die ganze Auswahl umschließt, fällt ganz weg (auch eine Stelle
    /// `[?…]`). **Modellzeichen**; ohne Auswahl das Wort an der Stelle. `false`, wenn
    /// hier keine Formatierung ist.
    pub fn formatierung_entfernen(&mut self, von: usize, bis: usize) -> bool {
        self.anhaengig = None;
        let (a, b) = self.auswahl(von, bis);
        let p = self.praefix(a, b);
        !p.is_empty()
            && self.versuch(|m| {
                m.auspacken(a, b, &p);
                true
            })
    }

    // ---------- intern ----------

    /// Auf die Zeile klemmen, vertauschte Grenzen tauschen.
    fn grenzen(&self, von: usize, bis: usize) -> (usize, usize) {
        let n = self.len();
        let (a, b) = (von.min(n), bis.min(n));
        (a.min(b), a.max(b))
    }

    /// Auswahl wie `editAuswahl` (`pruefen.html:1999-2010`): ohne Auswahl das Wort
    /// (Buchstaben und Ziffern) an der Stelle, Rand ohne Leerraum, `,`, `;`, `:`.
    fn auswahl(&self, von: usize, bis: usize) -> (usize, usize) {
        let (mut a, mut b) = self.grenzen(von, bis);
        let wort = |i: usize| {
            self.zeichen
                .get(i)
                .is_some_and(|z| matches!(z.inhalt, Inhalt::Text(c) if c.is_alphanumeric()))
        };
        if a == b && (wort(a) || (a > 0 && wort(a - 1))) {
            while a > 0 && wort(a - 1) {
                a -= 1;
            }
            while wort(b) {
                b += 1;
            }
        }
        let rand = |i: usize| {
            matches!(self.zeichen[i].inhalt,
                Inhalt::Text(c) if c.is_whitespace() || matches!(c, ',' | ';' | ':'))
        };
        while b > a && rand(b - 1) {
            b -= 1;
        }
        while a < b && rand(a) {
            a += 1;
        }
        (a, b)
    }

    /// Formate, die die ganze Auswahl umschließen (gemeinsamer Anfang der Listen,
    /// wie `commonAncestorContainer`). Ohne Auswahl: was beide Nachbarn teilen.
    fn praefix(&self, a: usize, b: usize) -> Vec<Fmt> {
        let listen: Vec<&[Fmt]> = if a < b {
            self.zeichen[a..b].iter().map(|z| &z.formate[..]).collect()
        } else if a > 0 && a < self.len() {
            vec![&self.zeichen[a - 1].formate, &self.zeichen[a].formate]
        } else {
            Vec::new()
        };
        let Some((erste, rest)) = listen.split_first() else {
            return Vec::new();
        };
        let l = rest
            .iter()
            .fold(erste.len(), |l, x| l.min(gemeinsam(erste, x)));
        erste[..l].to_vec()
    }

    /// Das ganze Element um `a..b`, dessen Formate mit `kopf` beginnen.
    fn lauf(&self, a: usize, b: usize, kopf: &[Fmt]) -> Range<usize> {
        let passt = |i: usize| self.zeichen[i].formate.starts_with(kopf);
        let mut s = a;
        while s > 0 && passt(s - 1) {
            s -= 1;
        }
        let mut e = b;
        while e < self.len() && passt(e) {
            e += 1;
        }
        s..e
    }

    /// Das innerste Format von `kopf` vom ganzen Element entfernen (`auspacken`).
    fn auspacken(&mut self, a: usize, b: usize, kopf: &[Fmt]) {
        let Some(t) = kopf.len().checked_sub(1) else {
            return;
        };
        for i in self.lauf(a, b, kopf) {
            self.zeichen[i].formate.remove(t);
        }
    }

    /// `f` um `a..b` legen: auf Höhe der gemeinsamen Formate (wie `insertNode`) oder,
    /// mit `innen`, innerst. Zeichen, die die Art schon tragen, und Tabs bleiben.
    fn einhuellen(&mut self, a: usize, b: usize, f: &Fmt, innen: bool) {
        let tiefe = self.praefix(a, b).len();
        for z in &mut self.zeichen[a..b] {
            if z.inhalt == Inhalt::Tab || z.formate.iter().any(|x| x.gleiche_art(f)) {
                continue;
            }
            let t = if innen { z.formate.len() } else { tiefe };
            z.formate.insert(t.min(z.formate.len()), f.clone());
        }
    }

    fn einfach_umschalten(&mut self, a: usize, b: usize, f: &Fmt, innen: bool) -> bool {
        let p = self.praefix(a, b);
        if let Some(t) = p.iter().rposition(|x| x.gleiche_art(f)) {
            self.auspacken(a, b, &p[..=t]);
            return true;
        }
        if a == b {
            return false;
        }
        self.einhuellen(a, b, f, innen);
        true
    }

    /// „ich unsicher“/„falsch gelesen“ (`pruefen.html:2063-2086`).
    fn unsicher_umschalten(&mut self, a: usize, b: usize, falsch: bool, innen: bool) -> bool {
        let p = self.praefix(a, b);
        if let Some(t) = p.iter().rposition(|x| matches!(x, Fmt::Unsicher { .. })) {
            let Fmt::Unsicher { stelle, .. } = p[t] else {
                return false;
            };
            let Some(v) = self.vermerke.get_mut(stelle) else {
                return false;
            };
            let weg = v.umschalten(if falsch {
                FormatArt::Falsch
            } else {
                FormatArt::IchUnsicher
            });
            if weg {
                self.auspacken(a, b, &p[..=t]);
            }
            return true;
        }
        if a == b {
            return false;
        }
        let stelle = self.vermerke.len();
        self.vermerke.push(Vermerk {
            pruefer: !falsch,
            nur_pruefer: true,
            falsch,
        });
        self.herkunft.push(None);
        self.start.push(Vermerk::default());
        self.einhuellen(
            a,
            b,
            &Fmt::Unsicher {
                stelle,
                leer: false,
            },
            innen,
        );
        true
    }

    /// Auswahl durch `∿` ersetzen; in einer Stelle diese teilen (`alsKurzschrift`,
    /// `pruefen.html:2014-2038`).
    fn als_kurzschrift(&mut self, a: usize, b: usize) -> bool {
        let p = self.praefix(a, b);
        let Some(t) = p.iter().rposition(|x| matches!(x, Fmt::Unsicher { .. })) else {
            // außerhalb einer Stelle: an Ort und Stelle, mit den umschließenden Formaten
            self.zeichen.splice(
                a..b,
                [Zeichen {
                    inhalt: Inhalt::KurzOffen,
                    formate: p,
                }],
            );
            return true;
        };
        let r = self.lauf(a, b, &p[..=t]);
        let aussen = p[..t].to_vec();
        let leerraum = |z: &Zeichen| matches!(z.inhalt, Inhalt::Text(c) if c.is_whitespace());
        let mut links: Vec<Zeichen> = self.zeichen[r.start..a].to_vec();
        let mut rechts: Vec<Zeichen> = self.zeichen[b..r.end].to_vec();
        // Bleibt links nichts von der Stelle, behält der rechte Rest ihre Nummer,
        // ihren Vermerk und ihre Herkunft (R25); sonst wird er eine neue Stelle (R22).
        if !links.iter().all(leerraum) {
            let neue = self.vermerke.len();
            self.vermerke.push(Vermerk::default());
            self.herkunft.push(None);
            self.start.push(Vermerk::default());
            for z in &mut rechts {
                if let Some(f) = z.formate.get_mut(t) {
                    *f = Fmt::Unsicher {
                        stelle: neue,
                        leer: false,
                    };
                }
            }
        }
        let hinaus = |mut z: Zeichen| {
            z.formate = aussen.clone();
            z
        };
        // Leerraum am Rand der Teile aus der Stelle herausnehmen, leere Teile auflösen
        let mut nach_links = Vec::new();
        if links.iter().all(leerraum) {
            nach_links.extend(links.drain(..).map(hinaus));
        } else {
            while links.last().is_some_and(leerraum) {
                if let Some(z) = links.pop() {
                    nach_links.insert(0, hinaus(z));
                }
            }
        }
        let mut vor_rechts = Vec::new();
        if rechts.iter().all(leerraum) {
            vor_rechts.extend(rechts.drain(..).map(hinaus));
        } else {
            let n = rechts.iter().take_while(|z| leerraum(z)).count();
            vor_rechts.extend(rechts.drain(..n).map(hinaus));
        }
        let mut mitte = links;
        mitte.extend(nach_links);
        mitte.push(Zeichen {
            inhalt: Inhalt::KurzOffen,
            formate: aussen.clone(),
        });
        mitte.extend(vor_rechts);
        mitte.extend(rechts);
        self.zeichen.splice(r, mitte);
        true
    }

    /// Stellen in Textreihenfolge neu zählen, Vermerke und Herkunft mitnehmen,
    /// verwaiste weg. Gibt die Zuordnung (alt, neu) zurück.
    fn ordnen(&mut self) -> Vec<(usize, usize)> {
        let alte = std::mem::take(&mut self.vermerke);
        let alte_herkunft = std::mem::take(&mut self.herkunft);
        let alte_start = std::mem::take(&mut self.start);
        let mut zuordnung: Vec<(usize, usize)> = Vec::new();
        for z in &mut self.zeichen {
            for f in &mut z.formate {
                if let Fmt::Unsicher { stelle, .. } = f {
                    let neu = match zuordnung.iter().find(|(alt, _)| alt == stelle) {
                        Some(&(_, n)) => n,
                        None => {
                            let n = self.vermerke.len();
                            self.vermerke
                                .push(alte.get(*stelle).copied().unwrap_or_default());
                            self.herkunft
                                .push(alte_herkunft.get(*stelle).copied().flatten());
                            self.start
                                .push(alte_start.get(*stelle).copied().unwrap_or_default());
                            zuordnung.push((*stelle, n));
                            n
                        }
                    };
                    *stelle = neu;
                }
            }
        }
        zuordnung
    }

    /// Bearbeitung auf einer Kopie; übernommen nur, wenn sich etwas ändert und die
    /// neue Auszeichnung genau dieses Modell zurückgibt.
    fn versuch(&mut self, f: impl FnOnce(&mut Zeilenmodell) -> bool) -> bool {
        let mut neu = self.clone();
        if !f(&mut neu) {
            return false;
        }
        neu.ordnen();
        if neu == *self || !neu.darstellbar() {
            return false;
        }
        *self = neu;
        true
    }

    /// Liest die eigene Auszeichnung genau so zurück?
    fn darstellbar(&self) -> bool {
        Self::lesen(&self.zu_auszeichnung()).is_ok_and(|g| g.zeichen == self.zeichen)
    }
}

/// JavaScript `\s` (und was `trim()` entfernt): WhiteSpace und LineTerminator nach
/// ECMAScript, also nicht U+0085 und nicht U+180E.
pub(crate) fn js_leerraum(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{B}' | '\u{C}' | '\r' | ' ' | '\u{A0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200A}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202F}'
                | '\u{205F}'
                | '\u{3000}'
                | '\u{FEFF}'
    )
}

/// `\p{L}` wie in JavaScript (Unicode-Kategorie Letter).
static BUCHSTABE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\p{L}$").expect("gültig"));

/// Geändertes Wortpaar zwischen zwei Fassungen einer Zeile, wie `unterschied()`
/// (`pruefen.html:2181-2193`): gleicher Anfang und gleiches Ende ab, auf
/// Wortgrenzen erweitert; gleiche Satz-/Auszeichnungszeichen außen herum fallen weg.
/// `None`, wenn das Alte leer ist, über 40 Zeichen (UTF-16 wie JavaScript) lang ist
/// oder ein Tab darin steht. Gleiche Fassungen ergeben wie dort das Wort selbst
/// (`("Anna", "Anna")`); der Aufrufer prüft vorher, ob sich etwas geändert hat.
/// Zeichenklassen genau wie JavaScript (`\s`, `\p{L}`, `\d`). Zählt in `char`
/// statt UTF-16 (gleich außerhalb der Astralebenen).
pub fn geaenderte_woerter(alt: &str, neu: &str) -> Option<(String, String)> {
    geaenderte_woerter_bereich(alt, neu).map(|(w, _, _)| w)
}

/// Wortpaar mit den Zeichenbereichen in `alt` und `neu` ([`geaenderte_woerter_bereich`]).
pub(crate) type WortpaarBereich = ((String, String), Range<usize>, Range<usize>);

/// Wie [`geaenderte_woerter`], dazu die **Zeichen**-Bereiche in `alt` und `neu`, aus denen
/// das Paar stammt (vor dem Kürzen um Satzzeichen, also eher zu groß). Darüber prüft
/// `kurzschrift::woerter_ohne_kurzschrift`, ob das Paar eine Kurzschrift-Stelle berührt.
pub(crate) fn geaenderte_woerter_bereich(alt: &str, neu: &str) -> Option<WortpaarBereich> {
    let leer = js_leerraum;
    let a: Vec<char> = alt.chars().collect();
    let b: Vec<char> = neu.chars().collect();
    let mut p = 0;
    while p < a.len() && p < b.len() && a[p] == b[p] {
        p += 1;
    }
    let mut s = 0;
    while s < a.len() - p && s < b.len() - p && a[a.len() - 1 - s] == b[b.len() - 1 - s] {
        s += 1;
    }
    while p > 0 && !leer(a[p - 1]) {
        p -= 1;
    }
    while s > 0 && !(leer(a[a.len() - s]) || matches!(a[a.len() - s], ',' | ';')) {
        s -= 1;
    }
    let x: String = a[p..a.len() - s].iter().collect();
    let y: String = b[p..b.len() - s].iter().collect();
    let (bereich_a, bereich_b) = (p..a.len() - s, p..b.len() - s);
    if x.trim_matches(leer).is_empty()
        || x.encode_utf16().count() > 40
        || x.contains('\t')
        || y.contains('\t')
    {
        return None;
    }
    let mut x: Vec<char> = x.trim_matches(leer).chars().collect();
    let mut y: Vec<char> = y.trim_matches(leer).chars().collect();
    // `/\p{L}|\d/u`: Buchstabe (Kategorie L) oder ASCII-Ziffer
    let wortzeichen =
        |c: char| c.is_ascii_digit() || BUCHSTABE.is_match(c.encode_utf8(&mut [0; 4]));
    while x.len() > 1 && y.len() > 1 && x[0] == y[0] && !wortzeichen(x[0]) {
        x.remove(0);
        y.remove(0);
    }
    while x.len() > 1
        && y.len() > 1
        && x.last() == y.last()
        && x.last().is_some_and(|&c| !wortzeichen(c))
    {
        x.pop();
        y.pop();
    }
    Some((
        (x.into_iter().collect(), y.into_iter().collect()),
        bereich_a,
        bereich_b,
    ))
}
