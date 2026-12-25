//! Kurzschrift-Stellen einer Zeile (nur Fundorte, nie Lesungen).
//!
//! Gespiegelt aus `werkzeuge/kurzschrift.py`. Die Software findet die
//! `⟨…⟩`-Marken und `[?…]`-Stellen und zählt sie; was in der Kurzschrift steht,
//! liest nur ein Mensch. Positionen sind **Byte**-Stellen im UTF-8-Text (Python
//! zählt Zeichen).

use regex::Regex;
use serde_json::{Map, Value};
use std::sync::LazyLock;

/// `TEIL` (`kurzschrift.py:32`): unsichere Stelle `[?…]` oder Kurzschrift `⟨…⟩`.
static TEIL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[\?[^\]]*\]|⟨[^⟩]*⟩").expect("gültiger Ausdruck"));

/// Kurzschrift-Hinweis im Grund (`kurzschrift.py:37`, `re.search`, Groß-/Kleinschreibung zählt).
static KURZ_GRUND: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"Kurzschrift|Gabelsberger").expect("gültiger Ausdruck"));

/// Python-Wahrheitswert eines JSON-Werts (`if x`): `null`, `false`, `0`, `""`, `[]`
/// und `{}` sind falsch.
pub(crate) fn wahr(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(z) => z.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(l) => !l.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

/// Ist die unsichere Stelle Kurzschrift? Wie `ist_kurz_u` (`kurzschrift.py:35-37`):
/// `kurzschrift` ist gesetzt (Python-wahr), oder `stelle` enthält `⟨`, oder `grund`
/// enthält „Kurzschrift“ oder „Gabelsberger“.
pub fn ist_kurz_u(u: &Map<String, Value>) -> bool {
    if u.is_empty() {
        return false; // Python: `u and …`, leeres Objekt ist falsch
    }
    u.get("kurzschrift").is_some_and(wahr)
        || u.get("stelle")
            .and_then(Value::as_str)
            .is_some_and(|s| s.contains('⟨'))
        || u.get("grund")
            .and_then(Value::as_str)
            .is_some_and(|g| KURZ_GRUND.is_match(g))
}

/// Wie [`ist_kurz_u`] für ein Listenelement, das auch `null`/fehlend sein kann
/// (Python: `None` ist falsch).
pub(crate) fn ist_kurz_wert(u: Option<&Value>) -> bool {
    u.and_then(Value::as_object).is_some_and(ist_kurz_u)
}

/// `[?…]` genau wie `auszeichnung::zerlegen` (`UNSICHER`) und `unsicher::abgleichen`
/// (`STELLE`) sie zählen: jeder Treffer für sich, auch innerhalb von `⟨…⟩`.
static KLAMMER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[\?[^\]]*\]").expect("gültiger Ausdruck"));

/// Eine unsichere Stelle `[?…]` der Zeile mit ihrem Eintrag und ihrem
/// Kurzschrift-Stand (Ruling R94, [`klammern`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Klammer {
    /// Nummer der Stelle in Textreihenfolge, wie `Format::Unsicher { k }` in
    /// `auszeichnung::zerlegen`.
    pub k: usize,
    /// Wortlaut samt Klammern.
    pub stelle: String,
    /// Byte-Anfang im Text.
    pub start: usize,
    /// Byte-Ende (ausschließlich) im Text.
    pub ende: usize,
    /// Index des zugehörigen Eintrags in der **rohen** `unsicher`-Liste, zugeordnet wie
    /// `abgleichen` (`pruefen.html:471-481`: je Stelle der erste noch freie Eintrag mit
    /// genau diesem `stelle`-Text). Bei einer stimmigen Liste ist das `k` selbst.
    pub eintrag: Option<usize>,
    /// Kurzschrift: die Software zeigt, sucht, exportiert und kopiert nie, was darin
    /// steht.
    pub kurz: bool,
}

