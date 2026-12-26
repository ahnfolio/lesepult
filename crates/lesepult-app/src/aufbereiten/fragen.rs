//! Aus der errechneten Fassung die Tabelle „Einträge“: was geschrieben steht, was gemeint ist
//! und was noch jemand entscheiden muss. Nur Daten, keine Oberfläche; läuft im Hintergrund.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::LazyLock;

use lesepult_kern::aufbereiten::antworten::{Ablage, GemeintFeld};
use lesepult_kern::aufbereiten::erschliessen::Hausfund;
use lesepult_kern::aufbereiten::fassung::{
    Aufbereitet, AufbereitetePerson, Fassung, Frage, OHNE_PLATZ,
};
use lesepult_kern::aufbereiten::gemeint::{Gemeint, Grund, Sicherheit};
use lesepult_kern::aufbereiten::geschrieben::{Angabe, GeschriebenerEintrag, Herkunft};
use lesepult_kern::aufbereiten::kennungen::Ungeklaert;
use lesepult_kern::aufbereiten::namen::{mehrdeutig, vorname};
use lesepult_kern::aufbereiten::regelwerk::Regelwerk;
use lesepult_kern::aufbereiten::vorschlaege::Abgelehnt;
use lesepult_kern::aufbereiten::zaehlung::gruppe;
use lesepult_kern::aufbereiten::{EintragOrt, PersonOrt};
use regex::Regex;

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
    Vorname {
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
    /// Steht nicht fest, was dasteht: das klärt „Prüfen“.
    Lesung,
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
}

/// Was die KI zu einer Frage vorschlägt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ki {
    pub vorschlag: Abgelehnt,
    pub grund: String,
    /// Die Frage der Regeln; sie gilt, wenn jemand nein sagt.
    pub sonst: Box<Punkt>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stueck {
    pub text: String,
    pub offen: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stand {
    /// Nichts war zu deuten.
    WieGeschrieben,
    SelbstAusgefuellt,
    Beantwortet,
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
    pub gemeint: Vec<Vec<Stueck>>,
    pub punkte: Vec<Punkt>,
    pub stand: Stand,
}

impl Zeile {
    pub fn offen(&self) -> bool {
        self.punkte.iter().any(|p| p.offen)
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
    /// Frage → alle Stellen im Projekt.
    pub stellen: BTreeMap<String, Vec<Stelle>>,
    pub karten: Vec<super::personen::Karte>,
}

const MONATE: [&str; 12] = [
    "Januar",
    "Februar",
    "März",
    "April",
    "Mai",
    "Juni",
    "Juli",
    "August",
    "September",
    "Oktober",
    "November",
    "Dezember",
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
        (Some(m), Some(d)) => format!("{d}. {m} {jahr}"),
        (Some(m), None) => format!("{m} {jahr}"),
        _ => iso.to_owned(),
    }
}

/// Liest „1809“, „1809-05-30“, „30.5.1809“ und „30. Mai 1809“ als ISO-Datum.
pub fn datum_lesen(text: &str) -> Option<String> {
    static ISO: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(\d{4})(?:-(\d{1,2})(?:-(\d{1,2}))?)?$").unwrap());
    static DEUTSCH: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(?:(\d{1,2})\.\s*)?(?:(\d{1,2})\.|(\p{L}+)\.?)\s*(\d{4})$").unwrap()
    });
    let text = text.trim();
    let zahl = |m: Option<regex::Match<'_>>| m.and_then(|m| m.as_str().parse::<usize>().ok());
    let (jahr, monat, tag) = if let Some(c) = ISO.captures(text) {
        (c[1].to_owned(), zahl(c.get(2)), zahl(c.get(3)))
    } else {
        let c = DEUTSCH.captures(text)?;
        let monat = match c.get(3) {
            Some(name) => {
                let n = name.as_str().to_lowercase();
                let i = MONATE
                    .iter()
                    .position(|m| n.chars().count() >= 3 && m.to_lowercase().starts_with(&n))?;
                Some(i + 1)
            }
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
        Herkunft::AusZeileDarueber => "〃".into(),
        Herkunft::Abweichend if a.text.is_empty() => "〃".into(),
        _ if a.unsicher && a.text.is_empty() => "[?]".into(),
        _ if a.unsicher => format!("[?{}]", a.text),
        _ => a.text.clone(),
    }
}

