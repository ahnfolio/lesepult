//! Vorschläge der KI zu offenen Fragen, je Seite eine Datei `_aufbereitung/vorschlaege/<Seite>.json`.
//!
//! War die KI sicher, gilt er gleich und ist als ungeprüft gekennzeichnet
//! ([`super::gemeint::ki_anwenden`]). War sie unsicher, steht er nur neben der Frage, bis ein Mensch
//! ja oder nein sagt. Diese Dateien schreibt nur die KI-Anbindung; ein „nein“
//! steht bei den Antworten ([`SeitenAntworten::vorschlaege_abgelehnt`]).

use super::antworten::{
    Ablage, GemeintFeld, falls_da, gleiche_stelle, lesen_als, ordner, schreiben, schreiben_nach,
};
use super::{EintragOrt, PersonOrt};
use crate::datei::Lesefehler;
use crate::ort::Projekt;
use crate::speichern::SpeicherFehler;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::time::Duration;

pub(super) const ORDNER: &str = "vorschlaege";
/// Was die KI zu Abkürzungen gesagt hat, für das ganze Projekt.
pub(super) const KURZ_DATEI: &str = "abkuerzungen_ki.json";

/// Was eine Abkürzung nach Ansicht der KI überall heißt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KiKurz {
    pub kurz: String,
    pub wert: String,
    /// Begründung, ein Satz.
    pub grund: String,
    /// Die KI war sicher: Es gilt, bis ein Mensch es prüft.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sicher: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub programm: Option<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct KiAbkuerzungen {
    #[serde(default)]
    pub abkuerzungen: Vec<KiKurz>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// Speichert, was die KI zu Abkürzungen sagt; Früheres zu denselben fällt weg.
pub fn kurz_vormerken(
    p: &Projekt,
    neu: &[KiKurz],
    frist: Duration,
    zeit: &str,
) -> Result<(), VormerkFehler> {
    let datei = ordner(p, KURZ_DATEI);
    let sicherung = ordner(p, "_sicherung");
    let mut versuche = 0;
    loop {
        versuche += 1;
        let gelesen = falls_da(lesen_als(&datei, frist)).map_err(VormerkFehler::Lesen)?;
        let (mut k, stand): (KiAbkuerzungen, _) =
            gelesen.map_or_else(Default::default, |(k, s)| (k, Some(s)));
        k.abkuerzungen
            .retain(|a| !neu.iter().any(|n| n.kurz == a.kurz));
        k.abkuerzungen.extend(neu.iter().cloned());
        match schreiben(&datei, &sicherung, &k, stand.as_deref(), zeit) {
            Err(SpeicherFehler::Konflikt { .. }) if versuche < 4 => {}
            r => return r.map(drop).map_err(VormerkFehler::Speichern),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Vorschlag {
    /// `id` des Eintrags auf dieser Seite.
    pub eintrag: String,
    /// Platz und Rolle; ohne Person gilt er dem Eintrag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub person: Option<(usize, String)>,
    pub feld: GemeintFeld,
    pub wert: String,
    /// Begründung, ein Satz.
    pub grund: String,
    /// Was dastand. Steht dort heute anderes, verfällt der Vorschlag.
    pub geschrieben: String,
    /// Die KI war sicher: Er gilt, bis ein Mensch ihn prüft. Fehlt es, war sie unsicher oder die
    /// Datei ist aus einer Fassung, in der Vorschläge nie galten.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sicher: bool,
    /// Name des KI-Programms.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub programm: Option<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

impl Vorschlag {
    fn gleiche_stelle(&self, b: &Vorschlag) -> bool {
        self.eintrag == b.eintrag && self.person == b.person && self.feld == b.feld
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SeitenVorschlaege {
    #[serde(default)]
    pub vorschlaege: Vec<Vorschlag>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// Zu diesem Vorschlag hat ein Mensch nein gesagt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Abgelehnt {
    pub eintrag: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub person: Option<(usize, String)>,
    pub feld: GemeintFeld,
    pub wert: String,
}

impl Abgelehnt {
    pub fn zu(v: &Vorschlag) -> Abgelehnt {
        Abgelehnt {
            eintrag: v.eintrag.clone(),
            person: v.person.clone(),
            feld: v.feld,
            wert: v.wert.clone(),
        }
    }
}

impl Ablage {
    /// Der Vorschlag zu einer Stelle, an der heute `geschrieben` steht, solange ihn niemand
    /// abgelehnt hat. Ob dort noch etwas offen ist, weiß nur, wer fragt.
    pub fn vorschlag(
        &self,
        ort: &EintragOrt,
        person: Option<&PersonOrt>,
        feld: GemeintFeld,
        geschrieben: &str,
    ) -> Option<&Vorschlag> {
        let person = person.map(|p| (p.platz, p.rolle.as_str()));
        let v = self
            .vorschlaege
            .get(&ort.rel)?
            .vorschlaege
            .iter()
            .rfind(|v| {
                v.eintrag == ort.id
                    && v.feld == feld
                    && gleiche_stelle(feld, v.person.as_ref(), person)
            })?;
        let nein = self
            .seiten
            .get(&ort.rel)
            .is_some_and(|s| s.vorschlaege_abgelehnt.contains(&Abgelehnt::zu(v)));
        (v.geschrieben == geschrieben && !nein).then_some(v)
    }
}

/// Speichert Vorschläge zur Seite `rel`; frühere zur selben Stelle fallen weg. Schreibt
/// inzwischen jemand anderes, wird neu gelesen und noch einmal versucht.
pub fn vormerken(
    p: &Projekt,
    rel: &str,
    neu: Vec<Vorschlag>,
    frist: Duration,
    zeit: &str,
) -> Result<(), VormerkFehler> {
    let datei = ordner(p, ORDNER).join(rel);
    let mut versuche = 0;
    loop {
        versuche += 1;
        let (mut s, stand) =
            match falls_da(lesen_als(&datei, frist)).map_err(VormerkFehler::Lesen)? {
                Some((s, stand)) => (s, Some(stand)),
                None => (SeitenVorschlaege::default(), None),
            };
        s.vorschlaege
            .retain(|a| !neu.iter().any(|n| n.gleiche_stelle(a)));
        s.vorschlaege.extend(neu.iter().cloned());
        match schreiben_nach(p, ORDNER, ORDNER, rel, &s, stand.as_deref(), zeit) {
            Err(SpeicherFehler::Konflikt { .. }) if versuche < 4 => {}
            r => return r.map(drop).map_err(VormerkFehler::Speichern),
        }
    }
}

#[derive(Debug)]
pub enum VormerkFehler {
    Lesen(Lesefehler),
    Speichern(SpeicherFehler),
}

impl std::fmt::Display for VormerkFehler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            VormerkFehler::Lesen(e) => e.fmt(f),
            VormerkFehler::Speichern(e) => e.fmt(f),
        }
    }
}
