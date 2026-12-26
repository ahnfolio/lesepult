//! Regeln für Vornamen (Abkürzungen) und Familiennamen (Schreibweisen).

use super::gemeint::{Gemeint, Grund, Sicherheit, wie_geschrieben};
use super::geschrieben::{Angabe, GeschriebenerEintrag, Herkunft};
use super::regelwerk::Regelwerk;
use std::collections::HashMap;

/// Wörter eines Vornamens; „Joh.Gg.“ sind zwei.
fn woerter(text: &str) -> impl Iterator<Item = &str> {
    text.split_whitespace().flat_map(|w| w.split_inclusive('.'))
}

/// Abkürzungen in der Angabe, die nicht genau eine Bedeutung haben, mit den möglichen (keine:
/// unbekannt).
pub fn mehrdeutig(a: &Angabe, regeln: &Regelwerk) -> Vec<(String, Vec<String>)> {
    woerter(&a.text)
        .filter_map(|w| match regeln.abkuerzungen.get(w) {
            Some(b) if b.len() == 1 => None,
            Some(b) => Some((w.to_owned(), b.clone())),
            None => w.ends_with('.').then(|| (w.to_owned(), Vec::new())),
        })
        .collect()
}

pub fn vorname(a: &Angabe, regeln: &Regelwerk) -> Gemeint {
    let g = wie_geschrieben(a);
    if g.sicherheit == Sicherheit::Fragen || a.text.is_empty() {
        return g;
    }
    if let Some((kurz, moeglich)) = mehrdeutig(a, regeln).first() {
        let grund = if moeglich.is_empty() {
            format!("Abkürzung „{kurz}“ unbekannt")
        } else {
            format!("„{kurz}“ kann {} sein", moeglich.join(" oder "))
        };
        return Gemeint {
            grund: Grund::Offen(grund),
            sicherheit: Sicherheit::Fragen,
            ..g
        };
    }
    let voll = woerter(&a.text)
        .map(|w| regeln.abkuerzungen.get(w).map_or(w, |b| b[0].as_str()))
        .collect::<Vec<_>>()
        .join(" ");
    if voll == a.text {
        return g;
    }
    Gemeint {
        wert: Some(voll),
        grund: Grund::Abkuerzung,
        ..g
    }
}

/// Zum Vergleichen: klein, ohne Umlautpunkte, th→t, ck→k, tz→z, dt→t, Doppelbuchstaben einfach.
pub fn vereinfachen(name: &str) -> String {
    let mut t = name.to_lowercase();
    for (von, nach) in [
        ("ae", "a"),
        ("oe", "o"),
        ("ue", "u"),
        ("ä", "a"),
        ("ö", "o"),
        ("ü", "u"),
        ("ß", "s"),
        ("th", "t"),
        ("ck", "k"),
        ("tz", "z"),
        ("dt", "t"),
    ] {
        t = t.replace(von, nach);
    }
    let mut z: Vec<char> = t.chars().filter(|c| c.is_alphanumeric()).collect();
    z.dedup();
    z.into_iter().collect()
}

/// Höchstens ein Zeichen anders, zu viel oder zu wenig?
fn fast_gleich(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let (kurz, lang) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    if lang.len() - kurz.len() > 1 {
        return false;
    }
    let vorn = kurz.iter().zip(&lang).take_while(|(x, y)| x == y).count();
    let ab = vorn + usize::from(kurz.len() == lang.len());
    kurz.get(ab..).unwrap_or(&[]) == lang.get(vorn + 1..).unwrap_or(&[])
}

pub(super) fn aehnlich(a: &str, b: &str) -> bool {
    a == b || (a.chars().count() >= 5 && b.chars().count() >= 5 && fast_gleich(a, b))
}

