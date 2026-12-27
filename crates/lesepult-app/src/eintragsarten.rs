//! Fenster „Eintragsarten“ (Bild 1 in `docs/superpowers/bilder/eintragsarten`): welche Arten von
//! Einträgen es im Projekt gibt, wer darin vorkommt und welche Angaben dazugehören.
//!
//! Gespeichert wird erst mit „Speichern“ ([`Arten::speichern`]). Was schon in Seiten benutzt ist,
//! lässt sich nur ausblenden, nicht löschen.

use std::sync::Arc;

use gestalt::{halbfett, hinweis, stil, t};
use iced::widget::{
    Column, Row, button, column, container, mouse_area, pick_list, row, scrollable, space,
    text_input,
};
use iced::{Alignment, Element, Length, Task, Theme, mouse};
use lesepult_kern::eintragsarten::{
    Art, Arten, Aufbereiten, Benutzt, Feld, Feldbedeutung, Form, Liste, Rolle, Rollenbedeutung, Wo,
    Wohntregel, ist_fest, vorlagen,
};
use lesepult_kern::ids::neue_id;
use lesepult_kern::speichern::SpeicherFehler;
use lesepult_kern::zusatz::ZusatzId;
use sprache::Wort;

use crate::app::{App, Dialog, Message};
use crate::projekt::ProjektTab;
use crate::task::{blockierend, blockierend_ergebnis};

/// Eintrag im Menü „Bearbeiten“.
pub const MENUE_TEXT: Wort = Wort::neu("Eintragsarten …", "Entry types …");

/// Gibt es im Projekt Einträge?
pub fn moeglich(p: &ProjektTab) -> bool {
    p.projekt.zusaetze_ein().ein.contains(&ZusatzId::Eintraege)
}

/// Teil einer Art, der sich löschen oder ausblenden lässt; die Zahl ist der Index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Teil {
    Art,
    Rolle(usize),
    Feld(usize),
    Liste(usize),
}

#[derive(Debug, Clone)]
pub enum ArtenNachricht {
    Oeffnen,
    /// Frisch von der Platte.
    Geladen(u64, Result<Box<Arten>, String>),
    Waehlen(usize),
    /// Die Vorlage mit diesem Schlüssel übernehmen.
    Vorlage(String),
    Neu,
    /// Name der Art, einer Rolle, eines Felds oder einer Liste.
    Name(Teil, String),
    Aufbereiten(Aufbereiten),
    RolleNeu,
    RolleBedeutet(usize, Option<Rollenbedeutung>),
    RolleWohnt(usize, Wohntregel),
    FeldNeu,
    FeldForm(usize, Form),
    FeldWo(usize, Wo),
    FeldBedeutet(usize, Option<Feldbedeutung>),
    ListeNeu,
    /// × : löschen, oder ausblenden, wenn es schon benutzt ist.
    Weg(Teil),
    /// Ausgeblendetes wieder zeigen.
    Zeigen(Teil),
    Speichern,
    Gespeichert(u64, Result<Box<Arten>, String>),
    Abbrechen,
}

impl ArtenNachricht {
    /// Keine Aktion des Nutzers.
    pub fn hintergrund(&self) -> bool {
        matches!(
            self,
            ArtenNachricht::Geladen(..) | ArtenNachricht::Gespeichert(..)
        )
    }
}

/// Was im Fenster gerade steht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Artenfenster {
    tab: u64,
    pub entwurf: Arten,
    wahl: usize,
    /// `None`: Noch nicht alle Seiten sind gelesen, dann gilt alles als benutzt.
    benutzt: Option<Benutzt>,
    pub fehler: Option<String>,
    speichert: bool,
}

impl Artenfenster {
    fn neu(t: &ProjektTab, entwurf: Arten) -> Artenfenster {
        let vollstaendig = t.laedt.is_none() && t.ladefehler.is_empty();
        let benutzt = vollstaendig.then(|| {
            let mut b = Benutzt::default();
            let offen = t.offen.as_ref();
            for (rel, s) in &t.bestand {
                match offen.filter(|o| o.rel == *rel) {
                    Some(o) => b.dazu(&o.seite),
                    None => b.dazu(s),
                }
            }
            b
        });
        Artenfenster {
            tab: t.id,
            entwurf,
            wahl: 0,
            benutzt,
            fehler: None,
            speichert: false,
        }
    }

    fn art(&self) -> Option<&Art> {
        self.entwurf.arten.get(self.wahl)
    }

    fn art_mut(&mut self) -> Option<&mut Art> {
        self.entwurf.arten.get_mut(self.wahl)
    }

