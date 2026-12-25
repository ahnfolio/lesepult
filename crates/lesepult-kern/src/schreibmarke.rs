//! Schreibmarke über Zeilen und Felder (Task 25f, Entwurf „Spiegelseite und Textfelder“:
//! „Bearbeiten wie in einem Textprogramm“, „Zeilen per Tastatur“, „Diktat“).
//!
//! Das Bearbeitungsmodell der Spiegelseite ohne Oberfläche: eine [`Marke`] läuft durch die
//! Zeilen in Lesereihenfolge (= Reihenfolge von `zeilen`: Felder nacheinander, im Feld oben
//! nach unten), Enter/⌫/Entf an den Zeilenrändern, Auswahl über mehrere Zeilen,
//! Kopieren/Ausschneiden/Einfügen. Der Editor-Baustein der App (25g/25h) ruft diese
//! Funktionen auf; Lage nach `x` (↑/↓) ist seine Sache.
//!
//! **Stellen:** [`Marke::pos`] zählt **Modellzeichen** des
//! [`Zeilenmodell::klartext`] der Zeile (`∿`, `○`, `\t` je eins). Zeilen, die das Modell
//! nicht darstellen kann (sie stehen in der App im Quelltext), zählen rohe Zeichen; die
//! Marke läuft über sie, Zeilen-Aktionen ohne Modell (Teilen, Zusammenführen) gehen,
//! Änderungen am Text darin nicht (`None`).
//!
//! **Nie halb:** Jede Funktion, die die Seite ändert, arbeitet auf einer Kopie und
//! übernimmt sie nur ganz; lehnt das Modell ab (Auszeichnung ginge verloren) oder geht ein
//! Schritt nicht, bleibt die Seite unverändert und das Ergebnis ist `None`. Text ändert
//! sich nur über das Zeilenmodell und [`feld_uebernehmen`], so folgen `unsicher` und
//! `aufgeloest` ihren Stellen. Zeilen entstehen, teilen und verbinden sich über
//! `zeilen_bearbeiten` (Nummerierung und Verweise ziehen dort mit). Seitenstand und
//! `bearbeitet` setzt der Aufrufer.
//!
//! **Wortpaare:** Was Wörter ändert, gibt eine [`Bearbeitung`] zurück: [`einfuegen`] und
//! [`auswahl_loeschen`] melden je geänderter Zeile das Paar aus [`feld_uebernehmen`]
//! (`zeile` = Index nach der Bearbeitung). Der Aufrufer reicht sie an
//! `nach_wortaenderung` der eingeschalteten Zusätze weiter (wie der Zeileneditor; die
//! Einträge ziehen so die Personen nach). [`enter`], [`ruecktaste_am_anfang`] und
//! [`entf_am_ende`] ändern keine Wörter: Teilen verteilt den Text nur, Verbinden setzt ein
//! `\t` dazwischen oder hängt eine leere Zeile an. Ganz markierte Zeilen, die
//! [`auswahl_loeschen`] entfernt, und das Zusammenfügen von Wortresten an der Fuge melden
//! kein Paar (dort gibt es kein altes Wort einer Zeile).

use serde_json::{Map, Value};
use std::ops::Range;

use crate::felder::{felder, zuordnung};
use crate::kurzschrift::klammern;
use crate::seite::Seite;
use crate::unsicher::{feld_uebernehmen, nach_bearbeitung, zeilenmodell_lesen};
use crate::zeilen_bearbeiten::{
    Lage, lage, setzen_nach, zeile_einfuegen, zeile_loeschen, zeile_teilen, zeilen_zusammenfuehren,
    zeilenhoehe,
};
use crate::zeilenmodell::{Teilstelle, Zeilenmodell};

/// Stelle der Schreibmarke: Zeile (Index in `zeilen`) und Modellzeichen davor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Hash)]
pub struct Marke {
    pub zeile: usize,
    pub pos: usize,
}

/// Ergebnis einer Bearbeitung, die Text schreibt ([`einfuegen`], [`auswahl_loeschen`]).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Bearbeitung {
    /// Die Marke danach.
    pub marke: Marke,
    /// Geänderte Wortpaare `(zeile, alt, neu)` je geänderter Zeile, in Reihenfolge.
    pub woerter: Vec<(usize, String, String)>,
}

