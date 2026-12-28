//! Zusatz „Einträge“ (Task 31): die Einträge einer Seite (`eintraege`, `summen`), wie der
//! Apparat der Web-App (`eintragHTML`, `bindeEintraege`, `aktion("neuE")`,
//! `seitenApparat`, pruefen.html:1609-1716).
//!
//! * Reiter „Einträge“ der gewählten Zeile: je Eintrag eine Karte ([`super::eintrag_karte`]) mit
//!   den Feldern seiner Art ([`lesepult_kern::eintragsarten`]).
//! * Werkzeug „Eintrag hinzufügen“ (wie `aktion("neuE")`): neuer Eintrag zur gewählten
//!   Zeile, nach seinen Zeilen einsortiert.
//! * Reiter „Seite“, Abschnitt „Summen“ mit ✓ (stimmt) bzw. ≠ (weicht ab).
//! * Nach einer Wortänderung ziehen die Personen der Einträge der Zeile nach (nur ganze
//!   Wörter, R81). Zeilenverweise beim Neunummerieren zieht der Kern (`neu_nummerieren`)
//!   schon mit; der Zusatz tut dabei nichts (sonst verschöben sie sich doppelt).
//!
//! Jede Änderung geht über `seite_aendern` (ein Rückgängig-Schritt); Entfernen nur mit
//! `shift_remove`; unbekannte Felder bleiben.

use std::collections::{BTreeMap, BTreeSet};

use gestalt::{hinweis, pfad, stil, symbole};
use iced::widget::{Column, button, operation, row, text};
use iced::{Alignment, Element, Length, Task};
use lesepult_kern::eintragsarten::{
    Arten, FEST_PERSON, bestaetigen, eigenen_wert_setzen, von_ki_vergessen,
};
use lesepult_kern::seite::Seite;
use lesepult_kern::zusatz::ZusatzId;
use serde_json::{Map, Value, json};

use super::kontext::{Kontext, KontextMut};
use super::uebernehmen::{self, GANZER_NAME, Ziel};
use super::{Feld, FeldEbene, InspektorTab, Werkzeug, Zusatz, ZusatzNachricht};
use crate::app::{Message, Workspace};
use crate::aufbereiten::anzeige;
use crate::eintragsarten::ArtenNachricht;
use crate::fundstellen::{wort_ersetzen, wort_treffer};
use crate::hilfe;
use crate::inspektor::{InspektorReiter, gewaehlte_zeile};
use crate::pruefen::OffeneSeite;

/// Arten eines Eintrags (Auswahl „Art“).
pub const ARTEN: [&str; 8] = [
    "Taufe",
    "Tod",
    "Trauung",
    "Konfirmation",
    "Jahrtag",
    "Statistik",
    "Notiz",
    "Buchbeschreibung",
];

/// Tooltip des Werkzeugs und des Knopfes „Eintrag hinzufügen“.
pub const NEU_TIPP: sprache::Wort = sprache::Wort::neu(
    "Neuen Eintrag zur gewählten Zeile anlegen",
    "Create a new entry for the selected line",
);
/// Tooltip des Feldes „Zeilen“.
pub const ZEILEN_TIPP: sprache::Wort = sprache::Wort::neu(
    "Nummern der Zeilen, zu denen der Eintrag gehört (getrennt durch Komma oder Leerzeichen)",
    "Numbers of the lines the entry belongs to (separated by commas or spaces)",
);
/// Meldung ohne gewählte Zeile.
pub const ERST_ZEILE: sprache::Wort = sprache::Wort::neu(
    "Erst eine Zeile wählen, dann „Eintrag hinzufügen“",
    "First select a line, then “Add entry”",
);

/// Woran ein Feld hängt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ort {
    Eintrag,
    /// Index der Person.
    Person(usize),
    /// Liste und Index ihrer Zeile.
    Zeile(String, usize),
}

/// Nachrichten des Zusatzes; der erste `usize` ist der Index in `eintraege`, ein zweiter der
/// der Person oder der Listenzeile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Nachricht {
    /// Auswahl „Art“ (Schlüssel).
    Art(usize, String),
    /// Eingabe in das Feld mit diesem Schlüssel („zeilen“ als Zahlenliste).
    Wert(usize, Ort, String, String),
    PersonNeu(usize),
    PersonWeg(usize, usize),
    /// Mit der Person davor tauschen.
    PersonHoch(usize, usize),
    /// Rolle „Andere …“: selbst eintippen.
    RolleFrei(usize, usize),
    ListeNeu(usize, String),
    ListeWeg(usize, String, usize),
    /// Felder einer Person (`None`: des Eintrags) öffnen, oder schließen, wenn sie offen sind.
    Oeffnen(usize, Option<usize>),
    /// „+ Beruf“: ein leeres Feld zeigen.
    Zeigen(usize, Ort, String),
    /// „Eintrag hinzufügen“ zur gewählten Zeile.
    Neu,
    /// Was die KI in diesem Eintrag ausgefüllt hat, stimmt.
    Bestaetigen(usize),
    /// Markierten Text der Spiegelseite in ein Feld übernehmen; `zeilen` sind die markierten.
    Uebernehmen {
        ziel: Ziel,
        feld: String,
        text: String,
        zeilen: Vec<usize>,
    },
    /// „Löschen“: erst die Rückfrage (noch einmal: Rückfrage schließen).
    Loeschen(usize),
    /// „Löschen“ in der Rückfrage.
    LoeschenBestaetigt(usize),
}

