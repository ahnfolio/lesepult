//! Welche Menschen noch zu vergleichen sind: Wer könnte dieselbe Person sein, wer heißt nur
//! gleich, und wen kennt die Hausgeschichte? Entschieden wird hier nichts.

use super::PersonOrt;
use super::besitzer::Besitzerbestand;
use super::erschliessen::{alt_jung, belegt, beruf_gleich, partner, partner_gleich, widerspruch};
use super::fassung::{Aufbereitet, AufbereitetePerson};
use super::haushalt::ist_taeufling;
use super::hauspersonen::Hausperson;
use super::namen::{Namensform, Namensvergleich};
use super::personen::{Mensch, Nennung, beruf, getrennte, haus, ist_frau, jahr_von, nennungen};
use super::regelwerk::Regelwerk;
use std::collections::{BTreeMap, HashMap, HashSet};

/// Mehr Jahre Abstand sprechen für eine andere Generation (wie in der Hausgeschichte).
const GENERATION: i32 = 25;
/// Ab so vielen Personen gleichen Namens sagt der Name allein nichts (wie in der Hausgeschichte).
const HAEUFIG: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FallArt {
    /// Könnten dieselbe Person sein oder eine der Hausgeschichte.
    Vergleichen,
    /// Heißen gleich, sind aber verschiedene Personen; noch nicht bestätigt.
    Verschieden,
    Erledigt,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fall {
    /// Bleibt bei jeder Neuberechnung gleich, solange derselbe Fall besteht.
    pub schluessel: String,
    pub art: FallArt,
    /// Stellen in `Fassung::menschen`.
    pub menschen: Vec<usize>,
    /// Was dagegen spricht oder fehlt; bei `Verschieden`, was sie unterscheidet.
    pub gruende: Vec<String>,
}

/// Was der Eintrag über eine Person sagt, zum Gegenüberstellen.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Angaben {
    /// Hausnummer und Zählung.
    pub haus: Option<(String, String)>,
    /// Bei Frauen ohne eigenen der des Mannes.
    pub beruf: Option<String>,
    /// Vorname und, wenn genannt, Familienname.
    pub partner: Option<(String, Option<String>)>,
    pub jahr: Option<i32>,
    /// Vorname des Kindes, bei Eltern.
    pub kind: Option<String>,
}

pub fn angaben(e: &Aufbereitet, p: &AufbereitetePerson) -> Angaben {
    let text = |s: &str| s.to_owned();
    let eltern = ["vater", "mutter"].contains(&p.geschrieben.rolle.to_lowercase().as_str());
    Angaben {
        haus: haus(e).map(|(nr, z)| (text(nr), text(z))),
        beruf: beruf((e, p)).map(text),
        partner: partner(e, p)
            .and_then(|q| Some((text(belegt(&q.vorname)?), belegt(&q.name).map(text)))),
        jahr: jahr_von((e, p)),
        kind: (e.personen.iter().filter(|_| eltern))
            .find(|q| ist_taeufling(&q.geschrieben.rolle))
            .and_then(|q| belegt(&q.vorname).map(text)),
    }
}

/// Ein Mensch mit allem, was zum Vergleichen nötig ist.
struct Blick<'a> {
    wer: Vec<Nennung<'a>>,
    /// Vorname und Familienname, wie sie gemeint sind.
    name: (&'a str, &'a str),
    form: Namensform,
    jahre: Vec<i32>,
    haeuser: Vec<(&'a str, &'a str)>,
    berufe: Vec<&'a str>,
    partner: Vec<&'a AufbereitetePerson>,
    /// „alt“ (wahr) oder „jung“, wenn es dabeisteht.
    alt: Option<bool>,
}

enum Urteil {
    Nichts,
    Fragen(Vec<String>),
    Verschieden(Vec<String>),
}

/// Trifft es auf ein Paar zu? `None`, wenn es sich bei keinem sagen lässt.
fn eines<A, B>(a: &[A], b: &[B], gleich: impl Fn(&A, &B) -> Option<bool>) -> Option<bool> {
    a.iter()
        .flat_map(|x| b.iter().map(move |y| (x, y)))
        .filter_map(|(x, y)| gleich(x, y))
        .reduce(|x, y| x || y)
}

fn verschieden_alt(a: Option<bool>, b: Option<bool>) -> bool {
    a.zip(b).is_some_and(|(x, y)| x != y)
}

