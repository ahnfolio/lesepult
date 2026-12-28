//! Zeilen einfügen, löschen, teilen, zusammenführen, verschieben und ihre Lage setzen
//! (Task 25a, Ruling R48).
//!
//! **Eine Zeile geht nicht immer von ganz links nach ganz rechts.** Stehen zwei Blöcke
//! nebeneinander, ist jeder Block eine eigene Zeile mit eigener Lage (`y`, `x0`, `x1`,
//! optional `grundlinie`, `FORMAT.md` „Zeilen“), in Lesereihenfolge.
//!
//! Jede Funktion ändert nur über `&mut Seite` und lässt unbekannte Felder stehen; Felder
//! werden an ihrer Stelle ersetzt, neue nach ihren Nachbarn eingefügt, entfernt wird nur
//! mit `shift_remove`. Neue Zeilen bekommen keine `id` (die vergibt die App beim
//! Speichern, `ids::ids_vergeben`). Nach jeder Änderung der Reihenfolge wird wie
//! `neuNummerieren` (`pruefen.html:1054`) neu nummeriert. Seitenstand und `bearbeitet`
//! setzt der Aufrufer.
//!
//! Stellen im Text sind wie überall im Kern **Byte**-Offsets.

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value};

use crate::auszeichnung::{auszeichnung_bereiche, lage_in_zeile, unsicher_bereiche};
use crate::kurzschrift::{KurzStelle, kurz_stellen};
use crate::seite::Seite;
use crate::unsicher::js_fest;

/// Zeilenhöhe, wenn sich aus der Seite keine messen lässt.
pub const ZEILENHOEHE_STANDARD: f64 = 0.025;
/// Abstand zwischen dem rechten Rand der ersten und dem linken der zweiten Zeile nach
/// dem Teilen.
pub const TEIL_LUECKE: f64 = 0.005;
/// Kleinste Breite einer Zeile.
pub const MIN_BREITE: f64 = 0.005;

/// Lage einer Zeile im Foto (Bruchteile): Mitte `y`, linker und rechter Rand der Schrift.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lage {
    pub y: f64,
    pub x0: Option<f64>,
    pub x1: Option<f64>,
}

/// Warum Zeilen nicht zusammengeführt werden.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ZeilenFehler {
    /// Die beiden Zeilen stehen auf verschiedenen Buchseiten (`seite_teil`).
    AndereHaelfte,
    /// Es gibt die Zeile (oder ihre nächste) nicht.
    Fehlt,
    /// Beide Zeilen haben dieses unbekannte Feld mit verschiedenem Wert: zusammengeführt
    /// ginge einer verloren (unbekannte Felder bleiben immer).
    Unvereinbar(String),
}

impl std::fmt::Display for ZeilenFehler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ZeilenFehler::AndereHaelfte => f.write_str(
                tr!("Die Zeilen stehen auf verschiedenen Buchseiten – nicht zusammengeführt.", "The lines are on different pages of the book – not merged."),
            ),
            ZeilenFehler::Fehlt => f.write_str(tr!("Es gibt keine nächste Zeile zum Zusammenführen.", "There is no next line to merge with.")),
            ZeilenFehler::Unvereinbar(k) => f.write_str(&trf!(
                "Beide Zeilen haben „{k}“ mit verschiedenem Wert – nicht zusammengeführt, sonst ginge einer verloren.",
                "Both lines have “{k}” with different values – not merged, otherwise one would be lost."
            )),
        }
    }
}

/// Felder einer Zeile, die das Zusammenführen selbst zusammensetzt (oder bewusst von der
/// ersten nimmt); jedes andere Feld beider Zeilen muss gleich sein (A-M11).
const ZUSAMMEN_BEKANNT: [&str; 16] = [
    "text",
    "unsicher",
    "aufgeloest",
    "kurzschrift_rahmen",
    "fremdlesungen",
    "spalten",
    "tabstopps",
    "grundlinie",
    "notiz",
    "id",
    "n",
    "x0",
    "x1",
    "y",
    "feld",
    "seite_teil",
];

// ---------- kleine Helfer ----------

fn runden(x: f64) -> f64 {
    js_fest(x, 4)
}

fn klemmen(x: f64) -> f64 {
    runden(x.clamp(0.0, 1.0))
}

fn zahl(z: &Map<String, Value>, k: &str) -> Option<f64> {
    z.get(k).and_then(Value::as_f64)
}

fn text_von(z: &Map<String, Value>) -> &str {
    z.get("text").and_then(Value::as_str).unwrap_or("")
}

fn zahlen(v: f64) -> Value {
    Value::from(v)
}

/// Setzt `k` auf `v`: an seiner Stelle, sonst hinter dem letzten vorhandenen Schlüssel
/// aus `nach` (sonst vorn).
pub(crate) fn setzen_nach(z: &mut Map<String, Value>, k: &str, v: Value, nach: &[&str]) {
    if z.contains_key(k) {
        z.insert(k.to_owned(), v);
        return;
    }
    let stelle = z
        .keys()
        .enumerate()
        .filter(|(_, s)| nach.contains(&s.as_str()))
        .map(|(i, _)| i + 1)
        .max()
        .unwrap_or(0);
    z.shift_insert(stelle, k.to_owned(), v);
}

/// Setzt eine Liste, leer fällt das Feld weg.
fn liste_setzen(z: &mut Map<String, Value>, k: &str, l: Vec<Value>) {
    if l.is_empty() {
        z.shift_remove(k);
    } else {
        z.insert(k.to_owned(), Value::Array(l));
    }
}

fn liste(z: &Map<String, Value>, k: &str) -> Option<Vec<Value>> {
    z.get(k).and_then(Value::as_array).cloned()
}

fn punkte(z: &Map<String, Value>) -> Option<Vec<[f64; 2]>> {
    z.get("grundlinie")?
        .as_array()?
        .iter()
        .map(|p| {
            let p = p.as_array()?;
            Some([p.first()?.as_f64()?, p.get(1)?.as_f64()?])
        })
        .collect()
}

