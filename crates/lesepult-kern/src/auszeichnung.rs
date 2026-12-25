//! Auszeichnung im Text der Zeilen: in Teile mit Formaten zerlegen und schlichte
//! Textfassungen.
//!
//! Gespiegelt aus `pruefen.html` (`setzen`, Zeile 437-458) und aus
//! `werkzeuge/sammel.py` / `werkzeuge/kurzschrift.py`. Kurzschrift wird nur
//! markiert, nie gedeutet: `⟨?⟩` bleibt als `∿` stehen, bis ein Mensch liest.

use regex::{Captures, Regex};
use serde_json::{Map, Value};
use std::cell::RefCell;
use std::sync::LazyLock;

/// Eine Auszeichnung, die auf einem Textteil liegt (außen zuerst, siehe [`Teil`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Format {
    /// `[?…]`; `k` zählt die `[?` der Zeile in Textreihenfolge ab 0 (wie
    /// `kurzschrift::kurz_stellen`), `leer` bei `[?]` (gezeigt wird dann `?`).
    Unsicher { k: usize, leer: bool },
    /// `⟨…⟩`: aus Kurzschrift aufgelöst (Klasse `aufl`).
    AusKurzschrift,
    /// `⟨?⟩`: Wortbild absichtlich nicht gelesen; Text `∿`, zusätzlich zu
    /// [`Format::AusKurzschrift`] (wie `class="aufl ks-zeichen ks-offen"`).
    KurzOffen,
    /// `[-…-]`.
    Gestrichen,
    /// `[^…^]`: über der Zeile eingefügt.
    Darueber,
    /// `[v…v]`: unter der Zeile eingefügt.
    Darunter,
    /// `[□…]`.
    Umrahmt,
    /// `(○…)`.
    Kreis,
    /// `(○)` allein: Kreismarke (Text leer, zusätzlich zu [`Format::Kreis`]).
    Kreismarke,
    /// `_…_`.
    Unterstrichen,
    /// `__…__`.
    Doppelt,
    /// `{rot:…}`.
    Rot,
    /// `{blei:…}`.
    Blei,
    /// `[alt→neu]`: der Text ist das neue; `vorher` ist das alte ohne Auszeichnung.
    Ueberschrieben { vorher: String },
}

/// Ein Stück der Zeile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Teil {
    /// Text mit allen geltenden Formaten, das äußerste zuerst.
    Text { text: String, formate: Vec<Format> },
    /// Tabulator (`\t`, Spaltentrenner).
    Tab,
}

// Platzhalter für „öffnen“/„schließen“/„Tab“, solange die Ersetzungen laufen.
// `setzen()` baut dabei HTML; hier stehen Zeichen aus dem Privatbereich, die
// eine Nummer in der Formattabelle tragen: ÖFFNEN Nummer ENDE, SCHLIESSEN Nummer ENDE.
const OEFFNEN: char = '\u{E000}';
const SCHLIESSEN: char = '\u{E001}';
const TAB: char = '\u{E002}';
const ENDE: char = '\u{E003}';

/// `.` in JavaScript: alles außer Zeilenenden (`\n`, `\r`, U+2028, U+2029).
const PUNKT: &str = r"[^\n\r\x{2028}\x{2029}]";

fn re(muster: &str) -> Regex {
    Regex::new(&muster.replace("PUNKT", PUNKT)).expect("gültiger Ausdruck")
}

// Reihenfolge wie in `setzen()` (`pruefen.html:439-451`).
static UNSICHER: LazyLock<Regex> = LazyLock::new(|| re(r"\[\?([^\]]*)\]")); // :439
static GESTRICHEN: LazyLock<Regex> = LazyLock::new(|| re(r"\[-(PUNKT*?)-\]")); // :440
static DARUEBER: LazyLock<Regex> = LazyLock::new(|| re(r"\[\^(PUNKT*?)\^\]")); // :441
static DARUNTER: LazyLock<Regex> = LazyLock::new(|| re(r"\[v(PUNKT*?)v\]")); // :442
static UMRAHMT: LazyLock<Regex> = LazyLock::new(|| re(r"\[□(PUNKT*?)\]")); // :443
static KURZ_OFFEN: LazyLock<Regex> = LazyLock::new(|| re(r"⟨\?⟩")); // :444
static AUFGELOEST: LazyLock<Regex> = LazyLock::new(|| re(r"⟨(PUNKT*?)⟩")); // :445
static KREIS: LazyLock<Regex> = LazyLock::new(|| re(r"\(○(PUNKT*?)\)")); // :446
static DOPPELT: LazyLock<Regex> = LazyLock::new(|| re(r"__(PUNKT+?)__")); // :447
static EINFACH: LazyLock<Regex> = LazyLock::new(|| re(r"_(PUNKT+?)_")); // :448
static ROT: LazyLock<Regex> = LazyLock::new(|| re(r"\{rot:(PUNKT*?)\}")); // :449
static BLEI: LazyLock<Regex> = LazyLock::new(|| re(r"\{blei:(PUNKT*?)\}")); // :450
static UEBERSCHRIEBEN: LazyLock<Regex> = LazyLock::new(|| re(r"\[([^\]→]*)→([^\]]*)\]")); // :455

