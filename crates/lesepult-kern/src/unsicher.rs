//! Unsichere Stellen `[?…]` und Kurzschrift-Wortbilder einer Seite (Review Focus 4).
//!
//! Die Liste `unsicher` einer Zeile hat je Stelle `[?…]` einen Eintrag, **in
//! Textreihenfolge** (`FORMAT.md`, „Zeilen“). Alle Funktionen hier halten sie
//! passend zum Text, wenn der Text sich ändert (Bearbeiten, Auflösen, „∿ ist
//! Kurzschrift“), und lassen dabei jedes Feld eines Eintrags stehen, auch
//! unbekannte (`kasten`, `pruefer`, `maschine`, …). Schlüssel werden nur mit
//! `shift_remove` entfernt; Listen werden aus den vorhandenen Werten umgeordnet, nie
//! aus Ansichten neu gebaut.
//!
//! Gespiegelt aus `werkzeuge/sammel.py` (`stelle_aufloesen`, `_personen_ersetzen`,
//! `pruefer_unsicher`, `_neu_unsicher`) und `pruefen.html` (`abgleichen`,
//! `personenNachziehen`, `naechsteUnsichere`, `wbLesen`, Rahmen, Knöpfe der Stelle,
//! `schliesseInPlace`). Alle Positionen sind **Byte**-Stellen im UTF-8-Text (R18).
//! Seitenstand und `bearbeitet` setzt der Aufrufer ([`Seite::als_bearbeitet`]).
//!
//! **Zwei Wege, die Liste an den Text anzupassen:**
//! * [`abgleichen`] ordnet über den **Text** der Stelle zu (wie die Web-App). Das
//!   braucht es, wenn der Quelltext einer Zeile roh geändert wurde (Quelltextfeld,
//!   Ersetzen): dann gibt es keine andere Spur. Ändert sich der Text einer Stelle,
//!   verliert ihr Eintrag dabei seine Felder (neuer Eintrag).
//! * [`nach_bearbeitung`] ordnet über die **Herkunft** aus dem Zeilenmodell zu
//!   (R22): Korrigieren in der Stelle, Teilen durch „∿ Kurzschrift“ oder Löschen
//!   anderer Stellen lassen `kasten`, `pruefer`, `maschine` usw. am richtigen
//!   Eintrag. Das ist der Weg für das Bearbeiten im Feld.
//!
//! **Kurzschrift liest nur ein Mensch:** [`wortbild_lesen`] schreibt ausschließlich
//! eine Lesung, die jemand eingetippt hat; nichts hier schlägt Lesungen vor.

use crate::auszeichnung::lage_in_zeile;
use crate::kurzschrift::{KurzStelle, ist_kurz_u, kurz_stellen, wahr};
use crate::seite::Seite;
use crate::zeilenmodell::{FormatArt, NichtDarstellbar, Vermerk, Zeilenmodell, js_leerraum};
use regex::Regex;
use serde_json::{Map, Value, json};
use std::sync::LazyLock;

/// `STELLE` (`sammel.py:15`, `pruefen.html:408`).
static STELLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[\?[^\]]*\]").expect("gültiger Ausdruck"));

/// `ohneAuszeichnung` (`pruefen.html:2180`): `[?` und `] _ ⟨ ⟩` fallen weg.
static OHNE_AUSZEICHNUNG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[\?|[\]_⟨⟩]").expect("gültiger Ausdruck"));

/// Meldung der Web-App, wenn eine Stelle nicht mehr zum Text passt
/// (`pruefen.html:1761`, `1263`).
const GEAENDERT: sprache::Wort = sprache::Wort::neu(
    "Stelle hat sich geändert – Zeile neu wählen",
    "Passage has changed – select the line again",
);

/// Felder eines Eintrags, die beim Auflösen mit ersetzt werden (`sammel.py:112`).
const EINTRAG_FELDER: [&str; 5] = ["alter", "ursache", "bemerkung", "hausnummer", "datum"];

// ---------- kleine Helfer ----------

fn text_der(z: &Map<String, Value>) -> &str {
    z.get("text").and_then(Value::as_str).unwrap_or("")
}

fn ohne_spitz(s: &str) -> String {
    s.replace(['⟨', '⟩'], "")
}

/// Inneres einer Stelle `[?…]` (ohne `[?` und `]`).
fn innen(stelle: &str) -> &str {
    stelle
        .strip_prefix("[?")
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or("")
}

/// JavaScript-Wahrheitswert (`if (x)`): anders als Python sind `[]` und `{}` wahr.
fn js_wahr(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Array(_) | Value::Object(_)) => true,
        Some(v) => wahr(v),
    }
}

/// `+x.toFixed(stellen)` wie JavaScript: nächste Dezimalzahl, bei genauem Gleichstand
/// die betragsmäßig größere (Rust und Python runden dort zur geraden Ziffer).
pub fn js_fest(x: f64, stellen: usize) -> f64 {
    if !x.is_finite() {
        return x;
    }
    let betrag = x.abs();
    // genaue Dezimalentwicklung (ein f64 hat höchstens 1074 Nachkommastellen)
    let genau = format!("{betrag:.1100}");
    let komma = genau.find('.').unwrap_or(genau.len());
    let rest = genau.get(komma + 1 + stellen..).unwrap_or("");
    let gleichstand = rest.starts_with('5') && rest[1..].bytes().all(|b| b == b'0');
    let gerundet: f64 = if gleichstand {
        let schritt = 10f64.powi(stellen as i32);
        let abgeschnitten: f64 = genau[..komma + 1 + stellen].parse().unwrap_or(betrag);
        let n = (abgeschnitten * schritt).round() + 1.0;
        format!("{:.*}", stellen, n / schritt)
            .parse()
            .unwrap_or(betrag)
    } else {
        format!("{betrag:.stellen$}").parse().unwrap_or(betrag)
    };
    if x < 0.0 { -gerundet } else { gerundet }
}

/// Zahl als JSON-Wert (`NaN`/`∞` werden `null`).
fn zahl_wert(x: f64) -> Value {
    Value::from(x)
}

fn kasten_wert(k: [f64; 4]) -> Value {
    Value::Array(k.iter().map(|&x| zahl_wert(x)).collect())
}

fn umriss_wert(u: &[[f64; 2]]) -> Value {
    Value::Array(
        u.iter()
            .map(|p| Value::Array(vec![zahl_wert(p[0]), zahl_wert(p[1])]))
            .collect(),
    )
}

/// `true` → Feld auf `true` setzen, `false` → Feld entfernen (JavaScript `delete`).
fn flag_schreiben(u: &mut Map<String, Value>, feld: &str, an: bool) {
    if an {
        u.insert(feld.into(), Value::Bool(true));
    } else {
        u.shift_remove(feld);
    }
}

/// Ist das Feld eine Liste oder fehlt es (auch `null`)? Sonst fassen wir es nicht an.
fn liste_oder_leer(z: &Map<String, Value>, feld: &str) -> bool {
    matches!(z.get(feld), None | Some(Value::Null | Value::Array(_)))
}

/// Liste `feld` (fehlend oder `null` → neue Liste). Vorher mit [`liste_oder_leer`] prüfen.
fn liste_mut<'a>(z: &'a mut Map<String, Value>, feld: &str) -> &'a mut Vec<Value> {
    if !matches!(z.get(feld), Some(Value::Array(_))) {
        z.insert(feld.into(), Value::Array(Vec::new()));
    }
    match z.get_mut(feld) {
        Some(Value::Array(l)) => l,
        _ => unreachable!("eben als Liste gesetzt"),
    }
}

