//! Fenster „Von der KI“ in „Prüfen“: alles, was die KI im Projekt eingetragen hat und noch niemand
//! geprüft hat, das Unsichere zuerst. Dort lässt es sich bestätigen, ändern und ablehnen.
//!
//! Vier Quellen: Einträge mit Feldern der KI (`von_ki`), Antworten der KI zu fehlenden Angaben
//! ([`crate::aufbereiten::fragen::Ki`]) und zu Abkürzungen im ganzen Projekt, und Namen, die sie zu unsicheren Stellen nennt
//! (`ki_vorschlag`).

use std::collections::{BTreeMap, HashSet};

use gestalt::{halbfett, stil};
use iced::widget::{Column, Row, button, column, container, row, scrollable, space, text};
use iced::{Alignment, Element, Length, Task};
use lesepult_kern::aufbereiten::EintragOrt;
use lesepult_kern::aufbereiten::antworten::GemeintFeld;
use lesepult_kern::eintragsarten::{bestaetigen, etwas_von_ki};

use lesepult_kern::seite::{Seite, SeitenStand};
use lesepult_kern::zusatz::ZusatzId;
use serde_json::{Map, Value};

use crate::app::{App, Dialog, Message, Workspace};
use crate::aufbereiten::abkuerzungen::{KurzNachricht, Schluessel};
use crate::aufbereiten::anzeige;
use crate::aufbereiten::fragen::{Wahl, datum_lang};
use crate::aufbereiten::{AufbereitenNachricht, senden};
use crate::projekt::ProjektTab;
use crate::task::blockierend;
use crate::zusaetze::eintraege as zusatz;

/// So viele Karten zeigt das Fenster auf einmal.
const HOECHSTENS: usize = 200;

#[derive(Debug, Clone)]
pub enum KiNachricht {
    Zeigen(bool),
    /// „Stimmt“
    Ja(String),
    /// „Stimmt nicht“
    Nein(String),
    Aendern(String),
    Tippen(String),
    Uebernehmen,
    Abbrechen,
    /// An die Stelle springen.
    Hin(String),
    Gespeichert {
        tab: u64,
        schluessel: String,
        ergebnis: Result<bool, String>,
    },
}

fn m(n: KiNachricht) -> Message {
    Message::KiListe(n)
}

#[derive(Debug, Default)]
pub struct KiListe {
    aendern: Option<(String, String)>,
    /// Einträge, deren Bestätigung gerade geschrieben wird.
    unterwegs: HashSet<String>,
    fehler: Option<String>,
    /// Zahl der Posten auf den Seiten und der Stand, für den sie gilt.
    seiten: (Option<Stand>, usize),
}

/// Bestand, offene Seite und ihre Änderungen.
type Stand = (u64, Option<(String, u64)>);

#[derive(Debug, Clone, PartialEq)]
pub enum Art {
    /// Felder in einem Eintrag, mit seinem Platz und Inhalt.
    Eintrag { platz: usize, inhalt: Value },
    /// Antwort auf eine Frage in „Aufbereiten“.
    Antwort {
        ort: EintragOrt,
        punkt: String,
        aenderbar: bool,
    },
    /// Was eine Abkürzung überall heißt.
    Abkuerzung(Schluessel),
    /// Name zu einer unsicheren Stelle; entschieden wird an der Stelle.
    Name,
}

/// Etwas von der KI, das noch zu prüfen ist.
#[derive(Debug, Clone, PartialEq)]
pub struct Posten {
    pub schluessel: String,
    pub rel: String,
    /// Nummer der ersten Zeile.
    pub zeile: Option<i64>,
    pub titel: String,
    pub text: String,
    pub grund: Option<String>,
    /// Die KI war unsicher: Es zählt noch nicht.
    pub unsicher: bool,
    pub art: Art,
}