/// Formattabelle: jede geöffnete Auszeichnung bekommt eine eigene Nummer.
struct Tabelle(RefCell<Vec<Format>>);

impl Tabelle {
    /// `inneres` in die Auszeichnung `f` einhüllen.
    fn mit(&self, f: Format, inneres: &str) -> String {
        let mut t = self.0.borrow_mut();
        let nr = t.len();
        t.push(f);
        format!("{OEFFNEN}{nr}{ENDE}{inneres}{SCHLIESSEN}{nr}{ENDE}")
    }

    /// Wie `h.replace(muster, …)` mit dem Format `f(Treffer)` um Gruppe 1.
    fn ersetze(&self, h: &str, muster: &Regex, f: impl Fn(&Captures) -> Format) -> String {
        muster
            .replace_all(h, |c: &Captures| self.mit(f(c), &c[1]))
            .into_owned()
    }
}

/// Text ohne Platzhalter (für `vorher`; Tabulator bleibt `\t`).
fn ohne_platzhalter(s: &str) -> String {
    let mut aus = String::new();
    let mut zeichen = s.chars();
    while let Some(c) = zeichen.next() {
        match c {
            OEFFNEN | SCHLIESSEN => {
                for d in zeichen.by_ref() {
                    if d == ENDE {
                        break;
                    }
                }
            }
            TAB => aus.push('\t'),
            _ => aus.push(c),
        }
    }
    aus
}

/// Zerlegt eine Zeile in Teile mit Formaten.
///
/// Dieselben Ersetzungen in derselben Reihenfolge wie `setzen()` in
/// `pruefen.html:437-458`; was zuerst ersetzt wird, liegt innen
/// (`[□[?Meine Großmutter]]`: außen `Umrahmt`, innen `Unsicher`). Überkreuzen sich
/// Auszeichnungen, gilt das Verhalten des HTML-Parsers: ein `</span>` schließt das
/// innerste offene Element (`_a [?b_ c]`: „a “ und „ c“ unterstrichen, „b“ beides),
/// nur `[-…-]` (`<s>`) wird nach einem fremden Schluss wieder geöffnet. Nicht Erkennbares (`[-a`, `⟨`, lose Klammern) bleibt Text. Stürzt
/// nie ab. Zeichen U+E000 bis U+E003 in der Eingabe (Privatbereich) werden zu U+FFFD,
/// weil sie hier als Platzhalter dienen; [`schlicht`] und [`ohne_auszeichnung`]
/// lassen sie unverändert.
pub fn zerlegen(text: &str) -> Vec<Teil> {
    let tab = Tabelle(RefCell::new(Vec::new()));
    let mut h: String = text
        .chars()
        .map(|c| {
            if matches!(c, OEFFNEN | SCHLIESSEN | TAB | ENDE) {
                '\u{FFFD}'
            } else {
                c
            }
        })
        .collect();

    // `[?…]`: k zählt in Textreihenfolge (`replace_all` ruft von links nach rechts)
    let mut k = 0usize;
    h = UNSICHER
        .replace_all(&h, |c: &Captures| {
            let a = &c[1];
            let f = Format::Unsicher {
                k,
                leer: a.is_empty(),
            };
            k += 1;
            tab.mit(f, if a.is_empty() { "?" } else { a })
        })
        .into_owned();
    h = tab.ersetze(&h, &GESTRICHEN, |_| Format::Gestrichen);
    h = tab.ersetze(&h, &DARUEBER, |_| Format::Darueber);
    h = tab.ersetze(&h, &DARUNTER, |_| Format::Darunter);
    h = tab.ersetze(&h, &UMRAHMT, |_| Format::Umrahmt);
    h = KURZ_OFFEN
        .replace_all(&h, |_: &Captures| {
            tab.mit(Format::AusKurzschrift, &tab.mit(Format::KurzOffen, "∿"))
        })
        .into_owned();
    h = tab.ersetze(&h, &AUFGELOEST, |_| Format::AusKurzschrift);
    h = KREIS
        .replace_all(&h, |c: &Captures| {
            let a = &c[1];
            if a.is_empty() {
                tab.mit(Format::Kreis, &tab.mit(Format::Kreismarke, ""))
            } else {
                tab.mit(Format::Kreis, a)
            }
        })
        .into_owned();
    h = tab.ersetze(&h, &DOPPELT, |_| Format::Doppelt);
    h = tab.ersetze(&h, &EINFACH, |_| Format::Unterstrichen);
    h = tab.ersetze(&h, &ROT, |_| Format::Rot);
    h = tab.ersetze(&h, &BLEI, |_| Format::Blei);
    h = h.replace('\t', &TAB.to_string());
    // überschrieben zuletzt (`:455`): das alte Stück kann selbst Auszeichnung tragen
    h = UEBERSCHRIEBEN
        .replace_all(&h, |c: &Captures| {
            let vorher = ohne_platzhalter(&c[1]);
            tab.mit(Format::Ueberschrieben { vorher }, &c[2])
        })
        .into_owned();

    teile_aus(&h, &tab.0.into_inner())
}