/// Markierter Bereich: vom `anker` (wo das Markieren begann) zur `marke`; beide
/// Richtungen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct Auswahl {
    pub anker: Marke,
    pub marke: Marke,
}

// ---------- Lesen ----------

fn text_von(z: &Map<String, Value>) -> &str {
    z.get("text").and_then(Value::as_str).unwrap_or("")
}

fn text(s: &Seite, i: usize) -> &str {
    s.zeile(i).map_or("", text_von)
}

/// Zeilenmodell mit den Vermerken der Seite; `None` für Quelltext-Zeilen.
fn modell(s: &Seite, i: usize) -> Option<Zeilenmodell> {
    zeilenmodell_lesen(s.zeile(i)?).ok()
}

/// Leer im Sinne der Schreibmarke: höchstens Leerzeichen (kein `\t`, keine Spalte).
fn leer_text(t: &str) -> bool {
    t.chars().all(|c| c.is_whitespace() && c != '\t')
}

/// Länge der Zeile `i` in Modellzeichen (Quelltext-Zeile: rohe Zeichen; fehlt: 0).
pub fn zeilen_laenge(s: &Seite, i: usize) -> usize {
    match modell(s, i) {
        Some(m) => m.len(),
        None => text(s, i).chars().count(),
    }
}

/// Marke auf die Seite geklemmt; `None` auf einer Seite ohne Zeilen.
fn klemmen(s: &Seite, m: Marke) -> Option<Marke> {
    let n = s.zeilen_anzahl();
    let zeile = m.zeile.min(n.checked_sub(1)?);
    Some(Marke {
        zeile,
        pos: m.pos.min(zeilen_laenge(s, zeile)),
    })
}

/// Anfang und Ende einer Auswahl, geklemmt und geordnet.
fn geordnet(s: &Seite, a: &Auswahl) -> Option<(Marke, Marke)> {
    let (x, y) = (klemmen(s, a.anker)?, klemmen(s, a.marke)?);
    Some((x.min(y), x.max(y)))
}

/// Byte-Stelle im Text (mit Auszeichnung) vor dem Modellzeichen `pos`.
fn text_byte(s: &Seite, i: usize, pos: usize) -> usize {
    match modell(s, i) {
        Some(m) => m.index_zu_text_byte(pos),
        None => {
            let t = text(s, i);
            t.char_indices().nth(pos).map_or(t.len(), |(b, _)| b)
        }
    }
}

// ---------- Bewegen ----------

/// Ein Zeichen weiter; am Zeilenende an den Anfang der nächsten Zeile der Lesereihenfolge
/// (auch ins nächste Feld). Am Ende der Seite bleibt sie.
pub fn naechste(s: &Seite, m: Marke) -> Marke {
    let Some(m) = klemmen(s, m) else {
        return Marke::default();
    };
    if m.pos < zeilen_laenge(s, m.zeile) {
        Marke {
            pos: m.pos + 1,
            ..m
        }
    } else if m.zeile + 1 < s.zeilen_anzahl() {
        Marke {
            zeile: m.zeile + 1,
            pos: 0,
        }
    } else {
        m
    }
}

/// Ein Zeichen zurück; am Zeilenanfang ans Ende der vorigen Zeile der Lesereihenfolge.
pub fn vorige(s: &Seite, m: Marke) -> Marke {
    let Some(m) = klemmen(s, m) else {
        return Marke::default();
    };
    if m.pos > 0 {
        Marke {
            pos: m.pos - 1,
            ..m
        }
    } else if m.zeile > 0 {
        Marke {
            zeile: m.zeile - 1,
            pos: zeilen_laenge(s, m.zeile - 1),
        }
    } else {
        m
    }
}

// ---------- Zeilen per Tastatur ----------

/// `feld` und `seite_teil` der neuen Zeile `j` wie bei Zeile `quelle`.
fn feld_wie(s: &mut Seite, j: usize, quelle: usize) {
    let Some(q) = s.zeile(quelle).cloned() else {
        return;
    };
    let Some(z) = s.zeile_mut(j) else {
        return;
    };
    for (k, nach) in [
        ("feld", &["n", "y", "x0", "x1", "grundlinie", "spalten"][..]),
        (
            "seite_teil",
            &["n", "y", "x0", "x1", "grundlinie", "spalten", "feld"][..],
        ),
    ] {
        match q.get(k) {
            Some(v) => setzen_nach(z, k, v.clone(), nach),
            None => {
                z.shift_remove(k);
            }
        }
    }
}

