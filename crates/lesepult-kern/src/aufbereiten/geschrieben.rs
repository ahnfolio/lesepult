//! Was in den Einträgen geschrieben steht: unsicher, ungelesene Kurzschrift oder aus der Zeile
//! darüber eingesetzt. Gedeutet wird hier nichts.

use super::antworten::GemeintFeld;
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
    /// Was im Feld steht, wenn nur ein Teil wiederholt ist: „〃 Gg.“
    pub zeichen: Option<String>,
    /// Bei [`Herkunft::Abweichend`]: was im Eintrag davor steht, ungekürzt wie dort.
    pub vorschlag: Option<String>,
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
    /// Wie im Eintrag; nur ein Wiederholungszeichen ist schon aufgelöst.
    pub datum: Angabe,
    pub hausnummer: Angabe,
    pub nummer_art: NummerArt,
    pub personen: Vec<GeschriebenePerson>,
}

const ARTEN: [&str; 5] = ["Taufe", "Tod", "Trauung", "Konfirmation", "Jahrtag"];

static WIEDERHOLUNG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)〃|\b(?:dto|ditto|dito|detto|ders)\b").unwrap());

/// Ein Wort, das nur wiederholt, auch als getippte Gänsefüßchen: `"`, `„`, `,,`, `-"-`.
static ZEICHEN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)^(?:[-–—]?(?:[〃"„“”‟″«»]|,,|''|‚‚|‘‘|’’|´´|``)+[-–—]?[.,]?|(?:dto|ditto|dito|detto|ders)[.,]?)$"#,
    )
    .unwrap()
});

/// Steht dort nichts als Wiederholungszeichen?
pub(super) fn ist_wiederholung(wert: &str) -> bool {
    !wert.trim().is_empty() && wert.split_whitespace().all(|w| ZEICHEN.is_match(w))
}

/// Ist mindestens ein Wort ein Wiederholungszeichen?
pub fn mit_wiederholung(wert: &str) -> bool {
    wert.split_whitespace().any(|w| ZEICHEN.is_match(w))
}

/// Setzt für jedes Wiederholungszeichen das Wort an derselben Stelle von `oben` ein. Nur wenn
/// beide gleich viele Wörter haben, ist klar, welches gemeint ist.
fn einsetzen(wert: &str, oben: &str) -> Option<String> {
    if ist_wiederholung(wert) {
        return Some(oben.to_owned());
    }
    let (w, o): (Vec<&str>, Vec<&str>) = (
        wert.split_whitespace().collect(),
        oben.split_whitespace().collect(),
    );
    let paare = w.iter().zip(&o);
    (w.len() == o.len()).then(|| {
        paare
            .map(|(w, o)| if ZEICHEN.is_match(w) { *o } else { *w })
            .collect::<Vec<_>>()
            .join(" ")
    })
}

/// Dasselbe Feld im Eintrag davor.
#[derive(Clone, Copy)]
struct Oben<'a> {
    angabe: &'a Angabe,
    /// Auf der Seite davor oder bei jemandem mit anderer Rolle: Das gilt nicht von selbst.
    nur_vorschlag: bool,
}