/// Zustand beim Umsetzen des Platzhaltertexts; bildet den HTML-Parser des
/// Browsers nach (`innerHTML` von `setzen()`).
struct Umsetzer<'a> {
    formate: &'a [Format],
    teile: Vec<Teil>,
    puffer: String,
    /// Geöffnete Elemente (Nummern), das äußerste zuerst.
    stapel: Vec<usize>,
    /// Liste der aktiven Formatierungselemente: nur `<s>` (Gestrichen), in Reihenfolge.
    aktiv_s: Vec<usize>,
}

impl Umsetzer<'_> {
    fn ist_s(&self, nr: usize) -> bool {
        self.formate[nr] == Format::Gestrichen
    }

    /// Ein von `</span>` geschlossenes `<s>` wird vor dem nächsten Inhalt wieder
    /// geöffnet (HTML: „reconstruct the active formatting elements“).
    fn wiederherstellen(&mut self) {
        for i in 0..self.aktiv_s.len() {
            let nr = self.aktiv_s[i];
            if !self.stapel.contains(&nr) {
                self.stapel.push(nr);
            }
        }
    }

    fn jetzt(&self) -> Vec<Format> {
        self.stapel
            .iter()
            .map(|&i| self.formate[i].clone())
            .collect()
    }

    fn leeren(&mut self) {
        if self.puffer.is_empty() {
            return;
        }
        self.wiederherstellen();
        let jetzt = self.jetzt();
        let text = std::mem::take(&mut self.puffer);
        if let Some(Teil::Text {
            text: letzter,
            formate: lf,
        }) = self.teile.last_mut()
            && *lf == jetzt
            && !jetzt.contains(&Format::Kreismarke)
        {
            letzter.push_str(&text);
        } else {
            self.teile.push(Teil::Text {
                text,
                formate: jetzt,
            });
        }
    }

    fn oeffnen(&mut self, nr: usize) {
        self.leeren();
        self.wiederherstellen();
        self.stapel.push(nr);
        if self.ist_s(nr) {
            self.aktiv_s.push(nr);
        }
        if self.formate[nr] == Format::Kreismarke {
            // leerer Teil, nur die Marke
            let formate = self.jetzt();
            self.teile.push(Teil::Text {
                text: String::new(),
                formate,
            });
        }
    }

    /// Schließen. `</span>` trägt keine Kennung: es schließt das innerste offene
    /// Element, das kein `<s>` ist (darüberliegende `<s>` werden mitgeschlossen,
    /// bleiben aber aktiv und öffnen sich wieder). `</s>` schließt das zuletzt
    /// geöffnete `<s>`; Elemente darüber werden endgültig geschlossen. Fehlt das
    /// Element, geschieht nichts.
    fn schliessen(&mut self, nr: usize) {
        self.leeren();
        if self.ist_s(nr) {
            if let Some(s) = self.aktiv_s.pop()
                && let Some(pos) = self.stapel.iter().rposition(|&i| i == s)
            {
                self.stapel.truncate(pos);
            }
        } else if let Some(pos) = (0..self.stapel.len())
            .rev()
            .find(|&p| !self.ist_s(self.stapel[p]))
        {
            self.stapel.truncate(pos);
        }
    }
}