fn punkte_wert(gl: &[[f64; 2]]) -> Value {
    Value::Array(
        gl.iter()
            .map(|p| Value::Array(vec![zahlen(runden(p[0])), zahlen(runden(p[1]))]))
            .collect(),
    )
}

/// Höhe der Grundlinie bei `x` (lineare Einschaltung, wie `glHoehe`).
fn gl_hoehe(gl: &[[f64; 2]], x: f64) -> f64 {
    if x <= gl[0][0] {
        return gl[0][1];
    }
    for w in gl.windows(2) {
        let (a, b) = (w[0], w[1]);
        if x <= b[0] {
            return a[1] + (b[1] - a[1]) * (x - a[0]) / (b[0] - a[0]).max(1e-9);
        }
    }
    gl[gl.len() - 1][1]
}

/// Die Punkte der Grundlinie in `[a, b]`, mit eingeschalteten Endpunkten bei `a` bzw.
/// `b`, wenn die Linie darüber hinausgeht.
fn gl_ausschnitt(gl: &[[f64; 2]], a: f64, b: f64) -> Vec<[f64; 2]> {
    if gl.is_empty() || a > b {
        return Vec::new();
    }
    let (erst, letzt) = (gl[0][0], gl[gl.len() - 1][0]);
    let mut aus = Vec::new();
    if erst < a && a <= letzt {
        aus.push([a, gl_hoehe(gl, a)]);
    }
    aus.extend(gl.iter().copied().filter(|p| p[0] >= a && p[0] <= b));
    if erst <= b && b < letzt {
        aus.push([b, gl_hoehe(gl, b)]);
    }
    aus.dedup_by(|p, q| (p[0] - q[0]).abs() < 1e-12);
    aus
}

/// Waagerechter Bereich einer Zeile: `x0`/`x1`, sonst die Hälfte bei `seite_teil`
/// (bis bzw. ab `bund`), sonst die ganze Breite.
fn bereich_x(s: &Seite, z: &Map<String, Value>) -> (f64, f64) {
    let (h0, h1) = haelfte(s, z);
    (zahl(z, "x0").unwrap_or(h0), zahl(z, "x1").unwrap_or(h1))
}

/// Die Hälfte bei `seite_teil` (bis bzw. ab `bund`), sonst die ganze Breite.
fn haelfte(s: &Seite, z: &Map<String, Value>) -> (f64, f64) {
    match seite_teil(z) {
        None => (0.0, 1.0),
        Some(teil) => {
            let bund = s.doc().get("bund").and_then(Value::as_f64).unwrap_or(0.5);
            if teil == "rechts" {
                (bund, 1.0)
            } else {
                (0.0, bund)
            }
        }
    }
}

fn seite_teil(z: &Map<String, Value>) -> Option<&str> {
    z.get("seite_teil").and_then(Value::as_str)
}

pub(crate) fn zeilen_mut(s: &mut Seite) -> &mut Vec<Value> {
    s.doc_mut()
        .get_mut("zeilen")
        .and_then(Value::as_array_mut)
        .expect("Seite hat eine Liste `zeilen`")
}

// ---------- Lage und Zeilenhöhe ----------

/// Lage der Zeile `i`; ohne `y` die Höhe der `grundlinie` in ihrer Mitte, sonst 0.
pub fn lage(s: &Seite, i: usize) -> Lage {
    let Some(z) = s.zeile(i) else {
        return Lage {
            y: 0.0,
            x0: None,
            x1: None,
        };
    };
    let y = zahl(z, "y")
        .or_else(|| {
            let gl = punkte(z).filter(|g| g.len() >= 2)?;
            Some(gl_hoehe(&gl, (gl[0][0] + gl[gl.len() - 1][0]) / 2.0))
        })
        .unwrap_or(0.0);
    Lage {
        y,
        x0: zahl(z, "x0"),
        x1: zahl(z, "x1"),
    }
}

/// Zeilenhöhe der Seite: Median der `y`-Abstände benachbarter Zeilen derselben Spalte
/// bzw. Hälfte – je Zeile der Abstand zur nächsten tieferen Zeile (mehr als 0,004 tiefer),
/// die dieselbe `seite_teil` hat und waagerecht überlappt (Blöcke nebeneinander zählen
/// so je für sich). Ohne solche Paare [`ZEILENHOEHE_STANDARD`].
pub fn zeilenhoehe(s: &Seite) -> f64 {
    let zeilen: Vec<(f64, (f64, f64), Option<&str>)> = (0..s.zeilen_anzahl())
        .filter_map(|i| {
            let z = s.zeile(i)?;
            Some((zahl(z, "y")?, bereich_x(s, z), seite_teil(z)))
        })
        .collect();
    let mut ds: Vec<f64> = zeilen
        .iter()
        .filter_map(|&(y, (a0, a1), teil)| {
            zeilen
                .iter()
                .filter(|&&(y2, (b0, b1), t2)| y2 > y + 0.004 && t2 == teil && a0 < b1 && b0 < a1)
                .map(|&(y2, ..)| y2 - y)
                .min_by(f64::total_cmp)
        })
        .collect();
    ds.sort_by(f64::total_cmp);
    ds.get(ds.len() / 2)
        .copied()
        .unwrap_or(ZEILENHOEHE_STANDARD)
}

// ---------- Nummerieren ----------

/// Schlüssel wie ein JavaScript-Objektschlüssel (`map[z.n]`): Zahlen als Text ohne
/// `.0`, Texte wie sie sind, `null` und fehlend wie in JavaScript.
fn js_schluessel(v: Option<&Value>) -> String {
    match v {
        None => "undefined".into(),
        Some(Value::Null) => "null".into(),
        Some(Value::String(t)) => t.clone(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::Number(n)) => match n.as_f64() {
            Some(f) if f.fract() == 0.0 && f.abs() < 1e21 => format!("{}", f as i64),
            Some(f) => format!("{f}"),
            None => n.to_string(),
        },
        Some(Value::Array(_)) | Some(Value::Object(_)) => "[object]".into(),
    }
}

pub(crate) fn schluessel_der_zeilen(s: &Seite) -> Vec<Option<String>> {
    (0..s.zeilen_anzahl())
        .map(|i| s.zeile(i).map(|z| js_schluessel(z.get("n"))))
        .collect()
}