/// Löst einen Feldwert auf, in dem ein Wiederholungszeichen steht.
fn aufloesen(text: &str, unsicher: bool, namenshilfe: bool, oben: Option<Oben>) -> Angabe {
    let ganz = ist_wiederholung(text);
    let da = oben.and_then(|o| {
        let a = o.angabe;
        let wert = if a.text.is_empty() {
            a.vorschlag.as_deref()?
        } else {
            &a.text
        };
        Some((einsetzen(text, wert)?, o))
    });
    match da {
        Some((voll, o)) if !o.nur_vorschlag && !o.angabe.text.is_empty() => Angabe {
            text: voll,
            unsicher: unsicher || o.angabe.unsicher,
            namenshilfe: namenshilfe || o.angabe.namenshilfe,
            herkunft: Herkunft::AusZeileDarueber,
            zeichen: (!ganz).then(|| text.to_owned()),
            vorschlag: None,
        },
        da => Angabe {
            text: if ganz { String::new() } else { text.to_owned() },
            unsicher,
            herkunft: Herkunft::Abweichend,
            vorschlag: da.map(|(voll, _)| voll),
            ..Angabe::default()
        },
    }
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
        self.wiederholung |=
            WIEDERHOLUNG.is_match(&ohne) || mit_wiederholung(&ohne_auszeichnung(&ohne));
        self.lang.push_str(&klein(&ohne));
        self.lang.push(' ');
        self.teile.extend(zerlegen(&ohne));
    }

    /// Der Feldwert `roh`; `oben` ist dasselbe Feld im Eintrag davor.
    fn angabe(&self, roh: Option<&str>, oben: Option<Oben>) -> Angabe {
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
        if mit_wiederholung(&text) {
            return aufloesen(&text, unsicher, namenshilfe, oben);
        }
        let geschrieben = Angabe {
            text,
            unsicher,
            namenshilfe,
            ..Angabe::default()
        };
        if !self.wiederholung || klein.is_empty() || steht_in(&self.lang, &klein) {
            return geschrieben;
        }
        // Der Wert ist schon eingesetzt: Stimmt er mit dem Eintrag davor überein?
        match oben.map(|o| o.angabe).filter(|d| !d.text.is_empty()) {
            Some(d) if d.text == geschrieben.text => Angabe {
                unsicher: unsicher || d.unsicher,
                namenshilfe: namenshilfe || d.namenshilfe,
                herkunft: Herkunft::AusZeileDarueber,
                ..geschrieben
            },
            d => Angabe {
                herkunft: Herkunft::Abweichend,
                vorschlag: d.map(|d| d.text.clone()),
                ..geschrieben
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

/// Der Eintrag davor, für Wiederholungszeichen.
struct Davor {
    /// Wo dort selbst ein Zeichen offen war, steht die Antwort darauf.
    eintrag: GeschriebenerEintrag,
    andere_seite: bool,
}

fn eintrag_lesen(
    s: &Seite,
    e: &EintragAnsicht,
    ort: EintragOrt,
    davor: Option<&Davor>,
) -> GeschriebenerEintrag {
    let z = Zeilen::neu(s, &e.zeilen);
    let andere_seite = davor.is_some_and(|d| d.andere_seite);
    let davor = davor.map(|d| &d.eintrag);
    let oben = |angabe| Oben {
        angabe,
        nur_vorschlag: andere_seite,
    };
    let hausnummer = z.angabe(e.hausnummer.as_deref(), davor.map(|d| oben(&d.hausnummer)));
    // Das Datum steht im Eintrag in fester Form, der Vergleich mit der Zeile sagt nichts.
    let datum = e.datum.as_deref().unwrap_or("").trim();
    let datum = if ist_wiederholung(datum) {
        aufloesen(datum, false, false, davor.map(|d| oben(&d.datum)))
    } else {
        Angabe {
            text: datum.to_owned(),
            ..Angabe::default()
        }
    };
    let personen = e
        .personen
        .iter()
        .enumerate()
        .map(|(platz, p)| {
            let wert = |k: &str| p.get(k).and_then(Value::as_str);
            let rolle = wert("rolle").unwrap_or("");
            let gleich = davor.and_then(|d| d.personen.iter().find(|o| o.ort.rolle == rolle));
            let andere = || davor.and_then(|d| d.personen.get(platz));
            let person = gleich.or_else(andere);
            let lesen = |k: &str, feld: fn(&GeschriebenePerson) -> &Angabe| {
                let oben = person.map(|o| Oben {
                    angabe: feld(o),
                    nur_vorschlag: andere_seite || gleich.is_none(),
                });
                z.angabe(wert(k), oben)
            };
            GeschriebenePerson {
                ort: PersonOrt {
                    eintrag: ort.clone(),
                    platz,
                    rolle: rolle.into(),
                },
                bezeichnung: lesen("bezeichnung", |o| &o.bezeichnung),
                vorname: lesen("vorname", |o| &o.vorname),
                name: lesen("name", |o| &o.name),
                beruf: lesen("beruf", |o| &o.beruf),
                stand: lesen("stand", |o| &o.stand),
                herkunft: lesen("herkunft", |o| &o.herkunft),
            }
        })
        .collect();
    GeschriebenerEintrag {
        nummer_art: z.nummer_art(&hausnummer.text),
        ort,
        art: e.art.clone(),
        zeilen: e.zeilen.clone(),
        datum,
        hausnummer,
        personen,
    }
}

/// Was jemand zu einem Feld gesagt hat; ohne Person ein Feld des Eintrags.
pub type AntwortZu<'a> =
    &'a dyn Fn(&EintragOrt, Option<(usize, &str)>, GemeintFeld) -> Option<String>;

/// Ein Zeichen, zu dem es eine Antwort gibt, wiederholt für die Zeilen darunter diese Antwort.
fn antworten_einsetzen(e: &mut GeschriebenerEintrag, antwort: AntwortZu) {
    let ort = e.ort.clone();
    let setzen = |a: &mut Angabe, person: Option<(usize, &str)>, feld| {
        if a.herkunft != Herkunft::Abweichend || !a.text.is_empty() {
            return;
        }
        if let Some(wert) = antwort(&ort, person, feld).filter(|w| !w.is_empty()) {
            a.text = wert;
        }
    };
    setzen(&mut e.datum, None, GemeintFeld::Datum);
    setzen(&mut e.hausnummer, None, GemeintFeld::Hausnummer);
    for p in &mut e.personen {
        let wer = Some((p.ort.platz, p.ort.rolle.as_str()));
        setzen(&mut p.vorname, wer, GemeintFeld::Vorname);
        setzen(&mut p.name, wer, GemeintFeld::Name);
        setzen(&mut p.beruf, wer, GemeintFeld::Beruf);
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
    eintraege_lesen_mit(bestand, aufnahme, &|_, _, _| None)
}

/// Wie [`eintraege_lesen`]. Hat jemand gesagt, was ein Wiederholungszeichen meint, gilt das auch
/// für die Zeichen darunter.
pub fn eintraege_lesen_mit(
    bestand: &BTreeMap<String, Seite>,
    aufnahme: &dyn Fn(&EintragOrt) -> Option<bool>,
    antwort: AntwortZu,
) -> Vec<GeschriebenerEintrag> {
    let ordner = |rel: &str| rel.rsplit_once('/').map_or("", |(o, _)| o).to_owned();
    let mut aus = Vec::new();
    let mut davor: Option<Davor> = None;
    let mut letzter_ordner = None;
    for (rel, s) in bestand {
        let o = Some(ordner(rel));
        if o != letzter_ordner {
            davor = None;
            letzter_ordner = o;
        }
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
            let neu = eintrag_lesen(s, &e, ort, davor.as_ref());
            let mut eintrag = neu.clone();
            antworten_einsetzen(&mut eintrag, antwort);
            davor = Some(Davor {
                eintrag,
                andere_seite: false,
            });
            seite.push(neu);
        }
        // Eine Seite ohne Einträge unterbricht: Was davor stand, ist nicht die Zeile darüber.
        davor = davor.filter(|_| !seite.is_empty()).map(|d| Davor {
            andere_seite: true,
            ..d
        });
        seite.retain(|e| aufnahme(&e.ort).unwrap_or_else(|| von_selbst_dabei(e)));
        aus.append(&mut seite);
    }
    aus
}
