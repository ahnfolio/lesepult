//! Aus der errechneten Fassung die Fragen, die noch jemand beantworten muss: für „Fehlende
//! Angaben“, die KI und die Übergabe. Nur Daten, keine Oberfläche; läuft im Hintergrund.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::LazyLock;

use lesepult_kern::aufbereiten::abkuerzungen::{ausgeschrieben, mehrdeutig};
use lesepult_kern::aufbereiten::antworten::{Ablage, GemeintFeld};
use lesepult_kern::aufbereiten::erschliessen::Hausfund;
use lesepult_kern::aufbereiten::fassung::{
    Aufbereitet, AufbereitetePerson, Fassung, Frage, OHNE_PLATZ,
};
use lesepult_kern::aufbereiten::gemeint::{Gemeint, Grund, Sicherheit};
use lesepult_kern::aufbereiten::geschrieben::{
    Angabe, GeschriebenerEintrag, Herkunft, mit_wiederholung,
};
use lesepult_kern::aufbereiten::kennungen::Ungeklaert;
use lesepult_kern::aufbereiten::regelwerk::{KurzArt, Regelwerk};
use lesepult_kern::aufbereiten::vorschlaege::Abgelehnt;
use lesepult_kern::aufbereiten::zaehlung::gruppe;
use lesepult_kern::aufbereiten::{EintragOrt, KEINE_PERSON, PersonOrt};
use regex::Regex;
use sprache::Wort;

use super::anzeige;

/// So erscheint Kurzschrift, die noch kein Mensch gelesen hat.
const KURZSCHRIFT: &str = "⟨?⟩";

/// Womit jemand eine Frage beantwortet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wahl {
    Ja,
    Nein,
    Wert(String),
    /// Ein Haus, das es in mehreren Zählungen gibt.
    Haus {
        haus: String,
        zaehlung: String,
    },
    /// Kennung der heutigen Nennung; `None`: Sie steht nicht mehr im Eintrag.
    Nennung(Option<String>),
    /// Etwas Eigenes: rechts eintippen.
    Eigenes,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Knopf {
    pub text: String,
    pub wahl: Wahl,
}

/// Was gefragt ist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PunktArt {
    /// Beantwortet wird sie in „Abkürzungen“, für alle Stellen.
    Abkuerzung {
        art: KurzArt,
        kurz: String,
    },
    Angabe(PersonOrt, GemeintFeld),
    Haus {
        moeglich: Vec<String>,
    },
    Zaehlung {
        gruppe: String,
        vorschlag: Option<String>,
    },
    Datum,
    Rolle(PersonOrt),
    /// Eine übergebene Nennung (Kennung `alt`) ist nicht sicher wiederzufinden.
    Nennung {
        alt: String,
    },
    /// Ungelesene Kurzschrift oder ein unsicher gelesener Name: das klärt „Prüfen“.
    Lesung,
    /// Nicht lesbar: auch das klärt „Prüfen“.
    Unlesbar,
}

/// Eine Frage an einem Eintrag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Punkt {
    pub schluessel: String,
    pub art: PunktArt,
    pub text: String,
    pub knoepfe: Vec<Knopf>,
    /// Zählt als offen; sonst nur ein Hinweis.
    pub offen: bool,
    pub ki: Option<Ki>,
    /// Andere Einträge, auf die sich die Frage stützt, je mit dem Haus, das sie nennen.
    pub belege: Vec<(String, Stelle)>,
}

impl Punkt {
    /// Gehört die Frage zu „Fehlende Angaben“?
    pub fn fehlt(&self) -> bool {
        self.offen
            && !matches!(
                self.art,
                PunktArt::Abkuerzung { .. } | PunktArt::Lesung | PunktArt::Unlesbar
            )
    }

    /// Was fehlt, ganz kurz: „Haus 114?“
    pub fn marke(&self) -> String {
        if self.ki.is_some() {
            return self.text.clone();
        }
        match &self.art {
            PunktArt::Haus { moeglich } if moeglich.is_empty() => {
                tr!("Hausnummer?", "House number?").into()
            }
            PunktArt::Haus { moeglich } => {
                let mut m = moeglich.clone();
                m.dedup();
                trf!("Haus {}?", "House {}?", oder(&m))
            }
            PunktArt::Zaehlung { vorschlag, .. } => {
                format!(
                    "{}?",
                    vorschlag.as_deref().unwrap_or(tr!("Zählung", "Numbering"))
                )
            }
            PunktArt::Datum => tr!("Datum?", "Date?").into(),
            PunktArt::Rolle(_) => tr!("Wohnt hier?", "Lives here?").into(),
            PunktArt::Nennung { .. } => tr!("Wer ist das?", "Who is this?").into(),
            PunktArt::Angabe(_, GemeintFeld::Vorname) => tr!("Vorname?", "First name?").into(),
            PunktArt::Angabe(_, GemeintFeld::Name) => tr!("Name?", "Name?").into(),
            PunktArt::Angabe(..) => tr!("Beruf?", "Occupation?").into(),
            PunktArt::Abkuerzung { .. } | PunktArt::Lesung | PunktArt::Unlesbar => {
                self.text.clone()
            }
        }
    }
}

/// Was die KI zu einer Frage vorschlägt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ki {
    /// Die KI war sicher: Es gilt schon und ist nur noch zu prüfen.
    pub gilt: bool,
    pub vorschlag: Abgelehnt,
    pub grund: String,
    /// Die Frage der Regeln; sie gilt, wenn jemand nein sagt.
    pub sonst: Box<Punkt>,
}