/// Was die KI in ein Objekt (Eintrag, Person, Listenzeile) geschrieben hat.
fn felder_text(o: &Map<String, Value>) -> String {
    let Some(l) = o.get("von_ki").and_then(Value::as_array) else {
        return String::new();
    };
    let wert = |k: &str| {
        let werte = o.get("werte").and_then(|w| w.get(k));
        let v = o.get(k).or(werte)?;
        v.as_str()
            .map(str::to_owned)
            .or_else(|| v.as_i64().map(|n| n.to_string()))
            .filter(|t| !t.is_empty())
    };
    let namen = l.iter().filter_map(Value::as_str);
    let teile: Vec<String> = namen
        .filter(|k| *k != "rolle")
        .filter_map(|k| {
            let w = wert(k)?;
            Some(if k == "datum" { datum_lang(&w) } else { w })
        })
        .collect();
    let rolle = o.get("rolle").and_then(Value::as_str);
    match (rolle, teile.is_empty()) {
        (Some(r), true) => anzeige::rolle(r).to_owned(),
        (Some(r), false) => format!("{}: {}", anzeige::rolle(r), teile.join(" ")),
        (None, _) => teile.join(", "),
    }
}

fn aus_eintraegen(rel: &str, s: &Seite, aus: &mut Vec<Posten>) {
    for (platz, kurz) in s.eintraege().iter().enumerate() {
        let Some(e) = s.doc()["eintraege"].get(platz) else {
            continue;
        };
        let Some(o) = e.as_object().filter(|o| etwas_von_ki(o)) else {
            continue;
        };
        let listen = o.get("listen").and_then(Value::as_object);
        let personen = o.get("personen").and_then(Value::as_array);
        let teile: Vec<String> = std::iter::once(o)
            .chain(personen.into_iter().flatten().filter_map(Value::as_object))
            .chain(
                listen
                    .into_iter()
                    .flat_map(|l| l.values().filter_map(Value::as_array).flatten())
                    .filter_map(Value::as_object),
            )
            .map(felder_text)
            .filter(|t| !t.is_empty())
            .collect();
        let text = teile.join("\n");
        let art = o.get("art").and_then(Value::as_str).unwrap_or_default();
        let datum = o.get("datum").and_then(Value::as_str).unwrap_or_default();
        let titel = [anzeige::art(art), &datum_lang(datum)]
            .into_iter()
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>()
            .join(", ");
        aus.push(Posten {
            schluessel: format!("eintrag:{rel}#{platz}"),
            rel: rel.to_owned(),
            zeile: kurz.zeilen.first().copied(),
            titel,
            unsicher: text.contains("[?"),
            text,
            grund: None,
            art: Art::Eintrag {
                platz,
                inhalt: e.clone(),
            },
        });
    }
}

fn aus_stellen(rel: &str, s: &Seite, aus: &mut Vec<Posten>) {
    if s.stand_der_seite() == SeitenStand::Geprueft {
        return;
    }
    for zi in 0..s.zeilen_anzahl() {
        let Some(z) = s.zeile(zi) else { continue };
        let n = z.get("n").and_then(Value::as_i64);
        let stellen = z.get("unsicher").and_then(Value::as_array);
        for (k, u) in stellen.into_iter().flatten().enumerate() {
            let ki = |f: &str| u.get("ki_vorschlag")?.get(f)?.as_str();
            let Some(name) = ki("name") else { continue };
            let stelle = u.get("stelle").and_then(Value::as_str).unwrap_or_default();
            aus.push(Posten {
                schluessel: format!("name:{rel}#{zi}#{k}"),
                rel: rel.to_owned(),
                zeile: n,
                titel: tr!("Name an unsicherer Stelle", "Name at an unclear passage").into(),
                text: format!("{stelle} → {name}"),
                grund: ki("grund").map(str::to_owned),
                unsicher: true,
                art: Art::Name,
            });
        }
    }
}