fn unsicher_liste(z: &Map<String, Value>) -> &[Value] {
    z.get("unsicher")
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn stelle_von(u: &Value) -> Option<&str> {
    u.get("stelle").and_then(Value::as_str)
}

fn eintrag_mut(s: &mut Seite, zi: usize, k: usize) -> Option<&mut Map<String, Value>> {
    s.zeile_mut(zi)?
        .get_mut("unsicher")?
        .as_array_mut()?
        .get_mut(k)?
        .as_object_mut()
}

/// Neuer Eintrag wie in `abgleichen` (`pruefen.html:476-477`): `x` anteilig in
/// UTF-16-Einheiten (wie `m.index` und `text.length`), auf 2 Stellen.
fn neuer_eintrag(text: &str, start: usize, stelle: &str) -> Map<String, Value> {
    let vor = text[..start].encode_utf16().count() as f64;
    let laenge = text.encode_utf16().count().max(1) as f64;
    let x = js_fest(0.06 + (vor / laenge) * 0.85, 2);
    let i = ohne_spitz(innen(stelle));
    let lesarten = if i.is_empty() { json!([]) } else { json!([i]) };
    let mut u = Map::new();
    u.insert("stelle".into(), Value::String(stelle.into()));
    u.insert("x".into(), zahl_wert(x));
    u.insert("lesarten".into(), lesarten);
    u.insert("zeichen".into(), Value::Null);
    u.insert("grund".into(), Value::String(String::new()));
    u
}

// ---------- abgleichen ----------

/// `unsicher` an die `[?…]` des Texts anpassen, wie `abgleichen`
/// (`pruefen.html:471-481`): je Stelle in Textreihenfolge der erste noch freie Eintrag
/// mit genau diesem `stelle`-Text (mit **allen** Feldern), sonst ein neuer
/// `{stelle, x, lesarten, zeichen: null, grund: ""}`; übrige Einträge fallen weg, eine
/// leere Liste wird entfernt.
///
/// Zuordnung über den **Text**: für rohe Änderungen am Quelltext. Nach dem Bearbeiten
/// im Feld gilt [`nach_bearbeitung`] (Zuordnung über die Herkunft). Ist `unsicher`
/// vorhanden, aber keine Liste (kaputte Datei), bleibt die Zeile unverändert.
pub fn abgleichen(z: &mut Map<String, Value>) {
    if !liste_oder_leer(z, "unsicher") {
        return;
    }
    let text = text_der(z).to_owned();
    let mut alt = match z.get_mut("unsicher") {
        Some(Value::Array(l)) => std::mem::take(l),
        _ => Vec::new(),
    };
    let mut neu = Vec::new();
    for m in STELLE.find_iter(&text) {
        let gleich = alt.iter().position(|u| stelle_von(u) == Some(m.as_str()));
        neu.push(match gleich {
            Some(i) => alt.remove(i),
            None => Value::Object(neuer_eintrag(&text, m.start(), m.as_str())),
        });
    }
    if neu.is_empty() {
        z.shift_remove("unsicher");
    } else {
        z.insert("unsicher".into(), Value::Array(neu));
    }
}

// ---------- Personen ----------

/// Zeilennummer als Zahl (`1` und `1.0` sind gleich, wie in Python und JavaScript).
pub(crate) fn nummer(z: &Map<String, Value>) -> Option<f64> {
    z.get("n").and_then(Value::as_f64)
}

/// Einträge der Seite, zu denen Zeile `n` gehört.
fn eintraege_der_zeile(s: &mut Seite, n: f64) -> impl Iterator<Item = &mut Map<String, Value>> {
    s.doc_mut()
        .get_mut("eintraege")
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
        .filter_map(Value::as_object_mut)
        .filter(move |e| {
            e.get("zeilen")
                .and_then(Value::as_array)
                .is_some_and(|l| l.iter().any(|v| v.as_f64() == Some(n)))
        })
}

fn personen_mut(e: &mut Map<String, Value>) -> impl Iterator<Item = &mut Map<String, Value>> {
    e.get_mut("personen")
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
        .filter_map(Value::as_object_mut)
}

/// Ersetzen in Personen (`neu_person`) und den Feldern [`EINTRAG_FELDER`]
/// (`neu_feld`); zählt die geänderten Felder.
pub(crate) fn ersetzen_in_eintraegen(
    s: &mut Seite,
    n: f64,
    alt: &str,
    neu_person: &str,
    neu_feld: &str,
) -> u32 {
    // Python schützt leeres `alt` im Aufrufer (`sammel.py:218`)
    if alt.is_empty() {
        return 0;
    }
    let mut zahl = 0;
    for e in eintraege_der_zeile(s, n) {
        for p in personen_mut(e) {
            for v in p.values_mut() {
                if let Value::String(t) = v
                    && t.contains(alt)
                {
                    *t = t.replace(alt, neu_person);
                    zahl += 1;
                }
            }
        }
        for feld in EINTRAG_FELDER {
            if let Some(Value::String(t)) = e.get_mut(feld)
                && t.contains(alt)
            {
                *t = t.replace(alt, neu_feld);
                zahl += 1;
            }
        }
    }
    zahl
}

/// Wie `_personen_ersetzen` (`sammel.py:105-114`): in den Einträgen mit Zeile `n`
/// jedes Textfeld der Personen und `alter`, `ursache`, `bemerkung`, `hausnummer`,
/// `datum`: `alt` überall durch `neu` (Teilzeichenfolge, wie `str.replace`). Gibt die
/// Zahl der Felder zurück, in denen `alt` vorkam. Personen, die kein Objekt sind,
/// werden übersprungen (Python bräche ab). Leeres `alt` ändert nichts (0).
pub fn personen_ersetzen(s: &mut Seite, n: i64, alt: &str, neu: &str) -> u32 {
    ersetzen_in_eintraegen(s, n as f64, alt, neu, neu)
}

/// Wie `personenNachziehen` (`pruefen.html:2194-2203`) nach einer Korrektur
/// `alt` → `neu` in Zeile `n`: in jedem Textfeld jeder Person der zugehörigen
/// Einträge die erste passende Variante ersetzen: `alt` → `neu`, sonst
/// `[?alt']` → `neu'`, sonst `alt'` → `neu'` (`'` = ohne `[?`, `]`, `_`, `⟨`, `⟩`).
/// Ersetzt werden nur **ganze Wörter** (R81, Schluss-Review A-M1: die Web-App ersetzte
/// Teilzeichenfolgen, aus „Anna“ → „Anne“ würde sonst „Annamaria“ → „Annemaria“): vor und
/// hinter der Fundstelle steht kein Buchstabe und keine Ziffer. Felder des Eintrags selbst
/// bleiben. Gibt die Zahl der geänderten Felder zurück.
pub fn personen_nachziehen(s: &mut Seite, n: i64, alt: &str, neu: &str) -> u32 {
    nachziehen_bei(s, n as f64, alt, neu)
}

/// Wie [`personen_nachziehen`] für die Zeile mit Index `zi`; ihre Nummer wird als Zahl
/// verglichen ([`nummer`]: `3.5` ist nicht `3`). Ohne Nummer geschieht nichts.
pub fn personen_nachziehen_in(s: &mut Seite, zi: usize, alt: &str, neu: &str) -> u32 {
    match s.zeile(zi).and_then(nummer) {
        Some(n) => nachziehen_bei(s, n, alt, neu),
        None => 0,
    }
}

/// `alt` in `t` durch `neu`, nur wo es ein ganzes Wort ist (kein Buchstabe, keine Ziffer
/// davor oder dahinter); `None`, wenn es so nicht vorkommt.
fn ganze_woerter_ersetzen(t: &str, alt: &str, neu: &str) -> Option<String> {
    let wort = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    let mut aus = String::with_capacity(t.len());
    let mut ab = 0;
    let mut gefunden = false;
    for (p, _) in t.match_indices(alt) {
        if p < ab {
            continue;
        }
        let vor = t[..p].chars().next_back();
        let nach = t[p + alt.len()..].chars().next();
        let grenze_vor = !(wort(vor) && alt.chars().next().is_some_and(char::is_alphanumeric));
        let grenze_nach =
            !(wort(nach) && alt.chars().next_back().is_some_and(char::is_alphanumeric));
        if grenze_vor && grenze_nach {
            aus.push_str(&t[ab..p]);
            aus.push_str(neu);
            ab = p + alt.len();
            gefunden = true;
        }
    }
    gefunden.then(|| {
        aus.push_str(&t[ab..]);
        aus
    })
}

fn nachziehen_bei(s: &mut Seite, n: f64, alt: &str, neu: &str) -> u32 {
    let ohne = |t: &str| OHNE_AUSZEICHNUNG.replace_all(t, "").into_owned();
    let varianten = [
        (alt.to_owned(), neu.to_owned()),
        (format!("[?{}]", ohne(alt)), ohne(neu)),
        (ohne(alt), ohne(neu)),
    ];
    let mut zahl = 0;
    for e in eintraege_der_zeile(s, n) {
        for p in personen_mut(e) {
            for v in p.values_mut() {
                let Value::String(t) = v else { continue };
                if let Some(neu_text) = varianten
                    .iter()
                    .filter(|(x, _)| !x.is_empty())
                    .find_map(|(x, y)| ganze_woerter_ersetzen(t, x, y))
                {
                    *t = neu_text;
                    zahl += 1;
                }
            }
        }
    }
    zahl
}

// ---------- Auflösen ----------

/// Welche Fassung des Auflösens: `sammel.stelle_aufloesen` oder `aufloesen` der
/// Web-App (nur über [`wortbild_lesen`]).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Fassung {
    Sammel,
    Web,
}

