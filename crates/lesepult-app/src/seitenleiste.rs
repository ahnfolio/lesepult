//! Die Seitenleiste „Seiten“: Bände und Seiten links neben der Arbeit. In „Aufbereiten“
//! wählt sie, welche Einträge die Tabelle zeigt, sonst öffnet sie die Seite. Im breiten
//! Fenster steht sie daneben, im schmalen liegt sie über dem Inhalt.

use std::collections::HashSet;

use iced::widget::{
    Column, Row, button, column, container, opaque, row, scrollable, space, text, text_input,
};
use iced::{Alignment, Color, Element, Length, Task, Theme};
use lesepult_kern::ort::Muster;
use lesepult_kern::seite::SeitenStand;
use lesepult_kern::uebersicht::SeiteKurz;

use crate::app::{App, Message, Workspace};
use crate::aufbereiten::{Ansicht, AufbereitenNachricht, Umfang};
use crate::neu::NeuNachricht;
use crate::ohne_foto;
use crate::projekt::ProjektTab;
use crate::seiten::{SeitenFilter, anzahl, gruppen_folge, gruppen_titel, passt_suche};
use gestalt::{halbfett, hinweis, linie, pfad, stil, symbol, t};

pub const BREITE: f32 = 290.0;
/// Ab dieser Fensterbreite steht die Leiste neben dem Inhalt.
const BREIT_AB: f32 = 1280.0;
const ZEILE: f32 = 35.0;

/// Zustand der Leiste eines Projekts.
#[derive(Debug)]
pub struct Leiste {
    /// Vom Nutzer auf- oder zugeklappt: in „Aufbereiten“, sonst.
    offen: [Option<bool>; 2],
    pub suche: String,
    /// Seiten, die zur Suche passen; `None` ohne Suche.
    treffer: Option<HashSet<String>>,
    pub filter: SeitenFilter,
    auf: HashSet<String>,
    ab: f32,
    hoehe: f32,
}

impl Default for Leiste {
    fn default() -> Self {
        Leiste {
            offen: [None; 2],
            suche: String::new(),
            treffer: None,
            filter: SeitenFilter::Alle,
            auf: HashSet::new(),
            ab: 0.0,
            hoehe: 900.0,
        }
    }
}

#[derive(Debug, Clone)]
pub enum LeisteNachricht {
    Umschalten,
    Suche(String),
    Filter(SeitenFilter),
    Alles,
    Gruppe(String),
    Seite(String),
    Gescrollt { ab: f32, hoehe: f32 },
}

fn senden(n: LeisteNachricht) -> Message {
    Message::Leiste(n)
}

fn platz(ws: Workspace) -> usize {
    usize::from(ws != Workspace::Aufbereiten)
}

/// Steht die Leiste neben dem Inhalt (statt darüber)?
fn daneben(fenster: f32) -> bool {
    fenster >= BREIT_AB
}

/// Ist die Leiste bei dieser Fensterbreite zu sehen?
pub fn offen(tab: &ProjektTab, fenster: f32) -> bool {
    let ws = tab.workspace;
    ws != Workspace::Seiten
        && tab.leiste.offen[platz(ws)].unwrap_or(ws == Workspace::Aufbereiten && daneben(fenster))
}

impl App {
    pub(crate) fn fenster_breite(&self) -> f32 {
        self.fenster.map_or(1440.0, |f| f.width)
    }

    pub(crate) fn leiste_nachricht(&mut self, n: LeisteNachricht) -> Task<Message> {
        let breite = self.fenster_breite();
        let Some(t) = self.projekt_mut() else {
            return Task::none();
        };
        let ws = t.workspace;
        let aufbereiten = ws == Workspace::Aufbereiten;
        let umfang = |u| Message::Aufbereiten(AufbereitenNachricht::Umfang(u));
        let folge = match n {
            LeisteNachricht::Umschalten => {
                let neu = !offen(t, breite);
                t.leiste.offen[platz(ws)] = Some(neu);
                return Task::none();
            }
            LeisteNachricht::Suche(q) => {
                t.leiste.ab = 0.0;
                t.leiste.treffer = treffer(t, &q);
                t.leiste.suche = q;
                return Task::none();
            }
            LeisteNachricht::Filter(f) => {
                t.leiste.ab = 0.0;
                t.leiste.filter = f;
                return Task::none();
            }
            LeisteNachricht::Gescrollt { ab, hoehe } => {
                (t.leiste.ab, t.leiste.hoehe) = (ab, hoehe);
                return Task::none();
            }
            LeisteNachricht::Alles => umfang(Umfang::Alles),
            LeisteNachricht::Gruppe(g) => {
                let neu = Umfang::Ordner(g.clone());
                let gewaehlt = !aufbereiten || t.aufbereiten.umfang == neu;
                if !t.leiste.auf.contains(&g) {
                    t.leiste.auf.insert(g);
                } else if gewaehlt {
                    t.leiste.auf.remove(&g);
                }
                if !aufbereiten {
                    return Task::none();
                }
                umfang(neu)
            }
            LeisteNachricht::Seite(rel) => {
                if !daneben(breite) {
                    t.leiste.offen[platz(ws)] = Some(false);
                }
                if aufbereiten {
                    umfang(Umfang::Seite(rel))
                } else {
                    Message::SeiteOeffnen(rel)
                }
            }
        };
        self.update(folge)
    }
}

