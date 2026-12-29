//! Feld „Fundstellen“ (Task 29): dieselbe Stelle oder dasselbe Wort anderswo.
//!
//! Zwei Anlässe, wie `angebotGleiche` und `angebotErsetzen` der Web-App
//! (pruefen.html:1594-1656, 2236-2300):
//!
//! * **Gleiche Stelle:** Nach dem Auflösen einer unsicheren Stelle (Lesart übernommen im
//!   Inspektor oder auf der Spiegelseite) die offenen Stellen mit demselben `stelle`-Text
//!   auf ungeprüften Seiten (die offene Seite immer), mit dem Zusatz Zeichenkatalog auch
//!   die mit demselben Glossarzeichen ([`crate::zusaetze::zeichenkatalog::vorkommen`]).
//! * **Ersetzen:** Nach einer Wortänderung `alt → neu` die übrigen Zeilen, in denen `alt`
//!   als ganzes Wort steht (`sammeln::suche`, höchstens 400), geprüfte Seiten am Ende.
//!   Das Wortpaar kommt erst am Ende einer Zeilensitzung, nie aus einer Tipp-Pause (R81,
//!   siehe [`crate::spiegelseite::bearbeiten::Sitzung`]); ändern sich nur Satzzeichen oder
//!   Format, gibt es kein Angebot.
//!
//! **Nicht modal (R81):** eine Karte unten rechts über dem Inhalt. Sie nimmt nie den Fokus;
//! Tippen, Diktat und Navigation gehen weiter. Esc schließt sie nur, wenn die letzte Aktion
//! in ihr war; sonst ✕ oder „Schließen“.
//!
//! Je Reihe: Ausschnitt aus dem Foto (zoombar, ⤢ größer), Ort, Text, Lesarten als Knöpfe,
//! eigene Lesung (Enter), „unsicher“ (Prüfer unsicher, violett) und „lassen“. Sind alle
//! erledigt, schließt sich das Feld nach 0,7 s mit „Alle Fundstellen erledigt“.
//!
//! **Ablauf:** Vor der ersten Änderung wird die offene Seite gespeichert. Eine Reihe der
//! offenen Seite ändert diese direkt (ein Rückgängig-Schritt, gespeichert wie jede Änderung;
//! eine offene Zeile der Spiegelseite wird vorher wie in einer Pause übernommen); eine
//! Reihe einer anderen Seite ändert die Seite im Hintergrund mit `sammeln::seite_aendern`
//! (frisch gelesen, gespeichert mit `stand`-Prüfung und Sicherung). Die Änderungen im
//! Hintergrund laufen nacheinander, nie zwei zugleich (`App::fund_laeuft`); ein Fehler
//! bleibt an der Reihe stehen („Nicht gespeichert – bitte noch einmal“), die Reihe bleibt
//! offen.
//!
//! **Kurzschrift liest nur ein Mensch:** Eine Fundstelle, die Kurzschrift ist, zeigt nur
//! `∿` und ihren Bildausschnitt – nie ihren Text, ihre Lesarten oder ihren Grund; Lesung
//! setzen geht dort nicht (nur „unsicher“ und „lassen“). Beim Ersetzen werden Zeilen, in
//! denen `alt` nur in Kurzschrift-Stellen steht, nicht angeboten, der Text jeder Zeile
//! zeigt Kurzschrift-Stellen als `∿`, und ersetzt wird nie in einer Kurzschrift-Stelle
//! (und nur ganze Wörter, auch in den Einträgen).

use std::time::Duration;

use gestalt::{hinweis, info, linie, stil};
use iced::widget::image::{Handle, viewer};
use iced::widget::text::Span;
use iced::widget::{
    Column, Row, button, column, container, opaque, rich_text, row, scrollable, space, span, stack,
    text, text_input,
};
use iced::{Alignment, Element, Font, Length, Task, Theme};
use lesepult_kern::auszeichnung::ohne_auszeichnung;
use lesepult_kern::bilder::{self, Ausschnitt};
use lesepult_kern::datei::{FristFehler, mit_frist_ergebnis};
use lesepult_kern::kurzschrift::ist_kurz_u;
use lesepult_kern::ort::Projekt;
use lesepult_kern::sammeln::{self, Fundstelle, Treffer};
use lesepult_kern::seite::Seite;
use lesepult_kern::unsicher::{abgleichen, pruefer_unsicher, stelle_aufloesen};
use lesepult_kern::zusatz::ZusatzId;
use serde_json::{Map, Value};

use crate::app::{App, Message, SEITE_LAEDT, Tab};
use crate::editor::ERST_FERTIG;
use crate::projekt::ProjektTab;
use crate::speicherdienst::SpeicherStatus;
use crate::task::blockierend;
use crate::zusaetze::zeichenkatalog;

/// Fehler an einer Reihe, deren Änderung nicht gespeichert wurde (Web-App).
pub const NICHT_GESPEICHERT: sprache::Wort = sprache::Wort::neu(
    "Nicht gespeichert – bitte noch einmal",
    "Not saved – please try again",
);
/// Meldung, wenn sich der Dialog von selbst schließt.
pub const ALLE_ERLEDIGT: sprache::Wort =
    sprache::Wort::neu("Alle Fundstellen erledigt", "All places done");
/// So lange bleibt der Dialog stehen, wenn alles erledigt ist (pruefen.html:1624).
pub const SCHLIESSEN_NACH: Duration = Duration::from_millis(700);
/// Höchstens so viele gleiche Stellen (`sammel.vorkommen`).
pub const GRENZE_GLEICH: usize = 200;
/// Höchstens so viele Zeilen beim Ersetzen (`sammel.suche`).
pub const GRENZE_ERSETZEN: usize = 400;
/// Stelle, die sich inzwischen geändert hat.
pub const STELLE_GEAENDERT: sprache::Wort = sprache::Wort::neu(
    "Nicht möglich – die Stelle hat sich inzwischen geändert",
    "Not possible – the passage has changed in the meantime",
);
/// Zeile, die sich inzwischen geändert hat.
pub const ZEILE_GEAENDERT: sprache::Wort = sprache::Wort::neu(
    "Nicht möglich – die Zeile hat sich inzwischen geändert",
    "Not possible – the line has changed in the meantime",
);
/// „unsicher“ ging nicht.
pub const NICHT_MOEGLICH: sprache::Wort = sprache::Wort::neu("Nicht möglich", "Not possible");

/// Tooltip „unsicher“.
pub const UNSICHER_TIPP: sprache::Wort = sprache::Wort::neu(
    "Ich bin mir hier unsicher – die Stelle bleibt offen und wird violett gekennzeichnet",
    "I’m unsure here – the passage stays open and is marked violet",
);
/// Tooltip „lassen“.
pub const LASSEN_TIPP: sprache::Wort =
    sprache::Wort::neu("Stelle unverändert lassen", "Leave passage unchanged");
/// Tooltip ⤢.
pub const GROSS_TIPP: sprache::Wort = sprache::Wort::neu(
    "Ausschnitt größer/kleiner (Mausrad zoomt, Ziehen verschiebt)",
    "Make detail larger/smaller (mouse wheel zooms, dragging moves)",
);
/// Tooltip an `∿`.
pub const KURZ_TIPP: sprache::Wort = sprache::Wort::neu(
    "Kurzschrift – liest nur ein Mensch; hier nur „unsicher“ oder „lassen“",
    "Shorthand – only a person reads it; only “unsure” or “leave” here",
);
/// Tooltip „Alle lassen“.
pub const ALLE_LASSEN_TIPP: sprache::Wort = sprache::Wort::neu(
    "Alle offenen Stellen unverändert lassen",
    "Leave all open passages unchanged",
);
/// Platzhalter der eigenen Lesung.
pub const EIGENE_PLATZHALTER: sprache::Wort =
    sprache::Wort::neu("andere Lesung ↵", "other reading ↵");

/// Anlass des Dialogs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FundArt {
    /// Eine unsichere Stelle `stelle` wurde als `lesung` aufgelöst.
    GleicheStelle { stelle: String, lesung: String },
    /// Ein Wort wurde von `alt` zu `neu` geändert.
    Ersetzen { alt: String, neu: String },
}

/// Lage einer Fundstelle im Foto (Bruchteile) für ihren Ausschnitt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lage {
    pub y: Option<f64>,
    pub x: Option<f64>,
    pub kasten: Option<[f64; 4]>,
    /// Breite der Stelle, wenn es keinen Kasten gibt.
    pub breite: f64,
}

/// Was eine Reihe an ihrer Seite ändert (läuft auch im Hintergrund).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Aenderung {
    /// Stelle `k` (sonst die erste mit diesem `stelle`-Text) der Zeile `n` als `lesung`
    /// auflösen (`stelle_aufloesen`, Beleg „Prüfer“). Nie an einer Kurzschrift-Stelle.
    Aufloesen {
        n: i64,
        k: Option<usize>,
        stelle: String,
        lesung: String,
    },
    /// „Prüfer unsicher“ (`pruefer_unsicher`); ohne Stelle wird `alt` zur neuen Stelle.
    Unsicher {
        n: i64,
        k: Option<usize>,
        stelle: String,
        alt: Option<String>,
    },
    /// In Zeile `n` `alt` durch `neu` ersetzen, nie in einer Kurzschrift-Stelle.
    Ersetzen { n: i64, alt: String, neu: String },
}

