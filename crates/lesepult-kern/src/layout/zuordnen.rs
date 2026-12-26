//! Zeilen der Seite gegen die erkannten Zeilen ([`zuordnen`]) und Übernahme in die Seite
//! ([`anwenden`]). Hier, und nur hier, wird die `Seite` berührt.

use serde_json::{Map, Value};

use super::{LageVorschlag, Layout, Paar, Zuordnung, r4};
use crate::felder::{alle_ids, feld_setzen, neues_feld, ordnen};
use crate::seite::Seite;
use crate::zeilen_bearbeiten::{
    Lage, lage_setzen, schluessel_der_zeilen, setzen_nach, umnummerieren, zeilen_mut, zeilenhoehe,
};

// ---------- Zuordnen ----------

/// Was eine Zeile der Seite für die Zuordnung mitbringt.
struct ZeileInfo {
    y: Option<f64>,
    x: Option<(f64, f64)>,
    zeichen: usize,
}

fn zeile_info(s: &Seite, i: usize) -> ZeileInfo {
    let Some(z) = s.zeile(i) else {
        return ZeileInfo {
            y: None,
            x: None,
            zeichen: 0,
        };
    };
    let zahl = |k: &str| z.get(k).and_then(Value::as_f64);
    let y = (zahl("y").is_some() || z.get("grundlinie").is_some_and(Value::is_array))
        .then(|| crate::zeilen_bearbeiten::lage(s, i).y);
    ZeileInfo {
        y,
        x: zahl("x0").zip(zahl("x1")),
        zeichen: z
            .get("text")
            .and_then(Value::as_str)
            .map_or(0, |t| t.trim().chars().count()),
    }
}

fn median(mut v: Vec<f64>) -> Option<f64> {
    v.sort_by(f64::total_cmp);
    v.get(v.len() / 2).copied()
}

/// Zeile ohne Vorschlag / Vorschlag ohne Zeile (wie `zeilenlage.zuordnen`).
const STRAF_ZEILE: f64 = 1.2;
const STRAF_VORSCHLAG: f64 = 0.35;
/// Weiter als so viele Zeilenabstände wird nicht zugeordnet.
const HOECHSTENS: f64 = 2.5;
/// Maß der waagerechten Abweichung (Bruchteil der Breite).
const X_MASS: f64 = 0.25;
/// Gewicht der Textlänge (höchstens 1, nie allein ein Grund gegen eine Zuordnung).
const TEXT_GEWICHT: f64 = 0.25;