/// Vornamen, die trotz anderer Schreibung derselbe sind.
fn vorname_angleichen(name: &str) -> String {
    let n = name.trim_end_matches('.').to_lowercase();
    match n.as_str() {
        "jörg" | "jorg" | "görg" => "georg",
        "hans" | "johannes" => "johann",
        "niclaus" | "nicolaus" | "niklaus" => "nikolaus",
        "michel" => "michael",
        "philip" => "philipp",
        "jacob" => "jakob",
        "josef" => "joseph",
        "catharina" => "katharina",
        "caspar" => "kaspar",
        "margarethe" => "margaretha",
        n => return vereinfachen(n),
    }
    .into()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Namensvergleich {
    /// Dieselbe Schreibung oder nur eine andere Rechtschreibung.
    Gleich,
    /// Ein Zeichen anders, die weibliche Form oder ein Vorname mehr.
    Aehnlich,
    Anders,
}

/// Ein Name (Vorname, Familienname), zum Vergleichen vorbereitet.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct Namensform {
    pub vor: Vec<String>,
    pub nach: String,
}

impl Namensform {
    /// Ohne Vornamen oder Familiennamen lässt sich nichts vergleichen.
    pub fn neu(vorname: &str, name: &str) -> Option<Namensform> {
        let vor: Vec<String> = vorname
            .split_whitespace()
            .map(|w| vereinfachen(&vorname_angleichen(w)))
            .filter(|w| !w.is_empty())
            .collect();
        let nach = vereinfachen(name);
        (!vor.is_empty() && !nach.is_empty()).then_some(Namensform { vor, nach })
    }

    pub fn vergleichen(&self, b: &Namensform) -> Namensvergleich {
        use Namensvergleich::{Aehnlich, Anders, Gleich};
        let vor = if self.vor == b.vor {
            Gleich
        } else if self.vor.starts_with(&b.vor)
            || b.vor.starts_with(&self.vor)
            || matches!((self.vor.as_slice(), b.vor.as_slice()), ([x], [y]) if aehnlich(x, y))
        {
            Aehnlich
        } else {
            return Anders;
        };
        let weiblich = |a: &str, b: &str| a.strip_suffix("in") == Some(b);
        let (x, y) = (self.nach.as_str(), b.nach.as_str());
        match vor {
            _ if x == y => vor,
            Gleich if aehnlich(x, y) || weiblich(x, y) || weiblich(y, x) => Aehnlich,
            _ => Anders,
        }
    }
}

/// Könnten zwei Namen (Vorname, Familienname) dieselbe Person meinen? Höchstens einer der beiden
/// Teile darf abweichen; ohne Vornamen oder Familiennamen nie.
pub fn personen_vergleichen(a: (&str, &str), b: (&str, &str)) -> Namensvergleich {
    Namensform::neu(a.0, a.1)
        .zip(Namensform::neu(b.0, b.1))
        .map_or(Namensvergleich::Anders, |(a, b)| a.vergleichen(&b))
}

/// Schreibweisen, die derselbe Name sein könnten.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Namensgruppe {
    /// Mit Anzahl; die vorgeschlagene zuerst, sonst nach Häufigkeit.
    pub schreibweisen: Vec<(String, usize)>,
    pub vorschlag: String,
}

/// Die Schreibweise, unter der ein Name mit ähnlich geschriebenen verglichen wird.
pub(super) fn gleicher_name<'a>(name: &'a str, gruppen: &'a [Namensgruppe]) -> &'a str {
    gruppen
        .iter()
        .find(|g| g.schreibweisen.iter().any(|(s, _)| s == name))
        .map_or(name, |g| g.vorschlag.as_str())
}