    /// Steht schon etwas darin? Neues (ohne Schlüssel) nie.
    fn benutzt(&self, teil: Teil) -> bool {
        let Some(a) = self.art() else { return false };
        let schluessel = match teil {
            Teil::Art => &a.schluessel,
            Teil::Rolle(i) => match a.rollen.get(i) {
                Some(r) => &r.schluessel,
                None => return false,
            },
            Teil::Feld(i) => match a.felder.get(i) {
                Some(f) => &f.schluessel,
                None => return false,
            },
            Teil::Liste(i) => match a.listen.get(i) {
                Some(l) => &l.schluessel,
                None => return false,
            },
        };
        if schluessel.is_empty() || a.schluessel.is_empty() {
            return false;
        }
        let Some(b) = &self.benutzt else { return true };
        let paar = (a.schluessel.clone(), schluessel.clone());
        match teil {
            Teil::Art => b.arten.contains_key(schluessel),
            Teil::Rolle(_) => b.rollen.contains(&paar),
            Teil::Feld(_) | Teil::Liste(_) => b.felder.contains(&paar),
        }
    }

    fn dazu(&mut self, a: Art) {
        // Oben, wo man sie gleich sieht.
        self.entwurf.arten.insert(0, a);
        self.wahl = 0;
    }

    fn vorlage(&mut self, schluessel: &str) {
        let Some(mut v) = vorlagen().into_iter().find(|a| a.schluessel == schluessel) else {
            return;
        };
        let da = |a: &Art| a.schluessel == schluessel;
        if let Some(i) = self.entwurf.arten.iter().position(da) {
            if self.entwurf.arten[i].ausgeblendet {
                self.entwurf.arten[i].ausgeblendet = false;
                self.wahl = i;
                return;
            }
            // Eine zweite Art aus derselben Vorlage.
            v.schluessel.clear();
            let namen: Vec<&str> = self.entwurf.arten.iter().map(|a| a.name.as_str()).collect();
            if let Some(n) = (2..)
                .map(|n| format!("{} {n}", v.name))
                .find(|n| !namen.contains(&n.as_str()))
            {
                v.name = n;
            }
        }
        self.dazu(v);
    }

    fn bedienen(&mut self, n: ArtenNachricht) {
        use ArtenNachricht as N;
        self.fehler = None;
        match n {
            N::Waehlen(i) => self.wahl = i,
            N::Vorlage(s) => self.vorlage(&s),
            N::Neu => self.dazu(Art::default()),
            N::Weg(teil) => {
                let benutzt = self.benutzt(teil);
                self.weg(teil, benutzt);
            }
            n => {
                if let Some(a) = self.art_mut() {
                    aendern(a, n);
                }
            }
        }
    }

    fn weg(&mut self, teil: Teil, benutzt: bool) {
        if teil == Teil::Art && !benutzt {
            if self.wahl < self.entwurf.arten.len() {
                self.entwurf.arten.remove(self.wahl);
                self.wahl = self.wahl.min(self.entwurf.arten.len().saturating_sub(1));
            }
            return;
        }
        let Some(a) = self.art_mut() else { return };
        match teil {
            _ if benutzt => {
                if let Some(b) = ausgeblendet(a, teil) {
                    *b = true;
                }
            }
            Teil::Rolle(i) if i < a.rollen.len() => drop(a.rollen.remove(i)),
            Teil::Feld(i) if i < a.felder.len() => drop(a.felder.remove(i)),
            Teil::Liste(i) if i < a.listen.len() => {
                // Eine unbenutzte Liste nimmt ihre Felder mit.
                let l = Wo::Liste(a.listen.remove(i).schluessel);
                a.felder.retain(|f| f.wo != l);
            }
            _ => {}
        }
    }