impl Nachricht {
    /// Ändert die Nachricht die Seite? (siehe `ZusatzNachricht::aendert_seite`)
    pub fn aendert_seite(&self) -> bool {
        !matches!(
            self,
            Nachricht::Loeschen(_)
                | Nachricht::Oeffnen(..)
                | Nachricht::Zeigen(..)
                | Nachricht::RolleFrei(..)
        )
    }

    /// Ein eigener Rückgängig-Schritt (ein Klick, eine Wahl), anders als Tippen.
    pub fn eigener_schritt(&self) -> bool {
        self.aendert_seite() && !matches!(self, Nachricht::Wert(..))
    }
}

pub(super) fn nachricht(n: Nachricht) -> Message {
    Message::Zusatz(ZusatzNachricht::Eintraege(n))
}

// ---------- Reine Funktionen ----------

/// Zeilen eines Eintrags aus dem Feld „Zeilen“ (getrennt durch Leerraum, Komma,
/// Semikolon, wie `data-ek="zeilen"`): ganze Zahlen als ganze Zahl, andere Zahlen als
/// Kommazahl; was keine Zahl ist, fällt weg.
pub fn zeilen_aus_text(t: &str) -> Vec<Value> {
    t.split(|c: char| c == ',' || c == ';' || c.is_whitespace())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<f64>().ok().filter(|v| v.is_finite()))
        .map(|v| {
            if v.fract() == 0.0 && v.abs() < 9.0e15 {
                Value::from(v as i64)
            } else {
                Value::from(v)
            }
        })
        .collect()
}