/// Ein Eintrag der Tabelle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zeile {
    pub ort: EintragOrt,
    /// Nummern der Zeilen des Eintrags.
    pub zeilen: Vec<i64>,
    /// „30. Mai 1809“
    pub titel: String,
    /// „Taufe · 9002“
    pub unter: String,
    /// Eine Zeile je Person.
    pub geschrieben: Vec<String>,
    pub punkte: Vec<Punkt>,
}

impl Zeile {
    /// Fehlt hier eine Angabe?
    pub fn offen(&self) -> bool {
        self.punkte.iter().any(Punkt::fehlt)
    }
}

/// Eine Stelle, für die dieselbe Frage gilt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stelle {
    pub eintrag: EintragOrt,
    pub person: Option<PersonOrt>,
    /// Was dort steht (wird mit der Antwort gemerkt).
    pub geschrieben: String,
    /// Nummern der Zeilen des Eintrags.
    pub zeilen: Vec<i64>,
    /// „Taufe 1809“
    pub titel: String,
}

/// Was die Berechnung im Hintergrund liefert.
#[derive(Debug, Clone, Default)]
pub struct Tabelle {
    pub fassung: Fassung,
    pub zeilen: Vec<Zeile>,
    pub abkuerzungen: Vec<super::abkuerzungen::KurzZeile>,
    /// Frage → alle Stellen im Projekt.
    pub stellen: BTreeMap<String, Vec<Stelle>>,
}

const MONATE: [Wort; 12] = [
    Wort::neu("Januar", "January"),
    Wort::neu("Februar", "February"),
    Wort::neu("März", "March"),
    Wort::neu("April", "April"),
    Wort::neu("Mai", "May"),
    Wort::neu("Juni", "June"),
    Wort::neu("Juli", "July"),
    Wort::neu("August", "August"),
    Wort::neu("September", "September"),
    Wort::neu("Oktober", "October"),
    Wort::neu("November", "November"),
    Wort::neu("Dezember", "December"),
];

/// „1809-05-30“ → „30. Mai 1809“, „1809-05“ → „Mai 1809“; anderes bleibt.
pub fn datum_lang(iso: &str) -> String {
    let mut t = iso.split('-');
    let jahr = t.next().unwrap_or_default();
    let monat = t
        .next()
        .and_then(|m| MONATE.get(m.parse::<usize>().ok()?.checked_sub(1)?));
    let tag = t.next().and_then(|d| d.parse::<u32>().ok());
    match (monat, tag) {
        (Some(m), Some(d)) => trf!("{d}. {} {jahr}", "{d} {} {jahr}", m.t()),
        (Some(m), None) => format!("{} {jahr}", m.t()),
        _ => iso.to_owned(),
    }
}

/// Der Monat aus seinem Namen, abgekürzt ab drei Buchstaben, auch in alten Schreibweisen
/// („Jänner“, „Juny“, „9ber“).
fn monat_lesen(name: &str) -> Option<usize> {
    let n = name.to_lowercase();
    if n.chars().count() < 3 {
        return None;
    }
    let alt = match n.as_str() {
        "jänner" | "jenner" | "jän" => 1,
        "feber" | "hornung" => 2,
        "merz" | "maerz" => 3,
        "may" => 5,
        "juny" | "junius" => 6,
        "july" | "julius" => 7,
        "7ber" => 9,
        "8ber" | "october" | "oct" => 10,
        "9ber" => 11,
        "10ber" | "xber" | "december" | "dec" => 12,
        _ => 0,
    };
    if alt > 0 {
        return Some(alt);
    }
    let i = MONATE.iter().position(|m| {
        [m.de, m.en]
            .iter()
            .any(|m| m.to_lowercase().starts_with(&n))
    });
    Some(i? + 1)
}

/// Liest „1809“, „1809-05-30“, „30.5.1809“, „30. Mai 1809“, „30 May 1809“ und „den 4ten Jänner
/// 1809“ als ISO-Datum, gleich in welcher Sprache die Oberfläche ist.
pub fn datum_lesen(text: &str) -> Option<String> {
    static ISO: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(\d{4})(?:-(\d{1,2})(?:-(\d{1,2}))?)?$").unwrap());
    static AUSGESCHRIEBEN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"(?i)^(?:(?:am|den|d\.)\s+)?(?:(\d{1,2})(?:\.\s*|\s*(?:ten|te|t)\b\.?\s*|\s+))?",
            r"(?:(\d{1,2})\.|((?:[789]|10)ber|\p{L}+)\.?)\s*(\d{4})$"
        ))
        .unwrap()
    });
    let text = text.trim();
    let zahl = |m: Option<regex::Match<'_>>| m.and_then(|m| m.as_str().parse::<usize>().ok());
    let (jahr, monat, tag) = if let Some(c) = ISO.captures(text) {
        (c[1].to_owned(), zahl(c.get(2)), zahl(c.get(3)))
    } else {
        let c = AUSGESCHRIEBEN.captures(text)?;
        let monat = match c.get(3) {
            Some(name) => Some(monat_lesen(name.as_str())?),
            None => zahl(c.get(2)),
        };
        (c[4].to_owned(), monat, zahl(c.get(1)))
    };
    let schalt = jahr
        .parse::<u32>()
        .is_ok_and(|j| j % 4 == 0 && (j % 100 != 0 || j % 400 == 0));
    let laenge = |m| match m {
        2 => 28 + usize::from(schalt),
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    match (monat, tag) {
        (None, None) => Some(jahr),
        (Some(m @ 1..=12), None) => Some(format!("{jahr}-{m:02}")),
        (Some(m @ 1..=12), Some(d)) if d >= 1 && d <= laenge(m) => {
            Some(format!("{jahr}-{m:02}-{d:02}"))
        }
        _ => None,
    }
}

