//! Dauerhafte Kennungen für die Übergabe an die Hausgeschichte: Projekt, Eintrag und Nennung
//! (eine Person in einem Eintrag). Regeln in `docs/uebergabe-format.md`, „Kennungen“.
//!
//! Die `id` eines Eintrags ist nur je Seite eindeutig, und Personen haben erst seit den eigenen
//! Eintragsarten eine. Ist sie bekannt, zählt nur sie. Sonst steht hier zu jeder übergebenen
//! Nennung, mit welcher Rolle und welchem Namen sie dastand; daran wird sie wiedererkannt, nie
//! am Platz allein. Zeilen von Listen haben immer eine `id`.

use super::EintragOrt;
use super::PersonOrt;
use super::fassung::Fassung;
use super::haushalt::ist_taeufling;
use super::namen::vereinfachen;
use super::personen::geschrieben;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Was aus einer früher übergebenen Nennung geworden ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Zustand {
    #[default]
    Da,
    /// Neu, während eine frühere desselben Eintrags ungeklärt ist: Es könnte dieselbe sein.
    Fraglich,
    /// Nicht sicher wiedergefunden; danach wird gefragt.
    Ungeklaert,
    /// Steht nicht mehr im Eintrag. Kommt sie wieder, bekommt sie ihre Kennung zurück.
    Weg,
}

impl Zustand {
    fn im_eintrag(self) -> bool {
        matches!(self, Zustand::Da | Zustand::Fraglich)
    }
}

