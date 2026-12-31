//! Projektweite Regeln (`_aufbereitung/regeln.json`). Alles Ortsbezogene ist hier Angabe,
//! nichts davon steht in den Regeln selbst.

use super::PersonOrt;
use super::antworten::GemeintFeld;
use super::vorschlaege::KiKurz;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// Eine Zählung der Häuser und die Jahre, in denen sie galt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Zaehlung {
    pub name: String,
    pub von: Option<i32>,
    pub bis: Option<i32>,
}

/// Eine Person in einem Eintrag, und wie sie dort geschrieben stand, als jemand antwortete.
/// Steht heute anderes da, gilt die Antwort für sie nicht mehr.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Genannt {
    #[serde(flatten)]
    pub ort: PersonOrt,
    pub geschrieben: String,
}

/// Eine Person der Hausgeschichte. Wen er heute meint, sagt
/// [`Besitzerbestand::zu_verweis`](super::besitzer::Besitzerbestand::zu_verweis).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Hausverweis {
    /// Gilt nur zusammen mit dem Namen: Die Nummer kann dort neu vergeben werden.
    pub id: i64,
    pub name: String,
    /// Dauerhafte Kennung der Person (ab Schema 6 der Hausgeschichte).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kennung: Option<String>,
    /// Kennung der Projektdatei, aus der die Person stammt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub projekt: Option<String>,
}

impl Hausverweis {
    /// Meinen beide dieselbe Person, soweit es sich ohne die Projektdatei sagen lässt?
    pub fn gleich(&self, b: &Hausverweis) -> bool {
        match (&self.kennung, &b.kennung) {
            (Some(x), Some(y)) => x == y,
            _ => self.id == b.id,
        }
    }
}

/// Was jemand über mehrere Nennungen entschieden hat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Gruppenantwort {
    /// Eine Person, gesucht unter diesem Namen.
    Zusammen {
        wer: Vec<Genannt>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        vorname: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
    /// Je Liste eine andere Person.
    Getrennt(Vec<Vec<Genannt>>),
    Zugeordnet {
        wer: Vec<Genannt>,
        person: Hausverweis,
    },
    NichtZugeordnet {
        wer: Vec<Genannt>,
        person: Hausverweis,
    },
}

/// Wo eine Abkürzung steht. Dieselbe kann als Vorname etwas anderes heißen als im Beruf.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum KurzArt {
    Vorname,
    Beruf,
    Gebaeude,
    /// Irgendwo in der Abschrift. Gilt auch in Einträgen, wo es für das Feld nichts Eigenes gibt.
    Text,
}

impl KurzArt {
    pub const ALLE: [KurzArt; 4] = [
        KurzArt::Vorname,
        KurzArt::Beruf,
        KurzArt::Gebaeude,
        KurzArt::Text,
    ];

    /// Das Feld im Eintrag. [`KurzArt::Text`] hat keines; Angaben im Eintrag haben diese Art nie.
    pub fn feld(self) -> GemeintFeld {
        match self {
            KurzArt::Vorname | KurzArt::Text => GemeintFeld::Vorname,
            KurzArt::Beruf => GemeintFeld::Beruf,
            KurzArt::Gebaeude => GemeintFeld::Gebaeude,
        }
    }
}

/// Fehlt ein Feld in der Datei, gilt sein Wert aus [`Regelwerk::vorgabe`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Regelwerk {
    /// Abkürzung eines Vornamens → Bedeutungen; mehrere heißt nachfragen.
    pub abkuerzungen: BTreeMap<String, Vec<String>>,
    /// Dasselbe für Berufe („Häck.“).
    pub abkuerzungen_beruf: BTreeMap<String, Vec<String>>,
    /// Dasselbe für Gebäude („Nebengeb.“).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub abkuerzungen_gebaeude: BTreeMap<String, Vec<String>>,
    /// Dasselbe für alles andere in der Abschrift.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub abkuerzungen_text: BTreeMap<String, Vec<String>>,
    /// Bedeutungen der KI, zu denen ein Mensch nein gesagt hat.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub abkuerzungen_ki_nein: BTreeMap<String, Vec<String>>,
    /// Was die KI zu Abkürzungen gesagt hat; steht in einer eigenen Datei.
    #[serde(skip)]
    pub ki: BTreeMap<String, KiKurz>,
    /// Geschriebener Familienname → gemeinter.
    pub familiennamen: BTreeMap<String, String>,
    /// Berufe, die sich nicht widersprechen, je Gruppe.
    pub berufe_gleich: Vec<Vec<String>>,
    pub zaehlungen: Vec<Zaehlung>,
    /// Bis zu dieser Hausnummer sind alle Zählungen gleich.
    pub gleich_bis: Option<u32>,
    /// Höchstens so viele Jahre dürfen zwischen zwei Nennungen liegen.
    pub abstand_jahre: u32,
    /// Gruppe von Einträgen → Name der Zählung.
    pub zaehlung_je_gruppe: BTreeMap<String, String>,
    pub gruppen: Vec<Gruppenantwort>,
    /// Unbekannte Felder bleiben unverändert erhalten, auch `vorauswahl` aus Fassungen bis 0.8.
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

