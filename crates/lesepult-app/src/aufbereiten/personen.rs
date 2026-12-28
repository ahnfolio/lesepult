//! Ansicht „Personen“, nur Daten: die Karten links, der Vergleich rechts und was eine Antwort in
//! `gruppen` ändert. Keine Oberfläche; die steht in `personen_ansicht.rs`.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use lesepult_kern::aufbereiten::PersonOrt;
use lesepult_kern::aufbereiten::besitzer::Besitzerbestand;
use lesepult_kern::aufbereiten::erschliessen::beruf_gleich;
use lesepult_kern::aufbereiten::fassung::{Aufbereitet, AufbereitetePerson, Fassung};
use lesepult_kern::aufbereiten::hauspersonen::Hausperson;
use lesepult_kern::aufbereiten::namen::{Namensvergleich, personen_vergleichen};
use lesepult_kern::aufbereiten::personen::{Mensch, gemeinte_hausperson, geschrieben, ist_frau};
use lesepult_kern::aufbereiten::regelwerk::{
    Auswahlregel, Bedingung, Genannt, Gruppenantwort, Hausverweis, Regelliste, Regelwerk,
    Vorauswahl,
};
use lesepult_kern::aufbereiten::vergleich::{Angaben, FallArt, angaben};

use super::anzeige;
use super::fragen::{Stelle, datum_lang, zahlwort};
use super::regeln::{RegelNachricht, Regelfenster, Seite};
use super::{Ansicht, Umfang};

/// Mehr Jahre dazwischen passen nicht zu einer Person (wie im Kern).
const GENERATION: i32 = 25;
/// So viele Treffer zeigt „Selbst zusammenführen“ höchstens.
pub(super) const TREFFER_MAX: usize = 60;
/// Reihenfolge der Abschnitte links.
pub(super) const ARTEN: [FallArt; 3] = [
    FallArt::Vergleichen,
    FallArt::Erledigt,
    FallArt::Verschieden,
];

#[derive(Debug, Clone)]
pub enum PersonenNachricht {
    /// Fall mit diesem Schlüssel.
    Waehlen(String),
    Haken {
        nr: usize,
        an: bool,
    },
    /// Gemeinsamer Name: Vorname, Familienname.
    Name(String, String),
    /// Felder für einen eigenen gemeinsamen Namen.
    NameAnders,
    NameEingabe(String, String),
    Dieselbe,
    /// Alle Spalten der Abschrift, ohne Häkchen.
    DochDieselbe,
    AlleVerschieden,
    WeissNicht,
    /// „Ist das dieser Mann?“ zur Spalte `nr`.
    Haus {
        nr: usize,
        id: i64,
        ja: bool,
    },
    AndersVerteilen,
    SelbstBeginnen,
    Suchen(String),
    SelbstHaken {
        wer: PersonOrt,
        an: bool,
    },
    SelbstVergleichen,
    ListeGescrollt {
        ab: f32,
        hoehe: f32,
    },
    /// Fenster „Regeln für die Vorauswahl“.
    Regeln(RegelNachricht),
}