/// Ordnet die Zeilen der Seite (Reihenfolge fest) den erkannten Zeilen in Lesereihenfolge
/// zu: dynamische Programmierung wie `zeilenlage.zuordnen` (Zeile ohne Vorschlag 1,2,
/// Vorschlag ohne Zeile 0,35, sonst die Kosten des Paares). Kosten eines Paares: `y`-Abstand
/// in Zeilenabständen zum Quadrat (nicht ab 2,5), dazu die Abweichung von `x0`/`x1`, wenn
/// die Zeile sie hat, und die Textlänge gegen die Breite (Zeichen je Breite aus den Medianen
/// der Seite). Zeilen ohne Lage zählen nur über Reihenfolge und Textlänge.
///
/// Ergebnis: die Paare (Zeile, (Block, Vorschlag)) in gemeinsamer Reihenfolge; jede Zeile
/// und jeder Vorschlag kommt genau einmal vor.
pub fn zuordnen(s: &Seite, l: &Layout) -> (Zuordnung, Vec<Paar>) {
    let vorschlaege: Vec<(usize, LageVorschlag)> = l
        .bloecke
        .iter()
        .enumerate()
        .flat_map(|(b, bl)| bl.zeilen.iter().map(move |v| (b, v.clone())))
        .collect();
    let zeilen: Vec<ZeileInfo> = (0..s.zeilen_anzahl()).map(|i| zeile_info(s, i)).collect();
    let (t, c) = (zeilen.len(), vorschlaege.len());

    let abstand = median(
        l.bloecke
            .iter()
            .flat_map(|b| b.zeilen.windows(2).map(|p| p[1].y - p[0].y))
            .filter(|d| *d > 0.004)
            .collect(),
    )
    .unwrap_or_else(|| zeilenhoehe(s));
    let zeichen_je_breite = median(
        zeilen
            .iter()
            .filter(|z| z.zeichen > 0)
            .map(|z| z.zeichen as f64)
            .collect(),
    )
    .zip(median(
        vorschlaege
            .iter()
            .map(|(_, v)| v.x1 - v.x0)
            .filter(|b| *b > 0.001)
            .collect(),
    ))
    .map(|(z, b)| z / b);

    let kosten = |z: &ZeileInfo, v: &LageVorschlag| -> Option<f64> {
        let mut k = 0.0;
        if let Some(y) = z.y {
            let d = (y - v.y) / abstand;
            if d.abs() >= HOECHSTENS {
                return None;
            }
            k += d * d;
        }
        if let Some((x0, x1)) = z.x {
            let d = ((x0 - v.x0).abs() + (x1 - v.x1).abs()) / 2.0 / X_MASS;
            k += d * d;
        }
        if let Some(zb) = zeichen_je_breite
            && z.zeichen > 0
            && v.x1 - v.x0 > 0.001
        {
            let d = ((z.zeichen as f64 / zb) / (v.x1 - v.x0))
                .ln()
                .clamp(-2.0, 2.0);
            k += TEXT_GEWICHT * d * d;
        }
        Some(k)
    };

    let breite = c + 1;
    let mut kost = vec![f64::INFINITY; (t + 1) * breite];
    let mut weg: Vec<Option<(usize, usize, bool)>> = vec![None; (t + 1) * breite];
    kost[0] = 0.0;
    for i in 0..=t {
        for j in 0..=c {
            let k = kost[i * breite + j];
            if k.is_infinite() {
                continue;
            }
            let mut versuch = |ni: usize, nj: usize, kk: f64, paar: bool| {
                if kk < kost[ni * breite + nj] {
                    kost[ni * breite + nj] = kk;
                    weg[ni * breite + nj] = Some((i, j, paar));
                }
            };
            if i < t {
                versuch(i + 1, j, k + STRAF_ZEILE, false);
            }
            if j < c {
                versuch(i, j + 1, k + STRAF_VORSCHLAG, false);
            }
            if i < t
                && j < c
                && let Some(kp) = kosten(&zeilen[i], &vorschlaege[j].1)
            {
                versuch(i + 1, j + 1, k + kp, true);
            }
        }
    }
    let mut paare: Vec<Paar> = Vec::new();
    let (mut i, mut j) = (t, c);
    while let Some((pi, pj, paar)) = weg[i * breite + j] {
        paare.push(match (paar, pi < i) {
            (true, _) => (Some(pi), Some(vorschlaege[pj].clone())),
            (false, true) => (Some(pi), None),
            (false, false) => (None, Some(vorschlaege[pj].clone())),
        });
        (i, j) = (pi, pj);
    }
    paare.reverse();

    let ohne = paare
        .iter()
        .filter(|p| p.0.is_some() && p.1.is_none())
        .count();
    let neu = paare.iter().filter(|p| p.0.is_none()).count();
    let art = if ohne > 0 {
        Zuordnung::Abweichend {
            texte: t,
            erkannt: c,
        }
    } else if neu > 0 {
        Zuordnung::MitNeuenZeilen { neu }
    } else {
        Zuordnung::NurLage
    };
    (art, paare)
}

/// Trägt noch keine Zeile etwas Eigenes (Text, Notiz, Rahmen …), nur eine Lage?
fn nur_lagen(s: &Seite) -> bool {
    const LAGE: [&str; 9] = [
        "n",
        "y",
        "x0",
        "x1",
        "grundlinie",
        "spalten",
        "feld",
        "seite_teil",
        "text",
    ];
    (0..s.zeilen_anzahl()).all(|i| {
        s.zeile(i).is_some_and(|z| {
            z.keys().all(|k| LAGE.contains(&k.as_str()))
                && z.get("text")
                    .and_then(Value::as_str)
                    .is_none_or(|t| t.trim().is_empty())
        })
    })
}