/// Eine Fundstelle im Dialog.
#[derive(Debug, Clone)]
pub struct FundReihe {
    /// „B · Zeile 3“.
    pub ort: String,
    /// Seite (`rel`).
    pub pfad: String,
    /// Zeilennummer.
    pub n: i64,
    /// Index der Stelle in `unsicher` (beim Ersetzen die Stelle, die `alt` enthält).
    pub k: Option<usize>,
    /// Gezeigter Text: die Stelle bzw. die Zeile; Kurzschrift nur als `∿`.
    pub text: String,
    /// Lesarten als Knöpfe (die eben gewählte zuerst); leer bei Kurzschrift.
    pub wahl: Vec<String>,
    /// Eingabe „andere Lesung“.
    pub eigene: String,
    /// Bildausschnitt, sobald geladen.
    pub ausschnitt: Option<Handle>,
    /// ⤢: Ausschnitt groß.
    pub gross: bool,
    /// Erledigt mit diesem Vermerk („✓ hier …“, „◐ …“, „– gelassen“).
    pub erledigt: Option<String>,
    /// Die Seite ist geprüft (nur beim Ersetzen, am Ende).
    pub geprueft: bool,
    /// `stelle`-Text der Stelle `k` (leer, wenn es keine gibt).
    pub stelle: String,
    /// Kurzschrift: kein Text, keine Lesung.
    pub kurz: bool,
    /// Gleiche Stelle: gleicher Text (`false`: nur gleiches Glossarzeichen).
    pub gleich: bool,
    /// Die Änderung läuft (oder wartet) im Hintergrund.
    pub laeuft: bool,
    /// Sichtbarer Fehler der Reihe (sie bleibt offen).
    pub fehler: Option<String>,
    /// Ursache des Fehlers (Tooltip).
    pub fehler_grund: Option<String>,
    /// Fehler beim Laden des Ausschnitts.
    pub bildfehler: Option<String>,
    /// Ersetzen: zu `wahl[j]` die Stelle (k, Text), deren Lesart es ist.
    pub wahl_stelle: Vec<Option<(usize, String)>>,
    /// Ersetzen: die Stelle, deren Inneres genau `alt` ist (wird aufgelöst statt ersetzt).
    pub genau: Option<(usize, String)>,
    /// Lage im Foto.
    pub lage: Lage,
    /// Vermerk und Meldung bei Erfolg der laufenden Änderung, Text wenn nichts geschah.
    vorhaben: Option<Vorhaben>,
}

#[derive(Debug, Clone)]
struct Vorhaben {
    erledigt: String,
    meldung: Option<String>,
    nichts: &'static str,
    aenderung: Aenderung,
}

/// Der Dialog.
pub struct FundstellenDialog {
    pub titel: String,
    pub art: FundArt,
    pub reihen: Vec<FundReihe>,
    /// Projekt-Tab.
    pub tab: u64,
    /// Erklärung (nur als ⓘ).
    pub unterzeile: String,
    /// Kennung des Dialogs (Folgenachrichten eines früheren werden übergangen).
    pub nr: u64,
    /// Laden der Ausschnitte (bricht ab, wenn der Dialog geht).
    bilder: Option<iced::task::Handle>,
    /// Die Ausschnitte sind noch nicht angestoßen.
    start: bool,
    /// Die offene Seite ist vor der ersten Änderung gespeichert.
    gespeichert: bool,
}

impl std::fmt::Debug for FundstellenDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FundstellenDialog")
            .field("titel", &self.titel)
            .field("art", &self.art)
            .field("reihen", &self.reihen.len())
            .finish_non_exhaustive()
    }
}

impl FundstellenDialog {
    /// Offene Reihen (nicht erledigt).
    pub fn offen(&self) -> usize {
        self.reihen.iter().filter(|r| r.erledigt.is_none()).count()
    }
}

/// Die laufende Änderung im Hintergrund (eine zur Zeit, auch über Dialoge hinweg).
#[derive(Debug, Clone)]
pub struct Laufend {
    pub nr: u64,
    pub reihe: usize,
    /// Projekt-Tab der Seite.
    pub tab: u64,
    meldung: Option<String>,
    /// D-I4: Nummer als fremder Schreiber ([`App::fremd_beginnt`]).
    fremd: u64,
}

/// Eine Änderung einer anderen Seite, die auf ihren Lauf wartet. Die Warteschlange gehört
/// der App: Schließt der Dialog, laufen schon gewählte Änderungen trotzdem.
#[derive(Debug, Clone)]
pub struct Auftrag {
    nr: u64,
    reihe: usize,
    tab: u64,
    rel: String,
    vorhaben: Vorhaben,
}

impl Auftrag {
    /// Projekt-Tab der Seite.
    pub fn tab(&self) -> u64 {
        self.tab
    }
}

// ---------- Kern: Änderungen ----------

fn nummer_von(z: &Map<String, Value>) -> Option<f64> {
    z.get("n").and_then(Value::as_f64)
}

/// Index der ersten Zeile mit der Nummer `n` (`1` und `1.0` sind gleich).
fn zeile_von_n(s: &Seite, n: i64) -> Option<usize> {
    (0..s.zeilen_anzahl()).find(|&i| s.zeile(i).and_then(nummer_von) == Some(n as f64))
}

