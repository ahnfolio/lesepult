//! Eintragsarten eines Projekts: welche Arten von Einträgen es gibt, wer darin vorkommt und welche
//! Angaben dazugehören (`_eintraege/arten.json`). Ohne die Datei gelten die [`Arten::mitgeliefert`].
//!
//! Art, Rolle, Feld und Liste haben je einen festen Schlüssel und einen Namen zum Anzeigen;
//! Umbenennen verliert deshalb nichts. Schlüssel der mitgelieferten sind die Wörter und Feldnamen,
//! die schon immer in den Seiten stehen („Taufe“, „Vater“, `hausnummer`). Eigene Felder heißen
//! `f-…`, eigene Listen `l-…`; ihre Werte stehen beim Eintrag oder der Person unter `werte`, die
//! Zeilen der Listen beim Eintrag unter `listen`.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::format::{formatieren, stand};
use crate::speichern::{SpeicherFehler, atomar_schreiben};

/// Felder des Eintrags, deren Wert direkt im Eintrag steht.
pub const FEST_EINTRAG: [&str; 4] = ["datum", "hausnummer", "alter", "ursache"];
/// Felder der Person, deren Wert direkt in der Person steht. Rolle, Vorname und Name hat jede.
pub const FEST_PERSON: [&str; 5] = ["bezeichnung", "beruf", "stand", "herkunft", "geboren"];

/// Wann ein Eintrag von selbst aufbereitet wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Aufbereiten {
    #[default]
    Immer,
    MitPersonUndHaus,
    Nie,
}

/// Was eine Rolle bedeutet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rollenbedeutung {
    Hauptperson,
    Vater,
    Mutter,
    Braeutigam,
    Braut,
    Ehepartner,
    Pate,
    Zeuge,
    Besitzer,
}

/// Was ein Feld bedeutet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Feldbedeutung {
    Haus,
    Datum,
    Beruf,
    Zusatz,
    Gebaeude,
    Wert,
}

/// Wohnt, wer diese Rolle hat, im genannten Haus?
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Wohntregel {
    /// Nach Art und Bedeutung der Rolle ([`crate::aufbereiten::haushalt::wohnt`]).
    #[default]
    Ueblich,
    Ja,
    Nein,
    Fragen,
    /// Die Quelle sagt es nicht, und es wird auch nicht gefragt.
    Offen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Form {
    #[default]
    Text,
    Zahl,
    Betrag,
    Datum,
}

/// Woran ein Feld hängt.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum Wo {
    #[default]
    Eintrag,
    Person,
    /// Schlüssel der Liste.
    Liste(String),
}

impl From<String> for Wo {
    fn from(s: String) -> Self {
        match s.as_str() {
            "eintrag" => Wo::Eintrag,
            "person" => Wo::Person,
            _ => Wo::Liste(s),
        }
    }
}

impl From<Wo> for String {
    fn from(w: Wo) -> Self {
        match w {
            Wo::Eintrag => "eintrag".into(),
            Wo::Person => "person".into(),
            Wo::Liste(s) => s,
        }
    }
}

fn nein(b: &bool) -> bool {
    !b
}

