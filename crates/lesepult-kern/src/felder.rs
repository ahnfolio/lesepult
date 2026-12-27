//! Felder einer Seite: Blöcke mit Lage im Foto, in Lesereihenfolge (Task 25b, Entwurf
//! „Spiegelseite und Textfelder“, `FORMAT.md` „Felder“).
//!
//! * Seitenfeld `felder` (optional): `[{"id": "f-…", "kasten": [x0, y0, x1, y1]}, …]`;
//!   weitere Schlüssel bleiben. Ohne `felder` (oder mit leerer Liste) ist die ganze Seite
//!   ein Feld, bei einer Doppelseite (Zeilen mit `seite_teil`) jede Hälfte eins.
//! * Zeilenfeld `feld` (optional): `id` des Feldes. Fehlt es oder zeigt es ins Leere,
//!   gehört die Zeile zum Feld der vorangehenden Zeile, sonst zum ersten. Nie ein Fehler.
//! * `zeilen` stehen in Lesereihenfolge: Felder nacheinander, im Feld wie bisher. Jede
//!   Feld-Funktion endet mit [`ordnen`]; Verweise ziehen über die Nummerierung aus
//!   `zeilen_bearbeiten` mit (keine zweite Mechanik). Danach nennt jede Zeile ihr `feld`.
//!
//! **Lagefelder** einer Zeile ([`LAGEFELDER`]) gehören zum Foto, alle übrigen (Text,
//! `unsicher`, `id`, Unbekanntes …) zum Text. „Text tiefer/höher“ lässt die Lagefelder an
//! ihrer Stelle und schiebt nur den Text.
//!
//! Muss eine Zeile ausdrücklich ein Feld nennen (etwa weil sich die Reihenfolge der
//! Felder ändert), werden die gedachten Felder einer Seite ohne `felder` vorher als echte
//! Einträge angelegt; neue Felder bekommen gleich eine `id`, damit `feld` sie nennen kann.
//! Sonst vergibt die App ids beim Speichern (`ids::ids_vergeben`).

use std::collections::HashSet;

use serde_json::{Map, Value};

use crate::ids::neue_id;
use crate::layout::{Block, LageVorschlag, Layout, zuordnen};
use crate::seite::Seite;
use crate::unsicher::js_fest;
use crate::zeilen_bearbeiten::{
    Lage, lage, lage_setzen, schluessel_der_zeilen, setzen_nach, umnummerieren, zeilen_mut,
    zeilenhoehe,
};

/// Felder einer Zeile, die zum Foto gehören (bleiben bei „Text tiefer/höher“ stehen).
pub const LAGEFELDER: [&str; 7] = [
    "y",
    "x0",
    "x1",
    "grundlinie",
    "spalten",
    "feld",
    "seite_teil",
];

/// Kasten der ganzen Seite.
const GANZE_SEITE: [f64; 4] = [0.0, 0.0, 1.0, 1.0];

/// Ein Feld (Lesesicht; das Objekt in `felder` bleibt mit unbekannten Schlüsseln stehen).
#[derive(Debug, Clone, PartialEq)]
pub struct Feld {
    pub id: Option<String>,
    /// `[x0, y0, x1, y1]` in Bruchteilen von Breite und Höhe des Fotos.
    pub kasten: [f64; 4],
}

/// Warum ein Feld nicht gelöscht wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeldFehler {
    /// Im Feld stehen Zeilen mit Inhalt, und es ist kein Feld genannt, das sie übernimmt.
    NichtLeer,
    /// Das Feld (oder das Zielfeld) gibt es nicht, oder Ziel und Feld sind dasselbe.
    Fehlt,
}

impl std::fmt::Display for FeldFehler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            FeldFehler::NichtLeer => tr!(
                "Im Feld steht noch Text – nicht gelöscht.",
                "The region still contains text – not deleted."
            ),
            FeldFehler::Fehlt => tr!("Dieses Feld gibt es nicht.", "This region does not exist."),
        })
    }
}

// ---------- Lesen ----------

/// Die Liste `felder`, wenn es sie gibt und sie nicht leer ist.
fn liste(s: &Seite) -> Option<&Vec<Value>> {
    s.doc()
        .get("felder")
        .and_then(Value::as_array)
        .filter(|l| !l.is_empty())
}

/// Gültige id eines Objekts: nicht leerer Text.
fn id_von(v: &Value) -> Option<&str> {
    v.get("id")?.as_str().filter(|t| !t.is_empty())
}

fn kasten_von(v: &Value) -> [f64; 4] {
    let k = || {
        let a = v.get("kasten")?.as_array()?;
        Some([
            a.first()?.as_f64()?,
            a.get(1)?.as_f64()?,
            a.get(2)?.as_f64()?,
            a.get(3)?.as_f64()?,
        ])
    };
    k().unwrap_or(GANZE_SEITE)
}

fn seite_teil(z: &Map<String, Value>) -> Option<&str> {
    z.get("seite_teil").and_then(Value::as_str)
}

/// Doppelseite: mindestens eine Zeile hat `seite_teil`.
fn doppelseite(s: &Seite) -> bool {
    (0..s.zeilen_anzahl()).any(|i| s.zeile(i).and_then(seite_teil).is_some())
}

/// Woran sich das eigene Feld einer Zeile erkennen lässt.
enum Art {
    /// `felder` steht in der Seite: ids in Listenreihenfolge.
    Liste(Vec<Option<String>>),
    /// Ohne `felder`, Doppelseite: `seite_teil` (`rechts` → 1, sonst 0).
    Haelften,
    /// Ohne `felder`: ein Feld.
    Eins,
}

fn art_der_seite(s: &Seite) -> Art {
    match liste(s) {
        Some(l) => Art::Liste(l.iter().map(|v| id_von(v).map(str::to_owned)).collect()),
        None if doppelseite(s) => Art::Haelften,
        None => Art::Eins,
    }
}

/// Das Feld, das die Zeile selbst nennt (ohne Erben).
fn eigenes_feld(art: &Art, z: &Map<String, Value>) -> Option<usize> {
    match art {
        Art::Liste(ids) => {
            let f = z.get("feld")?.as_str().filter(|t| !t.is_empty())?;
            ids.iter().position(|id| id.as_deref() == Some(f))
        }
        Art::Haelften => seite_teil(z).map(|t| usize::from(t == "rechts")),
        Art::Eins => None,
    }
}

/// Feld je Zeile (Index in [`felder`]), in einem Durchgang für die ganze Seite.
pub fn zuordnung(s: &Seite) -> Vec<usize> {
    let art = art_der_seite(s);
    let mut vorher = 0;
    (0..s.zeilen_anzahl())
        .map(|i| {
            let f = s
                .zeile(i)
                .and_then(|z| eigenes_feld(&art, z))
                .unwrap_or(vorher);
            vorher = f;
            f
        })
        .collect()
}

/// Reiner Text: eine Seite ohne Foto, ohne Felder und ohne eine einzige Lage. Ihre Zeilen
/// stehen einfach untereinander, neue bekommen keine Lage.
pub fn nur_text(s: &Seite) -> bool {
    crate::bilder::ohne_foto(s)
        && liste(s).is_none_or(Vec::is_empty)
        && (0..s.zeilen_anzahl()).all(|i| {
            s.zeile(i)
                .is_none_or(|z| z.get("y").is_none_or(Value::is_null))
        })
}

