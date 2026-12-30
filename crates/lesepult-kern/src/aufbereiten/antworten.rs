//! Antworten von Menschen, je Seite eine Datei `_aufbereitung/seiten/<Seite>.json`, und das
//! Regelwerk `_aufbereitung/regeln.json`.
//!
//! Gelesen wird streng: Was diese Fassung nicht versteht (etwa eine Art von Antwort aus einer
//! neueren), macht die Datei zum Fehler. Sie wird dann auch nie überschrieben, weil zum
//! Speichern ihr `stand` fehlt. Unbekannte zusätzliche Felder dagegen bleiben erhalten.
//!
//! Alles hier liest und schreibt Dateien: nie im Oberflächen-Thread aufrufen.

use super::regelwerk::Regelwerk;
use super::vorschlaege::{self, Abgelehnt, KiAbkuerzungen, SeitenVorschlaege};
use crate::datei::{FristFehler, Lesefehler, lesen, mit_frist_ergebnis};
use crate::eintragsarten::Arten;
use crate::format::{formatieren, stand};
use crate::ort::{Projekt, ist_konflikt_mit, ist_seite, rechnername};
use crate::speichern::{SpeicherFehler, atomar_schreiben, ziel_pruefen};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// Angabe, zu der es eine gemeinte Form gibt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GemeintFeld {
    Vorname,
    Name,
    Beruf,
    Hausnummer,
    Zaehlung,
    Datum,
    /// Soll der Eintrag überhaupt aufbereitet werden?
    Aufnahme,
    /// Wohnt die Person im genannten Haus? „ja“ oder „nein“; geschrieben steht die Rolle.
    Wohnt,
    /// Bezeichnung eines Gebäudes; `person` nennt dann die Angabe ([`super::KEINE_PERSON`]).
    Gebaeude,
}

