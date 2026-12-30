//! „Abkürzungen“: was sie heißen und wo sie stehen. Einmal festgelegt, gilt eine Bedeutung im
//! ganzen Projekt, auch für spätere Seiten; einzelne Stellen können abweichen.

use std::collections::HashMap;

use lesepult_kern::aufbereiten::abkuerzungen::{
    Festgelegt, KurzZeilenstelle, ausgeschrieben, bedeutung_aus, ist_wort, stellen_mit, zeilen_mit,
};
use lesepult_kern::aufbereiten::antworten::{Ablage, AntwortArt, GemeintFeld};
use lesepult_kern::aufbereiten::fassung::Fassung;
use lesepult_kern::aufbereiten::regelwerk::{KurzArt, mitgeliefert};
use lesepult_kern::aufbereiten::{EintragOrt, PersonOrt};

use super::aenderung::{Aenderung, abdruck, stelle_antworten, vorlaeufig};
use super::fragen::{Stelle, titel};
use super::{Aufbereiten, NOCH_NICHT_GELADEN, Taste, Umfang};
use crate::app::{App, Message};
use iced::Task;

/// Was die KI vorschlägt, mit ihrem Grund.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KiBedeutung {
    pub wert: String,
    pub grund: String,
    /// Gilt schon, ist nur noch zu prüfen.
    pub gilt: bool,
}

/// Eine Stelle, an der die Abkürzung steht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KurzOrt {
    pub stelle: Stelle,
    pub person: PersonOrt,
    pub feld: GemeintFeld,
    /// Nur hier festgelegt.
    pub hier: Option<String>,
    /// Die ganze Angabe, wie die KI sie hier versteht.
    pub ki: Option<KiBedeutung>,
}

/// Eine Zeile der Liste.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KurzZeile {
    pub art: KurzArt,
    pub kurz: String,
    /// Mehrere oder keine: noch nicht festgelegt.
    pub heisst: Vec<String>,
    /// Zur Wahl stehende Bedeutungen.
    pub moeglich: Vec<String>,
    pub festgelegt: Festgelegt,
    /// Abweichende zuerst.
    pub stellen: Vec<KurzOrt>,
    /// Zeilen der Abschrift, zu denen es keinen Eintrag damit gibt.
    pub zeilen: Vec<KurzZeilenstelle>,
    /// Vorschlag für alle Stellen.
    pub ki: Option<KiBedeutung>,
    /// Die KI hat das für das ganze Projekt gesagt, nicht nur für einzelne Einträge.
    pub ki_ueberall: bool,
}

impl KurzZeile {
    pub fn schluessel(&self) -> Schluessel {
        (self.art, self.kurz.clone())
    }

    /// Die eine Bedeutung, wenn sie feststeht.
    pub fn bedeutung(&self) -> Option<&str> {
        match self.heisst.as_slice() {
            [eine] => Some(eine),
            _ => None,
        }
    }

    /// Festgelegt, dass das Wort so gemeint ist, wie es dasteht.
    pub fn keine_abkuerzung(&self) -> bool {
        self.bedeutung() == Some(&self.kurz)
    }

    /// An wie vielen Stellen sie steht.
    pub fn anzahl(&self) -> usize {
        self.stellen.len() + self.zeilen.len()
    }

    pub fn abweichend(&self) -> usize {
        self.stellen.iter().filter(|s| s.hier.is_some()).count()
    }

    /// Ist sie in einem Eintrag im `umfang` noch offen?
    pub(super) fn offen_in(&self, umfang: &Umfang) -> bool {
        let gilt = self.ki_ueberall && self.ki.as_ref().is_some_and(|k| k.gilt);
        self.festgelegt == Festgelegt::Offen
            && !gilt
            && (self.stellen.iter())
                .any(|s| s.hier.is_none() && umfang.dabei(&s.stelle.eintrag.rel))
    }