fn aufloesen_mit(
    s: &mut Seite,
    zi: usize,
    k: usize,
    lesung: &str,
    von: &str,
    fassung: Fassung,
) -> bool {
    let Some(z) = s.zeile_mut(zi) else {
        return false;
    };
    let text = text_der(z).to_owned();
    let Some(m) = STELLE.find_iter(&text).nth(k) else {
        return false;
    };
    let passt = unsicher_liste(z).get(k).and_then(stelle_von) == Some(m.as_str());
    if !passt || !liste_oder_leer(z, "aufgeloest") {
        return false;
    }
    let uns = liste_mut(z, "unsicher");
    let Value::Object(u) = uns.remove(k) else {
        unreachable!("ein Eintrag mit `stelle` ist ein Objekt")
    };
    let leer = uns.is_empty();
    let stelle = m.as_str();
    let i = innen(stelle);
    // `aufgeloest_text` (`sammel.py:28-30`)
    let ersatz = if ohne_spitz(i) == lesung { i } else { lesung };
    let neu_text = format!("{}{}{}", &text[..m.start()], ersatz, &text[m.end()..]);
    z.insert("text".into(), Value::String(neu_text));
    if leer {
        z.shift_remove("unsicher");
    }
    let mut beleg = Map::new();
    beleg.insert("stelle".into(), Value::String(stelle.into()));
    beleg.insert("lesung".into(), Value::String(lesung.into()));
    beleg.insert("x".into(), u.get("x").cloned().unwrap_or(Value::Null));
    let zeichen = match (fassung, u.get("zeichen")) {
        // `u.zeichen || null` (`pruefen.html:1074`)
        (Fassung::Web, z) if !js_wahr(z) => Value::Null,
        (_, z) => z.cloned().unwrap_or(Value::Null),
    };
    beleg.insert("zeichen".into(), zeichen);
    beleg.insert("von".into(), Value::String(von.into()));
    let kasten = u.get("kasten");
    let mit_kasten = match fassung {
        Fassung::Sammel => kasten.is_some_and(wahr),
        Fassung::Web => js_wahr(kasten),
    };
    if mit_kasten && let Some(k) = kasten {
        beleg.insert("kasten".into(), k.clone());
    }
    liste_mut(z, "aufgeloest").push(Value::Object(beleg));
    let Some(n) = nummer(z) else {
        return true;
    };
    let alt = format!("[?{}]", ohne_spitz(i));
    match fassung {
        Fassung::Sammel => ersetzen_in_eintraegen(s, n, &alt, lesung, lesung),
        // Personen ohne ⟨⟩, Felder des Eintrags mit (`pruefen.html:1080-1081`)
        Fassung::Web => ersetzen_in_eintraegen(s, n, &alt, &ohne_spitz(lesung), lesung),
    };
    true
}

/// Die `k`-te unsichere Stelle der Zeile `zi` durch `lesung` ersetzen, wie
/// `stelle_aufloesen` (`sammel.py:117-134`). Nur wenn der `k`-te `[?…]`-Treffer im
/// Text genau `unsicher[k].stelle` ist; sonst `false` und nichts ändert sich.
///
/// * Text: steht in der Stelle schon die Lesung (ohne `⟨⟩`), bleibt ihr Inneres samt
///   `⟨⟩`, sonst die Lesung.
/// * Der Eintrag fällt weg (die Liste, wenn leer); in `aufgeloest` kommt der Beleg
///   `{stelle, lesung, x, zeichen, von}` und `kasten`, wenn vorhanden.
/// * In Personen und Eintragsfeldern der Zeile wird `[?inneres ohne ⟨⟩]` zur Lesung.
///
/// Ist `aufgeloest` vorhanden, aber keine Liste, bleibt alles unverändert (`false`).
pub fn stelle_aufloesen(s: &mut Seite, zi: usize, k: usize, lesung: &str, von: &str) -> bool {
    aufloesen_mit(s, zi, k, lesung, von, Fassung::Sammel)
}

/// Wie [`stelle_aufloesen`] durch den Prüfer; der Beleg vermerkt, dass die Hausgeschichte beim
/// Lesen half (`namenshilfe: true`).
pub fn stelle_mit_hausgeschichte(s: &mut Seite, zi: usize, k: usize, lesung: &str) -> bool {
    if !stelle_aufloesen(s, zi, k, lesung, "Prüfer") {
        return false;
    }
    let beleg = s
        .zeile_mut(zi)
        .and_then(|z| z.get_mut("aufgeloest"))
        .and_then(Value::as_array_mut)
        .and_then(|l| l.last_mut())
        .and_then(Value::as_object_mut);
    if let Some(b) = beleg {
        b.insert("namenshilfe".into(), Value::Bool(true));
    }
    true
}

/// Eine unsichere Stelle, wie sie war, bevor jemand in der Zeile zu tippen begann.
#[derive(Debug, Clone, PartialEq)]
pub struct Vorher {
    stelle: String,
    vermerk: Vermerk,
}

/// Eine getippte Lesung, die [`getippte_uebernehmen`] eingesetzt hat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Getippt {
    /// Die Stelle, wie sie vor dem Tippen dastand.
    pub stelle: String,
    pub zeichen: Option<String>,
    pub lesung: String,
}

/// Die unsicheren Stellen einer Zeile beim Betreten, je Eintrag in `unsicher`.
pub fn stellen_vorher(text: &str, unsicher: Option<&Value>) -> Vec<Option<Vorher>> {
    let mut z = Map::new();
    z.insert("text".into(), Value::String(text.into()));
    if let Some(u) = unsicher {
        z.insert("unsicher".into(), u.clone());
    }
    if !stimmig(&z) {
        abgleichen(&mut z);
    }
    let vorher = |u: &Value| {
        Some(Vorher {
            stelle: stelle_von(u)?.to_owned(),
            vermerk: vermerk_von(u.as_object()?),
        })
    };
    unsicher_liste(&z).iter().map(vorher).collect()
}

/// Ordnet `alt` nach einer Bearbeitung den Stellen des Modells zu. Kein Vorher haben neu angelegte
/// und nur geteilte (etwa durch ein Kurzschrift-Zeichen darin): Dort hat niemand etwas gelesen.
pub fn stellen_mitnehmen(alt: &[Option<Vorher>], modell: &Zeilenmodell) -> Vec<Option<Vorher>> {
    let text = modell.zu_auszeichnung();
    let texte: Vec<&str> = STELLE.find_iter(&text).map(|m| innen(m.as_str())).collect();
    let stellen = modell.stellen();
    let geteilt = |i: usize, v: &Vorher| {
        let rest = texte.get(i).and_then(|t| innen(&v.stelle).strip_prefix(t));
        let rechts = stellen.get(i + 1).zip(texte.get(i + 1));
        rest.zip(rechts)
            .is_some_and(|(rest, (st, t))| st.herkunft.is_none() && rest.ends_with(t))
    };
    stellen
        .iter()
        .enumerate()
        .map(|(i, st)| {
            let v = alt.get(st.herkunft?)?.clone()?;
            (!geteilt(i, &v)).then_some(v)
        })
        .collect()
}

/// Wer in einer unsicheren Stelle getippt hat, hat sie gelesen: Jede Stelle der Zeile `zi`, die
/// jetzt anders lautet als `vorher`, wird mit dem Getippten aufgelöst wie von
/// [`stelle_aufloesen`]; der Beleg nennt die Stelle von vorher. Unsicher bleiben Kurzschrift und
/// Stellen, deren Vermerke („ich unsicher“, „falsch gelesen“) dabei geändert wurden.
pub fn getippte_uebernehmen(s: &mut Seite, zi: usize, vorher: &[Option<Vorher>]) -> Vec<Getippt> {
    let mut aus = Vec::new();
    // Von hinten: Auflösen verschiebt die Stellen dahinter.
    for (k, v) in vorher.iter().enumerate().rev() {
        let Some(v) = v else { continue };
        let Some(z) = s.zeile(zi).filter(|z| stimmig(z)) else {
            break;
        };
        let liste = unsicher_liste(z);
        if liste.len() != vorher.len() {
            break;
        }
        let Some(u) = liste[k].as_object() else {
            continue;
        };
        let jetzt = stelle_von(&liste[k]).unwrap_or_default().to_owned();
        let lesung = ohne_spitz(innen(&jetzt));
        if jetzt == v.stelle
            || lesung.trim().is_empty()
            || vermerk_von(u) != v.vermerk
            || crate::kurzschrift::ist_kurz_u(u)
            || crate::kurzschrift::ist_kurz_eintrag(z, k)
        {
            continue;
        }
        let zeichen = u.get("zeichen").and_then(Value::as_str).map(str::to_owned);
        // Erst die alte Stelle zurück, damit Beleg und Einträge sie nennen.
        let mut probe = s.clone();
        let Some(z) = probe.zeile_mut(zi) else { break };
        let text = text_der(z).to_owned();
        let Some(m) = STELLE.find_iter(&text).nth(k) else {
            continue;
        };
        let (vor, nach) = (&text[..m.start()], &text[m.end()..]);
        z.insert(
            "text".into(),
            Value::String(format!("{vor}{}{nach}", v.stelle)),
        );
        if let Some(u) = liste_mut(z, "unsicher")[k].as_object_mut() {
            u.insert("stelle".into(), Value::String(v.stelle.clone()));
        }
        if !stelle_aufloesen(&mut probe, zi, k, &lesung, "Prüfer") {
            continue;
        }
        // Auszeichnung in der Stelle bleibt.
        if let Some(z) = probe.zeile_mut(zi) {
            let text = format!("{vor}{}{nach}", innen(&jetzt));
            z.insert("text".into(), Value::String(text));
        }
        *s = probe;
        aus.push(Getippt {
            stelle: v.stelle.clone(),
            zeichen,
            lesung,
        });
    }
    aus.reverse();
    aus
}

// ---------- Prüfer unsicher ----------

