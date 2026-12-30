//! Die ganze aufbereitete Fassung: aus Abschrift, Regeln und Antworten errechnet, nie
//! gespeichert.

use super::abkuerzungen::{Abkuerzung, Festgelegt, beruf, gebaeude, sammeln, vorname};
use super::antworten::{Ablage, Antwort, AntwortArt, GemeintFeld, gleiche_stelle};
use super::besitzer::Besitzerbestand;
use super::erschliessen::{Hausfund, hauptperson, haus_erschliessen, voller_name};
use super::gemeint::{Gemeint, Grund, Sicherheit, antwort_anwenden, ki_anwenden, wie_geschrieben};
use super::geschrieben::{
    Angabe, GeschriebenePerson, GeschriebenerEintrag, Herkunft, eintraege_lesen_mit,
};
use super::haushalt::{Wohnt, ist_taeufling, wohnt_nach};
use super::hausnummer::hausnummer;
use super::namen::{Namensgruppe, familienname, familiennamen, gleicher_name};
use super::personen::{Mensch, zusammenfassen};
use super::regelwerk::KurzArt;
use super::zaehlung::{Zaehlungsurteil, gruppe, urteil, zaehlung};
use super::{EintragOrt, PersonOrt};
use crate::eintragsarten::VonKi;
use crate::seite::Seite;
use regex::Regex;
use std::collections::{BTreeMap, HashMap};
use std::sync::LazyLock;

/// Platz eines Täuflings, den die Taufe nicht nennt.
pub const OHNE_PLATZ: usize = 9999;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AufbereitetePerson {
    pub ort: PersonOrt,
    pub geschrieben: GeschriebenePerson,
    pub vorname: Gemeint,
    pub name: Gemeint,
    pub beruf: Gemeint,
    pub wohnt: Wohnt,
    /// Ob die Person hier wohnt, sagt bisher nur die KI.
    pub wohnt_ki: bool,
}