/// Kurzer Name der Seite: „9002“ aus „V/SAM_9002.json“.
fn seitenname(rel: &str) -> &str {
    let n = rel.rsplit('/').next().unwrap_or(rel);
    let n = n.strip_suffix(".json").unwrap_or(n);
    n.strip_prefix("SAM_").unwrap_or(n)
}

fn roh(a: &Angabe) -> String {
    match a.herkunft {
        Herkunft::Ungelesen => KURZSCHRIFT.into(),
        Herkunft::AusZeileDarueber => a.zeichen.clone().unwrap_or_else(|| "〃".into()),
        Herkunft::Abweichend if a.text.is_empty() => "〃".into(),
        _ if a.unsicher && a.text.is_empty() => "[?]".into(),
        _ if a.unsicher => format!("[?{}]", a.text),
        _ => a.text.clone(),
    }
}

fn personen(e: &Aufbereitet) -> impl Iterator<Item = &AufbereitetePerson> {
    e.personen.iter().filter(|p| p.ort.platz != OHNE_PLATZ)
}

fn geschrieben(e: &Aufbereitet) -> Vec<String> {
    let mut haus = roh(&e.geschrieben.hausnummer);
    let mut aus = Vec::new();
    for p in personen(e) {
        let g = &p.geschrieben;
        let (vor, nach) = (roh(&g.vorname), roh(&g.name));
        let mut name = match (vor.as_str(), nach.as_str()) {
            ("〃", "〃") => vor,
            _ => [vor, nach]
                .into_iter()
                .filter(|t| !t.is_empty())
                .collect::<Vec<_>>()
                .join(" "),
        };
        if name.is_empty() {
            name = roh(&g.bezeichnung);
        }
        let teile: Vec<String> = [name, roh(&g.beruf), std::mem::take(&mut haus)]
            .into_iter()
            .filter(|t| !t.is_empty())
            .collect();
        if !teile.is_empty() {
            aus.push(teile.join(", "));
        }
    }
    if !haus.is_empty() {
        aus.push(haus);
    }
    aus
}

fn fragt(g: &Gemeint) -> bool {
    g.sicherheit == Sicherheit::Fragen
}

/// Der Familienname ist unsicher gelesen, und niemand hat gesagt, wie er heißt.
fn name_unsicher(p: &AufbereitetePerson) -> bool {
    p.geschrieben.name.unsicher
        && p.name.grund != Grund::Nutzer
        && p.name.alte_antwort.is_none()
        && p.geschrieben.name.herkunft != Herkunft::Ungelesen
}

fn oder(teile: &[String]) -> String {
    match teile {
        [] => String::new(),
        [eins] => eins.clone(),
        [vorn @ .., letzt] => trf!("{} oder {letzt}", "{} or {letzt}", vorn.join(", ")),
    }
}

fn haus_offen(e: &Aufbereitet) -> bool {
    let entschieden = e.hausnummer.grund == Grund::Nutzer || e.hausnummer.grund.von_ki();
    !e.hausfunde.is_empty() && !entschieden
}

pub(super) fn zahlwort(n: usize) -> String {
    const WORTE: [Wort; 11] = [
        Wort::neu("Zwei", "Two"),
        Wort::neu("Drei", "Three"),
        Wort::neu("Vier", "Four"),
        Wort::neu("Fünf", "Five"),
        Wort::neu("Sechs", "Six"),
        Wort::neu("Sieben", "Seven"),
        Wort::neu("Acht", "Eight"),
        Wort::neu("Neun", "Nine"),
        Wort::neu("Zehn", "Ten"),
        Wort::neu("Elf", "Eleven"),
        Wort::neu("Zwölf", "Twelve"),
    ];
    n.checked_sub(2)
        .and_then(|i| WORTE.get(i))
        .map_or_else(|| n.to_string(), |w| w.t().into())
}

/// „Zwei Taufen der Familie nennen 114“
fn fund_text(f: &Hausfund, arten: &HashMap<&EintragOrt, &str>) -> String {
    let mut a: Vec<&str> = f
        .orte
        .iter()
        .filter_map(|o| arten.get(o).copied())
        .collect();
    a.dedup();
    let (eine, viele) = match a.as_slice() {
        ["Taufe"] => (tr!("Eine Taufe", "A baptism"), tr!("Taufen", "baptisms")),
        ["Trauung"] => (
            tr!("Eine Trauung", "A marriage"),
            tr!("Trauungen", "marriages"),
        ),
        ["Tod"] => (
            tr!("Ein Sterbeeintrag", "A death entry"),
            tr!("Sterbeeinträge", "death entries"),
        ),
        _ => (tr!("Ein Eintrag", "An entry"), tr!("Einträge", "entries")),
    };
    let wer = if f.schwach {
        tr!("mit gleichem Namen", "with the same name")
    } else {
        tr!("der Familie", "of the family")
    };
    match f.orte.len() {
        0 | 1 => trf!("{eine} {wer} nennt {}", "{eine} {wer} gives {}", f.haus),
        n => trf!(
            "{} {viele} {wer} nennen {}",
            "{} {viele} {wer} give {}",
            zahlwort(n),
            f.haus
        ),
    }
}

fn knopf(text: impl Into<String>, wahl: Wahl) -> Knopf {
    Knopf {
        text: text.into(),
        wahl,
    }
}