fn unsicher_roh(z: &Map<String, Value>) -> &[Value] {
    z.get("unsicher")
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn stelle_text(u: &Value) -> Option<&str> {
    u.as_object()?.get("stelle")?.as_str()
}

/// Index der Stelle: `k`, wenn sein `stelle` passt, sonst die erste mit diesem Text
/// (`mehrfach_aufloesen`, sammel.py:162-164). Roh über die Liste, auch mit `null`.
fn stelle_finden(z: &Map<String, Value>, k: Option<usize>, stelle: &str) -> Option<usize> {
    let uns = unsicher_roh(z);
    let passt = |i: usize| uns.get(i).and_then(stelle_text) == Some(stelle);
    k.filter(|&k| passt(k))
        .or_else(|| (0..uns.len()).find(|&i| passt(i)))
}

/// Byte-Bereiche der Kurzschrift-Stellen `[?…]` der Zeile (nur die unsicheren, in denen
/// eine Lesung der Maschine stehen kann) und der Platzhalter `⟨?⟩`.
fn kurz_bereiche(z: &Map<String, Value>) -> Vec<(usize, usize)> {
    // R94: der eine Helfer im Kern (gezählt wie `zerlegen`, im Zweifel Kurzschrift).
    lesepult_kern::kurzschrift::verdeckte_bereiche(z)
}

/// Eintrag `k` der Zeile gehört (im Zweifel) zu Kurzschrift (R94).
fn kurz_eintrag(z: &Map<String, Value>, k: usize) -> bool {
    unsicher_roh(z)
        .get(k)
        .and_then(Value::as_object)
        .is_some_and(ist_kurz_u)
        || lesepult_kern::kurzschrift::ist_kurz_eintrag(z, k)
}

/// Liegt der Treffer `[p, p + len)` in einer Kurzschrift-Stelle?
fn in_kurz(bereiche: &[(usize, usize)], p: usize, len: usize) -> bool {
    bereiche.iter().any(|&(a, b)| p < b && p + len > a)
}

/// Ändert die Seite nach `a`; gibt die Zahl der Änderungen zurück (0: nichts geändert).
pub fn anwenden(s: &mut Seite, a: &Aenderung) -> u32 {
    match a {
        Aenderung::Aufloesen {
            n,
            k,
            stelle,
            lesung,
        } => {
            let Some(zi) = zeile_von_n(s, *n) else {
                return 0;
            };
            let Some(z) = s.zeile(zi) else { return 0 };
            let Some(k) = stelle_finden(z, *k, stelle) else {
                return 0;
            };
            // Kurzschrift liest nur ein Mensch: nie eine Lesung einsetzen.
            if kurz_eintrag(z, k) {
                return 0;
            }
            u32::from(stelle_aufloesen(s, zi, k, lesung, "Prüfer"))
        }
        Aenderung::Unsicher { n, k, stelle, alt } => {
            let Some(zi) = zeile_von_n(s, *n) else {
                return 0;
            };
            pruefer_unsicher(s, zi, stelle, *k, alt.as_deref())
        }
        Aenderung::Ersetzen { n, alt, neu } => {
            let Some(zi) = zeile_von_n(s, *n) else {
                return 0;
            };
            ersetzen_ausser_kurz(s, zi, *n, alt, neu)
        }
    }
}

/// Steht `alt` in der Zeile als ganzes Wort außerhalb jeder Kurzschrift-Stelle (R81, R82)?
/// Nur dann lässt sich dort ersetzen.
pub fn ersetzbar(z: &Map<String, Value>, alt: &str) -> bool {
    let roh = z.get("text").and_then(Value::as_str).unwrap_or("");
    let bereiche = kurz_bereiche(z);
    wort_treffer(roh, alt)
        .into_iter()
        .any(|p| !in_kurz(&bereiche, p, alt.len()))
}

fn wortzeichen(c: char) -> bool {
    c.is_alphanumeric()
}

/// Byte-Stellen, an denen `alt` als **ganzes Wort** in `text` steht (R81): davor und
/// danach kein Buchstabe und keine Ziffer, wo `alt` selbst mit einem beginnt bzw. endet.
/// „Muster“ trifft also nicht „Musterfrau“.
pub fn wort_treffer(text: &str, alt: &str) -> Vec<usize> {
    if alt.is_empty() {
        return Vec::new();
    }
    let vorn = alt.chars().next().is_some_and(wortzeichen);
    let hinten = alt.chars().next_back().is_some_and(wortzeichen);
    text.match_indices(alt)
        .map(|(p, _)| p)
        .filter(|&p| {
            let davor = text[..p].chars().next_back().is_some_and(wortzeichen);
            let danach = text[p + alt.len()..]
                .chars()
                .next()
                .is_some_and(wortzeichen);
            !(vorn && davor) && !(hinten && danach)
        })
        .collect()
}

/// `alt` als ganzes Wort durch `neu` ersetzen, nicht in den Bereichen `ausser`; mit der
/// Zahl der Ersetzungen.
pub(crate) fn wort_ersetzen(
    text: &str,
    alt: &str,
    neu: &str,
    ausser: &[(usize, usize)],
) -> (String, u32) {
    let mut aus = String::with_capacity(text.len());
    let mut bis = 0;
    let mut zahl = 0u32;
    for p in wort_treffer(text, alt) {
        if p < bis || in_kurz(ausser, p, alt.len()) {
            continue;
        }
        aus.push_str(&text[bis..p]);
        aus.push_str(neu);
        bis = p + alt.len();
        zahl += 1;
    }
    aus.push_str(&text[bis..]);
    (aus, zahl)
}

/// Felder eines Eintrags, die wie die Personen mit ersetzt werden (sammel.py:112).
const EINTRAG_FELDER: [&str; 5] = ["alter", "ursache", "bemerkung", "hausnummer", "datum"];

/// Wie `_personen_ersetzen` (sammel.py:105-114), aber nur ganze Wörter: in den Einträgen
/// mit Zeile `n` die Textfelder der Personen und [`EINTRAG_FELDER`].
fn eintraege_ersetzen(s: &mut Seite, n: i64, alt: &str, neu: &str) {
    let Some(Value::Array(eintraege)) = s.doc_mut().get_mut("eintraege") else {
        return;
    };
    let ersetzen = |v: &mut Value| {
        if let Value::String(t) = v {
            let (neu_t, zahl) = wort_ersetzen(t, alt, neu, &[]);
            if zahl > 0 {
                *t = neu_t;
            }
        }
    };
    for e in eintraege.iter_mut().filter_map(Value::as_object_mut) {
        let gehoert = e
            .get("zeilen")
            .and_then(Value::as_array)
            .is_some_and(|l| l.iter().any(|v| v.as_f64() == Some(n as f64)));
        if !gehoert {
            continue;
        }
        if let Some(Value::Array(personen)) = e.get_mut("personen") {
            for p in personen.iter_mut().filter_map(Value::as_object_mut) {
                p.values_mut().for_each(ersetzen);
            }
        }
        for feld in EINTRAG_FELDER {
            if let Some(v) = e.get_mut(feld) {
                ersetzen(v);
            }
        }
    }
}

/// Wie `sammeln::ersetzen_in_zeilen` für die Zeile `zi`, aber nur ganze Wörter (R81) und
/// nie in einer Kurzschrift-Stelle (dort könnte eine Lesung der Maschine stehen).
pub(crate) fn ersetzen_ausser_kurz(s: &mut Seite, zi: usize, n: i64, alt: &str, neu: &str) -> u32 {
    if alt.is_empty() {
        return 0;
    }
    let Some(z) = s.zeile(zi) else { return 0 };
    let text = z.get("text").and_then(Value::as_str).unwrap_or("");
    let (neu_text, zahl) = wort_ersetzen(text, alt, neu, &kurz_bereiche(z));
    if zahl == 0 {
        return 0;
    }
    let kurz_liste = lesepult_kern::kurzschrift::kurz_eintraege(z);
    let Some(z) = s.zeile_mut(zi) else { return 0 };
    z.insert("text".into(), Value::String(neu_text));
    if let Some(Value::Array(l)) = z.get_mut("unsicher") {
        for (i, u) in l.iter_mut().enumerate() {
            let kurz = u.as_object().is_some_and(ist_kurz_u)
                || kurz_liste.get(i).copied().unwrap_or(false);
            if let Some(Value::String(t)) = u.get_mut("stelle")
                && !kurz
            {
                *t = wort_ersetzen(t, alt, neu, &[]).0;
            }
        }
    }
    abgleichen(z);
    eintraege_ersetzen(s, n, alt, neu);
    zahl
}

/// Ändern sich nur Satzzeichen oder Auszeichnung (Format), gibt es kein Angebot (R81):
/// ohne Auszeichnung und nur Buchstaben, Ziffern und Leerraum gleich.
fn nur_zeichen_oder_format(alt: &str, neu: &str) -> bool {
    let kern = |t: &str| -> String {
        ohne_auszeichnung(&ohne_klammern(t))
            .chars()
            .filter(|c| c.is_alphanumeric() || c.is_whitespace())
            .collect()
    };
    kern(alt) == kern(neu)
}

// ---------- Reihen bauen ----------

/// `ohneAuszeichnung` (pruefen.html:2180).
fn ohne_klammern(t: &str) -> String {
    t.replace("[?", "").replace([']', '_', '⟨', '⟩'], "")
}

/// Ort einer Fundstelle: Bildname ohne `.JPG` (sonst die Seite ohne `.json`), Zeile.
pub(crate) fn ort(bild: &str, rel: &str, n: i64) -> String {
    let name = if bild.is_empty() {
        rel.strip_suffix(".json").unwrap_or(rel)
    } else if let Some(ohne) = bild
        .len()
        .checked_sub(4)
        .filter(|&i| {
            bild.get(i..)
                .is_some_and(|e| e.eq_ignore_ascii_case(".jpg"))
        })
        .and_then(|i| bild.get(..i))
    {
        ohne
    } else {
        bild
    };
    trf!("{name} · Zeile {n}", "{name} · line {n}")
}

fn titel(wort: &str, zahl: usize) -> String {
    if zahl == 1 {
        trf!(
            "„{wort}“ steht noch an 1 Stelle",
            "“{wort}” still occurs in 1 place"
        )
    } else {
        trf!(
            "„{wort}“ steht noch an {zahl} Stellen",
            "“{wort}” still occurs in {zahl} places"
        )
    }
}

/// Text der Zeile für die Anzeige: Kurzschrift-Stellen als `∿`, Spalten als Abstand.
pub(crate) fn verdeckt(z: &Map<String, Value>) -> String {
    let text = z.get("text").and_then(Value::as_str).unwrap_or("");
    let mut aus = String::with_capacity(text.len());
    let mut bis = 0;
    for (a, b) in kurz_bereiche(z) {
        aus.push_str(&text[bis..a]);
        aus.push('∿');
        bis = b;
    }
    aus.push_str(&text[bis..]);
    aus.replace('\t', "   ")
}

fn eintrag_von(s: &Seite, n: i64, k: usize) -> Option<&Map<String, Value>> {
    let z = s.zeile(zeile_von_n(s, n)?)?;
    unsicher_roh(z).get(k)?.as_object()
}

fn leere_reihe(pfad: &str, n: i64, ort: String, lage: Lage) -> FundReihe {
    FundReihe {
        ort,
        pfad: pfad.to_owned(),
        n,
        k: None,
        text: String::new(),
        wahl: Vec::new(),
        eigene: String::new(),
        ausschnitt: None,
        gross: false,
        erledigt: None,
        geprueft: false,
        stelle: String::new(),
        kurz: false,
        gleich: true,
        laeuft: false,
        fehler: None,
        fehler_grund: None,
        bildfehler: None,
        wahl_stelle: Vec::new(),
        genau: None,
        lage,
        vorhaben: None,
    }
}

/// Reihen „gleiche Stelle“ aus den Fundstellen (schon gefiltert): gleiche zuerst, dann
/// die mit gleichem Glossarzeichen.
pub fn reihen_gleich(
    bestand: &[(String, Seite)],
    funde: &[Fundstelle],
    lesung: &str,
) -> Vec<FundReihe> {
    let seite = |rel: &str| bestand.iter().find(|(r, _)| r == rel).map(|(_, s)| s);
    let mut aus: Vec<FundReihe> = Vec::new();
    for gleich in [true, false] {
        for f in funde.iter().filter(|f| f.gleich == gleich) {
            let kurz = seite(&f.pfad)
                .and_then(|s| {
                    eintrag_von(s, f.n, f.k)?;
                    Some(kurz_eintrag(s.zeile(zeile_von_n(s, f.n)?)?, f.k))
                })
                .unwrap_or(true);
            let lage = Lage {
                y: f.y,
                x: f.x,
                kasten: f.kasten,
                breite: 0.07,
            };
            let mut r = leere_reihe(&f.pfad, f.n, ort(&f.bild, &f.pfad, f.n), lage);
            r.k = Some(f.k);
            r.stelle = f.stelle.clone();
            r.kurz = kurz;
            r.gleich = f.gleich;
            r.geprueft = f.geprueft;
            if kurz {
                r.text = "∿".into();
            } else {
                r.text = ohne_auszeichnung(&f.stelle);
                r.wahl = std::iter::once(lesung.to_owned())
                    .chain(f.lesarten.iter().filter(|l| *l != lesung).cloned())
                    .collect();
            }
            aus.push(r);
        }
    }
    aus
}

/// Reihen „Ersetzen“ aus den Treffern der Suche (ohne die bearbeitete Zeile).
pub fn reihen_ersetzen(
    bestand: &[(String, Seite)],
    treffer: &[Treffer],
    alt: &str,
    neu: &str,
) -> Vec<FundReihe> {
    let seite = |rel: &str| bestand.iter().find(|(r, _)| r == rel).map(|(_, s)| s);
    let mut aus: Vec<FundReihe> = Vec::new();
    for t in treffer {
        let Some(z) = seite(&t.pfad).and_then(|s| s.zeile(zeile_von_n(s, t.n)?)) else {
            continue;
        };
        // Nur ganze Wörter (R81); steht `alt` nur in Kurzschrift-Stellen, wird die Zeile
        // nicht angeboten.
        if !ersetzbar(z, alt) {
            continue;
        }
        // Unsichere Stellen (ohne Kurzschrift), in denen `alt` steht.
        let stellen: Vec<(usize, String, Vec<String>)> = unsicher_roh(z)
            .iter()
            .enumerate()
            .filter_map(|(k, u)| {
                let u = u.as_object()?;
                let st = u.get("stelle")?.as_str()?;
                (!kurz_eintrag(z, k) && !wort_treffer(&ohne_klammern(st), alt).is_empty()).then(
                    || {
                        let l = u
                            .get("lesarten")
                            .and_then(Value::as_array)
                            .map(|l| {
                                l.iter()
                                    .filter_map(|v| v.as_str().map(str::to_owned))
                                    .collect()
                            })
                            .unwrap_or_default();
                        (k, st.to_owned(), l)
                    },
                )
            })
            .collect();
        let lage = Lage {
            y: t.y,
            x: t.x,
            kasten: None,
            breite: (0.012 * alt.chars().count() as f64 + 0.02).min(0.3),
        };
        let mut r = leere_reihe(&t.pfad, t.n, ort(&t.bild, &t.pfad, t.n), lage);
        r.text = verdeckt(z);
        r.geprueft = t.geprueft;
        r.wahl = vec![neu.to_owned()];
        r.wahl_stelle = vec![None];
        for (k, st, lesarten) in &stellen {
            for l in lesarten {
                if !r.wahl.contains(l) {
                    r.wahl.push(l.clone());
                    r.wahl_stelle.push(Some((*k, st.clone())));
                }
            }
        }
        if let Some((k, st, _)) = stellen.first() {
            r.k = Some(*k);
            r.stelle = st.clone();
        }
        r.genau = stellen
            .iter()
            .find(|(_, st, _)| ohne_klammern(st) == alt)
            .map(|(k, st, _)| (*k, st.clone()));
        aus.push(r);
    }
    aus
}

// ---------- Ausschnitte ----------

/// Längste Seite der geladenen Arbeitskopie (wie in der App).
const ARBEITSKOPIE_SEITE: u32 = 1800;
/// Zielhöhe des Ausschnitts in Pixeln.
const AUSSCHNITT_HOEHE: u32 = 240;

/// Ausschnitt um die Stelle mit etwas Umgebung; die Stelle ist umrandet, außen blasser
/// (`umriss` wie `sammel.ausschnitt`).
fn ausschnitt_von(bild: &::image::RgbaImage, lage: Lage, abstand: f64) -> Result<Handle, String> {
    let [x0, y0, x1, y1] = match lage.kasten {
        Some(k) => k,
        None => {
            let y = lage.y.ok_or(tr!(
                "Die Zeile hat keine Lage im Foto.",
                "The line has no position in the photo."
            ))?;
            let x = lage.x.unwrap_or(0.08);
            [x, y - 0.62 * abstand, x + lage.breite, y + 0.62 * abstand]
        }
    };
    let mitte = (y0 + y1) / 2.0;
    let kasten = [
        (x0 - 0.15).max(0.0),
        (mitte - 2.2 * abstand).max(0.0),
        (x1 + 0.25).min(1.0),
        (mitte + 2.2 * abstand).min(1.0),
    ];
    let a = Ausschnitt::Kasten {
        kasten,
        umriss: Some(vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]),
    };
    let c = bilder::ausschnitt(bild, &a, AUSSCHNITT_HOEHE);
    if c.width() == 0 || c.height() == 0 {
        return Err(tr!("Der Ausschnitt ist leer.", "The detail is empty.").into());
    }
    let (w, h) = (c.width(), c.height());
    Ok(Handle::from_rgba(w, h, c.into_raw()))
}