/// Lage einer neuen Zeile `d` (Zeilenabstand, ±) neben Zeile `i`: gleiche `x0`/`x1`.
/// Ohne jede Höhe der Zeile `None` (dann wählt `zeile_einfuegen`).
fn lage_neben(s: &Seite, i: usize, d: f64) -> Option<Lage> {
    let z = s.zeile(i)?;
    if !z.contains_key("y") && !z.contains_key("grundlinie") {
        return None;
    }
    let l = lage(s, i);
    Some(Lage { y: l.y + d, ..l })
}

/// Zeile 1 einer leeren Seite, im ersten Feld (oben, über die Breite des Feldes).
fn erste_zeile(s: &mut Seite) -> Marke {
    let liste = s
        .doc()
        .get("felder")
        .and_then(Value::as_array)
        .is_some_and(|l| !l.is_empty());
    let erstes = felder(s).into_iter().next();
    let lage_neu = erstes.as_ref().filter(|_| liste).map(|f| {
        let k = f.kasten;
        Lage {
            y: (k[1] + zeilenhoehe(s) / 2.0).min(k[3]),
            x0: Some(k[0]),
            x1: Some(k[2]),
        }
    });
    let j = zeile_einfuegen(s, None, lage_neu);
    if let (true, Some(id)) = (liste, erstes.and_then(|f| f.id))
        && let Some(z) = s.zeile_mut(j)
    {
        setzen_nach(z, "feld", Value::String(id), &["n", "y", "x0", "x1"]);
    }
    Marke { zeile: j, pos: 0 }
}

/// Enter an der Marke.
///
/// * **Am Zeilenende:** Ist die nächste Zeile **im selben Feld** leer (erkannte, noch leere
///   Zeilen), springt die Marke an ihren Anfang, die Seite bleibt. Sonst kommt darunter
///   eine neue leere Zeile (`zeile_einfuegen`, Lage `y +` Zeilenabstand, `x0`/`x1`,
///   `feld` und `seite_teil` wie die Zeile), auch am Ende des Feldes: ins nächste Feld
///   geht es nur mit Pfeiltasten oder Weiterschreiben.
/// * **Mitten in der Zeile** (R69): geteilt wird durch das Zeilenmodell
///   ([`Zeilenmodell::teilstelle`]): reine Formate (`_…_`, `[^…^]`, `[-…-]` …) schließen
///   links und öffnen rechts neu; eine Stelle `[?…]`, ein `⟨…⟩` oder `[alt→neu]` wird nie
///   geteilt, die Teilung liegt dann vor ihr. Leerzeichen und `\t` an der Schnittstelle
///   fallen wie in 25a weg. Lage, `spalten`, `grundlinie`, `unsicher`, `aufgeloest` und
///   `kurzschrift_rahmen` verteilt `zeile_teilen` (ohne `x`); die neue Zeile nennt
///   dasselbe `feld`. Die Marke kommt aus der tatsächlichen Teilung: dieselbe Textstelle
///   in der neuen Zeile (`pos −` Anfang des rechten Teils, mindestens 0), so schreibt ein
///   Einfügen genau dort weiter.
/// * **Bliebe links nichts** (Anfang der Zeile, nur Leerraum oder eine Stelle davor):
///   eine leere Zeile davor (Lage `y −` Zeilenabstand), die Zeile bleibt ganz, die Marke
///   an derselben Textstelle.
/// * **Leere Seite:** legt Zeile 1 im ersten Feld an.
///
/// Quelltext-Zeilen werden roh mit `zeile_teilen` geteilt (Marke ebenso aus der Teilung).
pub fn enter(s: &mut Seite, m: Marke) -> Marke {
    enter_mit(s, m).0
}

