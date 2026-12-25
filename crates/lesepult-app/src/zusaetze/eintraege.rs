//! Zusatz „Einträge“ (Task 31): die Einträge einer Seite (`eintraege`, `summen`), wie der
//! Apparat der Web-App (`eintragHTML`, `bindeEintraege`, `aktion("neuE")`,
//! `seitenApparat`, pruefen.html:1609-1716).
//!
//! * Reiter „Einträge“ der gewählten Zeile: je Eintrag der Kopf (Nr, Art, Datum, Haus,
//!   Alter, Ursache, „Löschen“ mit Rückfrage), die Personen als Karten (Rolle,
//!   Bezeichnung, Vorname, Name, Beruf, Stand, Herkunft, Geboren; ein leeres Feld entfernt
//!   den Schlüssel), „Person hinzufügen“, Bemerkung und Zeilen.
//! * Werkzeug „Eintrag hinzufügen“ (wie `aktion("neuE")`): neuer Eintrag zur gewählten
//!   Zeile, nach seinen Zeilen einsortiert.
//! * Reiter „Seite“, Abschnitt „Summen“ mit ✓ (stimmt) bzw. ≠ (weicht ab).
//! * Nach einer Wortänderung ziehen die Personen der Einträge der Zeile nach (nur ganze
//!   Wörter, R81). Zeilenverweise beim Neunummerieren zieht der Kern (`neu_nummerieren`)
//!   schon mit; der Zusatz tut dabei nichts (sonst verschöben sie sich doppelt).
//!
//! Jede Änderung geht über `seite_aendern` (ein Rückgängig-Schritt); Entfernen nur mit
//! `shift_remove`; unbekannte Felder bleiben.

use std::collections::BTreeMap;

use gestalt::{hinweis, stil, symbole};
use iced::widget::{Column, Row, button, container, pick_list, row, space, text, text_input};
use iced::{Alignment, Element, Length, Task};
use lesepult_kern::seite::Seite;
use lesepult_kern::zusatz::ZusatzId;
use serde_json::{Map, Value};

use super::kontext::{Kontext, KontextMut};
use super::{Feld, FeldEbene, InspektorTab, Werkzeug, Zusatz, ZusatzNachricht};
use crate::app::{Message, Workspace};
use crate::fundstellen::{wort_ersetzen, wort_treffer};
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

/// Übliche Rollen der Personen (`FORMAT.md`); das Feld „Rolle“ nimmt jeden Text.
pub const ROLLEN: [&str; 14] = [
    "verstorben",
    "Täufling",
    "Vater",
    "Mutter",
    "Ehemann",
    "Ehefrau",
    "Bräutigam",
    "Braut",
    "Vater des Bräutigams",
    "Mutter der Braut",
    "Zeuge",
    "Pate",
    "Patin",
    "Taufender",
];

/// Tooltip des Werkzeugs und des Knopfes „Eintrag hinzufügen“.
pub const NEU_TIPP: &str = "Neuen Eintrag zur gewählten Zeile anlegen";
/// Tooltip von „Person hinzufügen“.
pub const PERSON_NEU_TIPP: &str = "Weitere Person zu diesem Eintrag";
/// Tooltip des × an einer Person.
pub const PERSON_WEG_TIPP: &str = "Person entfernen";
/// Tooltip des Feldes „Zeilen“.
pub const ZEILEN_TIPP: &str =
    "Nummern der Zeilen, zu denen der Eintrag gehört (getrennt durch Komma oder Leerzeichen)";
/// Meldung ohne gewählte Zeile.
pub const ERST_ZEILE: &str = "Erst eine Zeile wählen, dann „Eintrag hinzufügen“";

/// Ein Feld eines Eintrags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EintragFeld {
    Art,
    Datum,
    Haus,
    Alter,
    Ursache,
    Bemerkung,
    Zeilen,
}

impl EintragFeld {
    /// Schlüssel im Eintrag.
    pub fn schluessel(self) -> &'static str {
        match self {
            EintragFeld::Art => "art",
            EintragFeld::Datum => "datum",
            EintragFeld::Haus => "hausnummer",
            EintragFeld::Alter => "alter",
            EintragFeld::Ursache => "ursache",
            EintragFeld::Bemerkung => "bemerkung",
            EintragFeld::Zeilen => "zeilen",
        }
    }

    pub fn titel(self) -> &'static str {
        match self {
            EintragFeld::Art => "Art",
            EintragFeld::Datum => "Datum",
            EintragFeld::Haus => "Haus",
            EintragFeld::Alter => "Alter",
            EintragFeld::Ursache => "Ursache",
            EintragFeld::Bemerkung => "Bemerkung",
            EintragFeld::Zeilen => "Zeilen",
        }
    }
}

