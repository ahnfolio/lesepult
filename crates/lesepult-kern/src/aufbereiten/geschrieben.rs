//! Was in den Einträgen geschrieben steht: unsicher, ungelesene Kurzschrift oder aus der Zeile
//! darüber eingesetzt. Gedeutet wird hier nichts.

use super::{EintragOrt, PersonOrt};
use crate::auszeichnung::{Format, Teil, ohne_auszeichnung, zerlegen};
use crate::kurzschrift::{klammern, kurz_eintraege, kurz_stellen, text_verdeckt};
use crate::nachschlagen::{aufgeloest_von_pruefer, menschliche_lesung};
use crate::seite::{EintragAnsicht, Seite};
use regex::Regex;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashSet};
use std::sync::LazyLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Herkunft {
    #[default]
    Geschrieben,
    /// In der Zeile steht ein Wiederholungszeichen, der Wert ist der vom Eintrag darüber.
    AusZeileDarueber,
    /// In der Zeile steht ein Wiederholungszeichen, darüber aber etwas anderes oder nichts.
    Abweichend,
    /// Kurzschrift, die noch kein Mensch gelesen hat; der Text ist leer.
    Ungelesen,
}

/// Ein Feldwert ohne Klammern. Unlesbares (`[?]`) ist leer und unsicher.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Angabe {
    pub text: String,
    pub unsicher: bool,
    pub herkunft: Herkunft,
    /// Mit Hilfe der Hausgeschichte gelesen (Vermerk an der aufgelösten Stelle).
    pub namenshilfe: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeschriebenePerson {
    pub ort: PersonOrt,
    pub bezeichnung: Angabe,
    pub vorname: Angabe,
    pub name: Angabe,
    pub beruf: Angabe,
    pub stand: Angabe,
    pub herkunft: Angabe,
}

/// Womit die Hausnummer geschrieben ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NummerArt {
    Tinte,
    Bleistift,
    Eingekreist,
    /// Die Nummer steht nicht (so) in der Zeile.
    Unbekannt,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeschriebenerEintrag {
    /// Ohne `id` (oder mit einer schon vergebenen) steht dort vorläufig `#<Stelle ab 1>`.
    pub ort: EintragOrt,
    pub art: String,
    pub zeilen: Vec<i64>,
    pub datum: Option<String>,
    pub hausnummer: Angabe,
    pub nummer_art: NummerArt,
    pub personen: Vec<GeschriebenePerson>,
}

const ARTEN: [&str; 5] = ["Taufe", "Tod", "Trauung", "Konfirmation", "Jahrtag"];

static WIEDERHOLUNG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)〃|\b(?:dto|ditto|dito|detto|ders)\b").unwrap());

fn ist_wiederholung(wert: &str) -> bool {
    WIEDERHOLUNG
        .find(wert)
        .is_some_and(|m| m.start() == 0 && matches!(&wert[m.end()..], "" | "."))
}

/// Steht `wort` für sich in `text` (nicht als Teil eines längeren Worts)?
fn steht_in(text: &str, wort: &str) -> bool {
    !wort.is_empty()
        && text.match_indices(wort).any(|(i, _)| {
            let vor = text[..i].chars().next_back();
            let nach = text[i + wort.len()..].chars().next();
            !vor.is_some_and(char::is_alphanumeric) && !nach.is_some_and(char::is_alphanumeric)
        })
}

/// Ist `wert` in einem Eintrag zu den Zeilen `nummern` eine Lesung von Kurzschrift, für die kein
/// Mensch steht? Nennt der Eintrag keine Zeilen, zählen alle der Seite.
pub fn ist_kurzschrift(s: &Seite, nummern: &[i64], wert: &str) -> bool {
    let mut zeilen = Zeilen::neu(s, nummern);
    if nummern.is_empty() {
        for z in (0..s.zeilen_anzahl()).filter_map(|i| s.zeile(i)) {
            zeilen.dazu(z);
        }
    }
    zeilen.angabe(Some(wert), None).herkunft == Herkunft::Ungelesen
}