/// Die Stelle `stelle` der Zeile `zi` als „Prüfer unsicher“ kennzeichnen, wie
/// `pruefer_unsicher` (`sammel.py:194-213`): Eintrag `k`, wenn sein `stelle` passt,
/// sonst der erste mit diesem Text. Dort `pruefer: true` und, ohne Grund,
/// `grund: "Prüfer: unsicher"`. Gibt es die Stelle nicht und ist `alt` nicht leer,
/// wird das erste Vorkommen von `alt` außerhalb unsicherer Stellen zu `[?alt]` mit
/// neuem Eintrag (`_neu_unsicher`, `sammel.py:177-191`). Gibt die Zahl der
/// Änderungen zurück (0 oder 1).
pub fn pruefer_unsicher(
    s: &mut Seite,
    zi: usize,
    stelle: &str,
    k: Option<usize>,
    alt: Option<&str>,
) -> u32 {
    let Some(z) = s.zeile_mut(zi) else {
        return 0;
    };
    if !liste_oder_leer(z, "unsicher") {
        return 0;
    }
    let uns = unsicher_liste(z);
    let hat = |i: usize| stelle_von(&uns[i]) == Some(stelle);
    let k = k
        .filter(|&k| k < uns.len() && hat(k))
        .or_else(|| (0..uns.len()).find(|&i| hat(i)));
    let Some(k) = k else {
        return match alt {
            Some(a) if !a.is_empty() => neu_unsicher(z, a),
            _ => 0,
        };
    };
    let Some(u) = liste_mut(z, "unsicher")
        .get_mut(k)
        .and_then(Value::as_object_mut)
    else {
        return 0;
    };
    u.insert("pruefer".into(), Value::Bool(true));
    if !u.get("grund").is_some_and(wahr) {
        u.insert("grund".into(), Value::String("Prüfer: unsicher".into()));
    }
    1
}

/// `_neu_unsicher` (`sammel.py:177-191`).
fn neu_unsicher(z: &mut Map<String, Value>, alt: &str) -> u32 {
    let text = text_der(z).to_owned();
    let belegt: Vec<(usize, usize)> = STELLE
        .find_iter(&text)
        .map(|m| (m.start(), m.end()))
        .collect();
    let drin = |p: usize| belegt.iter().any(|&(a, b)| a <= p && p < b);
    let mut pos = text.find(alt);
    while let Some(p) = pos.filter(|&p| drin(p)) {
        // `text.find(alt, pos + 1)`: ab dem nächsten Zeichen
        let weiter = p + text[p..].chars().next().map_or(1, char::len_utf8);
        pos = text
            .get(weiter..)
            .and_then(|t| t.find(alt))
            .map(|q| q + weiter);
    }
    let Some(pos) = pos else {
        return 0;
    };
    let neu_text = format!("{}[?{alt}]{}", &text[..pos], &text[pos + alt.len()..]);
    z.insert("text".into(), Value::String(neu_text));
    let vorher = belegt.iter().filter(|&&(a, _)| a < pos).count();
    // Lage im neuen Text, wie in Python (der Text ist da schon geändert)
    let x = lage_in_zeile(z, pos).map_or(Value::Null, zahl_wert);
    let eintrag = json!({
        "stelle": format!("[?{alt}]"), "x": x, "lesarten": [alt], "zeichen": null,
        "grund": "Prüfer: unsicher", "pruefer": true, "maschine": false
    });
    let uns = liste_mut(z, "unsicher");
    uns.insert(vorher.min(uns.len()), eintrag);
    1
}

// ---------- Knöpfe der Stelle ----------

/// Vermerk des Prüfers aus einem `unsicher`-Eintrag, wie `inPlace` ihn ins Feld
/// überträgt (`pruefen.html:2142-2147`): `pruefer` und `falsch`, wenn wahr,
/// `nur_pruefer` bei `maschine: false` (genau `false`).
pub fn vermerk_von(u: &Map<String, Value>) -> Vermerk {
    Vermerk {
        pruefer: js_wahr(u.get("pruefer")),
        nur_pruefer: u.get("maschine") == Some(&Value::Bool(false)),
        falsch: js_wahr(u.get("falsch")),
    }
}

/// Knopf „ich bin mir auch unsicher“ / „ich bin mir doch sicher“ der Stelle `k`
/// (`pruefen.html:1765-1768`): `pruefer` an oder weg. Regel aus
/// [`Vermerk::umschalten`]. Bei `maschine: false` zeigt die Web-App den Knopf nicht
/// (`pruefen.html:1171`): dann nichts (`false`). Ändert sonst nichts, auch nicht
/// `grund`.
pub fn pruefer_umschalten(s: &mut Seite, zi: usize, k: usize) -> bool {
    let Some(u) = eintrag_mut(s, zi, k) else {
        return false;
    };
    let mut v = vermerk_von(u);
    if v.nur_pruefer {
        return false;
    }
    // ohne `nur_pruefer` fällt die Stelle nach der Regel nie weg
    v.umschalten(FormatArt::IchUnsicher);
    flag_schreiben(u, "pruefer", v.pruefer);
    true
}

/// Knopf „falsch gelesen“ / „nicht falsch“ der Stelle `k` (`pruefen.html:1761-1764`).
/// Regel aus [`Vermerk::umschalten`]; anders als im Feld bleibt die Stelle hier immer
/// stehen (die Web-App nimmt in der Box nur `falsch` weg). An: `falsch: true` und
/// `grund` bekommt vorn „Prüfer: falsch gelesen · “, wenn er nicht schon mit
/// „Prüfer:“ beginnt (leer: „Prüfer: falsch gelesen“). Aus: `falsch` weg. `bisher`
/// setzt die Box nicht (nur das Feld, siehe [`nach_bearbeitung`]).
pub fn falsch_umschalten(s: &mut Seite, zi: usize, k: usize) -> bool {
    let Some(u) = eintrag_mut(s, zi, k) else {
        return false;
    };
    let mut v = vermerk_von(u);
    let _weg = v.umschalten(FormatArt::Falsch); // die Box entfernt die Stelle nie
    flag_schreiben(u, "falsch", v.falsch);
    if v.falsch {
        let grund = match u.get("grund") {
            Some(Value::String(g)) if g.starts_with("Prüfer:") => g.clone(),
            Some(Value::String(g)) if !g.is_empty() => format!("Prüfer: falsch gelesen · {g}"),
            _ => "Prüfer: falsch gelesen".into(),
        };
        u.insert("grund".into(), Value::String(grund));
    }
    true
}

/// Rahmen der Stelle `k` im Foto (⇧+Ziehen, `pruefen.html:901-937`): `kasten`, mit
/// `umriss` auch die freie Form (sonst fällt ein alter `umriss` weg), und
/// `x = kasten[0]` auf 3 Stellen (`toFixed(3)`). Runden und Klemmen der Ecken auf
/// 0–1 (4 Stellen) und die Mindestgröße prüft wie in der Web-App die Oberfläche.
/// `false`, wenn es den Eintrag nicht gibt.
pub fn kasten_setzen(
    s: &mut Seite,
    zi: usize,
    k: usize,
    kasten: [f64; 4],
    umriss: Option<Vec<[f64; 2]>>,
) -> bool {
    let Some(u) = eintrag_mut(s, zi, k) else {
        return false;
    };
    u.insert("kasten".into(), kasten_wert(kasten));
    match umriss {
        Some(p) => {
            u.insert("umriss".into(), umriss_wert(&p));
        }
        None => {
            u.shift_remove("umriss");
        }
    }
    u.insert("x".into(), zahl_wert(js_fest(kasten[0], 3)));
    true
}

/// Knopf „∿ ist Kurzschrift“ der Stelle `k` (`pruefen.html:1753-1760`): die ganze
/// Stelle wird `⟨?⟩`, ihr Eintrag fällt weg. Nur wenn der `k`-te Treffer noch
/// `unsicher[k].stelle` ist, sonst die Meldung der Web-App als `Err`.
///
/// Anders als die Web-App (die danach über den Text abgleicht und bei zwei gleichen
/// Stellen den ersten Eintrag behält) entfernt das genau Eintrag `k`; danach folgt
/// [`abgleichen`] für den Rest wie dort.
pub fn ist_kurzschrift(s: &mut Seite, zi: usize, k: usize) -> Result<(), String> {
    let z = s.zeile_mut(zi).ok_or(GEAENDERT.t())?;
    let text = text_der(z).to_owned();
    let m = STELLE.find_iter(&text).nth(k).ok_or(GEAENDERT.t())?;
    if unsicher_liste(z).get(k).and_then(stelle_von) != Some(m.as_str()) {
        return Err(GEAENDERT.t().into());
    }
    let neu_text = format!("{}⟨?⟩{}", &text[..m.start()], &text[m.end()..]);
    z.insert("text".into(), Value::String(neu_text));
    liste_mut(z, "unsicher").remove(k);
    abgleichen(z);
    Ok(())
}

// ---------- Bearbeiten im Feld (Zeilenmodell, R22) ----------