/// Wie [`zuordnen`], für die ganze Seite. Sind alle Zeilen noch leer, zählt nur die neue
/// Erkennung: Alte Lagen stehen nach dem Drehen in falscher Reihenfolge und kämen sonst
/// doppelt vor.
pub fn zuordnen_seite(s: &Seite, l: &Layout) -> (Zuordnung, Vec<Paar>) {
    if s.zeilen_anzahl() == 0 || !nur_lagen(s) {
        return zuordnen(s, l);
    }
    let paare: Vec<Paar> = l
        .bloecke
        .iter()
        .enumerate()
        .flat_map(|(b, bl)| bl.zeilen.iter().map(move |v| (None, Some((b, v.clone())))))
        .collect();
    (Zuordnung::MitNeuenZeilen { neu: paare.len() }, paare)
}

// ---------- Anwenden ----------

/// Ersetzt `felder` (an seiner Stelle, sonst vor `zeilen`).
fn felder_ersetzen(s: &mut Seite, neu: Vec<Value>) {
    let d = s.doc_mut();
    if d.contains_key("felder") {
        d.insert("felder".into(), Value::Array(neu));
    } else {
        let stelle = d.keys().position(|k| k == "zeilen").unwrap_or(d.len());
        d.shift_insert(stelle, "felder".into(), Value::Array(neu));
    }
}

/// Neue leere Zeile `{"n", "y", "x0", "x1", "spalten"?, "feld", "seite_teil"?, "text": ""}`.
fn leere_zeile(v: &LageVorschlag, feld: &str, teil: Option<&str>) -> Value {
    let k = |x: f64| Value::from(r4(x.clamp(0.0, 1.0)));
    let mut z = Map::new();
    z.insert("n".into(), Value::Null);
    z.insert("y".into(), k(v.y));
    z.insert("x0".into(), k(v.x0.min(v.x1)));
    z.insert("x1".into(), k(v.x0.max(v.x1)));
    if !v.spalten.is_empty() {
        z.insert("spalten".into(), spalten_wert(&v.spalten, v.spalten.len()));
    }
    z.insert("feld".into(), Value::String(feld.to_owned()));
    if let Some(t) = teil {
        z.insert("seite_teil".into(), Value::String(t.to_owned()));
    }
    z.insert("text".into(), Value::String(String::new()));
    Value::Object(z)
}

/// `spalten` für `teile` Tab-Teile: die ersten Anfänge, fehlende `null`.
fn spalten_wert(sp: &[f64], teile: usize) -> Value {
    Value::Array(
        (0..teile)
            .map(|i| {
                sp.get(i)
                    .map_or(Value::Null, |&x| Value::from(r4(x.clamp(0.0, 1.0))))
            })
            .collect(),
    )
}

fn flaeche(k: [f64; 4]) -> f64 {
    (k[2] - k[0]).max(0.0) * (k[3] - k[1]).max(0.0)
}

fn gemeinsam(a: [f64; 4], b: [f64; 4]) -> f64 {
    flaeche([
        a[0].max(b[0]),
        a[1].max(b[1]),
        a[2].min(b[2]),
        a[3].min(b[3]),
    ])
}

/// Kasten eines Feldobjekts (wie in `felder`; ohne gültigen Kasten die ganze Seite).
fn kasten_von(o: &Map<String, Value>) -> [f64; 4] {
    let k = o.get("kasten").and_then(Value::as_array);
    let z = |i: usize| k.and_then(|k| k.get(i)).and_then(Value::as_f64);
    match (z(0), z(1), z(2), z(3)) {
        (Some(a), Some(b), Some(c), Some(d)) => [a, b, c, d],
        _ => [0.0, 0.0, 1.0, 1.0],
    }
}