fn vorgabe<T: Default + PartialEq>(t: &T) -> bool {
    *t == T::default()
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Rolle {
    pub schluessel: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bedeutet: Option<Rollenbedeutung>,
    #[serde(default, skip_serializing_if = "vorgabe")]
    pub wohnt: Wohntregel,
    #[serde(default, skip_serializing_if = "nein")]
    pub ausgeblendet: bool,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Feld {
    pub schluessel: String,
    pub name: String,
    #[serde(default)]
    pub form: Form,
    #[serde(default)]
    pub wo: Wo,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bedeutet: Option<Feldbedeutung>,
    #[serde(default, skip_serializing_if = "nein")]
    pub ausgeblendet: bool,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// Eine Liste, die sich im Eintrag wiederholt, etwa „Gebäude“.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Liste {
    pub schluessel: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "nein")]
    pub ausgeblendet: bool,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Art {
    pub schluessel: String,
    pub name: String,
    #[serde(default)]
    pub aufbereiten: Aufbereiten,
    #[serde(default)]
    pub rollen: Vec<Rolle>,
    #[serde(default)]
    pub felder: Vec<Feld>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub listen: Vec<Liste>,
    #[serde(default, skip_serializing_if = "nein")]
    pub ausgeblendet: bool,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

impl Art {
    /// Sichtbare Felder an dieser Stelle.
    pub fn felder_an<'a>(&'a self, wo: &'a Wo) -> impl Iterator<Item = &'a Feld> {
        self.felder
            .iter()
            .filter(move |f| f.wo == *wo && !f.ausgeblendet)
    }

    pub fn rolle(&self, schluessel: &str) -> Option<&Rolle> {
        self.rollen.iter().find(|r| r.schluessel == schluessel)
    }

    pub fn feld(&self, schluessel: &str) -> Option<&Feld> {
        self.felder.iter().find(|f| f.schluessel == schluessel)
    }
}

#[derive(Serialize, Deserialize)]
struct Datei {
    schema: u32,
    arten: Vec<Art>,
    #[serde(flatten)]
    rest: Map<String, Value>,
}

/// Die Arten eines Projekts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arten {
    pub arten: Vec<Art>,
    /// `stand` der gelesenen Datei; `None`: Es gibt keine, die Arten sind die mitgelieferten.
    pub stand: Option<String>,
    /// Die Datei ist da, aber nicht lesbar. Dann gelten die mitgelieferten, und sie wird nie
    /// überschrieben.
    pub fehler: Option<String>,
    rest: Map<String, Value>,
}

impl Default for Arten {
    fn default() -> Self {
        Arten::mitgeliefert()
    }
}

fn datei(daten: &Path) -> PathBuf {
    daten.join("_eintraege").join("arten.json")
}

impl Arten {
    pub fn mitgeliefert() -> Arten {
        Arten {
            arten: ueblich(),
            stand: None,
            fehler: None,
            rest: Map::new(),
        }
    }

    /// Hat das Projekt eigene Arten festgelegt?
    pub fn eigene(&self) -> bool {
        self.stand.is_some()
    }

    /// Liest die Arten aus dem Abschriftordner.
    pub fn laden(daten: &Path) -> Arten {
        let bytes = match std::fs::read(datei(daten)) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Arten::mitgeliefert(),
            Err(e) => return Arten::nicht_lesbar(e.to_string()),
        };
        match Arten::aus_bytes(&bytes) {
            Ok(a) => a,
            Err(e) => Arten::nicht_lesbar(e),
        }
    }

    fn nicht_lesbar(grund: String) -> Arten {
        Arten {
            fehler: Some(grund),
            ..Arten::mitgeliefert()
        }
    }

    fn aus_bytes(bytes: &[u8]) -> Result<Arten, String> {
        let v: Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        if v["schema"].as_u64().is_some_and(|n| n > 1) {
            return Err(tr!(
                "Die Datei kommt aus einer neueren Lesepult-Version.",
                "The file comes from a newer Lesepult version."
            )
            .into());
        }
        let d: Datei = serde_json::from_value(v).map_err(|e| e.to_string())?;
        Ok(Arten {
            arten: d.arten,
            stand: Some(stand(bytes)),
            fehler: None,
            rest: d.rest,
        })
    }

    /// Speichert und liefert die Arten mit neuem `stand`. Hat sich die Datei seit dem Laden
    /// geändert, kommt [`SpeicherFehler::Konflikt`], und nichts wird geschrieben. `zeit` ist
    /// `JJJJMMTT-HHMMSS`.
    pub fn speichern(&self, daten: &Path, zeit: &str) -> Result<Arten, SpeicherFehler> {
        if let Some(e) = &self.fehler {
            return Err(SpeicherFehler::Io(e.clone()));
        }
        let mut neu = self.clone();
        neu.schluessel_vergeben();
        let d = Datei {
            schema: 1,
            arten: neu.arten.clone(),
            rest: neu.rest.clone(),
        };
        let wert = serde_json::to_value(&d).map_err(|e| SpeicherFehler::Io(e.to_string()))?;
        let ziel = datei(daten);
        let sicherung = daten.join("_eintraege").join("_sicherung");
        let st = atomar_schreiben(
            &ziel,
            &sicherung,
            &formatieren(&wert),
            Some(self.stand.as_deref().unwrap_or("")),
            zeit,
            &mut |von, nach| std::fs::rename(von, nach),
            &mut |d: Duration| std::thread::sleep(d),
        )?;
        neu.stand = Some(st);
        Ok(neu)
    }

    /// Neue Arten und Rollen heißen in den Seiten wie beim ersten Speichern, damit auch eine
    /// ältere Version ein lesbares Wort zeigt.
    fn schluessel_vergeben(&mut self) {
        fn frei(name: &str, belegt: &[String]) -> String {
            let name = name.trim();
            if !belegt.iter().any(|b| b == name) {
                return name.to_owned();
            }
            (2..)
                .map(|n| format!("{name} {n}"))
                .find(|k| !belegt.contains(k))
                .unwrap_or_default()
        }
        // Auch ein mitgeliefertes Wort ist vergeben: Alte Seiten könnten es meinen.
        let mut belegt: Vec<String> = (self.arten.iter().map(|a| a.schluessel.clone()))
            .chain(vorlagen().into_iter().map(|a| a.schluessel))
            .collect();
        for a in &mut self.arten {
            if a.schluessel.is_empty() {
                a.schluessel = frei(&a.name, &belegt);
                belegt.push(a.schluessel.clone());
            }
            let mut rollen: Vec<String> = a.rollen.iter().map(|r| r.schluessel.clone()).collect();
            for r in a.rollen.iter_mut().filter(|r| r.schluessel.is_empty()) {
                r.schluessel = frei(&r.name, &rollen);
                rollen.push(r.schluessel.clone());
            }
        }
    }

    pub fn art(&self, schluessel: &str) -> Option<&Art> {
        self.arten.iter().find(|a| a.schluessel == schluessel)
    }

    /// Wie die Art heißt; eine unbekannte wie in der Seite.
    pub fn name<'a>(&'a self, schluessel: &'a str) -> &'a str {
        self.art(schluessel).map_or(schluessel, |a| &a.name)
    }

    /// Die Art zum Ausfüllen; eine unbekannte hat die üblichen Felder.
    pub fn zum_ausfuellen(&self, schluessel: &str) -> Cow<'_, Art> {
        match self.art(schluessel) {
            Some(a) => Cow::Borrowed(a),
            None => Cow::Owned(Art {
                schluessel: schluessel.into(),
                name: schluessel.into(),
                felder: felder_ueblich(),
                ..Art::default()
            }),
        }
    }

    /// Wie ein Feld oder eine Liste heißt, in der ersten Art, die es hat; sonst der Schlüssel.
    pub fn feldname<'a>(&'a self, schluessel: &'a str) -> &'a str {
        let ueblich = match schluessel {
            "vorname" => "Vorname",
            "name" => "Name",
            "rolle" => "Rolle",
            "zeilen" => "Zeilen",
            "bemerkung" => "Bemerkung",
            "folge" => "Zur Person davor",
            _ => schluessel,
        };
        let felder = self.arten.iter().flat_map(|a| &a.felder);
        let listen = self.arten.iter().flat_map(|a| &a.listen);
        felder
            .map(|f| (&f.schluessel, &f.name))
            .chain(listen.map(|l| (&l.schluessel, &l.name)))
            .find(|(k, _)| *k == schluessel)
            .map_or(ueblich, |(_, n)| n)
    }

    pub fn sichtbare(&self) -> impl Iterator<Item = &Art> {
        self.arten.iter().filter(|a| !a.ausgeblendet)
    }

    /// Schlüssel des Felds mit dieser Bedeutung am Eintrag oder an der Person. Kennt das Projekt
    /// die Art nicht, gilt das übliche Feld.
    pub fn feld_mit(&self, art: &str, wo: &Wo, b: Feldbedeutung) -> Option<&str> {
        match self.art(art) {
            Some(a) => {
                let passt = |f: &&Feld| f.wo == *wo && f.bedeutet == Some(b);
                let mut alle = a.felder.iter().filter(passt);
                let sichtbar = alle.clone().find(|f| !f.ausgeblendet);
                sichtbar
                    .or_else(|| alle.next())
                    .map(|f| f.schluessel.as_str())
            }
            None => match (wo, b) {
                (Wo::Eintrag, Feldbedeutung::Haus) => Some("hausnummer"),
                (Wo::Eintrag, Feldbedeutung::Datum) => Some("datum"),
                (Wo::Person, Feldbedeutung::Beruf) => Some("beruf"),
                (Wo::Person, Feldbedeutung::Zusatz) => Some("stand"),
                _ => None,
            },
        }
    }

    /// Das übliche Wort für eine Rolle, an dem die Regeln hängen („Vater“, „verstorben“). Eine
    /// übliche Rolle mit ihrer üblichen Bedeutung bleibt, wie sie ist.
    pub fn uebliche_rolle<'a>(&self, art: &str, rolle: &'a str) -> Cow<'a, str> {
        let Some(r) = self.art(art).and_then(|a| a.rolle(rolle)) else {
            return Cow::Borrowed(rolle);
        };
        if r.bedeutet == bedeutung_ueblich(rolle) {
            return Cow::Borrowed(rolle);
        }
        Cow::Borrowed(match r.bedeutet {
            None => "",
            Some(Rollenbedeutung::Hauptperson) if ["Taufe", "Konfirmation"].contains(&art) => {
                "Täufling"
            }
            Some(Rollenbedeutung::Hauptperson) => "verstorben",
            Some(Rollenbedeutung::Vater) => "Vater",
            Some(Rollenbedeutung::Mutter) => "Mutter",
            Some(Rollenbedeutung::Braeutigam) => "Bräutigam",
            Some(Rollenbedeutung::Braut) => "Braut",
            Some(Rollenbedeutung::Ehepartner) => "Ehefrau",
            Some(Rollenbedeutung::Pate) => "Pate",
            Some(Rollenbedeutung::Zeuge) => "Zeuge",
            Some(Rollenbedeutung::Besitzer) => "Besitzer",
        })
    }

    /// Gibt es irgendwo ein Feld mit dieser Bedeutung?
    pub fn kennt(&self, b: Feldbedeutung) -> bool {
        let mut felder = self.arten.iter().flat_map(|a| &a.felder);
        felder.any(|f| f.bedeutet == Some(b))
    }

    pub fn wohntregel(&self, art: &str, rolle: &str) -> Wohntregel {
        self.art(art)
            .and_then(|a| a.rolle(rolle))
            .map_or(Wohntregel::Ueblich, |r| r.wohnt)
    }
}