/// Die Zeilen eines Eintrags als Text („3, 4“).
pub fn zeilen_text(v: Option<&Value>) -> String {
    v.and_then(Value::as_array)
        .map(|l| {
            l.iter()
                .map(|x| match x {
                    Value::String(s) => s.clone(),
                    x => x.to_string(),
                })
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default()
}

/// Stimmt eine Summe? Wie `seitenApparat` (pruefen.html:1684): ja, wenn „angegeben“ oder
/// „gezählt“ fehlt oder beide gleich sind.
pub fn summe_stimmt(su: &Map<String, Value>) -> bool {
    let wert = |s: &str| su.get(s).filter(|v| !v.is_null());
    match (wert("angegeben"), wert("gezaehlt")) {
        (Some(a), Some(g)) => a == g || a.as_f64().is_some_and(|x| g.as_f64() == Some(x)),
        _ => true,
    }
}

/// `Math.min(...(e.zeilen || [Infinity]))` der Web-App: kleinste Zeile, ohne Zeilen
/// unendlich, mit etwas anderem als Zahlen `NaN`.
pub(super) fn kleinste_zeile(e: &Value) -> f64 {
    match e.get("zeilen") {
        None | Some(Value::Null) => f64::INFINITY,
        Some(Value::Array(l)) => l
            .iter()
            .try_fold(f64::INFINITY, |m, v| v.as_f64().map(|x| m.min(x)).ok_or(()))
            .unwrap_or(f64::NAN),
        Some(_) => f64::NAN,
    }
}

/// Was in einem neuen Eintrag schon steht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vorgabe {
    pub(super) art: String,
    /// Rolle der ersten Person.
    pub(super) rolle: Option<String>,
}

impl Default for Vorgabe {
    /// Wie die Web-App.
    fn default() -> Vorgabe {
        Vorgabe {
            art: "Tod".into(),
            rolle: Some("verstorben".into()),
        }
    }
}

impl Vorgabe {
    /// In einem Projekt mit eigenen Arten die des Eintrags davor (auf den ersten Zeilen einer
    /// Seite die des nächsten), sonst die erste.
    pub fn fuer(arten: &Arten, s: &Seite, zi: usize) -> Vorgabe {
        if !arten.eigene() {
            return Vorgabe::default();
        }
        let n = s.zeile(zi).and_then(|z| z.get("n")).and_then(Value::as_f64);
        let n = n.unwrap_or(f64::NAN);
        let eintraege = s.doc().get("eintraege").and_then(Value::as_array);
        let mut davor = None;
        for e in eintraege.into_iter().flatten() {
            if davor.is_some() && kleinste_zeile(e) > n {
                break;
            }
            davor = e.get("art").and_then(Value::as_str);
        }
        let art = davor
            .and_then(|k| arten.art(k))
            .filter(|a| !a.ausgeblendet)
            .or_else(|| arten.sichtbare().next());
        match art {
            Some(a) => Vorgabe {
                art: a.schluessel.clone(),
                rolle: (a.rollen.iter())
                    .find(|r| !r.ausgeblendet)
                    .map(|r| r.schluessel.clone()),
            },
            None => Vorgabe::default(),
        }
    }
}

/// Neuer Eintrag zur Zeile `zi` wie `aktion("neuE")` (pruefen.html:1665-1670): `nr` eins
/// über der größten; vor dem ersten Eintrag einsortiert, dessen kleinste Zeile hinter dieser liegt
/// (sonst ans Ende). Gibt den Index zurück; `None`, wenn die Zeile fehlt oder `eintraege` keine
/// Liste ist.
pub fn eintrag_neu(s: &mut Seite, zi: usize, v: Vorgabe) -> Option<usize> {
    let n = s.zeile(zi)?.get("n").cloned().unwrap_or(Value::Null);
    let nf = n.as_f64().unwrap_or(f64::NAN);
    let d = s.doc_mut();
    if !matches!(
        d.get("eintraege"),
        None | Some(Value::Null | Value::Array(_))
    ) {
        return None;
    }
    if !matches!(d.get("eintraege"), Some(Value::Array(_))) {
        d.insert("eintraege".into(), Value::Array(Vec::new()));
    }
    let Some(Value::Array(liste)) = d.get_mut("eintraege") else {
        return None;
    };
    let nr = liste
        .iter()
        .filter_map(|e| match e.get("nr")? {
            Value::Number(z) => z.as_f64(),
            Value::String(t) => t.trim().parse::<f64>().ok(),
            _ => None,
        })
        .filter(|v| v.is_finite())
        .fold(0.0_f64, f64::max)
        .floor() as i64
        + 1;
    let mut e = Map::new();
    e.insert("nr".into(), Value::from(nr));
    e.insert("art".into(), Value::String(v.art));
    e.insert("zeilen".into(), Value::Array(vec![n]));
    e.insert("datum".into(), Value::Null);
    e.insert("hausnummer".into(), Value::Null);
    let personen = v.rolle.map(|r| json!({ "rolle": r }));
    e.insert(
        "personen".into(),
        Value::Array(personen.into_iter().collect()),
    );
    e.insert("alter".into(), Value::Null);
    e.insert("ursache".into(), Value::Null);
    e.insert("bemerkung".into(), Value::Null);
    let pos = liste
        .iter()
        .position(|x| kleinste_zeile(x) > nf)
        .unwrap_or(liste.len());
    liste.insert(pos, Value::Object(e));
    Some(pos)
}

/// Personen der Einträge der Zeile `zi` nach einer Korrektur `alt` → `neu` nachziehen,
/// wie `personenNachziehen` (pruefen.html:2194-2203), aber nur **ganze Wörter** (R81): in
/// jedem Textfeld jeder Person die erste Variante, die als ganzes Wort vorkommt: `alt` →
/// `neu`, sonst `[?alt']` → `neu'`, sonst `alt'` → `neu'` (`'` = ohne `[?`, `]`, `_`, `⟨`,
/// `⟩`). Felder des Eintrags selbst bleiben. Gibt die Zahl der geänderten Felder zurück.
pub fn personen_nachziehen(s: &mut Seite, zi: usize, alt: &str, neu: &str) -> u32 {
    let Some(n) = s.zeile(zi).and_then(|z| z.get("n")).and_then(Value::as_f64) else {
        return 0;
    };
    let ohne = |t: &str| t.replace("[?", "").replace([']', '_', '⟨', '⟩'], "");
    let varianten = [
        (alt.to_owned(), neu.to_owned()),
        (format!("[?{}]", ohne(alt)), ohne(neu)),
        (ohne(alt), ohne(neu)),
    ];
    let mut zahl = 0;
    let Some(Value::Array(liste)) = s.doc_mut().get_mut("eintraege") else {
        return 0;
    };
    for e in liste.iter_mut().filter_map(Value::as_object_mut) {
        let gehoert = e
            .get("zeilen")
            .and_then(Value::as_array)
            .is_some_and(|l| l.iter().any(|v| v.as_f64() == Some(n)));
        if !gehoert {
            continue;
        }
        let Some(Value::Array(personen)) = e.get_mut("personen") else {
            continue;
        };
        for p in personen.iter_mut().filter_map(Value::as_object_mut) {
            for v in texte_mut(p) {
                let Value::String(t) = v else { continue };
                if let Some((x, y)) = varianten
                    .iter()
                    .find(|(x, _)| !x.is_empty() && !wort_treffer(t, x).is_empty())
                {
                    let (neu_t, z) = wort_ersetzen(t, x, y, &[]);
                    if z > 0 && neu_t != *t {
                        *t = neu_t;
                        zahl += 1;
                    }
                }
            }
        }
    }
    zahl
}

/// Die Texte einer Person, auch unter `werte`, ohne Kennung und Verweis auf die Person davor.
fn texte_mut(p: &mut Map<String, Value>) -> Vec<&mut Value> {
    let mut aus = Vec::new();
    for (k, v) in p.iter_mut() {
        match (k.as_str(), v) {
            ("id" | "folge", _) => {}
            ("werte", Value::Object(w)) => aus.extend(w.values_mut()),
            (_, v) => aus.push(v),
        }
    }
    aus
}

pub(super) fn als_text(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(v) => v.to_string(),
    }
}