/// Familiennamen, über die noch zu entscheiden ist. Unsicher Gelesenes zählt nicht mit. Verglichen
/// wird immer mit der häufigsten Schreibweise der Gruppe, damit keine Ketten entstehen.
pub fn familiennamen(eintraege: &[GeschriebenerEintrag], regeln: &Regelwerk) -> Vec<Namensgruppe> {
    struct Name {
        text: String,
        einfach: String,
        anzahl: usize,
        zuerst: usize,
    }
    let mut zahl: HashMap<&str, (usize, usize)> = HashMap::new();
    let namen = eintraege
        .iter()
        .flat_map(|e| &e.personen)
        .map(|p| &p.name)
        .filter(|n| {
            !n.text.is_empty()
                && !n.unsicher
                && !n.namenshilfe
                && matches!(
                    n.herkunft,
                    Herkunft::Geschrieben | Herkunft::AusZeileDarueber
                )
        });
    for (i, n) in namen.enumerate() {
        let gemeint = regeln.familiennamen.get(&n.text).unwrap_or(&n.text);
        zahl.entry(gemeint).or_insert((0, i)).0 += 1;
    }
    let mut namen: Vec<Name> = zahl
        .into_iter()
        .map(|(t, (anzahl, zuerst))| Name {
            text: t.to_owned(),
            einfach: vereinfachen(t),
            anzahl,
            zuerst,
        })
        .collect();
    namen.sort_by_key(|n| (std::cmp::Reverse(n.anzahl), n.zuerst));

    // Weibliche Formen kommen zu ihrem Stamm, auch wenn sie häufiger sind.
    let staemme: HashMap<String, usize> = namen
        .iter()
        .enumerate()
        .rev()
        .map(|(i, n)| (n.einfach.clone(), i))
        .collect();
    let stamm = |n: &Name| {
        n.einfach
            .strip_suffix("in")
            .filter(|s| s.chars().count() >= 3)
            .and_then(|s| staemme.get(s).copied())
    };
    let entschieden = |n: &Name| regeln.familiennamen.get(&n.text) == Some(&n.text);
    let mut gruppen: Vec<Vec<usize>> = Vec::new();
    let (weiblich, andere): (Vec<usize>, Vec<usize>) =
        (0..namen.len()).partition(|&i| stamm(&namen[i]).is_some() && !entschieden(&namen[i]));
    for i in andere {
        let passt = gruppen
            .iter_mut()
            .find(|g| aehnlich(&namen[g[0]].einfach, &namen[i].einfach));
        match passt {
            Some(g) if !entschieden(&namen[i]) => g.push(i),
            _ => gruppen.push(vec![i]),
        }
    }
    for i in weiblich {
        let s = stamm(&namen[i]);
        match gruppen
            .iter_mut()
            .find(|g| s.is_some_and(|s| g.contains(&s)))
        {
            Some(g) => g.push(i),
            None => gruppen.push(vec![i]),
        }
    }
    gruppen
        .into_iter()
        .filter(|g| g.len() > 1)
        .map(|g| Namensgruppe {
            vorschlag: namen[g[0]].text.clone(),
            schreibweisen: g
                .into_iter()
                .map(|i| (namen[i].text.clone(), namen[i].anzahl))
                .collect(),
        })
        .collect()
}

pub fn familienname(a: &Angabe, regeln: &Regelwerk, gruppen: &[Namensgruppe]) -> Gemeint {
    let g = wie_geschrieben(a);
    if g.sicherheit == Sicherheit::Fragen || a.text.is_empty() {
        return g;
    }
    if let Some(n) = regeln.familiennamen.get(&a.text) {
        return Gemeint {
            wert: Some(n.clone()),
            grund: Grund::Nutzer,
            ..g
        };
    }
    let Some(gruppe) = gruppen
        .iter()
        .find(|n| n.vorschlag != a.text && n.schreibweisen.iter().any(|(s, _)| *s == a.text))
    else {
        return g;
    };
    let einfach = vereinfachen(&a.text);
    let weiblich = einfach
        .strip_suffix("in")
        .is_some_and(|s| aehnlich(s, &vereinfachen(&gruppe.vorschlag)));
    Gemeint {
        wert: Some(gruppe.vorschlag.clone()),
        grund: if weiblich {
            Grund::WeiblicheForm
        } else {
            Grund::Haeufiger {
                schreibweise: gruppe.vorschlag.clone(),
                anzahl: gruppe.schreibweisen[0].1,
            }
        },
        sicherheit: Sicherheit::Fragen,
        ..g
    }
}