/// Nummeriert neu: `n` = Index + 1. `alt` ist je Zeile (in der neuen Reihenfolge) ihr
/// Schlüssel von vorher (`None` = neue Zeile ohne Vorgänger); `anpassen` ergänzt die
/// Zuordnung (Teilen: die alte Zeile nennt danach beide). `eintraege[].zeilen` und
/// `summen[].zeile` folgen der Zuordnung, weggefallene fallen weg bzw. werden `null`.
pub(crate) fn umnummerieren(
    s: &mut Seite,
    alt: &[Option<String>],
    anpassen: impl FnOnce(&mut HashMap<String, Vec<i64>>),
    entdoppeln: bool,
) {
    let mut zuordnung: HashMap<String, Vec<i64>> = HashMap::new();
    for (i, k) in alt.iter().enumerate() {
        if let Some(k) = k {
            zuordnung.insert(k.clone(), vec![i as i64 + 1]);
        }
    }
    anpassen(&mut zuordnung);
    for (i, z) in zeilen_mut(s).iter_mut().enumerate() {
        if let Some(z) = z.as_object_mut() {
            z.insert("n".into(), Value::from(i as i64 + 1));
        }
    }
    let d = s.doc_mut();
    if let Some(eintraege) = d.get_mut("eintraege").and_then(Value::as_array_mut) {
        for e in eintraege.iter_mut().filter_map(Value::as_object_mut) {
            // Abweichung von `(e.zeilen || [])`: ein Eintrag ohne `zeilen` bekommt kein
            // leeres Feld (unbekannte Einträge bleiben, wie sie sind).
            let Some(zeilen) = e.get_mut("zeilen").and_then(Value::as_array_mut) else {
                continue;
            };
            let mut neu: Vec<i64> = Vec::new();
            for v in zeilen.iter() {
                for &n in zuordnung.get(&js_schluessel(Some(v))).into_iter().flatten() {
                    if !(entdoppeln && neu.contains(&n)) {
                        neu.push(n);
                    }
                }
            }
            *zeilen = neu.into_iter().map(Value::from).collect();
        }
    }
    if let Some(summen) = d.get_mut("summen").and_then(Value::as_array_mut) {
        for su in summen.iter_mut().filter_map(Value::as_object_mut) {
            match su.get("zeile") {
                None | Some(Value::Null) => {}
                Some(v) => {
                    let neu = zuordnung
                        .get(&js_schluessel(Some(v)))
                        .and_then(|l| l.first())
                        .map_or(Value::Null, |&n| Value::from(n));
                    su.insert("zeile".into(), neu);
                }
            }
        }
    }
}

/// Wie `neuNummerieren` (`pruefen.html:1054`): `n` = Index + 1; `eintraege[].zeilen` und
/// `summen[].zeile` über die Zuordnung alt → neu, weggefallene entfernt bzw. `null`.
/// Einzige Abweichung: Ein Eintrag ohne `zeilen` bekommt kein leeres Feld.
pub fn neu_nummerieren(s: &mut Seite) {
    let alt = schluessel_der_zeilen(s);
    umnummerieren(s, &alt, |_| {}, false);
}

// ---------- Einfügen, Löschen, Verschieben ----------

/// Fügt eine neue leere Zeile `{"n", "y", "x0"?, "x1"?, "seite_teil"?, "text": ""}`
/// hinter Zeile `nach` ein (`None`: vor der ersten) und gibt ihren Index zurück.
///
/// Ohne `lage`: `y` in der Mitte zwischen den Nachbarn, hinter der letzten `y +`
/// [`zeilenhoehe`] (vor der ersten `y −` Zeilenhöhe); `x0`/`x1` wie beim Vorgänger
/// (derselbe Block). `seite_teil` vom Vorgänger (vor der ersten vom Nachfolger). Keine
/// `id`. Danach [`neu_nummerieren`].
pub fn zeile_einfuegen(s: &mut Seite, nach: Option<usize>, lage_neu: Option<Lage>) -> usize {
    let anzahl = s.zeilen_anzahl();
    let stelle = nach.map_or(0, |i| (i + 1).min(anzahl));
    let vor = stelle.checked_sub(1).and_then(|i| s.zeile(i)).cloned();
    let hinter = s.zeile(stelle).cloned();
    let h = zeilenhoehe(s);
    let lage_neu = lage_neu.unwrap_or_else(|| {
        let yv = vor.as_ref().and_then(|z| zahl(z, "y"));
        let yh = hinter.as_ref().and_then(|z| zahl(z, "y"));
        let y = match (yv, yh) {
            (Some(a), Some(b)) => (a + b) / 2.0,
            (Some(a), None) => a + h,
            (None, Some(b)) => b - h,
            (None, None) => 0.05,
        };
        let von = vor.as_ref();
        Lage {
            y,
            x0: von.and_then(|z| zahl(z, "x0")),
            x1: von.and_then(|z| zahl(z, "x1")),
        }
    });
    let teil = vor
        .as_ref()
        .or(hinter.as_ref())
        .and_then(seite_teil)
        .map(str::to_owned);
    let mut z = Map::new();
    z.insert("n".into(), Value::Null);
    if !crate::felder::nur_text(s) {
        z.insert("y".into(), zahlen(klemmen(lage_neu.y)));
        if let Some(x0) = lage_neu.x0 {
            z.insert("x0".into(), zahlen(klemmen(x0)));
        }
        if let Some(x1) = lage_neu.x1 {
            z.insert("x1".into(), zahlen(klemmen(x1)));
        }
    }
    if let Some(t) = teil {
        z.insert("seite_teil".into(), Value::String(t));
    }
    z.insert("text".into(), Value::String(String::new()));
    let mut alt = schluessel_der_zeilen(s);
    alt.insert(stelle, None);
    zeilen_mut(s).insert(stelle, Value::Object(z));
    umnummerieren(s, &alt, |_| {}, false);
    stelle
}