fn feldname(f: GemeintFeld) -> &'static str {
    match f {
        GemeintFeld::Vorname => tr!("Vorname", "First name"),
        GemeintFeld::Name => tr!("Nachname", "Last name"),
        GemeintFeld::Beruf => tr!("Beruf", "Occupation"),
        GemeintFeld::Hausnummer => tr!("Hausnummer", "House number"),
        GemeintFeld::Datum => tr!("Datum", "Date"),
        GemeintFeld::Wohnt => tr!("Wohnt in diesem Haus", "Lives in this house"),
        GemeintFeld::Gebaeude => tr!("Gebäude", "Building"),
        GemeintFeld::Zaehlung | GemeintFeld::Aufnahme => tr!("Angabe", "Detail"),
    }
}

fn aus_fragen(t: &ProjektTab, aus: &mut Vec<Posten>) {
    for z in t.aufbereiten.alle_zeilen() {
        for p in &z.punkte {
            let Some(ki) = &p.ki else { continue };
            let v = &ki.vorschlag;
            let wert = match v.feld {
                GemeintFeld::Datum => datum_lang(&v.wert),
                GemeintFeld::Wohnt if v.wert == "ja" => tr!("ja", "yes").into(),
                GemeintFeld::Wohnt => tr!("nein", "no").into(),
                _ => v.wert.clone(),
            };
            let stelle = t.aufbereiten.stellen_von(&p.schluessel);
            let da = stelle.first().map_or("", |s| s.geschrieben.as_str());
            let feld = feldname(v.feld);
            let text = if da.is_empty() || v.feld == GemeintFeld::Wohnt {
                format!("{feld}: {wert}")
            } else {
                format!("{feld}: {da} → {wert}")
            };
            aus.push(Posten {
                schluessel: p.schluessel.clone(),
                rel: z.ort.rel.clone(),
                zeile: z.zeilen.first().copied(),
                titel: format!("{}, {}", z.titel, z.geschrieben.join("; ")),
                text,
                grund: Some(ki.grund.clone()),
                unsicher: !ki.gilt,
                art: Art::Antwort {
                    ort: z.ort.clone(),
                    punkt: p.schluessel.clone(),
                    aenderbar: v.feld != GemeintFeld::Wohnt,
                },
            });
        }
    }
}

fn aus_abkuerzungen(t: &ProjektTab, aus: &mut Vec<Posten>) {
    for z in t.aufbereiten.abkuerzungen() {
        let Some(ki) = z.ki.as_ref().filter(|_| z.ki_ueberall) else {
            continue;
        };
        let in_eintrag = z.stellen.first().map(|o| {
            let s = &o.stelle;
            (s.eintrag.rel.clone(), s.zeilen.first().copied())
        });
        let erste = in_eintrag.or_else(|| {
            let o = z.zeilen.first()?;
            Some((o.rel.clone(), Some(o.zeile)))
        });
        let Some((rel, zeile)) = erste else { continue };
        let n = z.anzahl();
        aus.push(Posten {
            schluessel: format!("kurz:{:?}#{}", z.art, z.kurz),
            rel,
            zeile,
            titel: if n == 1 {
                tr!("Abkürzung, 1 Stelle", "Abbreviation, 1 place").into()
            } else {
                trf!("Abkürzung, {n} Stellen", "Abbreviation, {n} places")
            },
            text: format!("{} → {}", z.kurz, ki.wert),
            grund: Some(ki.grund.clone()),
            unsicher: !ki.gilt,
            art: Art::Abkuerzung(z.schluessel()),
        });
    }
}

fn von_seiten(t: &ProjektTab) -> Vec<Posten> {
    let mut aus = Vec::new();
    let offen = t.offen.as_ref();
    let bestand: BTreeMap<&str, &Seite> = (t.bestand.iter())
        .map(|(r, s)| (r.as_str(), s))
        .chain(offen.map(|o| (o.rel.as_str(), &o.seite)))
        .collect();
    let eintraege = t.projekt.zusaetze_ein().ein.contains(&ZusatzId::Eintraege);
    for (rel, s) in bestand {
        if eintraege {
            aus_eintraegen(rel, s, &mut aus);
        }
        aus_stellen(rel, s, &mut aus);
    }
    aus
}

