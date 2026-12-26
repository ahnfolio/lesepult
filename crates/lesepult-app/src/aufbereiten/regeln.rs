//! Fenster „Regeln für die Vorauswahl“ (Bild 12 in `docs/superpowers/bilder/aufbereiten`):
//! mitgelieferte Regeln ändern, eigene hinzufügen, sehen, wo sie zutreffen.

use iced::widget::{
    Column, Row, button, checkbox, column, container, mouse_area, pick_list, row, scrollable,
    space, text_input,
};
use iced::{Alignment, Element, Length, Theme, mouse};

use gestalt::{halbfett, linie, stil, t};
use lesepult_kern::aufbereiten::regelwerk::{
    Auswahlregel, Bedingung, Regelliste, Regelwerk, Vorauswahl,
};

use super::liste::knopf_text;
use super::personen::{PersonenNachricht as P, Probe};
use super::{Aufbereiten, AufbereitenNachricht as N, senden};
use crate::app::Message;

/// Für wen eine Regel gilt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seite {
    Hausgeschichte,
    Abschrift,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Merkmal {
    Haus,
    Beruf,
    Partner,
    Kind,
}

const MERKMALE: [(Merkmal, &str); 4] = [
    (Merkmal::Haus, "Haus"),
    (Merkmal::Beruf, "Beruf"),
    (Merkmal::Partner, "Ehepartner"),
    (Merkmal::Kind, "Kind"),
];

#[derive(Debug, Clone)]
pub enum RegelNachricht {
    Oeffnen,
    Waehlen(Seite, usize),
    An(Seite, usize, bool),
    /// So viele Regeln müssen zutreffen.
    Zutreffen(Seite, u32),
    Neu(Seite),
    Name(String),
    Bedingung(Merkmal, Bedingung),
    Mindestens(u32),
    Jahre(String),
    Duplizieren,
    Loeschen,
    Vorgabe,
    Speichern,
    Abbrechen,
}

/// Was im Fenster gerade steht; gespeichert wird erst mit „Speichern“.
#[derive(Debug)]
pub struct Regelfenster {
    pub(super) entwurf: Vorauswahl,
    wahl: Option<(Seite, usize)>,
    /// Die offenen Vergleiche, an denen die Regeln gezählt werden.
    proben: Vec<Probe>,
}

impl Regelfenster {
    pub(super) fn neu(entwurf: Vorauswahl, proben: Vec<Probe>) -> Self {
        Regelfenster {
            entwurf,
            wahl: Some((Seite::Hausgeschichte, 0)),
            proben,
        }
    }

    fn liste(&self, s: Seite) -> &Regelliste {
        match s {
            Seite::Hausgeschichte => &self.entwurf.hausgeschichte,
            Seite::Abschrift => &self.entwurf.abschrift,
        }
    }

    fn liste_mut(&mut self, s: Seite) -> &mut Regelliste {
        match s {
            Seite::Hausgeschichte => &mut self.entwurf.hausgeschichte,
            Seite::Abschrift => &mut self.entwurf.abschrift,
        }
    }

    fn gewaehlt(&self) -> Option<(Seite, usize, &Auswahlregel)> {
        let (s, i) = self.wahl?;
        Some((s, i, self.liste(s).regeln.get(i)?))
    }

    pub(super) fn bedienen(&mut self, n: RegelNachricht) {
        use RegelNachricht as R;
        match n {
            R::Waehlen(s, i) => self.wahl = Some((s, i)),
            R::An(s, i, an) => {
                if let Some(r) = self.liste_mut(s).regeln.get_mut(i) {
                    r.an = an;
                }
            }
            R::Zutreffen(s, n) => self.liste_mut(s).zutreffen = n,
            R::Neu(s) => self.anhaengen(
                s,
                Auswahlregel {
                    name: "Eigene Regel".into(),
                    ..Auswahlregel::default()
                },
            ),
            R::Duplizieren => {
                if let Some((s, _, r)) = self.gewaehlt() {
                    let mut r = r.clone();
                    r.name.push_str(" (Kopie)");
                    self.anhaengen(s, r);
                }
            }
            R::Loeschen => {
                if let Some((s, i, _)) = self.gewaehlt() {
                    let regeln = &mut self.liste_mut(s).regeln;
                    regeln.remove(i);
                    let n = regeln.len();
                    self.wahl = (n > 0).then(|| (s, i.min(n - 1)));
                }
            }
            R::Vorgabe => {
                *self = Self::neu(Vorauswahl::default(), std::mem::take(&mut self.proben))
            }
            R::Name(_) | R::Bedingung(..) | R::Mindestens(_) | R::Jahre(_) => {
                let Some((s, i)) = self.wahl else { return };
                if let Some(r) = self.liste_mut(s).regeln.get_mut(i) {
                    aendern(r, n);
                }
            }
            R::Oeffnen | R::Speichern | R::Abbrechen => {}
        }
    }

    fn anhaengen(&mut self, s: Seite, r: Auswahlregel) {
        let regeln = &mut self.liste_mut(s).regeln;
        regeln.push(r);
        self.wahl = Some((s, self.liste(s).regeln.len() - 1));
    }