// ---------- Werte in der Seite ----------

/// Steht der Wert des Felds direkt im Objekt (sonst unter `werte`)?
pub fn ist_fest(schluessel: &str) -> bool {
    FEST_EINTRAG.contains(&schluessel) || FEST_PERSON.contains(&schluessel)
}

/// Der Wert eines Felds an Eintrag, Person oder Listenzeile.
pub fn wert<'a>(o: &'a Map<String, Value>, feld: &str) -> Option<&'a Value> {
    let v = if ist_fest(feld) {
        o.get(feld)
    } else {
        o.get("werte")?.get(feld)
    };
    v.filter(|v| !v.is_null())
}

/// Setzt den Wert eines eigenen Felds; leer entfernt ihn, und mit dem letzten auch `werte`.
pub fn eigenen_wert_setzen(o: &mut Map<String, Value>, feld: &str, text: &str) {
    if text.is_empty() {
        let leer = match o.get_mut("werte").and_then(Value::as_object_mut) {
            Some(w) => {
                w.shift_remove(feld);
                w.is_empty()
            }
            None => false,
        };
        if leer {
            o.shift_remove("werte");
        }
        return;
    }
    let w = o
        .entry("werte")
        .or_insert_with(|| Value::Object(Map::new()));
    if !w.is_object() {
        *w = Value::Object(Map::new());
    }
    if let Some(w) = w.as_object_mut() {
        w.insert(feld.into(), Value::String(text.into()));
    }
}