    /// Der Entwurf zum Speichern: Namen ohne Rand, Neues ohne Namen fällt weg. Zwei gleiche Namen
    /// an derselben Stelle wären in den Auswahllisten nicht zu unterscheiden.
    fn fertig(&self) -> Result<Arten, String> {
        let mut e = self.entwurf.clone();
        let name = |n: &mut String, schluessel: &str| {
            *n = n.trim().to_owned();
            if n.is_empty() {
                *n = schluessel.to_owned();
            }
        };
        for a in &mut e.arten {
            name(&mut a.name, &a.schluessel);
            for r in &mut a.rollen {
                name(&mut r.name, &r.schluessel);
            }
            a.rollen.retain(|r| !r.name.is_empty());
            for f in &mut a.felder {
                f.name = f.name.trim().to_owned();
            }
            for l in &mut a.listen {
                l.name = l.name.trim().to_owned();
            }
            let ohne = a.felder.iter().any(|f| f.name.is_empty())
                || a.listen.iter().any(|l| l.name.is_empty());
            if ohne {
                return Err(trf!(
                    "In „{}“ hat ein Feld oder eine Liste noch keinen Namen.",
                    "In “{}”, a field or list has no name yet.",
                    a.name
                ));
            }
        }
        if e.arten.iter().any(|a| a.name.is_empty()) {
            return Err(tr!(
                "Eine Eintragsart hat noch keinen Namen.",
                "An entry type has no name yet."
            )
            .into());
        }
        let sichtbar = e.arten.iter().filter(|a| !a.ausgeblendet);
        let mut doppelt = zweimal(sichtbar.clone().map(|a| (String::new(), a.name.clone())));
        for a in sichtbar {
            let rollen = a.rollen.iter().filter(|r| !r.ausgeblendet);
            let felder = a.felder.iter().filter(|f| !f.ausgeblendet);
            doppelt = doppelt
                .or_else(|| zweimal(rollen.map(|r| (String::new(), r.name.clone()))))
                .or_else(|| zweimal(felder.map(|f| (f.wo.clone().into(), f.name.clone()))));
        }
        match doppelt {
            Some(n) => Err(trf!(
                "Den Namen „{n}“ gibt es zweimal.",
                "The name “{n}” is used twice."
            )),
            None => Ok(e),
        }
    }
}

fn zweimal(namen: impl Iterator<Item = (String, String)>) -> Option<String> {
    let mut da = std::collections::HashSet::new();
    let mut namen = namen;
    namen.find(|n| !da.insert(n.clone())).map(|n| n.1)
}

fn ausgeblendet(a: &mut Art, teil: Teil) -> Option<&mut bool> {
    match teil {
        Teil::Art => Some(&mut a.ausgeblendet),
        Teil::Rolle(i) => a.rollen.get_mut(i).map(|r| &mut r.ausgeblendet),
        Teil::Feld(i) => a.felder.get_mut(i).map(|f| &mut f.ausgeblendet),
        Teil::Liste(i) => a.listen.get_mut(i).map(|l| &mut l.ausgeblendet),
    }
}

fn aendern(a: &mut Art, n: ArtenNachricht) {
    use ArtenNachricht as N;
    match n {
        N::Name(teil, n) => {
            let ziel = match teil {
                Teil::Art => Some(&mut a.name),
                Teil::Rolle(i) => a.rollen.get_mut(i).map(|r| &mut r.name),
                Teil::Feld(i) => a.felder.get_mut(i).map(|f| &mut f.name),
                Teil::Liste(i) => a.listen.get_mut(i).map(|l| &mut l.name),
            };
            if let Some(z) = ziel {
                *z = n;
            }
        }
        N::Zeigen(teil) => {
            if let Some(b) = ausgeblendet(a, teil) {
                *b = false;
            }
        }
        N::Aufbereiten(x) => a.aufbereiten = x,
        N::RolleNeu => a.rollen.push(Rolle::default()),
        N::RolleBedeutet(i, b) => {
            if let Some(r) = a.rollen.get_mut(i) {
                r.bedeutet = b;
            }
        }
        N::RolleWohnt(i, w) => {
            if let Some(r) = a.rollen.get_mut(i) {
                r.wohnt = w;
            }
        }
        N::FeldNeu => a.felder.push(Feld {
            schluessel: neue_id("f-"),
            ..Feld::default()
        }),
        N::ListeNeu => {
            let schluessel = neue_id("l-");
            a.listen.push(Liste {
                schluessel: schluessel.clone(),
                ..Liste::default()
            });
            // Eine Liste ohne Feld hätte nichts zum Ausfüllen.
            a.felder.push(Feld {
                schluessel: neue_id("f-"),
                wo: Wo::Liste(schluessel),
                ..Feld::default()
            });
        }
        N::FeldForm(i, form) => {
            if let Some(f) = a.felder.get_mut(i) {
                f.form = form;
            }
        }
        N::FeldWo(i, wo) => {
            if let Some(f) = a.felder.get_mut(i) {
                if !f.bedeutet.is_none_or(|b| bedeutungen(&wo).contains(&b)) {
                    f.bedeutet = None;
                }
                f.wo = wo;
            }
        }
        N::FeldBedeutet(i, b) => {
            let Some(wo) = a.felder.get(i).map(|f| f.wo.clone()) else {
                return;
            };
            for (j, f) in a.felder.iter_mut().enumerate() {
                if j == i {
                    f.bedeutet = b;
                } else if b.is_some() && f.bedeutet == b && f.wo == wo {
                    // Jede Bedeutung gibt es an einer Stelle nur einmal.
                    f.bedeutet = None;
                }
            }
        }
        _ => {}
    }
}