    /// Der Entwurf zum Speichern; jede Regel hat einen Namen.
    pub(super) fn fertig(mut self) -> Vorauswahl {
        for s in [Seite::Hausgeschichte, Seite::Abschrift] {
            for r in &mut self.liste_mut(s).regeln {
                r.name = r.name.trim().to_owned();
                if r.name.is_empty() {
                    r.name = "Eigene Regel".into();
                }
            }
        }
        self.entwurf
    }
}

fn aendern(r: &mut Auswahlregel, n: RegelNachricht) {
    use RegelNachricht as R;
    match n {
        R::Name(n) => r.name = n,
        R::Bedingung(m, b) => {
            *match m {
                Merkmal::Haus => &mut r.haus,
                Merkmal::Beruf => &mut r.beruf,
                Merkmal::Partner => &mut r.partner,
                Merkmal::Kind => &mut r.kind,
            } = b;
        }
        R::Mindestens(n) => r.mindestens = n,
        R::Jahre(t) => {
            let ziffern: String = t.chars().filter(char::is_ascii_digit).take(3).collect();
            r.jahre = ziffern.parse().unwrap_or(0);
        }
        _ => {}
    }
}

fn bedingung(r: &Auswahlregel, m: Merkmal) -> Bedingung {
    match m {
        Merkmal::Haus => r.haus,
        Merkmal::Beruf => r.beruf,
        Merkmal::Partner => r.partner,
        Merkmal::Kind => r.kind,
    }
}

/// „Haus muss passen, mindestens 2 passen“
fn kurz(r: &Auswahlregel) -> String {
    let mit = |b: Bedingung| {
        let n: Vec<&str> = MERKMALE
            .iter()
            .filter(|(m, _)| bedingung(r, *m) == b)
            .map(|m| m.1)
            .collect();
        n.join(" und ")
    };
    let mut teile = Vec::new();
    let muss = mit(Bedingung::Passt);
    if !muss.is_empty() {
        teile.push(format!("{muss} gleich"));
    }
    if r.haus == Bedingung::Egal {
        teile.push("Haus darf anders sein".into());
    }
    teile.push(match r.mindestens {
        0 => "nichts widerspricht".into(),
        n => format!("mindestens {n} passen"),
    });
    teile.join(", ")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Wahl(Bedingung);

impl std::fmt::Display for Wahl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self.0 {
            Bedingung::Passt => "muss passen",
            Bedingung::KeinWiderspruch => "darf nicht widersprechen",
            Bedingung::Egal => "darf anders sein",
        })
    }
}

fn m(n: RegelNachricht) -> Message {
    senden(N::Person(P::Regeln(n)))
}

fn knopf<'a>(wort: &str, primaer: bool, n: RegelNachricht) -> Element<'a, Message> {
    knopf_text(wort, primaer, Some(N::Person(P::Regeln(n))))
}

fn zahl<'a>(von: u32, bis: u32, jetzt: u32, n: fn(u32) -> RegelNachricht) -> Element<'a, Message> {
    let alle: Vec<u32> = (von..=bis.max(jetzt)).collect();
    pick_list(alle, Some(jetzt), move |x| m(n(x)))
        .text_size(14)
        .padding([5, 10])
        .style(stil::auswahl)
        .into()
}

fn abschnitt<'a>(f: &'a Regelfenster, s: Seite) -> Element<'a, Message> {
    let (titel, zutreffen): (_, fn(u32) -> RegelNachricht) = match s {
        Seite::Hausgeschichte => ("Personen der Hausgeschichte", |n| {
            RegelNachricht::Zutreffen(Seite::Hausgeschichte, n)
        }),
        Seite::Abschrift => ("Einträge der Abschrift", |n| {
            RegelNachricht::Zutreffen(Seite::Abschrift, n)
        }),
    };
    let l = f.liste(s);
    let mut c = Column::new().spacing(7).push(halbfett(titel, 13));
    for (i, r) in l.regeln.iter().enumerate() {
        let inhalt = row![
            checkbox(r.an)
                .size(18)
                .style(stil::kaestchen)
                .on_toggle(move |an| m(RegelNachricht::An(s, i, an))),
            column![
                halbfett(r.name.as_str(), 14),
                t(kurz(r)).size(13).style(stil::text2)
            ]
            .spacing(2),
        ]
        .spacing(10);
        c = c.push(
            mouse_area(
                container(inhalt)
                    .padding([8, 11])
                    .width(Length::Fill)
                    .style(stil::auswahl_karte(f.wahl == Some((s, i)))),
            )
            .on_press(m(RegelNachricht::Waehlen(s, i)))
            .interaction(mouse::Interaction::Pointer),
        );
    }
    let an = l.regeln.iter().filter(|r| r.an).count() as u32;
    let mut unten = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(knopf("+ Eigene Regel", false, RegelNachricht::Neu(s)))
        .push(space().width(Length::Fill));
    // Bei einer Regel gibt es nichts zu wählen.
    if an > 1 || l.zutreffen > 1 {
        unten = unten
            .push(t("Zutreffen müssen").size(13).style(stil::text2))
            .push(zahl(1, an, l.zutreffen, zutreffen));
    }
    c.push(unten).into()
}

