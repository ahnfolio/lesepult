//! Die Übergabedatei für die Hausgeschichte, `docs/uebergabe-format.md`.
//!
//! Die Feldliste ist abgeschlossen: Zeilentext, Bezeichnung, Bemerkung, Todesursache, Fotos und
//! ungelesene Kurzschrift kommen nie hinein. Schreiben blockiert: nie im Oberflächen-Thread.

use super::EintragOrt;
use super::PersonOrt;
use super::antworten::{falls_da, lesen_als, ordner, schreiben};
use super::besitzer::Besitzerbestand;
use super::erschliessen::Hausfund;
use super::fassung::{Aufbereitet, AufbereitetePerson, Fassung};
use super::gemeint::{Gemeint, Grund, Sicherheit};
use super::geschrieben::{Angabe, Herkunft};
use super::haushalt::{Wohnt, ist_ehepartner, ist_taeufling, ist_verstorben};
use super::kennungen::{Kennungen, OhneId, Zuordnung};
use super::personen::{Mensch, gemeinte_hausperson, geschrieben, getrennte, nennungen};
use super::regelwerk::{Genannt, Gruppenantwort, Hausverweis, Regelwerk};
use super::uebergabe_arten::{Eigenes, beschreibung, braucht_neues_format};
use super::vergleich::FallArt;
use super::zaehlung::jahr;
use crate::datei::{Lesefehler, lesen};
use crate::eintragsarten::Arten;
use crate::format::formatieren;
use crate::ort::Projekt;
use crate::speichern::{SpeicherFehler, sperre_benennen, umbenennen_wiederholt};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

const FORMAT: &str = "lesepult-aufbereitung/1";
/// Mit eigenen Eintragsarten. Ohne sie bleibt es bei [`FORMAT`], damit dort niemand etwas
/// aktualisieren muss.
const FORMAT_ARTEN: &str = "lesepult-aufbereitung/2";
/// So endet jede Übergabedatei.
pub const ENDUNG: &str = ".aufbereitung.json";

/// Was übergeben werden soll.
pub struct Auftrag<'a> {
    /// Immer die des ganzen Projekts.
    pub fassung: &'a Fassung,
    pub regeln: &'a Regelwerk,
    pub arten: &'a Arten,
    pub besitzer: Option<&'a Besitzerbestand>,
    pub titel: &'a str,
    /// Bänder; `None` heißt alles.
    pub umfang: Option<&'a [String]>,
    /// Alle Seiten, die gelesen wurden.
    pub gelesen: &'a [String],
    /// Seiten, die gerade nicht lesbar sind.
    pub nicht_gelesen: &'a [String],
}