/// Gehört `unsicher[k]` zur `k`-ten Stelle `[?…]` (gleiche Zahl, gleicher Text)? Ein
/// `unsicher`, das keine Liste ist, lässt sich nicht abgleichen und gilt als stimmig.
pub(crate) fn stimmig(z: &Map<String, Value>) -> bool {
    if !liste_oder_leer(z, "unsicher") {
        return true;
    }
    let uns = unsicher_liste(z);
    let treffer: Vec<&str> = STELLE.find_iter(text_der(z)).map(|m| m.as_str()).collect();
    uns.len() == treffer.len()
        && uns
            .iter()
            .zip(&treffer)
            .all(|(u, t)| stelle_von(u) == Some(*t))
}

/// Zeilenmodell für das Bearbeiten im Feld: Text aus der Zeile, Vermerke aus den
/// `unsicher`-Einträgen ([`vermerk_von`], Eintrag `k` zur `k`-ten Stelle), wie
/// `inPlace` (`pruefen.html:2142-2147`). So zeigt das Feld die Vermerke an; die
/// Vermerke gelten zugleich als Anfangs-Vermerke, gegen die [`nach_bearbeitung`]
/// Änderungen erkennt (R23).
///
/// Passt `unsicher` nicht zum Text (andere Zahl oder anderer `stelle`-Text an Platz
/// `k`, z. B. nach `sammel.ersetzen` oder Handbearbeitung), werden die Vermerke aus
/// einer über [`abgleichen`] reparierten Kopie gelesen; [`nach_bearbeitung`] gleicht
/// die Zeile selbst ebenso ab, bevor es zuordnet (R24, wie `angleichen` beim Laden,
/// `pruefen.html:462-468`).
pub fn zeilenmodell_lesen(z: &Map<String, Value>) -> Result<Zeilenmodell, NichtDarstellbar> {
    let mut m = Zeilenmodell::aus_auszeichnung(text_der(z))?;
    let mut kopie;
    let z = if stimmig(z) {
        z
    } else {
        kopie = z.clone();
        abgleichen(&mut kopie);
        &kopie
    };
    for (k, u) in unsicher_liste(z).iter().enumerate() {
        if let Some(u) = u.as_object() {
            m.vermerk_laden(k, vermerk_von(u));
        }
    }
    Ok(m)
}

/// Vermerke einer Stelle auf ihren Eintrag schreiben, wie `schliesseInPlace`
/// (`pruefen.html:2218-2229`), nur was sich gegenüber `alt` (Vermerk beim Öffnen)
/// geändert hat; „falsch“ an nur, wenn der Eintrag noch nicht `falsch` ist, „ich
/// unsicher“ an nur, wenn er noch nicht `pruefer` ist (R26: kein `grund` nachtragen).
fn vermerk_schreiben(u: &mut Map<String, Value>, stelle: &str, alt: Vermerk, neu: Vermerk) {
    if neu.falsch && !alt.falsch && !js_wahr(u.get("falsch")) {
        u.insert("falsch".into(), Value::Bool(true));
        let bisher = ohne_spitz(innen(stelle));
        let lesarten: Vec<Value> = match u.get("lesarten") {
            Some(Value::Array(l)) => l
                .iter()
                .filter(|l| l.as_str() != Some(bisher.as_str()))
                .cloned()
                .collect(),
            _ => Vec::new(),
        };
        u.insert("bisher".into(), Value::String(bisher));
        u.insert("lesarten".into(), Value::Array(lesarten));
        let grund = match u.get("grund") {
            Some(Value::String(g)) if !g.is_empty() => format!("Prüfer: falsch gelesen · {g}"),
            _ => "Prüfer: falsch gelesen".into(),
        };
        u.insert("grund".into(), Value::String(grund));
    } else if !neu.falsch && alt.falsch {
        u.shift_remove("falsch");
    }
    if neu.nur_pruefer && !alt.nur_pruefer {
        u.insert("maschine".into(), Value::Bool(false));
    }
    if neu.pruefer && !alt.pruefer && !js_wahr(u.get("pruefer")) {
        u.insert("pruefer".into(), Value::Bool(true));
        if !js_wahr(u.get("grund")) {
            u.insert("grund".into(), Value::String("Prüfer: unsicher".into()));
        }
    } else if !neu.pruefer && alt.pruefer {
        u.shift_remove("pruefer");
    }
}

/// Eine im Feld bearbeitete Zeile übernehmen (Teilung über das Zeilenmodell, R22):
/// `text = modell.zu_auszeichnung()`, `unsicher` neu in Textreihenfolge über
/// [`Stelle::herkunft`](crate::zeilenmodell::Stelle::herkunft), **nicht** über den
/// Text:
/// * `herkunft = Some(k)`: der alte Eintrag `k` mit allen Feldern, `stelle` neu;
/// * `None` (neu angelegt, rechter Teil einer Teilung): neuer Eintrag wie in
///   [`abgleichen`];
/// * alte Einträge ohne Stelle fallen weg, eine leere Liste auch.
///
/// Danach die Vermerke des Modells, soweit sie sich gegenüber dem Vermerk beim Öffnen
/// ([`Stelle::vermerk_start`](crate::zeilenmodell::Stelle::vermerk_start)) geändert
/// haben (R23: was das Feld nicht geändert hat, bleibt am Eintrag, auch wenn das
/// Modell ohne Vermerke gelesen wurde), wie `schliesseInPlace`
/// (`pruefen.html:2218-2229`):
/// * „falsch“ an → `falsch: true`, `bisher` = Inneres ohne `⟨⟩`, diese Lesart fällt
///   aus `lesarten`, `grund` = „Prüfer: falsch gelesen“ (+ „ · alter Grund“); nur
///   wenn der Eintrag noch nicht `falsch` ist;
/// * „falsch“ aus → `falsch` weg (`bisher` bleibt);
/// * nur vom Prüfer angelegt → `maschine: false`;
/// * „ich unsicher“ an → `pruefer: true`, ohne Grund „Prüfer: unsicher“; nur wenn der
///   Eintrag noch nicht `pruefer` ist (R26);
/// * „ich unsicher“ aus → `pruefer` weg.
///
/// Das Modell kommt aus [`zeilenmodell_lesen`] (oder
/// [`Zeilenmodell::aus_auszeichnung`]) des aktuellen Texts der Zeile. Passt die alte
/// Liste nicht zum alten Text, wird sie zuerst abgeglichen (R24). Passt die Zahl der
/// Stellen im neuen Text nicht zum Modell (sollte nie vorkommen, das Modell schreibt
/// nur verlustfrei Lesbares), wird über den Text abgeglichen ([`abgleichen`]).
pub fn nach_bearbeitung(z: &mut Map<String, Value>, modell: &Zeilenmodell) {
    let text = modell.zu_auszeichnung();
    let stellen = modell.stellen();
    let treffer: Vec<regex::Match> = STELLE.find_iter(&text).collect();
    // R24: die alte Liste erst zum alten Text passend machen (wie `zeilenmodell_lesen`)
    if !stimmig(z) {
        abgleichen(z);
    }
    z.insert("text".into(), Value::String(text.clone()));
    if treffer.len() != stellen.len() || !liste_oder_leer(z, "unsicher") {
        abgleichen(z);
        return;
    }
    let mut alte: Vec<Option<Value>> = match z.get_mut("unsicher") {
        Some(Value::Array(l)) => std::mem::take(l).into_iter().map(Some).collect(),
        _ => Vec::new(),
    };
    let mut neu = Vec::with_capacity(stellen.len());
    for (m, st) in treffer.iter().zip(&stellen) {
        let alt = st
            .herkunft
            .and_then(|h| alte.get_mut(h))
            .and_then(Option::take)
            .and_then(|v| match v {
                Value::Object(u) => Some(u),
                _ => None,
            });
        let (mut u, vorher) = match alt {
            Some(mut u) => {
                u.insert("stelle".into(), Value::String(m.as_str().into()));
                // R23: nur gegenüber dem Vermerk beim Öffnen geänderte Flags schreiben
                (u, st.vermerk_start)
            }
            None => (
                neuer_eintrag(&text, m.start(), m.as_str()),
                Vermerk::default(),
            ),
        };
        vermerk_schreiben(&mut u, m.as_str(), vorher, st.vermerk);
        neu.push(Value::Object(u));
    }
    if neu.is_empty() {
        z.shift_remove("unsicher");
    } else {
        z.insert("unsicher".into(), Value::Array(neu));
    }
}

/// Hat das Feld Vermerke geändert oder Stellen des Prüfers angelegt (in der Web-App
/// `markiert`, `pruefen.html:2207-2208`)? Solche Markierungen kennt nur das Modell; der
/// Quelltext verlöre sie (die App lässt dann nicht in den Quelltext wechseln).
pub fn markiert(modell: &Zeilenmodell) -> bool {
    modell.stellen().iter().any(|st| match st.herkunft {
        None => st.vermerk.nur_pruefer,
        Some(_) => {
            st.vermerk_start.pruefer != st.vermerk.pruefer
                || st.vermerk_start.falsch != st.vermerk.falsch
        }
    })
}

/// Ergebnis von [`feld_uebernehmen`] und [`quelltext_uebernehmen`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Uebernahme {
    /// Hat sich an der Seite etwas geändert?
    pub geaendert: bool,
    /// Das geänderte Wortpaar (alt, neu) nach [`crate::zeilenmodell::geaenderte_woerter`], wenn danach
    /// Personen nachzuziehen sind (nicht, wenn das Feld Vermerke geändert hat).
    pub woerter: Option<(String, String)>,
}