/// Was ein Feld an dieser Stelle bedeuten kann.
fn bedeutungen(wo: &Wo) -> &'static [Feldbedeutung] {
    use Feldbedeutung as B;
    match wo {
        Wo::Eintrag => &[B::Haus, B::Datum, B::Gebaeude, B::Wert],
        Wo::Person => &[B::Beruf, B::Zusatz, B::Datum],
        Wo::Liste(_) => &[B::Gebaeude, B::Wert, B::Datum],
    }
}

// ---------- App ----------

impl App {
    fn artenfenster(&mut self) -> Option<&mut Artenfenster> {
        match &mut self.dialog {
            Some(Dialog::Eintragsarten(f)) => Some(f),
            _ => None,
        }
    }

    pub(crate) fn arten_nachricht(&mut self, n: ArtenNachricht) -> Task<Message> {
        use ArtenNachricht as N;
        match n {
            N::Oeffnen => {
                let Some(p) = self.projekt() else {
                    return Task::none();
                };
                if !moeglich(p) {
                    self.melden(
                        tr!(
                            "In diesem Projekt sind Einträge ausgeschaltet. Einschalten: Einstellungen › Projekt",
                            "Entries are turned off in this project. Turn them on: Settings › Project"
                        ),
                        false,
                        Some((
                            tr!("Einschalten", "Turn on"),
                            Message::EintraegeSchalten(true),
                        )),
                    );
                    return Task::none();
                }
                let (tab, daten) = (p.id, p.projekt.daten.clone());
                return Task::perform(blockierend(move || Arten::laden(&daten)), move |a| {
                    Message::Eintragsarten(N::Geladen(tab, a.map(Box::new)))
                });
            }
            N::Geladen(tab, arten) => {
                let arten = arten.and_then(|a| match &a.fehler {
                    Some(e) => Err(e.clone()),
                    None => Ok(a),
                });
                match arten {
                    Ok(a) => {
                        let Some(p) = self.tab_mit_id(tab) else {
                            return Task::none();
                        };
                        let fenster = Artenfenster::neu(p, *a);
                        if self.dialog == Some(Dialog::Einstellungen) {
                            self.dialog = None;
                        }
                        self.dialog_zeigen(Dialog::Eintragsarten(Box::new(fenster)));
                    }
                    Err(e) => self.melden(
                        trf!(
                            "Eintragsarten nicht lesbar (_eintraege/arten.json): {e}",
                            "Entry types not readable (_eintraege/arten.json): {e}"
                        ),
                        true,
                        None,
                    ),
                }
            }
            N::Speichern => {
                let zeit = self.uhr.stempel();
                let Some(f) = self.artenfenster().filter(|f| !f.speichert) else {
                    return Task::none();
                };
                let arten = match f.fertig() {
                    Ok(a) => a,
                    Err(e) => {
                        f.fehler = Some(e);
                        return Task::none();
                    }
                };
                f.speichert = true;
                let tab = f.tab;
                let Some(daten) = self.tab_mit_id(tab).map(|p| p.projekt.daten.clone()) else {
                    return Task::none();
                };
                return Task::perform(
                    blockierend_ergebnis(move || {
                        let r = arten.speichern(&daten, &zeit);
                        r.map(Box::new).map_err(|e| match e {
                            SpeicherFehler::Konflikt { .. } => tr!(
                                "Die Eintragsarten wurden inzwischen anderswo geändert. Brich ab und öffne das Fenster noch einmal.",
                                "The entry types have been changed elsewhere in the meantime. Cancel and open the window again."
                            )
                            .into(),
                            e => e.to_string(),
                        })
                    }),
                    move |r| Message::Eintragsarten(N::Gespeichert(tab, r)),
                );
            }
            N::Gespeichert(tab, Ok(arten)) => {
                if self.artenfenster().is_some_and(|f| f.tab == tab) {
                    self.dialog = None;
                }
                return self.arten_setzen(tab, *arten);
            }
            N::Gespeichert(tab, Err(e)) => match self.artenfenster().filter(|f| f.tab == tab) {
                Some(f) => {
                    f.speichert = false;
                    f.fehler = Some(e);
                }
                None => self.melden(e, true, None),
            },
            N::Abbrechen => {
                if self.artenfenster().is_some() {
                    self.dialog = None;
                }
            }
            n => {
                if let Some(f) = self.artenfenster().filter(|f| !f.speichert) {
                    f.bedienen(n);
                }
            }
        }
        Task::none()
    }

    /// Ab jetzt gelten diese Arten im Projekt.
    pub(crate) fn arten_setzen(&mut self, tab: u64, arten: Arten) -> Task<Message> {
        let Some(p) = self.tab_mit_id(tab) else {
            return Task::none();
        };
        p.projekt.arten = Arc::new(arten);
        Task::none()
    }
}