/// Wohin die Datei kommt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ziel {
    /// Neben diese Projektdatei der Hausgeschichte; geschrieben wird nur bei einer Änderung.
    Neben(PathBuf),
    /// Von Hand gewählt; geschrieben wird immer.
    Datei(PathBuf),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Uebergeben {
    pub pfad: PathBuf,
    /// Falsch, wenn sich seit dem letzten Mal nichts geändert hat.
    pub geschrieben: bool,
    pub kennungen: Kennungen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Zahlen {
    pub eintraege: usize,
    pub personen: usize,
    /// Davon in mehreren Einträgen erkannt.
    pub mehrfach: usize,
    /// Davon einer Person der Hausgeschichte zugeordnet.
    pub zugeordnet: usize,
    pub haeuser: usize,
    /// Davon kommen nur vermutet vor.
    pub haeuser_vermutet: usize,
    /// Einträge, in denen etwas zu prüfen ist.
    pub pruefen: usize,
    /// Die Datei beschreibt eigene Eintragsarten; das liest nicht jede Hausgeschichte.
    pub eigene_arten: bool,
}

/// Band und Seite; Seiten direkt im Abschriftordner haben keinen Band.
fn fundstelle(rel: &str) -> (&str, &str) {
    let (band, seite) = rel.rsplit_once('/').unwrap_or(("", rel));
    (band, seite.strip_suffix(".json").unwrap_or(seite))
}

pub(super) fn text(t: &str) -> Value {
    if t.is_empty() { Value::Null } else { t.into() }
}

fn wert(g: &Gemeint) -> Value {
    g.wert.as_deref().map_or(Value::Null, text)
}

pub(super) fn ist_datum(t: &str) -> bool {
    super::fassung::ISO.is_match(t)
}

/// Warum hier noch jemand nachsehen soll.
fn pruefgrund(g: &Gemeint) -> Option<String> {
    if g.sicherheit == Sicherheit::Fragen {
        if g.alte_antwort.is_some() {
            return Some("inzwischen geändert, die frühere Antwort gilt nicht mehr".into());
        }
        return Some(match &g.grund {
            Grund::Vermutung { text, .. } => format!("noch nicht bestätigt: {text}"),
            g => g.als_text(),
        });
    }
    (g.unsicher && g.grund != Grund::Nutzer).then(|| "unsicher gelesen".into())
}

#[derive(Default)]
pub(super) struct Pruefen(pub(super) Vec<Value>);

impl Pruefen {
    fn dazu(&mut self, feld: &str, grund: impl Into<Option<String>>) {
        if let Some(g) = grund.into() {
            self.0.push(json!({"feld": feld, "grund": g}));
        }
    }

    pub(super) fn gemeint(&mut self, feld: &str, g: &Gemeint) {
        self.dazu(feld, pruefgrund(g));
    }

    /// Angaben, die nur geschrieben weitergehen.
    pub(super) fn angabe(&mut self, feld: &str, a: &Angabe) {
        if a.herkunft == Herkunft::Ungelesen {
            self.dazu(feld, Grund::Ungelesen.als_text());
        } else if a.unsicher {
            self.dazu(feld, "unsicher gelesen".to_owned());
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Art {
    Hauptperson,
    Braeutigam,
    Braut,
    Vater,
    Mutter,
    Ehepartner,
    Pate,
    Zeuge,
    Sonst,
}

fn rollenart(art: &str, rolle: &str) -> Art {
    let r = rolle.trim().to_lowercase();
    let r = r.as_str();
    match r {
        "bräutigam" => Art::Braeutigam,
        "braut" => Art::Braut,
        "ehemann" if art == "Trauung" => Art::Braeutigam,
        "ehefrau" if art == "Trauung" => Art::Braut,
        "pate" | "patin" => Art::Pate,
        "zeuge" | "zeugin" | "trauzeuge" | "trauzeugin" => Art::Zeuge,
        "vater" => Art::Vater,
        "mutter" => Art::Mutter,
        _ if r.starts_with("vater de") => Art::Vater,
        _ if r.starts_with("mutter de") => Art::Mutter,
        _ if ist_ehepartner(r) => Art::Ehepartner,
        _ if ist_verstorben(r) => Art::Hauptperson,
        _ if ["Taufe", "Konfirmation"].contains(&art) && ist_taeufling(r) => Art::Hauptperson,
        _ if art == "Konfirmation" && r.starts_with("konfirm") => Art::Hauptperson,
        _ => Art::Sonst,
    }
}

impl Art {
    fn name(self) -> &'static str {
        match self {
            Art::Hauptperson => "hauptperson",
            Art::Braeutigam => "braeutigam",
            Art::Braut => "braut",
            Art::Vater => "vater",
            Art::Mutter => "mutter",
            Art::Ehepartner => "ehepartner",
            Art::Pate => "pate",
            Art::Zeuge => "zeuge",
            Art::Sonst => "sonst",
        }
    }
}

/// Wessen Eltern ein Vater oder eine Mutter im Eintrag ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Hauptperson,
    Braeutigam,
    Braut,
}

fn kind_von(rolle: &str) -> Option<Kind> {
    let r = rolle.trim().to_lowercase();
    match r.as_str() {
        "vater" | "mutter" => Some(Kind::Hauptperson),
        _ if r.contains("bräutigam") => Some(Kind::Braeutigam),
        _ if r.contains("braut") => Some(Kind::Braut),
        _ => None,
    }
}

/// Eltern und Ehepaare innerhalb eines Eintrags; nur, was eindeutig ist.
struct Familie<'a> {
    art: &'a str,
    personen: &'a [AufbereitetePerson],
}

impl<'a> Familie<'a> {
    fn eine(&self, passt: impl Fn(Art, Option<Kind>) -> bool) -> Option<&'a PersonOrt> {
        let mut treffer = self.personen.iter().filter(|p| {
            let art = rollenart(self.art, &p.geschrieben.rolle);
            let kind =
                matches!(art, Art::Vater | Art::Mutter).then(|| kind_von(&p.geschrieben.rolle));
            passt(art, kind.flatten())
        });
        let eine = treffer.next()?;
        treffer.next().is_none().then_some(&eine.ort)
    }

    fn eltern(&self, kind: Kind) -> (Option<&'a PersonOrt>, Option<&'a PersonOrt>) {
        let von = |art| self.eine(|a, k| a == art && k == Some(kind));
        (von(Art::Vater), von(Art::Mutter))
    }

    fn eltern_von(&self, p: &AufbereitetePerson) -> (Option<&'a PersonOrt>, Option<&'a PersonOrt>) {
        match rollenart(self.art, &p.geschrieben.rolle) {
            Art::Hauptperson => self.eltern(Kind::Hauptperson),
            Art::Braeutigam => self.eltern(Kind::Braeutigam),
            Art::Braut => self.eltern(Kind::Braut),
            _ => (None, None),
        }
    }

    fn ehepaare(&self) -> Vec<(&'a PersonOrt, &'a PersonOrt)> {
        let art = |art| self.eine(|a, _| a == art);
        [
            art(Art::Braeutigam).zip(art(Art::Braut)),
            art(Art::Hauptperson).zip(art(Art::Ehepartner)),
        ]
        .into_iter()
        .chain(
            [Kind::Hauptperson, Kind::Braeutigam, Kind::Braut]
                .map(|k| self.eltern(k))
                .map(|(v, m)| v.zip(m)),
        )
        .flatten()
        .collect()
    }
}