/// Meldung der Web-App, wenn die Zeile inzwischen anders geändert wurde.
fn anders_geaendert(z: Option<&Map<String, Value>>) -> String {
    match z.and_then(|z| z.get("n")) {
        Some(n) => trf!(
            "Zeile {n} wurde inzwischen anders geändert – Bearbeitung im Feld nicht übernommen",
            "Line {n} has been changed differently in the meantime – edit in the field not applied"
        ),
        None => tr!(
            "Zeile wurde inzwischen anders geändert – Bearbeitung im Feld nicht übernommen",
            "Line has been changed differently in the meantime – edit in the field not applied"
        )
        .into(),
    }
}

/// Eine im Feld bearbeitete Zeile übernehmen, wie `schliesseInPlace` mit „übernehmen“
/// (`pruefen.html:2204-2235`, ohne Oberfläche), aber **ohne** die Personen nachzuziehen:
/// das geänderte Wortpaar steht in [`Uebernahme::woerter`], der Aufrufer reicht es an
/// die Zusätze weiter (Task 25: Einträge zieht die Personen nach). `vorher` ist der
/// Text beim Öffnen des Felds.
/// * Nichts geändert (gleicher Text, keine Vermerke) → `geaendert: false`, die Seite
///   bleibt.
/// * Die Zeile wurde inzwischen anders geändert → `Err` mit der Meldung der Web-App,
///   nichts wird übernommen.
/// * Sonst [`nach_bearbeitung`]; das Wortpaar nur, wenn keine Vermerke geändert wurden.
pub fn feld_uebernehmen(
    s: &mut Seite,
    zi: usize,
    vorher: &str,
    modell: &Zeilenmodell,
) -> Result<Uebernahme, String> {
    let neu = modell.zu_auszeichnung();
    let z = s.zeile(zi).ok_or_else(|| anders_geaendert(None))?;
    let markiert = markiert(modell);
    if neu == vorher && !markiert {
        return Ok(Uebernahme {
            geaendert: false,
            woerter: None,
        });
    }
    if text_der(z) != vorher {
        return Err(anders_geaendert(Some(z)));
    }
    let z_alt = z.clone();
    let alt = serde_json::to_string(z).unwrap_or_default();
    let mut geaendert = false;
    if let Some(z) = s.zeile_mut(zi) {
        nach_bearbeitung(z, modell);
        geaendert = serde_json::to_string(z).unwrap_or_default() != alt;
    }
    let woerter = if markiert {
        None
    } else {
        crate::kurzschrift::woerter_ohne_kurzschrift(&z_alt, &neu)
    };
    Ok(Uebernahme { geaendert, woerter })
}

/// Ein Stück Auszeichnung, das in `neu` lose steht (von `zerlegen` nicht als
/// Auszeichnung gelesen, also Text geblieben) und in `vorher` nicht so oft: halb
/// Getipptes wie `[?` ohne Schluss, ein loses `⟨` oder eine Klammer.
pub fn neue_lose_auszeichnung(vorher: &str, neu: &str) -> Option<String> {
    let alt = lose_auszeichnung(vorher);
    let mut neu = lose_auszeichnung(neu);
    for a in alt {
        if let Some(i) = neu.iter().position(|x| *x == a) {
            neu.remove(i);
        }
    }
    neu.into_iter().next()
}

/// Lose Stücke Auszeichnung im Text der Teile (siehe [`neue_lose_auszeichnung`]).
fn lose_auszeichnung(text: &str) -> Vec<String> {
    const STUECKE: [&str; 12] = [
        "{rot:", "{blei:", "[?", "[-", "-]", "[^", "^]", "[v", "[□", "(○", "[", "]",
    ];
    const ZEICHEN: [char; 6] = ['{', '}', '⟨', '⟩', '○', '□'];
    use crate::auszeichnung::Teil;
    let mut aus = Vec::new();
    let teile = crate::auszeichnung::zerlegen(text);
    let tab = |t: Option<&Teil>| t.is_none_or(|t| matches!(t, Teil::Tab));
    for (i, t) in teile.iter().enumerate() {
        let Teil::Text { text: t, .. } = t else {
            continue;
        };
        // Eine `}` allein in ihrer Spalte ist die gezeichnete Sammelklammer.
        let allein = tab(i.checked_sub(1).and_then(|i| teile.get(i))) && tab(teile.get(i + 1));
        if allein && t.trim() == "}" {
            continue;
        }
        let mut rest = t.as_str();
        while let Some(c) = rest.chars().next() {
            if let Some(s) = STUECKE.iter().find(|s| rest.starts_with(**s)) {
                aus.push((*s).to_string());
                rest = &rest[s.len()..];
            } else {
                if ZEICHEN.contains(&c) {
                    aus.push(c.to_string());
                }
                rest = &rest[c.len_utf8()..];
            }
        }
    }
    aus
}

/// Den Quelltext einer Zeile übernehmen (Zeilen, die das Feld nicht ohne Klammern zeigen
/// kann, Task 25): `text = neu`, `unsicher` über den Text ([`abgleichen`], die einzige
/// Spur bei roher Änderung), Wortpaar wie [`feld_uebernehmen`]. Gleicher Text ändert
/// nichts; ist die Zeile inzwischen anders geändert, kommt `Err`. Neue lose
/// Auszeichnung (halb getippt, `zerlegen` liest sie nicht sauber) übernimmt es nicht:
/// `Err` mit Meldung, der Aufrufer behält den Text.
pub fn quelltext_uebernehmen(
    s: &mut Seite,
    zi: usize,
    vorher: &str,
    neu: &str,
) -> Result<Uebernahme, String> {
    let z = s.zeile(zi).ok_or_else(|| anders_geaendert(None))?;
    if neu == vorher {
        return Ok(Uebernahme {
            geaendert: false,
            woerter: None,
        });
    }
    if text_der(z) != vorher {
        return Err(anders_geaendert(Some(z)));
    }
    if let Some(los) = neue_lose_auszeichnung(vorher, neu) {
        if los == "□" && neu.contains("□]") {
            return Err(tr!(
                "Umrahmtes steht als [□…], ohne □ vor der schließenden Klammer.",
                "Framed text is written as [□…], without □ before the closing bracket."
            )
            .into());
        }
        return Err(trf!(
            "Die Auszeichnung ist unvollständig („{los}“ ohne Gegenstück) – nicht übernommen, der Text bleibt im Feld.",
            "The markup is incomplete (“{los}” without its counterpart) – not applied, the text stays in the field."
        ));
    }
    let z_alt = z.clone();
    let alt = serde_json::to_string(z).unwrap_or_default();
    let mut geaendert = false;
    if let Some(z) = s.zeile_mut(zi) {
        z.insert("text".into(), Value::String(neu.to_owned()));
        abgleichen(z);
        geaendert = serde_json::to_string(z).unwrap_or_default() != alt;
    }
    Ok(Uebernahme {
        geaendert,
        woerter: crate::kurzschrift::woerter_ohne_kurzschrift(&z_alt, neu),
    })
}

/// Speichern einer im Feld bearbeiteten Zeile samt Personen, wie `schliesseInPlace` mit
/// „übernehmen“ (`pruefen.html:2204-2235`, ohne Oberfläche): [`feld_uebernehmen`] und
/// danach die Personen nach dem geänderten Wort ([`personen_nachziehen`]). `Ok(true)`,
/// wenn sich dabei an der Seite etwas geändert hat (sonst `Ok(false)`, z. B. „ich
/// unsicher“ an einer Stelle, die schon `pruefer` hat); `Err` wie dort.
pub fn bearbeitung_uebernehmen(
    s: &mut Seite,
    zi: usize,
    vorher: &str,
    modell: &Zeilenmodell,
) -> Result<bool, String> {
    let n = s.zeile(zi).and_then(nummer);
    let Uebernahme {
        mut geaendert,
        woerter,
    } = feld_uebernehmen(s, zi, vorher, modell)?;
    if let (Some(n), Some((a, b))) = (n, woerter) {
        geaendert |= nachziehen_bei(s, n, &a, &b) > 0;
    }
    Ok(geaendert)
}

// ---------- Kurzschrift-Wortbilder ----------

fn rahmen_nr(r: &Value) -> Option<f64> {
    r.get("nr").and_then(Value::as_f64)
}

/// Index des Rahmens einer Kurzschrift-Stelle, wie `wbRahmen` (`pruefen.html:1189-1192`):
/// gleiche Nummer und gleicher Text, sonst ein Rahmen mit gleichem Text, der zu keiner
/// Stelle der Zeile passt.
pub(crate) fn rahmen_index(
    z: &Map<String, Value>,
    st: &KurzStelle,
    alle: &[KurzStelle],
) -> Option<usize> {
    let liste = z.get("kurzschrift_rahmen")?.as_array()?;
    let passt = |r: &Value, t: &KurzStelle| {
        rahmen_nr(r) == Some(t.nr as f64) && stelle_von(r) == Some(t.stelle.as_str())
    };
    liste.iter().position(|r| passt(r, st)).or_else(|| {
        liste.iter().position(|r| {
            stelle_von(r) == Some(st.stelle.as_str()) && !alle.iter().any(|t| passt(r, t))
        })
    })
}

