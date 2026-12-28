//! Seitenübergreifende Funktionen: Suche, gleiche Stellen, Ersetzen in gewählten Zeilen
//! (`werkzeuge/sammel.py`).

use crate::auszeichnung::{lage_in_zeile, schlicht};
use crate::datei::{SeitenFehler, seite_lesen};
use crate::ids::{eintrag_ids_vergeben, neue_id};
use crate::kurzschrift::{ist_kurz_u, kurz_eintraege, verdeckte_bereiche};
use crate::ort::Projekt;
use crate::seite::Seite;
use crate::speichern::{SpeicherFehler, speichern, ziel_pruefen};
use crate::unsicher::{abgleichen, ersetzen_in_eintraegen, nummer};
use regex::Regex;
use serde_json::{Map, Value};
use std::path::Component;
use std::sync::LazyLock;
use std::time::Duration;

static STELLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[\?[^\]]*\]").unwrap());

/// Eine Zeile, in der der Suchtext vorkommt.
#[derive(Debug, Clone, PartialEq)]
pub struct Treffer {
    pub pfad: String,
    pub bild: String,
    pub n: i64,
    pub text: String,
    pub y: Option<f64>,
    pub x: Option<f64>,
    pub geprueft: bool,
    /// (k, stelle, lesarten)
    pub unsicher: Vec<(usize, String, Vec<String>)>,
}

/// Eine unsichere Stelle mit gleichem Text oder gleichem Zeichen.
#[derive(Debug, Clone, PartialEq)]
pub struct Fundstelle {
    pub pfad: String,
    pub bild: String,
    pub n: i64,
    pub k: usize,
    pub y: Option<f64>,
    pub x: Option<f64>,
    pub kasten: Option<[f64; 4]>,
    pub stelle: String,
    pub lesarten: Vec<String>,
    pub zeichen: Option<String>,
    pub grund: Option<String>,
    pub gleich: bool,
    pub text: String,
    pub geprueft: bool,
}

/// Wahrheitswert wie Pythons `bool(...)` für JSON-Werte.
fn wahr(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0),
        Some(Value::String(t)) => !t.is_empty(),
        Some(Value::Array(l)) => !l.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
    }
}

fn text_feld<'a>(m: &'a Map<String, Value>, k: &str) -> Option<&'a str> {
    m.get(k).and_then(Value::as_str)
}