impl<'a> Blick<'a> {
    fn neu(wer: Vec<Nennung<'a>>) -> Option<Blick<'a>> {
        let name = wer
            .iter()
            .find_map(|(_, p)| Some((belegt(&p.vorname)?, belegt(&p.name)?)))?;
        Some(Blick {
            form: Namensform::neu(name.0, name.1)?,
            name,
            jahre: wer.iter().filter_map(|n| jahr_von(*n)).collect(),
            haeuser: wer.iter().filter_map(|n| haus(n.0)).collect(),
            berufe: wer.iter().filter_map(|n| beruf(*n)).collect(),
            partner: wer.iter().filter_map(|n| partner(n.0, n.1)).collect(),
            alt: wer
                .iter()
                .find_map(|n| alt_jung(&n.1.geschrieben.stand.text)),
            wer,
        })
    }

    fn frau(&self) -> bool {
        self.wer.iter().any(|n| ist_frau(&n.1.geschrieben.rolle))
    }
}

fn abstand(a: &[i32], b: &[i32]) -> Option<i32> {
    a.iter()
        .flat_map(|x| b.iter().map(move |y| (x - y).abs()))
        .min()
}

/// Vergleicht zwei Menschen mit gleichem oder ähnlichem Namen. `haeufig`: So viele andere heißen genauso, dass der Name allein nichts sagt.
fn urteilen(a: &Blick, b: &Blick, haeufig: bool, regeln: &Regelwerk) -> Urteil {
    let im_selben = |x: &Nennung, y: &Nennung| Some(std::ptr::eq(x.0, y.0));
    if eines(&a.wer, &b.wer, im_selben) == Some(true) {
        return Urteil::Nichts;
    }
    let genau = a.name == b.name;
    let hat_haus = eines(&a.haeuser, &b.haeuser, |x, y| Some(x == y));
    let hat_partner = eines(&a.partner, &b.partner, |x, y| {
        partner_gleich(Some(x), Some(y))
    });
    if !genau && hat_haus != Some(true) && hat_partner != Some(true) {
        return Urteil::Nichts;
    }
    let hat_beruf = eines(&a.berufe, &b.berufe, |x, y| {
        Some(beruf_gleich(x, y, regeln))
    });
    // Der Vorname der Frau allein ist dann zu wenig.
    if !genau && hat_haus == Some(false) && hat_beruf == Some(false) {
        return Urteil::Nichts;
    }
    let ferne = abstand(&a.jahre, &b.jahre);
    let mut dagegen: Vec<String> = Vec::new();
    if verschieden_alt(a.alt, b.alt) {
        dagegen.push("„alt“ und „jung“".into());
    }
    if ferne.is_some_and(|j| j > GENERATION) {
        dagegen.push(format!("über {GENERATION} Jahre auseinander"));
    }
    let fremd = !dagegen.is_empty();
    if hat_beruf == Some(false) {
        dagegen.push("anderer Beruf".into());
    }
    if hat_haus == Some(false) {
        dagegen.push("anderes Haus".into());
    }
    if hat_partner == Some(false) {
        let wer = if a.frau() {
            "anderer Ehemann"
        } else {
            "andere Ehefrau"
        };
        dagegen.push(wer.into());
    }
    let anders = fremd || [hat_beruf, hat_haus].contains(&Some(false));
    if anders && (fremd || hat_partner != Some(true)) {
        return if genau {
            Urteil::Verschieden(dagegen)
        } else {
            Urteil::Nichts
        };
    }
    let belege = [hat_beruf, hat_haus, hat_partner];
    let fragen = hat_partner == Some(true)
        || if genau {
            belege.contains(&Some(true)) || !haeufig
        } else {
            hat_beruf == Some(true) && hat_haus == Some(true)
        };
    if !fragen {
        return Urteil::Nichts;
    }
    let tot = |x: &Nennung, y: &Nennung| {
        widerspruch(*x, *y)
            .filter(|w| w.ends_with("gestorben"))
            .map(str::to_owned)
    };
    let tod = a
        .wer
        .iter()
        .flat_map(|x| b.wer.iter().map(move |y| (x, y)))
        .find_map(|(x, y)| tot(x, y));
    dagegen.extend(tod);
    if !genau {
        dagegen.push("andere Schreibweise".into());
    }
    if let Some(j) = ferne.filter(|j| j.unsigned_abs() > regeln.abstand_jahre) {
        dagegen.push(format!("{j} Jahre auseinander"));
    }
    for (da, was) in [
        (hat_haus.is_some(), "Haus fehlt"),
        (hat_beruf.is_some(), "Beruf fehlt"),
        (ferne.is_some(), "Datum fehlt"),
    ] {
        if !da {
            dagegen.push(was.into());
        }
    }
    Urteil::Fragen(dagegen)
}

/// Zusammenhang zwischen Menschen: Wer gehört zum selben Fall?
struct Verbund(Vec<usize>);

impl Verbund {
    fn wurzel(&self, mut i: usize) -> usize {
        while self.0[i] != i {
            i = self.0[i];
        }
        i
    }