fn hausgrund(h: &Gemeint, funde: &[Hausfund]) -> String {
    let wert = h.wert.as_deref();
    match funde.iter().find(|f| Some(f.haus.as_str()) == wert) {
        Some(f) if f.orte.len() == 1 => {
            format!("Ein weiterer Eintrag der Familie nennt Haus {}", f.haus)
        }
        Some(f) => format!(
            "{} weitere Einträge der Familie nennen Haus {}",
            f.orte.len(),
            f.haus
        ),
        None => "Im Lesepult eingetragen".into(),
    }
}

fn haus(e: &Aufbereitet, pruefen: &mut Pruefen) -> Value {
    let (h, z) = (&e.hausnummer, &e.zaehlung);
    pruefen.dazu("hausnummer", pruefgrund(h));
    if h.wert.is_none() {
        return Value::Null;
    }
    if z.sicherheit == Sicherheit::Fragen {
        let grund = match z.wert {
            Some(_) => "Zählung noch nicht bestätigt",
            None => "Zählung offen",
        };
        pruefen.dazu("zaehlung", grund.to_owned());
    }
    json!({
        "nummer": wert(h),
        "vermutet": h.vermutet,
        "grund": h.vermutet.then(|| hausgrund(h, &e.hausfunde)),
        "zaehlung": wert(z),
        "zaehlung_vermutet": z.vermutet && z.grund != Grund::Nutzer,
    })
}

struct Sammlung<'a> {
    z: &'a Zuordnung,
    /// Nennungen in offenen Vergleichen: wahr, wenn mit einem anderen Eintrag.
    offen: HashMap<&'a PersonOrt, bool>,
    /// Zugeordnet, aber die Person der Hausgeschichte hat noch keine Kennung.
    ohne_kennung: HashSet<&'a PersonOrt>,
    /// Nur wenn die Datei eigene Arten beschreibt.
    eigenes: Option<Eigenes<'a>>,
}

impl Sammlung<'_> {
    fn kennung(&self, o: Option<&PersonOrt>) -> Value {
        o.and_then(|o| self.z.nennungen.get(o))
            .map_or(Value::Null, |k| k.as_str().into())
    }

    fn person(&self, e: &Aufbereitet, p: &AufbereitetePerson) -> Value {
        let g = &p.geschrieben;
        let art = e.geschrieben.art.as_str();
        let mut pruefen = Pruefen::default();
        let mut erschlossen = Vec::new();
        for (feld, m, a) in [
            ("vorname", &p.vorname, &g.vorname),
            ("name", &p.name, &g.name),
            ("beruf", &p.beruf, &g.beruf),
        ] {
            let grund = pruefgrund(m);
            debug_assert!(a.herkunft != Herkunft::Ungelesen || a.text.is_empty());
            pruefen.dazu(feld, grund);
            if m.vermutet && m.wert.is_some() {
                erschlossen.push(feld);
            }
        }
        pruefen.angabe("stand", &g.stand);
        pruefen.angabe("herkunftsort", &g.herkunft);
        if p.wohnt == Wohnt::Fragen && e.hausnummer.wert.is_some() {
            let grund = "die Rolle sagt nicht, ob die Person hier wohnt";
            pruefen.dazu("wohnt", grund.to_owned());
        }
        if let Some(im_projekt) = self.offen.get(&p.ort) {
            let grund = if *im_projekt {
                "könnte dieselbe Person sein wie in einem anderen Eintrag"
            } else {
                "könnte eine Person der Hausgeschichte sein"
            };
            pruefen.dazu("person", grund.to_owned());
        }
        if self.ohne_kennung.contains(&p.ort) {
            let grund = "im Lesepult zugeordnet, aber die Person hat noch keine Kennung";
            pruefen.dazu("person", grund.to_owned());
        }
        let familie = Familie {
            art,
            personen: &e.personen,
        };
        let (vater, mutter) = familie.eltern_von(p);
        let mut aus = json!({
            "kennung": self.kennung(Some(&p.ort)),
            "rolle": p.ort.rolle,
            "rolle_art": rollenart(art, &p.geschrieben.rolle).name(),
            "vorname": wert(&p.vorname),
            "name": wert(&p.name),
            "geschrieben": text(&geschrieben(p)),
            "beruf": wert(&p.beruf),
            "stand": text(&g.stand.text),
            "herkunftsort": text(&g.herkunft.text),
            "wohnt": match p.wohnt {
                Wohnt::Ja => "ja",
                Wohnt::Nein => "nein",
                Wohnt::ZurTrauungGenannt => "zur_trauung_genannt",
                Wohnt::Offen if self.eigenes.is_some() => "unbekannt",
                Wohnt::Fragen | Wohnt::Offen => "offen",
            },
            "vater": self.kennung(vater),
            "mutter": self.kennung(mutter),
            "erschlossen": erschlossen,
            "namenshilfe": p.vorname.namenshilfe || p.name.namenshilfe,
        });
        if let Some(x) = &self.eigenes {
            x.person(e, &p.ort, &mut aus, &mut pruefen);
        }
        aus["pruefen"] = pruefen.0.into();
        aus
    }

    fn eintrag(&self, e: &Aufbereitet) -> Value {
        let ort = &e.geschrieben.ort;
        let (band, seite) = fundstelle(&ort.rel);
        let mut pruefen = Pruefen::default();
        pruefen.dazu("datum", pruefgrund(&e.datum));
        let haus = haus(e, &mut pruefen);
        let mut aus = json!({
            "kennung": self.z.eintraege.get(ort),
            "band": band,
            "seite": seite,
            "zeilen": e.geschrieben.zeilen,
            "art": e.geschrieben.art,
            "datum": wert(&e.datum),
            "haus": haus,
            "pruefen": null,
            "ungeklaert": self.z.ungeklaert.get(ort).cloned().unwrap_or_default(),
            "personen": e.personen.iter().map(|p| self.person(e, p)).collect::<Vec<_>>(),
        });
        if let Some(x) = &self.eigenes {
            x.eintrag(e, &mut aus, &mut pruefen);
        }
        aus["pruefen"] = pruefen.0.into();
        aus
    }
}