/// Alles von der KI, das noch niemand geprüft hat; Unsicheres zuerst, sonst in der Reihenfolge der
/// Seiten.
pub fn posten(t: &ProjektTab) -> Vec<Posten> {
    let mut aus = von_seiten(t);
    aus_fragen(t, &mut aus);
    aus_abkuerzungen(t, &mut aus);
    aus.sort_by(|a, b| {
        let k = |p: &Posten| (!p.unsicher, p.rel.clone(), p.zeile);
        k(a).cmp(&k(b))
    });
    aus
}

/// Der Knopf unter „Unsicher“; nichts, wenn es nichts von der KI zu prüfen gibt. Solange die
/// Antworten in „Aufbereiten“ nicht geladen sind, steht er ohne Zahl da.
pub fn knopf(t: &ProjektTab) -> Option<Element<'_, Message>> {
    let eintraege = t.projekt.zusaetze_ein().ein.contains(&ZusatzId::Eintraege);
    let ungewiss = eintraege && !t.aufbereiten.ist_aktiv();
    let punkte = t.aufbereiten.alle_zeilen().iter().flat_map(|z| &z.punkte);
    let kurz = t.aufbereiten.abkuerzungen().iter();
    let n = t.ki_liste.seiten.1
        + punkte.filter(|p| p.ki.is_some()).count()
        + kurz.filter(|z| z.ki_ueberall && z.anzahl() > 0).count();
    let titel = if ungewiss {
        tr!("Von der KI ansehen", "View items from the AI").to_owned()
    } else {
        trf!("Von der KI ({n} zu prüfen)", "From the AI ({n} to review)")
    };
    (n > 0 || ungewiss).then(|| {
        button(text(titel).size(13))
            .padding([6, 10])
            .style(stil::knopf)
            .on_press(m(KiNachricht::Zeigen(true)))
            .into()
    })
}

fn tat<'a>(titel: &'a str, n: Option<KiNachricht>) -> Element<'a, Message> {
    button(halbfett(titel, 13))
        .padding([4, 7])
        .style(stil::flach)
        .on_press_maybe(n.map(m))
        .into()
}