/// Seite (`rel`, Inhalt) mit den Reihen (Index, Lage), deren Ausschnitte daraus kommen.
type SeitenAusschnitte = (String, Seite, Vec<(usize, Lage)>);

/// Die Ausschnitte einer Seite (blockiert, nur im Hintergrund): die Arbeitskopie einmal
/// laden (mit Frist), dann je Reihe `schneiden` (Bild, Lage, Zeilenabstand).
pub(crate) fn ausschnitte_der_seite<K, L>(
    projekt: Projekt,
    seite: Seite,
    reihen: Vec<(K, L)>,
    frist: Duration,
    schneiden: fn(&::image::RgbaImage, L, f64) -> Result<Handle, String>,
) -> Vec<(K, Result<Handle, String>)>
where
    K: Clone + Send + 'static,
    L: Send + 'static,
{
    let nummern: Vec<K> = reihen.iter().map(|(i, _)| i.clone()).collect();
    let ergebnis = mit_frist_ergebnis(frist, move || -> Result<_, String> {
        // Noch nie geöffnete Seiten eines eingelesenen Projekts haben keine Arbeitskopie.
        if bilder::arbeitskopie_pfad(&projekt, &seite).is_some() {
            bilder::arbeitskopie_ergaenzen(&projekt, &seite)?;
        }
        let bild = bilder::arbeitskopie_zeigen(&projekt, &seite, frist / 2, |pfad, _| {
            bilder::bild_laden_hoechstens(pfad, ARBEITSKOPIE_SEITE)
        })?;
        let abstand = bilder::zeilenabstand(&seite);
        Ok(reihen
            .into_iter()
            .map(|(i, lage)| (i, schneiden(&bild, lage, abstand)))
            .collect::<Vec<_>>())
    });
    let fehler = match ergebnis {
        Ok(Ok(v)) => return v,
        Ok(Err(e)) => e,
        Err(FristFehler::Abgelaufen) => trf!(
            "Das Foto kommt nicht (nach {} s) – der Speicherort antwortet nicht.",
            "The photo is not arriving (after {} s) – the storage location is not responding.",
            frist.as_secs()
        ),
        Err(FristFehler::Abgestuerzt) => tr!(
            "Laden des Fotos ist abgestürzt.",
            "Loading the photo crashed."
        )
        .into(),
    };
    nummern
        .into_iter()
        .map(|i| (i, Err(fehler.clone())))
        .collect()
}

// ---------- App ----------

/// Seiten für die Suche: der Suchbestand in der Reihenfolge der Seitenübersicht, die offene
/// Seite mit ihrem jetzigen Inhalt.
pub(crate) fn bestand_von(t: &ProjektTab) -> Vec<(String, Seite)> {
    let offen = t.offen.as_ref();
    let mut aus: Vec<(String, Seite)> = t
        .seiten
        .iter()
        .filter_map(|k| match offen {
            Some(o) if o.rel == k.pfad => Some((k.pfad.clone(), o.seite.clone())),
            _ => t.bestand.get(&k.pfad).map(|s| (k.pfad.clone(), s.clone())),
        })
        .collect();
    if let Some(o) = offen
        && !aus.iter().any(|(r, _)| *r == o.rel)
    {
        aus.insert(0, (o.rel.clone(), o.seite.clone()));
    }
    aus
}

/// „B · Zeile 1“ → „B, Zeile 1“ für die Meldung.
fn wo(r: &FundReihe) -> String {
    r.ort.replace(" · ", ", ")
}

impl App {
    fn fund_tab(&self, tab: u64) -> Option<&ProjektTab> {
        self.tabs.iter().find_map(|t| match t {
            Tab::Projekt(p) if p.id == tab => Some(p.as_ref()),
            _ => None,
        })
    }

    /// Nach dem Auflösen der Stelle `stelle` (mit Glossarzeichen `zeichen`) als `lesung`:
    /// dieselbe Stelle auf ungeprüften Seiten anbieten (`angebotGleiche`,
    /// pruefen.html:1594). `[?]` ohne Zeichen ist überall etwas anderes: kein Angebot.
    pub(crate) fn gleiche_stelle_anbieten(
        &mut self,
        tab: u64,
        stelle: &str,
        zeichen: Option<&str>,
        lesung: &str,
    ) {
        let zeichen = zeichen.filter(|z| !z.is_empty());
        if stelle.is_empty() || (stelle == "[?]" && zeichen.is_none()) {
            return;
        }
        let Some(t) = self.fund_tab(tab) else { return };
        let Some(o) = t.offen.as_ref() else { return };
        let katalog = t
            .zusaetze
            .iter()
            .any(|z| z.id() == ZusatzId::Zeichenkatalog);
        let bestand = bestand_von(t);
        let funde = if katalog {
            zeichenkatalog::vorkommen(&bestand, Some(stelle), zeichen, GRENZE_GLEICH)
        } else {
            sammeln::vorkommen(&bestand, Some(stelle), None, GRENZE_GLEICH)
        };
        let funde: Vec<Fundstelle> = funde
            .into_iter()
            .filter(|f| !f.geprueft || f.pfad == o.rel)
            .collect();
        let reihen = reihen_gleich(&bestand, &funde, lesung);
        if reihen.is_empty() {
            return;
        }
        let gleich = reihen.iter().filter(|r| r.gleich).count();
        let aehnlich = reihen.len() - gleich;
        let mut unterzeile = trf!(
            "{gleich} weitere Stellen „{stelle}“",
            "{gleich} more passages “{stelle}”"
        );
        if aehnlich > 0 {
            unterzeile.push_str(&trf!(
                " und {aehnlich} mit demselben Glossarzeichen",
                " and {aehnlich} with the same glossary character"
            ));
        }
        unterzeile.push_str(
            tr!(" auf ungeprüften Seiten. Je Stelle eine Lesart anklicken (oder eintippen + Enter), „unsicher“ oder „lassen“. Sind alle erledigt, schließt sich das Fenster. Im Ausschnitt: Mausrad zoomt, Ziehen verschiebt.", " on unreviewed pages. For each passage, click a reading (or type one + Enter), “unsure” or “leave”. When all are done, the window closes. In the detail: mouse wheel zooms, dragging moves."),
        );
        let wort = ohne_auszeichnung(stelle);
        self.fund_oeffnen(
            tab,
            titel(&wort, reihen.len()),
            FundArt::GleicheStelle {
                stelle: stelle.to_owned(),
                lesung: lesung.to_owned(),
            },
            reihen,
            unterzeile,
        );
    }