/// Kennung und Name einer Person der Hausgeschichte, wie sie beim Zuordnen galten.
fn verweis(p: &Hausverweis, b: Option<&Besitzerbestand>) -> Option<(String, String)> {
    let heute = || b?.zu_verweis(p)?.kennung.clone();
    Some((p.kennung.clone().or_else(heute)?, p.name.clone()))
}

fn verweis_json((kennung, name): (String, String)) -> Value {
    json!({"kennung": kennung, "name": name})
}

/// Was Menschen über Nennungen gesagt haben.
struct Antworten<'a> {
    /// Von Hand zusammengefasst oder zugeordnet.
    von_hand: HashSet<&'a PersonOrt>,
    zugeordnet: HashMap<&'a PersonOrt, Vec<&'a Hausverweis>>,
    nicht: HashMap<&'a PersonOrt, Vec<&'a Hausverweis>>,
}

impl<'a> Antworten<'a> {
    fn neu(a: &'a Auftrag) -> Self {
        let da = nennungen(&a.fassung.eintraege);
        let gilt = |g: &&Genannt| {
            da.get(&g.ort)
                .is_some_and(|n| geschrieben(n.1) == g.geschrieben)
        };
        let gemeint = |p: &Hausverweis| gemeinte_hausperson(p, a.besitzer).is_some();
        let mut aus = Antworten {
            von_hand: HashSet::new(),
            zugeordnet: HashMap::new(),
            nicht: HashMap::new(),
        };
        for g in &a.regeln.gruppen {
            match g {
                Gruppenantwort::Zusammen { wer, .. } => {
                    aus.von_hand.extend(wer.iter().filter(gilt).map(|g| &g.ort));
                }
                Gruppenantwort::Zugeordnet { wer, person } if gemeint(person) => {
                    for w in wer.iter().filter(gilt) {
                        aus.von_hand.insert(&w.ort);
                        aus.zugeordnet.entry(&w.ort).or_default().push(person);
                    }
                }
                Gruppenantwort::NichtZugeordnet { wer, person } if gemeint(person) => {
                    for w in wer.iter().filter(gilt) {
                        aus.nicht.entry(&w.ort).or_default().push(person);
                    }
                }
                _ => {}
            }
        }
        aus
    }

    /// Der Verweis, nach dem dieser Mensch zugeordnet ist.
    fn person(&self, m: &Mensch, b: Option<&Besitzerbestand>) -> Option<&'a Hausverweis> {
        m.nennungen
            .iter()
            .filter_map(|n| self.zugeordnet.get(n))
            .flatten()
            .find(|v| gemeinte_hausperson(v, b) == m.hausperson)
            .copied()
    }
}

fn sortiert<'a>(namen: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
    let mut v: Vec<&str> = namen.collect();
    v.sort_unstable();
    v
}