/// Seiten, deren Name oder Abschrift alle Wörter enthält. Ungelesene Kurzschrift zählt nicht.
fn treffer(t: &ProjektTab, suche: &str) -> Option<HashSet<String>> {
    let worte: Vec<String> = suche
        .to_lowercase()
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    if worte.is_empty() {
        return None;
    }
    let im_text = |k: &SeiteKurz| {
        let Some(s) = t.bestand.get(&k.pfad) else {
            return false;
        };
        let text: String = (0..s.zeilen_anzahl())
            .filter_map(|i| s.zeile(i))
            .map(|z| crate::fundstellen::verdeckt(z).to_lowercase() + "\n")
            .collect();
        worte.iter().all(|w| text.contains(w))
    };
    Some(
        t.seiten
            .iter()
            .filter(|k| passt_suche(k, suche) || im_text(k))
            .map(|k| k.pfad.clone())
            .collect(),
    )
}

// ---------- Ansicht ----------

/// Der Knopf „Seiten“ im Band (für Tests).
pub const KNOPF: iced::widget::Id = iced::widget::Id::new("band-seiten");
pub const KNOPF_BREITE: f32 = 88.0;

/// Der Knopf „Seiten“, der die Leiste auf- und zuklappt.
pub fn knopf<'a>(an: bool) -> Element<'a, Message> {
    let b = button(
        row![
            symbol(pfad::RASTER, 16.0, stil::BLAU_DUNKEL),
            halbfett(tr!("Seiten", "Pages"), 14).wrapping(text::Wrapping::None),
        ]
        .spacing(7)
        .height(Length::Fill)
        .align_y(Alignment::Center),
    )
    .padding([0, 12])
    .width(KNOPF_BREITE)
    .height(crate::band::MODUS_HOEHE)
    .style(stil::knopf_an(an))
    .on_press(senden(LeisteNachricht::Umschalten));
    hinweis(
        container(b).id(KNOPF),
        if an {
            tr!("Seitenleiste ausblenden", "Hide sidebar")
        } else {
            tr!(
                "Seitenleiste mit allen Seiten zeigen",
                "Show sidebar with all pages"
            )
        },
    )
}

/// Legt die Leiste neben oder über `inhalt`.
pub fn mit_leiste<'a>(
    tab: &'a ProjektTab,
    fenster: f32,
    inhalt: Element<'a, Message>,
) -> Element<'a, Message> {
    let auf = offen(tab, fenster);
    let neben = auf && daneben(fenster);
    let leer = || -> Element<'a, Message> { space().width(0).height(0).into() };
    // Der Baum der Ansicht bleibt gleich, damit Foto und Spiegelseite ihren Zustand behalten.
    let reihe = row![
        if neben { ansicht(tab) } else { leer() },
        container(inhalt).width(Length::Fill).height(Length::Fill),
    ];
    let ueber: Element<'a, Message> = if auf && !neben {
        opaque(container(ansicht(tab)).style(|_: &Theme| container::Style {
            shadow: iced::Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, 0.22),
                offset: iced::Vector::new(3.0, 0.0),
                blur_radius: 14.0,
            },
            ..Default::default()
        }))
    } else {
        leer()
    };
    iced::widget::stack![reihe, ueber].into()
}