    /// Nach der Wortänderung `alt` → `neu` in Zeile `zi` der offenen Seite: die übrigen
    /// Zeilen mit `alt` anbieten (`angebotErsetzen`, pruefen.html:2236), nur wenn `alt`
    /// ohne Auszeichnung mindestens zwei Zeichen hat.
    pub(crate) fn ersetzen_anbieten(&mut self, tab: u64, zi: usize, alt: &str, neu: &str) {
        if ohne_klammern(alt).chars().count() < 2 || nur_zeichen_oder_format(alt, neu) {
            return;
        }
        let Some(t) = self.fund_tab(tab) else { return };
        let Some(o) = t.offen.as_ref() else { return };
        let n = o.seite.zeile(zi).and_then(nummer_von);
        let bestand = bestand_von(t);
        let mut treffer: Vec<Treffer> = sammeln::suche(&bestand, alt, GRENZE_ERSETZEN)
            .into_iter()
            .filter(|x| {
                !wort_treffer(&x.text, alt).is_empty()
                    && !(x.pfad == o.rel && Some(x.n as f64) == n)
            })
            .collect();
        let voll = treffer.len() >= GRENZE_ERSETZEN;
        treffer.sort_by_key(|x| x.geprueft);
        let reihen = reihen_ersetzen(&bestand, &treffer, alt, neu);
        if reihen.is_empty() {
            return;
        }
        let unterzeile = trf!(
            "„{alt}“ → „{neu}“: „{alt}“ steht noch in {} Zeilen{}. Je Zeile eine Lesart anklicken (oder eintippen + Enter), „unsicher“ oder „lassen“; geprüfte Seiten (✓) stehen am Ende. Sind alle erledigt, schließt sich das Fenster. Im Ausschnitt: Mausrad zoomt, Ziehen verschiebt.",
            "“{alt}” → “{neu}”: “{alt}” still occurs in {} lines{}. For each line, click a reading (or type one + Enter), “unsure” or “leave”; reviewed pages (✓) are at the end. When all are done, the window closes. In the detail: mouse wheel zooms, dragging moves.",
            reihen.len(),
            if voll {
                tr!(" (die ersten 400)", " (the first 400)")
            } else {
                ""
            }
        );
        self.fund_oeffnen(
            tab,
            titel(alt, reihen.len()),
            FundArt::Ersetzen {
                alt: alt.to_owned(),
                neu: neu.to_owned(),
            },
            reihen,
            unterzeile,
        );
    }

    /// Task 30: „in ausgewählten Zeilen ersetzen“ nach der Rückfrage: die Zeilen der
    /// `treffer` (aus der Suche) als Feld „Fundstellen“ mit [`FundArt::Ersetzen`], und in
    /// jeder gleich `alt` → `neu` (nur ganze Wörter, nie in Kurzschrift) – über denselben
    /// Ablauf wie eine angeklickte Lesart: die offene Seite direkt (je Zeile ein
    /// Rückgängig-Schritt), andere Seiten nacheinander im Hintergrund mit `stand`-Prüfung und
    /// Sicherung. Eine Zeile, die nicht ging, bleibt mit ihrem Fehler offen.
    pub(crate) fn ersetzen_in_ausgewaehlten(
        &mut self,
        tab: u64,
        alt: &str,
        neu: &str,
        treffer: &[Treffer],
    ) -> Task<Message> {
        let Some(t) = self.fund_tab(tab) else {
            return Task::none();
        };
        let bestand = bestand_von(t);
        let reihen = reihen_ersetzen(&bestand, treffer, alt, neu);
        if reihen.is_empty() {
            self.melden(ZEILE_GEAENDERT.t(), false, None);
            return Task::none();
        }
        let zahl = reihen.len();
        let titel = if zahl == 1 {
            trf!(
                "„{alt}“ → „{neu}“ in 1 Zeile",
                "“{alt}” → “{neu}” in 1 line"
            )
        } else {
            trf!(
                "„{alt}“ → „{neu}“ in {zahl} Zeilen",
                "“{alt}” → “{neu}” in {zahl} lines"
            )
        };
        let unterzeile = trf!(
            "Ersetzt wird in den ausgewählten Zeilen, nur wo „{alt}“ als ganzes Wort steht, nie in Kurzschrift (∿). Vor dem Speichern wird eine Sicherung der vorigen Fassung angelegt; auf der offenen Seite holt Rückgängig die Zeile zurück. Eine Zeile, die nicht ging, bleibt offen: dort eine Lesart anklicken (oder eintippen + Enter), „unsicher“ oder „lassen“.",
            "Replacement happens in the selected lines, only where “{alt}” stands as a whole word, never in shorthand (∿). Before saving, a backup of the previous version is made; on the open page, Undo brings the line back. A line that did not work stays open: click a reading there (or type one + Enter), “unsure” or “leave”."
        );
        self.fund_oeffnen(
            tab,
            titel,
            FundArt::Ersetzen {
                alt: alt.to_owned(),
                neu: neu.to_owned(),
            },
            reihen,
            unterzeile,
        );
        let folgen: Vec<Task<Message>> = (0..zahl)
            .map(|i| {
                let n = self.fund_reihe(i).map_or(0, |r| r.n);
                self.fund_aendern(
                    i,
                    Vorhaben {
                        erledigt: format!("✓ „{neu}“"),
                        meldung: None,
                        nichts: ZEILE_GEAENDERT.t(),
                        aenderung: Aenderung::Ersetzen {
                            n,
                            alt: alt.to_owned(),
                            neu: neu.to_owned(),
                        },
                    },
                )
            })
            .collect();
        Task::batch(folgen)
    }

    fn fund_oeffnen(
        &mut self,
        tab: u64,
        titel: String,
        art: FundArt,
        reihen: Vec<FundReihe>,
        unterzeile: String,
    ) {
        self.fund_nr += 1;
        self.fundstellen = Some(FundstellenDialog {
            titel,
            art,
            reihen,
            tab,
            unterzeile,
            nr: self.fund_nr,
            bilder: None,
            start: true,
            gespeichert: false,
        });
    }

    /// Nach jeder Nachricht: Ein neues Angebot lädt seine Ausschnitte.
    pub(crate) fn fund_folgen(&mut self) -> Task<Message> {
        match self.fundstellen.as_mut() {
            Some(d) if d.start => {
                d.start = false;
                self.fund_bilder_laden()
            }
            _ => Task::none(),
        }
    }

    /// Lädt die Ausschnitte Seite für Seite nacheinander im Hintergrund; bricht ab, wenn
    /// der Dialog geht.
    fn fund_bilder_laden(&mut self) -> Task<Message> {
        let Some(d) = self.fundstellen.as_ref() else {
            return Task::none();
        };
        let Some(t) = self.fund_tab(d.tab) else {
            return Task::none();
        };
        let (projekt, frist) = (t.projekt.clone(), t.frist);
        let offen = t.offen.as_ref();
        let mut gruppen: Vec<SeitenAusschnitte> = Vec::new();
        for (i, r) in d.reihen.iter().enumerate() {
            if let Some(g) = gruppen.iter_mut().find(|g| g.0 == r.pfad) {
                g.2.push((i, r.lage));
                continue;
            }
            let seite = match offen {
                Some(o) if o.rel == r.pfad => Some(o.seite.clone()),
                _ => t.bestand.get(&r.pfad).cloned(),
            };
            if let Some(seite) = seite.filter(|s| !bilder::ohne_foto(s)) {
                gruppen.push((r.pfad.clone(), seite, vec![(i, r.lage)]));
            }
        }
        let kette = gruppen
            .into_iter()
            .map(|(_, seite, reihen)| {
                let projekt = projekt.clone();
                let nummern: Vec<usize> = reihen.iter().map(|(i, _)| *i).collect();
                // Erst beim Lauf (nicht beim Bauen) in den Hintergrund: eine Seite nach der
                // anderen.
                Task::future(async move {
                    match blockierend(move || {
                        ausschnitte_der_seite(projekt, seite, reihen, frist, ausschnitt_von)
                    })
                    .await
                    {
                        Ok(v) => v,
                        Err(e) => nummern.into_iter().map(|i| (i, Err(e.clone()))).collect(),
                    }
                })
                .then(|v| {
                    Task::batch(
                        v.into_iter()
                            .map(|(i, r)| Task::done(Message::FundAusschnitt(i, r))),
                    )
                })
            })
            .reduce(Task::chain);
        let Some(kette) = kette else {
            return Task::none();
        };
        let (task, griff) = kette.abortable();
        if let Some(d) = self.fundstellen.as_mut() {
            d.bilder = Some(griff.abort_on_drop());
        }
        task
    }