/// `inhalt` der Übergabedatei. `z` muss zur Fassung gehören. Gleicher Stand gibt immer genau
/// dasselbe.
pub fn inhalt(a: &Auftrag, k: &Kennungen, z: &Zuordnung) -> Value {
    let f = a.fassung;
    let dabei = |band: &str| a.umfang.is_none_or(|u| u.iter().any(|b| b == band));
    let antworten = Antworten::neu(a);
    let menschen_von = |f: &'_ super::vergleich::Fall| f.menschen.len() > 1;
    let mut offen = HashMap::new();
    for fall in f.faelle.iter().filter(|f| f.art == FallArt::Vergleichen) {
        for n in fall.menschen.iter().flat_map(|&m| &f.menschen[m].nennungen) {
            *offen.entry(n).or_insert(false) |= menschen_von(fall);
        }
    }
    let ohne_kennung = f
        .menschen
        .iter()
        .filter(|m| {
            let person = antworten.person(m, a.besitzer);
            person.is_some_and(|v| verweis(v, a.besitzer).is_none())
        })
        .flat_map(|m| &m.nennungen)
        .filter(|n| antworten.zugeordnet.contains_key(n))
        .collect();
    let mut eintraege: Vec<&Aufbereitet> = f
        .eintraege
        .iter()
        .filter(|e| dabei(fundstelle(&e.geschrieben.ort.rel).0))
        .collect();
    // Innerhalb der Seite bleibt die Reihenfolge der Abschrift.
    eintraege.sort_by_key(|e| fundstelle(&e.geschrieben.ort.rel));
    let eigene = eintraege.iter().any(|e| braucht_neues_format(a.arten, e));
    let arten = eigene.then(|| beschreibung(a.arten, &eintraege));
    let s = Sammlung {
        z,
        offen,
        ohne_kennung,
        eigenes: eigene.then_some(Eigenes {
            arten: a.arten,
            regeln: a.regeln,
            z,
        }),
    };
    let hier: HashMap<&PersonOrt, &str> = eintraege
        .iter()
        .flat_map(|e| &e.personen)
        .filter_map(|p| Some((&p.ort, z.nennungen.get(&p.ort)?.as_str())))
        .collect();

    let mut baende: BTreeMap<&str, Option<(i32, i32)>> = BTreeMap::new();
    let mut ehepaare = BTreeSet::new();
    let paar = |x: &PersonOrt, y: &PersonOrt| {
        let (x, y) = (*hier.get(x)?, *hier.get(y)?);
        Some([x.min(y), x.max(y)])
    };
    for e in &eintraege {
        let zeit = baende
            .entry(fundstelle(&e.geschrieben.ort.rel).0)
            .or_default();
        if let Some(j) = jahr(e.datum.wert.as_deref()) {
            *zeit = Some(zeit.map_or((j, j), |(v, b)| (v.min(j), b.max(j))));
        }
        let familie = Familie {
            art: &e.geschrieben.art,
            personen: &e.personen,
        };
        ehepaare.extend(
            familie
                .ehepaare()
                .into_iter()
                .filter_map(|(x, y)| paar(x, y)),
        );
    }

    let mut menschen: Vec<(Vec<&str>, Value)> = f
        .menschen
        .iter()
        .filter_map(|m| {
            let da = || m.nennungen.iter().filter_map(|n| Some((n, *hier.get(n)?)));
            let wer = sortiert(da().map(|n| n.1));
            let person = antworten
                .person(m, a.besitzer)
                .and_then(|v| verweis(v, a.besitzer));
            let nicht: BTreeSet<(String, String)> = m
                .nennungen
                .iter()
                .filter_map(|n| antworten.nicht.get(n))
                .flatten()
                .filter_map(|v| verweis(v, a.besitzer))
                .collect();
            if wer.is_empty() || (wer.len() < 2 && person.is_none() && nicht.is_empty()) {
                return None;
            }
            // Bei einer einzelnen Nennung gibt es nichts zu bestätigen.
            let bestaetigt = !m.automatisch || wer.len() < 2;
            let mut aus = json!({
                "nennungen": &wer,
                "bestaetigt": bestaetigt,
                "person": person.map(verweis_json),
                "nicht": nicht.into_iter().map(verweis_json).collect::<Vec<_>>(),
            });
            let von_regeln = da().filter(|n| !antworten.von_hand.contains(n.0));
            let dazu = sortiert(von_regeln.map(|n| n.1));
            if bestaetigt && wer.len() > 1 && !dazu.is_empty() {
                aus["nur_regeln"] = json!(dazu);
            }
            Some((wer, aus))
        })
        .collect();
    menschen.sort_by(|x, y| x.0.cmp(&y.0));

    let orte = nennungen(&f.eintraege);
    let verschieden: BTreeSet<_> = getrennte(a.regeln, &orte)
        .into_iter()
        .filter_map(|(x, y)| paar(x, y))
        .collect();

    let mut inhalt = json!({
        "herkunft": k.herkunft,
        "ziel": a.besitzer.and_then(Besitzerbestand::projekt),
        "titel": a.titel,
        "umfang": a.umfang.map(|u| u.iter().collect::<BTreeSet<_>>()),
        "nicht_gelesen": nicht_gelesen(a, k, &dabei),
        "zaehlungen": a.regeln.zaehlungen.iter()
            .map(|z| json!({"name": z.name, "von": z.von, "bis": z.bis}))
            .collect::<Vec<_>>(),
        "baende": baende.into_iter()
            .map(|(b, zeit)| json!({"band": b, "von": zeit.map(|z| z.0), "bis": zeit.map(|z| z.1)}))
            .collect::<Vec<_>>(),
        "eintraege": eintraege.into_iter().map(|e| s.eintrag(e)).collect::<Vec<_>>(),
        "ehepaare": ehepaare,
        "menschen": menschen.into_iter().map(|m| m.1).collect::<Vec<_>>(),
        "verschieden": verschieden,
    });
    if let Some(arten) = arten {
        inhalt["arten"] = arten.into();
    }
    inhalt
}