fn regel<'a>(f: &'a Regelfenster, regeln: &Regelwerk) -> Element<'a, Message> {
    let Some((s, _, r)) = f.gewaehlt() else {
        return t("Wähle links eine Regel oder leg eine eigene an.")
            .style(stil::text2)
            .into();
    };
    let zeile = |was: &'a str, wert: Element<'a, Message>| {
        column![
            linie(),
            row![t(was).style(stil::text2).width(110), wert]
                .spacing(10)
                .padding([7, 0])
                .align_y(Alignment::Center)
        ]
    };
    let mut c = Column::new().push(
        text_input("Name der Regel", &r.name)
            .size(14)
            .padding([7, 10])
            .style(stil::feld)
            .on_input(|x| m(RegelNachricht::Name(x))),
    );
    c = c.push(space().height(12));
    let wahlen = [
        Bedingung::Passt,
        Bedingung::KeinWiderspruch,
        Bedingung::Egal,
    ]
    .map(Wahl);
    for (merkmal, name) in MERKMALE {
        let liste = pick_list(wahlen, Some(Wahl(bedingung(r, merkmal))), move |w| {
            m(RegelNachricht::Bedingung(merkmal, w.0))
        })
        .width(Length::Fill)
        .text_size(14)
        .padding([6, 10])
        .style(stil::auswahl);
        c = c.push(zeile(name, liste.into()));
    }
    let jahre = text_input("0", &r.jahre.to_string())
        .size(14)
        .width(56)
        .padding([6, 10])
        .style(stil::feld)
        .on_input(|x| m(RegelNachricht::Jahre(x)));
    let mit = |feld: Element<'a, Message>, wort: &'a str| -> Element<'a, Message> {
        row![feld, t(wort)]
            .spacing(9)
            .align_y(Alignment::Center)
            .into()
    };
    c = c
        .push(zeile(
            "Zeit",
            mit(jahre.into(), "Jahre dazwischen, höchstens"),
        ))
        .push(zeile(
            "Mindestens",
            mit(
                zahl(0, 4, r.mindestens, RegelNachricht::Mindestens),
                "der vier Angaben passen",
            ),
        ));
    let n = f
        .proben
        .iter()
        .filter(|p| p.trifft(s, r, &f.entwurf, regeln));
    let trifft = format!(
        "Trifft bei {} von {} offenen Vergleichen zu.",
        n.count(),
        f.proben.len()
    );
    c.push(space().height(8))
        .push(
            container(t(trifft))
                .padding([9, 12])
                .width(Length::Fill)
                .style(|_: &Theme| container::Style {
                    background: Some(stil::BLAU_GRUND.into()),
                    border: stil::rand(stil::BLAU_GRUND, 0.0, 8.0),
                    ..Default::default()
                }),
        )
        .push(space().height(12))
        .push(
            row![
                knopf("Duplizieren", false, RegelNachricht::Duplizieren),
                knopf("Löschen", false, RegelNachricht::Loeschen),
            ]
            .spacing(8),
        )
        .into()
}

pub(crate) fn dialog(a: &Aufbereiten) -> Element<'_, Message> {
    let (Some(f), Some(ablage)) = (&a.personen.regeln, &a.ablage) else {
        return space().into();
    };
    let vorgeschlagen = (f.proben.iter())
        .filter(|p| p.vorgeschlagen(&f.entwurf, &ablage.regeln))
        .count();
    let links = column![
        abschnitt(f, Seite::Hausgeschichte),
        abschnitt(f, Seite::Abschrift),
    ]
    .spacing(18);
    let summe = format!(
        "Bei {vorgeschlagen} von {} offenen Vergleichen ist damit eine Person der Hausgeschichte vorab angehakt.",
        f.proben.len()
    );
    let inhalt = column![
        t("Sie gelten für dieses Projekt. Vorab angehakt ist nur ein Vorschlag. Was du selbst angehakt oder beantwortet hast, bleibt.")
            .style(stil::text2),
        row![
            container(scrollable(container(links).padding([0, 14])).height(430)).width(400),
            container(scrollable(container(regel(f, &ablage.regeln)).padding(14)).height(430))
                .width(Length::Fill)
                .style(stil::karte),
        ]
        .spacing(14),
        t(summe).style(stil::text2),
    ]
    .spacing(14);
    let zurueck = button(halbfett("Auf Vorgabe zurücksetzen", 13))
        .padding([6, 12])
        .style(stil::flach)
        .on_press(m(RegelNachricht::Vorgabe));
    gestalt::dialog(
        "Regeln für die Vorauswahl",
        None,
        inhalt.into(),
        vec![
            zurueck.into(),
            knopf("Abbrechen", false, RegelNachricht::Abbrechen),
            knopf("Speichern", true, RegelNachricht::Speichern),
        ],
        920.0,
        m(RegelNachricht::Abbrechen),
    )
}