/// Merkt, dass die KI das Feld ausgefüllt hat und es noch kein Mensch bestätigt hat.
pub fn von_ki_merken(o: &mut Map<String, Value>, feld: &str) {
    let l = o.entry("von_ki").or_insert_with(|| Value::Array(vec![]));
    if !l.is_array() {
        *l = Value::Array(vec![]);
    }
    if let Some(l) = l.as_array_mut()
        && !l.iter().any(|k| k == feld)
    {
        l.push(feld.into());
    }
}

pub fn ist_von_ki(o: &Map<String, Value>, feld: &str) -> bool {
    let l = o.get("von_ki").and_then(Value::as_array);
    l.is_some_and(|l| l.iter().any(|k| k == feld))
}

/// Ein Mensch hat das Feld geändert.
pub fn von_ki_vergessen(o: &mut Map<String, Value>, feld: &str) {
    if let Some(l) = o.get_mut("von_ki").and_then(Value::as_array_mut) {
        l.retain(|k| k != feld);
        if l.is_empty() {
            o.shift_remove("von_ki");
        }
    }
}

/// Eintrag, Personen und Listenzeilen.
fn teile_mut(e: &mut Map<String, Value>) -> Vec<&mut Map<String, Value>> {
    let mut aus = Vec::new();
    for (k, v) in e {
        match (k.as_str(), v) {
            ("personen", Value::Array(l)) => aus.extend(l.iter_mut()),
            ("listen", Value::Object(l)) => {
                aus.extend(l.values_mut().filter_map(Value::as_array_mut).flatten());
            }
            _ => {}
        }
    }
    aus.into_iter().filter_map(Value::as_object_mut).collect()
}