/// Entfernt Zeile `i` und gibt das entfernte Zeilenobjekt zurück (für die Meldung);
/// danach [`neu_nummerieren`]. Gibt es Zeile `i` nicht, bleibt alles (`Value::Null`).
pub fn zeile_loeschen(s: &mut Seite, i: usize) -> Value {
    if i >= s.zeilen_anzahl() {
        return Value::Null;
    }
    let mut alt = schluessel_der_zeilen(s);
    alt.remove(i);
    let weg = zeilen_mut(s).remove(i);
    umnummerieren(s, &alt, |_| {}, false);
    weg
}

/// Tauscht Zeile `i` mit der darüber (`nach_oben`) bzw. darunter (Lesereihenfolge); die
/// Lage bleibt an der Zeile. Gibt den neuen Index zurück, `None` am Rand.
pub fn zeile_verschieben(s: &mut Seite, i: usize, nach_oben: bool) -> Option<usize> {
    let n = s.zeilen_anzahl();
    if i >= n {
        return None;
    }
    let j = if nach_oben {
        i.checked_sub(1)?
    } else {
        Some(i + 1).filter(|&j| j < n)?
    };
    let mut alt = schluessel_der_zeilen(s);
    alt.swap(i, j);
    zeilen_mut(s).swap(i, j);
    umnummerieren(s, &alt, |_| {}, false);
    Some(j)
}

// ---------- Teilen ----------

/// Größte erlaubte Teilstelle `≤ pos`: Zeichengrenze, in keiner Auszeichnung innen.
fn teilstelle(text: &str, pos: usize) -> usize {
    let bereiche = auszeichnung_bereiche(text);
    let mut b = pos.min(text.len());
    loop {
        let innen = bereiche.iter().any(|&(a, e)| a < b && b < e);
        if b == 0 || (text.is_char_boundary(b) && !innen) {
            return b;
        }
        b -= 1;
    }
}

/// x-Lage eines Listeneintrags (`aufgeloest`, `kurzschrift_rahmen`): `x`, sonst Mitte
/// des `kasten`.
fn eintrag_x(v: &Value) -> Option<f64> {
    v.get("x").and_then(Value::as_f64).or_else(|| {
        let k = v.get("kasten")?.as_array()?;
        Some((k.first()?.as_f64()? + k.get(2)?.as_f64()?) / 2.0)
    })
}

/// Rahmen-`nr` um `d` verschieben (Teilen: −, Zusammenführen: +).
fn rahmen_nr_verschieben(l: &mut [Value], d: i64) {
    for r in l.iter_mut().filter_map(Value::as_object_mut) {
        if let Some(nr) = r.get("nr").and_then(Value::as_i64) {
            r.insert("nr".into(), Value::from((nr + d).max(0)));
        }
    }
}

fn stelle_text(v: &Value) -> Option<&str> {
    v.get("stelle").and_then(Value::as_str)
}

/// `unsicher` beim Teilen an Byte `b` verteilen. Passt die Liste zum Text
/// ([`crate::unsicher::stimmig`]), nach Platz: die ersten so viele, wie links Stellen
/// stehen. Sonst wie [`crate::unsicher::abgleichen`] nach dem `stelle`-Text: jede Stelle
/// links nimmt den ersten freien Eintrag mit gleichem `stelle`, alle übrigen gehen nach
/// rechts. Kein Eintrag fällt weg.
fn unsicher_teilen(z: &Map<String, Value>, text: &str, b: usize) -> (Vec<Value>, Vec<Value>) {
    let mut rest = liste(z, "unsicher").unwrap_or_default();
    let links: Vec<&str> = unsicher_bereiche(text)
        .into_iter()
        .filter(|&(_, e)| e <= b)
        .map(|(a, e)| &text[a..e])
        .collect();
    if crate::unsicher::stimmig(z) {
        let k = links.len().min(rest.len());
        let rechts = rest.split_off(k);
        return (rest, rechts);
    }
    let mut l = Vec::new();
    for st in links {
        if let Some(p) = rest.iter().position(|u| stelle_text(u) == Some(st)) {
            l.push(rest.remove(p));
        }
    }
    (l, rest)
}

/// Passen alle Rahmen zu den Kurzschriftstellen `ks` (gleiche `nr`, gleicher Text, keine
/// `nr` doppelt)?
fn rahmen_stimmig(rahmen: &[Value], ks: &[KurzStelle]) -> bool {
    let mut gesehen = HashSet::new();
    rahmen.iter().all(|r| {
        r.get("nr")
            .and_then(Value::as_u64)
            .and_then(|nr| usize::try_from(nr).ok())
            .is_some_and(|nr| {
                ks.get(nr)
                    .is_some_and(|k| stelle_text(r) == Some(k.stelle.as_str()))
                    && gesehen.insert(nr)
            })
    })
}

/// Rahmen-`nr` so vergeben, dass keine doppelt ist und keine auf eine fehlende Stelle
/// zeigt: Eine stimmige `nr` bleibt; sonst die erste freie Stelle mit gleichem Text. Ohne
/// eine solche verliert der Rahmen nur seine `nr` (er bleibt mit `stelle` und `kasten`
/// erhalten), nie bekommt er die eines anderen Worts (A-I1).
fn rahmen_zuordnen(l: &mut [Value], ks: &[KurzStelle]) {
    let mut frei = vec![true; ks.len()];
    let mut offen = Vec::new();
    for (j, r) in l.iter().enumerate() {
        let nr = r
            .get("nr")
            .and_then(Value::as_u64)
            .and_then(|nr| usize::try_from(nr).ok());
        match nr {
            Some(nr)
                if frei.get(nr) == Some(&true)
                    && stelle_text(r) == Some(ks[nr].stelle.as_str()) =>
            {
                frei[nr] = false;
            }
            _ => offen.push(j),
        }
    }
    let mut ohne_text = Vec::new();
    for j in offen {
        let st = stelle_text(&l[j]).map(str::to_owned);
        match (0..ks.len()).find(|&k| frei[k] && st.as_deref() == Some(ks[k].stelle.as_str())) {
            Some(k) => {
                frei[k] = false;
                if let Some(r) = l[j].as_object_mut() {
                    r.insert("nr".into(), Value::from(k));
                }
            }
            None => ohne_text.push(j),
        }
    }
    // A-I1: Ein Rahmen ohne Stelle seines Texts bekommt nie die `nr` eines anderen Worts
    // (er zeigte sonst das falsche Wortbild als geprüft); er behält `stelle` und `kasten`.
    for j in ohne_text {
        if let Some(r) = l[j].as_object_mut() {
            r.shift_remove("nr");
        }
    }
}