/// Teile einer Zeile; offene bleiben für sich, damit sie auffallen.
#[derive(Default)]
struct Satz(Vec<Stueck>);

impl Satz {
    fn dazu(&mut self, text: &str, offen: bool, trenner: &str) {
        if text.is_empty() {
            return;
        }
        match self.0.last_mut() {
            Some(l) if !l.offen && !offen => {
                l.text.push_str(trenner);
                l.text.push_str(text);
                return;
            }
            Some(l) if !l.offen => l.text.push_str(trenner.trim_end()),
            Some(_) if !offen && trenner == ", " => {
                self.0.push(Stueck {
                    text: format!(", {text}"),
                    offen,
                });
                return;
            }
            _ => {}
        }
        self.0.push(Stueck {
            text: text.to_owned(),
            offen,
        });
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
        [vorn @ .., letzt] => format!("{} oder {letzt}", vorn.join(", ")),
    }
}

/// Der Vorname mit `wert` statt der Abkürzung `kurz`, übrige Abkürzungen nach den Regeln.
pub fn ausgeschrieben(text: &str, kurz: &str, wert: &str, regeln: &Regelwerk) -> String {
    let voll = text
        .split_whitespace()
        .flat_map(|w| w.split_inclusive('.'))
        .map(|w| if w == kurz { wert } else { w })
        .collect::<Vec<_>>()
        .join(" ");
    let a = Angabe {
        text: voll.clone(),
        ..Angabe::default()
    };
    let g = vorname(&a, regeln);
    g.wert
        .filter(|_| g.sicherheit == Sicherheit::Klar)
        .unwrap_or(voll)
}

fn offener_vorname(p: &AufbereitetePerson, regeln: &Regelwerk) -> String {
    let a = &p.geschrieben.vorname;
    if let Some(alt) = &p.vorname.alte_antwort {
        return format!("{alt}?");
    }
    match mehrdeutig(a, regeln).into_iter().next() {
        Some((kurz, moeglich)) if !moeglich.is_empty() => {
            let voll: Vec<String> = moeglich
                .iter()
                .map(|w| ausgeschrieben(&a.text, &kurz, w, regeln))
                .collect();
            format!("{}?", oder(&voll))
        }
        Some(_) => format!("{}?", a.text),
        None => "?".into(),
    }
}

fn haus_offen(e: &Aufbereitet) -> bool {
    !e.hausfunde.is_empty() && e.hausnummer.grund != Grund::Nutzer
}

fn haus_stueck(e: &Aufbereitet, ki: Option<&str>) -> (String, bool) {
    let h = &e.hausnummer;
    if let Some(w) = ki {
        return (format!("Haus {w}?"), true);
    }
    if haus_offen(e) {
        let mut haeuser: Vec<String> = e.hausfunde.iter().map(|f| f.haus.clone()).collect();
        haeuser.dedup();
        return (format!("Haus {}?", oder(&haeuser)), true);
    }
    let z = &e.zaehlung;
    match &h.wert {
        Some(w) if fragt(h) => (format!("Haus {w}?"), true),
        None if fragt(h) => ("Haus ?".into(), true),
        Some(w) if fragt(z) => match &z.wert {
            Some(z) => (format!("Haus {w}, {z}?"), true),
            None => (format!("Haus {w}, welche Zählung?"), true),
        },
        Some(w) => (format!("Haus {w}"), false),
        None => (String::new(), false),
    }
}