/// Die Felder der Seite in Lesereihenfolge. Ohne `felder` genau eins über die ganze Seite,
/// bei einer Doppelseite je Hälfte eins (bis bzw. ab `bund`, sonst 0,5). Jeder Eintrag in
/// `felder` zählt (der Index ist seine Stelle in der Liste); ohne gültigen `kasten` gilt
/// die ganze Seite.
pub fn felder(s: &Seite) -> Vec<Feld> {
    match liste(s) {
        Some(l) => l
            .iter()
            .map(|v| Feld {
                id: id_von(v).map(str::to_owned),
                kasten: kasten_von(v),
            })
            .collect(),
        None if doppelseite(s) => {
            let b = s.doc().get("bund").and_then(Value::as_f64).unwrap_or(0.5);
            vec![
                Feld {
                    id: None,
                    kasten: [0.0, 0.0, b, 1.0],
                },
                Feld {
                    id: None,
                    kasten: [b, 0.0, 1.0, 1.0],
                },
            ]
        }
        None => vec![Feld {
            id: None,
            kasten: GANZE_SEITE,
        }],
    }
}

/// Index des Feldes der Zeile `i` in [`felder`]: ihr eigenes `feld`, sonst (fehlt oder
/// zeigt ins Leere) das Feld der vorangehenden Zeile, sonst 0. Ohne `felder` bei einer
/// Doppelseite nach `seite_teil`. Auch für eine fehlende Zeile 0.
pub fn feld_der_zeile(s: &Seite, i: usize) -> usize {
    zuordnung(s).get(i).copied().unwrap_or(0)
}

/// Die Zeilen des Feldes `f` (Indizes in Lesereihenfolge).
pub fn zeilen_des_feldes(s: &Seite, f: usize) -> Vec<usize> {
    zuordnung(s)
        .into_iter()
        .enumerate()
        .filter(|&(_, g)| g == f)
        .map(|(i, _)| i)
        .collect()
}

// ---------- kleine Helfer zum Schreiben ----------

/// Leer: ohne Inhalt außer Lagefeldern, `n` und `id`; `text` fehlt oder ist leer. Eine
/// Zeile mit Notiz, unsicheren Stellen oder unbekannten Feldern ist nie leer.
fn leer(s: &Seite, i: usize) -> bool {
    s.zeile(i).is_some_and(|z| {
        z.iter().all(|(k, v)| {
            matches!(k.as_str(), "n" | "id")
                || LAGEFELDER.contains(&k.as_str())
                || (k == "text" && v.as_str() == Some(""))
        })
    })
}

/// Alle ids der Seite (Zeilen, Einträge, Felder).
pub(crate) fn alle_ids(s: &Seite) -> HashSet<String> {
    ["zeilen", "eintraege", "felder"]
        .iter()
        .filter_map(|k| s.doc().get(*k).and_then(Value::as_array))
        .flatten()
        .filter_map(|v| id_von(v).map(str::to_owned))
        .collect()
}

fn neue_feld_id(belegt: &mut HashSet<String>) -> String {
    loop {
        let k = neue_id("f-");
        if belegt.insert(k.clone()) {
            return k;
        }
    }
}

/// Auf 4 Stellen, in [0, 1], `x0 ≤ x1` und `y0 ≤ y1`.
fn kasten_wert(k: [f64; 4]) -> Value {
    let r = |v: f64| js_fest(v.clamp(0.0, 1.0), 4);
    let (x0, x1) = (r(k[0]), r(k[2]));
    let (y0, y1) = (r(k[1]), r(k[3]));
    Value::Array(
        [x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)]
            .into_iter()
            .map(Value::from)
            .collect(),
    )
}

/// Neues Feldobjekt `{"id", "kasten"}`.
pub(crate) fn neues_feld(belegt: &mut HashSet<String>, kasten: [f64; 4]) -> Value {
    let mut o = Map::new();
    o.insert("id".into(), Value::String(neue_feld_id(belegt)));
    o.insert("kasten".into(), kasten_wert(kasten));
    Value::Object(o)
}

/// Legt die gedachten Felder einer Seite ohne `felder` als echte Einträge mit id an (vor
/// `zeilen`; ein leeres oder kaputtes `felder` an seiner Stelle). Die Felder behalten ihre
/// Indizes; Zeilen der rechten Hälfte erben danach aber nicht mehr über `seite_teil` –
/// wer die Zuordnung braucht, merkt sie sich vorher und ruft [`festschreiben`].
fn materialisieren(s: &mut Seite) -> bool {
    if liste(s).is_some() {
        return true;
    }
    // 25b: ein `felder`, das keine Liste ist, bleibt, wie es ist (unbekannt, nie ersetzt);
    // dann ändert sich an den Feldern nichts.
    if s.doc()
        .get("felder")
        .is_some_and(|f| !f.is_null() && !f.is_array())
    {
        return false;
    }
    let mut belegt = alle_ids(s);
    let neu: Vec<Value> = felder(s)
        .into_iter()
        .map(|f| neues_feld(&mut belegt, f.kasten))
        .collect();
    let d = s.doc_mut();
    if d.contains_key("felder") {
        d.insert("felder".into(), Value::Array(neu));
    } else {
        let stelle = d.keys().position(|k| k == "zeilen").unwrap_or(d.len());
        d.shift_insert(stelle, "felder".into(), Value::Array(neu));
    }
    true
}

/// Die Liste `felder` (nach [`materialisieren`]).
fn felder_mut(s: &mut Seite) -> &mut Vec<Value> {
    s.doc_mut()
        .get_mut("felder")
        .and_then(Value::as_array_mut)
        .expect("felder angelegt")
}

/// Die id des Feldes `f`; fehlt sie, bekommt das Feld eine (vorn, wie `ids_vergeben`).
/// `None`, wenn es das Feld nicht gibt oder der Eintrag kein Objekt ist.
fn id_sichern(s: &mut Seite, f: usize) -> Option<String> {
    if let Some(id) = liste(s)?.get(f).and_then(id_von) {
        return Some(id.to_owned());
    }
    let mut belegt = alle_ids(s);
    let o = felder_mut(s).get_mut(f)?.as_object_mut()?;
    let neu = neue_feld_id(&mut belegt);
    if o.contains_key("id") {
        o.insert("id".into(), Value::String(neu.clone()));
    } else {
        o.shift_insert(0, "id".into(), Value::String(neu.clone()));
    }
    Some(neu)
}

/// Setzt `feld` der Zeile: an seiner Stelle, sonst hinter den übrigen Lagefeldern.
pub(crate) fn feld_setzen(z: &mut Map<String, Value>, id: String) {
    setzen_nach(
        z,
        "feld",
        Value::String(id),
        &["id", "n", "y", "x0", "x1", "grundlinie", "spalten"],
    );
}

/// Sorgt dafür, dass Zeile `i` zum Feld `soll[i]` gehört, und schreibt dazu `feld` an
/// **jede** Zeile, die ihr Feld nicht selbst nennt (fehlt, ins Leere, anderes Feld): Die
/// Zugehörigkeit hängt dann nicht an der ersten Zeile eines Blocks, die beim Löschen oder
/// Zusammenführen (`zeilen_bearbeiten`) wegfallen kann. Das Erben bleibt nur Rückfall beim
/// Lesen (Zeilen der Web-App). Vorher werden gedachte Felder angelegt. Ohne `felder` und
/// ohne Änderung der Zuordnung bleibt die Seite, wie sie ist; ebenso, wenn schon jede
/// Zeile ihr Feld nennt.
fn festschreiben(s: &mut Seite, soll: &[usize]) {
    let mut art = art_der_seite(s);
    let nennt_alle = |s: &Seite, art: &Art| {
        soll.iter().enumerate().all(|(i, &ziel)| {
            s.zeile(i)
                .is_none_or(|z| eigenes_feld(art, z) == Some(ziel))
        })
    };
    if zuordnung(s) == soll && (matches!(art, Art::Haelften | Art::Eins) || nennt_alle(s, &art)) {
        return;
    }
    if !materialisieren(s) {
        return;
    }
    art = art_der_seite(s);
    for (i, &ziel) in soll.iter().enumerate() {
        let Some(z) = s.zeile(i) else {
            continue;
        };
        if eigenes_feld(&art, z) == Some(ziel) {
            continue;
        }
        if let Some(id) = id_sichern(s, ziel) {
            feld_setzen(s.zeile_mut(i).expect("Zeile i gibt es"), id);
            art = art_der_seite(s);
        }
    }
}