    fn setzen(&mut self, heisst: Vec<String>) {
        self.festgelegt = match heisst.len() {
            1 if mitgeliefert(self.art, &self.kurz).eq(heisst.as_slice()) => {
                Festgelegt::Mitgeliefert
            }
            1 => Festgelegt::Projekt,
            _ => Festgelegt::Offen,
        };
        for w in &heisst {
            if !self.moeglich.contains(w) {
                self.moeglich.push(w.clone());
            }
        }
        self.heisst = heisst;
        self.ki = None;
    }
}

pub type Schluessel = (KurzArt, String);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Filter {
    #[default]
    Alle,
    Offen,
    VonDir,
    Mitgeliefert,
}

impl Filter {
    pub const ALLE: [Filter; 4] = [
        Filter::Alle,
        Filter::Offen,
        Filter::VonDir,
        Filter::Mitgeliefert,
    ];

    pub fn passt(self, z: &KurzZeile) -> bool {
        match self {
            Filter::Alle => true,
            Filter::Offen => z.festgelegt == Festgelegt::Offen,
            Filter::VonDir => {
                matches!(z.festgelegt, Festgelegt::Projekt | Festgelegt::Einzeln)
            }
            Filter::Mitgeliefert => z.festgelegt == Festgelegt::Mitgeliefert,
        }
    }
}

/// Wofür rechts das Eingabefeld offen ist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Eigenes {
    Alle,
    /// Nur für diese Stelle.
    Stelle(PersonOrt),
}

/// „+ Abkürzung“
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Neu {
    pub kurz: String,
    pub heisst: String,
    pub art: KurzArt,
    /// An so vielen Stellen steht sie; dazu, falls dort keine: die mit Punkt.
    pub stellen: usize,
    pub mit_punkt: usize,
}

#[derive(Debug, Clone)]
pub enum KurzNachricht {
    Filter(Filter),
    Waehlen(Schluessel),
    /// Bedeutung der gewählten oder einer anderen Abkürzung, für alle Stellen.
    Festlegen(Schluessel, String),
    Eigenes(Schluessel, Eigenes),
    Eingabe(String),
    EingabeFertig,
    /// `None`: wie überall.
    Stelle(PersonOrt, Option<String>),
    /// Das im Projekt Festgelegte zurücknehmen.
    Loeschen,
    /// Nein zu dem, was die KI für das ganze Projekt gesagt hat.
    KiNein(Schluessel),
    Neu,
    NeuKurz(String),
    NeuHeisst(String),
    NeuArt(KurzArt),
    NeuFertig,
    NeuAbbrechen,
    Gescrollt {
        ab: f32,
        hoehe: f32,
    },
}

#[derive(Debug, Default)]
pub struct Abkuerzungen {
    pub zeilen: Vec<KurzZeile>,
    pub filter: Filter,
    pub gewaehlt: Option<Schluessel>,
    pub eigenes: Option<Eigenes>,
    pub eingabe: String,
    pub neu: Option<Neu>,
    pub(super) liste_ab: f32,
    pub(super) liste_hoehe: f32,
}

impl Abkuerzungen {
    pub fn auswahl(&self) -> Option<&KurzZeile> {
        let g = self.gewaehlt.as_ref()?;
        self.zeilen.iter().find(|z| z.art == g.0 && z.kurz == g.1)
    }

    pub fn gezeigt(&self) -> impl Iterator<Item = &KurzZeile> {
        self.zeilen.iter().filter(|z| self.filter.passt(z))
    }

    pub fn anzahl(&self, f: Filter) -> usize {
        self.zeilen.iter().filter(|z| f.passt(z)).count()
    }

    fn waehlen(&mut self, s: Option<Schluessel>) {
        if self.gewaehlt != s {
            self.eigenes = None;
            self.eingabe.clear();
        }
        self.gewaehlt = s;
        self.neu = None;
    }

    /// Gibt es die gewählte nicht mehr, kommt die erste.
    pub(super) fn wahl_pruefen(&mut self) {
        if self.auswahl().is_none() {
            let neu = self.neu.take();
            let erste = self.gezeigt().next().map(KurzZeile::schluessel);
            self.waehlen(erste);
            self.neu = neu;
        }
    }