/// [`enter`] und der Index der dabei eingefügten Zeile (`None`: nur gesprungen).
fn enter_mit(s: &mut Seite, m: Marke) -> (Marke, Option<usize>) {
    let Some(m) = klemmen(s, m) else {
        let neu = erste_zeile(s);
        return (neu, Some(neu.zeile));
    };
    let i = m.zeile;
    if m.pos >= zeilen_laenge(s, i) {
        let zuo = zuordnung(s);
        if i + 1 < zuo.len() && zuo[i + 1] == zuo[i] && leer_text(text(s, i + 1)) {
            let sprung = Marke {
                zeile: i + 1,
                pos: 0,
            };
            return (sprung, None);
        }
        let lage_neu = lage_neben(s, i, zeilenhoehe(s));
        let j = zeile_einfuegen(s, Some(i), lage_neu);
        feld_wie(s, j, i);
        return (Marke { zeile: j, pos: 0 }, Some(j));
    }
    let Some(modell) = modell(s, i) else {
        return roh_teilen(s, m);
    };
    let ts = modell.teilstelle(m.pos);
    let k: Vec<char> = modell.klartext().chars().collect();
    let rand = |c: char| c == ' ' || c == '\t';
    let mut links = ts.pos;
    while links > 0 && rand(k[links - 1]) {
        links -= 1;
    }
    let mut rechts = ts.pos;
    while rechts < k.len() && rand(k[rechts]) {
        rechts += 1;
    }
    if links > 0
        && let Some(j) = modell_teilen(s, i, &modell, &ts, links, rechts)
    {
        let neu = Marke {
            zeile: j,
            pos: m.pos.saturating_sub(rechts),
        };
        return (neu, Some(j));
    }
    davor(s, m)
}

/// Leere Zeile vor der Zeile der Marke (Lage `y −` Zeilenabstand, `feld` und `seite_teil`
/// wie sie); die Marke bleibt an ihrer Textstelle. Gibt auch den Index der neuen Zeile.
fn davor(s: &mut Seite, m: Marke) -> (Marke, Option<usize>) {
    let i = m.zeile;
    let lage_neu = lage_neben(s, i, -zeilenhoehe(s));
    let j = zeile_einfuegen(s, i.checked_sub(1), lage_neu);
    feld_wie(s, j, j + 1);
    let neu = Marke {
        zeile: j + 1,
        pos: m.pos,
    };
    (neu, Some(j))
}

/// Zeile `i` durch das Modell teilen: links Modellzeichen `0..links`, rechts
/// `rechts..`; Lage und Listen von `zeile_teilen`, an der Byte-Stelle der Teilung in der
/// Auszeichnung ohne die überreichenden Formate (dort teilt es genau so). Danach stehen
/// die Texte des Modells in beiden Zeilen, `unsicher` über [`nach_bearbeitung`] stimmig
/// (die Stellen selbst ändern sich nicht). Gibt die neue Zeile zurück; `None` (nichts
/// geändert), wenn das Modell ablehnt.
fn modell_teilen(
    s: &mut Seite,
    i: usize,
    modell: &Zeilenmodell,
    ts: &Teilstelle,
    links: usize,
    rechts: usize,
) -> Option<usize> {
    let n = modell.len();
    let mut a = modell.clone();
    if links < n && !a.loeschen(links, n) {
        return None;
    }
    let mut b = modell.clone();
    if rechts > 0 && !b.loeschen(0, rechts) {
        return None;
    }
    let mut t = s.clone();
    t.zeile_mut(i)?
        .insert("text".into(), Value::String(ts.ohne_formate.clone()));
    let j = zeile_teilen(&mut t, i, ts.byte, None);
    if j != i + 1 {
        return None;
    }
    feld_wie(&mut t, j, i);
    for (zi, teil) in [(i, &a), (j, &b)] {
        let z = t.zeile_mut(zi)?;
        z.insert("text".into(), Value::String(teil.zu_auszeichnung()));
        let gelesen = zeilenmodell_lesen(z).ok()?;
        nach_bearbeitung(z, &gelesen);
    }
    *s = t;
    Some(j)
}

/// Quelltext-Zeile roh teilen; die Marke aus der Teilung (der rechte Teil ist ein Ende des
/// alten Texts).
fn roh_teilen(s: &mut Seite, m: Marke) -> (Marke, Option<usize>) {
    let i = m.zeile;
    if m.pos == 0 {
        return davor(s, m);
    }
    let alt = text(s, i).to_owned();
    let byte = text_byte(s, i, m.pos);
    let j = zeile_teilen(s, i, byte, None);
    feld_wie(s, j, i);
    let anfang = alt.len() - text(s, j).len().min(alt.len());
    let pos = alt
        .get(anfang..byte.max(anfang))
        .map_or(0, |t| t.chars().count());
    (Marke { zeile: j, pos }, Some(j))
}