/// Was die Zeilen eines Eintrags über seine Felder sagen. Vergleiche ohne Groß und Klein.
#[derive(Default)]
struct Zeilen {
    /// Text ohne Auszeichnung und ohne jede Kurzschrift.
    lang: String,
    /// Lesungen von Kurzschrift, für die kein Mensch steht. Verlässt dieses Modul nie.
    maschine: Vec<String>,
    unsicher: Vec<String>,
    /// Namen, bei denen die Hausgeschichte geholfen hat.
    hilfe: Vec<String>,
    wiederholung: bool,
    teile: Vec<Teil>,
}

impl Zeilen {
    fn neu(s: &Seite, nummern: &[i64]) -> Zeilen {
        let mut aus = Zeilen::default();
        for z in nummern.iter().filter_map(|n| s.zeile(s.index_von_n(*n)?)) {
            aus.dazu(z);
        }
        aus
    }

    fn dazu(&mut self, z: &Map<String, Value>) {
        let klein = |t: &str| ohne_auszeichnung(t).to_lowercase();
        let kl = klammern(z);
        let stellen = kurz_stellen(z);
        for st in &stellen {
            let innen = st.stelle.trim_matches(['⟨', '⟩']).trim();
            let mensch = st.k.is_none()
                && (menschliche_lesung(z, &stellen, st).is_some()
                    || (!innen.contains("[?") && aufgeloest_von_pruefer(z, innen)));
            if mensch {
                self.lang.push_str(&klein(innen));
                self.lang.push(' ');
            } else {
                self.maschine.push(klein(&st.stelle));
            }
        }
        for (u, _) in z
            .get("unsicher")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .zip(kurz_eintraege(z))
            .filter(|(_, kurz)| *kurz)
        {
            let lesarten = u.get("lesarten").and_then(Value::as_array);
            self.maschine.extend(
                lesarten
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .map(klein),
            );
        }
        self.hilfe.extend(
            z.get("aufgeloest")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter(|b| b.get("namenshilfe") == Some(&Value::Bool(true)))
                .filter_map(|b| b.get("lesung")?.as_str())
                .map(klein)
                .filter(|l| !l.is_empty()),
        );
        self.maschine.retain(|m| !m.is_empty() && m != "?");
        self.unsicher
            .extend(kl.iter().filter(|k| !k.kurz).map(|k| klein(&k.stelle)));
        static KURZ: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"⟨[^⟩]*⟩").unwrap());
        let ohne = KURZ.replace_all(&text_verdeckt(z), " ").into_owned();
        self.wiederholung |= WIEDERHOLUNG.is_match(&ohne);
        self.lang.push_str(&klein(&ohne));
        self.lang.push(' ');
        self.teile.extend(zerlegen(&ohne));
    }

    /// Der Feldwert `roh`; `darueber` ist dasselbe Feld im Eintrag davor.
    fn angabe(&self, roh: Option<&str>, darueber: Option<&Angabe>) -> Angabe {
        let roh = roh.unwrap_or("").trim();
        if roh.is_empty() {
            return Angabe::default();
        }
        let text = if roh == "[?]" {
            String::new()
        } else {
            ohne_auszeichnung(roh)
        };
        let klein = text.to_lowercase();
        // Im Zweifel ungelesen: Was auch lang in der Zeile steht, hat jemand lesen können.
        let kurz = self
            .maschine
            .iter()
            .any(|m| steht_in(&klein, m) && !steht_in(&self.lang, m));
        if kurz || (roh.contains('⟨') && !steht_in(&self.lang, &klein)) {
            return Angabe {
                herkunft: Herkunft::Ungelesen,
                ..Angabe::default()
            };
        }
        let unsicher = roh.contains("[?") || self.unsicher.contains(&klein);
        let namenshilfe = self.hilfe.iter().any(|h| steht_in(&klein, h));
        let darueber = darueber.filter(|d| !d.text.is_empty());
        if ist_wiederholung(&text) {
            return match darueber {
                Some(d) => Angabe {
                    text: d.text.clone(),
                    unsicher: unsicher || d.unsicher,
                    namenshilfe: namenshilfe || d.namenshilfe,
                    herkunft: Herkunft::AusZeileDarueber,
                },
                None => Angabe {
                    unsicher,
                    herkunft: Herkunft::Abweichend,
                    ..Angabe::default()
                },
            };
        }
        if !self.wiederholung || klein.is_empty() || steht_in(&self.lang, &klein) {
            return Angabe {
                text,
                unsicher,
                namenshilfe,
                herkunft: Herkunft::Geschrieben,
            };
        }
        match darueber.filter(|d| d.text == text) {
            Some(d) => Angabe {
                text,
                unsicher: unsicher || d.unsicher,
                namenshilfe: namenshilfe || d.namenshilfe,
                herkunft: Herkunft::AusZeileDarueber,
            },
            None => Angabe {
                text,
                unsicher,
                namenshilfe,
                herkunft: Herkunft::Abweichend,
            },
        }
    }

    fn nummer_art(&self, nummer: &str) -> NummerArt {
        let mut art = NummerArt::Unbekannt;
        for t in &self.teile {
            let Teil::Text { text, formate } = t else {
                continue;
            };
            if !steht_in(text, nummer) {
                continue;
            }
            if formate.contains(&Format::Blei) {
                return NummerArt::Bleistift;
            }
            if formate.contains(&Format::Kreis) {
                return NummerArt::Eingekreist;
            }
            art = NummerArt::Tinte;
        }
        art
    }
}