    /// Die nächste gezeigte Zeile, die `passt`, am Ende von vorn.
    fn springen(&mut self, schritt: isize, passt: impl Fn(&KurzZeile) -> bool) {
        let alle: Vec<&KurzZeile> = self.gezeigt().collect();
        let n = alle.len() as isize;
        let hier = self.auswahl();
        let start = match alle.iter().position(|z| Some(*z) == hier) {
            Some(i) => i as isize,
            None if schritt > 0 => -1,
            None => n,
        };
        let ziel = (1..=n)
            .map(|k| alle[(start + schritt * k).rem_euclid(n) as usize])
            .find(|z| passt(z))
            .map(KurzZeile::schluessel);
        if ziel.is_some() {
            self.waehlen(ziel);
        }
    }

    pub(super) fn umbenennen(&mut self, rel: &str, ids: &[(String, String)]) {
        let orte = self.zeilen.iter_mut().flat_map(|z| &mut z.stellen);
        for o in orte.filter(|o| o.person.eintrag.rel == rel) {
            ort_umbenennen(&mut o.person, rel, ids);
            o.stelle.eintrag = o.person.eintrag.clone();
            o.stelle.person = Some(o.person.clone());
        }
        if let Some(Eigenes::Stelle(o)) = &mut self.eigenes {
            ort_umbenennen(o, rel, ids);
        }
    }

    /// Wohin die Liste rollen muss, damit die gewählte Zeile zu sehen ist.
    fn ziel_der_wahl(&self) -> Option<f32> {
        let g = self.auswahl()?;
        let mut y = 0.0;
        for z in self.gezeigt() {
            let h = super::abkuerzungen_ansicht::zeilen_hoehe(z);
            if z == g {
                let sichtbar = y >= self.liste_ab && y + h <= self.liste_ab + self.liste_hoehe;
                return (!sichtbar && self.liste_hoehe > 0.0)
                    .then(|| (y - (self.liste_hoehe - h) / 2.0).max(0.0));
            }
            y += h;
        }
        None
    }
}

/// Baut die Liste. Läuft im Hintergrund.
pub fn zeilen(fassung: &Fassung, ablage: &Ablage) -> Vec<KurzZeile> {
    let eintraege: HashMap<&EintragOrt, _> = (fassung.eintraege.iter())
        .map(|e| (&e.geschrieben.ort, &e.geschrieben))
        .collect();
    let mut aus: Vec<KurzZeile> = fassung
        .abkuerzungen
        .iter()
        .map(|a| {
            let offen = a.festgelegt == Festgelegt::Offen;
            let mut stellen: Vec<KurzOrt> = (a.stellen.iter())
                .filter_map(|s| {
                    let e = eintraege.get(&s.ort.eintrag)?;
                    let ki = ablage
                        .vorschlag(&s.ort.eintrag, Some(&s.ort), s.feld, &s.geschrieben)
                        .filter(|_| offen && s.hier.is_none())
                        .map(|v| KiBedeutung {
                            wert: v.wert.clone(),
                            grund: v.grund.clone(),
                            gilt: v.sicher,
                        });
                    Some(KurzOrt {
                        stelle: Stelle {
                            eintrag: s.ort.eintrag.clone(),
                            person: Some(s.ort.clone()),
                            geschrieben: s.geschrieben.clone(),
                            zeilen: e.zeilen.clone(),
                            titel: titel(e),
                        },
                        person: s.ort.clone(),
                        feld: s.feld,
                        hier: s.hier.clone(),
                        ki,
                    })
                })
                .collect();
            stellen.sort_by_key(|s| s.hier.is_none());
            let mut moeglich: Vec<String> = mitgeliefert(a.art, &a.kurz)
                .iter()
                .map(|w| (*w).to_owned())
                .collect();
            for w in &a.heisst {
                if !moeglich.contains(w) {
                    moeglich.push(w.clone());
                }
            }
            let ueberall = ablage.regeln.von_ki(&a.kurz).filter(|_| offen);
            KurzZeile {
                art: a.art,
                kurz: a.kurz.clone(),
                heisst: a.heisst.clone(),
                ki_ueberall: ueberall.is_some(),
                ki: match ueberall {
                    Some(k) => Some(KiBedeutung {
                        wert: k.wert.clone(),
                        grund: k.grund.clone(),
                        gilt: k.sicher,
                    }),
                    None => ki_fuer_alle(a.art, &a.kurz, &moeglich, &stellen, ablage),
                },
                moeglich,
                festgelegt: a.festgelegt,
                stellen,
                zeilen: a.zeilen.clone(),
            }
        })
        .collect();
    // Offene und eigene nach Häufigkeit, mitgelieferte nach dem Alphabet.
    aus.sort_by_key(|z| match z.festgelegt {
        Festgelegt::Offen => (0, usize::MAX - z.anzahl()),
        Festgelegt::Projekt | Festgelegt::Einzeln => (1, usize::MAX - z.anzahl()),
        Festgelegt::Mitgeliefert => (2, 0),
    });
    aus
}