/// Ordnet die Zeilen nach `soll` (Feld je Zeile, `None` = Zeile fällt weg): stabil nach
/// Feld, im Feld in der bisherigen Reihenfolge; danach Nummern und Verweise wie
/// `neu_nummerieren`, dann [`festschreiben`].
fn umordnen(s: &mut Seite, soll: &[Option<usize>]) {
    let mut ordnung: Vec<usize> = (0..soll.len()).filter(|&i| soll[i].is_some()).collect();
    ordnung.sort_by_key(|&i| soll[i]);
    let soll_neu: Vec<usize> = ordnung.iter().filter_map(|&i| soll[i]).collect();
    let alt = schluessel_der_zeilen(s);
    let alt_neu: Vec<Option<String>> = ordnung.iter().map(|&i| alt[i].clone()).collect();
    let mut zeilen: Vec<Option<Value>> = std::mem::take(zeilen_mut(s))
        .into_iter()
        .map(Some)
        .collect();
    *zeilen_mut(s) = ordnung.iter().filter_map(|&i| zeilen[i].take()).collect();
    umnummerieren(s, &alt_neu, |_| {}, false);
    festschreiben(s, &soll_neu);
}

// ---------- Felder ändern ----------

/// Sortiert `zeilen` stabil nach (Reihenfolge der Felder, bisherige Reihenfolge im Feld),
/// danach wie `neu_nummerieren` (Verweise in `eintraege`/`summen` ziehen mit). Steht
/// `felder` in der Seite (oder muss es angelegt werden), nennt danach jede Zeile ihr `feld`.
pub fn ordnen(s: &mut Seite) {
    let soll: Vec<Option<usize>> = zuordnung(s).into_iter().map(Some).collect();
    umordnen(s, &soll);
}

/// Legt ein neues, leeres Feld mit `kasten` (gerundet, auf [0, 1]) hinter Feld `nach` an
/// (`None`: als erstes; jenseits des Endes: als letztes) und gibt seinen Index zurück. Das
/// Feld bekommt gleich eine id. Ohne `felder` werden die gedachten Felder vorher angelegt;
/// die Zeilen bleiben in ihrem Feld. Danach [`ordnen`].
pub fn feld_anlegen(s: &mut Seite, kasten: [f64; 4], nach: Option<usize>) -> usize {
    let alt = zuordnung(s);
    if !materialisieren(s) {
        // Kein Feld angelegt: der Index zeigt hinter die Felder.
        return felder(s).len();
    }
    let mut belegt = alle_ids(s);
    let liste = felder_mut(s);
    let pos = nach.map_or(0, |f| (f + 1).min(liste.len()));
    liste.insert(pos, neues_feld(&mut belegt, kasten));
    let soll: Vec<Option<usize>> = alt
        .into_iter()
        .map(|f| Some(if f >= pos { f + 1 } else { f }))
        .collect();
    umordnen(s, &soll);
    pos
}

/// Setzt den `kasten` des Feldes `f` (4 Stellen, auf [0, 1], Ecken geordnet; an seiner
/// Stelle, unbekannte Schlüssel bleiben). Die Zeilen bleiben, wo sie sind. Gibt es das
/// Feld nicht, bleibt alles. Danach [`ordnen`].
pub fn feld_lage_setzen(s: &mut Seite, f: usize, kasten: [f64; 4]) {
    if f >= felder(s).len() {
        return;
    }
    let soll: Vec<Option<usize>> = zuordnung(s).into_iter().map(Some).collect();
    if !materialisieren(s) {
        return;
    }
    if let Some(o) = felder_mut(s)[f].as_object_mut() {
        setzen_nach(o, "kasten", kasten_wert(kasten), &["id"]);
    }
    umordnen(s, &soll);
}

/// Löscht Feld `f`. Stehen darin Zeilen mit Inhalt (Text, Notiz, … – alles außer Lage,
/// `n` und `id`), gehen sie ins Feld `zeilen_nach` (ihr `feld` wird gesetzt); ohne Ziel
/// [`FeldFehler::NichtLeer`] und nichts geändert. Leere Zeilen des Feldes fallen weg.
/// [`FeldFehler::Fehlt`], wenn `f` oder das Ziel fehlt oder beide gleich sind. Danach
/// [`ordnen`]; bleibt kein Feld, fällt `felder` weg.
pub fn feld_loeschen(
    s: &mut Seite,
    f: usize,
    zeilen_nach: Option<usize>,
) -> Result<(), FeldFehler> {
    let anzahl = felder(s).len();
    if f >= anzahl || zeilen_nach.is_some_and(|z| z == f || z >= anzahl) {
        return Err(FeldFehler::Fehlt);
    }
    let zuo = zuordnung(s);
    let leere: Vec<bool> = (0..zuo.len()).map(|i| leer(s, i)).collect();
    let wandern: Vec<usize> = (0..zuo.len())
        .filter(|&i| zuo[i] == f && !leere[i])
        .collect();
    let ziel = match zeilen_nach {
        Some(z) => z,
        None if wandern.is_empty() => f,
        None => return Err(FeldFehler::NichtLeer),
    };
    if !materialisieren(s) {
        return Err(FeldFehler::Fehlt);
    }
    if !wandern.is_empty()
        && let Some(id) = id_sichern(s, ziel)
    {
        for &i in &wandern {
            if let Some(z) = s.zeile_mut(i) {
                feld_setzen(z, id.clone());
            }
        }
    }
    felder_mut(s).remove(f);
    if felder_mut(s).is_empty() {
        crate::seite::entfernen(s.doc_mut(), "felder");
    }
    let neu = |g: usize| if g > f { g - 1 } else { g };
    let soll: Vec<Option<usize>> = (0..zuo.len())
        .map(|i| match (zuo[i] == f, leere[i]) {
            (true, true) => None,
            (true, false) => Some(neu(ziel)),
            (false, _) => Some(neu(zuo[i])),
        })
        .collect();
    umordnen(s, &soll);
    Ok(())
}

/// Neue Lesereihenfolge der Felder: `neu[k]` ist der bisherige Index des Feldes, das an
/// Stelle `k` kommt. Keine gültige Vertauschung aller Felder → nichts geändert. Danach
/// [`ordnen`] (die Zeilen folgen ihren Feldern).
pub fn felder_reihenfolge(s: &mut Seite, neu: &[usize]) {
    let anzahl = felder(s).len();
    let mut gesehen = vec![false; anzahl];
    let gueltig = neu.len() == anzahl
        && neu
            .iter()
            .all(|&g| g < anzahl && !std::mem::replace(&mut gesehen[g], true));
    if !gueltig {
        return;
    }
    if neu.iter().enumerate().all(|(k, &g)| k == g) {
        ordnen(s);
        return;
    }
    let zuo = zuordnung(s);
    if !materialisieren(s) {
        return;
    }
    let mut alt: Vec<Option<Value>> = std::mem::take(felder_mut(s))
        .into_iter()
        .map(Some)
        .collect();
    *felder_mut(s) = neu.iter().filter_map(|&g| alt[g].take()).collect();
    let mut stelle = vec![0; anzahl];
    for (k, &g) in neu.iter().enumerate() {
        stelle[g] = k;
    }
    let soll: Vec<Option<usize>> = zuo.into_iter().map(|g| Some(stelle[g])).collect();
    umordnen(s, &soll);
}

// ---------- Text tiefer / höher ----------