fn wert_knopf(text: &str) -> Knopf {
    knopf(text, Wahl::Wert(text.to_owned()))
}

/// Lehnt ab, etwas zu deuten: Es bleibt, was dasteht.
fn lassen(geschrieben: &str) -> Knopf {
    let text = if geschrieben.is_empty() {
        tr!("offen lassen", "leave open")
    } else {
        tr!("so lassen", "leave as is")
    };
    knopf(text, Wahl::Nein)
}

pub(super) fn titel(e: &GeschriebenerEintrag) -> String {
    let jahr = e.datum.text.get(..4).unwrap_or("");
    format!("{} {jahr}", art(e)).trim_end().to_owned()
}

fn art(e: &GeschriebenerEintrag) -> &str {
    if e.art.is_empty() {
        tr!("Eintrag", "Entry")
    } else {
        anzeige::art(&e.art_name)
    }
}

/// Das Feld, zu dem die KI etwas vorschlagen darf. Kurzschrift liest nur ein Mensch, und die
/// Zählung ergibt sich aus dem Vergleich der Häuser.
pub fn ki_feld(art: &PunktArt) -> Option<GemeintFeld> {
    match art {
        PunktArt::Abkuerzung { art, .. } => Some(art.feld()),
        PunktArt::Angabe(_, f) => Some(*f),
        PunktArt::Haus { .. } => Some(GemeintFeld::Hausnummer),
        PunktArt::Datum => Some(GemeintFeld::Datum),
        PunktArt::Rolle(_) => Some(GemeintFeld::Wohnt),
        PunktArt::Zaehlung { .. }
        | PunktArt::Nennung { .. }
        | PunktArt::Lesung
        | PunktArt::Unlesbar => None,
    }
}

/// Gilt an der Stelle, was die KI eingetragen hat?
fn ki_gilt(e: &Aufbereitet, person: Option<&PersonOrt>, feld: GemeintFeld) -> bool {
    let p = || e.personen.iter().find(|p| Some(&p.ort) == person);
    match feld {
        GemeintFeld::Hausnummer => e.hausnummer.grund.von_ki(),
        GemeintFeld::Datum => e.datum.grund.von_ki(),
        GemeintFeld::Wohnt => p().is_some_and(|p| p.wohnt_ki),
        GemeintFeld::Gebaeude => (e.geschrieben.gebaeude.iter().zip(&e.gebaeude))
            .any(|((o, _), g)| Some(o) == person && g.grund.von_ki()),
        _ => p().is_some_and(|p| angabe(p, feld).0.grund.von_ki()),
    }
}

/// Die Frage `sonst` an der Stelle `s` als Vorschlag der KI, wenn es dort einen gibt.
fn ki_punkt(
    s: &Stelle,
    e: Option<&Aufbereitet>,
    feld: GemeintFeld,
    sonst: &Punkt,
    ablage: &Ablage,
) -> Option<Punkt> {
    let v = ablage.vorschlag(&s.eintrag, s.person.as_ref(), feld, &s.geschrieben)?;
    let art = match &sonst.art {
        PunktArt::Haus { .. } => PunktArt::Haus {
            moeglich: vec![v.wert.clone()],
        },
        art => art.clone(),
    };
    let text = match feld {
        GemeintFeld::Hausnummer => trf!("Haus {}?", "House {}?", v.wert),
        GemeintFeld::Datum => format!("{}?", datum_lang(&v.wert)),
        GemeintFeld::Wohnt if v.wert == "ja" => {
            tr!("Wohnt in diesem Haus?", "Lives in this house?").into()
        }
        GemeintFeld::Wohnt => {
            tr!("Wohnt nicht in diesem Haus?", "Doesn’t live in this house?").into()
        }
        _ => format!("{}?", v.wert),
    };
    let gilt = e.is_some_and(|e| ki_gilt(e, s.person.as_ref(), feld));
    let platz = s
        .person
        .as_ref()
        .map_or(String::new(), |p| format!("#{}", p.platz));
    Some(Punkt {
        schluessel: format!("ki:{}#{}{platz}:{feld:?}", s.eintrag.rel, s.eintrag.id),
        art,
        text,
        knoepfe: vec![
            knopf(tr!("ja", "yes"), Wahl::Ja),
            knopf(tr!("nein", "no"), Wahl::Nein),
        ],
        offen: !gilt,
        ki: Some(Ki {
            gilt,
            vorschlag: Abgelehnt::zu(v),
            grund: v.grund.clone(),
            sonst: Box::new(sonst.clone()),
        }),
        belege: Vec::new(),
    })
}

fn angabe(p: &AufbereitetePerson, feld: GemeintFeld) -> (&Gemeint, &Angabe) {
    match feld {
        GemeintFeld::Vorname => (&p.vorname, &p.geschrieben.vorname),
        GemeintFeld::Name => (&p.name, &p.geschrieben.name),
        _ => (&p.beruf, &p.geschrieben.beruf),
    }
}

/// Was `text` ausgeschrieben heißen kann.
fn bedeutungen(text: &str, feld: GemeintFeld, regeln: &Regelwerk) -> Vec<String> {
    let art = match feld {
        GemeintFeld::Vorname => KurzArt::Vorname,
        GemeintFeld::Beruf => KurzArt::Beruf,
        GemeintFeld::Gebaeude => KurzArt::Gebaeude,
        _ => return vec![text.to_owned()],
    };
    match mehrdeutig(text, art, regeln).into_iter().next() {
        Some((_, moeglich)) if moeglich.is_empty() => vec![text.to_owned()],
        Some((kurz, moeglich)) => (moeglich.iter())
            .map(|w| ausgeschrieben(text, art, &kurz, w, regeln))
            .collect(),
        None => vec![ausgeschrieben(text, art, "", "", regeln)],
    }
}