fn gemeint(e: &Aufbereitet, regeln: &Regelwerk, punkte: &[Punkt]) -> Vec<Vec<Stueck>> {
    // Was die KI vorschlägt, steht als Frage an seiner Stelle.
    let ki = |person: Option<&PersonOrt>, feld: GemeintFeld| {
        let person = person.map(|p| p.platz);
        let mut alle = punkte
            .iter()
            .filter_map(|p| Some(&p.ki.as_ref()?.vorschlag));
        let v = alle.find(|v| v.feld == feld && v.person.as_ref().map(|p| p.0) == person)?;
        Some(v.wert.as_str())
    };
    let (mut haus, haus_offen) = haus_stueck(e, ki(None, GemeintFeld::Hausnummer));
    let mut aus = Vec::new();
    let angabe = |g: &Gemeint| match (&g.wert, fragt(g)) {
        (_, true) => match &g.alte_antwort {
            Some(alt) => format!("{alt}?"),
            None => "?".into(),
        },
        (Some(w), false) => w.clone(),
        (None, false) => String::new(),
    };
    for p in personen(e) {
        let mut satz = Satz::default();
        let von_ki = |feld| ki(Some(&p.ort), feld).map(|w| format!("{w}?"));
        if let Some(w) = von_ki(GemeintFeld::Vorname) {
            satz.dazu(&w, true, " ");
        } else if fragt(&p.vorname) {
            satz.dazu(&offener_vorname(p, regeln), true, " ");
        } else {
            satz.dazu(&angabe(&p.vorname), false, " ");
        }
        if let Some(w) = von_ki(GemeintFeld::Name) {
            satz.dazu(&w, true, " ");
        } else if name_unsicher(p) && !fragt(&p.name) {
            satz.dazu(&format!("{}?", angabe(&p.name)), true, " ");
        } else {
            satz.dazu(&angabe(&p.name), fragt(&p.name), " ");
        }
        if satz.0.is_empty() {
            satz.dazu(&roh(&p.geschrieben.bezeichnung), false, " ");
        }
        match von_ki(GemeintFeld::Beruf) {
            Some(w) => satz.dazu(&w, true, ", "),
            None => satz.dazu(&angabe(&p.beruf), fragt(&p.beruf), ", "),
        }
        satz.dazu(&std::mem::take(&mut haus), haus_offen, ", ");
        if !satz.0.is_empty() {
            aus.push(satz.0);
        }
    }
    let mut rest = Satz::default();
    rest.dazu(&haus, haus_offen, ", ");
    if fragt(&e.datum) {
        let d = ki(None, GemeintFeld::Datum).map_or("Datum".into(), datum_lang);
        rest.dazu(&format!("{d}?"), true, ", ");
    }
    if !rest.0.is_empty() {
        aus.push(rest.0);
    }
    aus
}

fn stand(e: &Aufbereitet) -> Stand {
    let alle = || {
        personen(e)
            .flat_map(|p| [&p.vorname, &p.name, &p.beruf])
            .chain([&e.hausnummer, &e.datum])
    };
    let von_hand = |g: &Gemeint| g.grund == Grund::Nutzer;
    if alle().any(von_hand) || (e.zaehlung.vermutet && von_hand(&e.zaehlung)) {
        Stand::Beantwortet
    } else if alle().any(|g| !matches!(g.grund, Grund::WieGeschrieben)) {
        Stand::SelbstAusgefuellt
    } else {
        Stand::WieGeschrieben
    }
}

pub(super) fn zahlwort(n: usize) -> String {
    const WORTE: [&str; 11] = [
        "Zwei", "Drei", "Vier", "Fünf", "Sechs", "Sieben", "Acht", "Neun", "Zehn", "Elf", "Zwölf",
    ];
    n.checked_sub(2)
        .and_then(|i| WORTE.get(i))
        .map_or_else(|| n.to_string(), |w| (*w).into())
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
        ["Taufe"] => ("Eine Taufe", "Taufen"),
        ["Trauung"] => ("Eine Trauung", "Trauungen"),
        ["Tod"] => ("Ein Sterbeeintrag", "Sterbeeinträge"),
        _ => ("Ein Eintrag", "Einträge"),
    };
    let wer = if f.schwach {
        "mit gleichem Namen"
    } else {
        "der Familie"
    };
    match f.orte.len() {
        0 | 1 => format!("{eine} {wer} nennt {}", f.haus),
        n => format!("{} {viele} {wer} nennen {}", zahlwort(n), f.haus),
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
        "offen lassen"
    } else {
        "so lassen"
    };
    knopf(text, Wahl::Nein)
}