/// Ein Fall in der Liste links.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Karte {
    pub schluessel: String,
    pub art: FallArt,
    pub titel: String,
    pub unter: String,
    /// Einer Person der Hausgeschichte zugeordnet.
    pub haus: bool,
    /// Seiten, auf denen die Personen genannt sind.
    pub seiten: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wer {
    Nennungen(Vec<Genannt>),
    Haus(Hausverweis),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zeichen {
    Passt,
    Warnung,
    Ohne,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Feld {
    pub wert: String,
    pub zeichen: Zeichen,
    /// Kleiner Satz darunter.
    pub dazu: String,
}

/// Eine Person der Hausgeschichte, nach der bei „Gleicher Name“ gefragt wird.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hauskarte {
    pub id: i64,
    pub titel: String,
    pub zeilen: Vec<String>,
    pub zugeordnet: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spalte {
    pub wer: Wer,
    pub an: bool,
    /// Vorab angehakt nach dieser Regel; entschieden hat das noch niemand.
    pub vorschlag: Option<String>,
    /// Jemand hat das Häkchen selbst gesetzt oder entfernt; neue Regeln ändern es nicht.
    pub von_hand: bool,
    pub titel: String,
    pub unter: String,
    /// „Johann Muster, Müller“
    pub person: String,
    /// Vorname und Familienname, wie sie gemeint sind.
    pub namen: Vec<(String, String)>,
    pub geschrieben: Vec<String>,
    pub stelle: Option<Stelle>,
    /// Quellen der Hausgeschichte.
    pub quellen: Vec<String>,
    /// Je Zeile von [`Vergleich::felder`].
    pub felder: Vec<Feld>,
    pub haus: Vec<Hauskarte>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vergleich {
    pub art: FallArt,
    /// Verschiedene nebeneinander, ohne Häkchen.
    pub nebeneinander: bool,
    pub frage: String,
    /// Was die Verschiedenen unterscheidet, je Satz.
    pub hinweis: Vec<String>,
    /// Deutsch; gezeigt wird [`anzeige::feld`].
    pub felder: Vec<&'static str>,
    pub spalten: Vec<Spalte>,
    /// So viele Personen der Abschrift heißen so.
    haeufigkeit: BTreeMap<(String, String), usize>,
    /// Schon gewählter gemeinsamer Name.
    suchname: Option<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Treffer {
    /// Erste Nennung.
    pub wer: PersonOrt,
    pub titel: String,
    pub unter: String,
    pub an: bool,
}

/// „Selbst zusammenführen“.
#[derive(Debug, Clone, Default)]
pub struct Selbst {
    pub suche: String,
    gewaehlt: Vec<PersonOrt>,
    pub(super) treffer: Vec<Treffer>,
    /// Ausgesucht; jetzt wird verglichen.
    verglichen: bool,
}

/// Zustand der Ansicht.
#[derive(Debug, Default)]
pub struct Personen {
    pub(super) ansicht: Ansicht,
    pub(super) karten: Vec<Karte>,
    pub(super) gewaehlt: Option<String>,
    /// Abschnitt und Stelle der letzten Wahl, falls es den Fall nicht mehr gibt.
    platz: Option<(FallArt, usize)>,
    /// Jede Nennung für sich.
    einzeln: bool,
    pub(super) vergleich: Option<Vergleich>,
    pub(super) name: Option<(String, String)>,
    pub(super) name_feld: bool,
    pub(super) selbst: Option<Selbst>,
    pub(super) regeln: Option<Regelfenster>,
    pub(super) liste_ab: f32,
    pub(super) liste_hoehe: f32,
}

type Nennung<'a> = (&'a Aufbereitet, &'a AufbereitetePerson);
type Verzeichnis<'a> = HashMap<&'a PersonOrt, Nennung<'a>>;

fn verzeichnis(f: &Fassung) -> Verzeichnis<'_> {
    f.eintraege
        .iter()
        .flat_map(|e| e.personen.iter().map(move |p| (&p.ort, (e, p))))
        .collect()
}

fn nennungen<'a>(v: &Verzeichnis<'a>, m: &Mensch) -> Vec<Nennung<'a>> {
    m.nennungen
        .iter()
        .filter_map(|o| v.get(o).copied())
        .collect()
}

fn gemeinter_name(p: &AufbereitetePerson) -> Option<(String, String)> {
    Some((p.vorname.wert.clone()?, p.name.wert.clone()?))
}

fn zusammen((vor, nach): &(String, String)) -> String {
    format!("{vor} {nach}").trim().to_owned()
}

fn gewaehlter_name(m: &Mensch, n: &[Nennung]) -> Option<(String, String)> {
    let gemeint = || n.iter().find_map(|(_, p)| gemeinter_name(p));
    m.suchname.clone().or_else(gemeint)
}

fn name_von(m: &Mensch, n: &[Nennung]) -> String {
    gewaehlter_name(m, n).map_or_else(|| tr!("Ohne Namen", "No name").into(), |n| zusammen(&n))
}

fn einmal<T: PartialEq>(werte: impl IntoIterator<Item = T>) -> Vec<T> {
    let mut aus = Vec::new();
    for w in werte {
        if !aus.contains(&w) {
            aus.push(w);
        }
    }
    aus
}

fn zeitraum(jahre: impl IntoIterator<Item = i32>) -> Option<(i32, i32)> {
    jahre.into_iter().fold(None, |z, j| match z {
        None => Some((j, j)),
        Some((a, b)) => Some((a.min(j), b.max(j))),
    })
}

fn zeit_text((von, bis): (i32, i32)) -> String {
    if von == bis {
        von.to_string()
    } else {
        format!("{von}–{bis}")
    }
}

/// „Vater in 2 Taufen“, „in 3 Einträgen“
fn wo_genannt(n: &[Nennung]) -> String {
    let rollen = einmal(n.iter().map(|(_, p)| p.geschrieben.rolle_name.as_str()));
    let arten = einmal(n.iter().map(|(e, _)| e.geschrieben.art.as_str()));
    let viele = n.len() != 1;
    let art = match (arten.as_slice(), viele) {
        (["Taufe"], false) => tr!("Taufe", "baptism"),
        (["Taufe"], true) => tr!("Taufen", "baptisms"),
        (["Trauung"], false) => tr!("Trauung", "marriage"),
        (["Trauung"], true) => tr!("Trauungen", "marriages"),
        (["Tod"], false) => tr!("Sterbeeintrag", "death entry"),
        (["Tod"], true) => tr!("Sterbeeinträgen", "death entries"),
        (_, false) => tr!("Eintrag", "entry"),
        (_, true) => tr!("Einträgen", "entries"),
    };
    match rollen.as_slice() {
        [r] => format!("{} in {} {art}", anzeige::rolle(r), n.len()),
        _ => trf!("in {} {art}", "in {} {art}", n.len()),
    }
}

fn jahre<'a>(n: &'a [Nennung<'a>]) -> impl Iterator<Item = i32> + 'a {
    n.iter().filter_map(|(e, p)| angaben(e, p).jahr)
}

/// „Müller in Haus 87“
fn kennzeichen(n: &[Nennung]) -> String {
    let a: Vec<Angaben> = n.iter().map(|(e, p)| angaben(e, p)).collect();
    let beruf = a.iter().find_map(|a| a.beruf.clone());
    let haus = a.iter().find_map(|a| a.haus.clone()).map(|h| h.0);
    match (beruf, haus) {
        (Some(b), Some(h)) => trf!("{b} in Haus {h}", "{b} in house {h}"),
        (Some(b), None) => b,
        (None, Some(h)) => trf!("Haus {h}", "House {h}"),
        (None, None) => zeitraum(jahre(n)).map_or_else(|| wo_genannt(n), zeit_text),
    }
}

/// Die Karten links, im Hintergrund errechnet. Was zu vergleichen ist, bleibt in der Reihenfolge
/// der Fälle; alles andere sucht man nach dem Familiennamen.
pub(super) fn karten(f: &Fassung) -> Vec<Karte> {
    let v = verzeichnis(f);
    let mut karten: Vec<((String, String), Karte)> = f
        .faelle
        .iter()
        .map(|fall| {
            let menschen: Vec<(&Mensch, Vec<Nennung>)> = fall
                .menschen
                .iter()
                .map(|&m| (&f.menschen[m], nennungen(&v, &f.menschen[m])))
                .collect();
            let alle: Vec<Nennung> = menschen.iter().flat_map(|m| m.1.clone()).collect();
            let name = menschen
                .first()
                .map_or(String::new(), |(m, n)| name_von(m, n));
            let mehrere = menschen.len() > 1;
            let (titel, unter) = if fall.art == FallArt::Vergleichen {
                let haus: BTreeSet<i64> = menschen
                    .iter()
                    .flat_map(|(m, _)| m.moeglich.iter().copied().chain(m.hausperson))
                    .collect();
                let dazu = match haus.len() {
                    0 => fall.gruende.first().map(|g| anzeige::grund_text(g)),
                    1 => Some(
                        tr!("1 Person der Hausgeschichte", "1 person in Hausgeschichte").into(),
                    ),
                    n => Some(trf!(
                        "{n} Personen der Hausgeschichte",
                        "{n} persons in Hausgeschichte"
                    )),
                };
                let unter = [Some(wo_genannt(&alle)), dazu];
                (
                    name,
                    unter.into_iter().flatten().collect::<Vec<_>>().join(", "),
                )
            } else if mehrere {
                let je: Vec<String> = menschen.iter().map(|(_, n)| kennzeichen(n)).collect();
                (
                    trf!("{name}, {} Personen", "{name}, {} persons", menschen.len()),
                    je.join(", "),
                )
            } else {
                let tot = alle
                    .iter()
                    .find(|(e, p)| {
                        e.geschrieben.art == "Tod"
                            && p.geschrieben.rolle.to_lowercase().contains("verstorb")
                    })
                    .and_then(|(e, p)| angaben(e, p).jahr)
                    .map(|j| trf!("gestorben {j}", "died {j}"));
                let wann = tot.or_else(|| zeitraum(jahre(&alle)).map(zeit_text));
                let unter = [Some(wo_genannt(&alle)), wann];
                (
                    name,
                    unter.into_iter().flatten().collect::<Vec<_>>().join(", "),
                )
            };
            let sortiert = menschen
                .first()
                .filter(|_| fall.art != FallArt::Vergleichen)
                .and_then(|(m, n)| gewaehlter_name(m, n))
                .map(|(vor, nach)| (nach.to_lowercase(), vor.to_lowercase()));
            let karte = Karte {
                schluessel: fall.schluessel.clone(),
                art: fall.art,
                titel,
                unter,
                haus: menschen.iter().any(|(m, _)| m.hausperson.is_some()),
                seiten: alle
                    .iter()
                    .map(|(e, _)| e.geschrieben.ort.rel.clone())
                    .collect(),
            };
            (sortiert.unwrap_or_default(), karte)
        })
        .collect();
    karten.sort_by(|a, b| a.0.cmp(&b.0));
    karten.into_iter().map(|k| k.1).collect()
}

// ---------- Vergleich ----------

/// Alles Vergleichbare einer Spalte.
#[derive(Debug, Default)]
struct Merkmale {
    haus: bool,
    haeuser: Vec<(String, String)>,
    berufe: Vec<String>,
    partner: Vec<(String, Option<String>)>,
    zeit: Option<(i32, i32)>,
    kinder: Vec<String>,
    /// „1808“ je Kind, für „passt zur Taufe 1808“.
    kinder_jahre: Vec<(String, i32)>,
}

/// Trifft es auf ein Paar zu? `None`, wenn eine Seite nichts sagt.
fn eines<T>(a: &[T], b: &[T], gleich: impl Fn(&T, &T) -> bool) -> Option<bool> {
    (!a.is_empty() && !b.is_empty()).then(|| a.iter().any(|x| b.iter().any(|y| gleich(x, y))))
}

fn luecke(a: (i32, i32), b: (i32, i32)) -> i32 {
    (a.0 - b.1).max(b.0 - a.1).max(0)
}

fn haus_passt(a: &Merkmale, b: &Merkmale) -> Option<bool> {
    eines(&a.haeuser, &b.haeuser, |x, y| {
        x.0 == y.0 && (x.1 == y.1 || x.1.is_empty() || y.1.is_empty())
    })
}

fn partner_passt(a: &Merkmale, b: &Merkmale) -> Option<bool> {
    eines(&a.partner, &b.partner, |x, y| {
        x.0 == y.0 && x.1.as_ref().zip(y.1.as_ref()).is_none_or(|(x, y)| x == y)
    })
}

fn zeit_passt(a: &Merkmale, b: &Merkmale) -> Option<bool> {
    Some(luecke(a.zeit?, b.zeit?) <= GENERATION)
}

/// Trifft die Regel auf jemanden zu, wenn `mit` schon angehakt ist?
fn regel_trifft(r: &Auswahlregel, m: &Merkmale, mit: &[&Merkmale], regeln: &Regelwerk) -> bool {
    if mit.is_empty() {
        return false;
    }
    let urteile = |passt: &dyn Fn(&Merkmale) -> Option<bool>| -> Vec<bool> {
        mit.iter().filter_map(|x| passt(x)).collect()
    };
    // Widerspricht einer, zählt das.
    let alle = |u: Vec<bool>| (!u.is_empty()).then(|| u.iter().all(|x| *x));
    // Wer umgezogen ist, wird in mehreren Häusern genannt: Da genügt eins.
    let u = urteile(&|x| haus_passt(m, x));
    let haus = (!u.is_empty()).then(|| u.contains(&true));
    let beruf = alle(urteile(&|x| {
        eines(&m.berufe, &x.berufe, |a, b| beruf_gleich(a, b, regeln))
    }));
    let partner = alle(urteile(&|x| partner_passt(m, x)));
    let jahre = i32::try_from(r.jahre).unwrap_or(i32::MAX);
    let zeit = alle(urteile(&|x| Some(luecke(m.zeit?, x.zeit?) <= jahre)));
    // Zwei Taufen nennen zwei Kinder: Das ist kein Widerspruch.
    let kind = alle(urteile(&|x| {
        eines(&m.kinder, &x.kinder, |a, b| a == b).filter(|p| *p)
    }));
    let gut = |b: Bedingung, u: Option<bool>| match b {
        Bedingung::Passt => u == Some(true),
        Bedingung::KeinWiderspruch => u != Some(false),
        Bedingung::Egal => true,
    };
    let passend = [haus, beruf, partner, kind]
        .into_iter()
        .filter(|u| *u == Some(true));
    gut(r.haus, haus)
        && gut(r.beruf, beruf)
        && gut(r.partner, partner)
        && zeit != Some(false)
        && gut(r.kind, kind)
        && passend.count() as u32 >= r.mindestens
}

/// Treffen genug Regeln zu? Dann der Name der ersten.
fn vorab(l: &Regelliste, m: &Merkmale, mit: &[&Merkmale], regeln: &Regelwerk) -> Option<String> {
    let an: Vec<&Auswahlregel> = l.regeln.iter().filter(|r| r.an).collect();
    let noetig = (l.zutreffen as usize).clamp(1, an.len().max(1));
    let trifft: Vec<_> = an
        .into_iter()
        .filter(|r| regel_trifft(r, m, mit, regeln))
        .collect();
    (trifft.len() >= noetig).then(|| trifft[0].name.clone())
}

/// Welche Spalten der Abschrift gehören vorab zusammen? Verglichen wird mit der ersten.
fn abschrift_vorab(spalten: &[(&Wer, &Merkmale)], l: &Regelliste, regeln: &Regelwerk) -> Vec<bool> {
    let mut an: Vec<bool> = Vec::new();
    for (i, (wer, m)) in spalten.iter().enumerate() {
        let bisher: Vec<_> = (spalten.iter().zip(&an)).filter(|x| *x.1).collect();
        let mit: Vec<&Merkmale> = bisher.iter().map(|x| x.0.1).collect();
        let passt = i == 0
            || (vorab(l, m, &mit, regeln).is_some()
                && !bisher.iter().any(|x| getrennt(wer, x.0.0, regeln)));
        an.push(passt);
    }
    an
}

/// Die eine Person der Hausgeschichte, die passt, und die Regel dazu. Kommen zwei infrage,
/// entscheidet nur der Mensch.
fn haus_vorab<'a, T>(
    haus: impl Iterator<Item = (T, &'a Merkmale)>,
    mit: &[&Merkmale],
    l: &Regelliste,
    regeln: &Regelwerk,
) -> Option<(T, String)> {
    let mut passende = haus.filter_map(|(x, m)| Some((x, vorab(l, m, mit, regeln)?)));
    let eine = passende.next()?;
    passende.next().is_none().then_some(eine)
}

/// Ein offener Vergleich, an dem Regeln ausprobiert werden.
#[derive(Debug)]
pub struct Probe {
    abschrift: Vec<(Wer, Merkmale)>,
    haus: Vec<Merkmale>,
}

impl Probe {
    fn spalten(&self) -> Vec<(&Wer, &Merkmale)> {
        self.abschrift.iter().map(|(w, m)| (w, m)).collect()
    }

    fn angehakt(&self, vw: &Vorauswahl, regeln: &Regelwerk) -> Vec<&Merkmale> {
        let an = abschrift_vorab(&self.spalten(), &vw.abschrift, regeln);
        let alle = self.abschrift.iter().zip(an);
        alle.filter(|x| x.1).map(|x| &x.0.1).collect()
    }

    /// Trifft die eine Regel hier auf jemanden zu?
    pub(super) fn trifft(
        &self,
        seite: Seite,
        r: &Auswahlregel,
        vw: &Vorauswahl,
        regeln: &Regelwerk,
    ) -> bool {
        match seite {
            Seite::Hausgeschichte => {
                let mit = self.angehakt(vw, regeln);
                self.haus.iter().any(|m| regel_trifft(r, m, &mit, regeln))
            }
            Seite::Abschrift => (1..self.abschrift.len()).any(|i| {
                let mit: Vec<&Merkmale> = self.abschrift[..i].iter().map(|x| &x.1).collect();
                regel_trifft(r, &self.abschrift[i].1, &mit, regeln)
            }),
        }
    }

    /// Ist damit eine Person der Hausgeschichte vorab angehakt?
    pub(super) fn vorgeschlagen(&self, vw: &Vorauswahl, regeln: &Regelwerk) -> bool {
        let mit = self.angehakt(vw, regeln);
        let haus = self.haus.iter().map(|m| ((), m));
        haus_vorab(haus, &mit, &vw.hausgeschichte, regeln).is_some()
    }
}

/// Alle Vergleiche, die noch zu beantworten sind.
pub(super) fn proben(q: &Quelle) -> Vec<Probe> {
    let v = verzeichnis(q.fassung);
    let offen = q.fassung.faelle.iter();
    offen
        .filter(|f| f.art == FallArt::Vergleichen)
        .map(|f| {
            let menschen = || f.menschen.iter().map(|&m| &q.fassung.menschen[m]);
            let abschrift = menschen()
                .filter_map(|m| spalte_nennungen(&nennungen(&v, m)))
                .map(|(s, m)| (s.wer, m))
                .collect();
            let ids = einmal(menschen().flat_map(|m| m.moeglich.iter().copied()));
            let haus = ids
                .into_iter()
                .filter_map(|id| Some(spalte_haus(q.haus?, id)?.1))
                .collect();
            Probe { abschrift, haus }
        })
        .collect()
}

fn zeichen(i: usize, n: usize, passt: impl Fn(usize) -> Option<bool>) -> Zeichen {
    let urteile = (0..n).filter(|j| *j != i).filter_map(passt);
    let (ja, nein) = urteile.fold((0, 0), |(j, n), p| if p { (j + 1, n) } else { (j, n + 1) });
    match (ja, nein) {
        (0, 0) => Zeichen::Ohne,
        _ if nein > ja => Zeichen::Warnung,
        _ => Zeichen::Passt,
    }
}

fn kinder_text(k: &[String]) -> String {
    match k {
        [] => String::new(),
        [eins] => trf!("Kind {eins}", "Child {eins}"),
        viele => trf!("Kinder {}", "Children {}", viele.join(", ")),
    }
}

pub(super) struct Quelle<'a> {
    pub fassung: &'a Fassung,
    pub regeln: &'a Regelwerk,
    pub haus: Option<&'a Besitzerbestand>,
}

fn leere_spalte(wer: Wer) -> Spalte {
    Spalte {
        wer,
        an: false,
        vorschlag: None,
        von_hand: false,
        titel: String::new(),
        unter: String::new(),
        person: String::new(),
        namen: Vec::new(),
        geschrieben: Vec::new(),
        stelle: None,
        quellen: Vec::new(),
        felder: Vec::new(),
        haus: Vec::new(),
    }
}

fn spalte_nennungen(n: &[Nennung]) -> Option<(Spalte, Merkmale)> {
    let (e, p) = *n.first()?;
    let alle: Vec<Angaben> = n.iter().map(|(e, p)| angaben(e, p)).collect();
    let wer = n
        .iter()
        .map(|(_, p)| Genannt {
            ort: p.ort.clone(),
            geschrieben: geschrieben(p),
        })
        .collect();
    let mut s = leere_spalte(Wer::Nennungen(wer));
    s.namen = einmal(n.iter().filter_map(|(_, p)| gemeinter_name(p)));
    s.geschrieben = einmal(n.iter().map(|(_, p)| geschrieben(p)));
    let beruf = alle.iter().find_map(|a| a.beruf.clone());
    let name = s.namen.first().map(zusammen);
    s.person = name.into_iter().chain(beruf).collect::<Vec<_>>().join(", ");
    let art = anzeige::art(&e.geschrieben.art_name);
    let zeit = zeitraum(alle.iter().filter_map(|a| a.jahr));
    if n.len() == 1 {
        s.titel = match &alle[0].kind {
            Some(k) => trf!(
                "{} von {k}",
                "{} of {k}",
                anzeige::rolle(&p.geschrieben.rolle_name)
            ),
            None => anzeige::rolle(&p.geschrieben.rolle_name).to_owned(),
        };
        s.unter = match e.datum.wert.as_deref() {
            Some(d) if d.len() > 7 => trf!("{art} am {}", "{art} on {}", datum_lang(d)),
            Some(d) => format!("{art} {}", datum_lang(d)),
            None => trf!("{art} ohne Datum", "{art}, no date"),
        };
    } else {
        s.titel = wo_genannt(n);
        s.unter = zeit.map_or(String::new(), zeit_text);
    }
    s.stelle = Some(Stelle {
        eintrag: p.ort.eintrag.clone(),
        person: Some(p.ort.clone()),
        geschrieben: geschrieben(p),
        zeilen: e.geschrieben.zeilen.clone(),
        titel: s.unter.clone(),
    });
    let m = Merkmale {
        haus: false,
        haeuser: einmal(alle.iter().filter_map(|a| a.haus.clone())),
        berufe: einmal(alle.iter().filter_map(|a| a.beruf.clone())),
        partner: einmal(alle.iter().filter_map(|a| a.partner.clone())),
        zeit,
        kinder: einmal(alle.iter().filter_map(|a| a.kind.clone())),
        kinder_jahre: alle
            .iter()
            .filter_map(|a| Some((a.kind.clone()?, a.jahr?)))
            .collect(),
    };
    Some((s, m))
}

fn kindernamen(b: &Besitzerbestand, p: &Hausperson) -> Vec<String> {
    p.kinder
        .iter()
        .filter_map(|k| b.person(*k))
        .map(|k| k.vorname.clone())
        .filter(|k| !k.is_empty())
        .collect()
}

fn quelle_text(n: &lesepult_kern::aufbereiten::hauspersonen::Hausnennung) -> String {
    match zeitraum([n.von, n.bis].into_iter().flatten()) {
        Some(z) => format!("{}, {}", n.quelle, zeit_text(z)),
        None => n.quelle.clone(),
    }
}

/// „Michael Günter, Müller“
fn hausperson_titel(p: &Hausperson) -> String {
    let teile = [Some(p.name()), p.beruf.clone(), p.zusatz.clone()];
    teile.into_iter().flatten().collect::<Vec<_>>().join(", ")
}

fn spalte_haus(b: &Besitzerbestand, id: i64) -> Option<(Spalte, Merkmale)> {
    let p = b.person(id)?;
    let mut s = leere_spalte(Wer::Haus(b.verweis(p)));
    s.titel = match p.nennungen.first() {
        Some(n) => trf!(
            "{} von Haus {}",
            "{} of house {}",
            anzeige::rolle(&n.rolle),
            n.nummer
        ),
        None => tr!("Ohne Haus", "No house").into(),
    };
    s.unter = p.name();
    s.person = hausperson_titel(p);
    s.namen = vec![(p.vorname.clone(), p.nachname.clone())];
    s.geschrieben = vec![p.name()];
    s.quellen = einmal(p.nennungen.iter().map(quelle_text));
    let partner = p
        .kinder
        .iter()
        .filter_map(|k| b.person(*k))
        .flat_map(|k| [k.vater, k.mutter])
        .flatten()
        .filter(|e| *e != id)
        .filter_map(|e| b.person(e))
        .filter(|e| !e.vorname.is_empty())
        .map(|e| {
            let nach = Some(e.nachname.clone()).filter(|n| !n.is_empty());
            (e.vorname.clone(), nach)
        });
    let m = Merkmale {
        haus: true,
        haeuser: einmal(
            p.nennungen
                .iter()
                .map(|n| (n.nummer.clone(), n.zaehlung.clone())),
        ),
        berufe: p.beruf.clone().into_iter().collect(),
        partner: einmal(partner),
        zeit: p.zeit(),
        kinder: kindernamen(b, p),
        kinder_jahre: Vec::new(),
    };
    Some((s, m))
}

fn hauskarte(b: &Besitzerbestand, id: i64, zugeordnet: bool) -> Option<Hauskarte> {
    let p = b.person(id)?;
    let mut zeilen = einmal(
        p.nennungen
            .iter()
            .map(|n| trf!("Haus {}: {}", "House {}: {}", n.nummer, quelle_text(n))),
    );
    if let Some(v) = p.vater.and_then(|v| b.person(v)) {
        zeilen.push(trf!("Vater: {}", "Father: {}", v.name()));
    }
    let kinder = kindernamen(b, p);
    if !kinder.is_empty() {
        zeilen.push(trf!("Kinder: {}", "Children: {}", kinder.join(", ")));
    }
    Some(Hauskarte {
        id,
        titel: hausperson_titel(p),
        zeilen,
        zugeordnet,
    })
}

fn felder_fuellen(spalten: &mut [(Spalte, Merkmale)], frau: bool, regeln: &Regelwerk) {
    let n = spalten.len();
    let mut alle: Vec<Vec<Feld>> = Vec::new();
    for (i, (s, m)) in spalten.iter().enumerate() {
        let andere = |j: usize| &spalten[j].1;
        let nichts = if m.haus {
            tr!("dort nicht erfasst", "not recorded there")
        } else {
            tr!("nicht genannt", "not named")
        };
        let feld = |werte: Vec<String>, z: Zeichen, warnung: &str| {
            let leer = werte.is_empty();
            Feld {
                wert: if leer {
                    nichts.into()
                } else {
                    werte.join(", ")
                },
                zeichen: if leer { Zeichen::Ohne } else { z },
                dazu: if z == Zeichen::Warnung && !leer {
                    warnung.into()
                } else {
                    String::new()
                },
            }
        };
        let namen = |j: usize| eines(&s.namen, &spalten[j].0.namen, |x, y| x == y);
        let aehnlich = (0..n).filter(|j| *j != i).any(|j| {
            eines(&s.namen, &spalten[j].0.namen, |x, y| {
                personen_vergleichen((&x.0, &x.1), (&y.0, &y.1)) != Namensvergleich::Anders
            }) == Some(true)
        });
        let berufe = |j: usize| {
            eines(&m.berufe, &andere(j).berufe, |x, y| {
                beruf_gleich(x, y, regeln)
            })
        };
        let partner = m.partner.iter().map(|(v, n)| match n {
            Some(n) => format!("{v} {n}"),
            None => v.clone(),
        });
        let mut genannt = feld(
            m.zeit.map(zeit_text).into_iter().collect(),
            zeichen(i, n, |j| zeit_passt(m, andere(j))),
            "",
        );
        // Abstand zur ersten Spalte.
        if let (Some(a), Some(b), false) = (spalten[0].1.zeit, m.zeit, m.haus || i == 0) {
            let j = luecke(a, b);
            let wort = if j == 1 {
                tr!("Jahr", "year")
            } else {
                tr!("Jahre", "years")
            };
            let wann = if b.0 > a.1 {
                tr!("später", "later")
            } else {
                tr!("früher", "earlier")
            };
            let gut = if j > GENERATION {
                ""
            } else {
                tr!(", das passt", ", which fits")
            };
            if j > 0 {
                genannt.dazu = format!("{j} {wort} {wann}{gut}");
            }
        }
        // Zwei Taufen haben verschiedene Kinder; etwas sagt nur der Vergleich mit der
        // Hausgeschichte.
        let kind = |j: usize| {
            (m.haus != andere(j).haus)
                .then(|| eines(&m.kinder, &andere(j).kinder, |x, y| x == y))
                .flatten()
                .filter(|p| *p)
        };
        let mut familie = feld(
            Some(kinder_text(&m.kinder))
                .filter(|k| !k.is_empty())
                .into_iter()
                .collect(),
            zeichen(i, n, kind),
            "",
        );
        if m.haus && familie.zeichen == Zeichen::Passt {
            let jahr = spalten
                .iter()
                .flat_map(|s| &s.1.kinder_jahre)
                .find(|(k, _)| m.kinder.contains(k));
            if let Some((_, j)) = jahr {
                familie.dazu = trf!("passt zur Taufe {j}", "fits the baptism {j}");
            }
        }
        alle.push(vec![
            feld(
                s.geschrieben.clone(),
                zeichen(i, n, namen),
                if aehnlich {
                    tr!("andere Schreibweise", "different spelling")
                } else {
                    tr!("anderer Name", "different name")
                },
            ),
            feld(
                einmal(m.haeuser.iter().map(|h| h.0.clone())),
                zeichen(i, n, |j| haus_passt(m, andere(j))),
                tr!("anderes Haus", "different house"),
            ),
            feld(
                m.berufe.clone(),
                zeichen(i, n, berufe),
                tr!("anderer Beruf", "different occupation"),
            ),
            feld(
                partner.collect(),
                zeichen(i, n, |j| partner_passt(m, andere(j))),
                if frau {
                    tr!("anderer Ehemann", "different husband")
                } else {
                    tr!("andere Ehefrau", "different wife")
                },
            ),
            genannt,
            familie,
        ]);
    }
    for ((s, _), f) in spalten.iter_mut().zip(alle) {
        s.felder = f;
    }
}

/// Hat jemand zwei der Nennungen schon für verschieden erklärt?
fn getrennt(a: &Wer, b: &Wer, regeln: &Regelwerk) -> bool {
    let (Wer::Nennungen(a), Wer::Nennungen(b)) = (a, b) else {
        return false;
    };
    let hat = |l: &[Genannt], w: &[Genannt]| l.iter().any(|x| w.contains(x));
    regeln.gruppen.iter().any(|g| match g {
        Gruppenantwort::Getrennt(l) => {
            let wo = |w| l.iter().position(|l| hat(l, w));
            wo(a).zip(wo(b)).is_some_and(|(x, y)| x != y)
        }
        _ => false,
    })
}

fn frage(spalten: &[(Spalte, Merkmale)], rollen: &[&str]) -> String {
    let n = spalten.iter().filter(|s| !s.1.haus).count();
    if n < 2 {
        return tr!(
            "Kennt die Hausgeschichte diese Person?",
            "Does Hausgeschichte know this person?"
        )
        .into();
    }
    let oft = if n == 2 {
        tr!("beide Male", "both times")
    } else {
        tr!("jedes Mal", "every time")
    };
    match rollen {
        [r] => {
            let der = if ist_frau(r) {
                tr!("die", "the")
            } else {
                tr!("der", "the")
            };
            let r = anzeige::rolle_im_satz(r);
            trf!(
                "Ist {der} {r} {oft} dieselbe Person?",
                "Is {der} {r} the same person {oft}?"
            )
        }
        _ => trf!(
            "Ist das {oft} dieselbe Person?",
            "Is this the same person {oft}?"
        ),
    }
}

/// Stellt die Menschen gegenüber. `einzeln`: jede Nennung für sich; `selbst`: von Hand
/// ausgesucht.
fn vergleichen(
    q: &Quelle,
    art: FallArt,
    menschen: &[&Mensch],
    gruende: &[String],
    einzeln: bool,
    selbst: bool,
) -> Vergleich {
    let v = verzeichnis(q.fassung);
    let je: Vec<Vec<Nennung>> = menschen.iter().map(|m| nennungen(&v, m)).collect();
    let nebeneinander = art != FallArt::Vergleichen && je.len() > 1 && !einzeln;
    let mut spalten: Vec<(Spalte, Merkmale)> = Vec::new();
    // Zu welchem Menschen die Spalte gehört.
    let mut mensch: Vec<usize> = Vec::new();
    for (i, n) in je.iter().enumerate() {
        let teile: Vec<&[Nennung]> = if einzeln {
            n.chunks(1).collect()
        } else {
            vec![n]
        };
        for s in teile.into_iter().filter_map(spalte_nennungen) {
            spalten.push(s);
            mensch.push(i);
        }
    }
    let rollen = einmal((je.iter().flatten()).map(|(_, p)| p.geschrieben.rolle.as_str()));
    let frau = rollen.iter().any(|r| ist_frau(r));
    let zugeordnet: Vec<i64> = einmal(menschen.iter().filter_map(|m| m.hausperson));
    if nebeneinander {
        for ((s, _), m) in spalten.iter_mut().zip(menschen) {
            s.haus = m
                .hausperson
                .into_iter()
                .chain(m.moeglich.iter().copied())
                .filter_map(|id| hauskarte(q.haus?, id, m.hausperson == Some(id)))
                .collect();
        }
    } else if let Some(b) = q.haus {
        let moeglich = menschen
            .iter()
            .filter(|_| !selbst)
            .flat_map(|m| &m.moeglich)
            .copied();
        let nicht = menschen
            .iter()
            .filter(|_| art == FallArt::Erledigt && !selbst)
            .flat_map(|m| &m.nicht)
            .copied();
        let ids = einmal(zugeordnet.iter().copied().chain(moeglich).chain(nicht));
        spalten.extend(ids.into_iter().filter_map(|id| spalte_haus(b, id)));
    }
    felder_fuellen(&mut spalten, frau, q.regeln);

    // Erst die Spalten der Abschrift, dann die der Hausgeschichte, die zu ihnen passen müssen.
    let regel = &q.regeln.vorauswahl;
    let an: Vec<bool> = if selbst || nebeneinander {
        vec![true; mensch.len()]
    } else if einzeln {
        mensch.iter().map(|m| *m == 0).collect()
    } else {
        let abschrift: Vec<_> = spalten[..mensch.len()]
            .iter()
            .map(|(s, m)| (&s.wer, m))
            .collect();
        abschrift_vorab(&abschrift, &regel.abschrift, q.regeln)
    };
    for (s, an) in spalten.iter_mut().zip(&an) {
        s.0.an = *an;
    }
    let dabei = |k: usize| an.iter().zip(&mensch).any(|(an, m)| *an && *m == k);
    let haus_an = if let Some(id) = zugeordnet.first() {
        // Schon entschieden.
        let k = menschen.iter().position(|x| x.hausperson == Some(*id));
        k.filter(|k| dabei(*k)).map(|_| (*id, None))
    } else {
        let gemeint = spalten.iter().zip(&an).filter(|x| *x.1);
        let mit: Vec<&Merkmale> = gemeint.map(|x| &x.0.1).collect();
        let nicht = |id: i64| {
            let mut m = menschen.iter().enumerate();
            m.any(|(k, m)| m.nicht.contains(&id) && dabei(k))
        };
        let haus = spalten.iter().filter_map(|(s, m)| match &s.wer {
            Wer::Haus(h) if !nicht(h.id) => Some((h.id, m)),
            _ => None,
        });
        haus_vorab(haus, &mit, &regel.hausgeschichte, q.regeln).map(|(id, r)| (id, Some(r)))
    };
    if let Some((id, vorschlag)) = haus_an {
        for (s, _) in &mut spalten {
            if matches!(&s.wer, Wer::Haus(h) if h.id == id) {
                s.an = true;
                s.vorschlag.clone_from(&vorschlag);
            }
        }
    }
    // Wer trotz anderem Haus dazugehört, ist wohl umgezogen.
    for (s, _) in spalten.iter_mut().filter(|s| s.0.an && !nebeneinander) {
        if let Some(f) = s
            .felder
            .get_mut(1)
            .filter(|f| f.zeichen == Zeichen::Warnung)
        {
            f.dazu = tr!("umgezogen?", "moved?").into();
        }
    }

    let mut haeufigkeit = BTreeMap::new();
    for name in spalten.iter().flat_map(|s| &s.0.namen) {
        haeufigkeit.insert(name.clone(), 0);
    }
    for p in q.fassung.eintraege.iter().flat_map(|e| &e.personen) {
        if let Some(n) = gemeinter_name(p).and_then(|n| haeufigkeit.get_mut(&n)) {
            *n += 1;
        }
    }
    let wort = zahlwort(menschen.len()).to_lowercase();
    let mut hinweis = Vec::new();
    let frage = if nebeneinander {
        if !gruende.is_empty() {
            hinweis.push(format!(
                "{}.",
                gruende
                    .iter()
                    .map(|g| anzeige::grund_text(g))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        let dort: Vec<i64> = spalten
            .iter()
            .filter_map(|s| s.0.haus.first())
            .map(|h| h.id)
            .collect();
        if dort.len() == menschen.len() && einmal(dort).len() == menschen.len() {
            hinweis.push(trf!(
                "Auch die Hausgeschichte kennt {wort}.",
                "Hausgeschichte also knows {wort}."
            ));
        }
        trf!(
            "Gleicher Name, {wort} verschiedene Personen",
            "Same name, {wort} different persons"
        )
    } else if art == FallArt::Erledigt && !selbst && menschen.len() == 1 && je[0].len() > 1 {
        let name = name_von(menschen[0], &je[0]);
        trf!(
            "{name}: eine Person in {} Einträgen",
            "{name}: one person in {} entries",
            je[0].len()
        )
    } else {
        frage(&spalten, &rollen)
    };
    Vergleich {
        art,
        nebeneinander,
        frage,
        hinweis,
        felder: vec![
            "Name",
            "Haus",
            "Beruf",
            if frau { "Ehemann" } else { "Ehefrau" },
            "Genannt",
            "Familie",
        ],
        spalten: spalten.into_iter().map(|s| s.0).collect(),
        haeufigkeit,
        suchname: menschen.iter().find_map(|m| m.suchname.clone()),
    }
}

impl Vergleich {
    fn angehakt(&self) -> impl Iterator<Item = &Spalte> {
        self.spalten.iter().filter(|s| s.an)
    }

    /// Lässt sich „dieselbe Person“ sagen?
    pub fn genug(&self) -> bool {
        let abschrift = |s: &&Spalte| matches!(s.wer, Wer::Nennungen(_));
        self.angehakt().count() > 1 && self.angehakt().filter(abschrift).count() > 0
    }

    /// Namen der angehakten Spalten, die häufigsten zuerst; bei gleich vielen gilt der der
    /// Hausgeschichte.
    pub fn namen(&self) -> Vec<(&(String, String), usize)> {
        let haus: Vec<&(String, String)> = self
            .angehakt()
            .filter(|s| matches!(s.wer, Wer::Haus(_)))
            .flat_map(|s| &s.namen)
            .collect();
        let mut n: Vec<_> = einmal(self.angehakt().flat_map(|s| &s.namen))
            .into_iter()
            .map(|n| (n, self.haeufigkeit.get(n).copied().unwrap_or(0)))
            .collect();
        n.sort_by_key(|(n, z)| std::cmp::Reverse((*z, haus.contains(n))));
        n
    }

    /// Der gemeinsame Name, solange niemand einen anderen wählt.
    pub fn vorschlag(&self) -> Option<(String, String)> {
        self.suchname
            .clone()
            .or_else(|| Some(self.namen().first()?.0.clone()))
    }

    pub fn geschrieben(&self) -> Vec<&str> {
        einmal(
            self.angehakt()
                .filter(|s| matches!(s.wer, Wer::Nennungen(_)))
                .flat_map(|s| s.geschrieben.iter().map(String::as_str)),
        )
    }
}

/// Zeilen „Michael Günter, Müller, 1801–1817“ zu einem Haus.
pub(super) fn im_haus(b: &Besitzerbestand, nummer: &str) -> Vec<String> {
    b.personen()
        .filter_map(|p| {
            let hier = p.nennungen.iter().filter(|n| n.nummer == nummer);
            let zeit = zeitraum(hier.clone().flat_map(|n| [n.von, n.bis]).flatten());
            hier.clone().next()?;
            let teile = [Some(hausperson_titel(p)), zeit.map(zeit_text)];
            Some(teile.into_iter().flatten().collect::<Vec<_>>().join(", "))
        })
        .collect()
}

// ---------- Antworten ----------

/// Was sich in `gruppen` ändert: diese weg, jene dazu.
pub(super) type Tausch = (Vec<Gruppenantwort>, Vec<Gruppenantwort>);

fn ohne(l: &[Genannt], weg: &[Genannt]) -> Vec<Genannt> {
    let bleibt = |g: &&Genannt| !weg.iter().any(|w| w.ort == g.ort);
    l.iter().filter(bleibt).cloned().collect()
}

fn auch_in(l: &[Genannt], b: &[Genannt]) -> Vec<Genannt> {
    let hat = |g: &&Genannt| b.iter().any(|w| w.ort == g.ort);
    l.iter().filter(hat).cloned().collect()
}

fn tausch(
    alt: &[Gruppenantwort],
    neu: Vec<Gruppenantwort>,
    umbauen: impl Fn(&Gruppenantwort) -> Vec<Gruppenantwort>,
) -> Tausch {
    let (mut weg, mut dazu) = (Vec::new(), Vec::new());
    for g in alt {
        let n = umbauen(g);
        if n != [g.clone()] {
            weg.push(g.clone());
            dazu.extend(n);
        }
    }
    dazu.extend(neu);
    // Was gleich bleibt, ist keine Änderung.
    let gleich: Vec<_> = weg.iter().filter(|g| dazu.contains(g)).cloned().collect();
    weg.retain(|g| !gleich.contains(g));
    dazu.retain(|g| !gleich.contains(g) && (weg.contains(g) || !alt.contains(g)));
    (weg, einmal(dazu))
}

/// „Angehakte sind dieselbe Person“ (`name` zum Suchen); ohne `dieselbe` sind alle verschieden.
pub(super) fn beantworten(
    v: &Vergleich,
    dieselbe: bool,
    name: Option<(String, String)>,
    alt: &[Gruppenantwort],
    bestand: Option<&Besitzerbestand>,
) -> Tausch {
    // Eine frühere Antwort kann dieselbe Person unter einer alten Nummer nennen.
    let ist =
        |h: &Hausverweis, person: &Hausverweis| gemeinte_hausperson(person, bestand) == Some(h.id);
    let mut einer: Vec<Genannt> = Vec::new();
    let mut andere: Vec<Vec<Genannt>> = Vec::new();
    let mut haus: Option<&Hausverweis> = None;
    let mut nicht: Vec<&Hausverweis> = Vec::new();
    for s in &v.spalten {
        match &s.wer {
            Wer::Nennungen(w) if s.an && dieselbe => einer.extend(w.iter().cloned()),
            Wer::Nennungen(w) => andere.push(w.clone()),
            Wer::Haus(h) if s.an && dieselbe => haus = Some(h),
            Wer::Haus(h) => nicht.push(h),
        }
    }
    let gezeigt: Vec<Genannt> = einer
        .iter()
        .chain(andere.iter().flatten())
        .cloned()
        .collect();
    // Für wen gilt, was über die Hausgeschichte gesagt ist?
    let gemeint = if dieselbe { &einer } else { &gezeigt };

    let mut neu = Vec::new();
    if dieselbe && (einer.len() > 1 || name.is_some()) {
        let (vorname, name) = name.unzip();
        neu.push(Gruppenantwort::Zusammen {
            wer: einer.clone(),
            vorname,
            name,
        });
    }
    if let Some(h) = haus {
        neu.push(Gruppenantwort::Zugeordnet {
            wer: einer.clone(),
            person: h.clone(),
        });
    }
    if dieselbe {
        for u in &andere {
            neu.push(Gruppenantwort::Getrennt(vec![einer.clone(), u.clone()]));
        }
    } else if andere.len() > 1 {
        neu.push(Gruppenantwort::Getrennt(andere.clone()));
    }
    for h in &nicht {
        neu.push(Gruppenantwort::NichtZugeordnet {
            wer: gemeint.clone(),
            person: (*h).clone(),
        });
    }

    tausch(alt, neu, |g| match g {
        Gruppenantwort::Zusammen { wer, vorname, name } => {
            if auch_in(wer, &gezeigt).is_empty() {
                return vec![g.clone()];
            }
            let teile = andere.iter().map(|u| auch_in(wer, u));
            teile
                .chain([ohne(wer, &gezeigt)])
                .filter(|t| t.len() > 1)
                .map(|wer| Gruppenantwort::Zusammen {
                    wer,
                    vorname: vorname.clone(),
                    name: name.clone(),
                })
                .collect()
        }
        Gruppenantwort::Getrennt(listen) => {
            let (von, rest): (Vec<_>, Vec<_>) = listen
                .iter()
                .cloned()
                .partition(|l| !auch_in(l, &einer).is_empty());
            if von.len() < 2 {
                return vec![g.clone()];
            }
            let mut neu = vec![von.concat()];
            neu.extend(rest);
            if neu.len() < 2 {
                return Vec::new();
            }
            vec![Gruppenantwort::Getrennt(neu)]
        }
        Gruppenantwort::Zugeordnet { wer, person } => {
            let weg = if haus.is_some_and(|h| ist(h, person)) {
                &gezeigt
            } else if haus.is_some() || nicht.iter().any(|h| ist(h, person)) {
                gemeint
            } else {
                return vec![g.clone()];
            };
            let wer = ohne(wer, weg);
            let person = person.clone();
            let bleibt = !wer.is_empty();
            bleibt
                .then_some(Gruppenantwort::Zugeordnet { wer, person })
                .into_iter()
                .collect()
        }
        Gruppenantwort::NichtZugeordnet { wer, person } => {
            let betrifft = haus.into_iter().chain(nicht.iter().copied());
            if !betrifft.into_iter().any(|h| ist(h, person)) {
                return vec![g.clone()];
            }
            let wer = ohne(wer, gemeint);
            let person = person.clone();
            let bleibt = !wer.is_empty();
            bleibt
                .then_some(Gruppenantwort::NichtZugeordnet { wer, person })
                .into_iter()
                .collect()
        }
    })
}

/// „Ist das dieser Mann?“
pub(super) fn haus_beantworten(
    wer: &[Genannt],
    person: Hausverweis,
    ja: bool,
    alt: &[Gruppenantwort],
    bestand: Option<&Besitzerbestand>,
) -> Tausch {
    let id = person.id;
    let ist = |person: &Hausverweis| gemeinte_hausperson(person, bestand) == Some(id);
    let mine = wer.to_vec();
    let neu = if ja {
        Gruppenantwort::Zugeordnet { wer: mine, person }
    } else {
        Gruppenantwort::NichtZugeordnet { wer: mine, person }
    };
    tausch(alt, vec![neu], |g| match g {
        Gruppenantwort::Zugeordnet { wer: w, person } if ja || ist(person) => {
            let (wer, person) = (ohne(w, wer), person.clone());
            let bleibt = !wer.is_empty();
            bleibt
                .then_some(Gruppenantwort::Zugeordnet { wer, person })
                .into_iter()
                .collect()
        }
        Gruppenantwort::NichtZugeordnet { wer: w, person } if ist(person) => {
            let (wer, person) = (ohne(w, wer), person.clone());
            let bleibt = !wer.is_empty();
            bleibt
                .then_some(Gruppenantwort::NichtZugeordnet { wer, person })
                .into_iter()
                .collect()
        }
        _ => vec![g.clone()],
    })
}

// ---------- Zustand ----------

impl Personen {
    pub(super) fn karten<'a>(
        &'a self,
        art: FallArt,
        umfang: &'a Umfang,
    ) -> impl Iterator<Item = &'a Karte> {
        self.karten
            .iter()
            .filter(move |k| k.art == art && k.seiten.iter().any(|s| umfang.dabei(s)))
    }

    /// Alle Karten in der Reihenfolge der Liste.
    pub(super) fn liste<'a>(&'a self, umfang: &'a Umfang) -> Vec<&'a Karte> {
        ARTEN.iter().flat_map(|a| self.karten(*a, umfang)).collect()
    }

    /// Wählt einen Fall; `None`: den, der an die Stelle des letzten gerückt ist.
    fn waehlen(&mut self, schluessel: Option<String>, umfang: &Umfang) {
        let gibt_es = |s: &String| self.liste(umfang).iter().any(|k| k.schluessel == *s);
        let neu = schluessel.filter(gibt_es).or_else(|| {
            let (art, i) = self.platz.unwrap_or((FallArt::Vergleichen, 0));
            let reihe = [art].into_iter().chain(ARTEN);
            reihe.into_iter().find_map(|a| {
                let v: Vec<&Karte> = self.karten(a, umfang).collect();
                let k = v.get(i).or(v.last())?;
                Some(k.schluessel.clone())
            })
        });
        self.platz = neu.as_ref().and_then(|s| {
            let art = self.karten.iter().find(|k| k.schluessel == *s)?.art;
            let i = self.karten(art, umfang).position(|k| k.schluessel == *s)?;
            Some((art, i))
        });
        if self.gewaehlt != neu {
            self.gewaehlt = neu;
            self.vergessen();
        }
    }

    /// Alles, was nur zum bisherigen Vergleich gehört.
    fn vergessen(&mut self) {
        self.einzeln = false;
        self.vergleich = None;
        self.name = None;
        self.name_feld = false;
    }

    /// Bringt Wahl und Vergleich auf den Stand der Fassung; Häkchen bleiben, solange dieselben
    /// Spalten dastehen.
    pub(super) fn auffrischen(&mut self, q: &Quelle, umfang: &Umfang) {
        self.waehlen(self.gewaehlt.clone(), umfang);
        let f = q.fassung;
        let neu = if let Some(s) = &mut self.selbst {
            s.gewaehlt
                .retain(|o| f.menschen.iter().any(|m| m.nennungen.contains(o)));
            s.suchen(f);
            let menschen: Vec<&Mensch> = s.menschen(f);
            (s.verglichen && !menschen.is_empty())
                .then(|| vergleichen(q, FallArt::Vergleichen, &menschen, &[], false, true))
        } else {
            let fall = self
                .gewaehlt
                .as_ref()
                .and_then(|s| f.faelle.iter().find(|x| x.schluessel == *s));
            fall.map(|x| {
                let menschen: Vec<&Mensch> = x.menschen.iter().map(|&m| &f.menschen[m]).collect();
                let einzeln = self.einzeln || (x.art == FallArt::Erledigt && x.menschen.len() == 1);
                vergleichen(q, x.art, &menschen, &x.gruende, einzeln, false)
            })
        };
        let alt = std::mem::replace(&mut self.vergleich, neu);
        if let (Some(alt), Some(neu)) = (alt, &mut self.vergleich) {
            let gleich = alt.spalten.len() == neu.spalten.len()
                && (alt.spalten.iter().zip(&neu.spalten)).all(|(a, b)| a.wer == b.wer);
            if gleich {
                for (a, b) in alt.spalten.iter().zip(&mut neu.spalten) {
                    b.von_hand = a.von_hand;
                    if a.von_hand {
                        b.an = a.an;
                    }
                }
                // Höchstens eine Person der Hausgeschichte: Die von Hand gewählte gilt.
                let ist_haus = |s: &Spalte| matches!(s.wer, Wer::Haus(_));
                if neu
                    .spalten
                    .iter()
                    .any(|s| ist_haus(s) && s.von_hand && s.an)
                {
                    let andere = neu
                        .spalten
                        .iter_mut()
                        .filter(|s| ist_haus(s) && !s.von_hand);
                    andere.for_each(|s| s.an = false);
                }
            }
        }
    }

    /// Ein beantworteter Fall verschwindet sofort, nicht erst nach dem Rechnen.
    pub(super) fn erledigt(&mut self, umfang: &Umfang) {
        if self.selbst.take().is_some() {
            self.vergessen();
            return;
        }
        let s = self.gewaehlt.clone();
        self.karten
            .retain(|k| k.art == FallArt::Erledigt || Some(&k.schluessel) != s.as_ref());
        self.vergessen();
        self.waehlen(s, umfang);
    }

    /// Nächster (1) oder voriger (-1) Fall der Liste, am Ende von vorn; `nur`: in diesem
    /// Abschnitt.
    pub(super) fn springen(&mut self, schritt: isize, nur: Option<FallArt>, umfang: &Umfang) {
        let liste: Vec<&Karte> = self
            .liste(umfang)
            .into_iter()
            .filter(|k| nur.is_none_or(|a| a == k.art))
            .collect();
        let n = liste.len() as isize;
        if n == 0 {
            return;
        }
        let hier = self
            .gewaehlt
            .as_ref()
            .and_then(|s| liste.iter().position(|k| k.schluessel == *s));
        let i = hier.map_or(0, |i| (i as isize + schritt).rem_euclid(n));
        let s = liste[i as usize].schluessel.clone();
        self.selbst = None;
        self.waehlen(Some(s), umfang);
    }

    /// Was sich ohne Antwort tun lässt. Wahr, wenn der Vergleich neu aufzustellen ist.
    pub(super) fn bedienen(&mut self, n: PersonenNachricht, umfang: &Umfang) -> bool {
        use PersonenNachricht as P;
        match n {
            P::Waehlen(s) => {
                self.selbst = None;
                self.vergessen();
                self.waehlen(Some(s), umfang);
            }
            P::Haken { nr, an } => {
                if let Some(v) = &mut self.vergleich {
                    let ist_haus = |s: &Spalte| matches!(s.wer, Wer::Haus(_));
                    if an && v.spalten.get(nr).is_some_and(ist_haus) {
                        for s in v.spalten.iter_mut().filter(|s| ist_haus(s)) {
                            s.an = false;
                            s.von_hand = true;
                        }
                    }
                    if let Some(s) = v.spalten.get_mut(nr) {
                        s.an = an;
                        s.von_hand = true;
                    }
                }
                return false;
            }
            P::Name(v, n) => {
                self.name = Some((v, n));
                self.name_feld = false;
                return false;
            }
            P::NameAnders => {
                self.name_feld = true;
                self.name = self
                    .name
                    .take()
                    .or_else(|| self.vergleich.as_ref()?.vorschlag());
                return false;
            }
            P::NameEingabe(v, n) => {
                self.name = Some((v, n));
                return false;
            }
            P::WeissNicht => {
                if self.selbst.take().is_some() {
                    self.vergessen();
                } else {
                    let art = self.vergleich.as_ref().map(|v| v.art);
                    self.springen(1, art, umfang);
                }
            }
            P::AndersVerteilen => {
                self.vergessen();
                self.einzeln = true;
            }
            P::SelbstBeginnen => {
                self.vergessen();
                self.selbst = Some(Selbst::default());
            }
            P::Suchen(t) => {
                if let Some(s) = &mut self.selbst {
                    s.suche = t;
                }
            }
            P::SelbstHaken { wer, an } => {
                if let Some(s) = &mut self.selbst {
                    s.gewaehlt.retain(|o| *o != wer);
                    if an {
                        s.gewaehlt.push(wer);
                    }
                }
            }
            P::SelbstVergleichen => {
                if let Some(s) = self.selbst.as_mut().filter(|s| s.gewaehlt.len() > 1) {
                    s.verglichen = true;
                }
            }
            P::ListeGescrollt { ab, hoehe } => {
                self.liste_ab = ab;
                self.liste_hoehe = hoehe;
                return false;
            }
            P::Dieselbe | P::DochDieselbe | P::AlleVerschieden | P::Haus { .. } | P::Regeln(_) => {
                return false;
            }
        }
        true
    }

    /// Setzt neue ids der Seite `rel` ein.
    pub(super) fn umbenennen(&mut self, rel: &str, ids: &[(String, String)]) {
        let um = |s: &mut String| {
            for (alt, neu) in ids {
                let (a, n) = (format!(":{rel}#{alt}#"), format!(":{rel}#{neu}#"));
                *s = s.replace(&a, &n);
            }
        };
        self.karten.iter_mut().for_each(|k| um(&mut k.schluessel));
        self.gewaehlt.iter_mut().for_each(um);
        let spalten = self.vergleich.iter_mut().flat_map(|v| &mut v.spalten);
        for s in spalten {
            if let Wer::Nennungen(w) = &mut s.wer {
                w.iter_mut()
                    .for_each(|g| ort_umbenennen(&mut g.ort, rel, ids));
            }
        }
        if let Some(s) = &mut self.selbst {
            let orte = s.gewaehlt.iter_mut();
            orte.chain(s.treffer.iter_mut().map(|t| &mut t.wer))
                .for_each(|o| ort_umbenennen(o, rel, ids));
        }
    }
}

pub(super) fn ort_umbenennen(o: &mut PersonOrt, rel: &str, ids: &[(String, String)]) {
    if o.eintrag.rel == rel
        && let Some((_, neu)) = ids.iter().find(|(alt, _)| *alt == o.eintrag.id)
    {
        o.eintrag.id = neu.clone();
    }
}

impl Selbst {
    fn menschen<'a>(&self, f: &'a Fassung) -> Vec<&'a Mensch> {
        einmal(
            self.gewaehlt
                .iter()
                .filter_map(|o| f.menschen.iter().position(|m| m.nennungen.contains(o))),
        )
        .into_iter()
        .map(|i| &f.menschen[i])
        .collect()
    }

    pub(super) fn vergleicht(&self) -> bool {
        self.verglichen
    }

    pub(super) fn anzahl(&self) -> usize {
        self.gewaehlt.len()
    }

    fn suchen(&mut self, f: &Fassung) {
        let v = verzeichnis(f);
        let suche = self.suche.trim().to_lowercase();
        let treffer = |m: &Mensch, an: bool| -> Option<Treffer> {
            let n = nennungen(&v, m);
            let wann = zeitraum(jahre(&n)).map(zeit_text);
            let unter = [Some(kennzeichen(&n)), Some(wo_genannt(&n)), wann];
            Some(Treffer {
                wer: m.nennungen.first()?.clone(),
                titel: name_von(m, &n),
                unter: einmal(unter.into_iter().flatten()).join(", "),
                an,
            })
        };
        let gewaehlt = self.menschen(f);
        let mut aus: Vec<Treffer> = gewaehlt.iter().filter_map(|m| treffer(m, true)).collect();
        if !suche.is_empty() {
            let passt = |m: &&Mensch| {
                let hat = |t: String| t.to_lowercase().contains(&suche);
                nennungen(&v, m).iter().any(|(_, p)| {
                    hat(geschrieben(p)) || gemeinter_name(p).is_some_and(|n| hat(zusammen(&n)))
                })
            };
            aus.extend(
                f.menschen
                    .iter()
                    .filter(|m| !gewaehlt.iter().any(|g| std::ptr::eq(*g, *m)))
                    .filter(passt)
                    .filter_map(|m| treffer(m, false))
                    .take(TREFFER_MAX),
            );
        }
        // Wer inzwischen zusammengeführt ist, steht nur noch einmal da.
        self.gewaehlt = aus.iter().filter(|t| t.an).map(|t| t.wer.clone()).collect();
        self.treffer = aus;
    }
}