/// Alle Stellen `[?…]` der Zeile mit Eintrag und Kurzschrift-Stand. **Der eine Ort**, an
/// dem entschieden wird, ob eine Stelle Kurzschrift ist (Ruling R94); jede Anzeige, jede
/// Kopie, jede Meldung, der Export, die Suche und das Nachschlagen fragen hier.
///
/// Gezählt wird wie in `auszeichnung::zerlegen` (nicht wie `TEIL`, das `[?…]` in `⟨…⟩`
/// verschluckt). Die Zuordnung zu den Einträgen geschieht wie `abgleichen` auf einer
/// Kopie (die Zeile bleibt unverändert). Im Zweifel gilt eine Stelle als Kurzschrift
/// (fail closed): sie ist es, wenn
/// * ihr Text `⟨` enthält,
/// * der Eintrag an ihrer Stelle in der rohen Liste Kurzschrift ist (Python:
///   „die k-te Klammer gehört zum k-ten Eintrag“, auch bei `null`),
/// * ihr über den Text zugeordneter Eintrag Kurzschrift ist,
/// * irgendein Kurzschrift-Eintrag denselben `stelle`-Text hat, oder
/// * sie keinen Eintrag bekommt, während ein Kurzschrift-Eintrag weder über den Text
///   noch über seinen Platz eine Stelle hat (die Zuordnung ist unbekannt).
pub fn klammern(z: &Map<String, Value>) -> Vec<Klammer> {
    let text = text_der(z);
    let uns = unsicher_der(z);
    let mut frei: Vec<bool> = vec![true; uns.len()];
    let mut aus: Vec<Klammer> = KLAMMER
        .find_iter(text)
        .enumerate()
        .map(|(k, m)| {
            let eintrag = (0..uns.len()).find(|&i| {
                frei[i] && uns[i].get("stelle").and_then(Value::as_str) == Some(m.as_str())
            });
            if let Some(i) = eintrag {
                frei[i] = false;
            }
            Klammer {
                k,
                stelle: m.as_str().to_owned(),
                start: m.start(),
                ende: m.end(),
                eintrag,
                kurz: false,
            }
        })
        .collect();
    // Ein Kurzschrift-Eintrag, der weder über den Text noch über seinen Platz eine
    // Stelle hat: wohin er gehört, ist unbekannt.
    let waise = uns
        .iter()
        .zip(&frei)
        .enumerate()
        .any(|(i, (u, f))| *f && i >= aus.len() && ist_kurz_wert(Some(u)));
    for kl in &mut aus {
        kl.kurz = kl.stelle.contains('⟨')
            || ist_kurz_wert(uns.get(kl.k))
            || kl.eintrag.is_some_and(|i| ist_kurz_wert(uns.get(i)))
            || uns.iter().any(|u| {
                ist_kurz_wert(Some(u))
                    && u.get("stelle").and_then(Value::as_str) == Some(kl.stelle.as_str())
            })
            || (kl.eintrag.is_none() && waise);
    }
    aus
}

/// Je Eintrag der **rohen** `unsicher`-Liste: gehört er (im Zweifel) zu Kurzschrift? Ja,
/// wenn er selbst Kurzschrift ist ([`ist_kurz_u`]) oder eine Kurzschrift-Stelle nach
/// [`klammern`] auf ihn zeigt (an derselben Stelle, über den Text zugeordnet oder mit
/// gleichem `stelle`-Text). Solche Einträge zeigen nie `stelle`, Lesarten oder Grund und
/// bekommen nie eine Lesart der Maschine (R94). `null` ist nie Kurzschrift.
pub fn kurz_eintraege(z: &Map<String, Value>) -> Vec<bool> {
    let uns = unsicher_der(z);
    let kl = klammern(z);
    uns.iter()
        .enumerate()
        .map(|(i, u)| {
            ist_kurz_wert(Some(u))
                || (u.is_object()
                    && kl.iter().any(|b| {
                        b.kurz
                            && (b.k == i
                                || b.eintrag == Some(i)
                                || u.get("stelle").and_then(Value::as_str)
                                    == Some(b.stelle.as_str()))
                    }))
        })
        .collect()
}

/// Ist Eintrag `i` der rohen `unsicher`-Liste Kurzschrift (im Zweifel)? Siehe
/// [`kurz_eintraege`].
pub fn ist_kurz_eintrag(z: &Map<String, Value>, i: usize) -> bool {
    kurz_eintraege(z).get(i).copied().unwrap_or(false)
}