/// Zeilenende (Taste und Diktat-Befehl „neue Zeile“): [`enter`] am Ende der Zeile der
/// Marke.
pub fn zeilenende(s: &mut Seite, m: Marke) -> Marke {
    let m = match klemmen(s, m) {
        Some(m) => Marke {
            pos: zeilen_laenge(s, m.zeile),
            ..m
        },
        None => m,
    };
    enter(s, m)
}

/// Lagefelder, die beim Verbinden ohne `\t` von der Zeile mit dem Text kommen (`feld` und
/// `seite_teil` sind bei beiden gleich).
const LAGE_TEXT: [&str; 5] = ["y", "x0", "x1", "grundlinie", "spalten"];

/// `spalten` einer Zeile auf ihre Tab-Teile gebracht (fehlende `null`).
fn spalten_teile(z: &Map<String, Value>) -> Vec<Value> {
    let mut sp: Vec<Value> = z
        .get("spalten")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    sp.resize(text_von(z).matches('\t').count() + 1, Value::Null);
    sp
}

/// Zeile `i` und `i + 1` verbinden (beide im selben Feld, sonst `None`).
///
/// * Beide mit Text und `mit_tab`: `zeilen_zusammenfuehren` (mit `\t`, Lage wie 25a).
/// * Sonst ohne `\t`: Texte aneinander, Wortfelder wie `zeilen_zusammenfuehren`
///   (`unsicher` usw. aneinander, Notiz, Verweise); die Lage kommt von der Zeile mit Text
///   (ist nur die zweite nicht leer, von ihr, samt ihrer `id`), sonst von der ersten
///   (`spalten` dann je Tab-Teil beider Zeilen). Ließe sich der verbundene Text nicht
///   verlustfrei lesen (`_a_` + `_b_`), `None`.
///
/// Gibt zurück, ob mit `\t` verbunden wurde. Bei `None` bleibt die Seite.
fn verbinden(s: &mut Seite, i: usize, mit_tab: bool) -> Option<bool> {
    let zuo = zuordnung(s);
    if i + 1 >= zuo.len() || zuo[i] != zuo[i + 1] {
        return None;
    }
    let a = s.zeile(i)?.clone();
    let b = s.zeile(i + 1)?.clone();
    let (ta, tb) = (text_von(&a), text_von(&b));
    let (la, lb) = (leer_text(ta), leer_text(tb));
    let mut t = s.clone();
    zeilen_zusammenfuehren(&mut t, i).ok()?;
    if mit_tab && !la && !lb {
        *s = t;
        return Some(true);
    }
    let neu = format!("{ta}{tb}");
    if let (Ok(ma), Ok(mb)) = (
        Zeilenmodell::aus_auszeichnung(ta),
        Zeilenmodell::aus_auszeichnung(tb),
    ) {
        let passt = Zeilenmodell::aus_auszeichnung(&neu).is_ok_and(|m| {
            m.klartext() == ma.klartext() + &mb.klartext()
                && m.stellen().len() == ma.stellen().len() + mb.stellen().len()
        });
        if !passt {
            return None;
        }
    }
    let von_b = la && !lb;
    let quelle = if von_b { &b } else { &a };
    let z = t.zeile_mut(i)?;
    z.insert("text".into(), Value::String(neu));
    for (j, k) in LAGE_TEXT.iter().enumerate() {
        match quelle.get(*k) {
            Some(v) => {
                let mut nach = vec!["n", "id"];
                nach.extend(&LAGE_TEXT[..j]);
                setzen_nach(z, k, v.clone(), &nach);
            }
            None => {
                z.shift_remove(*k);
            }
        }
    }
    if !la && !lb && (a.contains_key("spalten") || b.contains_key("spalten")) {
        let mut sp = spalten_teile(&a);
        sp.extend(spalten_teile(&b).into_iter().skip(1));
        setzen_nach(
            z,
            "spalten",
            Value::Array(sp),
            &["n", "id", "y", "x0", "x1", "grundlinie"],
        );
    }
    if von_b && let Some(id) = b.get("id") {
        setzen_nach(z, "id", id.clone(), &[]);
    }
    *s = t;
    Some(false)
}