fn unlesbar(a: &Angabe) -> bool {
    a.unsicher && a.text.is_empty()
}

/// Merkt vor, dass an der Stelle etwas nicht zu lesen ist, je Eintrag einmal.
fn punkte_unlesbar(punkte: &mut HashMap<EintragOrt, Vec<Punkt>>, s: Option<Stelle>) {
    let Some(s) = s else { return };
    let schluessel = format!("unlesbar:{}#{}", s.eintrag.rel, s.eintrag.id);
    let p = punkte.entry(s.eintrag).or_default();
    if !p.iter().any(|x| x.schluessel == schluessel) {
        p.push(Punkt {
            schluessel,
            art: PunktArt::Unlesbar,
            text: tr!("Nicht lesbar", "Not legible").into(),
            knoepfe: Vec::new(),
            offen: true,
            ki: None,
            belege: Vec::new(),
        });
    }
}

/// Wer eine früher übergebene Nennung heute ist.
fn nennung_punkt(u: &Ungeklaert) -> Punkt {
    let wer = if u.geschrieben.is_empty() {
        trf!(
            "„{}“ ohne Namen",
            "“{}” without a name",
            anzeige::rolle(&u.rolle)
        )
    } else {
        trf!(
            "„{}“ ({})",
            "“{}” ({})",
            u.geschrieben,
            anzeige::rolle(&u.rolle)
        )
    };
    let namen: Vec<&str> = (u.moeglich.iter())
        .map(|m| m.geschrieben.as_str())
        .collect();
    let mut knoepfe: Vec<Knopf> = (u.moeglich.iter())
        .map(|m| {
            let eindeutig = namen.iter().filter(|n| **n == m.geschrieben).count() == 1;
            let text = match (m.geschrieben.as_str(), eindeutig) {
                ("", _) => trf!(
                    "{} ohne Namen",
                    "{} without a name",
                    anzeige::rolle(&m.rolle)
                ),
                (n, true) => n.to_owned(),
                (n, false) => format!("{n} ({})", anzeige::rolle(&m.rolle)),
            };
            knopf(text, Wahl::Nennung(Some(m.kennung.clone())))
        })
        .collect();
    knoepfe.push(knopf(
        tr!("steht nicht mehr da", "is no longer there"),
        Wahl::Nennung(None),
    ));
    Punkt {
        schluessel: format!("nennung:{}", u.kennung),
        art: PunktArt::Nennung {
            alt: u.kennung.clone(),
        },
        text: trf!(
            "Früher stand hier {wer}. Wer ist das jetzt?",
            "{wer} used to be here. Who is this now?"
        ),
        knoepfe,
        offen: true,
        ki: None,
        belege: Vec::new(),
    }
}