/// Nicht lesbare Seiten, und Bänder, aus denen früher etwas übergeben wurde und von denen jetzt
/// gar keine Seite mehr da ist: Vielleicht ist der Ordner nur gerade nicht erreichbar.
fn nicht_gelesen(a: &Auftrag, k: &Kennungen, dabei: &dyn Fn(&str) -> bool) -> Vec<Value> {
    let da: HashSet<&str> = a
        .gelesen
        .iter()
        .chain(a.nicht_gelesen)
        .map(|r| fundstelle(r).0)
        .collect();
    let ganz = k.seiten.keys().map(|r| fundstelle(r).0);
    let ganz = ganz.filter(|b| !da.contains(b)).map(|b| (b, None));
    let einzeln = a.nicht_gelesen.iter().map(|r| {
        let (band, seite) = fundstelle(r);
        (band, Some(seite))
    });
    ganz.chain(einzeln)
        .filter(|(b, _)| dabei(b))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(|(band, seite)| json!({"band": band, "seite": seite}))
        .collect()
}

/// JSON in der einen Schreibweise, über die beide Programme die Prüfsumme bilden.
fn einheitlich(v: &Value, aus: &mut String) {
    match v {
        Value::Array(l) => {
            aus.push('[');
            for (i, v) in l.iter().enumerate() {
                if i > 0 {
                    aus.push(',');
                }
                einheitlich(v, aus);
            }
            aus.push(']');
        }
        Value::Object(o) => {
            // `str` ordnet nach Bytes, in UTF-8 also nach Codepoint.
            let mut felder: Vec<_> = o.iter().collect();
            felder.sort_unstable_by_key(|f| f.0);
            aus.push('{');
            for (i, (k, v)) in felder.into_iter().enumerate() {
                if i > 0 {
                    aus.push(',');
                }
                let _ = write!(aus, "{}:", Value::from(k.as_str()));
                einheitlich(v, aus);
            }
            aus.push('}');
        }
        v => {
            let _ = write!(aus, "{v}");
        }
    }
}

/// SHA-256 über `inhalt`, klein und hexadezimal.
pub fn pruefsumme(inhalt: &Value) -> String {
    let mut t = String::new();
    einheitlich(inhalt, &mut t);
    Sha256::digest(t.as_bytes())
        .iter()
        .fold(String::new(), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        })
}

/// Name der Datei neben der Projektdatei `projektdatei` (ohne Endung).
pub fn dateiname(projektdatei: &str, herkunft: &str) -> String {
    let kurz = herkunft.get(..8).unwrap_or(herkunft);
    format!("{projektdatei}.{kurz}{ENDUNG}")
}

/// Zählt zusammen, was in `inhalt` steht.
pub fn zahlen(inhalt: &Value) -> Zahlen {
    let liste = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let voll = |v: &Value| v["pruefen"].as_array().is_some_and(|p| !p.is_empty());
    let mut aus = Zahlen {
        eigene_arten: !inhalt["arten"].is_null(),
        ..Zahlen::default()
    };
    let mut haeuser: HashMap<(String, String), bool> = HashMap::new();
    for e in liste(&inhalt["eintraege"]) {
        aus.eintraege += 1;
        let personen = liste(&e["personen"]);
        let listen = liste(&e["listen"]);
        aus.personen += personen.len();
        aus.pruefen +=
            usize::from(voll(&e) || personen.iter().any(voll) || listen.iter().any(voll));
        if let Some(h) = e["haus"].as_object() {
            let haus = (h["nummer"].to_string(), h["zaehlung"].to_string());
            let vermutet = h["vermutet"] == true;
            *haeuser.entry(haus).or_insert(true) &= vermutet;
        }
    }
    for m in liste(&inhalt["menschen"]) {
        let n = liste(&m["nennungen"]).len();
        aus.personen -= n.saturating_sub(1);
        aus.mehrfach += usize::from(n > 1);
        aus.zugeordnet += usize::from(!m["person"].is_null());
    }
    aus.haeuser = haeuser.len();
    aus.haeuser_vermutet = haeuser.values().filter(|v| **v).count();
    aus
}