/// Ein Mensch hat den ganzen Eintrag bestätigt. Wahr, wenn etwas zu bestätigen war.
pub fn bestaetigen(e: &mut Map<String, Value>) -> bool {
    let mut etwas = e.shift_remove("von_ki").is_some();
    for t in teile_mut(e) {
        etwas |= t.shift_remove("von_ki").is_some();
    }
    etwas
}

/// Steht im Eintrag etwas von der KI, das noch niemand bestätigt hat?
pub fn etwas_von_ki(e: &Map<String, Value>) -> bool {
    let hier = |o: &Value| o.get("von_ki").is_some();
    let personen = e.get("personen").and_then(Value::as_array);
    let listen = e.get("listen").and_then(Value::as_object);
    let listen = listen.into_iter().flat_map(|l| l.values());
    e.contains_key("von_ki")
        || personen.into_iter().flatten().any(hier)
        || listen.filter_map(Value::as_array).flatten().any(hier)
}

/// Woher ein Eintrag der KI kommt und ob ein Mensch ihn geprüft hat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VonKi {
    /// `None`: nicht bekannt.
    pub programm: Option<String>,
    /// Alles, was die KI eingetragen hat, hat ein Mensch bestätigt oder geändert.
    pub geprueft: bool,
}

/// Merkt am Eintrag, dass die KI darin geschrieben hat. Anders als `von_ki` bleibt das nach dem
/// Bestätigen stehen.
pub fn ki_vermerken(e: &mut Map<String, Value>, programm: Option<&str>) {
    let alt = e.get("ki").and_then(|k| k.get("programm")?.as_str());
    let programm = programm.or(alt).map(str::to_owned);
    if !e.get("ki").is_some_and(Value::is_object) {
        e.insert("ki".into(), Value::Object(Map::new()));
    }
    if let Some(k) = e.get_mut("ki").and_then(Value::as_object_mut) {
        k.insert("programm".into(), programm.into());
    }
}

/// `None`: Der Eintrag ist ganz von einem Menschen. Einträge aus älteren Fassungen haben nur
/// `von_ki`.
pub fn ki_stand(e: &Map<String, Value>) -> Option<VonKi> {
    let ki = e.get("ki").and_then(Value::as_object);
    let offen = etwas_von_ki(e);
    (ki.is_some() || offen).then(|| VonKi {
        programm: ki.and_then(|k| k.get("programm")?.as_str().map(str::to_owned)),
        geprueft: !offen,
    })
}

/// Die Zeilen einer Liste im Eintrag.
pub fn listenzeilen<'a>(
    e: &'a Map<String, Value>,
    liste: &str,
) -> impl Iterator<Item = &'a Map<String, Value>> + use<'a> {
    e.get("listen")
        .and_then(|l| l.get(liste))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
}

/// Welche Schlüssel von Arten, Rollen, Feldern und Listen ein Bestand benutzt.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Benutzt {
    /// Art → Zahl der Einträge.
    pub arten: BTreeMap<String, usize>,
    /// (Art, Rolle)
    pub rollen: BTreeSet<(String, String)>,
    /// (Art, Feld oder Liste), nur mit Inhalt
    pub felder: BTreeSet<(String, String)>,
}