/// Was die KI für eine unbekannte Abkürzung vorschlägt, wenn sie überall dasselbe meint. Hat die
/// Abkürzung mehrere bekannte Bedeutungen, sagt ein Vorschlag nur etwas über seine Stelle.
fn ki_fuer_alle(
    art: KurzArt,
    kurz: &str,
    moeglich: &[String],
    stellen: &[KurzOrt],
    ablage: &Ablage,
) -> Option<KiBedeutung> {
    if !moeglich.is_empty() {
        return None;
    }
    let mut alle = stellen.iter().filter_map(|s| {
        let ki = s.ki.as_ref()?;
        let wert = bedeutung_aus(&s.stelle.geschrieben, art, kurz, &ki.wert, &ablage.regeln)?;
        Some(KiBedeutung {
            wert,
            grund: ki.grund.clone(),
            gilt: ki.gilt,
        })
    });
    let erste = alle.next()?;
    alle.all(|k| k.wert == erste.wert).then_some(erste)
}

impl Aufbereiten {
    /// Legt fest, was `kurz` überall heißt; leer: nichts festgelegt.
    fn kurz_setzen(&mut self, (art, kurz): Schluessel, heisst: Vec<String>) {
        let Some(ablage) = &self.ablage else { return };
        let vorher = ablage.regeln.kurz(art).get(&kurz).cloned();
        let nachher = (!heisst.is_empty()).then(|| heisst.clone());
        if vorher == nachher {
            return;
        }
        let text = match heisst.as_slice() {
            [eine] if *eine == kurz => trf!(
                "„{kurz}“ ist keine Abkürzung",
                "“{kurz}” is not an abbreviation"
            ),
            [eine] => trf!("„{kurz}“ heißt {eine}", "“{kurz}” means {eine}"),
            _ => trf!("„{kurz}“ gelöscht", "“{kurz}” deleted"),
        };
        let gemeint = |z: &&mut KurzZeile| z.art == art && z.kurz == kurz;
        if let Some(z) = self.kurz.zeilen.iter_mut().find(gemeint) {
            z.setzen(heisst);
        }
        self.schritt(
            text,
            vec![Aenderung::Abkuerzung {
                art,
                kurz,
                vorher,
                nachher,
            }],
        );
    }

    /// Legt eine einzelne Stelle fest; `None`: wieder wie überall.
    fn kurz_stelle_setzen(&mut self, ort: &PersonOrt, wert: Option<String>) {
        let bestand = self.bestand.clone();
        let (Some(ablage), Some(g)) = (&self.ablage, self.kurz.gewaehlt.clone()) else {
            return;
        };
        let zeile = self.kurz.zeilen.iter_mut().find(|z| z.schluessel() == g);
        let Some(o) = zeile.and_then(|z| z.stellen.iter_mut().find(|s| s.person == *ort)) else {
            return;
        };
        if o.hier == wert {
            return;
        }
        let inhalt = |o: &EintragOrt| abdruck(bestand.get(&o.rel)?, vorlaeufig(&o.id)?);
        let antwort = wert.clone().map(|w| (w, AntwortArt::Bestaetigt));
        let a = stelle_antworten(&o.stelle, o.feld, antwort, ablage, &inhalt);
        o.hier = wert;
        let text = trf!("„{}“ an einer Stelle", "“{}” in one place", g.1);
        self.schritt(text, vec![a]);
    }