/// Ein Feld einer Person (`PERS`, pruefen.html:929).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PersonFeld {
    Rolle,
    Bezeichnung,
    Vorname,
    Name,
    Beruf,
    Stand,
    Herkunft,
    Geboren,
}

impl PersonFeld {
    pub const ALLE: [PersonFeld; 8] = [
        PersonFeld::Rolle,
        PersonFeld::Bezeichnung,
        PersonFeld::Vorname,
        PersonFeld::Name,
        PersonFeld::Beruf,
        PersonFeld::Stand,
        PersonFeld::Herkunft,
        PersonFeld::Geboren,
    ];

    /// Schlüssel in der Person.
    pub fn schluessel(self) -> &'static str {
        match self {
            PersonFeld::Rolle => "rolle",
            PersonFeld::Bezeichnung => "bezeichnung",
            PersonFeld::Vorname => "vorname",
            PersonFeld::Name => "name",
            PersonFeld::Beruf => "beruf",
            PersonFeld::Stand => "stand",
            PersonFeld::Herkunft => "herkunft",
            PersonFeld::Geboren => "geboren",
        }
    }

    pub fn titel(self) -> &'static str {
        match self {
            PersonFeld::Rolle => "Rolle",
            PersonFeld::Bezeichnung => "Bezeichnung",
            PersonFeld::Vorname => "Vorname",
            PersonFeld::Name => "Name",
            PersonFeld::Beruf => "Beruf",
            PersonFeld::Stand => "Stand",
            PersonFeld::Herkunft => "Herkunft",
            PersonFeld::Geboren => "Geboren",
        }
    }
}

/// Nachrichten des Zusatzes; der erste `usize` ist der Index in `eintraege`, der zweite
/// der Index der Person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Nachricht {
    /// Eingabe in ein Feld des Eintrags (leer wird `null`; „Zeilen“ als Zahlenliste).
    Feld(usize, EintragFeld, String),
    /// Eingabe in ein Feld einer Person (leer entfernt den Schlüssel).
    PersonFeld(usize, usize, PersonFeld, String),
    /// „Person hinzufügen“.
    PersonNeu(usize),
    /// × an einer Person.
    PersonWeg(usize, usize),
    /// „Eintrag hinzufügen“ zur gewählten Zeile.
    Neu,
    /// „Löschen“: erst die Rückfrage (noch einmal: Rückfrage schließen).
    Loeschen(usize),
    /// „Löschen“ in der Rückfrage.
    LoeschenBestaetigt(usize),
}

impl Nachricht {
    /// Ändert die Nachricht die Seite? (siehe `ZusatzNachricht::aendert_seite`)
    pub fn aendert_seite(&self) -> bool {
        !matches!(self, Nachricht::Loeschen(_))
    }

    /// Ein eigener Rückgängig-Schritt (ein Klick, eine Wahl), anders als Tippen.
    pub fn eigener_schritt(&self) -> bool {
        matches!(
            self,
            Nachricht::PersonNeu(_)
                | Nachricht::PersonWeg(..)
                | Nachricht::Neu
                | Nachricht::LoeschenBestaetigt(_)
                | Nachricht::Feld(_, EintragFeld::Art, _)
        )
    }
}