// ---------- Ansicht ----------

/// Eine Wahl in einer Auswahlliste mit ihrem Wort.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Wahl<T>(T, String);

impl<T> std::fmt::Display for Wahl<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}

fn aufbereiten_wort(a: Aufbereiten) -> &'static str {
    match a {
        Aufbereiten::Immer => tr!("immer", "always"),
        Aufbereiten::MitPersonUndHaus => {
            tr!("nur mit Person und Haus", "only with person and house")
        }
        Aufbereiten::Nie => tr!("nie", "never"),
    }
}

pub(crate) fn rollenbedeutung_wort(b: Rollenbedeutung) -> &'static str {
    use Rollenbedeutung as R;
    match b {
        R::Hauptperson => tr!("Hauptperson", "Main person"),
        R::Vater => tr!("Vater", "Father"),
        R::Mutter => tr!("Mutter", "Mother"),
        R::Braeutigam => tr!("Bräutigam", "Groom"),
        R::Braut => tr!("Braut", "Bride"),
        R::Ehepartner => tr!("Ehepartner", "Spouse"),
        R::Pate => tr!("Pate", "Godparent"),
        R::Zeuge => tr!("Zeuge", "Witness"),
        R::Besitzer => tr!("Besitzer", "Owner"),
    }
}

pub(crate) fn feldbedeutung_wort(b: Feldbedeutung) -> &'static str {
    use Feldbedeutung as B;
    match b {
        B::Haus => tr!("Haus", "House"),
        B::Datum => tr!("Datum", "Date"),
        B::Beruf => tr!("Beruf", "Occupation"),
        B::Zusatz => tr!("Zusatz", "Addition"),
        B::Gebaeude => tr!("Gebäude", "Building"),
        B::Wert => tr!("Wert", "Value"),
    }
}

fn wohnt_wort(w: Wohntregel) -> &'static str {
    match w {
        Wohntregel::Ueblich => tr!("wie üblich", "as usual"),
        Wohntregel::Ja => tr!("ja", "yes"),
        Wohntregel::Nein => tr!("nein", "no"),
        Wohntregel::Fragen => tr!("fragen", "ask"),
        Wohntregel::Offen => tr!("offen lassen", "leave open"),
    }
}

fn form_wort(f: Form) -> &'static str {
    match f {
        Form::Text => tr!("Text", "Text"),
        Form::Zahl => tr!("Zahl", "Number"),
        Form::Betrag => tr!("Betrag", "Amount"),
        Form::Datum => tr!("Datum", "Date"),
    }
}

fn m(n: ArtenNachricht) -> Message {
    Message::Eintragsarten(n)
}

fn knopf<'a>(wort: impl Into<String>, n: ArtenNachricht) -> Element<'a, Message> {
    button(halbfett(wort.into(), 13))
        .padding([6, 12])
        .style(stil::knopf)
        .on_press(m(n))
        .into()
}

fn auswahl<'a, T: Clone + PartialEq + 'a>(
    alle: impl IntoIterator<Item = (T, String)>,
    jetzt: &T,
    n: impl Fn(T) -> ArtenNachricht + 'a,
) -> Element<'a, Message> {
    let alle: Vec<Wahl<T>> = alle.into_iter().map(|(t, w)| Wahl(t, w)).collect();
    let gewaehlt = alle.iter().find(|w| w.0 == *jetzt).cloned();
    pick_list(alle, gewaehlt, move |w| m(n(w.0)))
        .width(Length::Fill)
        .text_size(14)
        .padding([6, 10])
        .style(stil::auswahl)
        .into()
}

/// „nichts Besonderes“ und die Bedeutungen.
fn mit_nichts<T: Copy>(alle: &[T], wort: fn(T) -> &'static str) -> Vec<(Option<T>, String)> {
    std::iter::once((None, tr!("nichts Besonderes", "nothing special").to_owned()))
        .chain(alle.iter().map(|b| (Some(*b), wort(*b).to_owned())))
        .collect()
}

fn namensfeld<'a>(name: &str, teil: Teil) -> Element<'a, Message> {
    text_input(tr!("Name", "Name"), name)
        .size(14)
        .padding([6, 10])
        .style(stil::feld)
        .on_input(move |x| m(ArtenNachricht::Name(teil, x)))
        .into()
}

const WEG_BREITE: f32 = 26.0;

fn weg<'a>(f: &Artenfenster, teil: Teil) -> Element<'a, Message> {
    let tipp = if f.benutzt(teil) {
        tr!(
            "Ausblenden. Löschen geht nicht, weil es schon benutzt ist; vorhandene Angaben bleiben erhalten.",
            "Hide. It cannot be deleted because it is already in use; existing details are kept."
        )
    } else {
        tr!("Löschen", "Delete")
    };
    container(hinweis(
        button(t("×"))
            .padding([2, 7])
            .style(stil::flach)
            .on_press(m(ArtenNachricht::Weg(teil))),
        tipp,
    ))
    .width(WEG_BREITE)
    .into()
}