/// Nur die Lagefelder einer Zeile, in ihrer Reihenfolge.
fn lage_teil(z: &Map<String, Value>) -> Map<String, Value> {
    z.iter()
        .filter(|(k, _)| LAGEFELDER.contains(&k.as_str()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

/// Die Zeile `z` mit den Lagefeldern `lage`: vorhandene an ihrer Stelle ersetzt, fehlende
/// entfernt, neue hinter ihren Vorgängern in `lage` (sonst hinter `id`/`n`).
fn mit_lage(z: &Map<String, Value>, lage: &Map<String, Value>) -> Map<String, Value> {
    let mut neu = z.clone();
    for k in LAGEFELDER {
        if !lage.contains_key(k) {
            neu.shift_remove(k);
        }
    }
    for (j, (k, v)) in lage.iter().enumerate() {
        let mut nach = vec!["id", "n"];
        nach.extend(lage.keys().take(j).map(String::as_str));
        setzen_nach(&mut neu, k, v.clone(), &nach);
    }
    neu
}

/// Neue leere Zeile `{"n", <Lagefelder>, "text": ""}`.
fn leere_zeile(lage: &Map<String, Value>) -> Map<String, Value> {
    let mut z = Map::new();
    z.insert("n".into(), Value::Null);
    z.extend(lage.iter().map(|(k, v)| (k.clone(), v.clone())));
    z.insert("text".into(), Value::String(String::new()));
    z
}

/// Zeilenobjekte an den Stellen `pos` (`None`, wenn eine kein Objekt ist).
fn objekte(s: &Seite, pos: &[usize]) -> Option<Vec<Map<String, Value>>> {
    pos.iter().map(|&p| s.zeile(p).cloned()).collect()
}

/// „Text ab hier eine Zeile tiefer“: Im Feld der Zeile `i` bekommen die Zeilen `i` bis zur
/// letzten des Feldes (mit allen Wortfeldern und `id`) die Lagefelder der jeweils nächsten
/// Zeile des Feldes; die letzte bekommt eine neue Lage dahinter (`y` + [`zeilenhoehe`],
/// gleiche `x0`/`x1`, `feld` und `seite_teil`, ohne `grundlinie`/`spalten`). An Stelle `i`
/// steht danach eine neue leere Zeile mit den alten Lagefeldern von `i`. Die Kästen bleiben
/// so im Foto; Verweise folgen dem Text. `false` (nichts geändert), wenn es Zeile `i` nicht
/// gibt.
pub fn text_tiefer(s: &mut Seite, i: usize) -> bool {
    if i >= s.zeilen_anzahl() {
        return false;
    }
    let zuo = zuordnung(s);
    let pos: Vec<usize> = (i..zuo.len()).filter(|&p| zuo[p] == zuo[i]).collect();
    let Some(objs) = objekte(s, &pos) else {
        return false;
    };
    let lagen: Vec<Map<String, Value>> = objs.iter().map(lage_teil).collect();
    let k = pos.len() - 1;
    let mut hinten = lagen[k].clone();
    hinten.shift_remove("grundlinie");
    hinten.shift_remove("spalten");
    let y = js_fest((lage(s, pos[k]).y + zeilenhoehe(s)).clamp(0.0, 1.0), 4);
    setzen_nach(&mut hinten, "y", Value::from(y), &[]);

    let alt = schluessel_der_zeilen(s);
    let mut alt_neu = alt.clone();
    let zeilen = zeilen_mut(s);
    zeilen[pos[0]] = Value::Object(leere_zeile(&lagen[0]));
    alt_neu[pos[0]] = None;
    for j in 1..=k {
        zeilen[pos[j]] = Value::Object(mit_lage(&objs[j - 1], &lagen[j]));
        alt_neu[pos[j]] = alt[pos[j - 1]].clone();
    }
    zeilen.insert(pos[k] + 1, Value::Object(mit_lage(&objs[k], &hinten)));
    alt_neu.insert(pos[k] + 1, alt[pos[k]].clone());
    umnummerieren(s, &alt_neu, |_| {}, false);
    true
}

/// „Text ab hier eine Zeile höher“: nur wenn Zeile `i − 1` im selben Feld liegt und leer
/// ist (ohne Text und ohne andere Wortfelder; sonst `false`, nichts geändert). Die Zeile
/// `i − 1` fällt weg, die Zeilen `i` bis zur letzten des Feldes bekommen die Lagefelder
/// ihres Vorgängers im Feld, an die letzte Lage kommt eine neue leere Zeile. Umkehrung von
/// [`text_tiefer`] bis auf die dort angehängte Lage.
pub fn text_hoeher(s: &mut Seite, i: usize) -> bool {
    if i == 0 || i >= s.zeilen_anzahl() {
        return false;
    }
    let zuo = zuordnung(s);
    if zuo[i - 1] != zuo[i] || !leer(s, i - 1) {
        return false;
    }
    let pos: Vec<usize> = std::iter::once(i - 1)
        .chain((i..zuo.len()).filter(|&p| zuo[p] == zuo[i]))
        .collect();
    let Some(objs) = objekte(s, &pos) else {
        return false;
    };
    let lagen: Vec<Map<String, Value>> = objs.iter().map(lage_teil).collect();
    let letzte = pos.len() - 1;

    let alt = schluessel_der_zeilen(s);
    let mut alt_neu = alt.clone();
    let zeilen = zeilen_mut(s);
    for j in 0..letzte {
        zeilen[pos[j]] = Value::Object(mit_lage(&objs[j + 1], &lagen[j]));
        alt_neu[pos[j]] = alt[pos[j + 1]].clone();
    }
    zeilen[pos[letzte]] = Value::Object(leere_zeile(&lagen[letzte]));
    alt_neu[pos[letzte]] = None;
    umnummerieren(s, &alt_neu, |_| {}, false);
    true
}

// ---------- Zuschnitt (Task 25m, Ruling R86) ----------

/// Der Zuschnitt der Seite: Lagefeld `zuschnitt` `[x0, y0, x1, y1]` (Bruchteile des Fotos,
/// gehört zum Foto, wird mit der Seite gespeichert und synchronisiert; die Python-App kennt es
/// nicht und lässt es stehen). `None`, wenn es fehlt oder nicht aus vier Zahlen in [0, 1] mit
/// `x0 < x1` und `y0 < y1` besteht. Ohne Zuschnitt gilt die erkannte Seitenfläche.
pub fn zuschnitt(s: &Seite) -> Option<[f64; 4]> {
    let a = s.doc().get("zuschnitt")?.as_array()?;
    if a.len() != 4 {
        return None;
    }
    let z: Vec<f64> = a.iter().filter_map(Value::as_f64).collect();
    let k: [f64; 4] = z.try_into().ok()?;
    (k.iter().all(|v| (0.0..=1.0).contains(v)) && k[0] < k[2] && k[1] < k[3]).then_some(k)
}

/// Setzt (gerundet auf 4 Stellen, auf [0, 1], Ecken geordnet) oder entfernt (`None`) den
/// Zuschnitt. Ein vorhandener bleibt an seiner Stelle, ein neuer kommt vor `felder` bzw.
/// `zeilen` (sonst ans Ende).
pub fn zuschnitt_setzen(s: &mut Seite, z: Option<[f64; 4]>) {
    let d = s.doc_mut();
    match z {
        None => {
            crate::seite::entfernen(d, "zuschnitt");
        }
        Some(k) => {
            let v = kasten_wert(k);
            if d.contains_key("zuschnitt") {
                d.insert("zuschnitt".into(), v);
            } else {
                let stelle = d
                    .keys()
                    .position(|k| k == "felder" || k == "zeilen")
                    .unwrap_or(d.len());
                d.shift_insert(stelle, "zuschnitt".into(), v);
            }
        }
    }
}

// ---------- Rahmen ziehen (Task 25m, Ruling R87) ----------

/// Hinter welchem Feld ein neues mit `kasten` in der Lesereihenfolge steht: hinter dem
/// letzten, das ganz darüber liegt oder (in derselben Höhe) links davon beginnt; sonst
/// vorn.
pub fn einfuege_nach(s: &Seite, kasten: [f64; 4]) -> Option<usize> {
    felder(s)
        .iter()
        .enumerate()
        .filter(|(_, f)| {
            let k = f.kasten;
            let darueber = k[3] <= kasten[1];
            let daneben = k[1] < kasten[3] && kasten[1] < k[3] && k[0] < kasten[0];
            darueber || daneben
        })
        .map(|(i, _)| i)
        .max()
}

/// Ein Feld gilt als überdeckt, wenn mindestens dieser Anteil seiner Fläche im neuen Rahmen
/// liegt (Ruling R87).
pub const ERSETZT_AB: f64 = 0.5;

fn flaeche(k: [f64; 4]) -> f64 {
    (k[2] - k[0]).max(0.0) * (k[3] - k[1]).max(0.0)
}

/// Anteil der Fläche von `k`, der in `rahmen` liegt (0 bei leerem `k`).
pub fn anteil_im_rahmen(k: [f64; 4], rahmen: [f64; 4]) -> f64 {
    let a = flaeche(k);
    if a <= 0.0 {
        return 0.0;
    }
    flaeche([
        k[0].max(rahmen[0]),
        k[1].max(rahmen[1]),
        k[2].min(rahmen[2]),
        k[3].min(rahmen[3]),
    ]) / a
}

/// Neue leere Zeile mit der Lage des Vorschlags im Feld `feld`.
fn vorschlag_zeile(v: &LageVorschlag, feld: &str) -> Value {
    let k = |x: f64| Value::from(js_fest(x.clamp(0.0, 1.0), 4));
    let mut z = Map::new();
    z.insert("n".into(), Value::Null);
    z.insert("y".into(), k(v.y));
    z.insert("x0".into(), k(v.x0.min(v.x1)));
    z.insert("x1".into(), k(v.x0.max(v.x1)));
    z.insert("feld".into(), Value::String(feld.to_owned()));
    z.insert("text".into(), Value::String(String::new()));
    Value::Object(z)
}

/// **Rahmen ziehen** (Ruling R87): legt ein neues Feld mit `kasten` an und **ersetzt** jedes
/// Feld, dessen Fläche zu mindestens [`ERSETZT_AB`] im Rahmen liegt: Seine Zeilen wandern ins
/// neue Feld (Text und Lage bleiben), das alte Feld entfällt; seine eigenen Schlüssel außer
/// `id` und `kasten` gehen auf das neue über (Ruling R64; widersprechen sie einem schon
/// übertragenen, bleibt das alte Feld mit seinen Zeilen stehen). Danach bekommen die Zeilen des
/// neuen Feldes die Lage der Vorschläge `vorschlag` (Zeilen aus dem Foto im Rahmen, oben →
/// unten), zugeordnet wie bei „Felder und Zeilen aus dem Foto …“ ([`zuordnen`]): Zeile mit
/// Vorschlag → seine Lage; Vorschlag ohne Zeile → neue leere Zeile; Zeile ohne Vorschlag
/// behält Text und alte Lage. **Kein Text geht verloren**, keine Zeile wird gelöscht.
/// Lesereihenfolge: hinter dem Feld aus [`einfuege_nach`]; am Ende [`ordnen`] (Nummern und
/// Verweise ziehen mit). Ergebnis: die `id` des neuen Feldes; [`FeldFehler::Fehlt`] bei einem
/// leeren Rahmen (nichts geändert).
pub fn felder_ersetzen(
    s: &mut Seite,
    kasten: [f64; 4],
    vorschlag: &[LageVorschlag],
) -> Result<String, FeldFehler> {
    let r = |v: f64| js_fest(v.clamp(0.0, 1.0), 4);
    let k = [
        r(kasten[0].min(kasten[2])),
        r(kasten[1].min(kasten[3])),
        r(kasten[0].max(kasten[2])),
        r(kasten[1].max(kasten[3])),
    ];
    if flaeche(k) <= 0.0 {
        return Err(FeldFehler::Fehlt);
    }
    let alt = zuordnung(s);
    let vorher = felder(s);
    let nach = einfuege_nach(s, k);
    if !materialisieren(s) {
        return Err(FeldFehler::Fehlt);
    }
    let mut belegt = alle_ids(s);
    let mut neu_obj = neues_feld(&mut belegt, k);
    let neu_id = id_von(&neu_obj).unwrap_or_default().to_owned();
    // überdeckte Felder; eigene Schlüssel (R64) gehen über, ein Widerspruch behält das Feld
    let mut ersetzt = vec![false; vorher.len()];
    {
        let liste = felder_mut(s);
        for (f, feld) in vorher.iter().enumerate() {
            if anteil_im_rahmen(feld.kasten, k) < ERSETZT_AB {
                continue;
            }
            let Some(o) = liste.get(f).and_then(Value::as_object) else {
                continue;
            };
            let ziel = neu_obj.as_object_mut().expect("neues Feld ist ein Objekt");
            let eigene: Vec<(&String, &Value)> = o
                .iter()
                .filter(|(k, _)| !matches!(k.as_str(), "id" | "kasten"))
                .collect();
            if eigene
                .iter()
                .all(|(k, v)| ziel.get(*k).is_none_or(|w| w == *v))
            {
                for (k, v) in eigene {
                    ziel.entry(k.clone()).or_insert_with(|| v.clone());
                }
                ersetzt[f] = true;
            }
        }
    }
    // neues Feld an seine Stelle, überdeckte heraus
    let pos = nach.map_or(0, |f| f + 1).min(vorher.len());
    let mut liste: Vec<Option<Value>> = std::mem::take(felder_mut(s))
        .into_iter()
        .map(Some)
        .collect();
    liste.insert(pos, Some(neu_obj));
    let mut stelle: Vec<Option<usize>> = Vec::with_capacity(liste.len());
    let mut behalten = Vec::with_capacity(liste.len());
    for (j, v) in liste.into_iter().enumerate() {
        let f_alt = if j == pos {
            None
        } else if j < pos {
            Some(j)
        } else {
            Some(j - 1)
        };
        if f_alt.is_some_and(|f| ersetzt[f]) {
            stelle.push(None);
            continue;
        }
        stelle.push(Some(behalten.len()));
        behalten.push(v.expect("jedes Feld einmal"));
    }
    let neu_index = stelle[pos].expect("das neue Feld bleibt");
    *felder_mut(s) = behalten;
    let index_von = |f: usize| -> usize {
        if ersetzt[f] {
            neu_index
        } else {
            stelle[if f < pos { f } else { f + 1 }].expect("bleibt")
        }
    };
    let soll: Vec<Option<usize>> = alt.iter().map(|&f| Some(index_von(f))).collect();
    umordnen(s, &soll);

    // Zeilen des neuen Feldes gegen die Vorschläge (wie `zuordnen`, auf einer Seite nur aus
    // diesen Zeilen)
    let zuo = zuordnung(s);
    let im_feld: Vec<usize> = (0..zuo.len()).filter(|&i| zuo[i] == neu_index).collect();
    let mut vs: Vec<LageVorschlag> = vorschlag.to_vec();
    vs.sort_by(|p, q| p.y.total_cmp(&q.y));
    let mut probe = s.clone();
    {
        let z = zeilen_mut(&mut probe);
        let nur: Vec<Value> = im_feld.iter().map(|&i| z[i].clone()).collect();
        *z = nur;
    }
    let l = Layout {
        bloecke: vec![Block {
            kasten: k,
            zeilen: vs.clone(),
        }],
        doppelseite: false,
        bund: None,
    };
    let (_, paare) = zuordnen(&probe, &l);
    // neue Reihenfolge: Zeilen vor dem Feld, das Feld nach den Paaren, Zeilen danach
    let anfang = im_feld
        .first()
        .copied()
        .unwrap_or_else(|| zuo.iter().filter(|&&f| f < neu_index).count());
    let ende = anfang + im_feld.len();
    let alt_schluessel = schluessel_der_zeilen(s);
    let mut zeilen: Vec<Option<Value>> = std::mem::take(zeilen_mut(s))
        .into_iter()
        .map(Some)
        .collect();
    let mut neu_zeilen: Vec<Value> = Vec::with_capacity(zeilen.len() + vs.len());
    let mut alt_neu: Vec<Option<String>> = Vec::with_capacity(zeilen.len() + vs.len());
    let mut lagen: Vec<(usize, LageVorschlag)> = Vec::new();
    for i in 0..anfang {
        neu_zeilen.push(zeilen[i].take().unwrap_or(Value::Null));
        alt_neu.push(alt_schluessel[i].clone());
    }
    let mut gesehen = vec![false; im_feld.len()];
    for (z, v) in &paare {
        match (z, v) {
            (Some(t), v) if *t < im_feld.len() && !gesehen[*t] => {
                gesehen[*t] = true;
                let i = im_feld[*t];
                if let Some((_, v)) = v {
                    lagen.push((neu_zeilen.len(), v.clone()));
                }
                neu_zeilen.push(zeilen[i].take().unwrap_or(Value::Null));
                alt_neu.push(alt_schluessel[i].clone());
            }
            (None, Some((_, v))) => {
                neu_zeilen.push(vorschlag_zeile(v, &neu_id));
                alt_neu.push(None);
            }
            _ => {}
        }
    }
    // nie eine Zeile verlieren: was in den Paaren fehlt, ans Ende des Feldes
    for (t, &i) in im_feld.iter().enumerate() {
        if !gesehen[t] {
            neu_zeilen.push(zeilen[i].take().unwrap_or(Value::Null));
            alt_neu.push(alt_schluessel[i].clone());
        }
    }
    for i in ende..zeilen.len() {
        neu_zeilen.push(zeilen[i].take().unwrap_or(Value::Null));
        alt_neu.push(alt_schluessel[i].clone());
    }
    *zeilen_mut(s) = neu_zeilen;
    umnummerieren(s, &alt_neu, |_| {}, false);
    for (i, v) in lagen {
        lage_setzen(
            s,
            i,
            Lage {
                y: v.y,
                x0: Some(v.x0),
                x1: Some(v.x1),
            },
        );
    }
    ordnen(s);
    Ok(neu_id)
}

// ---------- Werkzeuge für Sonderfälle (Task 25n, Ruling R95) ----------

/// Kürzeste Sehne (Bruchteil der Breite), die „Zeile nachzeichnen“ als Zeile nimmt.
pub const NACHZEICHNEN_MIN: f64 = 0.01;
/// Höchstens so viele Punkte bekommt die `grundlinie` einer nachgezeichneten Zeile.
pub const NACHZEICHNEN_PUNKTE: usize = 24;

/// „Zeile nachzeichnen“: legt aus den gezogenen Punkten (`[x, y]`, Bruchteile, in
/// Zugrichtung) eine neue leere Zeile an. Ihre `grundlinie` sind die Punkte (von links nach
/// rechts, auf höchstens [`NACHZEICHNEN_PUNKTE`] ausgedünnt, 4 Stellen); `y` ist die Mitte
/// der Sehne (erster → letzter Punkt), `x0`/`x1` der linke und rechte Rand – gerade nach der
/// Sehne, keine Biegung. Die Zeile gehört zum Feld unter dem **ersten** Punkt (sonst zum Feld
/// der Zeile davor) und steht dort nach ihrer Höhe zwischen den Zeilen des Feldes; danach
/// [`ordnen`]. `None` (nichts geändert), wenn die Sehne kürzer als [`NACHZEICHNEN_MIN`] ist.
pub fn zeile_nachzeichnen(s: &mut Seite, punkte: &[[f64; 2]]) -> Option<usize> {
    let r = |v: f64| js_fest(v.clamp(0.0, 1.0), 4);
    let mut p: Vec<[f64; 2]> = punkte
        .iter()
        .filter(|q| q[0].is_finite() && q[1].is_finite())
        .map(|q| [r(q[0]), r(q[1])])
        .collect();
    let (erst, letzt) = (*p.first()?, *p.last()?);
    if (letzt[0] - erst[0]).hypot(letzt[1] - erst[1]) < NACHZEICHNEN_MIN {
        return None;
    }
    // Feld unter dem Anfang (beim kleinsten, wenn mehrere ihn decken); nur auf einer Seite
    // mit `felder` (sonst ist die ganze Seite ein Feld, `felder` wird nicht angelegt)
    let flaeche = |k: &[f64; 4]| (k[2] - k[0]) * (k[3] - k[1]);
    let feld = liste(s).is_some().then(|| felder(s)).and_then(|alle| {
        alle.iter()
            .enumerate()
            .filter(|(_, f)| {
                let k = f.kasten;
                erst[0] >= k[0] && erst[0] <= k[2] && erst[1] >= k[1] && erst[1] <= k[3]
            })
            .min_by(|(_, a), (_, b)| flaeche(&a.kasten).total_cmp(&flaeche(&b.kasten)))
            .map(|(i, _)| i)
    });
    if letzt[0] < erst[0] {
        p.reverse();
    }
    // ausdünnen: Anfang, Ende und gleichmäßig dazwischen
    if p.len() > NACHZEICHNEN_PUNKTE {
        let n = p.len() - 1;
        p = (0..NACHZEICHNEN_PUNKTE)
            .map(|k| p[k * n / (NACHZEICHNEN_PUNKTE - 1)])
            .collect();
    }
    p.dedup();
    let (a, e) = (p[0], p[p.len() - 1]);
    let y = r((a[1] + e[1]) / 2.0);
    let x0 = p.iter().map(|q| q[0]).fold(f64::INFINITY, f64::min);
    let x1 = p.iter().map(|q| q[0]).fold(f64::NEG_INFINITY, f64::max);
    // Stelle: im Feld nach der Höhe (ohne Feld: unter den Zeilen der Seite); [`ordnen`]
    // bringt sie danach zu ihrem Feld
    let zuo = zuordnung(s);
    let im_feld: Vec<usize> = (0..s.zeilen_anzahl())
        .filter(|&i| feld.is_none_or(|f| zuo.get(i) == Some(&f)))
        .collect();
    let hoehe = |i: usize| s.zeile(i).and_then(|z| z.get("y")).and_then(Value::as_f64);
    let nach = match im_feld
        .iter()
        .copied()
        .filter(|&i| hoehe(i).is_some_and(|zy| zy <= y))
        .max()
    {
        Some(n) => Some(n),
        None => match im_feld.first() {
            Some(&f) => f.checked_sub(1),
            None => s.zeilen_anzahl().checked_sub(1),
        },
    };
    let feld_id = feld.and_then(|f| id_sichern(s, f));
    let i = crate::zeilen_bearbeiten::zeile_einfuegen(
        s,
        nach,
        Some(Lage {
            y,
            x0: Some(x0),
            x1: Some(x1),
        }),
    );
    let z = s.zeile_mut(i)?;
    let gl = Value::Array(
        p.iter()
            .map(|q| Value::Array(vec![Value::from(q[0]), Value::from(q[1])]))
            .collect(),
    );
    setzen_nach(z, "grundlinie", gl, &["n", "y", "x0", "x1"]);
    let id_neu = feld_id.clone();
    if let Some(id) = feld_id {
        feld_setzen(z, id);
    }
    // die neue Zeile merken (ordnen kann sie verschieben)
    let marke = "\u{0}nachgezeichnet";
    z.insert(marke.into(), Value::Bool(true));
    if id_neu.is_some() {
        ordnen(s);
    }
    let j = (0..s.zeilen_anzahl()).find(|&k| s.zeile(k).is_some_and(|z| z.contains_key(marke)))?;
    s.zeile_mut(j)?.shift_remove(marke);
    Some(j)
}

/// Lagefelder, die „Löschen“ an einer Zeile mit Text entfernt (`feld` und `seite_teil`
/// bleiben: sie ordnen die Zeile ein).
const LAGE_DER_ZEILE: [&str; 5] = ["y", "x0", "x1", "grundlinie", "spalten"];

/// Was „Löschen“ mit einer Zeile getan hat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZeileWeg {
    /// Die leere Zeile ist entfernt.
    Geloescht,
    /// Die Zeile hat Inhalt: sie bleibt mit allem Text, nur ihre Lage im Foto ist weg
    /// („ohne Lage“).
    OhneLage,
    /// Nichts geändert (keine solche Zeile, oder schon ohne Lage).
    Nichts,
}

/// „Löschen“ einer erkannten Zeile im Foto (Werkzeug „Felder“): eine leere Zeile (nur Lage,
/// `n`, `id`, `feld`, kein Text) fällt weg ([`crate::zeilen_bearbeiten::zeile_loeschen`],
/// Nummern und Verweise ziehen mit); eine Zeile mit Inhalt behält alles und verliert nur
/// ihre Lage ([`LAGE_DER_ZEILE`] mit `shift_remove`) – nie geht Text verloren.
pub fn zeile_im_foto_loeschen(s: &mut Seite, i: usize) -> ZeileWeg {
    if i >= s.zeilen_anzahl() {
        return ZeileWeg::Nichts;
    }
    if leer(s, i) {
        crate::zeilen_bearbeiten::zeile_loeschen(s, i);
        return ZeileWeg::Geloescht;
    }
    let Some(z) = s.zeile_mut(i) else {
        return ZeileWeg::Nichts;
    };
    let mut weg = false;
    for k in LAGE_DER_ZEILE {
        weg |= z.shift_remove(k).is_some();
    }
    if weg {
        ZeileWeg::OhneLage
    } else {
        ZeileWeg::Nichts
    }
}

/// Drehung der Seite in Grad im Uhrzeigersinn (`drehung`, wie `seite.py --drehung`: so ist
/// die Arbeitskopie aus dem Original gedreht): 0, 90, 180 oder 270; fehlt sie oder ist sie
/// ungültig, 0.
pub fn drehung(s: &Seite) -> u16 {
    s.doc()
        .get("drehung")
        .and_then(Value::as_f64)
        .filter(|d| d.is_finite() && d.rem_euclid(90.0) == 0.0)
        .map_or(0, |d| d.rem_euclid(360.0) as u16)
}

/// Ein gedrehter Wert: ganze Zahlen bleiben ganz (wie sie standen), sonst auf 10 Stellen
/// gerundet – so ist zweimal 180° wieder genau die alte Zahl (`1 − (1 − x)`).
fn gedreht_zahl(alt: &Value, neu: f64) -> Value {
    if (alt.is_i64() || alt.is_u64()) && neu.fract() == 0.0 {
        return Value::from(neu as i64);
    }
    Value::from(js_fest(neu, 10))
}

/// Punkt `[x, y]` gedreht (im Uhrzeigersinn um `grad`).
fn punkt_drehen(grad: u16, x: f64, y: f64) -> (f64, f64) {
    match grad {
        90 => (1.0 - y, x),
        180 => (1.0 - x, 1.0 - y),
        270 => (y, 1.0 - x),
        _ => (x, y),
    }
}

/// Ein Punkt `[x, y]` als Wert, gedreht; anderes bleibt.
fn punkt_wert_drehen(grad: u16, v: &mut Value) {
    if let Some(a) = v.as_array_mut()
        && a.len() == 2
        && let (Some(x), Some(y)) = (a[0].as_f64(), a[1].as_f64())
    {
        let (nx, ny) = punkt_drehen(grad, x, y);
        let (vx, vy) = (gedreht_zahl(&a[0], nx), gedreht_zahl(&a[1], ny));
        a[0] = vx;
        a[1] = vy;
    }
}

/// Ein Kasten `[x0, y0, x1, y1]` als Wert, gedreht (Ecken wieder geordnet); anderes bleibt.
fn kasten_wert_drehen(grad: u16, v: &mut Value) {
    let Some(a) = v.as_array_mut() else { return };
    if a.len() != 4 {
        return;
    }
    let Some(k): Option<Vec<f64>> = a.iter().map(Value::as_f64).collect() else {
        return;
    };
    // die Ecke jedes neuen Werts: aus welchem alten Wert (Index) und ob gespiegelt (1 − v)
    let quelle: [(usize, bool); 4] = match grad {
        90 => [(3, true), (0, false), (1, true), (2, false)],
        180 => [(2, true), (3, true), (0, true), (1, true)],
        270 => [(1, false), (2, true), (3, false), (0, true)],
        _ => return,
    };
    let alt = a.clone();
    for (n, &(i, spiegel)) in quelle.iter().enumerate() {
        let w = if spiegel { 1.0 - k[i] } else { k[i] };
        a[n] = gedreht_zahl(&alt[i], w);
    }
}

/// Punktliste `[[x, y], …]` gedreht; bei 180° umgekehrt (eine Grundlinie läuft wieder von
/// links nach rechts), wenn `umkehren`.
fn punkte_drehen(grad: u16, v: &mut Value, umkehren: bool) {
    let Some(a) = v.as_array_mut() else { return };
    for p in a.iter_mut() {
        punkt_wert_drehen(grad, p);
    }
    if umkehren && grad == 180 {
        a.reverse();
    }
}

/// Die Bildangaben in einer Liste von Objekten (unsichere Stellen, Belege, Rahmen,
/// Ausschnitte): `kasten`, `umriss` und (nur bei 180°) `x`.
fn objekte_drehen(grad: u16, v: Option<&mut Value>) {
    let Some(a) = v.and_then(Value::as_array_mut) else {
        return;
    };
    for o in a.iter_mut().filter_map(Value::as_object_mut) {
        if let Some(k) = o.get_mut("kasten") {
            kasten_wert_drehen(grad, k);
        }
        if let Some(u) = o.get_mut("umriss") {
            punkte_drehen(grad, u, false);
        }
        if grad == 180
            && let Some(x) = o.get_mut("x")
            && let Some(w) = x.as_f64()
        {
            *x = gedreht_zahl(x, 1.0 - w);
        }
    }
}

/// Lage einer Zeile gedreht: `y`/`x0`/`x1` als Kasten der Zeile, `grundlinie` Punkt für
/// Punkt (bei 90°/270° wird aus der Sehne `[x0, y] → [x1, y]` eine `grundlinie`, damit die
/// Richtung der Zeile bleibt), `spalten` bei 180° gespiegelt und umgekehrt (bei 90°/270°
/// gibt es keine Spalten einer senkrechten Zeile: sie fallen weg), `seite_teil` bei 180°
/// links ↔ rechts, Bildangaben in `unsicher`, `aufgeloest`, `kurzschrift_rahmen`,
/// `ausschnitte`.
fn zeile_drehen(grad: u16, z: &mut Map<String, Value>) {
    let zahl = |z: &Map<String, Value>, k: &str| z.get(k).and_then(Value::as_f64);
    let (y, x0, x1) = (zahl(z, "y"), zahl(z, "x0"), zahl(z, "x1"));
    // 90°/270°: ohne `grundlinie` wird die Sehne der Zeile ihre Grundlinie (ohne `x0`/`x1`
    // über die ganze Breite, Fix-Runde I2), damit Richtung und Lage erhalten bleiben
    if grad != 180
        && !z.contains_key("grundlinie")
        && let Some(y) = y
    {
        let sehne = Value::Array(vec![
            Value::Array(vec![Value::from(x0.unwrap_or(0.0)), Value::from(y)]),
            Value::Array(vec![Value::from(x1.unwrap_or(1.0)), Value::from(y)]),
        ]);
        setzen_nach(z, "grundlinie", sehne, &["n", "y", "x0", "x1"]);
    }
    if let Some(g) = z.get_mut("grundlinie") {
        punkte_drehen(grad, g, true);
    }
    match grad {
        180 => {
            if let Some(y) = y {
                let v = gedreht_zahl(&z["y"], 1.0 - y);
                z.insert("y".into(), v);
            }
            match (x0, x1) {
                (Some(a), Some(b)) => {
                    let (va, vb) = (
                        gedreht_zahl(&z["x1"], 1.0 - b),
                        gedreht_zahl(&z["x0"], 1.0 - a),
                    );
                    z.insert("x0".into(), va);
                    z.insert("x1".into(), vb);
                }
                (Some(a), None) => {
                    let v = gedreht_zahl(&z["x0"], 1.0 - a);
                    z.insert("x0".into(), v);
                }
                (None, Some(b)) => {
                    let v = gedreht_zahl(&z["x1"], 1.0 - b);
                    z.insert("x1".into(), v);
                }
                (None, None) => {}
            }
            if let Some(sp) = z.get_mut("spalten").and_then(Value::as_array_mut) {
                for v in sp.iter_mut() {
                    if let Some(w) = v.as_f64() {
                        *v = gedreht_zahl(v, 1.0 - w);
                    }
                }
                sp.reverse();
            }
            if let Some(t) = z.get_mut("seite_teil") {
                match t.as_str() {
                    Some("links") => *t = Value::from("rechts"),
                    Some("rechts") => *t = Value::from("links"),
                    _ => {}
                }
            }
        }
        _ => {
            // senkrecht: die Zeile läuft längs ihrer neuen Grundlinie; `y`/`x0`/`x1` aus
            // deren Sehne
            let gl: Option<Vec<(f64, f64)>> =
                z.get("grundlinie").and_then(Value::as_array).map(|a| {
                    a.iter()
                        .filter_map(|p| {
                            let p = p.as_array()?;
                            Some((p.first()?.as_f64()?, p.get(1)?.as_f64()?))
                        })
                        .collect()
                });
            if let Some(g) = gl.filter(|g| g.len() >= 2) {
                let (a, e) = (g[0], g[g.len() - 1]);
                let lo = g.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
                let hi = g.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
                // `y` aus der Sehne; `x0`/`x1` nur, wo die Zeile sie hat
                if z.contains_key("y") {
                    let v = gedreht_zahl(&z["y"], (a.1 + e.1) / 2.0);
                    z.insert("y".into(), v);
                }
                if z.contains_key("x0") {
                    let v = gedreht_zahl(&z["x0"], lo);
                    z.insert("x0".into(), v);
                }
                if z.contains_key("x1") {
                    let v = gedreht_zahl(&z["x1"], hi);
                    z.insert("x1".into(), v);
                }
                // Steht die Zeile wieder waagerecht und ist die Grundlinie genau ihre Sehne
                // (`[x0 | 0, y] → [x1 | 1, y]`), war sie nur beim Drehen angelegt: weg (so gibt
                // 90° und zurück die Seite byte-gleich)
                let sehne_x = (zahl(z, "x0").unwrap_or(0.0), zahl(z, "x1").unwrap_or(1.0));
                if g.len() == 2 && a.1 == e.1 && zahl(z, "y") == Some(a.1) && (a.0, e.0) == sehne_x
                {
                    crate::seite::entfernen(z, "grundlinie");
                }
            }
            crate::seite::entfernen(z, "spalten");
        }
    }
    for k in [
        "unsicher",
        "aufgeloest",
        "kurzschrift_rahmen",
        "ausschnitte",
    ] {
        objekte_drehen(grad, z.get_mut(k));
    }
}

/// „Foto drehen“ (Task 25n): dreht die Seite um `grad` (90, 180 oder 270) im Uhrzeigersinn.
/// Neue `drehung` = alte + `grad` (an ihrer Stelle; eine neue vor `zuschnitt`/`felder`/
/// `zeilen`; ergibt sich 0 und gab es keine, bleibt sie weg). Alle Lagen drehen mit, damit
/// sie auf der gedrehten Arbeitskopie wieder auf derselben Schrift liegen: `felder[].kasten`
/// (und `umriss`), `zuschnitt`, `bund` (180°), jede Zeile ([`zeile_drehen`]). Text und alle
/// übrigen Felder bleiben. Zweimal 180° gibt die Seite byte-gleich zurück (ganze Zahlen
/// bleiben ganz, sonst 10 Stellen). Anderes als 90/180/270: nichts.
pub fn foto_drehen(s: &mut Seite, grad: u16) {
    if !matches!(grad, 90 | 180 | 270) {
        return;
    }
    let neu = (drehung(s) + grad) % 360;
    let d = s.doc_mut();
    // eine `drehung`, die diese Funktion selbst angelegt hat (direkt vor `zuschnitt`/`felder`/
    // `zeilen`), fällt bei 0 wieder weg; eine aus `seite.py` (dort steht sie weiter vorn)
    // bleibt mit 0 – so ist zweimal 180° in beiden Fällen byte-gleich
    let selbst_angelegt = |d: &Map<String, Value>| {
        let keys: Vec<&String> = d.keys().collect();
        keys.iter()
            .position(|k| *k == "drehung")
            .and_then(|i| keys.get(i + 1))
            .is_none_or(|k| matches!(k.as_str(), "zuschnitt" | "felder" | "zeilen"))
    };
    if d.contains_key("drehung") {
        if neu == 0 && selbst_angelegt(d) {
            crate::seite::entfernen(d, "drehung");
        } else {
            d.insert("drehung".into(), Value::from(neu));
        }
    } else {
        let stelle = d
            .keys()
            .position(|k| k == "zuschnitt" || k == "felder" || k == "zeilen")
            .unwrap_or(d.len());
        d.shift_insert(stelle, "drehung".into(), Value::from(neu));
    }
    if let Some(z) = d.get_mut("zuschnitt") {
        kasten_wert_drehen(grad, z);
    }
    if grad == 180
        && let Some(b) = d.get_mut("bund")
        && let Some(w) = b.as_f64()
    {
        *b = gedreht_zahl(b, 1.0 - w);
    }
    // Spaltenanfänge der Seite wie `spalten` einer Zeile (180°: gespiegelt und umgekehrt;
    // 90°/270°: bleiben, eine senkrechte Seite hat keine)
    if grad == 180
        && let Some(t) = d.get_mut("tabstopps").and_then(Value::as_array_mut)
    {
        for v in t.iter_mut() {
            if let Some(w) = v.as_f64() {
                *v = gedreht_zahl(v, 1.0 - w);
            }
        }
        t.reverse();
    }
    if let Some(fs) = d.get_mut("felder").and_then(Value::as_array_mut) {
        for f in fs.iter_mut().filter_map(Value::as_object_mut) {
            if let Some(k) = f.get_mut("kasten") {
                kasten_wert_drehen(grad, k);
            }
            if let Some(u) = f.get_mut("umriss") {
                punkte_drehen(grad, u, false);
            }
        }
    }
    for i in 0..s.zeilen_anzahl() {
        if let Some(z) = s.zeile_mut(i) {
            zeile_drehen(grad, z);
        }
    }
}