/// Kurzschriftstellen eines Zeilenteils (Text und seine `unsicher`-Einträge).
fn kurz_stellen_von(text: &str, unsicher: &[Value]) -> Vec<KurzStelle> {
    let mut m = Map::new();
    m.insert("text".into(), Value::String(text.to_owned()));
    m.insert("unsicher".into(), Value::Array(unsicher.to_vec()));
    kurz_stellen(&m)
}

/// Linker Rand der neuen Zeile beim Teilen ohne `x`: Anfang ihres Tab-Teils aus
/// `spalten` bzw. `tabstopps`, sonst anteilig ([`lage_in_zeile`]).
fn teil_anfang(
    s: &Seite,
    z: &Map<String, Value>,
    spalten: Option<&Vec<Value>>,
    teil: Option<usize>,
    r0: usize,
) -> f64 {
    let gemessen = teil.and_then(|t| spalten?.get(t)).and_then(Value::as_f64);
    let stopp = || {
        let t = teil.filter(|&t| t >= 1)?;
        let mut st: Vec<f64> = s
            .doc()
            .get("tabstopps")
            .and_then(Value::as_array)
            .map(|l| l.iter().filter_map(Value::as_f64).collect())
            .unwrap_or_default();
        st.sort_by(f64::total_cmp);
        st.get((t - 1).min(st.len().checked_sub(1)?)).copied()
    };
    gemessen
        .or_else(stopp)
        .or_else(|| lage_in_zeile(z, r0))
        .unwrap_or(0.5)
}