    fn verbinden(&mut self, a: usize, b: usize) {
        let (a, b) = (self.wurzel(a), self.wurzel(b));
        self.0[a.max(b)] = a.min(b);
    }

    /// Gruppen ab zwei Gliedern, nach ihrem ersten.
    fn gruppen(&self) -> BTreeMap<usize, Vec<usize>> {
        let mut g: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for i in 0..self.0.len() {
            g.entry(self.wurzel(i)).or_default().push(i);
        }
        g.retain(|_, v| v.len() > 1);
        g
    }
}

fn dazu(gruende: &mut Vec<String>, neu: &[String]) {
    for g in neu {
        if !gruende.contains(g) {
            gruende.push(g.clone());
        }
    }
}

pub(super) fn vergleichen(
    alle: &[Aufbereitet],
    menschen: &mut [Mensch],
    regeln: &Regelwerk,
    besitzer: Option<&Besitzerbestand>,
) -> Vec<Fall> {
    let ort = nennungen(alle);
    let blicke: Vec<Option<Blick>> = menschen
        .iter()
        .map(|m| Blick::neu(m.nennungen.iter().map(|o| ort[o]).collect()))
        .collect();
    let bei: HashMap<&PersonOrt, usize> = menschen
        .iter()
        .enumerate()
        .flat_map(|(i, m)| m.nennungen.iter().map(move |o| (o, i)))
        .collect();
    let getrennt: HashSet<(usize, usize)> = getrennte(regeln, &ort)
        .into_iter()
        .filter_map(|(a, b)| Some((*bei.get(a)?, *bei.get(b)?)))
        .filter(|(a, b)| a != b)
        .collect();

    let mut je_name: BTreeMap<(&str, &str), Vec<usize>> = BTreeMap::new();
    for (i, b) in blicke.iter().enumerate() {
        if let Some(b) = b {
            je_name.entry(b.name).or_default().push(i);
        }
    }
    let namen: Vec<(&Blick, &[usize])> = je_name
        .values()
        .filter_map(|g| Some((blicke[g[0]].as_ref()?, g.as_slice())))
        .collect();

    let mut fragen: BTreeMap<(usize, usize), Vec<String>> = BTreeMap::new();
    let mut verschieden: BTreeMap<(usize, usize), Vec<String>> = BTreeMap::new();
    let mut paar_pruefen = |i: usize, j: usize, haeufig: bool| {
        let (i, j) = (i.min(j), i.max(j));
        let (Some(a), Some(b)) = (&blicke[i], &blicke[j]) else {
            return;
        };
        let (x, y) = (menschen[i].hausperson, menschen[j].hausperson);
        if getrennt.contains(&(i, j)) || x.zip(y).is_some_and(|(x, y)| x != y) {
            return;
        }
        match urteilen(a, b, haeufig, regeln) {
            Urteil::Nichts => {}
            Urteil::Fragen(g) => drop(fragen.insert((i, j), g)),
            Urteil::Verschieden(g) => drop(verschieden.insert((i, j), g)),
        }
    };
    // Erst die Namen vergleichen, dann nur noch, wer passend heißt.
    for (k, (a, hier)) in namen.iter().enumerate() {
        for (n, i) in hier.iter().enumerate() {
            for j in &hier[n + 1..] {
                paar_pruefen(*i, *j, hier.len() >= HAEUFIG);
            }
        }
        for (b, dort) in &namen[k + 1..] {
            if a.form.vergleichen(&b.form) != Namensvergleich::Anders {
                for (i, j) in hier.iter().flat_map(|i| dort.iter().map(move |j| (*i, *j))) {
                    paar_pruefen(i, j, true);
                }
            }
        }
    }

    if let Some(b) = besitzer {
        let vergeben: HashSet<i64> = menschen.iter().filter_map(|m| m.hausperson).collect();
        let suche = Haussuche::neu(b);
        for (m, blick) in menschen.iter_mut().zip(&blicke) {
            if let (Some(blick), None) = (blick, m.hausperson) {
                m.moeglich = suche.finden(blick, regeln);
                m.moeglich
                    .retain(|id| !vergeben.contains(id) && !m.nicht.contains(id));
            }
        }
    }

    let schluessel = |art: &str, i: usize| {
        let o = &menschen[i].nennungen[0];
        format!("{art}:{}#{}#{}", o.eintrag.rel, o.eintrag.id, o.platz)
    };
    let mut aus = Vec::new();
    let mut verbund = Verbund((0..menschen.len()).collect());
    for (i, j) in fragen.keys() {
        verbund.verbinden(*i, *j);
    }
    let mut je_fall: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    for ((i, _), g) in &fragen {
        dazu(je_fall.entry(verbund.wurzel(*i)).or_default(), g);
    }
    let mut offen: BTreeMap<usize, Vec<usize>> = verbund.gruppen();
    let gefragt: HashSet<usize> = offen.values().flatten().copied().collect();
    // Gleicher Name, verschiedene Personen: erst, wenn zum Namen nichts mehr zu fragen ist.
    let paar = |a: usize, b: usize| (a.min(b), a.max(b));
    for glieder in je_name.values().filter(|g| g.len() > 1) {
        if glieder.iter().any(|i| gefragt.contains(i)) {
            continue;
        }
        let mut rest = glieder.clone();
        while let Some(&erster) = rest.first() {
            let mut dabei = vec![erster];
            let mut gruende = Vec::new();
            for &i in &rest[1..] {
                let passt = |&j: &usize| {
                    verschieden.contains_key(&paar(i, j)) || getrennt.contains(&(i, j))
                };
                if dabei.iter().all(passt) {
                    for &j in &dabei {
                        if let Some(g) = verschieden.get(&paar(i, j)) {
                            dazu(&mut gruende, g);
                        }
                    }
                    dabei.push(i);
                }
            }
            rest.retain(|i| !dabei.contains(i));
            if !gruende.is_empty() {
                aus.push(Fall {
                    schluessel: schluessel("verschieden", erster),
                    art: FallArt::Verschieden,
                    menschen: dabei,
                    gruende,
                });
            }
        }
    }

    // Wer dort schon steht, wird auch dort nach der Hausgeschichte gefragt.
    let dort: HashSet<usize> = aus.iter().flat_map(|f: &Fall| f.menschen.clone()).collect();
    for (i, m) in menschen.iter().enumerate() {
        if !m.moeglich.is_empty() && !gefragt.contains(&i) && !dort.contains(&i) {
            offen.insert(i, vec![i]);
        }
    }
    let in_arbeit: HashSet<usize> = offen.values().flatten().copied().collect();
    for (i, glieder) in offen {
        let mut gruende = je_fall.remove(&i).unwrap_or_default();
        if glieder.len() > 1 && gruende.is_empty() {
            gruende.push("mehrere kommen in Frage".into());
        }
        aus.push(Fall {
            schluessel: schluessel("vergleichen", i),
            art: FallArt::Vergleichen,
            menschen: glieder,
            gruende,
        });
    }

    // Erledigt: bestätigt Verschiedene zusammen, sonst jeder, zu dem es etwas zu sagen gibt.
    let noch_offen: HashSet<usize> = aus.iter().flat_map(|f| f.menschen.clone()).collect();
    let mut verbund = Verbund((0..menschen.len()).collect());
    for (i, j) in &getrennt {
        if !noch_offen.contains(i) && !noch_offen.contains(j) {
            verbund.verbinden(*i, *j);
        }
    }
    let gruppen = verbund.gruppen();
    let gezeigt: HashSet<usize> = gruppen.values().flatten().copied().collect();
    let einzeln = menschen.iter().enumerate().filter(|(i, m)| {
        !in_arbeit.contains(i)
            && !gezeigt.contains(i)
            && (m.nennungen.len() > 1 || m.hausperson.is_some() || !m.nicht.is_empty())
    });
    let mut fertig: Vec<Vec<usize>> = gruppen.into_values().collect();
    fertig.extend(einzeln.map(|(i, _)| vec![i]));
    fertig.sort();
    aus.extend(fertig.into_iter().map(|g| Fall {
        schluessel: schluessel("erledigt", g[0]),
        art: FallArt::Erledigt,
        menschen: g,
        gruende: Vec::new(),
    }));
    aus
}

/// Personen der Hausgeschichte nach Namen.
struct Haussuche<'a> {
    b: &'a Besitzerbestand,
    formen: Vec<(Namensform, &'a Hausperson)>,
    eimer: HashMap<(bool, String), Vec<usize>>,
    anzahl: HashMap<Namensform, usize>,
    /// Es gibt dort nur eine Zählung.
    eine_zaehlung: bool,
}

impl<'a> Haussuche<'a> {
    fn neu(b: &'a Besitzerbestand) -> Self {
        let formen: Vec<(Namensform, &Hausperson)> = b
            .personen()
            .filter_map(|p| Some((Namensform::neu(&p.vorname, &p.nachname)?, p)))
            .collect();
        let mut eimer: HashMap<(bool, String), Vec<usize>> = HashMap::new();
        let mut anzahl: HashMap<Namensform, usize> = HashMap::new();
        for (i, (f, _)) in formen.iter().enumerate() {
            eimer.entry((false, f.vor[0].clone())).or_default().push(i);
            eimer.entry((true, f.nach.clone())).or_default().push(i);
            *anzahl.entry(f.clone()).or_default() += 1;
        }
        let zaehlungen: HashSet<&str> = b
            .personen()
            .flat_map(|p| p.nennungen.iter().map(|n| n.zaehlung.as_str()))
            .collect();
        Haussuche {
            b,
            formen,
            eimer,
            anzahl,
            eine_zaehlung: zaehlungen.len() == 1,
        }
    }