fn titel(e: &GeschriebenerEintrag) -> String {
    let jahr = e.datum.as_deref().and_then(|d| d.get(..4)).unwrap_or("");
    format!("{} {jahr}", art(e)).trim_end().to_owned()
}

fn art(e: &GeschriebenerEintrag) -> &str {
    if e.art.is_empty() { "Eintrag" } else { &e.art }
}

/// Das Feld, zu dem die KI etwas vorschlagen darf. Kurzschrift liest nur ein Mensch, und die
/// Zählung ergibt sich aus dem Vergleich der Häuser.
pub fn ki_feld(art: &PunktArt) -> Option<GemeintFeld> {
    match art {
        PunktArt::Vorname { .. } => Some(GemeintFeld::Vorname),
        PunktArt::Angabe(_, f) => Some(*f),
        PunktArt::Haus { .. } => Some(GemeintFeld::Hausnummer),
        PunktArt::Datum => Some(GemeintFeld::Datum),
        PunktArt::Rolle(_) => Some(GemeintFeld::Wohnt),
        PunktArt::Zaehlung { .. } | PunktArt::Nennung { .. } | PunktArt::Lesung => None,
    }
}

/// Die Frage `sonst` an der Stelle `s` als Vorschlag der KI, wenn es dort einen gibt.
fn ki_punkt(s: &Stelle, feld: GemeintFeld, sonst: &Punkt, ablage: &Ablage) -> Option<Punkt> {
    let v = ablage.vorschlag(&s.eintrag, s.person.as_ref(), feld, &s.geschrieben)?;
    let art = match (&sonst.art, &s.person) {
        (PunktArt::Vorname { .. }, Some(p)) => PunktArt::Angabe(p.clone(), feld),
        (PunktArt::Haus { .. }, _) => PunktArt::Haus {
            moeglich: vec![v.wert.clone()],
        },
        (art, _) => art.clone(),
    };
    let text = match feld {
        GemeintFeld::Hausnummer => format!("Haus {}?", v.wert),
        GemeintFeld::Datum => format!("{}?", datum_lang(&v.wert)),
        GemeintFeld::Wohnt if v.wert == "ja" => "Wohnt in diesem Haus?".into(),
        GemeintFeld::Wohnt => "Wohnt nicht in diesem Haus?".into(),
        _ => format!("{}?", v.wert),
    };
    let platz = s
        .person
        .as_ref()
        .map_or(String::new(), |p| format!("#{}", p.platz));
    Some(Punkt {
        schluessel: format!("ki:{}#{}{platz}:{feld:?}", s.eintrag.rel, s.eintrag.id),
        art,
        text,
        knoepfe: vec![knopf("ja", Wahl::Ja), knopf("nein", Wahl::Nein)],
        offen: true,
        ki: Some(Ki {
            vorschlag: Abgelehnt::zu(v),
            grund: v.grund.clone(),
            sonst: Box::new(sonst.clone()),
        }),
    })
}