fn karte<'a>(t: &ProjektTab, p: Posten) -> Element<'a, Message> {
    use KiNachricht as N;
    let l = &t.ki_liste;
    let id = || p.schluessel.clone();
    let frei = !l.unterwegs.contains(&p.schluessel);
    let wenn = |n: N| frei.then_some(n);
    let marke = if p.unsicher {
        tr!("KI, unsicher", "AI, uncertain")
    } else {
        tr!("KI, ungeprüft", "AI, not reviewed")
    };
    let seite = p.rel.rsplit('/').next().unwrap_or(&p.rel);
    let seite = seite.strip_suffix(".json").unwrap_or(seite);
    let ort = match p.zeile {
        Some(n) => trf!("{seite}, Zeile {n}", "{seite}, line {n}"),
        None => seite.to_owned(),
    };
    let unsicher = p.unsicher;
    let kopf = row![
        container(text(marke).size(11).font(stil::SANS_HALBFETT))
            .padding([1, 6])
            .style(move |th| if unsicher {
                stil::pruefen_marke(th)
            } else {
                stil::hinweis_band(th)
            }),
        button(text(ort).size(12).color(stil::BLAU_DUNKEL))
            .padding(0)
            .style(stil::flach)
            .on_press(m(N::Hin(id()))),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    let mut c = Column::new().spacing(5).push(kopf);
    if !p.titel.is_empty() {
        c = c.push(text(p.titel.clone()).size(12).style(stil::text2));
    }
    c = c.push(text(p.text.clone()).size(14).width(Length::Fill));
    if let Some(g) = &p.grund {
        c = c.push(text(g.clone()).size(12).style(stil::text2));
    }
    let taten = if let Some((_, wert)) = l.aendern.as_ref().filter(|(s, _)| *s == p.schluessel) {
        c = c.push(
            iced::widget::text_input(tr!("Was ist gemeint?", "What is meant?"), wert)
                .size(14)
                .padding([6, 8])
                .style(stil::feld)
                .on_input(|s| m(N::Tippen(s)))
                .on_submit(m(N::Uebernehmen)),
        );
        row![
            tat(tr!("Übernehmen", "Apply"), Some(N::Uebernehmen)),
            tat(tr!("Abbrechen", "Cancel"), Some(N::Abbrechen)),
        ]
    } else {
        match &p.art {
            Art::Name => row![tat(tr!("Ansehen", "View"), Some(N::Hin(id())))],
            Art::Eintrag { .. } => row![
                tat(tr!("Stimmt", "Correct"), wenn(N::Ja(id()))),
                tat(tr!("Ändern", "Edit"), Some(N::Hin(id()))),
            ],
            Art::Antwort { .. } | Art::Abkuerzung(_) => {
                let mut r = row![tat(tr!("Stimmt", "Correct"), wenn(N::Ja(id())))];
                if !matches!(p.art, Art::Antwort { aenderbar, .. } if !aenderbar) {
                    r = r.push(tat(tr!("Ändern", "Edit"), wenn(N::Aendern(id()))));
                }
                r.push(tat(tr!("Stimmt nicht", "Wrong"), wenn(N::Nein(id()))))
            }
        }
    };
    container(c.push(taten.spacing(4)))
        .padding([8, 10])
        .width(Length::Fill)
        .style(stil::karte)
        .into()
}

pub fn dialog(t: &ProjektTab) -> Element<'_, Message> {
    let alle = posten(t);
    let gesamt = alle.len();
    let mut c = Column::new().spacing(10).padding([0, 14]);
    if let Some(f) = &t.ki_liste.fehler {
        c = c.push(
            container(text(f.as_str()).size(13))
                .padding([6, 8])
                .width(Length::Fill)
                .style(stil::hinweis_band),
        );
    }
    if alle.is_empty() {
        let leer = if t.aufbereiten.rechnet_noch() {
            tr!("Wird geladen …", "Loading …")
        } else {
            tr!("Nichts zu prüfen", "Nothing to review")
        };
        c = c.push(text(leer).size(14).style(stil::text2));
    }
    let (unsicher, sicher): (Vec<_>, Vec<_>) =
        (alle.into_iter().take(HOECHSTENS)).partition(|p| p.unsicher);
    for (titel, l) in [
        (
            tr!(
                "Unsicher, zählt erst nach der Prüfung",
                "Uncertain, counts only after review"
            ),
            unsicher,
        ),
        (
            tr!(
                "Gilt schon, noch ungeprüft",
                "Already counts, not reviewed yet"
            ),
            sicher,
        ),
    ] {
        if l.is_empty() {
            continue;
        }
        c = c.push(halbfett(titel, 13));
        let mut l = l.into_iter();
        while let Some(erste) = l.next() {
            let zweite = match l.next() {
                Some(p) => karte(t, p),
                None => space().into(),
            };
            c = c.push(
                Row::new()
                    .spacing(10)
                    .push(container(karte(t, erste)).width(Length::FillPortion(1)))
                    .push(container(zweite).width(Length::FillPortion(1))),
            );
        }
    }
    if gesamt > HOECHSTENS {
        c = c.push(
            text(trf!(
                "Die ersten {HOECHSTENS} von {gesamt}.",
                "The first {HOECHSTENS} of {gesamt}."
            ))
            .size(13)
            .style(stil::text2),
        );
    }
    gestalt::dialog(
        tr!("Von der KI", "From the AI"),
        None,
        column![scrollable(c.width(Length::Fill)).height(500)].into(),
        vec![
            button(halbfett(tr!("Schließen", "Close"), 13))
                .padding([6, 12])
                .style(stil::knopf)
                .on_press(m(KiNachricht::Zeigen(false)))
                .into(),
        ],
        860.0,
        m(KiNachricht::Zeigen(false)),
    )
}