impl Default for Regelwerk {
    fn default() -> Self {
        Self::vorgabe()
    }
}

/// Übliche Abkürzungen deutscher Vornamen.
const VORNAMEN: [(&str, &[&str]); 41] = [
    ("Ad.", &["Adam"]),
    ("Andr.", &["Andreas"]),
    ("Ant.", &["Anton"]),
    ("Barb.", &["Barbara"]),
    ("Barth.", &["Bartholomäus"]),
    ("Bernh.", &["Bernhard"]),
    ("Casp.", &["Kaspar"]),
    ("Cath.", &["Katharina"]),
    ("Chr.", &["Christian", "Christoph"]),
    ("Christ.", &["Christian", "Christina", "Christoph"]),
    ("Conr.", &["Konrad"]),
    ("Dor.", &["Dorothea"]),
    ("Elis.", &["Elisabeth"]),
    ("Ferd.", &["Ferdinand"]),
    ("Friedr.", &["Friedrich"]),
    ("Frz.", &["Franz"]),
    ("Gg.", &["Georg"]),
    ("Heinr.", &["Heinrich"]),
    ("Ign.", &["Ignaz"]),
    ("Jac.", &["Jakob"]),
    ("Jak.", &["Jakob"]),
    ("Joh.", &["Johann", "Johannes"]),
    ("Jos.", &["Joseph"]),
    ("Kasp.", &["Kaspar"]),
    ("Kath.", &["Katharina"]),
    ("Kil.", &["Kilian"]),
    ("Konr.", &["Konrad"]),
    ("Leonh.", &["Leonhard"]),
    ("Lor.", &["Lorenz"]),
    ("Magd.", &["Magdalena"]),
    ("Marg.", &["Margaretha"]),
    ("Mart.", &["Martin"]),
    ("Matth.", &["Matthäus", "Matthias"]),
    ("Mich.", &["Michael"]),
    ("Nic.", &["Nikolaus"]),
    ("Nik.", &["Nikolaus"]),
    ("Phil.", &["Philipp"]),
    ("Seb.", &["Sebastian"]),
    ("Ther.", &["Theresia"]),
    ("Val.", &["Valentin"]),
    ("Wilh.", &["Wilhelm"]),
];

/// Übliche Abkürzungen deutscher Schriftstücke; mehrere Bedeutungen heißt nachfragen.
const WOERTER: [(&str, &[&str]); 14] = [
    ("No.", &["Nummer"]),
    ("Nr.", &["Nummer"]),
    ("S.", &["Sohn", "Seite"]),
    ("T.", &["Tochter", "Tag"]),
    ("Wwe.", &["Witwe"]),
    ("d.", &["der", "des", "den", "die"]),
    ("dto.", &["dito"]),
    ("geb.", &["geborene", "geboren"]),
    ("gest.", &["gestorben"]),
    ("led.", &["ledig"]),
    ("u.", &["und"]),
    ("v.", &["von"]),
    ("verh.", &["verheiratet"]),
    ("Hs.", &["Haus"]),
];

fn als_regeln(liste: &[(&str, &[&str])]) -> BTreeMap<String, Vec<String>> {
    let voll = |v: &[&str]| v.iter().map(|w| (*w).to_owned()).collect();
    liste.iter().map(|(k, v)| ((*k).into(), voll(v))).collect()
}

/// Was `kurz` ohne Zutun des Projekts heißt; leer: nichts mitgeliefert.
pub fn mitgeliefert(art: KurzArt, kurz: &str) -> &'static [&'static str] {
    let liste: &[_] = match art {
        KurzArt::Vorname => &VORNAMEN,
        KurzArt::Text => &WOERTER,
        KurzArt::Beruf | KurzArt::Gebaeude => &[],
    };
    liste.iter().find(|v| v.0 == kurz).map_or(&[], |v| v.1)
}