// ---------- Zusatz ----------

/// Einträge.
#[derive(Debug, Default)]
pub struct Eintraege {
    /// Rückfrage „Eintrag n löschen?“: Seite und Index.
    pub(super) frage: Option<(String, usize)>,
    /// Zuletzt bearbeiteter Eintrag (Seite, Index): bleibt im Reiter, auch wenn man seine
    /// Zeilen gerade umtippt.
    zuletzt: Option<(String, usize)>,
    /// Feld „Zeilen“ beim Tippen (Seite, Eintrag, Text), damit „3, “ stehen bleibt.
    zeilen_puffer: Option<(String, usize, String)>,
    /// Offen zum Ausfüllen: Seite, Eintrag, Person (`None`: Angaben zum Eintrag).
    pub(super) offen: Option<(String, usize, Option<usize>)>,
    /// Felder, die dort auch leer zu sehen sind.
    pub(super) felder_an: BTreeSet<String>,
    /// Die Rolle dort wird eingetippt statt gewählt.
    pub(super) rolle_frei: bool,
}

/// `eintraege[e]` (ein Objekt).
fn eintrag_mut(s: &mut Seite, e: usize) -> Option<&mut Map<String, Value>> {
    s.doc_mut()
        .get_mut("eintraege")?
        .as_array_mut()?
        .get_mut(e)?
        .as_object_mut()
}

/// `eintraege[e].personen[p]` (ein Objekt).
fn person_mut(s: &mut Seite, e: usize, p: usize) -> Option<&mut Map<String, Value>> {
    eintrag_mut(s, e)?
        .get_mut("personen")?
        .as_array_mut()?
        .get_mut(p)?
        .as_object_mut()
}

fn personen_mut(s: &mut Seite, e: usize) -> Option<&mut Vec<Value>> {
    eintrag_mut(s, e)?.get_mut("personen")?.as_array_mut()
}

/// Setzt ein Feld. Leer wird bei den festen Feldern des Eintrags `null`, sonst fällt es weg.
pub(crate) fn wert_setzen(s: &mut Seite, e: usize, ort: &Ort, feld: &str, t: String) -> bool {
    const AM_EINTRAG: [&str; 5] = ["datum", "hausnummer", "alter", "ursache", "bemerkung"];
    const AN_PERSON: [&str; 4] = ["rolle", "vorname", "name", "folge"];
    let o = match ort {
        Ort::Eintrag => eintrag_mut(s, e),
        Ort::Person(p) => person_mut(s, e, *p),
        Ort::Zeile(l, i) => eintrag_mut(s, e)
            .and_then(|x| x.get_mut("listen")?.get_mut(l)?.get_mut(*i))
            .and_then(Value::as_object_mut),
    };
    let Some(o) = o else { return false };
    // Was ein Mensch ändert, ist nicht mehr von der KI.
    von_ki_vergessen(o, feld);
    match ort {
        Ort::Eintrag if feld == "zeilen" => {
            o.insert(feld.into(), Value::Array(zeilen_aus_text(&t)));
        }
        Ort::Eintrag if AM_EINTRAG.contains(&feld) => {
            let wert = if t.is_empty() {
                Value::Null
            } else {
                Value::String(t)
            };
            o.insert(feld.into(), wert);
        }
        Ort::Person(_) if AN_PERSON.contains(&feld) || FEST_PERSON.contains(&feld) => {
            if t.is_empty() {
                o.shift_remove(feld);
            } else {
                o.insert(feld.into(), Value::String(t));
            }
        }
        _ => eigenen_wert_setzen(o, feld, &t),
    }
    true
}

/// Neue Person am Ende. Ohne `rolle` bekommt sie die einzige Rolle der Art, sonst eine leere.
pub(crate) fn person_neu(
    s: &mut Seite,
    e: usize,
    arten: &Arten,
    rolle: Option<&str>,
) -> Option<usize> {
    let x = eintrag_mut(s, e)?;
    let art = x.get("art").and_then(Value::as_str).unwrap_or("");
    let mut rollen = (arten.art(art).into_iter())
        .flat_map(|a| &a.rollen)
        .filter(|r| !r.ausgeblendet);
    let einzige = match (rollen.next(), rollen.next()) {
        (Some(r), None) => r.schluessel.as_str(),
        _ => "",
    };
    let neu = json!({"rolle": rolle.unwrap_or(einzige)});
    if matches!(x.get("personen"), None | Some(Value::Null)) {
        x.insert("personen".into(), json!([]));
    }
    let l = x.get_mut("personen")?.as_array_mut()?;
    l.push(neu);
    Some(l.len() - 1)
}