impl App {
    /// Nach jeder Nachricht: die Zahl am Knopf, wenn sich eine Seite geändert hat.
    pub(crate) fn ki_liste_abgleichen(&mut self) {
        let Some(t) = self.projekt_mut().filter(|t| t.laedt.is_none()) else {
            return;
        };
        let offen = t.offen.as_ref().map(|o| (o.rel.clone(), o.revision));
        let stand = Some((t.bestand_nr(), offen));
        if t.ki_liste.seiten.0 != stand {
            t.ki_liste.seiten = (stand, von_seiten(t).len());
        }
    }

    /// Die KI hat in „Aufbereiten“ geantwortet: Für den Knopf und das Fenster muss das geladen sein,
    /// auch wenn der Bereich nie geöffnet wurde.
    fn ki_antworten_laden(&mut self) -> Task<Message> {
        let Some(t) = self.projekt() else {
            return Task::none();
        };
        let eintraege = t.projekt.zusaetze_ein().ein.contains(&ZusatzId::Eintraege);
        if !eintraege || t.aufbereiten.ist_aktiv() {
            return Task::none();
        }
        let tab = t.id;
        self.aufbereiten_oeffnen(tab)
    }

    pub(crate) fn ki_liste_nachricht(&mut self, n: KiNachricht) -> Task<Message> {
        use KiNachricht as N;
        if let N::Gespeichert {
            tab,
            schluessel,
            ergebnis,
        } = n
        {
            if let Some(t) = self.tab_mit_id(tab) {
                t.ki_liste.unterwegs.remove(&schluessel);
                t.ki_liste.fehler = match ergebnis {
                    Ok(true) => None,
                    Ok(false) => Some(
                        tr!(
                            "Der Eintrag wurde inzwischen geändert. Bitte noch einmal ansehen.",
                            "The entry has changed in the meantime. Please look at it again."
                        )
                        .into(),
                    ),
                    Err(e) => Some(e),
                };
            }
            return Task::done(Message::ProjektPruefen);
        }
        let Some(t) = self.projekt_mut() else {
            return Task::none();
        };
        let finden = |t: &ProjektTab, s: &str| posten(t).into_iter().find(|p| p.schluessel == s);
        match n {
            N::Zeigen(true) => {
                t.ki_liste.fehler = None;
                if self.dialog.is_none() {
                    self.dialog = Some(Dialog::KiListe);
                }
                self.ki_antworten_laden()
            }
            N::Zeigen(false) => {
                t.ki_liste.aendern = None;
                if self.dialog == Some(Dialog::KiListe) {
                    self.dialog = None;
                }
                Task::none()
            }
            N::Tippen(s) => {
                if let Some((_, w)) = t.ki_liste.aendern.as_mut() {
                    *w = s;
                }
                Task::none()
            }
            N::Abbrechen => {
                t.ki_liste.aendern = None;
                Task::none()
            }
            N::Aendern(s) => {
                let wert = (t.aufbereiten.alle_zeilen().iter())
                    .flat_map(|z| &z.punkte)
                    .find(|p| p.schluessel == s)
                    .and_then(|p| Some(p.ki.as_ref()?.vorschlag.wert.clone()))
                    .or_else(|| {
                        let Art::Abkuerzung(k) = finden(t, &s)?.art else {
                            return None;
                        };
                        let mut alle = t.aufbereiten.abkuerzungen().iter();
                        let z = alle.find(|z| z.schluessel() == k)?;
                        Some(z.ki.as_ref()?.wert.clone())
                    });
                t.ki_liste.aendern = wert.map(|w| (s, w));
                Task::none()
            }
            N::Uebernehmen => {
                let Some((s, wert)) = t.ki_liste.aendern.take() else {
                    return Task::none();
                };
                self.ki_antworten(&s, Wahl::Wert(wert))
            }
            N::Nein(s) => self.ki_antworten(&s, Wahl::Nein),
            N::Ja(s) => match finden(t, &s).map(|p| (p.rel, p.art)) {
                Some((rel, Art::Eintrag { platz, inhalt })) => {
                    self.eintrag_bestaetigen(s, rel, platz, inhalt)
                }
                Some(_) => self.ki_antworten(&s, Wahl::Ja),
                None => Task::none(),
            },
            N::Hin(s) => {
                let Some(p) = finden(t, &s) else {
                    return Task::none();
                };
                self.dialog = None;
                // Einträge stehen nur in „Eintragen“.
                if matches!(p.art, Art::Eintrag { .. })
                    && self.modus_wechsel(Workspace::Eintragen)
                    && let Some(t) = self.projekt_mut()
                {
                    t.workspace = Workspace::Eintragen;
                }
                match p.zeile {
                    Some(n) => self.zeile_oeffnen(p.rel, n),
                    None => self.update(Message::SeiteOeffnen(p.rel)),
                }
            }
            N::Gespeichert { .. } => Task::none(),
        }
    }