/// Wer eine früher übergebene Nennung heute ist.
fn nennung_punkt(u: &Ungeklaert) -> Punkt {
    let wer = if u.geschrieben.is_empty() {
        format!("„{}“ ohne Namen", u.rolle)
    } else {
        format!("„{}“ ({})", u.geschrieben, u.rolle)
    };
    let namen: Vec<&str> = (u.moeglich.iter())
        .map(|m| m.geschrieben.as_str())
        .collect();
    let mut knoepfe: Vec<Knopf> = (u.moeglich.iter())
        .map(|m| {
            let eindeutig = namen.iter().filter(|n| **n == m.geschrieben).count() == 1;
            let text = match (m.geschrieben.as_str(), eindeutig) {
                ("", _) => format!("{} ohne Namen", m.rolle),
                (n, true) => n.to_owned(),
                (n, false) => format!("{n} ({})", m.rolle),
            };
            knopf(text, Wahl::Nennung(Some(m.kennung.clone())))
        })
        .collect();
    knoepfe.push(knopf("steht nicht mehr da", Wahl::Nennung(None)));
    Punkt {
        schluessel: format!("nennung:{}", u.kennung),
        art: PunktArt::Nennung {
            alt: u.kennung.clone(),
        },
        text: format!("Früher stand hier {wer}. Wer ist das jetzt?"),
        knoepfe,
        offen: true,
        ki: None,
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
        let hausnummer = |o: &EintragOrt| {
            nach_ort
                .get(o)
                .map_or(String::new(), |e| e.geschrieben.hausnummer.text.clone())
        };
        let (art, text, knoepfe, orte): (PunktArt, String, Vec<Knopf>, Vec<Option<Stelle>>) =
            match f {
                Frage::Vorname {
                    abkuerzung: k,
                    moeglich,
                    orte,
                } => {
                    let n = orte.len();
                    let text = match (n, moeglich.is_empty()) {
                        (1, false) => format!("„{k}“ kann {} sein", oder(moeglich)),
                        (1, true) => format!("Abkürzung „{k}“ ist nicht bekannt"),
                        (_, false) => format!("„{k}“ steht an {n} Stellen"),
                        (_, true) => format!("„{k}“ ist nicht bekannt, steht an {n} Stellen"),
                    };
                    let mut knoepfe: Vec<Knopf> = moeglich.iter().map(|m| wert_knopf(m)).collect();
                    if knoepfe.is_empty() {
                        knoepfe.push(knopf("eintragen …", Wahl::Eigenes));
                    }
                    let orte = orte
                        .iter()
                        .map(|o| {
                            stelle(
                                &o.eintrag,
                                Some(o),
                                person(o)?.geschrieben.vorname.text.clone(),
                            )
                        })
                        .collect();
                    (PunktArt::Vorname { kurz: k.clone() }, text, knoepfe, orte)
                }
                Frage::Ungelesen(o, feld) => {
                    // Eine Frage je Eintrag genügt: Gelesen wird in „Prüfen“.
                    let _ = feld;
                    (
                        PunktArt::Lesung,
                        "Kurzschrift, noch nicht gelesen".into(),
                        Vec::new(),
                        vec![stelle(&o.eintrag, Some(o), String::new())],
                    )
                }
                Frage::Angabe(o, feld) => {
                    let Some(p) = person(o) else { continue };
                    let (g, a) = match feld {
                        GemeintFeld::Vorname => (&p.vorname, &p.geschrieben.vorname),
                        GemeintFeld::Name => (&p.name, &p.geschrieben.name),
                        _ => (&p.beruf, &p.geschrieben.beruf),
                    };
                    let mut knoepfe = Vec::new();
                    let text = match &g.alte_antwort {
                        Some(alt) => {
                            knoepfe.push(wert_knopf(alt));
                            if *feld == GemeintFeld::Vorname {
                                let voll = match mehrdeutig(a, regeln).into_iter().next() {
                                    Some((k, m)) => m
                                        .iter()
                                        .map(|w| ausgeschrieben(&a.text, &k, w, regeln))
                                        .collect(),
                                    None => vorname(a, regeln).wert.into_iter().collect::<Vec<_>>(),
                                };
                                knoepfe.extend(
                                    voll.iter().filter(|v| *v != alt).map(|v| wert_knopf(v)),
                                );
                            } else if !a.text.is_empty() && a.text != *alt {
                                knoepfe.push(wert_knopf(&a.text));
                            }
                            format!("Die Abschrift ist geändert, früher stand hier „{alt}“")
                        }
                        None => g.grund.als_text(),
                    };
                    if g.alte_antwort.is_none() && !a.text.is_empty() {
                        knoepfe.push(knopf("so lassen", Wahl::Nein));
                    }
                    knoepfe.push(knopf("anderes …", Wahl::Eigenes));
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
                            vec![knopf("ja", Wahl::Ja), knopf("nein", Wahl::Nein)],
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
                            k.push(knopf("offen lassen", Wahl::Nein));
                            let text = if funde.len() == 2 {
                                "Beide kommen in Frage".into()
                            } else {
                                format!("{} Häuser kommen in Frage", zahlwort(funde.len()))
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
                    if h.grund == Grund::Ungelesen {
                        (
                            PunktArt::Lesung,
                            "Kurzschrift, noch nicht gelesen".into(),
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
                                "Die Abschrift ist seit der Antwort geändert".into()
                            }
                            None => format!("Haus: {}", h.grund.als_text()),
                        };
                        knoepfe.push(knopf("eintragen …", Wahl::Eigenes));
                        knoepfe.push(lassen(&hausnummer(ort)));
                        (
                            PunktArt::Haus {
                                moeglich: h.alte_antwort.iter().chain(&h.wert).cloned().collect(),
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
                                "ja".to_owned()
                            } else {
                                format!("ja, an {n} Stellen")
                            };
                            (
                                format!(
                                    "Bei {passen} von {} Häusern passen die Namen",
                                    urteil.geprueft
                                ),
                                vec![knopf(ja, Wahl::Ja)],
                            )
                        }
                        None => (
                            if n == 1 {
                                "Zählung der Häuser ist offen".to_owned()
                            } else {
                                format!("Zählung der Häuser ist an {n} Stellen offen")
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
                    let roh = nach_ort
                        .get(ort)
                        .and_then(|e| e.geschrieben.datum.clone())
                        .unwrap_or_default();
                    let text = if roh.is_empty() {
                        "Das Datum fehlt".into()
                    } else {
                        format!("„{roh}“ ist kein Datum")
                    };
                    (
                        PunktArt::Datum,
                        text,
                        vec![knopf("eintragen …", Wahl::Eigenes), lassen(&roh)],
                        vec![stelle(ort, None, roh)],
                    )
                }
                Frage::Rolle(o) => {
                    let Some(p) = person(o) else { continue };
                    let haus = nach_ort
                        .get(&o.eintrag)
                        .and_then(|e| e.hausnummer.wert.clone())
                        .unwrap_or_default();
                    (
                        PunktArt::Rolle(o.clone()),
                        format!("Wohnt {} ({}) in Haus {haus}?", p.anzeige(), o.rolle),
                        vec![knopf("ja", Wahl::Ja), knopf("nein", Wahl::Nein)],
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
        let punkt = Punkt {
            schluessel: schluessel.clone(),
            art,
            text,
            knoepfe,
            offen: true,
            ki: None,
        };
        let orte: Vec<Stelle> = orte.into_iter().flatten().collect();
        let mut schon = HashSet::new();
        for s in &orte {
            if let Some(k) = feld.and_then(|f| ki_punkt(s, f, &punkt, ablage)) {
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
                    text: "Name unsicher gelesen".into(),
                    knoepfe: Vec::new(),
                    offen: false,
                    ki: None,
                });
            }
            Zeile {
                ort: g.ort.clone(),
                zeilen: g.zeilen.clone(),
                titel: match (&e.datum.wert, &g.datum) {
                    (Some(d), _) | (None, Some(d)) => datum_lang(d),
                    _ => "ohne Datum".into(),
                },
                unter: format!("{} · {}", art(g), seitenname(&g.ort.rel)),
                geschrieben: geschrieben(e),
                gemeint: gemeint(e, regeln, &punkte),
                punkte,
                stand: stand(e),
            }
        })
        .collect();
    drop((nach_ort, arten));
    let karten = super::personen::karten(&fassung);
    Tabelle {
        karten,
        fassung,
        zeilen,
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
        ] {
            assert_eq!(datum_lesen(ein).as_deref(), aus, "{ein}");
        }
        assert_eq!(datum_lang("1809-05-30"), "30. Mai 1809");
        assert_eq!(datum_lang("1809-13"), "1809-13");
    }

    #[test]
    fn offene_teile_stehen_fuer_sich() {
        let mut s = Satz::default();
        s.dazu("Georg", false, " ");
        s.dazu("?", true, " ");
        s.dazu("Bauer", false, ", ");
        s.dazu("Haus 114?", true, ", ");
        let t: Vec<_> = s.0.iter().map(|x| (x.text.as_str(), x.offen)).collect();
        assert_eq!(
            t,
            [
                ("Georg", false),
                ("?", true),
                (", Bauer,", false),
                ("Haus 114?", true)
            ]
        );
    }
}