    /// Nachrichten des Dialogs.
    pub(crate) fn fund_nachricht(&mut self, m: Message) -> Task<Message> {
        match m {
            Message::FundLesart(i, j) => {
                let l = self.fund_reihe(i).and_then(|r| r.wahl.get(j)).cloned();
                if let Some(l) = l {
                    return self.fund_lesung(i, l, Some(j));
                }
            }
            Message::FundEigene(i, s) => {
                if let Some(r) = self.fund_reihe_mut(i)
                    && !r.kurz
                {
                    r.eigene = s;
                }
            }
            Message::FundEigeneUebernehmen(i) => {
                let l = self
                    .fund_reihe(i)
                    .map(|r| r.eigene.trim().to_owned())
                    .filter(|l| !l.is_empty());
                if let Some(l) = l {
                    return self.fund_lesung(i, l, None);
                }
            }
            Message::FundUnsicher(i) => return self.fund_unsicher(i),
            Message::FundLassen(i) => {
                if let Some(r) = self.fund_reihe_mut(i)
                    && r.erledigt.is_none()
                    && !r.laeuft
                {
                    r.erledigt = Some(tr!("– gelassen", " – left as is").into());
                    r.fehler = None;
                    r.fehler_grund = None;
                    return self.fund_fertig_pruefen();
                }
            }
            Message::FundAlleLassen => {
                if let Some(d) = self.fundstellen.as_mut() {
                    for r in &mut d.reihen {
                        if r.erledigt.is_none() && !r.laeuft {
                            r.erledigt = Some(tr!("– gelassen", " – left as is").into());
                            r.fehler = None;
                            r.fehler_grund = None;
                        }
                    }
                }
                return self.fund_fertig_pruefen();
            }
            Message::FundGross(i) => {
                if let Some(r) = self.fund_reihe_mut(i) {
                    r.gross = !r.gross;
                }
            }
            Message::FundAusschnitt(i, ergebnis) => {
                if let Some(r) = self.fund_reihe_mut(i) {
                    match ergebnis {
                        Ok(h) => {
                            r.ausschnitt = Some(h);
                            r.bildfehler = None;
                        }
                        Err(e) => r.bildfehler = Some(e),
                    }
                }
            }
            Message::FundErgebnis(i, ergebnis) => return self.fund_ergebnis(i, ergebnis),
            Message::FundSchliessen => self.fund_schliessen(),
            Message::FundFertig(nr) => {
                if self
                    .fundstellen
                    .as_ref()
                    .is_some_and(|d| d.nr == nr && d.offen() == 0)
                {
                    self.fund_schliessen();
                    self.melden(ALLE_ERLEDIGT.t(), false, None);
                }
            }
            Message::FundSeite { tab, rel, seite } => {
                if let Some(t) = self.tab_mit_id(tab) {
                    t.uebersicht_auffrischen(&rel, &seite);
                }
            }
            _ => {}
        }
        Task::none()
    }

    fn fund_reihe(&self, i: usize) -> Option<&FundReihe> {
        self.fundstellen.as_ref()?.reihen.get(i)
    }

    fn fund_reihe_mut(&mut self, i: usize) -> Option<&mut FundReihe> {
        self.fundstellen.as_mut()?.reihen.get_mut(i)
    }

    pub(crate) fn fund_schliessen(&mut self) {
        self.fundstellen = None;
        self.fund_fokus = false;
    }

    /// Lesung `lesung` (Lesart `j` oder eingetippt) an Reihe `i`. Nie an Kurzschrift.
    fn fund_lesung(&mut self, i: usize, lesung: String, j: Option<usize>) -> Task<Message> {
        let Some(d) = self.fundstellen.as_ref() else {
            return Task::none();
        };
        let Some(r) = d.reihen.get(i) else {
            return Task::none();
        };
        if r.kurz || r.erledigt.is_some() || r.laeuft {
            return Task::none();
        }
        let v = match &d.art {
            FundArt::GleicheStelle { .. } => Vorhaben {
                erledigt: trf!(
                    "✓ hier als „{lesung}“ übernommen",
                    "✓ applied here as “{lesung}”"
                ),
                meldung: Some(trf!(
                    "„{lesung}“ in {} übernommen",
                    "“{lesung}” applied in {}",
                    wo(r)
                )),
                nichts: STELLE_GEAENDERT.t(),
                aenderung: Aenderung::Aufloesen {
                    n: r.n,
                    k: r.k,
                    stelle: r.stelle.clone(),
                    lesung: lesung.clone(),
                },
            },
            FundArt::Ersetzen { alt, .. } => {
                // Eine Lesart einer Stelle, oder die Stelle ist genau `alt`: auflösen; sonst
                // im Text ersetzen (pruefen.html:2287-2292).
                let ziel = j
                    .and_then(|j| r.wahl_stelle.get(j).cloned().flatten())
                    .or_else(|| r.genau.clone());
                let aenderung = match ziel {
                    Some((k, stelle)) => Aenderung::Aufloesen {
                        n: r.n,
                        k: Some(k),
                        stelle,
                        lesung: lesung.clone(),
                    },
                    None => Aenderung::Ersetzen {
                        n: r.n,
                        alt: alt.clone(),
                        neu: lesung.clone(),
                    },
                };
                Vorhaben {
                    erledigt: trf!("✓ hier „{lesung}“", "✓ here “{lesung}”"),
                    meldung: Some(trf!(
                        "„{lesung}“ in {} eingesetzt",
                        "“{lesung}” inserted in {}",
                        wo(r)
                    )),
                    nichts: ZEILE_GEAENDERT.t(),
                    aenderung,
                }
            }
        };
        self.fund_aendern(i, v)
    }

    /// „unsicher“: Prüfer unsicher; beim Ersetzen ohne Stelle wird `alt` zur Stelle.
    fn fund_unsicher(&mut self, i: usize) -> Task<Message> {
        let Some(d) = self.fundstellen.as_ref() else {
            return Task::none();
        };
        let Some(r) = d.reihen.get(i) else {
            return Task::none();
        };
        if r.erledigt.is_some() || r.laeuft {
            return Task::none();
        }
        let alt = match &d.art {
            FundArt::Ersetzen { alt, .. } => Some(alt.clone()),
            FundArt::GleicheStelle { .. } => None,
        };
        let v = Vorhaben {
            erledigt: tr!("◐ als unsicher gekennzeichnet", "◐ marked as unclear").into(),
            meldung: None,
            nichts: NICHT_MOEGLICH.t(),
            aenderung: Aenderung::Unsicher {
                n: r.n,
                k: r.k,
                stelle: r.stelle.clone(),
                alt,
            },
        };
        self.fund_aendern(i, v)
    }

    /// Die Änderung `v` an Reihe `i`: an der offenen Seite sofort (ein Rückgängig-Schritt),
    /// an einer anderen Seite im Hintergrund (nacheinander).
    fn fund_aendern(&mut self, i: usize, v: Vorhaben) -> Task<Message> {
        let Some(d) = self.fundstellen.as_ref() else {
            return Task::none();
        };
        let tab = d.tab;
        let pfad = d.reihen[i].pfad.clone();
        let Some(t) = self.fund_tab(tab) else {
            return Task::none();
        };
        let laedt = t.oeffnet.is_some();
        let hier = t.offen.as_ref().is_some_and(|o| o.rel == pfad);
        let editor = t.offen.as_ref().is_some_and(|o| o.editor.is_some());
        if !hier {
            let speichern = self.fund_zuerst_speichern(tab);
            let Some(d) = self.fundstellen.as_mut() else {
                return speichern;
            };
            let nr = d.nr;
            let r = &mut d.reihen[i];
            r.laeuft = true;
            r.fehler = None;
            r.fehler_grund = None;
            r.vorhaben = Some(v.clone());
            self.fund_warteschlange.push_back(Auftrag {
                nr,
                reihe: i,
                tab,
                rel: pfad,
                vorhaben: v,
            });
            return Task::batch([speichern, self.fund_weiter()]);
        }
        if laedt {
            self.melden(SEITE_LAEDT.t(), false, None);
            return Task::none();
        }
        // Eine Zeile im Feld der Liste erst mit „Fertig“ (ihr Wortpaar brächte ein neues
        // Angebot); eine offene Zeile der Spiegelseite wird übernommen wie in einer
        // Tipp-Pause (ohne Wortpaar, ihre Sitzung läuft weiter).
        if editor {
            self.melden(ERST_FERTIG.t(), false, None);
            return Task::none();
        }
        if !self.spiegel_pause_uebernehmen_in(tab) {
            return Task::none();
        }
        let speichern = self.fund_zuerst_speichern(tab);
        let Some(o) = self.tab_mit_id(tab).and_then(|t| t.offen.as_mut()) else {
            return speichern;
        };
        if o.gesperrt() {
            self.notfassung_melden();
            return speichern;
        }
        let mut probe = o.seite.clone();
        if anwenden(&mut probe, &v.aenderung) == 0 {
            self.fund_fehler(i, v.nichts, None);
            return speichern;
        }
        let titel = match v.aenderung {
            Aenderung::Aufloesen { .. } => tr!("Lesart übernommen", "Reading applied"),
            Aenderung::Unsicher { .. } => tr!("Unsicher gelassen", "Left as unclear"),
            Aenderung::Ersetzen { .. } => tr!("Ersetzt", "Replaced"),
        };
        o.schritt_abschliessen();
        o.aendern_als(titel, |s| *s = probe);
        o.schritt_abschliessen();
        Task::batch([speichern, self.fund_erledigt(i, v)])
    }