/// ⌫ am Zeilenanfang: mit der vorigen Zeile verbinden, nur im selben Feld (über die
/// Feldgrenze ginge Text in einen anderen Kasten). Ist eine der beiden leer, ohne `\t` und
/// mit der Lage der anderen; sonst wie `zeilen_zusammenfuehren` mit `\t`. Die Marke steht
/// danach an der Fuge (hinter dem `\t`, vor dem Text der zweiten Zeile). `None` (nichts
/// geändert): nicht am Anfang, erste Zeile, anderes Feld, `ZeilenFehler`.
pub fn ruecktaste_am_anfang(s: &mut Seite, m: Marke) -> Option<Marke> {
    let m = klemmen(s, m)?;
    if m.pos != 0 || m.zeile == 0 {
        return None;
    }
    let i = m.zeile - 1;
    let laenge = zeilen_laenge(s, i);
    let tab = verbinden(s, i, true)?;
    Some(Marke {
        zeile: i,
        pos: laenge + usize::from(tab),
    })
}

/// Entf am Zeilenende: mit der nächsten Zeile verbinden, Regeln wie
/// [`ruecktaste_am_anfang`]; die Marke bleibt vor der Fuge.
pub fn entf_am_ende(s: &mut Seite, m: Marke) -> Option<Marke> {
    let m = klemmen(s, m)?;
    if m.pos != zeilen_laenge(s, m.zeile) {
        return None;
    }
    verbinden(s, m.zeile, true)?;
    Some(m)
}

// ---------- Auswahl und Zwischenablage ----------

/// Auszeichnung der Modellzeichen `von..bis` der Zeile `i` (Quelltext-Zeile: rohe Zeichen).
/// **Kurzschrift liest nur ein Mensch** (R94): jede Kurzschrift-Stelle `[?…]`
/// (`kurzschrift::klammern`) im Ausschnitt steht als `⟨?⟩` da, nie mit ihrem Text.
fn ausschnitt(s: &Seite, i: usize, von: usize, bis: usize) -> String {
    if von >= bis {
        return String::new();
    }
    let Some(z) = s.zeile(i) else {
        return String::new();
    };
    let kl = klammern(z);
    let Some(m) = modell(s, i) else {
        // Quelltext-Zeile: rohe Zeichen, Kurzschrift-Stellen (Byte-Bereiche) verdeckt.
        let roh = text(s, i);
        let bereiche: Vec<Range<usize>> = kl
            .iter()
            .filter(|k| k.kurz)
            .map(|k| roh[..k.start].chars().count()..roh[..k.ende].chars().count())
            .collect();
        return zeichen_verdeckt(roh, von, bis, &bereiche);
    };
    let mut k = m.clone();
    let n = k.len();
    if (bis >= n || k.loeschen(bis, n)) && (von == 0 || k.loeschen(0, von)) {
        let text = k.zu_auszeichnung();
        let stellen = k.stellen();
        let kurz = |st: &crate::zeilenmodell::Stelle| {
            st.herkunft
                .and_then(|h| kl.get(h))
                .is_some_and(|kl| kl.kurz)
        };
        if !stellen.iter().any(kurz) {
            return text;
        }
        // Die j-te Klammer des Ausschnitts ist die j-te Stelle; passt das nicht, ist jede
        // Klammer verdeckt (im Zweifel Kurzschrift).
        let mut ausschnitt = Map::new();
        ausschnitt.insert("text".into(), Value::String(text.clone()));
        let klammern_neu = klammern(&ausschnitt);
        let gleich = klammern_neu.len() == stellen.len();
        let mut aus = String::with_capacity(text.len());
        let mut ab = 0;
        for (j, b) in klammern_neu.iter().enumerate() {
            // `[?⟨?⟩]` trägt keine Lesung: es bleibt (mit seinem Eintrag beim Einfügen).
            if b.stelle != "[?⟨?⟩]" && (!gleich || kurz(&stellen[j])) {
                aus.push_str(&text[ab..b.start]);
                aus.push_str("⟨?⟩");
                ab = b.ende;
            }
        }
        aus.push_str(&text[ab..]);
        aus
    } else {
        let bereiche: Vec<Range<usize>> = m
            .stellen()
            .into_iter()
            .filter(|st| st.herkunft.and_then(|h| kl.get(h)).is_some_and(|k| k.kurz))
            .map(|st| st.bereich)
            .collect();
        zeichen_verdeckt(&m.klartext(), von, bis, &bereiche)
    }
}