fn folge_tauschen(l: &mut [Value], p: usize) {
    let folge = |v: &Value| v.get("folge").cloned();
    let (a, b) = (folge(&l[p - 1]), folge(&l[p]));
    for (i, f) in [(p - 1, b), (p, a)] {
        if let Some(o) = l[i].as_object_mut() {
            match f {
                Some(f) => {
                    o.insert("folge".into(), f);
                }
                None => {
                    o.shift_remove("folge");
                }
            }
        }
    }
}

/// Neue Zeile am Ende der Liste.
pub(crate) fn liste_neu(s: &mut Seite, e: usize, liste: &str) -> Option<usize> {
    let x = eintrag_mut(s, e)?;
    let listen = x.entry("listen").or_insert_with(|| json!({}));
    let zeilen = listen.as_object_mut()?.entry(liste);
    let zeilen = zeilen.or_insert_with(|| json!([])).as_array_mut()?;
    zeilen.push(json!({"werte": {}}));
    Some(zeilen.len() - 1)
}

/// Felder, die in der letzten Person des Eintrags ausgefüllt sind.
fn felder_davor(s: &Seite, e: usize) -> BTreeSet<String> {
    let person = (s.doc().get("eintraege"))
        .and_then(|l| l.get(e)?.get("personen")?.as_array()?.last()?.as_object());
    let werte = person.and_then(|p| p.get("werte")?.as_object());
    (person.into_iter().flatten())
        .chain(werte.into_iter().flatten())
        .filter(|(k, v)| {
            !matches!(k.as_str(), "id" | "rolle" | "folge" | "werte" | "von_ki") && !v.is_null()
        })
        .map(|(k, _)| k.clone())
        .collect()
}

/// Entfernt eine Listenzeile, mit der letzten auch die Liste.
fn liste_weg(s: &mut Seite, e: usize, liste: &str, i: usize) -> bool {
    let Some(x) = eintrag_mut(s, e) else {
        return false;
    };
    let Some(listen) = x.get_mut("listen").and_then(Value::as_object_mut) else {
        return false;
    };
    let Some(zeilen) = listen.get_mut(liste).and_then(Value::as_array_mut) else {
        return false;
    };
    if i >= zeilen.len() {
        return false;
    }
    zeilen.remove(i);
    if zeilen.is_empty() {
        listen.shift_remove(liste);
    }
    if listen.is_empty() {
        x.shift_remove("listen");
    }
    true
}

/// Ändert die Seite über den zentralen Weg, nur wenn `f` auf einer Kopie etwas ändert.
fn aendern(k: &mut KontextMut<'_>, text: &str, f: impl FnOnce(&mut Seite) -> bool) -> bool {
    let Some(vorher) = k.seite().map(|o| o.seite.clone()) else {
        return false;
    };
    let mut probe = vorher.clone();
    if !f(&mut probe) || probe == vorher {
        return false;
    }
    k.seite_aendern_als(text, |s| *s = probe)
}