/// Gilt, was zu `dort` gesagt wurde, auch `hier`? Bei Gebäuden zählt nur ihr Name: Davor kann
/// eins dazugekommen sein.
pub(super) fn gleiche_stelle(
    feld: GemeintFeld,
    dort: Option<&(usize, String)>,
    hier: Option<(usize, &str)>,
) -> bool {
    let dort = dort.map(|(n, r)| (*n, r.as_str()));
    match feld {
        GemeintFeld::Gebaeude => dort.map(|p| p.1) == hier.map(|p| p.1),
        _ => dort == hier,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AntwortArt {
    Bestaetigt,
    Ueberschrieben,
    Abgelehnt,
}

/// Was jemand zu einer Angabe entschieden hat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Antwort {
    /// `id` des Eintrags auf dieser Seite.
    pub eintrag: String,
    /// Platz und Rolle; ohne Person gilt die Antwort dem Eintrag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub person: Option<(usize, String)>,
    pub feld: GemeintFeld,
    pub wert: String,
    pub art: AntwortArt,
    /// Was dastand, als geantwortet wurde. Steht dort heute anderes, gilt die Antwort nicht mehr.
    pub geschrieben: String,
    /// Der Name wurde mit Hilfe der Hausgeschichte gelesen.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub namenshilfe: bool,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// Antworten zu den Einträgen einer Seite.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SeitenAntworten {
    #[serde(default)]
    pub antworten: Vec<Antwort>,
    /// Vorschläge der KI, zu denen jemand nein gesagt hat.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub vorschlaege_abgelehnt: Vec<Abgelehnt>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// Ergebnis von [`laden`].
#[derive(Debug, Clone, PartialEq)]
pub struct Ablage {
    /// Seite → Antworten.
    pub seiten: BTreeMap<String, SeitenAntworten>,
    /// `stand` jeder gelesenen Antwortdatei: die Erwartung des nächsten Speicherns.
    pub staende: BTreeMap<String, String>,
    /// Seite → Vorschläge der KI.
    pub vorschlaege: BTreeMap<String, SeitenVorschlaege>,
    pub regeln: Regelwerk,
    /// Eintragsarten des Projekts: Was Rollen und Felder bedeuten.
    pub arten: Arc<Arten>,
    /// `None`, solange es die Datei nicht gibt oder sie nicht lesbar ist.
    pub regeln_stand: Option<String>,
    /// Nicht gelesene Dateien; die Oberfläche muss sie anzeigen.
    pub fehler: Vec<Lesefehler>,
}

fn wurzel(p: &Projekt) -> PathBuf {
    p.daten.join("_aufbereitung")
}

/// Eigene Ordner, weil eine Seite in einem freien Projekt auch „regeln.json“ heißen kann.
pub(super) fn ordner(p: &Projekt, name: &str) -> PathBuf {
    wurzel(p).join(name)
}

fn seitenordner(p: &Projekt) -> PathBuf {
    ordner(p, "seiten")
}

fn regeldatei(p: &Projekt) -> PathBuf {
    wurzel(p).join("regeln.json")
}

/// Alle Dateien unter `ordner` als Pfad mit `/`, sortiert; fehlt der Ordner, keine.
/// Alles, was [`laden`] liest: Regelwerk, Antworten und Vorschläge.
pub fn antwortdateien(p: &Projekt) -> std::io::Result<Vec<PathBuf>> {
    let mut alle = vec![regeldatei(p), ordner(p, vorschlaege::KURZ_DATEI)];
    for name in ["seiten", vorschlaege::ORDNER] {
        let (o, mut v) = (ordner(p, name), Vec::new());
        dateien(&o, "", &mut v)?;
        alle.extend(v.into_iter().map(|rel| o.join(rel)));
    }
    Ok(alle)
}

fn dateien(ordner: &Path, vor: &str, aus: &mut Vec<String>) -> std::io::Result<()> {
    let eintraege = match std::fs::read_dir(ordner) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        e => e?,
    };
    for e in eintraege {
        let e = e?;
        let n = e.file_name().to_string_lossy().into_owned();
        if n.starts_with('~') || n.starts_with('.') {
            continue;
        }
        if e.file_type()?.is_dir() {
            dateien(&e.path(), &format!("{vor}{n}/"), aus)?;
        } else if n.ends_with(".json") {
            aus.push(format!("{vor}{n}"));
        }
    }
    aus.sort();
    Ok(())
}

pub(super) fn lesen_als<T: DeserializeOwned>(
    pfad: &Path,
    frist: Duration,
) -> Result<(T, String), Lesefehler> {
    let bytes = lesen(pfad, frist)?;
    // Erst als Objekt: serde nähme für einen Datensatz auch eine Liste.
    let wert = serde_json::from_slice::<Map<String, Value>>(&bytes)
        .and_then(|m| serde_json::from_value(Value::Object(m)))
        .map_err(|e| Lesefehler::Io(pfad.into(), e.to_string()))?;
    Ok((wert, stand(&bytes)))
}

/// Lädt Antworten und Regelwerk. Fehlt das Regelwerk oder ist es nicht lesbar, gilt `vorgabe`.
/// Eine nicht lesbare Datei steht in `fehler`, die übrigen bleiben nutzbar. `frist` gilt für
/// den Ordner und jede Datei; antwortet der Speicherort nicht, wird nicht weiter gelesen.
/// `Err` nur, wenn der Ordner selbst nicht zu lesen ist.
pub fn laden(p: &Projekt, vorgabe: Regelwerk, frist: Duration) -> Result<Ablage, Lesefehler> {
    let mut a = Ablage {
        seiten: BTreeMap::new(),
        staende: BTreeMap::new(),
        vorschlaege: BTreeMap::new(),
        regeln: vorgabe,
        arten: p.arten.clone(),
        regeln_stand: None,
        fehler: Vec::new(),
    };
    match lesen_als(&regeldatei(p), frist) {
        Ok((r, st)) => (a.regeln, a.regeln_stand) = (r, Some(st)),
        Err(Lesefehler::Fehlt(_)) => {}
        Err(e) => a.fehler.push(e),
    }
    for (rel, s, st) in seiten_laden(p, "seiten", frist, &mut a.fehler)? {
        a.seiten.insert(rel.clone(), s);
        a.staende.insert(rel, st);
    }
    // Antwortet der Speicherort nicht, wird er nicht noch einmal gefragt.
    if !a.fehler.iter().any(|e| matches!(e, Lesefehler::Frist(..))) {
        for (rel, s, _) in seiten_laden(p, vorschlaege::ORDNER, frist, &mut a.fehler)? {
            a.vorschlaege.insert(rel, s);
        }
        match lesen_als::<KiAbkuerzungen>(&ordner(p, vorschlaege::KURZ_DATEI), frist) {
            Ok((k, _)) => {
                let k = k.abkuerzungen.into_iter();
                a.regeln.ki = k.map(|k| (k.kurz.clone(), k)).collect();
            }
            Err(Lesefehler::Fehlt(_)) => {}
            Err(e) => a.fehler.push(e),
        }
    }
    Ok(a)
}

/// Alle lesbaren Dateien eines Ordners mit ihrer Seite und ihrem `stand`; was nicht lesbar ist,
/// steht danach in `fehler`.
fn seiten_laden<T: DeserializeOwned>(
    p: &Projekt,
    name: &str,
    frist: Duration,
    fehler: &mut Vec<Lesefehler>,
) -> Result<Vec<(String, T, String)>, Lesefehler> {
    let ordner = ordner(p, name);
    let o = ordner.clone();
    let namen = mit_frist_ergebnis(frist, move || {
        let mut v = Vec::new();
        dateien(&o, "", &mut v).map(|()| v)
    })
    .map_err(|e| match e {
        FristFehler::Abgelaufen => Lesefehler::Frist(ordner.clone(), frist),
        FristFehler::Abgestuerzt => Lesefehler::Abgestuerzt(ordner.clone()),
    })?
    .map_err(|e| Lesefehler::Io(ordner.clone(), e.to_string()))?;

    let mut aus = Vec::new();
    for (i, rel) in namen.iter().enumerate() {
        let pfad = ordner.join(rel);
        let (vor, n) = rel.split_at(rel.rfind('/').map_or(0, |i| i + 1));
        if ist_konflikt_mit(n, rechnername(), |o| namen.contains(&format!("{vor}{o}"))) {
            fehler.push(Lesefehler::Io(
                pfad,
                tr!("Konfliktkopie, bitte prüfen", "Conflict copy, please check").into(),
            ));
            continue;
        }
        if !ist_seite(p, rel) {
            fehler.push(Lesefehler::Io(
                pfad,
                tr!("gehört zu keiner Seite", "belongs to no page").into(),
            ));
            continue;
        }
        match lesen_als(&pfad, frist) {
            Ok((s, st)) => aus.push((rel.clone(), s, st)),
            Err(e @ Lesefehler::Frist(..)) => {
                fehler.push(e);
                let rest = namen.len() - i - 1;
                if rest > 0 {
                    fehler.push(Lesefehler::Io(
                        ordner.clone(),
                        trf!(
                            "{rest} weitere Dateien nicht gelesen, der Speicherort antwortet nicht",
                            "{rest} more files not read, the storage location does not respond"
                        ),
                    ));
                }
                break;
            }
            Err(e) => fehler.push(e),
        }
    }
    Ok(aus)
}

pub(super) fn falls_da<T>(r: Result<T, Lesefehler>) -> Result<Option<T>, Lesefehler> {
    match r {
        Err(Lesefehler::Fehlt(_)) => Ok(None),
        r => r.map(Some),
    }
}

/// Die Antworten zur Seite `rel` frisch von der Platte, mit `stand`; `None`, wenn es noch keine
/// Datei gibt (nach einem [`SpeicherFehler::Konflikt`]).
pub fn seite_lesen(
    p: &Projekt,
    rel: &str,
    frist: Duration,
) -> Result<Option<(SeitenAntworten, String)>, Lesefehler> {
    falls_da(lesen_als(&seitenordner(p).join(rel), frist))
}

/// Das Regelwerk frisch von der Platte; sonst wie [`seite_lesen`].
pub fn regeln_lesen(
    p: &Projekt,
    frist: Duration,
) -> Result<Option<(Regelwerk, String)>, Lesefehler> {
    falls_da(lesen_als(&regeldatei(p), frist))
}

pub(super) fn schreiben(
    ziel: &Path,
    sicherung: &Path,
    wert: &impl Serialize,
    erwartet: Option<&str>,
    zeit: &str,
) -> Result<String, SpeicherFehler> {
    let wert = serde_json::to_value(wert).map_err(|e| SpeicherFehler::Io(e.to_string()))?;
    atomar_schreiben(
        ziel,
        sicherung,
        &formatieren(&wert),
        Some(erwartet.unwrap_or("")),
        zeit,
        &mut |von, nach| std::fs::rename(von, nach),
        &mut |d| std::thread::sleep(d),
    )
}

/// Speichert die Antworten zur Seite `rel` und liefert den neuen `stand`. `erwartet` ist der
/// `stand` vom Laden; `None` heißt, es gab noch keine Datei. Passt er nicht, kommt
/// [`SpeicherFehler::Konflikt`] und nichts wird geschrieben. Die vorige Fassung geht nach
/// `_aufbereitung/_sicherung/`. `zeit` ist `JJJJMMTT-HHMMSS`.
pub fn seite_speichern(
    p: &Projekt,
    rel: &str,
    antworten: &SeitenAntworten,
    erwartet: Option<&str>,
    zeit: &str,
) -> Result<String, SpeicherFehler> {
    schreiben_nach(p, "seiten", "", rel, antworten, erwartet, zeit)
}

/// Schreibt die Datei zur Seite `rel` im Ordner `name`, die vorige Fassung nach
/// `_sicherung/<sicherung>`.
pub(super) fn schreiben_nach(
    p: &Projekt,
    name: &str,
    sicherung: &str,
    rel: &str,
    wert: &impl Serialize,
    erwartet: Option<&str>,
    zeit: &str,
) -> Result<String, SpeicherFehler> {
    let (basis, seite) = ziel_pruefen(p, rel)?;
    let rel = seite.strip_prefix(&basis).unwrap_or(Path::new(rel));
    let unter = rel.parent().unwrap_or(Path::new(""));
    schreiben(
        &ordner(p, name).join(rel),
        &wurzel(p).join("_sicherung").join(sicherung).join(unter),
        wert,
        erwartet,
        zeit,
    )
}

/// Speichert das Regelwerk; sonst wie [`seite_speichern`].
pub fn regeln_speichern(
    p: &Projekt,
    regeln: &Regelwerk,
    erwartet: Option<&str>,
    zeit: &str,
) -> Result<String, SpeicherFehler> {
    schreiben(
        &regeldatei(p),
        &wurzel(p).join("_sicherung"),
        regeln,
        erwartet,
        zeit,
    )
}