    /// Nein zur KI: Was die Abkürzung heißt, ist wieder offen.
    fn kurz_ki_nein(&mut self, s: &Schluessel) {
        let zeile = self.kurz.zeilen.iter_mut().find(|z| z.schluessel() == *s);
        let Some(z) = zeile.filter(|z| z.ki_ueberall) else {
            return;
        };
        let Some(ki) = z.ki.take() else { return };
        z.ki_ueberall = false;
        self.schritt(
            trf!("„{}“ heißt nicht {}", "“{}” does not mean {}", s.1, ki.wert),
            vec![Aenderung::KurzNein {
                kurz: s.1.clone(),
                wert: ki.wert,
                nein: true,
            }],
        );
    }

    fn neu_zaehlen(&mut self) {
        let (Some(n), Some(f)) = (&mut self.kurz.neu, &self.fassung) else {
            return;
        };
        let kurz = n.kurz.trim();
        let zahl = |k: &str| match (ist_wort(k), n.art) {
            (false, _) => 0,
            (_, KurzArt::Text) => zeilen_mit(&self.bestand, k).len(),
            _ => stellen_mit(&f.eintraege, n.art, k).len(),
        };
        n.stellen = zahl(kurz);
        n.mit_punkt = if n.stellen == 0 && !kurz.ends_with('.') {
            zahl(&format!("{kurz}."))
        } else {
            0
        };
    }
}

impl App {
    pub(super) fn kurz_nachricht(&mut self, n: KurzNachricht) -> Task<Message> {
        use KurzNachricht as K;
        let Some(t) = self.projekt_mut() else {
            return Task::none();
        };
        let a = &mut t.aufbereiten;
        let vorher = a.kurz.gewaehlt.clone();
        let mut melden = None;
        match n {
            K::Gescrollt { ab, hoehe } => {
                (a.kurz.liste_ab, a.kurz.liste_hoehe) = (ab, hoehe);
            }
            K::Filter(f) => a.kurz.filter = f,
            K::Waehlen(s) => a.kurz.waehlen(Some(s)),
            K::Eigenes(s, wo) => {
                a.kurz.waehlen(Some(s));
                a.kurz.eingabe.clear();
                a.kurz.eigenes = Some(wo);
            }
            K::Eingabe(text) => a.kurz.eingabe = text,
            K::Neu => {
                a.kurz.neu = Some(Neu {
                    kurz: String::new(),
                    heisst: String::new(),
                    art: KurzArt::Text,
                    stellen: 0,
                    mit_punkt: 0,
                });
            }
            K::NeuAbbrechen => a.kurz.neu = None,
            K::NeuKurz(_) | K::NeuHeisst(_) | K::NeuArt(_) => {
                if let Some(neu) = &mut a.kurz.neu {
                    match n {
                        K::NeuKurz(x) => neu.kurz = x,
                        K::NeuHeisst(x) => neu.heisst = x,
                        K::NeuArt(x) => neu.art = x,
                        _ => {}
                    }
                }
                a.neu_zaehlen();
            }
            // Ab hier wird etwas entschieden.
            _ if a.ablage.is_none() => melden = Some(NOCH_NICHT_GELADEN.t().into()),
            K::Festlegen(s, wert) => {
                a.kurz.waehlen(Some(s.clone()));
                a.kurz_setzen(s, vec![wert]);
                a.kurz.eigenes = None;
            }
            K::EingabeFertig => {
                let wert = a.kurz.eingabe.trim().to_owned();
                match (a.kurz.eigenes.clone(), a.kurz.gewaehlt.clone()) {
                    _ if wert.is_empty() => {
                        melden = Some(
                            tr!(
                                "Bitte erst etwas eintragen.",
                                "Please enter something first."
                            )
                            .into(),
                        )
                    }
                    (Some(Eigenes::Alle), Some(s)) => a.kurz_setzen(s, vec![wert]),
                    (Some(Eigenes::Stelle(ort)), _) => a.kurz_stelle_setzen(&ort, Some(wert)),
                    _ => {}
                }
                if melden.is_none() {
                    a.kurz.eigenes = None;
                    a.kurz.eingabe.clear();
                }
            }
            K::Stelle(ort, wert) => a.kurz_stelle_setzen(&ort, wert),
            K::KiNein(s) => a.kurz_ki_nein(&s),
            K::Loeschen => {
                if let Some((art, kurz)) = a.kurz.gewaehlt.clone() {
                    let vorgabe = mitgeliefert(art, &kurz);
                    let vorgabe = vorgabe.iter().map(|w| (*w).to_owned()).collect();
                    a.kurz_setzen((art, kurz), vorgabe);
                }
            }
            K::NeuFertig => {
                let Some(neu) = a.kurz.neu.clone() else {
                    return Task::none();
                };
                let (kurz, heisst) = (neu.kurz.trim().to_owned(), neu.heisst.trim().to_owned());
                if !ist_wort(&kurz) {
                    melden = Some(
                        tr!(
                            "Eine Abkürzung ist ein einzelnes Wort, zum Beispiel „Häck.“.",
                            "An abbreviation is a single word, for example “Häck.”."
                        )
                        .into(),
                    );
                } else if heisst.is_empty() {
                    melden = Some(trf!(
                        "Bitte eintragen, was „{kurz}“ heißt.",
                        "Please enter what “{kurz}” means."
                    ));
                } else {
                    let s = (neu.art, kurz);
                    a.kurz_setzen(s.clone(), vec![heisst]);
                    a.kurz.waehlen(Some(s));
                    a.kurz.filter = Filter::Alle;
                }
            }
        }
        if a.kurz.gewaehlt != vorher {
            a.stellen_ab = 0.0;
            // Ein Ausschnitt, der fehlte, bekommt eine neue Gelegenheit.
            a.bilder.retain(|_, b| b.is_ok());
        }
        if let Some(text) = melden {
            self.melden(text, false, None);
        }
        Task::none()
    }