fn eintrag_lesen(
    s: &Seite,
    e: &EintragAnsicht,
    ort: EintragOrt,
    davor: Option<&GeschriebenerEintrag>,
) -> GeschriebenerEintrag {
    let z = Zeilen::neu(s, &e.zeilen);
    let hausnummer = z.angabe(e.hausnummer.as_deref(), davor.map(|d| &d.hausnummer));
    let personen = e
        .personen
        .iter()
        .enumerate()
        .map(|(platz, p)| {
            let wert = |k: &str| p.get(k).and_then(Value::as_str);
            let rolle = wert("rolle").unwrap_or("");
            let oben = davor.and_then(|d| d.personen.iter().find(|o| o.ort.rolle == rolle));
            GeschriebenePerson {
                ort: PersonOrt {
                    eintrag: ort.clone(),
                    platz,
                    rolle: rolle.into(),
                },
                bezeichnung: z.angabe(wert("bezeichnung"), oben.map(|o| &o.bezeichnung)),
                vorname: z.angabe(wert("vorname"), oben.map(|o| &o.vorname)),
                name: z.angabe(wert("name"), oben.map(|o| &o.name)),
                beruf: z.angabe(wert("beruf"), oben.map(|o| &o.beruf)),
                stand: z.angabe(wert("stand"), oben.map(|o| &o.stand)),
                herkunft: z.angabe(wert("herkunft"), oben.map(|o| &o.herkunft)),
            }
        })
        .collect();
    GeschriebenerEintrag {
        nummer_art: z.nummer_art(&hausnummer.text),
        ort,
        art: e.art.clone(),
        zeilen: e.zeilen.clone(),
        datum: e.datum.clone(),
        hausnummer,
        personen,
    }
}

/// Aufbereitet werden Taufe, Tod, Trauung, Konfirmation, Jahrtag und Notizen, die eine Person
/// mit Hausnummer nennen (die Berufslisten).
fn von_selbst_dabei(e: &GeschriebenerEintrag) -> bool {
    ARTEN.contains(&e.art.as_str())
        || (e.art == "Notiz" && !e.personen.is_empty() && e.hausnummer != Angabe::default())
}

/// Liest die aufzubereitenden Einträge aller Seiten, in ihrer Reihenfolge. `aufnahme` sagt, ob
/// jemand einen Eintrag von Hand auf- oder ausgenommen hat.
pub fn eintraege_lesen(
    bestand: &BTreeMap<String, Seite>,
    aufnahme: &dyn Fn(&EintragOrt) -> Option<bool>,
) -> Vec<GeschriebenerEintrag> {
    let mut aus = Vec::new();
    for (rel, s) in bestand {
        let mut ids = HashSet::new();
        let mut seite: Vec<GeschriebenerEintrag> = Vec::new();
        for e in s.eintraege() {
            let id =
                e.id.clone()
                    .filter(|i| !i.is_empty() && ids.insert(i.clone()))
                    .unwrap_or_else(|| format!("#{}", e.index + 1));
            let ort = EintragOrt {
                rel: rel.clone(),
                id,
            };
            // Wiederholt werden kann auch, was in einem nicht aufbereiteten Eintrag steht.
            seite.push(eintrag_lesen(s, &e, ort, seite.last()));
        }
        seite.retain(|e| aufnahme(&e.ort).unwrap_or_else(|| von_selbst_dabei(e)));
        aus.append(&mut seite);
    }
    aus
}