impl Benutzt {
    pub fn dazu(&mut self, s: &crate::seite::Seite) {
        let eintraege = s.doc().get("eintraege").and_then(Value::as_array);
        for e in eintraege.into_iter().flatten().filter_map(Value::as_object) {
            let art = e.get("art").and_then(Value::as_str).unwrap_or("");
            *self.arten.entry(art.into()).or_default() += 1;
            self.ausgefuellt(art, e, &FEST_EINTRAG);
            let personen = e.get("personen").and_then(Value::as_array);
            for p in personen.into_iter().flatten().filter_map(Value::as_object) {
                self.ausgefuellt(art, p, &FEST_PERSON);
                if let Some(r) = p.get("rolle").and_then(Value::as_str) {
                    self.rollen.insert((art.into(), r.into()));
                }
            }
            let listen = e.get("listen").and_then(Value::as_object);
            for l in listen.into_iter().flatten().map(|(l, _)| l) {
                for z in listenzeilen(e, l) {
                    self.felder.insert((art.into(), l.clone()));
                    self.ausgefuellt(art, z, &[]);
                }
            }
        }
    }

    fn ausgefuellt(&mut self, art: &str, o: &Map<String, Value>, fest: &[&str]) {
        let voll = |v: &Value| !v.is_null() && v.as_str().is_none_or(|t| !t.trim().is_empty());
        let eigene = o.get("werte").and_then(Value::as_object);
        let eigene = eigene.into_iter().flatten().filter(|(_, v)| voll(v));
        let direkt = fest.iter().copied().filter(|f| o.get(*f).is_some_and(voll));
        for f in direkt.chain(eigene.map(|(k, _)| k.as_str())) {
            self.felder.insert((art.into(), f.into()));
        }
    }
}

// ---------- Mitgelieferte Arten ----------

/// Übliche Rollen ([`crate::seite`], `FORMAT.md`) und was sie bedeuten.
const ROLLEN: [(&str, Option<Rollenbedeutung>); 14] = {
    use Rollenbedeutung as R;
    [
        ("verstorben", Some(R::Hauptperson)),
        ("Täufling", Some(R::Hauptperson)),
        ("Vater", Some(R::Vater)),
        ("Mutter", Some(R::Mutter)),
        ("Ehemann", Some(R::Ehepartner)),
        ("Ehefrau", Some(R::Ehepartner)),
        ("Bräutigam", Some(R::Braeutigam)),
        ("Braut", Some(R::Braut)),
        ("Vater des Bräutigams", Some(R::Vater)),
        ("Mutter der Braut", Some(R::Mutter)),
        ("Zeuge", Some(R::Zeuge)),
        ("Pate", Some(R::Pate)),
        ("Patin", Some(R::Pate)),
        ("Taufender", None),
    ]
};

fn bedeutung_ueblich(rolle: &str) -> Option<Rollenbedeutung> {
    if rolle == "Besitzer" {
        return Some(Rollenbedeutung::Besitzer);
    }
    ROLLEN.iter().find(|r| r.0 == rolle).and_then(|r| r.1)
}

fn feld(schluessel: &str, name: &str, form: Form, wo: Wo, b: Option<Feldbedeutung>) -> Feld {
    Feld {
        schluessel: schluessel.into(),
        name: name.into(),
        form,
        wo,
        bedeutet: b,
        ..Feld::default()
    }
}

/// Die Felder, die bisher jeder Eintrag hatte.
fn felder_ueblich() -> Vec<Feld> {
    use Feldbedeutung as B;
    use Form::{Datum, Text};
    vec![
        feld("datum", "Datum", Datum, Wo::Eintrag, Some(B::Datum)),
        feld("hausnummer", "Haus", Text, Wo::Eintrag, Some(B::Haus)),
        feld("alter", "Alter", Text, Wo::Eintrag, None),
        feld("ursache", "Ursache", Text, Wo::Eintrag, None),
        feld("bezeichnung", "Bezeichnung", Text, Wo::Person, None),
        feld("beruf", "Beruf", Text, Wo::Person, Some(B::Beruf)),
        feld("stand", "Stand", Text, Wo::Person, Some(B::Zusatz)),
        feld("herkunft", "Herkunft", Text, Wo::Person, None),
        feld("geboren", "Geboren", Text, Wo::Person, None),
    ]
}