impl Eintraege {
    /// Die Einträge, die der Reiter für die Zeile `zi` zeigt (Indizes).
    fn gezeigt(&self, o: &OffeneSeite, zi: usize) -> Vec<usize> {
        let n = o
            .seite
            .zeile(zi)
            .and_then(|z| z.get("n"))
            .and_then(Value::as_f64);
        let zuletzt = self
            .zuletzt
            .as_ref()
            .filter(|(rel, _)| *rel == o.rel)
            .map(|(_, e)| *e);
        o.seite
            .doc()
            .get("eintraege")
            .and_then(Value::as_array)
            .map(|l| {
                l.iter()
                    .enumerate()
                    .filter(|(i, e)| {
                        let gehoert = e.get("zeilen").and_then(Value::as_array).is_some_and(|z| {
                            z.iter().any(|v| v.as_f64().is_some() && v.as_f64() == n)
                        });
                        e.is_object() && (gehoert || Some(*i) == zuletzt)
                    })
                    .map(|(i, _)| i)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Text im Feld „Zeilen“; beim Tippen bleibt „3, “ stehen.
    pub(super) fn zeilen_eingabe(&self, rel: &str, i: usize, jetzt: Option<&Value>) -> String {
        match &self.zeilen_puffer {
            Some((r, j, t))
                if r == rel && *j == i && Some(&Value::Array(zeilen_aus_text(t))) == jetzt =>
            {
                t.clone()
            }
            _ => zeilen_text(jetzt),
        }
    }

    fn oeffnen(&mut self, offen: Option<(String, usize, Option<usize>)>) {
        self.offen = offen;
        self.felder_an.clear();
        self.rolle_frei = false;
    }
}

impl Zusatz for Eintraege {
    fn id(&self) -> ZusatzId {
        ZusatzId::Eintraege
    }

    fn name(&self) -> &'static str {
        tr!("Einträge", "Entries")
    }

    fn felder(&self) -> &'static [Feld] {
        &[
            Feld {
                ebene: FeldEbene::Seite,
                name: "eintraege",
            },
            Feld {
                ebene: FeldEbene::Seite,
                name: "summen",
            },
        ]
    }

    /// Seite „Einträge“ im Einstellungen-Fenster: die Arten des Projekts.
    fn einstellungen<'a>(&'a self, k: &Kontext<'a>) -> Option<Element<'a, Message>> {
        let namen = k.projekt.arten.sichtbare().map(|a| anzeige::art(&a.name));
        Some(
            Column::new()
                .spacing(12)
                .push(
                    row![
                        text(tr!("Eintragsarten", "Entry types"))
                            .size(15)
                            .font(stil::SANS_HALBFETT),
                        gestalt::info(tr!(
                            "Welche Arten von Einträgen es in diesem Projekt gibt und welche Angaben dazugehören",
                            "Which types of entries this project has and which details belong to them"
                        ))
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .push(crate::einstellungen::marken(namen))
                .push(
                    button(text(tr!("Bearbeiten …", "Edit …")).size(13))
                        .padding([6, 12])
                        .style(stil::knopf)
                        .on_press(Message::Eintragsarten(ArtenNachricht::Oeffnen)),
                )
                .into(),
        )
    }

    fn werkzeuge(&self, _k: &Kontext<'_>) -> Vec<Werkzeug> {
        vec![Werkzeug {
            pfad: symbole::EINTRAG_NEU,
            name: tr!("Eintrag hinzufügen", "Add entry"),
            hinweis: NEU_TIPP.t(),
            workspaces: &[Workspace::Abschreiben, Workspace::Pruefen],
            nachricht: Some(nachricht(Nachricht::Neu)),
        }]
    }

    fn uebernehmen<'a>(
        &'a self,
        k: &Kontext<'a>,
        ziel: Option<&Ziel>,
    ) -> Option<Element<'a, Message>> {
        self.uebernehmen_ansicht(k, ziel)
    }

    fn uebernehmen_taste(
        &self,
        k: &Kontext<'_>,
        ziel: Option<&Ziel>,
        griff: uebernehmen::Griff,
    ) -> Option<Message> {
        self.angebot_fuer(k, ziel)?.taste(griff)
    }

    /// Reiter „Einträge“ der gewählten Zeile.
    fn inspektor<'a>(&'a self, k: &Kontext<'a>) -> Option<InspektorTab<'a>> {
        let o = k.seite?;
        let zi = gewaehlte_zeile(o)?;
        let mut c = Column::new().spacing(10).width(Length::Fill);
        let gezeigt = self.gezeigt(o, zi);
        if gezeigt.is_empty() {
            c = c.push(
                text(tr!(
                    "Kein Eintrag zu dieser Zeile",
                    "No entry for this line"
                ))
                .size(13)
                .style(stil::text2),
            );
            c = c.push(
                text(trf!(
                    "Tipp: Text in der Spiegelseite markieren, dann {} oder Rechtsklick, „Übernehmen als“.",
                    "Tip: select text in the mirror page, then {} or right-click, “Use as”.",
                    hilfe::taste(hilfe::UEBERNEHMEN.t())
                ))
                .size(12)
                .style(stil::gedaempft),
            );
        }
        for i in gezeigt {
            if let Some(karte) = self.karte(&k.projekt.arten, o, i) {
                c = c.push(karte);
            }
        }
        c = c.push(hinweis(
            button(text(tr!("Eintrag hinzufügen", "Add entry")).size(12))
                .padding([3, 8])
                .style(stil::knopf)
                .on_press(nachricht(Nachricht::Neu)),
            NEU_TIPP.t(),
        ));
        Some(InspektorTab {
            titel: tr!("Einträge", "Entries").into(),
            symbol: pfad::PERSON,
            inhalt: c.into(),
        })
    }

    /// Reiter „Seite“: Summen mit ✓ (stimmt) oder ≠ (weicht ab).
    fn inspektor_abschnitt<'a>(
        &'a self,
        reiter: InspektorReiter,
        k: &Kontext<'a>,
    ) -> Option<Element<'a, Message>> {
        if reiter != InspektorReiter::Seite {
            return None;
        }
        let summen = k.seite?.seite.doc().get("summen")?.as_array()?;
        let summen: Vec<&Map<String, Value>> = summen.iter().filter_map(Value::as_object).collect();
        if summen.is_empty() {
            return None;
        }
        let zelle = |t: String, breite: f32| text(t).size(12).width(Length::Fixed(breite));
        let mut c = Column::new().spacing(4).push(
            text(tr!("Summen", "Totals"))
                .size(12)
                .font(stil::SANS_HALBFETT)
                .color(stil::GEDAEMPFT),
        );
        c = c.push(
            row![
                zelle(tr!("Zeitraum", "Period").into(), 70.0).style(stil::gedaempft),
                zelle(tr!("Art", "Type").into(), 56.0).style(stil::gedaempft),
                zelle(tr!("Angegeben", "Stated").into(), 64.0).style(stil::gedaempft),
                zelle(tr!("Gezählt", "Counted").into(), 60.0).style(stil::gedaempft),
            ]
            .spacing(4),
        );
        for su in summen {
            let ok = summe_stimmt(su);
            let gezaehlt = format!(
                "{} {}",
                als_text(su.get("gezaehlt")),
                if ok { "✓" } else { "≠" }
            );
            let zeile = su
                .get("zeile")
                .filter(|v| !v.is_null())
                .map(|z| trf!("Zeile {}", "Line {}", als_text(Some(z))))
                .unwrap_or_default();
            c = c.push(
                row![
                    zelle(als_text(su.get("bezug")), 70.0),
                    zelle(als_text(su.get("art")), 56.0),
                    zelle(als_text(su.get("angegeben")), 64.0),
                    zelle(gezaehlt, 60.0).color(if ok { stil::GRUEN } else { stil::ROT }),
                    text(zeile).size(12).style(stil::gedaempft),
                ]
                .spacing(4),
            );
        }
        Some(c.into())
    }

    /// Nach einer Korrektur `alt` → `neu` in der bearbeiteten Zeile (sie ist die gewählte,
    /// `OffeneSeite::auswahl`) die Personen der Einträge dieser Zeile nachziehen, nur ganze
    /// Wörter ([`personen_nachziehen`]). Die Wortpaare kommen je Zeilensitzung (R81).
    fn nach_wortaenderung(&mut self, k: &mut KontextMut<'_>, alt: &str, neu: &str) {
        let Some(zi) = k.seite().and_then(|o| o.auswahl) else {
            return;
        };
        aendern(k, tr!("Personen nachziehen", "Update persons"), |s| {
            personen_nachziehen(s, zi, alt, neu) > 0
        });
    }

    /// Die Zeilenverweise (`eintraege[].zeilen`, `summen[].zeile`) hat der Kern
    /// (`zeilen_bearbeiten::neu_nummerieren`) beim Neunummerieren schon mitgezogen; jede
    /// Umordnung endet dort (keine zweite Mechanik). Hier geschieht absichtlich nichts,
    /// sonst verschöben sich die Verweise doppelt.
    fn nach_neunummerierung(&mut self, _k: &mut KontextMut<'_>, _z: &BTreeMap<i64, i64>) {}

    fn update(&mut self, n: ZusatzNachricht, k: &mut KontextMut<'_>) -> Task<Message> {
        let ZusatzNachricht::Eintraege(n) = n else {
            return Task::none();
        };
        if !k.workspace.mit_seite() {
            return Task::none();
        }
        let Some(rel) = k.seite().map(|o| o.rel.clone()) else {
            return Task::none();
        };
        match n {
            Nachricht::Art(e, art) => {
                self.zuletzt = Some((rel, e));
                aendern(k, tr!("Eintrag: Art", "Entry: Type"), |s| {
                    eintrag_mut(s, e).is_some_and(|x| {
                        x.insert("art".into(), Value::String(art));
                        von_ki_vergessen(x, "art");
                        true
                    })
                });
            }
            Nachricht::Wert(e, ort, feld, t) => {
                if (feld.as_str(), &ort) == ("zeilen", &Ort::Eintrag) {
                    self.zeilen_puffer = Some((rel.clone(), e, t.clone()));
                }
                self.zuletzt = Some((rel, e));
                // Beim Leeren verschwindet das Feld nicht unter der Schreibmarke.
                self.felder_an.insert(feld.clone());
                let was = anzeige::feld(k.projekt.arten.feldname(&feld)).to_owned();
                let schritt = match ort {
                    Ort::Eintrag => trf!("Eintrag: {was}", "Entry: {was}"),
                    Ort::Person(_) => trf!("Person: {was}", "Person: {was}"),
                    Ort::Zeile(..) => was,
                };
                aendern(k, &schritt, |s| wert_setzen(s, e, &ort, &feld, t));
            }
            Nachricht::PersonNeu(e) => {
                self.zuletzt = Some((rel.clone(), e));
                let arten = k.projekt.arten.clone();
                // Dieselben Felder wie bei der Person davor, leer zum Ausfüllen.
                let mut felder = k.seite().map_or_else(BTreeSet::new, |o| {
                    let davor = felder_davor(&o.seite, e);
                    let letzte = (o.seite.doc().get("eintraege"))
                        .and_then(|l| l.get(e)?.get("personen")?.as_array()?.len().checked_sub(1));
                    let offen = self.offen == Some((rel.clone(), e, letzte)) && letzte.is_some();
                    if offen {
                        &davor | &self.felder_an
                    } else {
                        davor
                    }
                });
                let mut neu = None;
                aendern(k, tr!("Person hinzufügen", "Add person"), |s| {
                    neu = person_neu(s, e, &arten, None);
                    neu.is_some()
                });
                if let Some(p) = neu {
                    self.oeffnen(Some((rel, e, Some(p))));
                    self.felder_an.append(&mut felder);
                    return operation::focus(super::eintrag_karte::feld_id("vorname"));
                }
            }
            Nachricht::PersonWeg(e, p) => {
                self.oeffnen(None);
                aendern(k, tr!("Person entfernen", "Remove person"), |s| {
                    let Some(l) = personen_mut(s, e).filter(|l| p < l.len()) else {
                        return false;
                    };
                    l.remove(p);
                    // Vor der ersten steht niemand.
                    if let Some(erste) = l.first_mut().and_then(Value::as_object_mut) {
                        erste.shift_remove("folge");
                    }
                    true
                });
            }
            Nachricht::PersonHoch(e, p) => {
                let getauscht = p > 0
                    && aendern(k, tr!("Person verschieben", "Move person"), |s| {
                        let Some(l) = personen_mut(s, e).filter(|l| p < l.len()) else {
                            return false;
                        };
                        l.swap(p - 1, p);
                        // „danach“ gehört zur Stelle, nicht zur Person.
                        folge_tauschen(l, p);
                        true
                    });
                if getauscht {
                    self.offen = Some((rel, e, Some(p - 1)));
                }
            }
            Nachricht::RolleFrei(e, p) => {
                self.offen = Some((rel, e, Some(p)));
                self.rolle_frei = true;
                return operation::focus(super::eintrag_karte::feld_id("rolle"));
            }
            Nachricht::ListeNeu(e, liste) => {
                self.zuletzt = Some((rel, e));
                aendern(k, tr!("Zeile hinzufügen", "Add line"), |s| {
                    liste_neu(s, e, &liste).is_some()
                });
            }
            Nachricht::ListeWeg(e, liste, i) => {
                aendern(k, tr!("Zeile entfernen", "Remove line"), |s| {
                    liste_weg(s, e, &liste, i)
                });
            }
            Nachricht::Oeffnen(e, was) => {
                let ziel = Some((rel, e, was));
                let zu = self.offen == ziel;
                self.oeffnen(if zu { None } else { ziel });
            }
            Nachricht::Zeigen(e, ort, feld) => {
                let was = match ort {
                    Ort::Person(p) => Some(p),
                    _ => None,
                };
                let ziel = Some((rel, e, was));
                if self.offen != ziel {
                    self.oeffnen(ziel);
                }
                let id = super::eintrag_karte::feld_id(&feld);
                self.felder_an.insert(feld);
                return operation::focus(id);
            }
            Nachricht::Neu => {
                let Some(zi) = k.seite().and_then(gewaehlte_zeile) else {
                    return Task::done(Message::Melden(ERST_ZEILE.t().into()));
                };
                let arten = k.projekt.arten.clone();
                let mut neu = None;
                aendern(k, tr!("Eintrag hinzufügen", "Add entry"), |s| {
                    let v = Vorgabe::fuer(&arten, s, zi);
                    neu = eintrag_neu(s, zi, v);
                    neu.is_some()
                });
                self.oeffnen(None);
                self.zuletzt = neu.map(|e| (rel, e));
                self.frage = None;
                self.zeilen_puffer = None;
            }
            Nachricht::Bestaetigen(e) => {
                self.zuletzt = Some((rel, e));
                let schritt = tr!("Angaben der KI bestätigen", "Confirm the AI’s details");
                aendern(k, schritt, |s| eintrag_mut(s, e).is_some_and(bestaetigen));
            }
            Nachricht::Uebernehmen {
                ziel,
                feld,
                text,
                zeilen,
            } => {
                let arten = k.projekt.arten.clone();
                let was = match feld.as_str() {
                    GANZER_NAME => tr!("Vor- und Nachname", "First and last name"),
                    f => anzeige::feld(arten.feldname(f)),
                };
                let schritt = trf!("Übernehmen als {was}", "Use as {was}");
                let mut neu = None;
                aendern(k, &schritt, |s| {
                    neu = uebernehmen::eintragen(s, &arten, ziel, &feld, &text, &zeilen);
                    neu.is_some()
                });
                if let Some((e, p)) = neu {
                    self.zuletzt = Some((rel.clone(), e));
                    self.zeilen_puffer = None;
                    self.oeffnen(Some((rel, e, p)));
                }
            }
            Nachricht::Loeschen(e) => {
                let jetzt = Some((rel, e));
                self.frage = if self.frage == jetzt { None } else { jetzt };
            }
            Nachricht::LoeschenBestaetigt(e) => {
                if self.frage.as_ref() != Some(&(rel, e)) {
                    return Task::none();
                }
                aendern(k, tr!("Eintrag löschen", "Delete entry"), |s| {
                    let Some(l) = s
                        .doc_mut()
                        .get_mut("eintraege")
                        .and_then(Value::as_array_mut)
                    else {
                        return false;
                    };
                    if e >= l.len() {
                        return false;
                    }
                    l.remove(e);
                    true
                });
                self.oeffnen(None);
                self.frage = None;
                self.zuletzt = None;
                self.zeilen_puffer = None;
            }
        }
        Task::none()
    }
}