/// Platzhaltertext in Teile umsetzen.
fn teile_aus(h: &str, formate: &[Format]) -> Vec<Teil> {
    let mut u = Umsetzer {
        formate,
        teile: Vec::new(),
        puffer: String::new(),
        stapel: Vec::new(),
        aktiv_s: Vec::new(),
    };
    let mut zeichen = h.chars();
    while let Some(c) = zeichen.next() {
        match c {
            OEFFNEN | SCHLIESSEN => {
                let ziffern: String = zeichen.by_ref().take_while(|&d| d != ENDE).collect();
                let Some(nr) = ziffern.parse::<usize>().ok().filter(|&n| n < formate.len()) else {
                    continue;
                };
                if c == OEFFNEN {
                    u.oeffnen(nr);
                } else {
                    u.schliessen(nr);
                }
            }
            TAB => {
                u.leeren();
                u.wiederherstellen();
                u.teile.push(Teil::Tab);
            }
            _ => u.puffer.push(c),
        }
    }
    u.leeren();
    u.teile
}

// ---------- schlichte Textfassungen ----------

static SAMMEL_FARBE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{(?:blei|rot):").unwrap());
static SAMMEL_KLAMMER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[-|-\]|\[\^|\^\]|\[v|v\]|\[□|\[\?").unwrap());
static SAMMEL_ZEICHEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\[\]⟨⟩_{}○]").unwrap());
static LEERRAUM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").unwrap());

/// Text ohne Auszeichnung, klein, Leerraum zusammengefasst, für die Suche.
/// Wie `sammel.schlicht` (`werkzeuge/sammel.py:19-25`); zum Vergleich: die
/// Klammern werden nur weggelassen, nichts wird gedeutet (`[4→5]` wird `4→5`).
pub fn schlicht(text: &str) -> String {
    let t = text.replace('\t', " ");
    let t = SAMMEL_FARBE.replace_all(&t, "");
    let t = SAMMEL_KLAMMER.replace_all(&t, "");
    let t = SAMMEL_ZEICHEN.replace_all(&t, "");
    LEERRAUM.replace_all(&t, " ").trim().to_lowercase()
}

static K_UNSICHER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[\?([^\]]*)\]").unwrap());
static K_GESTRICHEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[-(.*?)-\]").unwrap());
static K_DARUEBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[\^(.*?)\^\]").unwrap());
static K_DARUNTER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[v(.*?)v\]").unwrap());
static K_UMRAHMT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[□(.*?)\]").unwrap());
static K_UEBERSCHRIEBEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[[^\]→]*→([^\]]*)\]").unwrap());
static K_KREIS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\(○(.*?)\)").unwrap());
static K_FARBE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{(?:rot|blei):(.*?)\}").unwrap());
static K_BLANK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[ \t]+").unwrap());

/// Text ohne Auszeichnung, Groß-/Kleinschreibung bleibt (für Kontext und
/// PAGE-XML). Wie `kurzschrift.schlicht` (`werkzeuge/kurzschrift.py:40-52`):
/// anders als [`schlicht`] gilt hier bei `[alt→neu]` das neue, bei `[?]` ein `?`.
pub fn ohne_auszeichnung(text: &str) -> String {
    let t = K_UNSICHER.replace_all(text, |c: &Captures| {
        if c[1].is_empty() {
            "?".to_owned()
        } else {
            c[1].to_owned()
        }
    });
    let t = K_GESTRICHEN.replace_all(&t, "$1");
    let t = K_DARUEBER.replace_all(&t, "$1");
    let t = K_DARUNTER.replace_all(&t, "$1");
    let t = K_UMRAHMT.replace_all(&t, "$1");
    let t = K_UEBERSCHRIEBEN.replace_all(&t, "$1");
    let t = K_KREIS.replace_all(&t, "$1");
    let t = K_FARBE.replace_all(&t, "$1");
    let t = t.replace(['⟨', '⟩'], "").replace("__", "").replace('_', "");
    K_BLANK.replace_all(&t, " ").trim().to_owned()
}