    fn ki_antworten(&mut self, schluessel: &str, wahl: Wahl) -> Task<Message> {
        let p = self
            .projekt()
            .and_then(|t| posten(t).into_iter().find(|p| p.schluessel == schluessel));
        match p.map(|p| p.art) {
            Some(Art::Antwort { ort, punkt, .. }) => {
                self.update(senden(AufbereitenNachricht::Antworten { ort, punkt, wahl }))
            }
            Some(Art::Abkuerzung(s)) => {
                let ki = self.projekt().and_then(|t| {
                    let mut alle = t.aufbereiten.abkuerzungen().iter();
                    alle.find(|z| z.schluessel() == s)?.ki.clone()
                });
                let n = match (wahl, ki) {
                    (Wahl::Nein, _) => KurzNachricht::KiNein(s),
                    (Wahl::Wert(w), _) if !w.trim().is_empty() => {
                        KurzNachricht::Festlegen(s, w.trim().to_owned())
                    }
                    (Wahl::Ja, Some(ki)) => KurzNachricht::Festlegen(s, ki.wert),
                    _ => return Task::none(),
                };
                self.update(senden(AufbereitenNachricht::Kurz(n)))
            }
            _ => Task::none(),
        }
    }

    /// Bestätigt einen Eintrag, auf der offenen Seite wie in der Karte, sonst direkt in der Datei.
    fn eintrag_bestaetigen(
        &mut self,
        schluessel: String,
        rel: String,
        platz: usize,
        inhalt: Value,
    ) -> Task<Message> {
        let zeit = self.uhr.stempel();
        let Some(t) = self.projekt_mut() else {
            return Task::none();
        };
        if t.offen.as_ref().is_some_and(|o| o.rel == rel) {
            return self.update(zusatz::nachricht(zusatz::Nachricht::Bestaetigen(platz)));
        }
        t.ki_liste.unterwegs.insert(schluessel.clone());
        let (tab, frist, projekt) = (t.id, t.frist, t.projekt.clone());
        Task::perform(
            blockierend(move || {
                lesepult_kern::sammeln::seite_aendern(&projekt, &rel, frist, &zeit, &mut |s| {
                    let e = s.doc_mut()["eintraege"].get_mut(platz);
                    let gleich = e.filter(|e| **e == inhalt).and_then(Value::as_object_mut);
                    u32::from(gleich.is_some_and(bestaetigen))
                })
                .map(|(n, _)| n > 0)
                .map_err(|e| e.to_string())
            }),
            move |r: Result<Result<bool, String>, String>| {
                m(KiNachricht::Gespeichert {
                    tab,
                    schluessel: schluessel.clone(),
                    ergebnis: r.and_then(|x| x),
                })
            },
        )
    }
}