/// Bester Rahmen, wie `wbKasten` (`pruefen.html:1194-1198`): `kasten` der unsicheren
/// Stelle (gilt als geprüft), sonst der Rahmen aus `kurzschrift_rahmen`.
fn wb_kasten(z: &Map<String, Value>, st: &KurzStelle, alle: &[KurzStelle]) -> Option<Value> {
    if let Some(k) = st.k {
        let kasten = unsicher_liste(z).get(k).and_then(|u| u.get("kasten"));
        if js_wahr(kasten) {
            return kasten.cloned();
        }
    }
    let i = rahmen_index(z, st, alle)?;
    let kasten = z["kurzschrift_rahmen"][i].get("kasten");
    js_wahr(kasten).then(|| kasten.cloned()).flatten()
}

fn stelle_nr(s: &Seite, zi: usize, nr: usize) -> Option<(KurzStelle, Vec<KurzStelle>)> {
    let alle = kurz_stellen(s.zeile(zi)?);
    Some((alle.get(nr)?.clone(), alle))
}

/// Lesung eines Kurzschrift-Wortbilds eintragen, wie `wbLesen` mit dem Eingabefeld
/// (`pruefen.html:1258-1272`, `1302-1306`). `lesung` ist, was der **Mensch** getippt
/// hat (getrimmt, `⟨⟩` fallen weg); leer → `Err`, nichts ändert sich.
///
/// * Unsichere Kurzschriftstelle `[?…]`: Auflösen mit `⟨lesung⟩` (wie
///   [`stelle_aufloesen`], aber wie die Web-App: Personen ohne `⟨⟩`, `zeichen` „leer“
///   → `null`); im Beleg steht die Lesung ohne `⟨⟩`.
/// * Sonst wird `⟨?⟩` (oder ein gelesenes `⟨…⟩`) zu `⟨lesung⟩`; ein Rahmen der Stelle
///   bekommt den neuen Text und, wenn geschätzt (`quelle: "auto"`) und mit Kasten,
///   `quelle: "pruefer"`; Beleg `{stelle, lesung, x: kasten[0] | null, zeichen: null,
///   von: "Prüfer", kasten?}` in `aufgeloest`.
///
/// `nr` zählt wie [`kurz_stellen`]; ob der Zusatz Kurzschrift an ist, prüft der
/// Aufrufer. Gibt es die Stelle nicht (mehr) → `Err` mit der Meldung der Web-App.
pub fn wortbild_lesen(s: &mut Seite, zi: usize, nr: usize, lesung: &str) -> Result<(), String> {
    let lesung = ohne_spitz(lesung.trim_matches(js_leerraum));
    if lesung.is_empty() {
        return Err(tr!("Erst Lesung eintippen", "Type a reading first").into());
    }
    let (st, alle) = stelle_nr(s, zi, nr).ok_or(GEAENDERT.t())?;
    if let Some(k) = st.k {
        if !aufloesen_mit(s, zi, k, &format!("⟨{lesung}⟩"), "Prüfer", Fassung::Web) {
            return Err(GEAENDERT.t().into());
        }
        let z = s.zeile_mut(zi).ok_or(GEAENDERT.t())?;
        if let Some(Value::Object(b)) = liste_mut(z, "aufgeloest").last_mut() {
            b.insert("lesung".into(), Value::String(lesung));
        }
        return Ok(());
    }
    let z = s.zeile_mut(zi).ok_or(GEAENDERT.t())?;
    let text = text_der(z).to_owned();
    if text.get(st.start..st.ende) != Some(st.stelle.as_str()) || !liste_oder_leer(z, "aufgeloest")
    {
        return Err(GEAENDERT.t().into());
    }
    let neu = format!("⟨{lesung}⟩");
    let ri = rahmen_index(z, &st, &alle);
    let kasten = wb_kasten(z, &st, &alle);
    let neu_text = format!("{}{}{}", &text[..st.start], neu, &text[st.ende..]);
    z.insert("text".into(), Value::String(neu_text));
    if let Some(r) = ri.and_then(|i| {
        z.get_mut("kurzschrift_rahmen")?
            .as_array_mut()?
            .get_mut(i)?
            .as_object_mut()
    }) {
        r.insert("stelle".into(), Value::String(neu.clone()));
        // wer liest, hat den Rahmen gesehen
        if r.get("quelle").and_then(Value::as_str) == Some("auto") && kasten.is_some() {
            r.insert("quelle".into(), Value::String("pruefer".into()));
        }
    }
    let mut beleg = Map::new();
    beleg.insert("stelle".into(), Value::String(st.stelle.clone()));
    beleg.insert("lesung".into(), Value::String(lesung));
    let x = kasten
        .as_ref()
        .map_or(Value::Null, |k| k.get(0).cloned().unwrap_or(Value::Null));
    beleg.insert("x".into(), x);
    beleg.insert("zeichen".into(), Value::Null);
    beleg.insert("von".into(), Value::String("Prüfer".into()));
    if let Some(k) = kasten {
        beleg.insert("kasten".into(), k);
    }
    liste_mut(z, "aufgeloest").push(Value::Object(beleg));
    Ok(())
}

/// Rahmen um Kurzschrift-Wortbild `nr` setzen (⇧+Ziehen oder Umriss,
/// `pruefen.html:901-937`). Ist es eine unsichere Stelle, kommt der Rahmen an ihren
/// Eintrag ([`kasten_setzen`], `quelle` zählt dort nicht). Sonst wie `wbSetzen`
/// (`pruefen.html:1240-1247`): den Rahmen der Stelle überschreiben (`nr`, `stelle`,
/// `kasten`, `quelle`) oder anhängen, `umriss` setzen oder entfernen, die Liste stabil
/// nach `nr` sortieren (ohne Nummer ans Ende). `false`, wenn es die Stelle nicht gibt
/// oder `kurzschrift_rahmen` keine Liste ist.
pub fn rahmen_setzen(
    s: &mut Seite,
    zi: usize,
    nr: usize,
    kasten: [f64; 4],
    umriss: Option<Vec<[f64; 2]>>,
    quelle: &str,
) -> bool {
    let Some((st, alle)) = stelle_nr(s, zi, nr) else {
        return false;
    };
    if let Some(k) = st.k {
        return kasten_setzen(s, zi, k, kasten, umriss);
    }
    let Some(z) = s.zeile_mut(zi) else {
        return false;
    };
    if !liste_oder_leer(z, "kurzschrift_rahmen") {
        return false;
    }
    let ri = rahmen_index(z, &st, &alle);
    let liste = liste_mut(z, "kurzschrift_rahmen");
    let i = ri.unwrap_or_else(|| {
        liste.push(Value::Object(Map::new()));
        liste.len() - 1
    });
    let Some(r) = liste[i].as_object_mut() else {
        return false;
    };
    r.insert("nr".into(), Value::from(st.nr));
    r.insert("stelle".into(), Value::String(st.stelle.clone()));
    r.insert("kasten".into(), kasten_wert(kasten));
    r.insert("quelle".into(), Value::String(quelle.into()));
    match umriss {
        Some(p) => {
            r.insert("umriss".into(), umriss_wert(&p));
        }
        None => {
            r.shift_remove("umriss");
        }
    }
    let schluessel = |r: &Value| rahmen_nr(r).unwrap_or(f64::INFINITY);
    liste.sort_by(|a, b| schluessel(a).total_cmp(&schluessel(b)));
    true
}

/// Hat die unsichere Kurzschriftstelle einen eigenen `kasten`? Dann zeigt die Web-App
/// „passt“ und „×“ nicht (`pruefen.html:1211`, `1214`).
fn eigener_kasten(s: &Seite, zi: usize, st: &KurzStelle) -> bool {
    st.k.is_some_and(|k| {
        js_wahr(
            s.zeile(zi)
                .and_then(|z| unsicher_liste(z).get(k))
                .and_then(|u| u.get("kasten")),
        )
    })
}

/// Knopf „passt“ (`pruefen.html:1276-1279`): der Rahmen des Wortbilds `nr` gilt als
/// geprüft (`quelle: "pruefer"`). `false`, wenn es keinen gibt oder die unsichere
/// Stelle einen eigenen `kasten` hat (dann gibt es den Knopf nicht).
pub fn rahmen_bestaetigen(s: &mut Seite, zi: usize, nr: usize) -> bool {
    let Some((st, alle)) = stelle_nr(s, zi, nr) else {
        return false;
    };
    if eigener_kasten(s, zi, &st) {
        return false;
    }
    let Some(z) = s.zeile_mut(zi) else {
        return false;
    };
    let Some(i) = rahmen_index(z, &st, &alle) else {
        return false;
    };
    match z["kurzschrift_rahmen"][i].as_object_mut() {
        Some(r) => {
            r.insert("quelle".into(), Value::String("pruefer".into()));
            true
        }
        None => false,
    }
}