fn nachricht(n: Nachricht) -> Message {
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
fn kleinste_zeile(e: &Value) -> f64 {
    match e.get("zeilen") {
        None | Some(Value::Null) => f64::INFINITY,
        Some(Value::Array(l)) => l
            .iter()
            .try_fold(f64::INFINITY, |m, v| v.as_f64().map(|x| m.min(x)).ok_or(()))
            .unwrap_or(f64::NAN),
        Some(_) => f64::NAN,
    }
}

/// Neuer Eintrag zur Zeile `zi` wie `aktion("neuE")` (pruefen.html:1665-1670): `nr` eins
/// über der größten, Art „Tod“, eine Person „verstorben“; vor dem ersten Eintrag
/// einsortiert, dessen kleinste Zeile hinter dieser liegt (sonst ans Ende). Gibt den
/// Index zurück; `None`, wenn die Zeile fehlt oder `eintraege` keine Liste ist.
pub fn eintrag_neu(s: &mut Seite, zi: usize) -> Option<usize> {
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
    e.insert("art".into(), Value::String("Tod".into()));
    e.insert("zeilen".into(), Value::Array(vec![n]));
    e.insert("datum".into(), Value::Null);
    e.insert("hausnummer".into(), Value::Null);
    let mut p = Map::new();
    p.insert("rolle".into(), Value::String("verstorben".into()));
    e.insert("personen".into(), Value::Array(vec![Value::Object(p)]));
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
            for v in p.values_mut() {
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

fn als_text(v: Option<&Value>) -> String {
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
    frage: Option<(String, usize)>,
    /// Zuletzt bearbeiteter Eintrag (Seite, Index): bleibt im Reiter, auch wenn man seine
    /// Zeilen gerade umtippt.
    zuletzt: Option<(String, usize)>,
    /// Feld „Zeilen“ beim Tippen (Seite, Eintrag, Text), damit „3, “ stehen bleibt.
    zeilen_puffer: Option<(String, usize, String)>,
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

    fn karte<'a>(&'a self, o: &'a OffeneSeite, i: usize) -> Option<Element<'a, Message>> {
        let e = o
            .seite
            .doc()
            .get("eintraege")?
            .as_array()?
            .get(i)?
            .as_object()?;
        let feld = |f: EintragFeld| {
            let wert = als_text(e.get(f.schluessel()));
            Column::new()
                .spacing(2)
                .width(Length::Fill)
                .push(text(f.titel()).size(11).style(stil::gedaempft))
                .push(
                    text_input(
                        if f == EintragFeld::Datum {
                            "JJJJ-MM-TT"
                        } else {
                            ""
                        },
                        &wert,
                    )
                    .size(13)
                    .padding([4, 6])
                    .style(stil::feld)
                    .on_input(move |t| nachricht(Nachricht::Feld(i, f, t))),
                )
        };
        // Kopf: Nr, Art, Löschen
        let art = e.get("art").and_then(Value::as_str).map(str::to_owned);
        let mut optionen: Vec<String> = ARTEN.iter().map(|a| (*a).to_owned()).collect();
        if let Some(a) = &art
            && !optionen.contains(a)
        {
            optionen.push(a.clone());
        }
        let kopf = row![
            text(format!("Nr. {}", als_text(e.get("nr"))))
                .size(13)
                .font(stil::SANS_HALBFETT),
            pick_list(optionen, art, move |a: String| {
                nachricht(Nachricht::Feld(i, EintragFeld::Art, a))
            })
            .text_size(13)
            .padding([3, 6]),
            space::horizontal(),
            button(text("Löschen").size(12))
                .padding([3, 8])
                .style(stil::knopf)
                .on_press(nachricht(Nachricht::Loeschen(i))),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        let mut c = Column::new().spacing(8).push(kopf);
        if self
            .frage
            .as_ref()
            .is_some_and(|(rel, f)| *rel == o.rel && *f == i)
        {
            c = c.push(
                container(
                    row![
                        text(format!("Eintrag {} löschen?", als_text(e.get("nr"))))
                            .size(13)
                            .width(Length::Fill),
                        button(text("Abbrechen").size(12))
                            .padding([3, 8])
                            .style(stil::knopf)
                            .on_press(nachricht(Nachricht::Loeschen(i))),
                        button(text("Löschen").size(12))
                            .padding([3, 8])
                            .style(stil::knopf_primaer)
                            .on_press(nachricht(Nachricht::LoeschenBestaetigt(i))),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .padding([6, 8])
                .width(Length::Fill)
                .style(stil::hinweis_band),
            );
        }
        c = c
            .push(row![feld(EintragFeld::Datum), feld(EintragFeld::Haus)].spacing(6))
            .push(row![feld(EintragFeld::Alter), feld(EintragFeld::Ursache)].spacing(6));
        // Personen als Karten
        let personen = e
            .get("personen")
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice);
        for (p, person) in personen.iter().enumerate() {
            let Some(person) = person.as_object() else {
                continue;
            };
            let pfeld = |f: PersonFeld| {
                let wert = als_text(person.get(f.schluessel()));
                Column::new()
                    .spacing(2)
                    .width(Length::Fill)
                    .push(text(f.titel()).size(11).style(stil::gedaempft))
                    .push(
                        text_input("", &wert)
                            .size(13)
                            .padding([4, 6])
                            .style(stil::feld)
                            .on_input(move |t| nachricht(Nachricht::PersonFeld(i, p, f, t))),
                    )
            };
            let mut karte = Column::new().spacing(4).push(
                row![
                    text(format!("Person {}", p + 1))
                        .size(12)
                        .font(stil::SANS_HALBFETT)
                        .style(stil::text2),
                    space::horizontal(),
                    hinweis(
                        button(text("×").size(13))
                            .padding([0, 6])
                            .style(stil::flach)
                            .on_press(nachricht(Nachricht::PersonWeg(i, p))),
                        PERSON_WEG_TIPP,
                    ),
                ]
                .align_y(Alignment::Center),
            );
            for paar in PersonFeld::ALLE.chunks(2) {
                let mut r = Row::new().spacing(6);
                for f in paar {
                    r = r.push(pfeld(*f));
                }
                karte = karte.push(r);
            }
            c = c.push(
                container(karte)
                    .padding([6, 8])
                    .width(Length::Fill)
                    .style(stil::karte),
            );
        }
        c = c.push(hinweis(
            button(text("Person hinzufügen").size(12))
                .padding([3, 8])
                .style(stil::knopf)
                .on_press(nachricht(Nachricht::PersonNeu(i))),
            PERSON_NEU_TIPP,
        ));
        c = c.push(feld(EintragFeld::Bemerkung));
        let jetzt = e.get("zeilen");
        let zeilen = match &self.zeilen_puffer {
            Some((rel, j, t))
                if *rel == o.rel && *j == i && Some(&Value::Array(zeilen_aus_text(t))) == jetzt =>
            {
                t.clone()
            }
            _ => zeilen_text(jetzt),
        };
        c = c.push(
            Column::new()
                .spacing(2)
                .push(
                    row![
                        text("Zeilen").size(11).style(stil::gedaempft),
                        gestalt::info(ZEILEN_TIPP)
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                )
                .push(
                    text_input("3, 4", &zeilen)
                        .size(13)
                        .padding([4, 6])
                        .style(stil::feld)
                        .on_input(move |t| nachricht(Nachricht::Feld(i, EintragFeld::Zeilen, t))),
                ),
        );
        Some(
            container(c)
                .padding([8, 10])
                .width(Length::Fill)
                .style(stil::karte)
                .into(),
        )
    }
}

impl Zusatz for Eintraege {
    fn id(&self) -> ZusatzId {
        ZusatzId::Eintraege
    }

    fn name(&self) -> &'static str {
        "Einträge"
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

    /// Seite „Einträge“ im Einstellungen-Fenster: Arten und Rollen (nur Anzeige).
    fn einstellungen<'a>(&'a self, _k: &Kontext<'a>) -> Option<Element<'a, Message>> {
        let titel = |name: &'static str, tipp: &'static str| {
            row![
                text(name).size(15).font(stil::SANS_HALBFETT),
                gestalt::info(tipp)
            ]
            .spacing(8)
            .align_y(Alignment::Center)
        };
        Some(
            Column::new()
                .spacing(12)
                .push(titel(
                    "Arten",
                    "Die Auswahl „Art“ eines Eintrags im Reiter Einträge",
                ))
                .push(crate::einstellungen::marken(ARTEN))
                .push(space().height(6))
                .push(titel(
                    "Rollen",
                    "Übliche Rollen der Personen (FORMAT.md); das Feld „Rolle“ nimmt jeden Text",
                ))
                .push(crate::einstellungen::marken(ROLLEN))
                .into(),
        )
    }

    fn werkzeuge(&self, _k: &Kontext<'_>) -> Vec<Werkzeug> {
        vec![Werkzeug {
            pfad: symbole::EINTRAG_NEU,
            name: "Eintrag hinzufügen",
            hinweis: NEU_TIPP,
            workspaces: &[Workspace::Abschreiben, Workspace::Pruefen],
            nachricht: Some(nachricht(Nachricht::Neu)),
        }]
    }

    /// Reiter „Einträge“ der gewählten Zeile.
    fn inspektor<'a>(&'a self, k: &Kontext<'a>) -> Option<InspektorTab<'a>> {
        let o = k.seite?;
        let zi = gewaehlte_zeile(o)?;
        let mut c = Column::new().spacing(10).width(Length::Fill);
        let gezeigt = self.gezeigt(o, zi);
        if gezeigt.is_empty() {
            c = c.push(
                text("Kein Eintrag zu dieser Zeile")
                    .size(13)
                    .style(stil::text2),
            );
        }
        for i in gezeigt {
            if let Some(karte) = self.karte(o, i) {
                c = c.push(karte);
            }
        }
        c = c.push(hinweis(
            button(text("Eintrag hinzufügen").size(12))
                .padding([3, 8])
                .style(stil::knopf)
                .on_press(nachricht(Nachricht::Neu)),
            NEU_TIPP,
        ));
        Some(InspektorTab {
            titel: "Einträge".into(),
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
            text("Summen")
                .size(12)
                .font(stil::SANS_HALBFETT)
                .color(stil::GEDAEMPFT),
        );
        c = c.push(
            row![
                zelle("Zeitraum".into(), 70.0).style(stil::gedaempft),
                zelle("Art".into(), 56.0).style(stil::gedaempft),
                zelle("Angegeben".into(), 64.0).style(stil::gedaempft),
                zelle("Gezählt".into(), 60.0).style(stil::gedaempft),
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
                .map(|z| format!("Zeile {}", als_text(Some(z))))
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
        aendern(k, "Personen nachziehen", |s| {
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
        if k.workspace == Workspace::Seiten {
            return Task::none();
        }
        let Some(rel) = k.seite().map(|o| o.rel.clone()) else {
            return Task::none();
        };
        match n {
            Nachricht::Feld(e, f, t) => {
                let neu = match f {
                    EintragFeld::Zeilen => {
                        self.zeilen_puffer = Some((rel.clone(), e, t.clone()));
                        Value::Array(zeilen_aus_text(&t))
                    }
                    _ if t.is_empty() => Value::Null,
                    _ => Value::String(t),
                };
                self.zuletzt = Some((rel, e));
                aendern(k, &format!("Eintrag: {}", f.titel()), |s| {
                    eintrag_mut(s, e).is_some_and(|x| {
                        x.insert(f.schluessel().into(), neu);
                        true
                    })
                });
            }
            Nachricht::PersonFeld(e, p, f, t) => {
                self.zuletzt = Some((rel, e));
                aendern(k, &format!("Person: {}", f.titel()), |s| {
                    person_mut(s, e, p).is_some_and(|x| {
                        if t.is_empty() {
                            x.shift_remove(f.schluessel());
                        } else {
                            x.insert(f.schluessel().into(), Value::String(t));
                        }
                        true
                    })
                });
            }
            Nachricht::PersonNeu(e) => {
                self.zuletzt = Some((rel, e));
                aendern(k, "Person hinzufügen", |s| {
                    let Some(x) = eintrag_mut(s, e) else {
                        return false;
                    };
                    if !matches!(
                        x.get("personen"),
                        None | Some(Value::Null | Value::Array(_))
                    ) {
                        return false;
                    }
                    let mut p = Map::new();
                    p.insert("rolle".into(), Value::String(String::new()));
                    match x.get_mut("personen") {
                        Some(Value::Array(l)) => l.push(Value::Object(p)),
                        _ => {
                            x.insert("personen".into(), Value::Array(vec![Value::Object(p)]));
                        }
                    }
                    true
                });
            }
            Nachricht::PersonWeg(e, p) => {
                aendern(k, "Person entfernen", |s| {
                    let Some(l) = eintrag_mut(s, e)
                        .and_then(|x| x.get_mut("personen"))
                        .and_then(Value::as_array_mut)
                    else {
                        return false;
                    };
                    if p >= l.len() {
                        return false;
                    }
                    l.remove(p);
                    true
                });
            }
            Nachricht::Neu => {
                let Some(zi) = k.seite().and_then(gewaehlte_zeile) else {
                    return Task::done(Message::Melden(ERST_ZEILE.into()));
                };
                let mut neu = None;
                aendern(k, "Eintrag hinzufügen", |s| {
                    neu = eintrag_neu(s, zi);
                    neu.is_some()
                });
                self.zuletzt = neu.map(|e| (rel, e));
                self.frage = None;
                self.zeilen_puffer = None;
            }
            Nachricht::Loeschen(e) => {
                let jetzt = Some((rel, e));
                self.frage = if self.frage == jetzt { None } else { jetzt };
            }
            Nachricht::LoeschenBestaetigt(e) => {
                if self.frage.as_ref() != Some(&(rel, e)) {
                    return Task::none();
                }
                aendern(k, "Eintrag löschen", |s| {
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
                self.frage = None;
                self.zuletzt = None;
                self.zeilen_puffer = None;
            }
        }
        Task::none()
    }
}