/// Ist die `k`-te Stelle `[?…]` (gezählt wie `zerlegen`) Kurzschrift? Siehe [`klammern`];
/// eine Stelle, die es nicht gibt, ist keine.
pub fn ist_kurz_klammer(z: &Map<String, Value>, k: usize) -> bool {
    klammern(z).get(k).is_some_and(|kl| kl.kurz)
}

/// Der Text der Zeile, in dem jede Kurzschrift-Stelle `[?…]` ([`klammern`]) durch `⟨?⟩`
/// ersetzt ist: so darf er auf die Zwischenablage, in eine Meldung, ins Eingabefeld
/// oder in den Export. `⟨?⟩` und gelesene `⟨…⟩` bleiben.
pub fn text_verdeckt(z: &Map<String, Value>) -> String {
    verdecken(text_der(z), &klammern(z), "⟨?⟩")
}

/// Wie [`text_verdeckt`] für einen anderen Text derselben Zeile (z. B. den gerade
/// getippten Stand des Eingabefelds): die Stellen werden mit der `unsicher`-Liste von `z`
/// beurteilt.
pub fn anderer_text_verdeckt(text: &str, z: &Map<String, Value>) -> String {
    let mut m = Map::new();
    m.insert("text".into(), Value::String(text.to_owned()));
    if let Some(u) = z.get("unsicher") {
        m.insert("unsicher".into(), u.clone());
    }
    text_verdeckt(&m)
}

/// Das Wortpaar ([`crate::zeilenmodell::geaenderte_woerter`]) einer Änderung der Zeile
/// `z_alt` (vorher, mit ihrem `unsicher`) zu `neu`, **außer** die Änderung berührt eine
/// Kurzschrift-Stelle (im alten Text oder, beurteilt mit derselben Liste, im neuen): dann
/// `None`. Sonst stünde der Text der Stelle (die Lesung der Maschine) im Angebot
/// „Ersetzen“ und ginge an die Zusätze (A-C3, R94).
pub fn woerter_ohne_kurzschrift(z_alt: &Map<String, Value>, neu: &str) -> Option<(String, String)> {
    let alt = text_der(z_alt);
    let (paar, ra, rb) = crate::zeilenmodell::geaenderte_woerter_bereich(alt, neu)?;
    let mut z_neu = Map::new();
    z_neu.insert("text".into(), Value::String(neu.to_owned()));
    if let Some(u) = z_alt.get("unsicher") {
        z_neu.insert("unsicher".into(), u.clone());
    }
    let beruehrt = |text: &str, kl: Vec<Klammer>, r: &std::ops::Range<usize>| {
        kl.iter().filter(|k| k.kurz).any(|k| {
            let von = text[..k.start].chars().count();
            let bis = text[..k.ende].chars().count();
            von < r.end.max(r.start + 1) && r.start < bis
        })
    };
    if beruehrt(alt, klammern(z_alt), &ra) || beruehrt(neu, klammern(&z_neu), &rb) {
        return None;
    }
    Some(paar)
}

/// Byte-Bereiche, die die Suche, das Ersetzen und die Fundstellen nie anfassen oder zeigen:
/// jede Kurzschrift-Stelle `[?…]` nach [`klammern`] und jedes `⟨?⟩` außerhalb davon;
/// aufsteigend, ohne Überlappung.
pub fn verdeckte_bereiche(z: &Map<String, Value>) -> Vec<(usize, usize)> {
    let roh = text_der(z);
    let mut bereiche: Vec<(usize, usize)> = klammern(z)
        .iter()
        .filter(|k| k.kurz)
        .map(|k| (k.start, k.ende))
        .collect();
    for (a, _) in roh.match_indices("⟨?⟩") {
        if !bereiche.iter().any(|&(s, e)| s <= a && a < e) {
            bereiche.push((a, a + "⟨?⟩".len()));
        }
    }
    bereiche.sort_unstable();
    bereiche
}