/// Zeichen `von..bis` von `text`; was in einem der Zeichen-`bereiche` liegt, steht einmal
/// als `⟨?⟩` da.
fn zeichen_verdeckt(text: &str, von: usize, bis: usize, bereiche: &[Range<usize>]) -> String {
    let mut aus = String::new();
    let mut in_bereich: Option<usize> = None;
    for (j, c) in text.chars().enumerate().skip(von).take(bis - von) {
        match bereiche.iter().position(|r| r.contains(&j)) {
            Some(b) => {
                if in_bereich != Some(b) {
                    aus.push_str("⟨?⟩");
                }
                in_bereich = Some(b);
            }
            None => {
                in_bereich = None;
                aus.push(c);
            }
        }
    }
    aus
}

/// Der markierte Text für die Zwischenablage: Auszeichnung (unterstrichen bleibt `_…_`,
/// `∿` bleibt `⟨?⟩`, jede Kurzschrift-Stelle `[?…]` wird `⟨?⟩`, R94), Zeilen mit `\n`
/// getrennt. Leere Auswahl: leer.
pub fn auswahl_text(s: &Seite, a: &Auswahl) -> String {
    let Some((v, b)) = geordnet(s, a) else {
        return String::new();
    };
    if v == b {
        return String::new();
    }
    (v.zeile..=b.zeile)
        .map(|i| {
            let von = if i == v.zeile { v.pos } else { 0 };
            let bis = if i == b.zeile {
                b.pos
            } else {
                zeilen_laenge(s, i)
            };
            ausschnitt(s, i, von, bis)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Modellzeichen `von..bis` der Zeile `i` löschen (`∿`, `○`, `\t` nur ganz), über
/// [`feld_uebernehmen`]; gibt dessen Wortpaar zurück. Nichts zu löschen: `Some(None)`.
fn loeschen_in(s: &mut Seite, i: usize, von: usize, bis: usize) -> Option<Wortpaar> {
    if von >= bis {
        return Some(None);
    }
    let vorher = text(s, i).to_owned();
    let mut m = modell(s, i)?;
    if !m.loeschen(von, bis) {
        return None;
    }
    Some(feld_uebernehmen(s, i, &vorher, &m).ok()?.woerter)
}

/// Wortpaar aus [`feld_uebernehmen`].
type Wortpaar = Option<(String, String)>;

/// Wortpaare `(zeile, alt, neu)` sammeln.
fn sammeln(woerter: &mut Vec<(usize, String, String)>, zeile: usize, paar: Wortpaar) {
    if let Some((alt, neu)) = paar {
        woerter.push((zeile, alt, neu));
    }
}

/// Die Auswahl löschen; die Marke steht danach an ihrem Anfang.
///
/// In einer Zeile über das Zeilenmodell. Über mehrere Zeilen: die Anfangszeile ab der
/// Marke und die Endzeile bis zur Marke gekürzt, die Zeilen dazwischen (ganz markiert)
/// fallen, dann werden Anfangs- und Endzeile ohne `\t` verbunden (Lage der Zeile mit
/// Text, bei beiden der ersten) – aber nur im selben Feld: über eine Feldgrenze bleiben
/// beide gekürzt stehen, kein Text wandert in einen anderen Kasten. `None` (nichts
/// geändert), wenn eine beteiligte Zeile im Quelltext steht oder das Modell ablehnt.
///
/// Wortpaare: je gekürzter Zeile das Paar aus [`feld_uebernehmen`], Anfangszeile zuerst,
/// mit dem Zeilenindex danach (verbunden: beide die Anfangszeile).
pub fn auswahl_loeschen(s: &mut Seite, a: &Auswahl) -> Option<Bearbeitung> {
    let (v, b) = geordnet(s, a)?;
    let mut woerter = Vec::new();
    if v == b {
        return Some(Bearbeitung { marke: v, woerter });
    }
    let mut t = s.clone();
    if v.zeile == b.zeile {
        let paar = loeschen_in(&mut t, v.zeile, v.pos, b.pos)?;
        sammeln(&mut woerter, v.zeile, paar);
        *s = t;
        return Some(Bearbeitung { marke: v, woerter });
    }
    for i in v.zeile..=b.zeile {
        modell(&t, i)?;
    }
    let ende = zeilen_laenge(&t, v.zeile);
    let paar_anfang = loeschen_in(&mut t, v.zeile, v.pos, ende)?;
    let paar_ende = loeschen_in(&mut t, b.zeile, 0, b.pos)?;
    for i in (v.zeile + 1..b.zeile).rev() {
        zeile_loeschen(&mut t, i);
    }
    let zuo = zuordnung(&t);
    let verbunden = zuo.get(v.zeile) == zuo.get(v.zeile + 1);
    if verbunden {
        verbinden(&mut t, v.zeile, false)?;
    }
    sammeln(&mut woerter, v.zeile, paar_anfang);
    let zeile_ende = if verbunden { v.zeile } else { v.zeile + 1 };
    sammeln(&mut woerter, zeile_ende, paar_ende);
    *s = t;
    Some(Bearbeitung { marke: v, woerter })
}

/// Ein Stück ohne `\n` an der Marke einsetzen; gibt die Stelle dahinter und das Wortpaar
/// aus [`feld_uebernehmen`] zurück.
fn einsetzen(s: &mut Seite, m: Marke, stueck: &str) -> Option<(usize, Wortpaar)> {
    let vorher = text(s, m.zeile).to_owned();
    let mut modell = modell(s, m.zeile)?;
    let alt = modell.len();
    // Hinter einem Kurzschrift-Platzhalter `∿` nie in die Stelle hinein (E-I1).
    let hinter_platzhalter = s
        .zeile(m.zeile)
        .map(crate::satz::kurzschrift_bereiche)
        .is_some_and(|b| b.iter().any(|r| r.end == m.pos));
    let ok = if hinter_platzhalter {
        modell.auszeichnung_einfuegen_aussen(m.pos, stueck)
    } else {
        modell.auszeichnung_einfuegen(m.pos, stueck)
    };
    if !ok {
        return None;
    }
    let paar = feld_uebernehmen(s, m.zeile, &vorher, &modell).ok()?.woerter;
    Some((m.pos + modell.len() - alt, paar))
}

/// Text an der Marke einfügen (Zwischenablage, Diktat); gibt die Marke dahinter und je
/// geänderter Zeile das Wortpaar aus [`feld_uebernehmen`] zurück (in Reihenfolge, mit dem
/// Zeilenindex danach; eine Zeile, die zweimal etwas bekommt, meldet zwei Paare).
///
/// Jedes `\n` (auch `\r\n`) wirkt wie [`enter`] an dieser Stelle. Auszeichnung im Text wird
/// übernommen, wenn [`Zeilenmodell::aus_auszeichnung`] sie liest (so kommt Kopiertes
/// unverändert zurück); sonst wäre sie Klartext, und weil das Modell Klammer- und
/// Platzhalterzeichen nie als Text führt, wird dann nichts eingefügt (`None`). Wie beim
/// Tippen erbt der Text das Format links davon. Auf einer leeren Seite entsteht zuerst
/// Zeile 1. `None` (nichts geändert), wenn eine Zeile im Quelltext steht oder das Modell
/// ablehnt.
pub fn einfuegen(s: &mut Seite, m: Marke, text: &str) -> Option<Bearbeitung> {
    let mut woerter: Vec<(usize, String, String)> = Vec::new();
    if text.is_empty() {
        let marke = klemmen(s, m).unwrap_or_default();
        return Some(Bearbeitung { marke, woerter });
    }
    let mut t = s.clone();
    let mut marke = match klemmen(&t, m) {
        Some(m) => m,
        None => erste_zeile(&mut t),
    };
    for (k, stueck) in text.split('\n').enumerate() {
        let stueck = stueck.strip_suffix('\r').unwrap_or(stueck);
        if k > 0 {
            let (neu, eingefuegt) = enter_mit(&mut t, marke);
            marke = neu;
            // eine Zeile davor verschiebt schon gemeldete Zeilen
            if let Some(j) = eingefuegt {
                for w in woerter.iter_mut().filter(|w| w.0 >= j) {
                    w.0 += 1;
                }
            }
        }
        if !stueck.is_empty() {
            let (pos, paar) = einsetzen(&mut t, marke, stueck)?;
            marke.pos = pos;
            sammeln(&mut woerter, marke.zeile, paar);
        }
    }
    *s = t;
    Some(Bearbeitung { marke, woerter })
}
