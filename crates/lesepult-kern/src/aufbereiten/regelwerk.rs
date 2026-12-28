//! Projektweite Regeln (`_aufbereitung/regeln.json`). Alles Ortsbezogene ist hier Angabe,
//! nichts davon steht in den Regeln selbst.

use super::PersonOrt;
use super::antworten::GemeintFeld;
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

/// Was ein Merkmal erfüllen muss, damit jemand vorab angehakt ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Bedingung {
    /// Muss bekannt sein und passen.
    Passt,
    /// Darf fehlen, aber nicht widersprechen.
    KeinWiderspruch,
    Egal,
}

/// Wann passt jemand zu denen, die schon angehakt sind?
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Auswahlregel {
    pub name: String,
    pub an: bool,
    pub haus: Bedingung,
    pub beruf: Bedingung,
    pub partner: Bedingung,
    pub kind: Bedingung,
    /// So viele von Haus, Beruf, Ehepartner und Kind müssen passen.
    pub mindestens: u32,
    /// So viele Jahre dürfen dazwischenliegen.
    pub jahre: u32,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

impl Default for Auswahlregel {
    fn default() -> Self {
        Auswahlregel {
            name: String::new(),
            an: true,
            haus: Bedingung::KeinWiderspruch,
            beruf: Bedingung::KeinWiderspruch,
            partner: Bedingung::KeinWiderspruch,
            kind: Bedingung::Egal,
            mindestens: 1,
            jahre: 25,
            rest: Map::new(),
        }
    }
}

/// Mehrere Regeln; angehakt wird, wenn genug von ihnen zutreffen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Regelliste {
    /// So viele Regeln müssen zutreffen. Sind weniger eingeschaltet, dann alle.
    pub zutreffen: u32,
    pub regeln: Vec<Auswahlregel>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

impl Default for Regelliste {
    fn default() -> Self {
        Regelliste {
            zutreffen: 1,
            regeln: Vec::new(),
            rest: Map::new(),
        }
    }
}

/// Regeln für die Vorauswahl in „Personen“. Eine Vorauswahl ist keine Antwort: Sie wird nie
/// gespeichert und folgt deshalb jeder Änderung der Regeln.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Vorauswahl {
    pub abschrift: Regelliste,
    pub hausgeschichte: Regelliste,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

impl Default for Vorauswahl {
    fn default() -> Self {
        let regel = |name: &str| Auswahlregel {
            name: name.into(),
            ..Auswahlregel::default()
        };
        let liste = |regeln| Regelliste {
            regeln,
            ..Regelliste::default()
        };
        Vorauswahl {
            abschrift: liste(vec![
                Auswahlregel {
                    mindestens: 0,
                    ..regel("Nichts widerspricht")
                },
                Auswahlregel {
                    haus: Bedingung::Egal,
                    partner: Bedingung::Passt,
                    ..regel("Umgezogen")
                },
            ]),
            hausgeschichte: liste(vec![
                Auswahlregel {
                    haus: Bedingung::Passt,
                    mindestens: 2,
                    ..regel("Gleiches Haus")
                },
                Auswahlregel {
                    haus: Bedingung::Egal,
                    mindestens: 2,
                    ..regel("Umgezogen")
                },
            ]),
            rest: Map::new(),
        }
    }
}

/// Wo eine Abkürzung steht. Dieselbe kann als Vorname etwas anderes heißen als im Beruf.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum KurzArt {
    Vorname,
    Beruf,
    Gebaeude,
}

impl KurzArt {
    pub const ALLE: [KurzArt; 3] = [KurzArt::Vorname, KurzArt::Beruf, KurzArt::Gebaeude];

    pub fn feld(self) -> GemeintFeld {
        match self {
            KurzArt::Vorname => GemeintFeld::Vorname,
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
    pub vorauswahl: Vorauswahl,
    /// Unbekannte Felder bleiben unverändert erhalten.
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

/// Was `kurz` ohne Zutun des Projekts heißt; leer: nichts mitgeliefert.
pub fn mitgeliefert(art: KurzArt, kurz: &str) -> &'static [&'static str] {
    match art {
        KurzArt::Vorname => VORNAMEN.iter().find(|v| v.0 == kurz).map_or(&[], |v| v.1),
        KurzArt::Beruf | KurzArt::Gebaeude => &[],
    }
}

impl Regelwerk {
    pub fn kurz(&self, art: KurzArt) -> &BTreeMap<String, Vec<String>> {
        match art {
            KurzArt::Vorname => &self.abkuerzungen,
            KurzArt::Beruf => &self.abkuerzungen_beruf,
            KurzArt::Gebaeude => &self.abkuerzungen_gebaeude,
        }
    }

    pub fn kurz_mut(&mut self, art: KurzArt) -> &mut BTreeMap<String, Vec<String>> {
        match art {
            KurzArt::Vorname => &mut self.abkuerzungen,
            KurzArt::Beruf => &mut self.abkuerzungen_beruf,
            KurzArt::Gebaeude => &mut self.abkuerzungen_gebaeude,
        }
    }

    /// Vorgabe für jedes Projekt, ohne Ortsbezug.
    pub fn vorgabe() -> Regelwerk {
        Regelwerk {
            abkuerzungen: VORNAMEN
                .iter()
                .map(|(k, v)| ((*k).into(), v.iter().map(|w| (*w).into()).collect()))
                .collect(),
            abkuerzungen_beruf: BTreeMap::new(),
            abkuerzungen_gebaeude: BTreeMap::new(),
            familiennamen: BTreeMap::new(),
            berufe_gleich: Vec::new(),
            zaehlungen: Vec::new(),
            gleich_bis: None,
            abstand_jahre: 10,
            zaehlung_je_gruppe: BTreeMap::new(),
            gruppen: Vec::new(),
            vorauswahl: Vorauswahl::default(),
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