    pub(super) fn kurz_taste(&mut self, taste: Taste) -> Task<Message> {
        let Some(t) = self.projekt_mut() else {
            return Task::none();
        };
        let k = &mut t.aufbereiten.kurz;
        let vorher = k.gewaehlt.clone();
        match taste {
            Taste::Hoch => k.springen(-1, |_| true),
            Taste::Runter => k.springen(1, |_| true),
            Taste::Weiter => k.springen(1, |z| z.festgelegt == Festgelegt::Offen),
            Taste::Ja => {
                let ki = k
                    .auswahl()
                    .and_then(|z| Some((z.schluessel(), z.ki.clone()?)));
                if let Some((s, ki)) = ki {
                    return self.kurz_nachricht(KurzNachricht::Festlegen(s, ki.wert));
                }
            }
            Taste::Nein => {
                if let Some(s) = k
                    .auswahl()
                    .filter(|z| z.ki_ueberall)
                    .map(KurzZeile::schluessel)
                {
                    return self.kurz_nachricht(KurzNachricht::KiNein(s));
                }
            }
        }
        if k.gewaehlt == vorher {
            return Task::none();
        }
        let ziel = k.ziel_der_wahl();
        t.aufbereiten.stellen_ab = 0.0;
        t.aufbereiten.bilder.retain(|_, b| b.is_ok());
        ziel.map_or_else(Task::none, |y| {
            iced::widget::operation::scroll_to(
                super::abkuerzungen_ansicht::LISTE,
                iced::widget::operation::AbsoluteOffset {
                    x: None,
                    y: Some(y),
                },
            )
        })
    }
}

/// Die ganze Angabe an dieser Stelle, wenn die Abkürzung `wert` heißt.
pub(super) fn an_der_stelle(z: &KurzZeile, o: &KurzOrt, wert: &str, a: &Ablage) -> String {
    ausgeschrieben(&o.stelle.geschrieben, z.art, &z.kurz, wert, &a.regeln)
}

fn ort_umbenennen(o: &mut PersonOrt, rel: &str, ids: &[(String, String)]) {
    if o.eintrag.rel == rel
        && let Some((_, neu)) = ids.iter().find(|(alt, _)| *alt == o.eintrag.id)
    {
        o.eintrag.id = neu.clone();
    }
}