/// Ist das eine der Arten, die es ohne eigene Festlegung gibt?
pub fn mitgeliefert(art: &str) -> bool {
    ueblich().iter().any(|a| a.schluessel == art)
}

fn ueblich() -> Vec<Art> {
    let art = |name: &str, aufbereiten, rollen: &[&str]| Art {
        schluessel: name.into(),
        name: name.into(),
        aufbereiten,
        rollen: rollen
            .iter()
            .map(|r| Rolle {
                schluessel: (*r).into(),
                name: (*r).into(),
                bedeutet: bedeutung_ueblich(r),
                ..Rolle::default()
            })
            .collect(),
        felder: felder_ueblich(),
        ..Art::default()
    };
    use Aufbereiten::{Immer, MitPersonUndHaus, Nie};
    vec![
        art(
            "Taufe",
            Immer,
            &["Täufling", "Vater", "Mutter", "Pate", "Patin", "Taufender"],
        ),
        art(
            "Tod",
            Immer,
            &["verstorben", "Ehemann", "Ehefrau", "Vater", "Mutter"],
        ),
        art(
            "Trauung",
            Immer,
            &[
                "Bräutigam",
                "Braut",
                "Vater des Bräutigams",
                "Mutter der Braut",
                "Zeuge",
            ],
        ),
        art("Konfirmation", Immer, &["Täufling", "Vater", "Mutter"]),
        art("Jahrtag", Immer, &["verstorben", "Ehemann", "Ehefrau"]),
        art("Statistik", Nie, &[]),
        art("Notiz", MitPersonUndHaus, &[]),
        art("Buchbeschreibung", Nie, &[]),
    ]
}

/// Woraus man im Projekt eine Art machen kann: die üblichen und weitere.
pub fn vorlagen() -> Vec<Art> {
    use Feldbedeutung as B;
    use Form::{Betrag, Datum, Text};
    let rolle = |name: &str, b| Rolle {
        schluessel: name.into(),
        name: name.into(),
        bedeutet: Some(b),
        wohnt: Wohntregel::Offen,
        ..Rolle::default()
    };
    let gebaeude = || Wo::Liste("l-gebaeude".into());
    let mut aus = ueblich();
    aus.push(Art {
        schluessel: "Brandkataster".into(),
        name: "Brandkataster".into(),
        rollen: vec![rolle("Besitzer", Rollenbedeutung::Besitzer)],
        felder: vec![
            feld("hausnummer", "Hausnummer", Text, Wo::Eintrag, Some(B::Haus)),
            feld("datum", "Jahr", Datum, Wo::Eintrag, Some(B::Datum)),
            feld("beruf", "Beruf", Text, Wo::Person, Some(B::Beruf)),
            feld("stand", "Zusatz", Text, Wo::Person, Some(B::Zusatz)),
            feld("f-gebaeude", "Gebäude", Text, gebaeude(), Some(B::Gebaeude)),
            feld("f-anschlag", "Anschlag", Betrag, gebaeude(), Some(B::Wert)),
            feld("f-abgang", "Abgang", Datum, gebaeude(), None),
        ],
        listen: vec![Liste {
            schluessel: "l-gebaeude".into(),
            name: "Gebäude".into(),
            ..Liste::default()
        }],
        ..Art::default()
    });
    aus.push(Art {
        schluessel: "Bürgerbuch".into(),
        name: "Bürgerbuch".into(),
        rollen: vec![rolle("Bürger", Rollenbedeutung::Hauptperson)],
        felder: vec![
            feld("datum", "Datum", Datum, Wo::Eintrag, Some(B::Datum)),
            feld("hausnummer", "Hausnummer", Text, Wo::Eintrag, Some(B::Haus)),
            feld("beruf", "Beruf", Text, Wo::Person, Some(B::Beruf)),
            feld("stand", "Zusatz", Text, Wo::Person, Some(B::Zusatz)),
            feld("herkunft", "Herkunft", Text, Wo::Person, None),
            feld("f-buergergeld", "Bürgergeld", Betrag, Wo::Eintrag, None),
        ],
        ..Art::default()
    });
    aus
}