/// Teilt Zeile `i` an der Textstelle `pos` (Byte-Offset) und gibt den Index der neuen
/// Zeile zurück (direkt hinter `i`).
///
/// * Die Stelle liegt nie in `[?…]`, `⟨…⟩` oder einer anderen Auszeichnung: sonst gilt
///   die nächste erlaubte Grenze davor. Leerzeichen und Tabulatoren an der Schnittstelle
///   fallen weg (der rechte Teil steht durch seine eigene Lage).
/// * Die erste Zeile behält `id`, ihren Platz, Notiz, Fremdlesungen und alle unbekannten
///   Felder (an ihrer Stelle); sie bekommt `x1 = x0_neu − 0,005`.
/// * Die neue Zeile bekommt `y` und `seite_teil` wie das Original, `x0 = x` (sonst der
///   Anfang ihres Tab-Teils aus `spalten` bzw. `tabstopps`, sonst anteilig wie
///   `sammel._lage_in_zeile`, [`lage_in_zeile`]; innerhalb des alten `[x0, x1]`), `x1` =
///   altes `x1`, keine `id`.
/// * `unsicher` folgt seiner Stelle (passt die Liste nicht zum Text, nach dem
///   `stelle`-Text wie `abgleichen`; kein Eintrag fällt weg). `aufgeloest` geht nach `x`
///   bzw. Mitte des `kasten` (rechts ab `x0_neu`). `kurzschrift_rahmen` gehen nach `nr`,
///   wenn sie zu den Stellen passen, sonst nach `x`; die Rahmen der neuen Zeile zählen ab 0
///   (`nr` minus die Kurzschriftstellen der ersten Zeile), danach ist je Zeile keine `nr`
///   doppelt und keine zeigt auf eine fehlende Stelle ([`rahmen_zuordnen`]). `spalten`
///   folgen ihren Tab-Teilen; `grundlinie` wird bei `x0_neu` geteilt (Endpunkt
///   eingeschaltet, je Teil mindestens 2 Punkte, sonst ohne).
/// * Einträge, die die alte Zeile nennen, nennen danach beide; [`neu_nummerieren`].
///
/// Gibt es Zeile `i` nicht, bleibt alles, Ergebnis `i`.
pub fn zeile_teilen(s: &mut Seite, i: usize, pos: usize, x: Option<f64>) -> usize {
    let Some(z) = s.zeile(i).cloned() else {
        return i;
    };
    let text = text_von(&z).to_owned();
    let b = teilstelle(&text, pos);
    let links = text[..b].trim_end_matches([' ', '\t']).to_owned();
    let rest = &text[b..];
    let r0 = b + (rest.len() - rest.trim_start_matches([' ', '\t']).len());
    let rechts = text[r0..].to_owned();
    // Tab-Teile: links endet in Teil `t_links`, rechts beginnt in Teil `t_rechts`.
    let t_links = links.matches('\t').count();
    let t_rechts = text[..r0].matches('\t').count();
    let mitten_im_teil = t_links == t_rechts;
    let spalten: Option<Vec<Value>> = liste(&z, "spalten");

    // Linker Rand der neuen Zeile.
    let mut x0_neu = x.unwrap_or_else(|| {
        let teil = (!mitten_im_teil).then_some(t_rechts);
        teil_anfang(s, &z, spalten.as_ref(), teil, r0)
    });
    if let Some(a) = zahl(&z, "x0") {
        x0_neu = x0_neu.max(a + 0.01);
    }
    if let Some(e) = zahl(&z, "x1") {
        x0_neu = x0_neu.min(e - 0.01);
    }
    let x0_neu = klemmen(x0_neu);

    // unsicher nach Stellen (Platz bzw. `stelle`-Text)
    let (u_links, u_rechts) = unsicher_teilen(&z, &text, b);
    // aufgeloest nach x bzw. Kasten-Mitte
    let aufteilen = |l: Vec<Value>| -> (Vec<Value>, Vec<Value>) {
        l.into_iter()
            .partition(|v| eintrag_x(v).is_none_or(|vx| vx < x0_neu))
    };
    let (a_links, a_rechts) = aufteilen(liste(&z, "aufgeloest").unwrap_or_default());
    // kurzschrift_rahmen: stimmig nach `nr`, sonst nach x; danach `nr` je Teil ohne
    // Doppel und ohne Verweis auf eine fehlende Stelle.
    let rahmen = liste(&z, "kurzschrift_rahmen").unwrap_or_default();
    let ks = kurz_stellen(&z);
    let kurz_links = ks.iter().filter(|k| k.ende <= b).count();
    let (mut r_links, mut r_rechts): (Vec<Value>, Vec<Value>) = if rahmen_stimmig(&rahmen, &ks) {
        rahmen.into_iter().partition(|r| {
            r.get("nr")
                .and_then(Value::as_u64)
                .is_some_and(|nr| (nr as usize) < kurz_links)
        })
    } else {
        // A-I1: erst nach dem Text – ein Rahmen geht zu der Hälfte, in der die nächste freie
        // Stelle mit seinem Text steht, und bekommt deren `nr`; nur der Rest nach x.
        let mut frei = vec![true; ks.len()];
        // (Reihenfolge im Original, Rahmen, links?) – die Reihenfolge bleibt.
        let mut verteilt: Vec<(usize, Value, bool)> = Vec::new();
        let mut rest = Vec::new();
        for (j, mut rahmen) in rahmen.into_iter().enumerate() {
            let st = stelle_text(&rahmen).map(str::to_owned);
            let rx = eintrag_x(&rahmen);
            let abstand = |k: usize| match rx {
                Some(x) => lage_in_zeile(&z, ks[k].start).map_or(1.0, |kx| (kx - x).abs()),
                None => k as f64,
            };
            let wahl = (0..ks.len())
                .filter(|&k| frei[k] && st.as_deref() == Some(ks[k].stelle.as_str()))
                .min_by(|&a, &c| abstand(a).total_cmp(&abstand(c)));
            match (wahl, rahmen.as_object_mut()) {
                (Some(k), Some(m)) => {
                    frei[k] = false;
                    m.insert("nr".into(), Value::from(k));
                    verteilt.push((j, rahmen, ks[k].ende <= b));
                }
                _ => rest.push((j, rahmen)),
            }
        }
        for (j, rahmen) in rest {
            let links = eintrag_x(&rahmen).is_none_or(|vx| vx < x0_neu);
            verteilt.push((j, rahmen, links));
        }
        verteilt.sort_by_key(|(j, ..)| *j);
        let (l, r): (Vec<_>, Vec<_>) = verteilt.into_iter().partition(|(.., links)| *links);
        (
            l.into_iter().map(|(_, v, _)| v).collect(),
            r.into_iter().map(|(_, v, _)| v).collect(),
        )
    };
    rahmen_nr_verschieben(&mut r_rechts, -(kurz_links as i64));
    rahmen_zuordnen(&mut r_links, &kurz_stellen_von(&links, &u_links));
    rahmen_zuordnen(&mut r_rechts, &kurz_stellen_von(&rechts, &u_rechts));
    // spalten nach Tab-Teilen
    let (sp_links, sp_rechts) = match &spalten {
        None => (None, None),
        Some(sp) => {
            let l: Vec<Value> = sp.iter().take(t_links + 1).cloned().collect();
            let mut r: Vec<Value> = if mitten_im_teil {
                std::iter::once(Value::Null)
                    .chain(sp.iter().skip(t_rechts + 1).cloned())
                    .collect()
            } else {
                sp.iter().skip(t_rechts).cloned().collect()
            };
            match r.first_mut() {
                Some(v) if v.is_null() => *v = zahlen(x0_neu),
                Some(_) => {}
                None => r.push(zahlen(x0_neu)),
            }
            (Some(l), Some(r))
        }
    };
    // grundlinie bei x0_neu
    let (gl_links, gl_rechts) = match punkte(&z) {
        Some(gl) if !gl.is_empty() => (
            gl_ausschnitt(&gl, f64::NEG_INFINITY, x0_neu),
            gl_ausschnitt(&gl, x0_neu, f64::INFINITY),
        ),
        _ => (Vec::new(), Vec::new()),
    };

    // Die neue Zeile: Schlüssel in der Reihenfolge des Originals.
    let mut neu = Map::new();
    for k in z.keys() {
        let wert = match k.as_str() {
            "n" => Some(Value::Null),
            "y" | "seite_teil" | "x1" => Some(z[k].clone()),
            "x0" => Some(zahlen(x0_neu)),
            "text" => Some(Value::String(rechts.clone())),
            "unsicher" => (!u_rechts.is_empty()).then(|| Value::Array(u_rechts.clone())),
            "aufgeloest" => (!a_rechts.is_empty()).then(|| Value::Array(a_rechts.clone())),
            "kurzschrift_rahmen" => (!r_rechts.is_empty()).then(|| Value::Array(r_rechts.clone())),
            "spalten" => sp_rechts.clone().map(Value::Array),
            "grundlinie" => (gl_rechts.len() >= 2).then(|| punkte_wert(&gl_rechts)),
            _ => None,
        };
        if let Some(w) = wert {
            neu.insert(k.clone(), w);
        }
    }
    setzen_nach(&mut neu, "n", Value::Null, &[]);
    setzen_nach(&mut neu, "x0", zahlen(x0_neu), &["n", "y"]);
    setzen_nach(
        &mut neu,
        "text",
        Value::String(rechts),
        &["n", "y", "x0", "x1", "seite_teil"],
    );

    // Die erste Zeile: Felder an ihrer Stelle.
    let erste = s.zeile_mut(i).expect("Zeile i gibt es");
    erste.insert("text".into(), Value::String(links));
    setzen_nach(
        erste,
        "x1",
        zahlen(klemmen(x0_neu - TEIL_LUECKE)),
        &["n", "y", "x0"],
    );
    if erste.contains_key("unsicher") {
        liste_setzen(erste, "unsicher", u_links);
    }
    if erste.contains_key("aufgeloest") {
        liste_setzen(erste, "aufgeloest", a_links);
    }
    if erste.contains_key("kurzschrift_rahmen") {
        liste_setzen(erste, "kurzschrift_rahmen", r_links);
    }
    if let Some(l) = sp_links {
        liste_setzen(erste, "spalten", l);
    }
    if erste.contains_key("grundlinie") {
        if gl_links.len() >= 2 {
            erste.insert("grundlinie".into(), punkte_wert(&gl_links));
        } else {
            erste.shift_remove("grundlinie");
        }
    }

    let mut alt = schluessel_der_zeilen(s);
    let k_alt = alt[i].clone();
    alt.insert(i + 1, None);
    zeilen_mut(s).insert(i + 1, Value::Object(neu));
    umnummerieren(
        s,
        &alt,
        |m| {
            if let Some(l) = k_alt.and_then(|k| m.get_mut(&k)) {
                l.push(i as i64 + 2);
            }
        },
        true,
    );
    i + 1
}