    /// Vor der ersten Änderung aus dem Angebot: die offene Seite speichern (nicht im
    /// Konflikt; ohne Änderung geschieht nichts).
    fn fund_zuerst_speichern(&mut self, tab: u64) -> Task<Message> {
        let Some(d) = self.fundstellen.as_mut() else {
            return Task::none();
        };
        if d.gespeichert {
            return Task::none();
        }
        d.gespeichert = true;
        let konflikt = self
            .fund_tab(tab)
            .and_then(|t| t.offen.as_ref())
            .is_none_or(|o| o.speicher == SpeicherStatus::Konflikt);
        if konflikt {
            Task::none()
        } else {
            self.speichern_starten(tab)
        }
    }

    /// Läuft oder wartet eine Änderung einer anderen Seite des Tabs `tab`? (Ein Export
    /// wartet darauf, Task 33.)
    pub(crate) fn fund_offen_fuer(&self, tab: u64) -> bool {
        self.fund_laeuft.as_ref().is_some_and(|l| l.tab == tab)
            || self.fund_warteschlange.iter().any(|a| a.tab == tab)
    }

    /// D-I4: Startet eine wartende Änderung, wenn keine läuft (nach jeder Nachricht: eine,
    /// die auf das Speichern ihrer Seite wartete, läuft, sobald es fertig ist).
    pub(crate) fn fund_weiter_wenn_frei(&mut self) -> Task<Message> {
        if self.fund_laeuft.is_some() || self.fund_warteschlange.is_empty() {
            return Task::none();
        }
        self.fund_weiter()
    }

    /// Startet die nächste wartende Änderung einer anderen Seite, wenn keine läuft. Läuft
    /// für ihre Seite gerade ein Speichern (R44/R49), wartet sie, bis es fertig ist: nie
    /// zwei Schreiber für dieselbe Seite (D-I4).
    fn fund_weiter(&mut self) -> Task<Message> {
        if self.fund_laeuft.is_some() {
            return Task::none();
        }
        if let Some(a) = self.fund_warteschlange.front()
            && let Some(name) = self.fund_tab(a.tab).map(|t| t.notablage_name())
            && self
                .laufende
                .iter()
                .any(|l| l.schluessel.0 == name && l.schluessel.1 == a.rel)
        {
            return Task::none();
        }
        let zeit = self.uhr.stempel();
        let Some(Auftrag {
            nr,
            reihe: i,
            tab,
            rel,
            vorhaben: v,
        }) = self.fund_warteschlange.pop_front()
        else {
            return Task::none();
        };
        let Some((projekt, frist)) = self.fund_tab(tab).map(|t| (t.projekt.clone(), t.frist))
        else {
            // Der Tab ist zu: der Auftrag entfällt.
            return self.fund_weiter();
        };
        let name = self
            .fund_tab(tab)
            .map(|t| t.notablage_name())
            .unwrap_or_default();
        let fremd = self.fremd_beginnt(tab, (name, rel.clone()));
        self.fund_laeuft = Some(Laufend {
            nr,
            reihe: i,
            tab,
            meldung: v.meldung.clone(),
            fremd,
        });
        let a = v.aenderung;
        let rel_lauf = rel.clone();
        Task::perform(
            blockierend(move || {
                let mut neu = None;
                let e = sammeln::seite_aendern(&projekt, &rel_lauf, frist, &zeit, &mut |s| {
                    let z = anwenden(s, &a);
                    if z > 0 {
                        neu = Some(s.clone());
                    }
                    z
                });
                (e.map_err(|f| f.to_string()), neu)
            }),
            |r| r,
        )
        .then(move |r| match r {
            Ok((Ok((zahl, stand)), neu)) => {
                let ergebnis = Task::done(Message::FundErgebnis(i, Ok((zahl, stand))));
                match neu {
                    Some(seite) if zahl > 0 => Task::done(Message::FundSeite {
                        tab,
                        rel: rel.clone(),
                        seite: Box::new(seite),
                    })
                    .chain(ergebnis),
                    _ => ergebnis,
                }
            }
            Ok((Err(e), _)) | Err(e) => Task::done(Message::FundErgebnis(i, Err(e))),
        })
    }

    /// Ergebnis der laufenden Änderung im Hintergrund.
    fn fund_ergebnis(
        &mut self,
        i: usize,
        ergebnis: Result<(u32, String), String>,
    ) -> Task<Message> {
        let laufend = self.fund_laeuft.take();
        if let Some(l) = &laufend {
            self.fremd_fertig(l.fremd);
        }
        let passt = laufend.as_ref().is_some_and(|l| {
            l.reihe == i && self.fundstellen.as_ref().is_some_and(|d| d.nr == l.nr)
        });
        let mut folgen = Vec::new();
        if passt {
            let v = self.fund_reihe_mut(i).and_then(|r| {
                r.laeuft = false;
                r.vorhaben.take()
            });
            match (ergebnis, v) {
                (Ok((zahl, _)), Some(v)) if zahl > 0 => folgen.push(self.fund_erledigt(i, v)),
                (Ok(_), Some(v)) => self.fund_fehler(i, v.nichts, None),
                (Err(e), _) => self.fund_fehler(i, NICHT_GESPEICHERT.t(), Some(e)),
                _ => {}
            }
        } else if let Some(l) = laufend {
            // Der Dialog ist inzwischen zu: nur melden.
            match ergebnis {
                Ok((zahl, _)) if zahl > 0 => {
                    if let Some(m) = l.meldung {
                        self.melden(m, false, None);
                    }
                }
                Err(e) => self.melden(format!("{NICHT_GESPEICHERT}: {e}"), true, None),
                Ok(_) => {}
            }
        }
        folgen.push(self.fund_weiter());
        Task::batch(folgen)
    }

    fn fund_fehler(&mut self, i: usize, text: &str, grund: Option<String>) {
        if let Some(r) = self.fund_reihe_mut(i) {
            r.laeuft = false;
            r.vorhaben = None;
            r.fehler = Some(text.to_owned());
            r.fehler_grund = grund;
        }
    }

    /// Reihe `i` ist erledigt: Vermerk, Meldung; nachfolgende Stellen derselben Zeile rücken
    /// eine Nummer vor (pruefen.html:1669).
    fn fund_erledigt(&mut self, i: usize, v: Vorhaben) -> Task<Message> {
        let Some(d) = self.fundstellen.as_mut() else {
            return Task::none();
        };
        let (pfad, n) = (d.reihen[i].pfad.clone(), d.reihen[i].n);
        if let Aenderung::Aufloesen { k: Some(k), .. } = v.aenderung {
            for (j, x) in d.reihen.iter_mut().enumerate() {
                if j == i || x.pfad != pfad || x.n != n {
                    continue;
                }
                let vor = |kk: &mut usize| {
                    if *kk > k {
                        *kk -= 1;
                    }
                };
                if let Some(kk) = x.k.as_mut() {
                    vor(kk);
                }
                for (kk, _) in x.wahl_stelle.iter_mut().flatten() {
                    vor(kk);
                }
                if let Some((kk, _)) = x.genau.as_mut() {
                    vor(kk);
                }
            }
        }
        let r = &mut d.reihen[i];
        r.erledigt = Some(v.erledigt);
        r.fehler = None;
        r.fehler_grund = None;
        r.vorhaben = None;
        if let Some(m) = v.meldung {
            self.melden(m, false, None);
        }
        self.fund_fertig_pruefen()
    }

    /// Sind alle Reihen erledigt, schließt sich der Dialog nach [`SCHLIESSEN_NACH`].
    fn fund_fertig_pruefen(&self) -> Task<Message> {
        let Some(d) = self.fundstellen.as_ref() else {
            return Task::none();
        };
        if d.offen() > 0 {
            return Task::none();
        }
        let nr = d.nr;
        Task::perform(
            blockierend(|| std::thread::sleep(SCHLIESSEN_NACH)),
            move |_| Message::FundFertig(nr),
        )
    }
}

/// Nutzeraktion im Feld „Fundstellen“? Sie übernimmt keine offene Zeile (deren Sitzung
/// liefe sonst aus und brächte ein neues Angebot, R81) und gibt dem Feld den Fokus für Esc.
pub fn im_feld(m: &Message) -> bool {
    matches!(
        m,
        Message::FundLesart(..)
            | Message::FundEigene(..)
            | Message::FundEigeneUebernehmen(_)
            | Message::FundUnsicher(_)
            | Message::FundLassen(_)
            | Message::FundAlleLassen
            | Message::FundGross(_)
            | Message::FundSchliessen
    )
}

// ---------- Ansicht ----------

/// Knopf „unsicher“: violett wie die Stellen des Prüfers.
fn unsicher_knopf(_: &Theme, s: button::Status) -> button::Style {
    let rand = if matches!(s, button::Status::Hovered | button::Status::Pressed) {
        2.0
    } else {
        1.0
    };
    button::Style {
        background: Some(stil::VIOLETT_GRUND.into()),
        text_color: stil::VIOLETT,
        border: stil::rand(stil::VIOLETT, rand, 6.0),
        ..Default::default()
    }
}

/// Rahmen um den Ausschnitt.
fn bild_rahmen(_: &Theme) -> container::Style {
    container::Style {
        background: Some(stil::LEISTE.into()),
        border: stil::rand(stil::LINIE, 1.0, 4.0),
        ..Default::default()
    }
}