/// Ruling R64: Was aus den alten Feldobjekten mit eigenen (unbekannten) Schlüsseln wird.
/// Ein altes Feld, das ein neuer Block zu mindestens der Hälfte seiner Fläche überdeckt (der
/// mit der größten Überdeckung), gibt ihm seine Schlüssel außer `id` und `kasten` (schon
/// vorhandene bleiben; ein Widerspruch zählt als „nicht übertragen“). Jedes andere bleibt
/// als eigenes Feld stehen (`behalten`, mit id), nie still verworfen.
struct AlteFelder {
    behalten: Vec<Map<String, Value>>,
    /// B 346: altes Feld (id) → der Block, der es zu mindestens der Hälfte deckt (und, hat es
    /// eigene Schlüssel, sie übernahm). Eine Zeile ohne Vorschlag geht dorthin.
    ziel: std::collections::HashMap<String, usize>,
}

fn alte_felder_uebertragen(s: &Seite, l: &Layout, neu: &mut [Value]) -> AlteFelder {
    let mut behalten = Vec::new();
    let mut ziel_von = std::collections::HashMap::new();
    let liste = s.doc().get("felder").and_then(Value::as_array);
    for o in liste.into_iter().flatten().filter_map(Value::as_object) {
        let eigene: Vec<(&String, &Value)> = o
            .iter()
            .filter(|(k, _)| !matches!(k.as_str(), "id" | "kasten"))
            .collect();
        let k = kasten_von(o);
        let oid = o.get("id").and_then(Value::as_str).map(str::to_owned);
        if eigene.is_empty() {
            let a = flaeche(k);
            if let Some(oid) = oid
                && a > 0.0
                && let Some((i, _)) = l
                    .bloecke
                    .iter()
                    .enumerate()
                    .map(|(i, b)| (i, gemeinsam(k, b.kasten) / a))
                    .filter(|&(_, anteil)| anteil >= 0.5)
                    .max_by(|p, q| p.1.total_cmp(&q.1))
            {
                ziel_von.insert(oid, i);
            }
            continue;
        }
        let a = flaeche(k);
        let bester = (a > 0.0)
            .then(|| {
                l.bloecke
                    .iter()
                    .enumerate()
                    .map(|(i, b)| (i, gemeinsam(k, b.kasten) / a))
                    .filter(|&(_, anteil)| anteil >= 0.5)
                    .max_by(|p, q| p.1.total_cmp(&q.1))
            })
            .flatten();
        let ziel = bester
            .and_then(|(i, _)| neu.get_mut(i))
            .and_then(Value::as_object_mut);
        match ziel {
            Some(z)
                if eigene
                    .iter()
                    .all(|(k, v)| z.get(*k).is_none_or(|w| w == *v)) =>
            {
                for (k, v) in eigene {
                    z.entry(k.clone()).or_insert_with(|| v.clone());
                }
                if let (Some(oid), Some((i, _))) = (oid, bester) {
                    ziel_von.insert(oid, i);
                }
            }
            _ => behalten.push(o.clone()),
        }
    }
    AlteFelder {
        behalten,
        ziel: ziel_von,
    }
}