// ---------- Zusammenführen ----------

/// `spalten` einer Zeile, auf ihre Tab-Teile gebracht; der erste Teil ohne Wert beginnt
/// bei `x0`.
fn spalten_fuer(z: &Map<String, Value>) -> Vec<Value> {
    let n = text_von(z).matches('\t').count() + 1;
    let mut sp = liste(z, "spalten").unwrap_or_default();
    sp.resize(n, Value::Null);
    if let (Some(v), Some(x0)) = (sp.first_mut(), zahl(z, "x0"))
        && v.is_null()
    {
        *v = zahlen(x0);
    }
    sp
}

fn gleicher_punkt(p: [f64; 2], q: [f64; 2]) -> bool {
    (p[0] - q[0]).abs() < 1e-12 && (p[1] - q[1]).abs() < 1e-12
}

/// Hängt Zeile `i + 1` mit `\t` an Zeile `i` an (Umkehrung von [`zeile_teilen`]).
///
/// `x0 = min`, `x1 = max` (fehlt einer Zeile der Wert, gilt für sie die Hälfte bzw. ganze
/// Breite), `y` von `i`; `unsicher`, `aufgeloest`, `kurzschrift_rahmen`,
/// `fremdlesungen` aneinander (Rahmen-`nr` der zweiten um die Kurzschriftstellen der
/// ersten fortgezählt); `spalten` je Tab-Teil (wenn eine der beiden Zeilen `spalten` hat
/// oder die zweite einen eigenen linken Rand); `grundlinie` verbunden, wenn beide eine
/// haben, sonst weg. Die Notiz der zweiten kommt dazu, ihre übrigen Felder, die die erste
/// nicht hat, auch (hat die erste ein solches Feld mit anderem Wert:
/// [`ZeilenFehler::Unvereinbar`], nichts ändert sich); ihre `id` und ihr `feld` fallen weg (die Zeile bleibt im Feld der
/// ersten, `felder.rs`). Einträge, die die zweite nennen, nennen danach die erste.
/// `AndereHaelfte`, wenn `seite_teil` verschieden ist (dann bleibt alles).
pub fn zeilen_zusammenfuehren(s: &mut Seite, i: usize) -> Result<(), ZeilenFehler> {
    let (Some(a), Some(b)) = (s.zeile(i).cloned(), s.zeile(i + 1).cloned()) else {
        return Err(ZeilenFehler::Fehlt);
    };
    if seite_teil(&a) != seite_teil(&b) {
        return Err(ZeilenFehler::AndereHaelfte);
    }
    // 25a: ein unbekanntes Feld beider Zeilen mit verschiedenem Wert ginge verloren.
    if let Some(k) = b.iter().find_map(|(k, v)| {
        (!ZUSAMMEN_BEKANNT.contains(&k.as_str()) && a.get(k).is_some_and(|w| w != v))
            .then(|| k.clone())
    }) {
        return Err(ZeilenFehler::Unvereinbar(k));
    }
    let kurz_a = kurz_stellen(&a).len() as i64;
    let mit_spalten =
        a.contains_key("spalten") || b.contains_key("spalten") || b.contains_key("x0");
    let spalten: Vec<Value> = spalten_fuer(&a)
        .into_iter()
        .chain(spalten_fuer(&b))
        .collect();
    let gl = match (punkte(&a), punkte(&b)) {
        (Some(mut g), Some(gb)) if !g.is_empty() && !gb.is_empty() => {
            for p in gb {
                if g.last().is_none_or(|&q| !gleicher_punkt(p, q)) {
                    g.push(p);
                }
            }
            Some(g)
        }
        _ => None,
    };
    // Hat nur eine Zeile `x0` bzw. `x1`, gilt für die andere die Hälfte bzw. ganze
    // Breite: die zusammengeführte Zeile wird nie schmaler als eine der beiden. Ist das
    // Ergebnis der Rand der Hälfte, fällt das Feld weg (die Zeile hat dort keine eigene
    // Lage).
    let (h0, h1) = haelfte(s, &a);
    let rand = |k: &str, standard: f64, weiter: fn(f64, f64) -> f64| -> Option<Option<f64>> {
        match (zahl(&a, k), zahl(&b, k)) {
            (None, None) => None,
            (Some(va), Some(vb)) => Some(Some(runden(weiter(va, vb)))),
            (Some(v), None) | (None, Some(v)) => {
                let w = weiter(v, standard);
                Some((w != standard).then(|| runden(w)))
            }
        }
    };
    let x0_neu = rand("x0", h0, f64::min);
    let x1_neu = rand("x1", h1, f64::max);
    let z = s.zeile_mut(i).expect("Zeile i gibt es");
    z.insert(
        "text".into(),
        Value::String(format!("{}\t{}", text_von(&a), text_von(&b))),
    );
    for (k, wert, nach) in [
        ("x0", x0_neu, &["n", "y"][..]),
        ("x1", x1_neu, &["n", "y", "x0"][..]),
    ] {
        match wert {
            None => {}
            Some(Some(v)) => setzen_nach(z, k, zahlen(v), nach),
            Some(None) => {
                z.shift_remove(k);
            }
        }
    }
    for k in [
        "unsicher",
        "aufgeloest",
        "kurzschrift_rahmen",
        "fremdlesungen",
    ] {
        let mut lb = liste(&b, k).unwrap_or_default();
        if lb.is_empty() {
            continue;
        }
        if k == "kurzschrift_rahmen" {
            rahmen_nr_verschieben(&mut lb, kurz_a);
        }
        let mut la = liste(&a, k).unwrap_or_default();
        la.extend(lb);
        z.insert(k.into(), Value::Array(la));
    }
    if mit_spalten {
        z.insert("spalten".into(), Value::Array(spalten));
    }
    match gl {
        Some(g) => {
            z.insert("grundlinie".into(), punkte_wert(&g));
        }
        None => {
            z.shift_remove("grundlinie");
        }
    }
    let nicht_leer = |m: &Map<String, Value>| {
        m.get("notiz")
            .and_then(Value::as_str)
            .filter(|t| !t.is_empty())
            .map(str::to_owned)
    };
    if let Some(nb) = nicht_leer(&b) {
        let neu = match nicht_leer(&a) {
            Some(na) if na != nb => format!("{na} / {nb}"),
            Some(na) => na,
            None => nb,
        };
        z.insert("notiz".into(), Value::String(neu));
    }
    for (k, v) in &b {
        if !z.contains_key(k)
            && !matches!(k.as_str(), "id" | "n" | "grundlinie" | "x0" | "x1" | "feld")
        {
            z.insert(k.clone(), v.clone());
        }
    }
    let mut alt = schluessel_der_zeilen(s);
    let ka = alt[i].clone();
    let kb = alt.remove(i + 1);
    zeilen_mut(s).remove(i + 1);
    umnummerieren(
        s,
        &alt,
        |m| {
            if let (Some(ka), Some(kb)) = (ka, kb)
                && let Some(l) = m.get(&ka).cloned()
            {
                m.insert(kb, l);
            }
        },
        true,
    );
    Ok(())
}