/// Stelle wie in der Abschrift: Bernstein-Grund.
fn stelle_feld(_: &Theme) -> container::Style {
    container::Style {
        background: Some(stil::BERNSTEIN_GRUND.into()),
        border: stil::rand(stil::BERNSTEIN_PUNKT, 1.0, 4.0),
        text_color: Some(stil::TINTE),
        ..Default::default()
    }
}

/// Zeilentext mit `alt` hervorgehoben.
fn markiert<'a>(text: &'a str, alt: &str) -> Element<'a, Message> {
    let mut teile: Vec<Span<'a, (), Font>> = Vec::new();
    let mut bis = 0;
    for p in wort_treffer(text, alt) {
        if p > bis {
            teile.push(span(&text[bis..p]).font(stil::MONO));
        }
        teile.push(
            span(&text[p..p + alt.len()])
                .font(stil::MONO)
                .background(stil::MARKIERT),
        );
        bis = p + alt.len();
    }
    if bis < text.len() {
        teile.push(span(&text[bis..]).font(stil::MONO));
    }
    rich_text(teile).size(14).into()
}

fn reihe_ansicht<'a>(
    d: &'a FundstellenDialog,
    i: usize,
    r: &'a FundReihe,
    ohne_foto: bool,
) -> Element<'a, Message> {
    let (breite, hoehe) = if r.gross {
        (Length::Fill, 220.0)
    } else {
        (Length::Fixed(300.0), 76.0)
    };
    let bild: Element<'a, Message> = match &r.ausschnitt {
        Some(h) => viewer(h.clone())
            .width(breite)
            .height(hoehe)
            .min_scale(0.25)
            .max_scale(8.0)
            .into(),
        None => {
            let leer = container(text("…").size(12))
                .center_x(breite)
                .center_y(hoehe)
                .style(stil::foto_feld);
            match &r.bildfehler {
                Some(f) => hinweis(leer, f.as_str()),
                None => leer.into(),
            }
        }
    };
    let gross = hinweis(
        button(text("⤢").size(12))
            .padding([0, 5])
            .style(stil::foto_knopf(r.gross))
            .on_press(Message::FundGross(i)),
        GROSS_TIPP.t(),
    );
    let bildbox = stack![
        bild,
        container(gross)
            .width(Length::Fill)
            .align_right(Length::Fill)
            .padding(3)
    ]
    .width(breite)
    .height(hoehe);
    let bildbox = container(bildbox).style(bild_rahmen);

    let mut ort = Row::new().spacing(6).align_y(Alignment::Center);
    if r.geprueft {
        ort = ort.push(
            text(tr!("✓ geprüfte Seite ·", "✓ reviewed page ·"))
                .size(12)
                .color(stil::GEDAEMPFT),
        );
    }
    ort = ort.push(text(r.ort.as_str()).size(12).color(stil::GEDAEMPFT));
    let inhalt: Element<'a, Message> = if r.kurz {
        hinweis(
            text("∿").size(18).font(stil::MONO).color(stil::VIOLETT),
            KURZ_TIPP.t(),
        )
    } else {
        match &d.art {
            FundArt::Ersetzen { alt, .. } => markiert(&r.text, alt),
            FundArt::GleicheStelle { .. } => {
                container(text(r.text.as_str()).size(14).font(stil::MONO))
                    .padding([1, 5])
                    .style(stelle_feld)
                    .into()
            }
        }
    };
    let mut info_spalte = Column::new()
        .spacing(5)
        .width(Length::Fill)
        .push(ort)
        .push(inhalt);
    if let Some(e) = &r.erledigt {
        info_spalte = info_spalte.push(
            text(e.as_str())
                .size(13)
                .font(stil::SANS_HALBFETT)
                .color(stil::GRUEN),
        );
    } else if r.laeuft {
        info_spalte = info_spalte.push(
            text(tr!("Wird gespeichert …", "Saving …"))
                .size(12)
                .color(stil::GEDAEMPFT),
        );
    } else {
        let mut knoepfe = Row::new().spacing(5).align_y(Alignment::Center);
        for (j, w) in r.wahl.iter().enumerate() {
            knoepfe = knoepfe.push(hinweis(
                button(text(w.as_str()).size(13).font(stil::MONO))
                    .padding([3, 9])
                    .style(stil::chip(j == 0))
                    .on_press(Message::FundLesart(i, j)),
                trf!("Hier „{w}“ übernehmen", "Apply “{w}” here"),
            ));
        }
        if !r.kurz {
            knoepfe = knoepfe.push(
                text_input(EIGENE_PLATZHALTER.t(), &r.eigene)
                    .width(150)
                    .size(13)
                    .padding([4, 8])
                    .style(stil::feld)
                    .on_input(move |s| Message::FundEigene(i, s))
                    .on_submit(Message::FundEigeneUebernehmen(i)),
            );
        }
        knoepfe = knoepfe
            .push(hinweis(
                button(text(tr!("unsicher", "unsure")).size(13))
                    .padding([3, 10])
                    .style(unsicher_knopf)
                    .on_press(Message::FundUnsicher(i)),
                UNSICHER_TIPP.t(),
            ))
            .push(hinweis(
                button(text(tr!("lassen", "leave")).size(13))
                    .padding([3, 10])
                    .style(stil::knopf)
                    .on_press(Message::FundLassen(i)),
                LASSEN_TIPP.t(),
            ));
        info_spalte = info_spalte.push(knoepfe.wrap().vertical_spacing(5));
    }
    if let Some(f) = &r.fehler {
        let mut z = Row::new()
            .spacing(6)
            .align_y(Alignment::Center)
            .push(text(f.as_str()).size(12).color(stil::FEHLER_TEXT));
        if let Some(g) = &r.fehler_grund {
            z = z.push(info(g.as_str()));
        }
        info_spalte = info_spalte.push(z);
    }
    let zeile: Element<'a, Message> = if ohne_foto {
        info_spalte.into()
    } else if r.gross {
        column![bildbox, info_spalte].spacing(8).into()
    } else {
        row![bildbox, info_spalte].spacing(12).into()
    };
    container(zeile).padding([8, 0]).into()
}

/// Höchste Höhe der Liste im Feld (Bildschirmpunkte).
const LISTE_HOEHE: f32 = 380.0;
/// Breite des Felds.
const FELD_BREITE: f32 = 820.0;

/// Tooltip ✕.
pub const SCHLIESSEN_TIPP: sprache::Wort = sprache::Wort::neu(
    "Angebot schließen (Esc, wenn das Feld den Fokus hat)",
    "Close suggestion (Esc when the field has focus)",
);

/// Das Feld „Fundstellen“: eine Karte unten rechts über dem Inhalt (R81: nicht modal, es
/// nimmt nie den Fokus, Tippen und Diktat gehen weiter an Spiegelseite bzw. Feld). Nur im
/// Tab, zu dem es gehört; sonst ein leerer Platz (der Baum der Ansicht bleibt gleich).
pub fn ansicht(app: &App) -> Element<'_, Message> {
    let Some(d) = app
        .fundstellen
        .as_ref()
        .filter(|d| !app.datei_offen && app.projekt().is_some_and(|t| t.id == d.tab))
    else {
        return space().height(0).into();
    };
    let mut liste = Column::new().spacing(0).padding([0, 12]);
    let mut aehnlich = false;
    for (i, r) in d.reihen.iter().enumerate() {
        if !r.gleich && !aehnlich {
            aehnlich = true;
            liste = liste.push(
                container(
                    text(tr!(
                        "Gleiches Glossarzeichen, anders gelesen",
                        "Same glossary character, read differently"
                    ))
                    .size(12)
                    .font(stil::SANS_HALBFETT)
                    .color(stil::GEDAEMPFT),
                )
                .padding([8, 0]),
            );
        }
        if i > 0 {
            liste = liste.push(linie());
        }
        let ohne_foto = app
            .projekt()
            .and_then(|t| t.bestand.get(&r.pfad))
            .is_some_and(bilder::ohne_foto);
        liste = liste.push(reihe_ansicht(d, i, r, ohne_foto));
    }
    let offen = d.offen();
    let rest = if offen > 0 {
        trf!("noch {offen} offen", "{offen} still open")
    } else {
        String::new()
    };
    let kopf = row![
        text(d.titel.as_str()).size(16).font(stil::SANS_HALBFETT),
        info(d.unterzeile.as_str()),
        space().width(Length::Fill),
        hinweis(
            button(text("✕").size(13))
                .padding([2, 8])
                .style(stil::flach)
                .on_press(Message::FundSchliessen),
            SCHLIESSEN_TIPP.t(),
        ),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let fuss = row![
        space().width(Length::Fill),
        text(rest).size(13).color(stil::GEDAEMPFT),
        hinweis(
            button(text(tr!("Alle lassen", "Leave all")).size(13))
                .padding([5, 12])
                .style(stil::knopf)
                .on_press_maybe((offen > 0).then_some(Message::FundAlleLassen)),
            ALLE_LASSEN_TIPP.t(),
        ),
        button(text(tr!("Schließen", "Close")).size(13))
            .padding([5, 12])
            .style(stil::knopf)
            .on_press(Message::FundSchliessen),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let karte = container(
        column![
            kopf,
            container(scrollable(liste).height(Length::Shrink)).max_height(LISTE_HOEHE),
            linie(),
            fuss,
        ]
        .spacing(10),
    )
    .padding(14)
    .width(FELD_BREITE)
    .style(stil::menue);
    container(opaque(karte))
        .width(Length::Fill)
        .height(Length::Fill)
        .align_right(Length::Fill)
        .align_bottom(Length::Fill)
        .padding([16, 18])
        .into()
}