    /// Wer dort gemeint sein könnte, die am besten Belegten zuerst.
    fn finden(&self, m: &Blick, regeln: &Regelwerk) -> Vec<i64> {
        let mut stellen: Vec<usize> = [(false, m.form.vor[0].clone()), (true, m.form.nach.clone())]
            .iter()
            .filter_map(|k| self.eimer.get(k))
            .flatten()
            .copied()
            .collect();
        stellen.sort_unstable();
        stellen.dedup();
        let (haeuser, berufe, jahre) = (&m.haeuser, &m.berufe, &m.jahre);
        let kinder: Vec<Namensform> = m
            .wer
            .iter()
            .filter(|n| {
                ["vater", "mutter"].contains(&n.1.geschrieben.rolle.to_lowercase().as_str())
            })
            .flat_map(|n| &n.0.personen)
            .filter(|p| ist_taeufling(&p.geschrieben.rolle))
            .filter_map(|p| Namensform::neu(belegt(&p.vorname)?, m.name.1))
            .collect();
        let mut aus: Vec<(usize, i64)> = Vec::new();
        for (form, p) in stellen.into_iter().map(|i| &self.formen[i]) {
            let gleich = match m.form.vergleichen(form) {
                Namensvergleich::Anders => continue,
                v => v == Namensvergleich::Gleich,
            };
            let hier = |z: &str, nr: &str| {
                p.nennungen.iter().any(|n| {
                    n.nummer == nr && (n.zaehlung == z || z.is_empty() && self.eine_zaehlung)
                })
            };
            let im_haus = haeuser.iter().any(|(nr, z)| hier(z, nr));
            let anderes_haus = !im_haus && !haeuser.is_empty() && !p.nennungen.is_empty();
            let gleicher_beruf = p
                .beruf
                .as_ref()
                .filter(|_| !berufe.is_empty())
                .map(|b| berufe.iter().any(|x| beruf_gleich(x, b, regeln)));
            let kind = p
                .kinder
                .iter()
                .filter_map(|k| self.b.person(*k))
                .filter_map(|k| Namensform::neu(&k.vorname, m.name.1))
                .any(|k| {
                    kinder
                        .iter()
                        .any(|x| x.vergleichen(&k) == Namensvergleich::Gleich)
                });
            let zu_weit = p.zeit().is_some_and(|(von, bis)| {
                let ferne = jahre.iter().map(|j| (von - j).max(j - bis).max(0)).min();
                ferne.is_some_and(|f| f > GENERATION)
            });
            let tot = p
                .sterbejahr
                .is_some_and(|s| jahre.iter().any(|j| *j > s + 1));
            let ungeboren = p
                .geburtsjahr
                .is_some_and(|g| jahre.iter().any(|j| *j < g + 15));
            let alt = p.zusatz.as_deref().and_then(alt_jung);
            if zu_weit
                || tot
                || ungeboren
                || verschieden_alt(m.alt, alt)
                || (!gleich && !im_haus)
                // Wer umzieht, kann den Beruf wechseln; dann muss aber das Kind passen.
                || (anderes_haus && gleicher_beruf == Some(false) && !kind)
                || (self.anzahl[form] >= HAEUFIG && !im_haus && !kind)
            {
                continue;
            }
            let belege = 2 * usize::from(im_haus)
                + 2 * usize::from(kind)
                + usize::from(gleicher_beruf == Some(true));
            aus.push((belege, p.id));
        }
        aus.sort_by_key(|(n, id)| (std::cmp::Reverse(*n), *id));
        aus.into_iter().map(|a| a.1).collect()
    }
}