// ---------- Lage setzen ----------

/// `x0 < x1`, mindestens [`MIN_BREITE`] breit, in [0, 1].
fn ordnen(a: f64, b: f64) -> (f64, f64) {
    let (a, b) = if a > b { (b, a) } else { (a, b) };
    if b - a >= MIN_BREITE {
        (a, b)
    } else if a + MIN_BREITE <= 1.0 {
        (a, runden(a + MIN_BREITE))
    } else {
        (runden(b - MIN_BREITE), b)
    }
}

/// Setzt die Lage der Zeile `i`: `y`, `x0`, `x1` auf 4 Stellen gerundet und auf [0, 1]
/// begrenzt (ein unveränderter Wert bleibt genau, wie er war), `x0 < x1` (vertauscht, mindestens [`MIN_BREITE`] breit); `None` entfernt das
/// Feld. Die `grundlinie` wandert um dieselbe Verschiebung mit (bei gleicher Breite auch
/// waagerecht); bei geänderter Breite wird sie auf `[x0, x1]` gekürzt (Endpunkte
/// eingeschaltet, weniger als 2 Punkte → weg). `spalten` innerhalb von `[x0, x1]` bleiben,
/// außerhalb werden `null`.
pub fn lage_setzen(s: &mut Seite, i: usize, neu: Lage) {
    let Some(z) = s.zeile(i).cloned() else {
        return;
    };
    let (y_alt, x0_alt, x1_alt) = (zahl(&z, "y"), zahl(&z, "x0"), zahl(&z, "x1"));
    // Unveränderte Werte bleiben genau (nicht gerundet, nicht neu geschrieben).
    let wert = |neu: f64, alt: Option<f64>| if alt == Some(neu) { neu } else { klemmen(neu) };
    let y = wert(neu.y, y_alt);
    let (x0, x1) = match (
        neu.x0.map(|v| wert(v, x0_alt)),
        neu.x1.map(|v| wert(v, x1_alt)),
    ) {
        (Some(a), Some(b)) => {
            let (a, b) = ordnen(a, b);
            (Some(a), Some(b))
        }
        andere => andere,
    };
    let zm = s.zeile_mut(i).expect("Zeile i gibt es");
    if y_alt != Some(y) {
        setzen_nach(zm, "y", zahlen(y), &["n"]);
    }
    match x0 {
        Some(v) if x0_alt == Some(v) => {}
        Some(v) => setzen_nach(zm, "x0", zahlen(v), &["n", "y"]),
        None => {
            zm.shift_remove("x0");
        }
    }
    match x1 {
        Some(v) if x1_alt == Some(v) => {}
        Some(v) => setzen_nach(zm, "x1", zahlen(v), &["n", "y", "x0"]),
        None => {
            zm.shift_remove("x1");
        }
    }
    if let Some(gl) = punkte(&z).filter(|g| !g.is_empty()) {
        let dy = y_alt.map_or(0.0, |ya| y - ya);
        let dx = match (x0_alt, x1_alt, x0, x1) {
            (Some(a0), Some(a1), Some(n0), Some(n1)) => {
                (((a1 - a0) - (n1 - n0)).abs() < 1e-6).then_some(n0 - a0)
            }
            (a0, a1, n0, n1) if a0 == n0 && a1 == n1 => Some(0.0),
            _ => None,
        };
        let neu_gl: Vec<[f64; 2]> = match dx {
            Some(dx) => gl.iter().map(|p| [p[0] + dx, p[1] + dy]).collect(),
            None => {
                let gl: Vec<[f64; 2]> = gl.iter().map(|p| [p[0], p[1] + dy]).collect();
                gl_ausschnitt(&gl, x0.unwrap_or(0.0), x1.unwrap_or(1.0))
            }
        };
        if neu_gl.len() >= 2 {
            zm.insert("grundlinie".into(), punkte_wert(&neu_gl));
        } else {
            zm.shift_remove("grundlinie");
        }
    }
    if let Some(sp) = zm.get_mut("spalten").and_then(Value::as_array_mut) {
        let (a, b) = (x0.unwrap_or(0.0), x1.unwrap_or(1.0));
        for v in sp.iter_mut() {
            if v.as_f64().is_some_and(|w| w < a - 1e-9 || w > b + 1e-9) {
                *v = Value::Null;
            }
        }
    }
}