/// Byte-Bereiche aller Auszeichnungen im Text (`[?…]`, `⟨…⟩`, `[-…-]`, `_…_` …, dieselben
/// Muster wie [`zerlegen`]), jeder Treffer für sich. Eine Zeile darf nur an einer Stelle
/// geteilt werden, die in keinem Bereich innen liegt (Task 25a, `zeile_teilen`).
pub(crate) fn auszeichnung_bereiche(text: &str) -> Vec<(usize, usize)> {
    [
        &*UNSICHER,
        &*GESTRICHEN,
        &*DARUEBER,
        &*DARUNTER,
        &*UMRAHMT,
        &*KURZ_OFFEN,
        &*AUFGELOEST,
        &*KREIS,
        &*DOPPELT,
        &*EINFACH,
        &*ROT,
        &*BLEI,
        &*UEBERSCHRIEBEN,
    ]
    .iter()
    .flat_map(|r| r.find_iter(text).map(|m| (m.start(), m.end())))
    .collect()
}

/// Byte-Bereiche der unsicheren Stellen `[?…]` in Textreihenfolge (der k-te gehört zum
/// k-ten Eintrag von `unsicher`).
pub(crate) fn unsicher_bereiche(text: &str) -> Vec<(usize, usize)> {
    UNSICHER
        .find_iter(text)
        .map(|m| (m.start(), m.end()))
        .collect()
}

/// Ungefähre x-Lage (Bruchteil der Breite) der Textstelle `pos` in der Zeile:
/// über die gemessenen `spalten`, sonst anteilig. Wie `sammel._lage_in_zeile`
/// (`werkzeuge/sammel.py:33-49`); auf 3 Stellen gerundet.
///
/// `pos` ist wie überall im Kern ein **Byte**-Offset im `text` (z. B.
/// `KurzStelle.start` oder `str::find`); er wird für die Rechnung in eine
/// Zeichenstelle umgerechnet (Python zählt Codepoints). Hinter dem Ende zählt jedes
/// weitere Byte als ein Zeichen (wie Python bei zu großem `pos`).
///
/// `None` kommt nur, wenn `pos` nicht auf einer Zeichengrenze liegt (Python:
/// `pos is None or pos < 0`, also „nicht gefunden“; der Aufrufer bildet sein
/// „nicht gefunden“ auf `None` ab). Es gibt kein Klemmen und keinen Absturz.
pub fn lage_in_zeile(z: &Map<String, Value>, pos: usize) -> Option<f64> {
    let text = z.get("text").and_then(Value::as_str).unwrap_or("");
    let pos = if pos > text.len() {
        text.chars().count() + (pos - text.len())
    } else if text.is_char_boundary(pos) {
        text[..pos].chars().count()
    } else {
        return None;
    };
    let sp: Option<Vec<Option<f64>>> = z
        .get("spalten")
        .and_then(Value::as_array)
        .map(|l| l.iter().map(Value::as_f64).collect());
    let mut anfang = 0usize;
    for (i, t) in text.split('\t').enumerate() {
        let laenge = t.chars().count();
        if pos <= anfang + laenge {
            let gemessen = sp.as_ref().and_then(|s| s.get(i).copied().flatten());
            let x0 = match gemessen {
                Some(x) => x,
                None if i == 0 => 0.05,
                None => break,
            };
            let x1 = sp
                .as_ref()
                .and_then(|s| s.get(i + 1..))
                .and_then(|r| r.iter().flatten().next().copied())
                .unwrap_or(0.95);
            let breite = (x1 - x0).max(0.05);
            return Some(runden3(
                x0 + (pos - anfang) as f64 / laenge.max(1) as f64 * breite,
            ));
        }
        anfang += laenge + 1;
    }
    let gesamt = text.chars().count().max(1);
    Some(runden3(0.05 + pos as f64 / gesamt as f64 * 0.85))
}

/// Auf 3 Stellen runden wie Python-`round(x, 3)` (exakte Dezimalstelle, bei
/// Gleichstand gerade).
fn runden3(x: f64) -> f64 {
    format!("{x:.3}").parse().unwrap_or(x)
}