fn ist_da(z: &Zustand) -> bool {
    *z == Zustand::Da
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Nennungskennung {
    pub kennung: String,
    /// `id` der Person in der Seitendatei.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub rolle: String,
    pub geschrieben: String,
    #[serde(default, skip_serializing_if = "ist_da")]
    pub zustand: Zustand,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

impl Nennungskennung {
    /// Könnten beide dieselbe Nennung sein? Mit anderer Rolle und anderem Namen nicht.
    fn kann_sein(&self, b: &Nennungskennung) -> bool {
        passt_id(&self.id, &b.id)
            && (rolle(&self.rolle) == rolle(&b.rolle)
                || (!self.geschrieben.is_empty() && self.geschrieben == b.geschrieben))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Eintragskennung {
    pub kennung: String,
    #[serde(default)]
    pub nennungen: Vec<Nennungskennung>,
    /// `id` einer Listenzeile → ihre Kennung; bleibt, auch wenn die Zeile gerade fehlt.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub listenzeilen: BTreeMap<String, String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// `_aufbereitung/kennungen.json`
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Kennungen {
    /// Kennung des Projekts.
    pub herkunft: String,
    /// Seite → `id` des Eintrags → Kennungen.
    #[serde(default)]
    pub seiten: BTreeMap<String, BTreeMap<String, Eintragskennung>>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// Welche Kennung gerade wozu gehört.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Zuordnung {
    pub eintraege: HashMap<EintragOrt, String>,
    pub nennungen: HashMap<PersonOrt, String>,
    /// Eintrag und `id` der Zeile.
    pub listenzeilen: HashMap<(EintragOrt, String), String>,
    /// Frühere Nennungen, die nicht sicher wiederzufinden sind.
    pub ungeklaert: HashMap<EintragOrt, Vec<String>>,
}

/// Ein Eintrag hat noch keine `id`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OhneId(pub EintragOrt);

/// Eine früher übergebene Nennung, die gerade nicht sicher wiederzufinden ist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ungeklaert {
    pub eintrag: EintragOrt,
    pub kennung: String,
    pub rolle: String,
    pub geschrieben: String,
    /// Wer es heute sein könnte.
    pub moeglich: Vec<Nennungskennung>,
}

/// Zwei bekannte und verschiedene ids sind nie dieselbe Person.
fn passt_id(a: &Option<String>, b: &Option<String>) -> bool {
    a.is_none() || b.is_none() || a == b
}

/// Rolle zum Vergleichen; „Kind“ und „Täufling“ sind dieselbe.
fn rolle(r: &str) -> String {
    if ist_taeufling(r) {
        "kind".into()
    } else {
        r.trim().to_lowercase()
    }
}

/// Dieselbe Stelle, nur anders gelesen: ein Name fehlte, ist ausgeschrieben oder wenig anders.
fn nur_anders_gelesen(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (
        vereinfachen(a).chars().collect(),
        vereinfachen(b).chars().collect(),
    );
    if a.is_empty() || b.is_empty() {
        return true;
    }
    let mut reihe: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut schraeg = reihe[0];
        reihe[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let neu = (schraeg + usize::from(x != y))
                .min(reihe[j] + 1)
                .min(reihe[j + 1] + 1);
            schraeg = std::mem::replace(&mut reihe[j + 1], neu);
        }
    }
    reihe[b.len()] <= (a.len().min(b.len()) / 3).max(1)
}

/// Eine Nennung, wie sie heute dasteht.
struct Heute {
    platz: usize,
    id: Option<String>,
    rolle: String,
    geschrieben: String,
}

impl Eintragskennung {
    /// Findet jede heutige Nennung unter den früheren wieder oder gibt ihr eine neue Kennung.
    /// Liefert die Stelle in `nennungen` je heutiger Nennung.
    fn abgleichen(&mut self, heute: &[Heute], neu: &mut dyn FnMut() -> String) -> Vec<usize> {
        let alt = &mut self.nennungen;
        let mut wer: Vec<Option<usize>> = vec![None; heute.len()];
        let mut frei: Vec<bool> = vec![true; alt.len()];
        // Mehrere Gleiche, von denen welche fehlen: Welche, lässt sich nicht sagen.
        let mut unklar: BTreeSet<usize> = BTreeSet::new();

        for (i, h) in heute.iter().enumerate().filter(|(_, h)| h.id.is_some()) {
            if let Some(j) = (0..alt.len()).find(|&j| frei[j] && alt[j].id == h.id) {
                wer[i] = Some(j);
                frei[j] = false;
            }
        }

        // Gleiche Rolle und gleicher Name; erst unter denen, die zuletzt dastanden.
        for stufe in [
            &[Zustand::Da, Zustand::Fraglich][..],
            &[Zustand::Ungeklaert],
            &[Zustand::Weg],
        ] {
            let mut gleich: BTreeMap<(String, &str), Vec<usize>> = BTreeMap::new();
            for (i, h) in heute.iter().enumerate().filter(|(i, _)| wer[*i].is_none()) {
                gleich
                    .entry((rolle(&h.rolle), &h.geschrieben))
                    .or_default()
                    .push(i);
            }
            for ((r, name), hier) in gleich {
                let passt = |j: &usize| hier.iter().any(|&i| passt_id(&heute[i].id, &alt[*j].id));
                let dort: Vec<usize> = (0..alt.len())
                    .filter(|&j| frei[j] && stufe.contains(&alt[j].zustand))
                    .filter(passt)
                    .filter(|&j| alt[j].geschrieben == name && rolle(&alt[j].rolle) == r)
                    .collect();
                if stufe[0] == Zustand::Da && dort.len() > hier.len() {
                    unklar.extend(dort);
                    continue;
                }
                for i in hier {
                    let passt = |j: &&usize| frei[**j] && passt_id(&heute[i].id, &alt[**j].id);
                    if let Some(&j) = dort.iter().find(passt) {
                        wer[i] = Some(j);
                        frei[j] = false;
                    }
                }
            }
        }

        // Je Rolle ist genau eine übrig, und der Name ist nur anders gelesen.
        let rollen: BTreeSet<String> = heute.iter().map(|h| rolle(&h.rolle)).collect();
        for r in rollen {
            let hier: Vec<usize> = (0..heute.len())
                .filter(|&i| wer[i].is_none() && rolle(&heute[i].rolle) == r)
                .collect();
            let dort: Vec<usize> = (0..alt.len())
                .filter(|&j| frei[j] && !unklar.contains(&j) && alt[j].zustand != Zustand::Weg)
                .filter(|&j| rolle(&alt[j].rolle) == r)
                .collect();
            if let ([i], [j]) = (hier.as_slice(), dort.as_slice())
                && passt_id(&heute[*i].id, &alt[*j].id)
                && nur_anders_gelesen(&heute[*i].geschrieben, &alt[*j].geschrieben)
            {
                wer[*i] = Some(*j);
                frei[*j] = false;
            }
        }

        for (_, n) in alt.iter_mut().enumerate().filter(|(j, _)| frei[*j]) {
            if n.zustand.im_eintrag() {
                n.zustand = Zustand::Ungeklaert;
            }
        }
        let stellen: Vec<usize> = heute
            .iter()
            .zip(wer)
            .map(|(h, w)| match w {
                Some(j) => {
                    let n = &mut alt[j];
                    if n.rolle != h.rolle || n.geschrieben != h.geschrieben {
                        (n.rolle, n.geschrieben) = (h.rolle.clone(), h.geschrieben.clone());
                    }
                    if h.id.is_some() {
                        n.id.clone_from(&h.id);
                    }
                    if n.zustand != Zustand::Fraglich {
                        n.zustand = Zustand::Da;
                    }
                    j
                }
                None => {
                    alt.push(Nennungskennung {
                        kennung: neu(),
                        id: h.id.clone(),
                        rolle: h.rolle.clone(),
                        geschrieben: h.geschrieben.clone(),
                        zustand: Zustand::Fraglich,
                        rest: Map::new(),
                    });
                    alt.len() - 1
                }
            })
            .collect();
        self.aufraeumen();
        stellen
    }

    /// Ungeklärt ist nur, für wen jemand Neues in Frage kommt, und fraglich nur, wer in Frage
    /// kommt.
    fn aufraeumen(&mut self) {
        let n = &mut self.nennungen;
        for (z, gegen, sonst) in [
            (Zustand::Ungeklaert, Zustand::Fraglich, Zustand::Weg),
            (Zustand::Fraglich, Zustand::Ungeklaert, Zustand::Da),
        ] {
            for i in 0..n.len() {
                if n[i].zustand == z && !n.iter().any(|x| x.zustand == gegen && x.kann_sein(&n[i]))
                {
                    n[i].zustand = sonst;
                }
            }
        }
    }
}

impl Kennungen {
    /// Gibt jedem Eintrag und jeder Nennung der Fassung (immer die des ganzen Projekts) ihre
    /// Kennung; `neu` erzeugt eine. Fehlt einem Eintrag die `id`, ändert sich nichts.
    pub fn zuordnen(
        &mut self,
        f: &Fassung,
        nicht_gelesen: &[String],
        neu: &mut dyn FnMut() -> String,
    ) -> Result<Zuordnung, OhneId> {
        let orte = || f.eintraege.iter().map(|e| &e.geschrieben.ort);
        if let Some(o) = orte().find(|o| o.id.starts_with('#')) {
            return Err(OhneId(o.clone()));
        }
        if self.herkunft.is_empty() {
            self.herkunft = neu();
        }
        self.verschobene_seiten(f, nicht_gelesen);
        let mut z = Zuordnung::default();
        for e in &f.eintraege {
            let ort = &e.geschrieben.ort;
            let k = self
                .seiten
                .entry(ort.rel.clone())
                .or_default()
                .entry(ort.id.clone())
                .or_insert_with(|| Eintragskennung {
                    kennung: neu(),
                    nennungen: Vec::new(),
                    listenzeilen: BTreeMap::new(),
                    rest: Map::new(),
                });
            let heute: Vec<Heute> = e
                .personen
                .iter()
                .map(|p| Heute {
                    platz: p.ort.platz,
                    id: p.geschrieben.id.clone(),
                    rolle: p.ort.rolle.clone(),
                    geschrieben: geschrieben(p),
                })
                .collect();
            let stellen = k.abgleichen(&heute, neu);
            for (h, j) in heute.into_iter().zip(stellen) {
                let person = PersonOrt {
                    eintrag: ort.clone(),
                    platz: h.platz,
                    rolle: h.rolle,
                };
                z.nennungen.insert(person, k.nennungen[j].kennung.clone());
            }
            for l in &e.geschrieben.listen {
                let kennung = k.listenzeilen.entry(l.id.clone()).or_insert_with(&mut *neu);
                let stelle = (ort.clone(), l.id.clone());
                z.listenzeilen.insert(stelle, kennung.clone());
            }
            let mut offen: Vec<String> = k
                .nennungen
                .iter()
                .filter(|n| n.zustand == Zustand::Ungeklaert)
                .map(|n| n.kennung.clone())
                .collect();
            if !offen.is_empty() {
                offen.sort();
                z.ungeklaert.insert(ort.clone(), offen);
            }
            z.eintraege.insert(ort.clone(), k.kennung.clone());
        }
        Ok(z)
    }

    /// Steht ein bekannter Eintrag jetzt auf genau einer anderen Seite, wurde sie umbenannt oder
    /// verschoben. Ist die alte Seite noch da oder nur nicht lesbar, ist die andere eine Kopie.
    fn verschobene_seiten(&mut self, f: &Fassung, nicht_gelesen: &[String]) {
        let mut hier: HashMap<&str, Vec<&str>> = HashMap::new();
        for e in &f.eintraege {
            let o = &e.geschrieben.ort;
            hier.entry(&o.id).or_default().push(&o.rel);
        }
        let mut wege: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
        for (rel, eintraege) in &self.seiten {
            if nicht_gelesen.contains(rel) {
                continue;
            }
            for id in eintraege.keys() {
                if let Some([ziel]) = hier.get(id.as_str()).map(Vec::as_slice)
                    && ziel != rel
                    && !self.seiten.get(*ziel).is_some_and(|s| s.contains_key(id))
                {
                    let nach = ((*ziel).to_owned(), id.clone());
                    wege.entry(nach).or_default().push(rel.clone());
                }
            }
        }
        for ((ziel, id), von) in wege {
            let [von] = von.as_slice() else { continue };
            let k = self.seiten.get_mut(von).and_then(|s| s.remove(&id));
            if let Some(k) = k {
                self.seiten.entry(ziel).or_default().insert(id, k);
            }
            if self.seiten.get(von).is_some_and(BTreeMap::is_empty) {
                self.seiten.remove(von);
            }
        }
    }

    /// Früher übergebene Nennungen, nach denen zu fragen ist.
    pub fn offene(&self) -> Vec<Ungeklaert> {
        let mut aus = Vec::new();
        for (rel, eintraege) in &self.seiten {
            for (id, k) in eintraege {
                let mit = |z| k.nennungen.iter().filter(move |n| n.zustand == z);
                aus.extend(mit(Zustand::Ungeklaert).map(|n| {
                    Ungeklaert {
                        eintrag: EintragOrt {
                            rel: rel.clone(),
                            id: id.clone(),
                        },
                        kennung: n.kennung.clone(),
                        rolle: n.rolle.clone(),
                        geschrieben: n.geschrieben.clone(),
                        moeglich: mit(Zustand::Fraglich)
                            .filter(|x| x.kann_sein(n))
                            .cloned()
                            .collect(),
                    }
                }));
            }
        }
        aus
    }

    /// Jemand hat gesagt, wer die ungeklärte Nennung `alt` heute ist (`Some`: ihre jetzige
    /// Kennung) oder dass sie nicht mehr im Eintrag steht. Wahr, wenn es die Frage noch gab.
    pub fn beantworten(&mut self, o: &EintragOrt, alt: &str, heute: Option<&str>) -> bool {
        let Some(k) = self.seiten.get_mut(&o.rel).and_then(|s| s.get_mut(&o.id)) else {
            return false;
        };
        let finden = |k: &Eintragskennung, kennung: &str, z: Zustand| {
            let mut n = k.nennungen.iter();
            n.position(|n| n.kennung == kennung && n.zustand == z)
        };
        let Some(i) = finden(k, alt, Zustand::Ungeklaert) else {
            return false;
        };
        match heute {
            Some(h) => {
                let Some(j) = finden(k, h, Zustand::Fraglich) else {
                    return false;
                };
                k.nennungen[j].kennung = alt.to_owned();
                k.nennungen[j].zustand = Zustand::Da;
                k.nennungen.remove(i);
            }
            None => k.nennungen[i].zustand = Zustand::Weg,
        }
        k.aufraeumen();
        true
    }
}