impl Regelwerk {
    pub fn kurz(&self, art: KurzArt) -> &BTreeMap<String, Vec<String>> {
        match art {
            KurzArt::Vorname => &self.abkuerzungen,
            KurzArt::Beruf => &self.abkuerzungen_beruf,
            KurzArt::Gebaeude => &self.abkuerzungen_gebaeude,
            KurzArt::Text => &self.abkuerzungen_text,
        }
    }

    pub fn kurz_mut(&mut self, art: KurzArt) -> &mut BTreeMap<String, Vec<String>> {
        match art {
            KurzArt::Vorname => &mut self.abkuerzungen,
            KurzArt::Beruf => &mut self.abkuerzungen_beruf,
            KurzArt::Gebaeude => &mut self.abkuerzungen_gebaeude,
            KurzArt::Text => &mut self.abkuerzungen_text,
        }
    }

    /// Hat jemand im Projekt festgelegt, was `kurz` in dieser Art heißt?
    pub fn eigene(&self, art: KurzArt, kurz: &str) -> bool {
        let b = self.kurz(art).get(kurz);
        b.is_some_and(|b| b.len() == 1 && !mitgeliefert(art, kurz).eq(b))
    }

    /// Unter welcher Art steht, was `kurz` in einer Angabe der Art `art` heißt? Was jemand für die
    /// ganze Abschrift festgelegt hat, geht dem Mitgelieferten vor.
    pub fn quelle(&self, art: KurzArt, kurz: &str) -> KurzArt {
        if self.abkuerzungen_text.contains_key(kurz) && !self.eigene(art, kurz) {
            KurzArt::Text
        } else {
            art
        }
    }

    /// Mögliche Bedeutungen in einer Angabe der Art `art`.
    pub fn bedeutungen(&self, art: KurzArt, kurz: &str) -> Option<&Vec<String>> {
        self.kurz(self.quelle(art, kurz)).get(kurz)
    }

    /// Die Antwort der KI zu `kurz`, solange kein Mensch nein gesagt hat.
    pub fn von_ki(&self, kurz: &str) -> Option<&KiKurz> {
        let nein = self.abkuerzungen_ki_nein.get(kurz);
        (self.ki.get(kurz)).filter(|k| !nein.is_some_and(|n| n.contains(&k.wert)))
    }

    /// Dasselbe, wenn sie sicher war und es ohne sie offen wäre: Dann gilt es.
    pub fn ki_gilt(&self, art: KurzArt, kurz: &str) -> Option<&KiKurz> {
        let klar = self.bedeutungen(art, kurz).is_some_and(|b| b.len() == 1);
        self.von_ki(kurz).filter(|k| k.sicher && !klar)
    }

    /// Vorgabe für jedes Projekt, ohne Ortsbezug.
    pub fn vorgabe() -> Regelwerk {
        Regelwerk {
            abkuerzungen: als_regeln(&VORNAMEN),
            abkuerzungen_beruf: BTreeMap::new(),
            abkuerzungen_gebaeude: BTreeMap::new(),
            abkuerzungen_text: als_regeln(&WOERTER),
            abkuerzungen_ki_nein: BTreeMap::new(),
            ki: BTreeMap::new(),
            familiennamen: BTreeMap::new(),
            berufe_gleich: Vec::new(),
            zaehlungen: Vec::new(),
            gleich_bis: None,
            abstand_jahre: 10,
            zaehlung_je_gruppe: BTreeMap::new(),
            gruppen: Vec::new(),
            rest: Map::new(),
        }
    }

    /// Vorgabe für das Dickert-Projekt.
    pub fn vorgabe_zellingen() -> Regelwerk {
        let z = |name: &str, von, bis| Zaehlung {
            name: name.into(),
            von,
            bis,
        };
        Regelwerk {
            berufe_gleich: vec![vec!["Bauer".into(), "Häcker".into(), "Ökonom".into()]],
            zaehlungen: vec![
                z("Zählung 1796", None, Some(1817)),
                z("Zählung 1817", Some(1817), None),
            ],
            gleich_bis: Some(179),
            ..Regelwerk::vorgabe()
        }
    }
}