/// Baut die Tabelle für das ganze Projekt. `ungeklaert`: früher übergebene Nennungen, die nicht
/// sicher wiederzufinden sind.
pub fn tabelle(fassung: Fassung, ablage: &Ablage, ungeklaert: &[Ungeklaert]) -> Tabelle {
    let regeln = &ablage.regeln;
    let nach_ort: HashMap<&EintragOrt, &Aufbereitet> = fassung
        .eintraege
        .iter()
        .map(|e| (&e.geschrieben.ort, e))
        .collect();
    let arten: HashMap<&EintragOrt, &str> = fassung
        .eintraege
        .iter()
        .map(|e| (&e.geschrieben.ort, e.geschrieben.art.as_str()))
        .collect();
    let mut punkte: HashMap<EintragOrt, Vec<Punkt>> = HashMap::new();
    let mut stellen: BTreeMap<String, Vec<Stelle>> = BTreeMap::new();

    for f in &fassung.fragen {
        let stelle = |ort: &EintragOrt, person: Option<&PersonOrt>, geschrieben: String| {
            let e = &nach_ort.get(ort)?.geschrieben;
            Some(Stelle {
                eintrag: ort.clone(),
                person: person.cloned(),
                geschrieben,
                zeilen: e.zeilen.clone(),
                titel: titel(e),
            })
        };
        let person = |o: &PersonOrt| {
            nach_ort
                .get(&o.eintrag)?
                .personen
                .iter()
                .find(|p| p.ort == *o)
        };
        // Was dort geschrieben steht, wo eine Abkürzung vorkommt.
        let geschrieben_bei = |o: &PersonOrt, feld: GemeintFeld| {
            if o.platz < KEINE_PERSON {
                return Some(angabe(person(o)?, feld).1.text.clone());
            }
            let gebaeude = &nach_ort.get(&o.eintrag)?.geschrieben.gebaeude;
            let (_, a) = gebaeude.iter().find(|(x, _)| x == o)?;
            Some(a.text.clone())
        };
        let hausnummer = |o: &EintragOrt| {
            nach_ort
                .get(o)
                .map_or(String::new(), |e| e.geschrieben.hausnummer.text.clone())
        };
        let (art, text, knoepfe, orte): (PunktArt, String, Vec<Knopf>, Vec<Option<Stelle>>) =
            match f {
                Frage::Abkuerzung {
                    art,
                    kurz: k,
                    moeglich,
                    orte,
                } => {
                    let n = orte.len();
                    let text = match (n, moeglich.is_empty()) {
                        (1, false) => trf!("„{k}“ kann {} sein", "“{k}” can be {}", oder(moeglich)),
                        (1, true) => trf!(
                            "Abkürzung „{k}“ ist nicht bekannt",
                            "Abbreviation “{k}” is not known"
                        ),
                        (_, false) => {
                            trf!("„{k}“ steht an {n} Stellen", "“{k}” appears in {n} places")
                        }
                        (_, true) => trf!(
                            "„{k}“ ist nicht bekannt, steht an {n} Stellen",
                            "“{k}” is not known, appears in {n} places"
                        ),
                    };
                    let mut knoepfe: Vec<Knopf> = moeglich.iter().map(|m| wert_knopf(m)).collect();
                    if knoepfe.is_empty() {
                        knoepfe.push(knopf(tr!("eintragen …", "enter …"), Wahl::Eigenes));
                    }
                    let orte = orte
                        .iter()
                        .map(|o| stelle(&o.eintrag, Some(o), geschrieben_bei(o, art.feld())?))
                        .collect();
                    let art = PunktArt::Abkuerzung {
                        art: *art,
                        kurz: k.clone(),
                    };
                    (art, text, knoepfe, orte)
                }
                Frage::Ungelesen(o, feld) => {
                    // Eine Frage je Eintrag genügt: Gelesen wird in „Prüfen“.
                    let _ = feld;
                    (
                        PunktArt::Lesung,
                        tr!("Kurzschrift, noch nicht gelesen", "Shorthand, not read yet").into(),
                        Vec::new(),
                        vec![stelle(&o.eintrag, Some(o), String::new())],
                    )
                }
                Frage::Angabe(o, feld) => {
                    let Some(p) = person(o) else { continue };
                    let (g, a) = angabe(p, *feld);
                    if unlesbar(a) && g.alte_antwort.is_none() {
                        let s = stelle(&o.eintrag, Some(o), String::new());
                        punkte_unlesbar(&mut punkte, s);
                        continue;
                    }
                    let mut knoepfe = Vec::new();
                    if let Some(v) = &a.vorschlag {
                        let voll = bedeutungen(v, *feld, regeln);
                        knoepfe.extend(voll.iter().map(|v| wert_knopf(v)));
                    }
                    let text = match &g.alte_antwort {
                        Some(alt) => {
                            knoepfe.retain(|k| k.text != *alt);
                            knoepfe.insert(0, wert_knopf(alt));
                            if *feld == GemeintFeld::Vorname {
                                let voll = bedeutungen(&a.text, *feld, regeln);
                                knoepfe.extend(
                                    voll.iter().filter(|v| *v != alt).map(|v| wert_knopf(v)),
                                );
                            } else if !a.text.is_empty() && a.text != *alt {
                                knoepfe.push(wert_knopf(&a.text));
                            }
                            trf!(
                                "Die Abschrift ist geändert, früher stand hier „{alt}“",
                                "The transcription has changed; it used to say “{alt}” here"
                            )
                        }
                        None => anzeige::grund(g.grund.der_regeln()),
                    };
                    if g.alte_antwort.is_none() && !a.text.is_empty() && !mit_wiederholung(&a.text)
                    {
                        knoepfe.push(knopf(tr!("so lassen", "leave as is"), Wahl::Nein));
                    }
                    knoepfe.push(knopf(tr!("anderes …", "something else …"), Wahl::Eigenes));
                    (
                        PunktArt::Angabe(o.clone(), *feld),
                        text,
                        knoepfe,
                        vec![stelle(&o.eintrag, Some(o), a.text.clone())],
                    )
                }
                Frage::Haus { ort, funde } => {
                    let moeglich: Vec<String> = funde.iter().map(|f| f.haus.clone()).collect();
                    let (text, knoepfe) = match funde.as_slice() {
                        [eines] => (
                            fund_text(eines, &arten),
                            vec![
                                knopf(tr!("ja", "yes"), Wahl::Ja),
                                knopf(tr!("nein", "no"), Wahl::Nein),
                            ],
                        ),
                        _ => {
                            let doppelt = |h: &str| moeglich.iter().filter(|m| *m == h).count() > 1;
                            let mut k: Vec<Knopf> = funde
                                .iter()
                                .map(|f| {
                                    if doppelt(&f.haus) && !f.zaehlung.is_empty() {
                                        knopf(
                                            format!("{} ({})", f.haus, f.zaehlung),
                                            Wahl::Haus {
                                                haus: f.haus.clone(),
                                                zaehlung: f.zaehlung.clone(),
                                            },
                                        )
                                    } else {
                                        wert_knopf(&f.haus)
                                    }
                                })
                                .collect();
                            k.push(knopf(tr!("offen lassen", "leave open"), Wahl::Nein));
                            let text = if funde.len() == 2 {
                                tr!("Beide kommen in Frage", "Both are possible").into()
                            } else {
                                trf!(
                                    "{} Häuser kommen in Frage",
                                    "{} houses are possible",
                                    zahlwort(funde.len())
                                )
                            };
                            (text, k)
                        }
                    };
                    (
                        PunktArt::Haus { moeglich },
                        text,
                        knoepfe,
                        vec![stelle(ort, None, hausnummer(ort))],
                    )
                }
                Frage::Hausnummer(ort) => {
                    let Some(e) = nach_ort.get(ort) else { continue };
                    let h = &e.hausnummer;
                    if unlesbar(&e.geschrieben.hausnummer) && h.alte_antwort.is_none() {
                        punkte_unlesbar(&mut punkte, stelle(ort, None, String::new()));
                        continue;
                    }
                    if h.grund == Grund::Ungelesen {
                        (
                            PunktArt::Lesung,
                            tr!("Kurzschrift, noch nicht gelesen", "Shorthand, not read yet")
                                .into(),
                            Vec::new(),
                            vec![stelle(ort, None, String::new())],
                        )
                    } else {
                        let mut knoepfe = Vec::new();
                        let text = match &h.alte_antwort {
                            Some(alt) => {
                                if !alt.is_empty() {
                                    knoepfe.push(wert_knopf(alt));
                                }
                                if let Some(w) = h.wert.as_ref().filter(|w| *w != alt) {
                                    knoepfe.push(wert_knopf(w));
                                }
                                tr!(
                                    "Die Abschrift ist seit der Antwort geändert",
                                    "The transcription has changed since the answer"
                                )
                                .into()
                            }
                            None => trf!(
                                "Haus: {}",
                                "House: {}",
                                anzeige::grund(h.grund.der_regeln())
                            ),
                        };
                        let vorschlag = e.geschrieben.hausnummer.vorschlag.as_ref();
                        let vorschlag = vorschlag.filter(|v| h.alte_antwort.as_ref() != Some(v));
                        knoepfe.extend(vorschlag.map(|v| wert_knopf(v)));
                        knoepfe.push(knopf(tr!("eintragen …", "enter …"), Wahl::Eigenes));
                        knoepfe.push(lassen(&hausnummer(ort)));
                        (
                            PunktArt::Haus {
                                moeglich: (h.alte_antwort.iter().chain(&h.wert))
                                    .chain(vorschlag)
                                    .cloned()
                                    .collect(),
                            },
                            text,
                            knoepfe,
                            vec![stelle(ort, None, hausnummer(ort))],
                        )
                    }
                }
                Frage::Zaehlung { gruppe: g, urteil } => {
                    let orte: Vec<Option<Stelle>> = fassung
                        .eintraege
                        .iter()
                        .filter(|e| {
                            fragt(&e.zaehlung)
                                && !fragt(&e.hausnummer)
                                && !haus_offen(e)
                                && gruppe(&e.geschrieben) == *g
                        })
                        .map(|e| {
                            let o = &e.geschrieben.ort;
                            stelle(o, None, hausnummer(o))
                        })
                        .collect();
                    let andere = regeln
                        .zaehlungen
                        .iter()
                        .filter(|z| Some(&z.name) != urteil.vorschlag.as_ref())
                        .map(|z| wert_knopf(&z.name));
                    let n = orte.len();
                    let (text, mut knoepfe) = match &urteil.vorschlag {
                        Some(z) => {
                            let passen = urteil
                                .treffer
                                .iter()
                                .find(|(n, _)| n == z)
                                .map_or(0, |t| t.1);
                            let ja = if n == 1 {
                                tr!("ja", "yes").to_owned()
                            } else {
                                trf!("ja, an {n} Stellen", "yes, in {n} places")
                            };
                            (
                                trf!(
                                    "Bei {passen} von {} Häusern passen die Namen",
                                    "The names match for {passen} of {} houses",
                                    urteil.geprueft
                                ),
                                vec![knopf(ja, Wahl::Ja)],
                            )
                        }
                        None => (
                            if n == 1 {
                                tr!(
                                    "Zählung der Häuser ist offen",
                                    "Numbering of the houses is open"
                                )
                                .to_owned()
                            } else {
                                trf!(
                                    "Zählung der Häuser ist an {n} Stellen offen",
                                    "Numbering of the houses is open in {n} places"
                                )
                            },
                            Vec::new(),
                        ),
                    };
                    knoepfe.extend(andere);
                    (
                        PunktArt::Zaehlung {
                            gruppe: g.clone(),
                            vorschlag: urteil.vorschlag.clone(),
                        },
                        text,
                        knoepfe,
                        orte,
                    )
                }
                Frage::Datum(ort) => {
                    let Some(e) = nach_ort.get(ort) else { continue };
                    let d = &e.geschrieben.datum;
                    let roh = d.text.clone();
                    let text = match &d.vorschlag {
                        Some(v) => trf!(
                            "„〃“, im Eintrag davor steht {}",
                            "“〃”, the entry before says {}",
                            datum_lang(v)
                        ),
                        None if d.herkunft == Herkunft::Abweichend => tr!(
                            "„〃“, im Eintrag davor steht nichts",
                            "“〃”, the entry before says nothing"
                        )
                        .into(),
                        None if roh.is_empty() => {
                            tr!("Das Datum fehlt", "The date is missing").into()
                        }
                        None => trf!("„{roh}“ ist kein Datum", "“{roh}” is not a date"),
                    };
                    let mut knoepfe: Vec<Knopf> = (d.vorschlag.iter())
                        .map(|v| knopf(datum_lang(v), Wahl::Wert(v.clone())))
                        .collect();
                    knoepfe.push(knopf(tr!("eintragen …", "enter …"), Wahl::Eigenes));
                    knoepfe.push(lassen(&roh));
                    (PunktArt::Datum, text, knoepfe, vec![stelle(ort, None, roh)])
                }
                Frage::Rolle(o) => {
                    let Some(p) = person(o) else { continue };
                    let haus = nach_ort
                        .get(&o.eintrag)
                        .and_then(|e| e.hausnummer.wert.clone())
                        .unwrap_or_default();
                    (
                        PunktArt::Rolle(o.clone()),
                        trf!(
                            "Wohnt {} ({}) in Haus {haus}?",
                            "Does {} ({}) live in house {haus}?",
                            anzeige::person(&p.anzeige()),
                            anzeige::rolle_im_satz(&p.geschrieben.rolle_name)
                        ),
                        vec![
                            knopf(tr!("ja", "yes"), Wahl::Ja),
                            knopf(tr!("nein", "no"), Wahl::Nein),
                        ],
                        vec![stelle(&o.eintrag, Some(o), o.rolle.clone())],
                    )
                }
            };
        let schluessel = match art {
            PunktArt::Lesung => {
                let Some(Some(s)) = orte.first() else {
                    continue;
                };
                format!("lesung:{}#{}", s.eintrag.rel, s.eintrag.id)
            }
            _ => f.schluessel(),
        };
        let feld = ki_feld(&art);
        let belege = match f {
            Frage::Haus { funde, .. } => funde
                .iter()
                .flat_map(|f| f.orte.iter().map(move |o| (f, o)))
                .filter_map(|(f, o)| {
                    let e = &nach_ort.get(o)?.geschrieben;
                    let s = Stelle {
                        eintrag: o.clone(),
                        person: None,
                        geschrieben: e.hausnummer.text.clone(),
                        zeilen: e.zeilen.clone(),
                        titel: titel(e),
                    };
                    Some((f.haus.clone(), s))
                })
                .collect(),
            _ => Vec::new(),
        };
        let punkt = Punkt {
            schluessel: schluessel.clone(),
            art,
            text,
            knoepfe,
            offen: true,
            ki: None,
            belege,
        };
        let orte: Vec<Stelle> = orte.into_iter().flatten().collect();
        let mut schon = HashSet::new();
        for s in &orte {
            if let Some(k) = feld.and_then(|f| {
                let e = nach_ort.get(&s.eintrag).copied();
                ki_punkt(s, e, f, &punkt, ablage)
            }) {
                stellen.insert(k.schluessel.clone(), vec![s.clone()]);
                punkte.entry(s.eintrag.clone()).or_default().push(k);
            } else if schon.insert(&s.eintrag) {
                let p = punkte.entry(s.eintrag.clone()).or_default();
                if !p.iter().any(|x| x.schluessel == schluessel) {
                    p.push(punkt.clone());
                }
            }
        }
        stellen.entry(schluessel).or_insert(orte);
    }

    for u in ungeklaert {
        let Some(e) = nach_ort.get(&u.eintrag) else {
            continue;
        };
        let p = nennung_punkt(u);
        let stelle = Stelle {
            eintrag: u.eintrag.clone(),
            person: None,
            geschrieben: String::new(),
            zeilen: e.geschrieben.zeilen.clone(),
            titel: titel(&e.geschrieben),
        };
        stellen.insert(p.schluessel.clone(), vec![stelle]);
        punkte.entry(u.eintrag.clone()).or_default().push(p);
    }

    let zeilen = fassung
        .eintraege
        .iter()
        .map(|e| {
            let g = &e.geschrieben;
            let mut punkte = punkte.remove(&g.ort).unwrap_or_default();
            let unsicher = personen(e).any(name_unsicher);
            if unsicher {
                let schluessel = format!("name:{}#{}", g.ort.rel, g.ort.id);
                stellen.insert(
                    schluessel.clone(),
                    vec![Stelle {
                        eintrag: g.ort.clone(),
                        person: None,
                        geschrieben: String::new(),
                        zeilen: g.zeilen.clone(),
                        titel: titel(g),
                    }],
                );
                punkte.push(Punkt {
                    schluessel,
                    art: PunktArt::Lesung,
                    text: tr!("Name unsicher gelesen", "Name read with doubt").into(),
                    knoepfe: Vec::new(),
                    offen: false,
                    ki: None,
                    belege: Vec::new(),
                });
            }
            Zeile {
                ort: g.ort.clone(),
                zeilen: g.zeilen.clone(),
                titel: match (e.datum.wert.as_deref(), g.datum.text.as_str()) {
                    (None, "") => tr!("ohne Datum", "no date").into(),
                    (d, roh) => datum_lang(d.unwrap_or(roh)),
                },
                unter: format!("{} · {}", art(g), seitenname(&g.ort.rel)),
                geschrieben: geschrieben(e),
                punkte,
            }
        })
        .collect();
    drop((nach_ort, arten));
    let abkuerzungen = super::abkuerzungen::zeilen(&fassung, ablage);
    Tabelle {
        fassung,
        zeilen,
        abkuerzungen,
        stellen,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn datum_hin_und_zurueck() {
        for (ein, aus) in [
            ("1809", Some("1809")),
            ("1809-5-3", Some("1809-05-03")),
            ("30.5.1809", Some("1809-05-30")),
            ("30. Mai 1809", Some("1809-05-30")),
            ("Dez. 1810", Some("1810-12")),
            ("31. April 1809", None),
            ("29.2.1808", Some("1808-02-29")),
            ("29.2.1809", None),
            ("Mai", None),
            ("Ma 1809", None),
            ("den 4ten Jänner 1878", Some("1878-01-04")),
            ("4. 9ber 1809", Some("1809-11-04")),
            ("12. 10ber 1809", Some("1809-12-12")),
            ("3 Juny 1809", Some("1809-06-03")),
            ("12.1809", Some("1809-12")),
        ] {
            assert_eq!(datum_lesen(ein).as_deref(), aus, "{ein}");
        }
        assert_eq!(datum_lang("1809-05-30"), "30. Mai 1809");
        assert_eq!(datum_lang("1809-13"), "1809-13");
    }
}