/// „Ausgeblendet: Pate, Patin“, jedes mit einem Klick wieder da.
fn versteckt<'a>(teile: Vec<(Teil, &str)>) -> Option<Element<'a, Message>> {
    if teile.is_empty() {
        return None;
    }
    let mut r = Row::new().spacing(6).align_y(Alignment::Center).push(
        t(tr!("Ausgeblendet:", "Hidden:"))
            .size(13)
            .style(stil::gedaempft),
    );
    for (teil, name) in teile {
        r = r.push(hinweis(
            button(t(name.to_owned()).size(13))
                .padding([2, 8])
                .style(stil::chip(false))
                .on_press(m(ArtenNachricht::Zeigen(teil))),
            tr!("Wieder zeigen", "Show again"),
        ));
    }
    Some(r.wrap().into())
}

fn ueberschriften<'a>(namen: &[(&'a str, u16)]) -> Element<'a, Message> {
    let mut r = Row::new().spacing(8);
    for (n, breite) in namen {
        r = r.push(
            t(*n)
                .size(12)
                .style(stil::text2)
                .width(Length::FillPortion(*breite)),
        );
    }
    r.push(space().width(WEG_BREITE)).into()
}

fn rollen<'a>(f: &'a Artenfenster, a: &'a Art) -> Element<'a, Message> {
    use Rollenbedeutung as R;
    let mut c = Column::new()
        .spacing(6)
        .push(halbfett(tr!("Rollen", "Roles"), 14));
    if a.rollen.iter().any(|r| !r.ausgeblendet) {
        c = c.push(ueberschriften(&[
            (tr!("Name", "Name"), 4),
            (tr!("Bedeutet", "Means"), 4),
            (tr!("Wohnt im Haus", "Lives in the house"), 4),
        ]));
    }
    let alle = [
        R::Hauptperson,
        R::Vater,
        R::Mutter,
        R::Braeutigam,
        R::Braut,
        R::Ehepartner,
        R::Pate,
        R::Zeuge,
        R::Besitzer,
    ];
    let wohnt = [
        Wohntregel::Ueblich,
        Wohntregel::Ja,
        Wohntregel::Nein,
        Wohntregel::Fragen,
        Wohntregel::Offen,
    ];
    let sichtbar = a.rollen.iter().enumerate().filter(|(_, r)| !r.ausgeblendet);
    for (i, r) in sichtbar {
        let bedeutet = auswahl(
            mit_nichts(&alle, rollenbedeutung_wort),
            &r.bedeutet,
            move |b| ArtenNachricht::RolleBedeutet(i, b),
        );
        let wohnt = auswahl(
            wohnt.map(|w| (w, wohnt_wort(w).into())),
            &r.wohnt,
            move |w| ArtenNachricht::RolleWohnt(i, w),
        );
        c = c.push(
            row![
                container(namensfeld(&r.name, Teil::Rolle(i))).width(Length::FillPortion(4)),
                container(bedeutet).width(Length::FillPortion(4)),
                container(wohnt).width(Length::FillPortion(4)),
                weg(f, Teil::Rolle(i)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    }
    let weg = (a.rollen.iter().enumerate())
        .filter(|(_, r)| r.ausgeblendet)
        .map(|(i, r)| (Teil::Rolle(i), r.name.as_str()));
    c.push(versteckt(weg.collect()))
        .push(knopf(tr!("+ Rolle", "+ Role"), ArtenNachricht::RolleNeu))
        .into()
}

fn felder<'a>(f: &'a Artenfenster, a: &'a Art) -> Element<'a, Message> {
    let mut c = Column::new()
        .spacing(6)
        .push(halbfett(tr!("Felder", "Fields"), 14))
        .push(ueberschriften(&[
            (tr!("Name", "Name"), 4),
            (tr!("Form", "Form"), 3),
            (tr!("Gehört zu", "Belongs to"), 4),
            (tr!("Bedeutet", "Means"), 4),
        ]));
    let liste_wort = |l: &Liste| trf!("Liste „{}“", "List “{}”", l.name);
    for (i, feld) in a.felder.iter().enumerate().filter(|(_, x)| !x.ausgeblendet) {
        let form = auswahl(
            [Form::Text, Form::Zahl, Form::Betrag, Form::Datum].map(|x| (x, form_wort(x).into())),
            &feld.form,
            move |x| ArtenNachricht::FeldForm(i, x),
        );
        let mut orte = vec![
            (Wo::Eintrag, tr!("Eintrag", "Entry").to_owned()),
            (Wo::Person, tr!("Person", "Person").to_owned()),
        ];
        orte.extend((a.listen.iter()).map(|l| (Wo::Liste(l.schluessel.clone()), liste_wort(l))));
        // Wo schon Angaben stehen, kann das Feld nicht mehr umziehen.
        let wo: Element<'a, Message> = if ist_fest(&feld.schluessel) || f.benutzt(Teil::Feld(i)) {
            let wort = orte.into_iter().find(|o| o.0 == feld.wo).map(|o| o.1);
            container(t(wort.unwrap_or_default()).style(stil::text2))
                .padding([6, 10])
                .into()
        } else {
            auswahl(orte, &feld.wo, move |x| ArtenNachricht::FeldWo(i, x))
        };
        let bedeutet = auswahl(
            mit_nichts(bedeutungen(&feld.wo), feldbedeutung_wort),
            &feld.bedeutet,
            move |b| ArtenNachricht::FeldBedeutet(i, b),
        );
        c = c.push(
            row![
                container(namensfeld(&feld.name, Teil::Feld(i))).width(Length::FillPortion(4)),
                container(form).width(Length::FillPortion(3)),
                container(wo).width(Length::FillPortion(4)),
                container(bedeutet).width(Length::FillPortion(4)),
                weg(f, Teil::Feld(i)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    }
    let versteckte = (a.felder.iter().enumerate())
        .filter(|(_, x)| x.ausgeblendet)
        .map(|(i, x)| (Teil::Feld(i), x.name.as_str()));
    c = c.push(versteckt(versteckte.collect())).push(
        row![
            knopf(tr!("+ Feld", "+ Field"), ArtenNachricht::FeldNeu),
            hinweis(
                knopf(tr!("+ Liste", "+ List"), ArtenNachricht::ListeNeu),
                tr!(
                    "Für Angaben, die sich in einem Eintrag wiederholen, etwa mehrere Gebäude mit je einem Wert",
                    "For details that repeat within an entry, such as several buildings each with a value"
                ),
            ),
        ]
        .spacing(8),
    );
    if !a.listen.is_empty() {
        c = c
            .push(space().height(8))
            .push(halbfett(tr!("Listen", "Lists"), 14));
        for (i, l) in a.listen.iter().enumerate().filter(|(_, l)| !l.ausgeblendet) {
            c = c.push(
                row![
                    container(namensfeld(&l.name, Teil::Liste(i))).width(240),
                    weg(f, Teil::Liste(i))
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            );
        }
        let versteckte = (a.listen.iter().enumerate())
            .filter(|(_, x)| x.ausgeblendet)
            .map(|(i, x)| (Teil::Liste(i), x.name.as_str()));
        c = c.push(versteckt(versteckte.collect()));
    }
    c.into()
}

fn bearbeiten<'a>(f: &'a Artenfenster) -> Element<'a, Message> {
    let Some(a) = f.art() else {
        return t(tr!(
            "Wähle links eine Eintragsart oder eine Vorlage.",
            "Choose an entry type or a template on the left."
        ))
        .style(stil::text2)
        .into();
    };
    let name = text_input(
        tr!("Name der Eintragsart", "Name of the entry type"),
        &a.name,
    )
    .size(15)
    .font(stil::SANS_HALBFETT)
    .padding([6, 10])
    .style(stil::feld)
    .on_input(|x| m(ArtenNachricht::Name(Teil::Art, x)));
    let wird = auswahl(
        [
            Aufbereiten::Immer,
            Aufbereiten::MitPersonUndHaus,
            Aufbereiten::Nie,
        ]
        .map(|x| (x, aufbereiten_wort(x).into())),
        &a.aufbereiten,
        ArtenNachricht::Aufbereiten,
    );
    let titel = |s: &'static str| t(s).size(12).style(stil::text2);
    let art_weg = if a.ausgeblendet {
        knopf(
            tr!("Wieder zeigen", "Show again"),
            ArtenNachricht::Zeigen(Teil::Art),
        )
    } else if f.benutzt(Teil::Art) {
        knopf(
            tr!("Eintragsart ausblenden", "Hide entry type"),
            ArtenNachricht::Weg(Teil::Art),
        )
    } else {
        knopf(
            tr!("Eintragsart löschen", "Delete entry type"),
            ArtenNachricht::Weg(Teil::Art),
        )
    };
    column![
        row![
            column![titel(tr!("Name", "Name")), name]
                .spacing(4)
                .width(Length::FillPortion(5)),
            column![titel(tr!("Wird aufbereitet", "Is prepared")), wird]
                .spacing(4)
                .width(Length::FillPortion(4)),
        ]
        .spacing(12),
        rollen(f, a),
        t(tr!(
            "Vorname und Name hat jede Person immer.",
            "Every person always has a first and last name."
        ))
        .size(13)
        .style(stil::gedaempft),
        felder(f, a),
        container(t(tr!(
            "„Aufbereiten“ kennt bisher nur die mitgelieferten Eintragsarten. Eigene Arten und Felder folgen in einer späteren Version.",
            "“Prepare entries” only knows the built-in entry types so far. Your own types and fields will follow in a later version."
        )))
        .padding([9, 12])
        .width(Length::Fill)
        .style(|_: &Theme| container::Style {
            background: Some(stil::BLAU_GRUND.into()),
            border: stil::rand(stil::BLAU_GRUND, 0.0, 8.0),
            ..Default::default()
        }),
        art_weg,
    ]
    .spacing(14)
    .into()
}

fn uebersicht(f: &Artenfenster) -> Element<'_, Message> {
    let mut c = Column::new()
        .spacing(7)
        .push(halbfett(tr!("In diesem Projekt", "In this project"), 13));
    for (i, a) in f.entwurf.arten.iter().enumerate() {
        let zahl = f.benutzt.as_ref().map(|b| {
            let n = b.arten.get(&a.schluessel).copied().unwrap_or(0);
            match n {
                0 => tr!("keine Einträge", "no entries").to_owned(),
                1 => tr!("1 Eintrag", "1 entry").to_owned(),
                n => trf!("{n} Einträge", "{n} entries"),
            }
        });
        let unter = match (a.ausgeblendet, zahl) {
            (true, Some(z)) => trf!("ausgeblendet, {z}", "hidden, {z}"),
            (true, None) => tr!("ausgeblendet", "hidden").to_owned(),
            (false, z) => z.unwrap_or_default(),
        };
        let name = if a.name.trim().is_empty() {
            tr!("Neue Eintragsart", "New entry type")
        } else {
            &a.name
        };
        let mut zeilen = Column::new().spacing(2).push(halbfett(name, 14));
        if !unter.is_empty() {
            zeilen = zeilen.push(t(unter).size(13).style(stil::text2));
        }
        c = c.push(
            mouse_area(
                container(zeilen)
                    .padding([8, 11])
                    .width(Length::Fill)
                    .style(stil::auswahl_karte(f.wahl == i)),
            )
            .on_press(m(ArtenNachricht::Waehlen(i)))
            .interaction(mouse::Interaction::Pointer),
        );
    }
    c = c
        .push(knopf(
            tr!("+ Leere Eintragsart", "+ Empty entry type"),
            ArtenNachricht::Neu,
        ))
        .push(space().height(6))
        .push(halbfett(tr!("Aus einer Vorlage", "From a template"), 13));
    let mut r = Row::new().spacing(6);
    for v in vorlagen() {
        // Was es schon gibt und sichtbar ist, braucht niemand als Vorlage.
        let da = |a: &Art| a.schluessel == v.schluessel && !a.ausgeblendet;
        if f.entwurf.arten.iter().any(da) {
            continue;
        }
        r = r.push(knopf(
            format!("+ {}", v.name),
            ArtenNachricht::Vorlage(v.schluessel),
        ));
    }
    c.push(r.wrap().vertical_spacing(6)).into()
}

pub(crate) fn dialog(f: &Artenfenster) -> Element<'_, Message> {
    let hoehe = 470;
    let mut inhalt = column![
        t(tr!(
            "Gelten für dieses Projekt. Die Abschrift ändert sich dadurch nicht.",
            "These apply to this project. They do not change the transcription."
        ))
        .style(stil::text2),
        row![
            container(scrollable(container(uebersicht(f)).padding([0, 14])).height(hoehe))
                .width(270),
            container(scrollable(container(bearbeiten(f)).padding(14)).height(hoehe))
                .width(Length::Fill)
                .style(stil::karte),
        ]
        .spacing(14),
    ]
    .spacing(14);
    if let Some(e) = &f.fehler {
        inhalt = inhalt.push(t(e.as_str()).color(stil::ROT));
    }
    let speichern = button(halbfett(tr!("Speichern", "Save"), 13))
        .padding([6, 12])
        .style(stil::knopf_primaer)
        .on_press_maybe((!f.speichert).then(|| m(ArtenNachricht::Speichern)));
    gestalt::dialog(
        tr!("Eintragsarten", "Entry types"),
        None,
        inhalt.into(),
        vec![
            knopf(tr!("Abbrechen", "Cancel"), ArtenNachricht::Abbrechen),
            speichern.into(),
        ],
        1000.0,
        m(ArtenNachricht::Abbrechen),
    )
}