/// `_aufbereitung/uebergabe.json`: was zuletzt übergeben wurde, von welchem Rechner auch immer.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
struct Letzte {
    nummer: u64,
    pruefsumme: String,
    #[serde(flatten)]
    rest: Map<String, Value>,
}

/// Der Kopf einer schon geschriebenen Datei.
#[derive(Deserialize)]
struct Kopf {
    nummer: u64,
    pruefsumme: String,
}

fn neue_kennung() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

/// Kennungen des Projekts mit `stand`; `None`, wenn noch nie übergeben wurde.
pub fn kennungen_laden(
    p: &Projekt,
    frist: Duration,
) -> Result<Option<(Kennungen, String)>, Lesefehler> {
    falls_da(lesen_als(&ordner(p, "kennungen.json"), frist))
}

fn sichern(
    p: &Projekt,
    name: &str,
    wert: &impl Serialize,
    stand: Option<&str>,
    zeit: &str,
) -> Result<bool, UebergabeFehler> {
    let sicherung = ordner(p, "_sicherung");
    match schreiben(&ordner(p, name), &sicherung, wert, stand, zeit) {
        Ok(_) => Ok(true),
        Err(SpeicherFehler::Konflikt { .. }) => Ok(false),
        Err(e) => Err(UebergabeFehler::Speichern(e)),
    }
}

/// Zählt, was in der Übergabedatei stünde, und schreibt nichts. Blockiert.
pub fn vorschau(p: &Projekt, a: &Auftrag, frist: Duration) -> Result<Zahlen, UebergabeFehler> {
    let mut k = kennungen_laden(p, frist)
        .map_err(UebergabeFehler::Lesen)?
        .map_or_else(Kennungen::default, |(k, _)| k);
    // Einträge ohne id bekommen sie erst beim Übergeben.
    let mut fassung = a.fassung.clone();
    let mut fehlt: HashMap<String, Vec<(String, String)>> = HashMap::new();
    for e in &a.fassung.eintraege {
        let o = &e.geschrieben.ort;
        if o.id.starts_with('#') {
            let neu = (o.id.clone(), format!("vorschau{}", o.id));
            fehlt.entry(o.rel.clone()).or_default().push(neu);
        }
    }
    for (rel, ids) in &fehlt {
        fassung.umbenennen(rel, ids);
    }
    let a = Auftrag {
        fassung: &fassung,
        ..*a
    };
    let z = k
        .zuordnen(&fassung, a.nicht_gelesen, &mut neue_kennung)
        .map_err(UebergabeFehler::OhneId)?;
    Ok(zahlen(&inhalt(&a, &k, &z)))
}

/// Speichert, wer die ungeklärte Nennung `alt` heute ist, siehe [`Kennungen::beantworten`].
/// Blockiert.
pub fn nennung_beantworten(
    p: &Projekt,
    ort: &EintragOrt,
    alt: &str,
    heute: Option<&str>,
    frist: Duration,
    zeit: &str,
) -> Result<Kennungen, UebergabeFehler> {
    for _ in 0..4 {
        let Some((mut k, stand)) = kennungen_laden(p, frist).map_err(UebergabeFehler::Lesen)?
        else {
            return Ok(Kennungen::default());
        };
        // Hat schon jemand anders geantwortet, gilt seine Antwort.
        if !k.beantworten(ort, alt, heute) || sichern(p, "kennungen.json", &k, Some(&stand), zeit)?
        {
            return Ok(k);
        }
    }
    Err(UebergabeFehler::Staendig)
}