fn lesarten_von(u: &Map<String, Value>) -> Vec<String> {
    u.get("lesarten")
        .and_then(Value::as_array)
        .map(|l| {
            l.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

fn kasten_von(u: &Map<String, Value>) -> Option<[f64; 4]> {
    let l = u.get("kasten")?.as_array()?;
    if l.len() != 4 {
        return None;
    }
    Some([
        l[0].as_f64()?,
        l[1].as_f64()?,
        l[2].as_f64()?,
        l[3].as_f64()?,
    ])
}

/// Alle Zeilen einer Seite, die Objekte mit ganzzahligem `n` sind (andere übersprungen;
/// Python bräche bei fehlendem `n` mit `KeyError` ab). `n` wird über [`nummer`] gelesen,
/// also ist `1.0` gleich `1`; ein Bruch wie `1.5` zählt nicht.
fn zeilen_mit_n(s: &Seite) -> impl Iterator<Item = (i64, &Map<String, Value>)> {
    (0..s.zeilen_anzahl()).filter_map(|i| {
        let z = s.zeile(i)?;
        let n = nummer(z)?;
        (n.fract() == 0.0 && n.abs() < 9.0e15).then_some((n as i64, z))
    })
}

fn unsichere(z: &Map<String, Value>) -> impl Iterator<Item = (usize, &Map<String, Value>)> {
    z.get("unsicher")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(k, u)| Some((k, u.as_object()?)))
}

/// Volltextsuche (`sammel.suche`, `sammel.py:52-73`): `q` wird wie der Text mit
/// [`schlicht`] vereinfacht; eine Zeile trifft, wenn `q` im schlichten Text oder im
/// kleingeschriebenen Rohtext steht. `x` ist die Lage der Fundstelle im Rohtext
/// (`None`, wenn nur der schlichte Text trifft). Nach dem Treffer, der `grenze`
/// erreicht, ist Schluss (wie Python, also bei 0 noch ein Treffer). Die Reihenfolge ist
/// die von `bestand`; nicht lesbare Seiten fehlen dort schon (der Aufrufer meldet sie).
pub fn suche(bestand: &[(String, Seite)], q: &str, grenze: usize) -> Vec<Treffer> {
    suche_mit(bestand, q, grenze, false)
}

/// Wie [`suche`], aber Kurzschrift liest nur ein Mensch (Ruling R82): Jede
/// Kurzschrift-Stelle der Maschine (`[?…]` mit Kurzschrift-Eintrag in `unsicher`) und
/// jeder Platzhalter `⟨?⟩` ist vor dem Suchen durch `∿` ersetzt. Ein Suchtext, der nur
/// dort stünde, trifft also nicht; `text` zeigt die Stellen als `∿`, und ihre Einträge
/// in `unsicher` haben `stelle` `∿` und keine Lesarten. `x` zählt weiter im echten Text.
pub fn suche_ohne_kurzschrift(bestand: &[(String, Seite)], q: &str, grenze: usize) -> Vec<Treffer> {
    suche_mit(bestand, q, grenze, true)
}

/// Text der Zeile mit Kurzschrift-Stellen als `∿` und die Stücke (Anfang im neuen Text,
/// Anfang im echten Text), um Stellen zurückzurechnen.
fn ohne_kurzschrift(z: &Map<String, Value>, roh: &str) -> (String, Vec<(usize, usize)>) {
    let mut aus = String::with_capacity(roh.len());
    let mut stuecke = vec![(0, 0)];
    let mut bis = 0;
    // R94: Kurzschrift-Stellen `[?…]` (gezählt wie `zerlegen`) und jedes `⟨?⟩`.
    let bereiche = verdeckte_bereiche(z);
    for (start, ende) in bereiche {
        if start < bis {
            continue;
        }
        aus.push_str(&roh[bis..start]);
        aus.push('∿');
        bis = ende;
        stuecke.push((aus.len(), bis));
    }
    aus.push_str(&roh[bis..]);
    (aus, stuecke)
}

fn suche_mit(bestand: &[(String, Seite)], q: &str, grenze: usize, verdecken: bool) -> Vec<Treffer> {
    let q = schlicht(q);
    if q.is_empty() {
        return Vec::new();
    }
    let mut aus = Vec::new();
    for (rel, s) in bestand {
        let doc = s.doc();
        for (n, z) in zeilen_mit_n(s) {
            let echt = text_feld(z, "text").unwrap_or("");
            let (roh, stuecke) = if verdecken {
                ohne_kurzschrift(z, echt)
            } else {
                (echt.to_owned(), vec![(0, 0)])
            };
            // R94: ein Eintrag, der zu einer Kurzschrift-Stelle gehört (auch nur über
            // den Text oder im Zweifel), zeigt weder `stelle` noch Lesarten.
            let kurz_liste = kurz_eintraege(z);
            let kurz_eintrag = |k: usize, u: &Map<String, Value>| ist_kurz_u(u) || kurz_liste[k];
            let klein = roh.to_lowercase();
            if !(schlicht(&roh).contains(&q) || klein.contains(&q)) {
                continue;
            }
            // Python zählt Zeichen im kleingeschriebenen Text; `lage_in_zeile` will
            // Bytes im Rohtext: über die Zeichenstelle umrechnen (und aus dem Text mit
            // `∿` zurück in den echten).
            let x = klein.find(&q).and_then(|b| {
                let c = klein[..b].chars().count();
                let pos = match roh.char_indices().nth(c) {
                    Some((i, _)) => i,
                    None => roh.len() + (c - roh.chars().count()),
                };
                let (von, echt_von) = stuecke
                    .iter()
                    .rev()
                    .find(|(v, _)| *v <= pos)
                    .copied()
                    .unwrap_or((0, 0));
                lage_in_zeile(z, echt_von + (pos - von))
            });
            aus.push(Treffer {
                pfad: rel.clone(),
                bild: text_feld(doc, "bild").unwrap_or("").to_owned(),
                n,
                text: roh,
                y: z.get("y").and_then(Value::as_f64),
                x,
                geprueft: wahr(doc.get("geprueft")),
                unsicher: unsichere(z)
                    .map(|(k, u)| {
                        if verdecken && kurz_eintrag(k, u) {
                            (k, "∿".to_owned(), Vec::new())
                        } else {
                            (
                                k,
                                text_feld(u, "stelle").unwrap_or("").to_owned(),
                                lesarten_von(u),
                            )
                        }
                    })
                    .collect(),
            });
            if aus.len() >= grenze {
                return aus;
            }
        }
    }
    aus
}

/// Offene Stellen mit gleichem Text (`stelle`) oder gleichem Glossarzeichen
/// (`sammel.vorkommen`, `sammel.py:76-102`, nur der Teil „offen“). Leere Angaben zählen
/// nicht. Wie Python wird erst nach einer ganzen Seite abgebrochen und dann auf
/// `grenze` gekürzt.
pub fn vorkommen(
    bestand: &[(String, Seite)],
    stelle: Option<&str>,
    zeichen: Option<&str>,
    grenze: usize,
) -> Vec<Fundstelle> {
    let stelle = stelle.filter(|t| !t.is_empty());
    let zeichen = zeichen.filter(|t| !t.is_empty());
    let mut offen = Vec::new();
    for (rel, s) in bestand {
        let doc = s.doc();
        for (n, z) in zeilen_mit_n(s) {
            for (k, u) in unsichere(z) {
                let gleich = stelle.is_some() && text_feld(u, "stelle") == stelle;
                let zeichen_gleich = zeichen.is_some() && text_feld(u, "zeichen") == zeichen;
                if gleich || zeichen_gleich {
                    offen.push(Fundstelle {
                        pfad: rel.clone(),
                        bild: text_feld(doc, "bild").unwrap_or("").to_owned(),
                        n,
                        k,
                        y: z.get("y").and_then(Value::as_f64),
                        x: u.get("x").and_then(Value::as_f64),
                        kasten: kasten_von(u),
                        stelle: text_feld(u, "stelle").unwrap_or("").to_owned(),
                        lesarten: lesarten_von(u),
                        zeichen: text_feld(u, "zeichen").map(str::to_owned),
                        grund: text_feld(u, "grund").map(str::to_owned),
                        gleich,
                        text: text_feld(z, "text").unwrap_or("").to_owned(),
                        geprueft: wahr(doc.get("geprueft")),
                    });
                }
            }
        }
        if offen.len() > grenze {
            break;
        }
    }
    offen.truncate(grenze);
    offen
}

/// Ersetzt `alt` durch `neu` in den Zeilen mit den Nummern `nummern` (`sammel.ersetzen`
/// je Seite, `sammel.py:225-243`) und gibt die Zahl der Ersetzungen zurück. Leeres `alt`
/// ändert nichts (Python meldet dort „leerer Suchtext“). Auch die Personenfelder der
/// Einträge dieser Zeilen ändern sich ([`crate::unsicher::personen_ersetzen`]).
///
/// Die `unsicher`-Liste wird wie in Python angepasst (`stelle` mit `alt` umbenennen,
/// Einträge ohne passende `[?…]` entfernen). **Bewusste Abweichung (Ruling R28):**
/// danach läuft [`abgleichen`] auf jeder geänderten Zeile. Python lässt `unsicher`
/// sonst außer Tritt, wenn eine Ersetzung `[?…]` neu anlegt oder aufhebt; hier entsteht
/// dafür ein Eintrag, und bestehende Einträge behalten alle Felder.
pub fn ersetzen_in_zeilen(s: &mut Seite, nummern: &[i64], alt: &str, neu: &str) -> u32 {
    if alt.is_empty() {
        return 0;
    }
    let mut zahl = 0u32;
    for i in 0..s.zeilen_anzahl() {
        let Some(z) = s.zeile_mut(i) else { continue };
        // `n` wie in `unsicher`: 1 und 1.0 sind dieselbe Zeile
        let Some(n) = nummer(z) else {
            continue;
        };
        let Some(text) = z.get("text").and_then(Value::as_str) else {
            continue;
        };
        if !nummern.iter().any(|&m| m as f64 == n) || !text.contains(alt) {
            continue;
        }
        zahl += text.matches(alt).count() as u32;
        let neuer = text.replace(alt, neu);
        z.insert("text".into(), Value::String(neuer.clone()));
        let stellen: Vec<&str> = STELLE.find_iter(&neuer).map(|m| m.as_str()).collect();
        if let Some(Value::Array(l)) = z.get_mut("unsicher") {
            for u in l.iter_mut() {
                if let Some(Value::String(t)) = u.get_mut("stelle")
                    && t.contains(alt)
                {
                    *t = t.replace(alt, neu);
                }
            }
            l.retain(|u| {
                u.get("stelle")
                    .and_then(Value::as_str)
                    .is_some_and(|t| stellen.contains(&t))
            });
        }
        abgleichen(z);
        ersetzen_in_eintraegen(s, n, alt, neu, neu);
    }
    zahl
}

/// Fehler von [`seite_aendern`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SeiteAendernFehler {
    #[error(transparent)]
    Lesen(SeitenFehler),
    #[error(transparent)]
    Speichern(SpeicherFehler),
}

/// Liest die Seite frisch (mit Frist, nie im Oberflächen-Thread aufrufen), wendet
/// `aendern` an und speichert nur, wenn es mehr als 0 Änderungen meldet. Gespeichert wird
/// mit dem `stand` der gelesenen Bytes als `erwartet`; ändert jemand die Datei
/// dazwischen, kommt `Speichern(Konflikt)` und nichts wird geschrieben. Ergebnis ist
/// die Zahl der Änderungen und der `stand` der Datei (neu nach dem Speichern, sonst der
/// gelesene; bei 0 wird nie geschrieben).
///
/// Abweichung von `_seite_aendern` (`sammel.py:137-145`): Python liest den `stand` erst
/// nach der Änderung (`stand(p)` als Argument von `speichern`), schützt also nicht
/// gegen Änderungen während des Änderns; hier gilt der `stand` vom Lesen.
pub fn seite_aendern(
    p: &Projekt,
    rel: &str,
    frist: Duration,
    zeit: &str,
    aendern: &mut dyn FnMut(&mut Seite) -> u32,
) -> Result<(u32, String), SeiteAendernFehler> {
    // Pfad prüfen, bevor etwas gelesen wird: kein absoluter Pfad, kein `..`, und
    // dieselbe Prüfung wie in `speichern` (Pfad innerhalb, eine Abschrift des Projekts).
    let ungueltig = std::path::Path::new(rel).components().any(|c| {
        matches!(
            c,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        )
    }) || rel.contains('\\') && rel.split('\\').any(|t| t == "..");
    if ungueltig {
        return Err(SeiteAendernFehler::Speichern(
            SpeicherFehler::KeinSeitenpfad(tr!("Pfad außerhalb", "Path outside").into()),
        ));
    }
    ziel_pruefen(p, rel).map_err(SeiteAendernFehler::Speichern)?;
    let (mut seite, stand) =
        seite_lesen(&p.daten.join(rel), frist).map_err(SeiteAendernFehler::Lesen)?;
    let zahl = aendern(&mut seite);
    if zahl == 0 {
        return Ok((0, stand));
    }
    let neu =
        speichern(p, rel, &seite, Some(&stand), zeit).map_err(SeiteAendernFehler::Speichern)?;
    Ok((zahl, neu))
}

/// Gibt den Einträgen der Seite `rel` fehlende ids und speichert sie, sonst nichts: Text, Stand
/// und Bearbeitungsdatum bleiben. Wahr, wenn geschrieben wurde. Liest und schreibt Dateien wie
/// [`seite_aendern`].
pub fn eintrag_ids_sichern(
    p: &Projekt,
    rel: &str,
    frist: Duration,
    zeit: &str,
) -> Result<bool, SeiteAendernFehler> {
    let (zahl, _) = seite_aendern(p, rel, frist, zeit, &mut |s| {
        eintrag_ids_vergeben(s, &mut |praefix| neue_id(praefix)) as u32
    })?;
    Ok(zahl > 0)
}