/// Übernimmt die Erkennung in die Seite:
///
/// * `felder` wird durch die Blöcke ersetzt (neue Felder mit neuer `f-`id, damit `feld`
///   sie nennen kann; an der Stelle des alten `felder`, sonst vor `zeilen`). Alte Felder
///   mit eigenen Schlüsseln (Ruling R64): ihre Schlüssel gehen auf den neuen Block über, der
///   mindestens die Hälfte ihrer Fläche überdeckt; sonst bleibt das alte Feld stehen (hinter
///   dem Feld, in das seine erste Zeile sonst käme, ohne Zeilen am Ende). Nie still verworfen.
/// * Zeile mit Vorschlag: Lage über `lage_setzen`, `feld` des Blocks; hat ihr Text Tab-Teile
///   und der Vorschlag `spalten`, bekommt sie so viele `spalten`, wie sie Teile hat.
/// * Vorschlag ohne Zeile: neue leere Zeile an seiner Stelle (mit `spalten`, wenn da).
/// * Zeile ohne Vorschlag: behält Text und alte Lage; nennt sie selbst ein alte Feld, das
///   stehen bleibt, bleibt sie dort; sonst bekommt sie das Feld der nächsten Zeile mit
///   Vorschlag davor (sonst danach, sonst das erste).
/// * Bei einer Doppelseite (oder wenn die Seite schon `seite_teil` nutzt) bekommen Zeilen
///   mit Vorschlag `seite_teil` nach der Hälfte ihres Blocks.
///
/// Die Zeilen stehen danach in der Reihenfolge der Paare; Nummern und Verweise ziehen mit,
/// zum Schluss `ordnen`. Fehlt eine Zeile in `paare`, kommt sie ans Ende (ohne Vorschlag);
/// doppelte Nennungen zählen einmal. **Nie wird Text verworfen oder eine Zeile gelöscht.**
/// Einzige Ausnahme: Sind alle Zeilen leer und nennt `paare` keine davon
/// ([`zuordnen_seite`]), fallen die leeren weg. Ohne Blöcke bleibt die Seite, wie sie ist.
pub fn anwenden(s: &mut Seite, l: &Layout, paare: &[Paar]) {
    if l.bloecke.is_empty() {
        return;
    }
    if paare.iter().any(|p| p.1.is_some()) && paare.iter().all(|p| p.0.is_none()) && nur_lagen(s) {
        zeilen_mut(s).clear();
    }
    let anzahl = s.zeilen_anzahl();
    let mut gesehen = vec![false; anzahl];
    let mut folge: Vec<Paar> = Vec::new();
    for (z, v) in paare {
        let z = z.filter(|&i| i < anzahl && !std::mem::replace(&mut gesehen[i], true));
        let v = v.clone().filter(|(b, _)| *b < l.bloecke.len());
        if z.is_some() || v.is_some() {
            folge.push((z, v));
        }
    }
    folge.extend(
        (0..anzahl)
            .filter(|&i| !gesehen[i])
            .map(|i| (Some(i), None)),
    );

    // Neue Felder, Schlüssel alter Felder (R64)
    let mut belegt = alle_ids(s);
    let mut neu: Vec<Value> = l
        .bloecke
        .iter()
        .map(|b| neues_feld(&mut belegt, b.kasten))
        .collect();
    let alte = alte_felder_uebertragen(s, l, &mut neu);
    let id = |v: &Map<String, Value>| v.get("id").and_then(Value::as_str).map(str::to_owned);
    let ids: Vec<String> = neu
        .iter()
        .map(|v| v.as_object().and_then(id).unwrap_or_default())
        .collect();

    // Feld je Eintrag der Folge: Block des Vorschlags, sonst ein altes Feld, das stehen
    // bleibt und das die Zeile selbst nennt, sonst der Nachbar
    let block = |k: usize| folge[k].1.as_ref().map(|(b, _)| *b);
    // B 346: eine Zeile ohne Vorschlag geht zu dem Block, der ihr altes Feld übernahm.
    let uebernommen = |k: usize| -> Option<usize> {
        let i = folge[k].0?;
        let f = s.zeile(i)?.get("feld")?.as_str()?;
        alte.ziel.get(f).copied()
    };
    let nachbar: Vec<usize> = (0..folge.len())
        .map(|k| {
            block(k)
                .or_else(|| uebernommen(k))
                .or_else(|| (0..k).rev().find_map(block))
                .or_else(|| (k + 1..folge.len()).find_map(block))
                .unwrap_or(0)
        })
        .collect();
    let altes_von: Vec<Option<usize>> = (0..folge.len())
        .map(|k| {
            let i = folge[k].0.filter(|_| folge[k].1.is_none())?;
            let f = s.zeile(i)?.get("feld")?.as_str()?;
            alte.behalten
                .iter()
                .position(|o| id(o).as_deref() == Some(f))
        })
        .collect();
    let id_von = |k: usize| -> String {
        match altes_von[k] {
            Some(a) => id(&alte.behalten[a]).unwrap_or_default(),
            None => ids[nachbar[k]].clone(),
        }
    };
    // Stelle der alten Felder: hinter dem Feld, in das ihre erste Zeile sonst käme
    let mut stelle: Vec<(usize, usize)> = (0..alte.behalten.len())
        .map(|a| {
            let k = (0..folge.len()).find(|&k| altes_von[k] == Some(a));
            (k.map_or(usize::MAX, |k| nachbar[k]), a)
        })
        .collect();
    stelle.sort_unstable();
    let mut liste: Vec<Value> = Vec::with_capacity(neu.len() + stelle.len());
    let mut offen = stelle.into_iter().peekable();
    for (b, f) in neu.into_iter().enumerate() {
        liste.push(f);
        while let Some((_, a)) = offen.next_if(|(nach, _)| *nach == b) {
            liste.push(Value::Object(alte.behalten[a].clone()));
        }
    }
    liste.extend(offen.map(|(_, a)| Value::Object(alte.behalten[a].clone())));
    felder_ersetzen(s, liste);

    let mit_teil = l.doppelseite
        || (0..anzahl).any(|i| {
            s.zeile(i)
                .is_some_and(|z| z.get("seite_teil").is_some_and(Value::is_string))
        });
    let bund = l
        .bund
        .or_else(|| s.doc().get("bund").and_then(Value::as_f64))
        .unwrap_or(0.5);
    let teil = |b: usize| -> Option<&'static str> {
        let k = l.bloecke[b].kasten;
        mit_teil.then_some(if (k[0] + k[2]) / 2.0 < bund {
            "links"
        } else {
            "rechts"
        })
    };

    // Zeilen in die neue Reihenfolge, Nummern und Verweise mitziehen
    let alt = schluessel_der_zeilen(s);
    let mut alte_zeilen: Vec<Option<Value>> = std::mem::take(zeilen_mut(s))
        .into_iter()
        .map(Some)
        .collect();
    let mut zeilen = Vec::with_capacity(folge.len());
    let mut alt_neu = Vec::with_capacity(folge.len());
    for (k, (z, v)) in folge.iter().enumerate() {
        match (z, v) {
            (Some(i), _) => {
                zeilen.push(alte_zeilen[*i].take().unwrap_or(Value::Null));
                alt_neu.push(alt[*i].clone());
            }
            (None, Some((b, v))) => {
                zeilen.push(leere_zeile(v, &id_von(k), teil(*b)));
                alt_neu.push(None);
            }
            (None, None) => unreachable!("leere Paare sind ausgefiltert"),
        }
    }
    *zeilen_mut(s) = zeilen;
    umnummerieren(s, &alt_neu, |_| {}, false);

    for (k, (z, v)) in folge.iter().enumerate() {
        if z.is_none() || s.zeile(k).is_none() {
            continue;
        }
        if let Some((_, v)) = v {
            lage_setzen(
                s,
                k,
                Lage {
                    y: v.y,
                    x0: Some(v.x0),
                    x1: Some(v.x1),
                },
            );
        }
        let zm = s.zeile_mut(k).expect("Zeile k gibt es");
        if let Some((_, v)) = v {
            let teile = zm
                .get("text")
                .and_then(Value::as_str)
                .map_or(0, |t| t.matches('\t').count())
                + 1;
            if teile > 1 && !v.spalten.is_empty() {
                setzen_nach(
                    zm,
                    "spalten",
                    spalten_wert(&v.spalten, teile),
                    &["id", "n", "y", "x0", "x1", "grundlinie"],
                );
            }
        }
        feld_setzen(zm, id_von(k));
        if let Some(t) = v.as_ref().and_then(|(b, _)| teil(*b)) {
            setzen_nach(
                zm,
                "seite_teil",
                Value::String(t.to_owned()),
                &["id", "n", "y", "x0", "x1", "grundlinie", "spalten", "feld"],
            );
        }
    }
    ordnen(s);
}