impl AufbereitetePerson {
    pub fn anzeige(&self) -> String {
        let teile = [&self.vorname.wert, &self.name.wert];
        if ist_taeufling(&self.geschrieben.rolle) && self.vorname.wert.is_none() {
            return match &self.name.wert {
                Some(n) if !self.name.vermutet => format!("Kind {n} (ohne Vornamen)"),
                _ => "Kind (ohne Namen)".into(),
            };
        }
        teile
            .into_iter()
            .flatten()
            .cloned()
            .collect::<Vec<_>>()
            .join(" ")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Aufbereitet {
    pub geschrieben: GeschriebenerEintrag,
    pub hausnummer: Gemeint,
    pub zaehlung: Gemeint,
    pub datum: Gemeint,
    pub personen: Vec<AufbereitetePerson>,
    /// Zu jeder Angabe in [`GeschriebenerEintrag::gebaeude`], was gemeint ist.
    pub gebaeude: Vec<Gemeint>,
    /// Häuser, die in Frage kommen, wenn keines dasteht.
    pub hausfunde: Vec<Hausfund>,
    /// Was die KI beigetragen hat, im Eintrag selbst oder hier.
    pub ki: Option<VonKi>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Frage {
    /// Ohne Möglichkeiten: Abkürzung unbekannt.
    Abkuerzung {
        art: KurzArt,
        kurz: String,
        moeglich: Vec<String>,
        orte: Vec<PersonOrt>,
    },
    /// Eine einzelne Angabe ist nicht lesbar, passt nicht oder wurde inzwischen geändert.
    Angabe(PersonOrt, GemeintFeld),
    Ungelesen(PersonOrt, GemeintFeld),
    Hausnummer(EintragOrt),
    /// Es steht keines da, aber andere Einträge der Familie nennen eines.
    Haus {
        ort: EintragOrt,
        funde: Vec<Hausfund>,
    },
    Zaehlung {
        gruppe: String,
        urteil: Zaehlungsurteil,
    },
    Datum(EintragOrt),
    Rolle(PersonOrt),
}

impl Frage {
    /// Bleibt bei jeder Neuberechnung gleich, solange dieselbe Frage offen ist.
    pub fn schluessel(&self) -> String {
        let e = |o: &EintragOrt| format!("{}#{}", o.rel, o.id);
        let p = |o: &PersonOrt| format!("{}#{}", e(&o.eintrag), o.platz);
        let feld = |f: &GemeintFeld| format!("{f:?}").to_lowercase();
        match self {
            Frage::Abkuerzung { art, kurz, .. } => format!("{}:{kurz}", feld(&art.feld())),
            Frage::Angabe(o, f) => format!("angabe:{}:{}", p(o), feld(f)),
            Frage::Ungelesen(o, f) => format!("ungelesen:{}:{}", p(o), feld(f)),
            Frage::Hausnummer(o) => format!("hausnummer:{}", e(o)),
            Frage::Haus { ort, .. } => format!("haus:{}", e(ort)),
            Frage::Zaehlung { gruppe, .. } => format!("zaehlung:{gruppe}"),
            Frage::Datum(o) => format!("datum:{}", e(o)),
            Frage::Rolle(o) => format!("rolle:{}", p(o)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Fassung {
    pub eintraege: Vec<Aufbereitet>,
    /// Immer aus dem ganzen Projekt.
    pub menschen: Vec<Mensch>,
    /// Nach Art gruppiert.
    pub fragen: Vec<Frage>,
    /// Alle Abkürzungen, auch die festgelegten.
    pub abkuerzungen: Vec<Abkuerzung>,
    /// Ähnlich geschriebene Familiennamen im ganzen Projekt. Kein Eintrag wird deshalb gefragt:
    /// Ob es derselbe Name ist, klärt der Vergleich der Personen.
    pub schreibweisen: Vec<Namensgruppe>,
}

/// Antworten nach Eintrag.
struct Antworten<'a>(HashMap<(&'a str, &'a str), Vec<&'a Antwort>>);

impl<'a> Antworten<'a> {
    fn neu(a: &'a Ablage) -> Self {
        let mut m: HashMap<_, Vec<_>> = HashMap::new();
        for (rel, s) in &a.seiten {
            for x in &s.antworten {
                m.entry((rel.as_str(), x.eintrag.as_str()))
                    .or_default()
                    .push(x);
            }
        }
        Antworten(m)
    }

    /// Die zuletzt gegebene Antwort.
    fn eintrag(&self, o: &EintragOrt, feld: GemeintFeld) -> Option<&'a Antwort> {
        self.finden(o, None, feld)
    }

    fn person(&self, o: &PersonOrt, feld: GemeintFeld) -> Option<&'a Antwort> {
        self.finden(&o.eintrag, Some((o.platz, &o.rolle)), feld)
    }

    fn finden(
        &self,
        o: &EintragOrt,
        person: Option<(usize, &str)>,
        feld: GemeintFeld,
    ) -> Option<&'a Antwort> {
        self.0
            .get(&(o.rel.as_str(), o.id.as_str()))?
            .iter()
            .rfind(|a| a.feld == feld && gleiche_stelle(feld, a.person.as_ref(), person))
            .copied()
    }
}

pub(super) static ISO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\d{4}(-(0\d|1[0-2])(-([0-2]\d|3[01]))?)?$").unwrap());

fn datum(e: &GeschriebenerEintrag, a: Option<&Antwort>) -> Gemeint {
    let g = &e.datum;
    let roh = if ISO.is_match(&g.text) || g.herkunft == Herkunft::Abweichend {
        wie_geschrieben(g)
    } else {
        Gemeint::fragen("", Grund::Offen("kein Datum".into()))
    };
    antwort_anwenden(roh, g, a)
}

/// Steht am Eintrag gar keine Hausnummer?
fn ohne_nummer(e: &GeschriebenerEintrag) -> bool {
    e.hausnummer == Angabe::default()
}

/// Aus jeder Taufe ein Kind, auch wenn sie keines nennt; sein Nachname ist der des Vaters.
fn kind_ergaenzen(e: &mut Aufbereitet) {
    if e.geschrieben.art != "Taufe" {
        return;
    }
    if !e
        .personen
        .iter()
        .any(|p| ist_taeufling(&p.geschrieben.rolle))
    {
        let ort = PersonOrt {
            eintrag: e.geschrieben.ort.clone(),
            platz: OHNE_PLATZ,
            rolle: "Täufling".into(),
        };
        let leer = Gemeint::klar("", Grund::WieGeschrieben);
        e.personen.push(AufbereitetePerson {
            geschrieben: GeschriebenePerson {
                id: None,
                rolle: ort.rolle.clone(),
                rolle_name: ort.rolle.clone(),
                folge: None,
                werte: Vec::new(),
                ort: ort.clone(),
                bezeichnung: Angabe::default(),
                vorname: Angabe::default(),
                name: Angabe::default(),
                beruf: Angabe::default(),
                stand: Angabe::default(),
                herkunft: Angabe::default(),
            },
            ort,
            vorname: leer.clone(),
            name: leer.clone(),
            beruf: leer,
            wohnt: Wohnt::Ja,
            wohnt_ki: false,
        });
    }
    let vater = e
        .personen
        .iter()
        .find(|p| p.geschrieben.rolle.eq_ignore_ascii_case("vater"));
    let Some(vom_vater) = vater.filter(|v| v.name.wert.is_some()).map(|v| Gemeint {
        grund: Grund::VomVater,
        sicherheit: Sicherheit::Klar,
        vermutet: true,
        alte_antwort: None,
        ..v.name.clone()
    }) else {
        return;
    };
    for p in &mut e.personen {
        if ist_taeufling(&p.geschrieben.rolle)
            && p.name.wert.is_none()
            && p.name.sicherheit == Sicherheit::Klar
            && p.name.grund != Grund::Nutzer
        {
            p.name = vom_vater.clone();
        }
    }
}

/// Was die KI beigetragen hat: Felder im Eintrag, Geltendes ohne Prüfung und Bestätigtes.
fn von_ki(a: &Aufbereitet, ablage: &Ablage, antworten: &Antworten) -> Option<VonKi> {
    let ort = &a.geschrieben.ort;
    let personen = a.personen.iter();
    let offen = personen
        .flat_map(|p| [&p.vorname, &p.name, &p.beruf])
        .chain([&a.hausnummer, &a.datum])
        .chain(&a.gebaeude)
        .any(|g| g.grund.von_ki())
        || a.personen.iter().any(|p| p.wohnt_ki);
    let vorschlaege = ablage.vorschlaege.get(&ort.rel);
    let mut meine = vorschlaege
        .into_iter()
        .flat_map(|s| &s.vorschlaege)
        .filter(|v| v.eintrag == ort.id)
        .filter(|v| {
            let person = v.person.as_ref().map(|(n, r)| (*n, r.as_str()));
            let antwort = antworten.finden(ort, person, v.feld);
            match antwort {
                Some(x) => x.art == AntwortArt::Bestaetigt && x.wert == v.wert,
                None => v.sicher && offen,
            }
        })
        .peekable();
    let im_eintrag = a.geschrieben.ki.as_ref();
    if im_eintrag.is_none() && !offen && meine.peek().is_none() {
        return None;
    }
    Some(VonKi {
        programm: im_eintrag
            .and_then(|k| k.programm.clone())
            .or_else(|| meine.find_map(|v| v.programm.clone())),
        geprueft: !offen && im_eintrag.is_none_or(|k| k.geprueft),
    })
}

impl Fassung {
    /// Einträge der Seite `rel` haben statt vorläufiger jetzt eigene ids.
    pub fn umbenennen(&mut self, rel: &str, ids: &[(String, String)]) {
        let eintraege = self.eintraege.iter_mut().flat_map(|e| {
            let personen = e.personen.iter_mut().map(|p| &mut p.ort.eintrag);
            let g = &mut e.geschrieben;
            let gebaeude = g.gebaeude.iter_mut().map(|(o, _)| &mut o.eintrag);
            personen.chain(gebaeude).chain([&mut g.ort])
        });
        let menschen = self.menschen.iter_mut().flat_map(|m| &mut m.nennungen);
        let orte = eintraege.chain(menschen.map(|n| &mut n.eintrag));
        for o in orte.filter(|o| o.rel == rel) {
            if let Some((_, neu)) = ids.iter().find(|(alt, _)| *alt == o.id) {
                o.id = neu.clone();
            }
        }
    }
}

/// Errechnet die Fassung. `umfang` ist ein Ordner und beschränkt nur Einträge und
/// Fragen; Schreibweisen, Häuser und Personen vergleicht die Berechnung immer im ganzen Projekt.
pub fn berechnen(
    bestand: &BTreeMap<String, Seite>,
    ablage: &Ablage,
    besitzer: Option<&Besitzerbestand>,
    umfang: Option<&str>,
) -> Fassung {
    let regeln = &ablage.regeln;
    let antworten = Antworten::neu(ablage);
    let aufnahme = |o: &EintragOrt| {
        antworten
            .eintrag(o, GemeintFeld::Aufnahme)
            .map(|a| a.art != AntwortArt::Abgelehnt)
    };
    let geschrieben = eintraege_lesen_mit(bestand, &ablage.arten, &aufnahme, &|o, person, feld| {
        antworten
            .finden(o, person, feld)
            .filter(|a| a.art != AntwortArt::Abgelehnt && a.geschrieben.is_empty())
            .map(|a| a.wert.clone())
    });
    let gruppen = familiennamen(&geschrieben, regeln);

    let mut alle: Vec<Aufbereitet> = geschrieben
        .into_iter()
        .map(|e| {
            let personen = e
                .personen
                .iter()
                .map(|p| {
                    let fertig = |g: Gemeint, a: &Angabe, f: GemeintFeld| {
                        let g = antwort_anwenden(g, a, antworten.person(&p.ort, f));
                        ki_anwenden(g, ablage.vorschlag(&e.ort, Some(&p.ort), f, &a.text))
                    };
                    let rolle = Angabe {
                        text: p.ort.rolle.clone(),
                        ..Angabe::default()
                    };
                    let im_haus = antworten
                        .person(&p.ort, GemeintFeld::Wohnt)
                        .filter(|a| a.geschrieben == rolle.text)
                        .map(|a| {
                            if a.wert == "ja" {
                                Wohnt::Ja
                            } else {
                                Wohnt::Nein
                            }
                        });
                    let mut wohnt = im_haus.unwrap_or_else(|| wohnt_nach(&ablage.arten, &e, p));
                    let sagt_ki = ablage
                        .vorschlag(&e.ort, Some(&p.ort), GemeintFeld::Wohnt, &rolle.text)
                        .filter(|v| v.sicher && wohnt == Wohnt::Fragen);
                    if let Some(v) = sagt_ki {
                        wohnt = if v.wert == "ja" {
                            Wohnt::Ja
                        } else {
                            Wohnt::Nein
                        };
                    }
                    AufbereitetePerson {
                        ort: p.ort.clone(),
                        vorname: fertig(
                            vorname(&p.vorname, regeln),
                            &p.vorname,
                            GemeintFeld::Vorname,
                        ),
                        name: fertig(
                            familienname(&p.name, regeln, &[]),
                            &p.name,
                            GemeintFeld::Name,
                        ),
                        beruf: fertig(beruf(&p.beruf, regeln), &p.beruf, GemeintFeld::Beruf),
                        wohnt,
                        wohnt_ki: sagt_ki.is_some(),
                        geschrieben: p.clone(),
                    }
                })
                .collect();
            let mut nummer = antwort_anwenden(
                hausnummer(&e.hausnummer),
                &e.hausnummer,
                antworten.eintrag(&e.ort, GemeintFeld::Hausnummer),
            );
            let vorschlag = |f, a: &Angabe| ablage.vorschlag(&e.ort, None, f, &a.text);
            nummer = ki_anwenden(nummer, vorschlag(GemeintFeld::Hausnummer, &e.hausnummer));
            let gebaeude = (e.gebaeude.iter())
                .map(|(o, a)| {
                    let antwort = antworten.person(o, GemeintFeld::Gebaeude);
                    let g = antwort_anwenden(gebaeude(a, regeln), a, antwort);
                    let v = ablage.vorschlag(&e.ort, Some(o), GemeintFeld::Gebaeude, &a.text);
                    ki_anwenden(g, v)
                })
                .collect();
            // Wo nichts dasteht, bleibt auch eine Antwort eine Vermutung.
            nummer.vermutet |= ohne_nummer(&e) && nummer.wert.is_some();
            let mut a = Aufbereitet {
                datum: ki_anwenden(
                    datum(&e, antworten.eintrag(&e.ort, GemeintFeld::Datum)),
                    vorschlag(GemeintFeld::Datum, &e.datum),
                ),
                hausnummer: nummer,
                zaehlung: Gemeint::klar("", Grund::WieGeschrieben),
                personen,
                gebaeude,
                hausfunde: Vec::new(),
                ki: None,
                geschrieben: e,
            };
            a.ki = von_ki(&a, ablage, &antworten);
            kind_ergaenzen(&mut a);
            a
        })
        .collect();

    // Zählung, für jede Gruppe gemeinsam beurteilt.
    let mut paare: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    for a in &alle {
        let Some(nr) = a
            .hausnummer
            .wert
            .as_ref()
            .filter(|_| !a.hausnummer.vermutet)
        else {
            continue;
        };
        let liste = paare.entry(gruppe(&a.geschrieben)).or_default();
        for p in a.personen.iter().filter(|p| p.wohnt.im_haus()) {
            let n = &p.name;
            if let Some(name) = n
                .wert
                .as_ref()
                .filter(|_| !n.unsicher && !n.vermutet && !n.namenshilfe)
            {
                liste.push((nr.clone(), name.clone()));
            }
        }
    }
    let urteile: BTreeMap<String, Zaehlungsurteil> = paare
        .into_iter()
        .map(|(g, p)| (g, urteil(&p, besitzer, regeln)))
        .collect();
    for a in &mut alle {
        let g = zaehlung(
            &a.geschrieben,
            &a.hausnummer,
            urteile.get(&gruppe(&a.geschrieben)),
            regeln,
        );
        a.zaehlung = antwort_anwenden(
            g,
            &a.geschrieben.hausnummer,
            antworten.eintrag(&a.geschrieben.ort, GemeintFeld::Zaehlung),
        );
    }

    // Fehlende Häuser, jeweils nur unter Einträgen gleichen oder ähnlich geschriebenen Namens gesucht.
    let funde: Vec<(usize, Vec<Hausfund>)> = {
        let familie = |(n, v)| (gleicher_name(n, &gruppen), v);
        let mut nach_name: HashMap<(&str, &str), Vec<&Aufbereitet>> = HashMap::new();
        for a in &alle {
            if let Some(n) = hauptperson(a).and_then(voller_name).map(familie) {
                nach_name.entry(n).or_default().push(a);
            }
        }
        alle.iter()
            .enumerate()
            .filter(|(_, a)| ohne_nummer(&a.geschrieben))
            .filter_map(|(i, a)| {
                let n = hauptperson(a).and_then(voller_name).map(familie)?;
                let f = haus_erschliessen(a, &nach_name[&n], regeln, &gruppen);
                (!f.is_empty()).then_some((i, f))
            })
            .collect()
    };
    for (i, f) in funde {
        let a = &mut alle[i];
        let offen = a.hausnummer.grund != Grund::Nutzer;
        if let ([eines], true) = (f.as_slice(), offen)
            && !eines.schwach
            && a.hausnummer.wert.is_none()
        {
            let grund = Grund::Vermutung {
                text: format!("{} weitere Einträge der Familie", eines.orte.len()),
                orte: eines.orte.clone(),
            };
            a.hausnummer = Gemeint {
                vermutet: true,
                alte_antwort: a.hausnummer.alte_antwort.take(),
                ..Gemeint::fragen(&eines.haus, grund)
            };
        }
        // Das Haus des Funds bringt seine Zählung mit.
        if let Some(h) = f
            .iter()
            .find(|h| Some(&h.haus) == a.hausnummer.wert.as_ref())
            && a.zaehlung.grund != Grund::Nutzer
        {
            a.zaehlung = Gemeint {
                vermutet: true,
                ..Gemeint::klar(&h.zaehlung, a.hausnummer.grund.clone())
            };
        }
        a.hausfunde = f;
    }

    let menschen = zusammenfassen(&alle, regeln, besitzer);
    let dabei = |rel: &str| umfang.is_none_or(|u| rel.rsplit_once('/').map_or("", |(o, _)| o) == u);
    alle.retain(|a| dabei(&a.geschrieben.ort.rel));
    let seiten = bestand.iter().filter(|(rel, _)| dabei(rel));
    let abkuerzungen = sammeln(alle.iter(), seiten, regeln);
    // Was die KI für alle Stellen weiß, prüft ein Mensch bei den Abkürzungen, nicht je Eintrag.
    let gefragt = (abkuerzungen.iter())
        .filter(|a| a.festgelegt == Festgelegt::Offen && !a.stellen.is_empty())
        .filter(|a| regeln.ki_gilt(a.art, &a.kurz).is_none());
    let fragen = fragen(&alle, &urteile, gefragt);
    Fassung {
        eintraege: alle,
        menschen,
        fragen,
        abkuerzungen,
        schreibweisen: gruppen,
    }
}

fn fragen<'a>(
    alle: &[Aufbereitet],
    urteile: &BTreeMap<String, Zaehlungsurteil>,
    abkuerzungen: impl Iterator<Item = &'a Abkuerzung>,
) -> Vec<Frage> {
    let gefragt = |g: &Gemeint| g.sicherheit == Sicherheit::Fragen;
    // Auch was von der KI schon gilt, steht hier: Es ist noch zu prüfen.
    let offen = |g: &Gemeint| gefragt(g) || g.grund.von_ki();
    let personen = (alle.iter()).flat_map(|a| a.personen.iter().map(move |p| (a, p)));

    let mut einzeln = Vec::new();
    let mut rollen = Vec::new();
    for (a, p) in personen {
        let g = &p.geschrieben;
        for (feld, gemeint, angabe) in [
            (GemeintFeld::Vorname, &p.vorname, &g.vorname),
            (GemeintFeld::Name, &p.name, &g.name),
            (GemeintFeld::Beruf, &p.beruf, &g.beruf),
        ] {
            if !offen(gemeint) {
                continue;
            }
            if angabe.herkunft == Herkunft::Ungelesen {
                einzeln.push(Frage::Ungelesen(p.ort.clone(), feld));
                continue;
            }
            let allgemein = gemeint.alte_antwort.is_none()
                && angabe.herkunft != Herkunft::Abweichend
                && !angabe.text.is_empty();
            match feld {
                // Eine Abkürzung: Die Frage gilt allen ihren Stellen.
                GemeintFeld::Vorname if allgemein => {}
                // Was dasteht, wird in „Prüfen“ geklärt.
                GemeintFeld::Name if angabe.unsicher && gemeint.alte_antwort.is_none() => {}
                _ => einzeln.push(Frage::Angabe(p.ort.clone(), feld)),
            }
        }
        if (p.wohnt == Wohnt::Fragen || p.wohnt_ki) && a.hausnummer.wert.is_some() {
            rollen.push(Frage::Rolle(p.ort.clone()));
        }
    }

    let mut haeuser = Vec::new();
    let mut daten = Vec::new();
    let mut zaehlungen: BTreeMap<String, Zaehlungsurteil> = BTreeMap::new();
    for a in alle {
        let ort = &a.geschrieben.ort;
        let entschieden = a.hausnummer.grund == Grund::Nutzer;
        if !a.hausfunde.is_empty() && !entschieden {
            haeuser.push(Frage::Haus {
                ort: ort.clone(),
                funde: a.hausfunde.clone(),
            });
        } else if offen(&a.hausnummer) {
            haeuser.push(Frage::Hausnummer(ort.clone()));
        }
        let haus_steht = !gefragt(&a.hausnummer)
            && (a.hausfunde.is_empty() || entschieden || a.hausnummer.grund.von_ki());
        if haus_steht && gefragt(&a.zaehlung) {
            let g = gruppe(&a.geschrieben);
            let u = urteile.get(&g).cloned().unwrap_or_default();
            zaehlungen.insert(g, u);
        }
        if offen(&a.datum) {
            daten.push(Frage::Datum(ort.clone()));
        }
    }

    let kurz = abkuerzungen.filter_map(|a| {
        let orte: Vec<_> = (a.stellen.iter())
            .filter(|s| s.hier.is_none())
            .map(|s| s.ort.clone())
            .collect();
        (!orte.is_empty()).then(|| Frage::Abkuerzung {
            art: a.art,
            kurz: a.kurz.clone(),
            moeglich: a.heisst.clone(),
            orte,
        })
    });
    kurz.chain(einzeln)
        .chain(
            zaehlungen
                .into_iter()
                .map(|(gruppe, urteil)| Frage::Zaehlung { gruppe, urteil }),
        )
        .chain(haeuser)
        .chain(daten)
        .chain(rollen)
        .collect()
}