/// Knopf „×“ (`pruefen.html:1286-1291`): Rahmen des Wortbilds `nr` entfernen, eine leere
/// Liste auch. `false`, wenn es keinen gibt oder die unsichere Stelle einen eigenen
/// `kasten` hat (dann gibt es den Knopf nicht).
pub fn rahmen_entfernen(s: &mut Seite, zi: usize, nr: usize) -> bool {
    let Some((st, alle)) = stelle_nr(s, zi, nr) else {
        return false;
    };
    if eigener_kasten(s, zi, &st) {
        return false;
    }
    let Some(z) = s.zeile_mut(zi) else {
        return false;
    };
    let Some(i) = rahmen_index(z, &st, &alle) else {
        return false;
    };
    let liste = liste_mut(z, "kurzschrift_rahmen");
    liste.remove(i);
    if liste.is_empty() {
        z.shift_remove("kurzschrift_rahmen");
    }
    true
}

/// Der beste Rahmen eines Kurzschrift-Wortbilds, wie `kasten_fuer` (`kurzschrift.py:328-338`)
/// samt Form: `kasten` der unsicheren Stelle (gilt als geprüft, `eigen`), sonst der
/// Rahmen aus `kurzschrift_rahmen` (`quelle` fehlt → „auto“). Hat der Rahmen keinen
/// `kasten` (Form verworfen, „Neu zeichnen“), ist `kasten` `None`.
#[derive(Debug, Clone, PartialEq)]
pub struct WortbildRahmen {
    pub kasten: Option<[f64; 4]>,
    pub umriss: Option<Vec<[f64; 2]>>,
    /// „auto“ (geschätzt) oder „pruefer“ (geprüft).
    pub quelle: String,
    /// Der Rahmen ist der `kasten` der unsicheren Stelle selbst.
    pub eigen: bool,
}

fn kasten_aus(v: Option<&Value>) -> Option<[f64; 4]> {
    let w: Vec<f64> = v?.as_array()?.iter().filter_map(Value::as_f64).collect();
    (w.len() == 4).then(|| [w[0], w[1], w[2], w[3]])
}

fn umriss_aus(v: Option<&Value>) -> Option<Vec<[f64; 2]>> {
    let l = v?.as_array()?;
    let p: Vec<[f64; 2]> = l
        .iter()
        .filter_map(|q| {
            let q = q.as_array()?;
            Some([q.first()?.as_f64()?, q.get(1)?.as_f64()?])
        })
        .collect();
    (!p.is_empty()).then_some(p)
}

/// Rahmen des Wortbilds `nr` der Zeile `z` ([`WortbildRahmen`]); `None`, wenn es keinen
/// gibt (auch keinen Eintrag in `kurzschrift_rahmen`).
pub fn wortbild_rahmen(z: &Map<String, Value>, nr: usize) -> Option<WortbildRahmen> {
    let alle = kurz_stellen(z);
    let st = alle.get(nr)?;
    if let Some(k) = st.k
        && let Some(u) = unsicher_liste(z).get(k)
        && js_wahr(u.get("kasten"))
        && let Some(kasten) = kasten_aus(u.get("kasten"))
    {
        return Some(WortbildRahmen {
            kasten: Some(kasten),
            umriss: umriss_aus(u.get("umriss")),
            quelle: "pruefer".into(),
            eigen: true,
        });
    }
    let i = rahmen_index(z, st, &alle)?;
    let r = &z["kurzschrift_rahmen"][i];
    Some(WortbildRahmen {
        kasten: kasten_aus(r.get("kasten")),
        umriss: umriss_aus(r.get("umriss")),
        quelle: r
            .get("quelle")
            .and_then(Value::as_str)
            .filter(|q| !q.is_empty())
            .unwrap_or("auto")
            .into(),
        eigen: false,
    })
}

/// Form (`kasten`, `umriss`) vom `kasten` der unsicheren Stelle und vom Eintrag in
/// `kurzschrift_rahmen` entfernen (mit `shift_remove`); mit `ganz` fällt der Eintrag in
/// `kurzschrift_rahmen` ganz weg (eine leere Liste auch). Gibt zurück, ob sich etwas
/// geändert hat.
fn wortbild_form_weg(s: &mut Seite, zi: usize, nr: usize, ganz: bool) -> bool {
    let Some((st, alle)) = stelle_nr(s, zi, nr) else {
        return false;
    };
    let mut geaendert = false;
    if let Some(k) = st.k
        && let Some(u) = eintrag_mut(s, zi, k)
    {
        geaendert |= u.shift_remove("kasten").is_some();
        geaendert |= u.shift_remove("umriss").is_some();
    }
    let Some(z) = s.zeile_mut(zi) else {
        return geaendert;
    };
    let Some(i) = rahmen_index(z, &st, &alle) else {
        return geaendert;
    };
    let liste = liste_mut(z, "kurzschrift_rahmen");
    if ganz {
        liste.remove(i);
        if liste.is_empty() {
            z.shift_remove("kurzschrift_rahmen");
        }
        return true;
    }
    if let Some(r) = liste[i].as_object_mut() {
        geaendert |= r.shift_remove("kasten").is_some();
        geaendert |= r.shift_remove("umriss").is_some();
    }
    geaendert
}

/// „Neu zeichnen“ (Spec „Rahmen bearbeiten“): verwirft nur die Form des Wortbilds `nr`
/// (`kasten` und `umriss` der unsicheren Stelle und des Rahmens); `nr`, `stelle`, `quelle`
/// des Rahmens, Text und Belege bleiben. `false`, wenn es nichts zu verwerfen gab.
pub fn wortbild_form_verwerfen(s: &mut Seite, zi: usize, nr: usize) -> bool {
    wortbild_form_weg(s, zi, nr, false)
}

/// „Entfernen“: der ganze Ausschnitt des Wortbilds `nr` fällt weg (der Eintrag in
/// `kurzschrift_rahmen` und `kasten`/`umriss` der unsicheren Stelle; der Text und die
/// Stelle selbst bleiben). `false`, wenn es keinen gab.
pub fn wortbild_entfernen(s: &mut Seite, zi: usize, nr: usize) -> bool {
    wortbild_form_weg(s, zi, nr, true)
}

// ---------- Nächste Stelle ----------

/// Nächste (oder vorige) unsichere Stelle ohne Kurzschrift, wie `naechsteUnsichere`
/// (`pruefen.html:1918-1928`). `jetzt` = (gewählte Zeile, gewählte Stelle). Ist die
/// gewählte Stelle selbst ein Ziel, geht es rundum weiter; sonst zur ersten Stelle
/// nach (letzten vor) der gewählten Zeile, rundum. Gezählt wird jeder
/// `unsicher`-Eintrag, der keine Kurzschrift ist ([`ist_kurz_u`]). `None` ohne Stellen.
pub fn naechste_stelle(
    s: &Seite,
    jetzt: Option<(usize, Option<usize>)>,
    vorwaerts: bool,
) -> Option<(usize, usize)> {
    let mut orte = Vec::new();
    for i in 0..s.zeilen_anzahl() {
        let Some(z) = s.zeile(i) else { continue };
        // R94: Einträge, die (im Zweifel) zu Kurzschrift gehören, sind kein Ziel.
        let kurz = crate::kurzschrift::kurz_eintraege(z);
        for (k, u) in unsicher_liste(z).iter().enumerate() {
            if !u.as_object().is_some_and(ist_kurz_u) && !kurz[k] {
                orte.push((i, k));
            }
        }
    }
    let anzahl = orte.len();
    if anzahl == 0 {
        return None;
    }
    let genau = jetzt
        .and_then(|(i, k)| k.map(|k| (i, k)))
        .and_then(|o| orte.iter().position(|&x| x == o));
    let j = match (genau, jetzt.map(|(i, _)| i)) {
        (Some(p), _) if vorwaerts => (p + 1) % anzahl,
        (Some(p), _) => (p + anzahl - 1) % anzahl,
        (None, None) if vorwaerts => 0,
        (None, None) => anzahl - 1,
        (None, Some(z)) if vorwaerts => orte.iter().position(|&(i, _)| i > z).unwrap_or(0),
        (None, Some(z)) => orte.iter().rposition(|&(i, _)| i < z).unwrap_or(anzahl - 1),
    };
    Some(orte[j])
}

#[cfg(test)]
mod tests {
    use super::js_fest;

    #[test]
    fn to_fixed_wie_javascript() {
        // Sollwerte mit `node -e 'x.toFixed(n)'` ermittelt
        assert_eq!(js_fest(0.125, 2), 0.13);
        assert_eq!(js_fest(0.625, 2), 0.63);
        assert_eq!(js_fest(0.0625, 3), 0.063);
        assert_eq!(js_fest(1.005, 2), 1.0); // in Wahrheit 1.00499999…
        assert_eq!(js_fest(0.16625, 2), 0.17);
        assert_eq!(js_fest(0.3575, 2), 0.36);
        assert_eq!(js_fest(0.4, 3), 0.4);
        assert_eq!(js_fest(-0.125, 2), -0.13);
        assert_eq!(js_fest(2.5, 0), 3.0);
    }
}