/// Schreibt die Übergabedatei. Vorher werden neue Kennungen gespeichert; hat ein anderer Rechner
/// inzwischen welche vergeben, gelten seine. `zeit` ist `JJJJMMTT-HHMMSS`. Blockiert.
pub fn uebergeben(
    p: &Projekt,
    a: &Auftrag,
    ziel: &Ziel,
    frist: Duration,
    zeit: &str,
) -> Result<Uebergeben, UebergabeFehler> {
    for _ in 0..4 {
        let (alt, stand) = match kennungen_laden(p, frist).map_err(UebergabeFehler::Lesen)? {
            Some((k, st)) => (k, Some(st)),
            None => (Kennungen::default(), None),
        };
        let mut k = alt.clone();
        let z = k
            .zuordnen(a.fassung, a.nicht_gelesen, &mut neue_kennung)
            .map_err(UebergabeFehler::OhneId)?;
        if k != alt && !sichern(p, "kennungen.json", &k, stand.as_deref(), zeit)? {
            continue;
        }
        let inhalt = inhalt(a, &k, &z);
        let summe = pruefsumme(&inhalt);

        let letzte = lesen_als::<Letzte>(&ordner(p, "uebergabe.json"), frist);
        let (mut l, stand) = match falls_da(letzte).map_err(UebergabeFehler::Lesen)? {
            Some((l, st)) => (l, Some(st)),
            None => (Letzte::default(), None),
        };
        let pfad = match ziel {
            Ziel::Neben(haus) => {
                let name = haus.file_stem().unwrap_or_default().to_string_lossy();
                haus.with_file_name(dateiname(&name, &k.herkunft))
            }
            Ziel::Datei(pfad) => pfad.clone(),
        };
        // Eine unlesbare Datei wird durch die neue ersetzt.
        let dort: Option<Kopf> = lesen(&pfad, frist)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok());
        if l.pruefsumme != summe {
            let bisher = dort.as_ref().map_or(0, |d| d.nummer).max(l.nummer);
            l.nummer = bisher + 1;
            l.pruefsumme = summe.clone();
            if !sichern(p, "uebergabe.json", &l, stand.as_deref(), zeit)? {
                continue;
            }
        }
        let schon = dort.is_some_and(|d| d.nummer == l.nummer && d.pruefsumme == summe);
        let schreiben = !schon || matches!(ziel, Ziel::Datei(_));
        if schreiben {
            let datei = json!({
                "format": if inhalt["arten"].is_null() { FORMAT } else { FORMAT_ARTEN },
                "nummer": l.nummer,
                "erzeugt": zeitpunkt(zeit),
                "pruefsumme": summe,
                "inhalt": inhalt,
            });
            datei_schreiben(&pfad, &formatieren(&datei)).map_err(UebergabeFehler::Datei)?;
        }
        return Ok(Uebergeben {
            pfad,
            geschrieben: schreiben,
            kennungen: k,
        });
    }
    Err(UebergabeFehler::Staendig)
}

/// „20270110-140500“ → „2027-01-10T14:05:00“
fn zeitpunkt(zeit: &str) -> String {
    let t = |von: usize, bis: usize| zeit.get(von..bis).unwrap_or("00");
    format!(
        "{}-{}-{}T{}:{}:{}",
        t(0, 4),
        t(4, 6),
        t(6, 8),
        t(9, 11),
        t(11, 13),
        t(13, 15)
    )
}

/// Erst nach `~<Name>`, dann umbenennen: Die Hausgeschichte sieht nie eine halbe Datei.
fn datei_schreiben(pfad: &Path, text: &str) -> std::io::Result<()> {
    let name = pfad
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| n.ends_with(ENDUNG))
        .ok_or_else(|| {
            std::io::Error::other(trf!(
                "Der Name muss auf „{ENDUNG}“ enden",
                "The name must end in “{ENDUNG}”"
            ))
        })?;
    let neben = pfad.with_file_name(format!("~{name}"));
    let r = std::fs::write(&neben, text).and_then(|()| {
        umbenennen_wiederholt(
            &neben,
            pfad,
            &mut |von, nach| std::fs::rename(von, nach),
            &mut std::thread::sleep,
        )
    });
    if r.is_err() {
        let _ = std::fs::remove_file(&neben);
    }
    r.map_err(sperre_benennen)
}

#[derive(Debug)]
pub enum UebergabeFehler {
    OhneId(OhneId),
    Lesen(Lesefehler),
    Speichern(SpeicherFehler),
    Datei(std::io::Error),
    /// Die Kennungen werden gerade ständig von anderswo geändert.
    Staendig,
}

impl std::fmt::Display for UebergabeFehler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            UebergabeFehler::OhneId(o) => f.write_str(&trf!(
                "Ein Eintrag auf {} hat noch keine Kennung.",
                "An entry on {} has no identifier yet.",
                o.0.rel
            )),
            UebergabeFehler::Lesen(e) => e.fmt(f),
            UebergabeFehler::Speichern(e) => e.fmt(f),
            UebergabeFehler::Datei(e) => f.write_str(&trf!(
                "Die Datei ist nicht geschrieben: {e}",
                "The file has not been written: {e}"
            )),
            UebergabeFehler::Staendig => f.write_str(tr!(
                "Die Kennungen werden gerade ständig von anderswo geändert.",
                "The identifiers are constantly being changed from elsewhere."
            )),
        }
    }
}