/// `text` mit den Kurzschrift-Stellen aus `kl` durch `ersatz` ersetzt.
pub(crate) fn verdecken(text: &str, kl: &[Klammer], ersatz: &str) -> String {
    let mut aus = String::with_capacity(text.len());
    let mut ab = 0;
    for st in kl.iter().filter(|s| s.kurz) {
        aus.push_str(&text[ab..st.start]);
        aus.push_str(ersatz);
        ab = st.ende;
    }
    aus.push_str(&text[ab..]);
    aus
}

/// Eine Kurzschrift-Stelle einer Zeile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KurzStelle {
    /// Nummer in Textreihenfolge (ab 0).
    pub nr: usize,
    /// Wortlaut der Stelle samt Klammern (`⟨…⟩` oder `[?…]`).
    pub stelle: String,
    /// Byte-Anfang im Text.
    pub start: usize,
    /// Byte-Ende (ausschließlich) im Text.
    pub ende: usize,
    /// Index in der `unsicher`-Liste, wenn es eine unsichere Stelle ist.
    pub k: Option<usize>,
}

fn text_der(z: &Map<String, Value>) -> &str {
    z.get("text").and_then(Value::as_str).unwrap_or("")
}

fn unsicher_der(z: &Map<String, Value>) -> &[Value] {
    z.get("unsicher")
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// Kurzschrift-Stellen der Zeile in Textreihenfolge, wie `stellen`
/// (`kurzschrift.py:55-71`): jede unsichere Stelle `[?…]`, die Kurzschrift ist, und
/// jedes `⟨…⟩` außerhalb davon, auch `⟨?⟩`. Die Reihenfolge (`nr`, wie die `nr` in
/// `kurzschrift_rahmen`) folgt `kurzschrift.py`; ob eine `[?…]` Kurzschrift ist und ihr
/// `k` entscheidet [`klammern`] (Ruling R94: gezählt wie `zerlegen`, im Zweifel
/// Kurzschrift).
pub fn kurz_stellen(z: &Map<String, Value>) -> Vec<KurzStelle> {
    let text = text_der(z);
    let mut aus = Vec::new();
    let kl = klammern(z);
    for m in TEIL.find_iter(text) {
        let k = if m.as_str().starts_with("[?") {
            // R94: die Nummer und der Kurzschrift-Stand kommen aus [`klammern`] (gezählt
            // wie `zerlegen`); `TEIL` verschluckt `[?…]` in `⟨…⟩` und zählte sonst
            // daneben (C-C1).
            let Some(st) = kl
                .iter()
                .find(|s| s.start <= m.start() && m.start() < s.ende)
            else {
                continue;
            };
            if !st.kurz {
                continue;
            }
            Some(st.k)
        } else {
            None
        };
        aus.push(KurzStelle {
            nr: aus.len(),
            stelle: m.as_str().to_owned(),
            start: m.start(),
            ende: m.end(),
            k,
        });
    }
    aus
}

/// Offene unsichere Stellen ohne Kurzschrift: `min(Anzahl "[?", Anzahl
/// nicht-kurzer Einträge in unsicher)` (`pruefen.py:66`).
///
/// Python zählt das Vorkommen von `[?` im Text (`str.count`, nicht
/// überlappend); `pruefen.html` (`stellenZahl`, Zeile 459) zählt dagegen nur
/// geschlossene `[?…]`. Maßgeblich ist Python.
pub fn stellen_zahl(z: &Map<String, Value>) -> usize {
    let klammern = text_der(z).matches("[?").count();
    let ohne_kurz = unsicher_der(z)
        .iter()
        .filter(|u| !ist_kurz_wert(Some(u)))
        .count();
    klammern.min(ohne_kurz)
}

/// Noch ungelesene Kurzschrift der Zeile (`pruefen.py:68-69`): jede Stelle, die
/// `⟨?⟩` ist oder zu einem unsicheren Eintrag gehört.
pub fn kurz_offen(z: &Map<String, Value>) -> usize {
    kurz_stellen(z)
        .iter()
        .filter(|s| s.stelle == "⟨?⟩" || s.k.is_some())
        .count()
}