fn ansicht(tab: &ProjektTab) -> Element<'_, Message> {
    let l = &tab.leiste;
    let kopf = row![
        halbfett(tr!("Seiten", "Pages"), 15).width(Length::Fill),
        hinweis(
            button(
                row![
                    symbol(pfad::GANZ, 15.0, stil::TEXT2),
                    t(tr!("Übersicht", "Overview"))
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([4, 8])
            .style(stil::flach)
            .on_press(Message::WorkspaceWaehlen(Workspace::Seiten)),
            tr!(
                "Alle Seiten als Kacheln oder Karten",
                "All pages as tiles or cards"
            ),
        ),
    ]
    .align_y(Alignment::Center);
    let suche = text_input(
        tr!("Seite oder Wort suchen", "Search page or word"),
        &l.suche,
    )
    .on_input(|q| senden(LeisteNachricht::Suche(q)))
    .padding([8, 10])
    .size(14)
    .font(stil::SANS)
    .style(stil::suchfeld);
    let chips = [
        (SeitenFilter::Alle, tr!("Alle", "All")),
        (SeitenFilter::Offen, tr!("Offen", "Open")),
        (SeitenFilter::Bearbeitung, tr!("In Arbeit", "In progress")),
        (SeitenFilter::Geprueft, tr!("Geprüft", "Reviewed")),
    ]
    .into_iter()
    .fold(Row::new().spacing(5), |r, (f, name)| {
        r.push(
            button(t(name).size(12.5))
                .padding([3, 8])
                .style(stil::filter(l.filter == f))
                .on_press(senden(LeisteNachricht::Filter(f))),
        )
    });

    let mut unten = Column::new().spacing(8);
    let n = tab.ladefehler.len();
    if n > 0 {
        let satz = if n == 1 {
            tr!("1 Seite lässt sich nicht lesen.", "1 page cannot be read.").to_owned()
        } else {
            trf!(
                "{n} Seiten lassen sich nicht lesen.",
                "{n} pages cannot be read."
            )
        };
        unten = unten.push(
            row![
                symbol(pfad::WARN, 15.0, stil::BERNSTEIN),
                t(satz).size(13).color(stil::BERNSTEIN),
                button(
                    t(tr!("Ansehen", "Look at them"))
                        .size(13)
                        .color(stil::BERNSTEIN)
                )
                .padding([1, 3])
                .style(stil::flach)
                .on_press(Message::WorkspaceWaehlen(Workspace::Seiten)),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        );
    }
    if tab.projekt.fotos.is_some() {
        unten = unten.push(
            button(
                row![
                    symbol(pfad::PLUS, 14.0, stil::TINTE),
                    halbfett(tr!("Neue Fotos einlesen", "Import new photos"), 13),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([6, 12])
            .style(stil::knopf)
            .on_press(Message::Neu(NeuNachricht::Einlesen)),
        );
    }
    let frei = tab.projekt.muster == Muster::Frei;
    if frei {
        unten = unten.push(hinweis(
            button(
                row![
                    symbol(pfad::PLUS, 14.0, stil::TINTE),
                    halbfett(ohne_foto::KNOPF.t(), 13),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([6, 12])
            .style(stil::knopf)
            .on_press(Message::OhneFoto(ohne_foto::OhneFotoNachricht::Zeigen)),
            ohne_foto::KNOPF_TIPP.t(),
        ));
    }
    let mut spalte = column![
        container(column![kopf, suche, chips].spacing(10)).padding(12),
        container(baum(tab)).height(Length::Fill),
    ];
    if n > 0 || frei || tab.projekt.fotos.is_some() {
        spalte = spalte
            .push(linie())
            .push(container(unten).padding(12).width(Length::Fill));
    }
    row![
        container(spalte)
            .width(BREITE)
            .height(Length::Fill)
            .style(stil::grund_hell),
        container(space().width(1).height(Length::Fill)).style(stil::trenner),
    ]
    .into()
}

enum Ast<'a> {
    Alles,
    Gruppe(&'a str, usize, bool),
    Seite(&'a SeiteKurz),
}

fn baum(tab: &ProjektTab) -> Element<'_, Message> {
    let l = &tab.leiste;
    let ki = tab.merkzettel.seiten_mit_ki();
    let mut gruppen: Vec<(&str, Vec<&SeiteKurz>)> = Vec::new();
    for k in tab.seiten.iter().filter(|k| {
        l.filter.passt(k, &ki) && l.treffer.as_ref().is_none_or(|x| x.contains(&k.pfad))
    }) {
        match gruppen.iter_mut().find(|(g, _)| *g == k.gruppe) {
            Some((_, v)) => v.push(k),
            None => gruppen.push((&k.gruppe, vec![k])),
        }
    }
    gruppen.sort_by_key(|(g, _)| gruppen_folge(g).0);
    if gruppen.is_empty() {
        return container(t(tr!("Keine Seite passt.", "No page matches.")).style(stil::text2))
            .padding([4, 14])
            .into();
    }
    let mut aeste = Vec::new();
    if tab.workspace == Workspace::Aufbereiten && l.treffer.is_none() {
        aeste.push(Ast::Alles);
    }
    for (g, seiten) in gruppen {
        // Seiten ohne Ordner stehen für sich; die Suche klappt alles auf.
        let auf = g.is_empty() || l.treffer.is_some() || l.auf.contains(g);
        if !g.is_empty() {
            aeste.push(Ast::Gruppe(g, seiten.len(), auf));
        }
        if auf {
            aeste.extend(seiten.into_iter().map(Ast::Seite));
        }
    }
    // Nur was zu sehen ist (alle Zeilen sind gleich hoch).
    let n = aeste.len();
    let von = ((l.ab / ZEILE) as usize).saturating_sub(5).min(n);
    let bis = (von + (l.hoehe / ZEILE) as usize + 12).min(n);
    let mut c = Column::new().push(space().height(von as f32 * ZEILE));
    for a in &aeste[von..bis] {
        c = c.push(ast(tab, a));
    }
    c = c.push(space().height((n - bis) as f32 * ZEILE));
    scrollable(container(c).padding([0, 8]))
        .on_scroll(|v| {
            senden(LeisteNachricht::Gescrollt {
                ab: v.absolute_offset().y,
                hoehe: v.bounds().height,
            })
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn ast<'a>(tab: &'a ProjektTab, a: &Ast<'a>) -> Element<'a, Message> {
    let in_aufbereiten = tab.workspace == Workspace::Aufbereiten;
    let umfang = &tab.aufbereiten.umfang;
    let (inhalt, rechts, an, n): (Row<'a, Message>, String, bool, LeisteNachricht) = match a {
        Ast::Alles => (
            row![
                space().width(14),
                halbfett(tr!("Ganzes Projekt", "Whole project"), 14).wrapping(text::Wrapping::None),
            ],
            tab.seiten.len().to_string(),
            *umfang == Umfang::Alles,
            LeisteNachricht::Alles,
        ),
        Ast::Gruppe(g, zahl, auf) => (
            row![
                symbol(
                    if *auf { pfad::UNTEN } else { pfad::WEITER },
                    14.0,
                    stil::TEXT2
                ),
                halbfett(gruppen_titel(g), 14).wrapping(text::Wrapping::None),
            ],
            zahl.to_string(),
            in_aufbereiten && *umfang == Umfang::Ordner((*g).to_owned()),
            LeisteNachricht::Gruppe((*g).to_owned()),
        ),
        Ast::Seite(k) => (
            row![
                space().width(14),
                punkt(k),
                t(crate::aufbereiten::liste::seite_name(&k.pfad)).wrapping(text::Wrapping::None),
            ],
            stand_text(tab, k),
            if in_aufbereiten {
                *umfang == Umfang::Seite(k.pfad.clone())
            } else {
                tab.offen.as_ref().is_some_and(|o| o.rel == k.pfad)
            },
            LeisteNachricht::Seite(k.pfad.clone()),
        ),
    };
    let knopf = button(
        row![
            container(inhalt.spacing(8).align_y(Alignment::Center))
                .width(Length::Fill)
                .clip(true),
            t(rechts).size(13).style(stil::text2),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .height(Length::Fill),
    )
    .padding([0, 8])
    .height(ZEILE)
    .width(Length::Fill)
    .style(if an { stil::flach_aktiv } else { stil::flach })
    .on_press(senden(n));
    match a {
        Ast::Seite(k) => match &k.fehler {
            Some(f) => hinweis(knopf, f.as_str()),
            None if !k.kopf.is_empty() => hinweis(knopf, k.kopf.as_str()),
            None => knopf.into(),
        },
        _ => knopf.into(),
    }
}

/// Grün gefüllt: geprüft, bernsteinfarbener Ring: in Arbeit, grauer Ring: offen.
fn punkt<'a>(k: &SeiteKurz) -> Element<'a, Message> {
    if k.fehler.is_some() {
        return symbol(pfad::WARN, 12.0, stil::BERNSTEIN).into();
    }
    let (grund, rand) = match k.stand {
        SeitenStand::Geprueft => (stil::GRUEN, stil::GRUEN),
        SeitenStand::Bearbeitung => (Color::TRANSPARENT, stil::BERNSTEIN_PUNKT),
        SeitenStand::Offen => (Color::TRANSPARENT, stil::RAND),
    };
    container(space().width(8).height(8))
        .padding(2)
        .style(move |_: &Theme| container::Style {
            background: Some(grund.into()),
            border: stil::rand(rand, 1.5, 4.0),
            ..Default::default()
        })
        .into()
}

fn stand_text(tab: &ProjektTab, k: &SeiteKurz) -> String {
    if k.fehler.is_some() {
        return tr!("nicht lesbar", "not readable").into();
    }
    match k.stand {
        SeitenStand::Offen => tr!("offen", "open").into(),
        SeitenStand::Bearbeitung => tr!("in Arbeit", "in progress").into(),
        SeitenStand::Geprueft
            if tab.workspace == Workspace::Aufbereiten
                && tab.aufbereiten.ansicht() != Ansicht::Abkuerzungen =>
        {
            match tab.aufbereiten.fragen_der_seite(&k.pfad) {
                None => String::new(),
                Some(0) => tr!("geklärt", "settled").into(),
                Some(n) => anzahl(n, tr!("Frage", "question"), tr!("Fragen", "Questions")),
            }
        }
        SeitenStand::Geprueft => tr!("geprüft", "reviewed").into(),
    }
}
