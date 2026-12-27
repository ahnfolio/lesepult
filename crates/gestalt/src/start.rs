//! Startbildschirm und Datei-Ansicht beider Apps: links die Aktionen, rechts das offene
//! Projekt und „Zuletzt geöffnet“.
//!
//! Erklärungen, Tastenkürzel und Ordner stehen nur im Tooltip.

use iced::widget::{Column, button, column, container, row, scrollable, space, text};
use iced::{Alignment, Color, Element, Length, Theme};

use crate::{halbfett, hinweis, klein, linie, pfad, stil, symbol, t};

/// Aktionskarte wie `stil::karten_knopf`, deaktiviert blass.
fn aktion_stil(t: &Theme, s: button::Status) -> button::Style {
    let mut st = stil::karten_knopf(false)(t, s);
    if matches!(s, button::Status::Disabled) {
        st.background = Some(stil::GRUND_HELL.into());
        st.text_color = Color {
            a: 0.45,
            ..stil::TINTE
        };
    }
    st
}

/// Aktion mit Symbol und Titel; `tipp` als Tooltip. Ohne `nachricht` deaktiviert.
pub fn aktion<'a, M: Clone + 'a>(
    p: &'static str,
    titel: &'a str,
    tipp: &'a str,
    nachricht: Option<M>,
) -> Element<'a, M> {
    let farbe = if nachricht.is_some() {
        stil::BLAU
    } else {
        stil::RAND
    };
    hinweis(
        button(
            row![
                symbol(p, 24.0, farbe),
                text(titel).size(15).font(stil::SANS_HALBFETT)
            ]
            .spacing(14)
            .align_y(Alignment::Center),
        )
        .padding([14, 16])
        .width(Length::Fill)
        .style(aktion_stil)
        .on_press_maybe(nachricht),
        tipp,
    )
}

/// „Zurück zu …“ über den Aktionen, wenn ein Projekt offen ist.
pub fn zurueck<'a, M: Clone + 'a>(text: String, taste: &'a str, nachricht: M) -> Element<'a, M> {
    hinweis(
        button(
            row![symbol(pfad::ZURUECK, 16.0, stil::TINTE), t(text)]
                .spacing(8)
                .align_y(Alignment::Center),
        )
        .padding([8, 12])
        .style(stil::flach)
        .on_press(nachricht),
        taste,
    )
}

/// Karte des offenen Projekts: Name (`ort` als Tooltip), Zahlen und, wenn es etwas zu tun
/// gibt, ein Satz dazu.
pub fn projekt<'a, M: 'a>(
    name: &'a str,
    ort: String,
    zahlen: Vec<(usize, &'a str)>,
    rat: Option<&'a str>,
) -> Element<'a, M> {
    let mut karte = Column::new()
        .spacing(12)
        .push(hinweis(halbfett(name, 20), ort));
    if !zahlen.is_empty() {
        karte = karte.push(
            row(zahlen.into_iter().map(|(n, wort)| {
                column![halbfett(n.to_string(), 22), klein(wort)]
                    .spacing(2)
                    .into()
            }))
            .spacing(44),
        );
    }
    if let Some(rat) = rat {
        karte = karte.push(t(rat));
    }
    container(karte)
        .padding([16, 16])
        .width(Length::Fill)
        .style(stil::karte)
        .into()
}

/// Ein Projekt in „Zuletzt geöffnet“.
pub struct Zuletzt<M> {
    pub name: String,
    /// Speicherort, als Tooltip.
    pub ort: Option<String>,
    pub nachricht: M,
}

/// Karte „Zuletzt geöffnet“: je Projekt eine Zeile mit `zeichen` in der Farbe der App;
/// `neben` steht rechts neben der Überschrift.
pub fn zuletzt<'a, M: Clone + 'a>(
    zeichen: &'static str,
    farbe: Color,
    neben: Option<Element<'a, M>>,
    projekte: Vec<Zuletzt<M>>,
) -> Element<'a, M> {
    let kopf = row![
        halbfett(tr!("Zuletzt geöffnet", "Recently opened"), 17),
        space().width(Length::Fill)
    ]
    .push(neben)
    .align_y(Alignment::Center)
    .padding([14, 16]);
    let mut liste = Column::new().push(kopf);
    if projekte.is_empty() {
        liste = liste.push(linie()).push(
            container(klein(tr!(
                "Noch keine Projekte geöffnet.",
                "No projects opened yet."
            )))
            .padding([14, 16]),
        );
    }
    for p in projekte {
        let zeile = button(
            row![
                symbol(zeichen, 24.0, farbe),
                text(p.name).size(15).font(stil::SANS_HALBFETT)
            ]
            .spacing(14)
            .align_y(Alignment::Center),
        )
        .padding([14, 16])
        .width(Length::Fill)
        .style(stil::zeile(false))
        .on_press(p.nachricht);
        let zeile: Element<'a, M> = match p.ort {
            Some(ort) => hinweis(zeile, ort),
            None => zeile.into(),
        };
        liste = liste.push(linie()).push(zeile);
    }
    container(liste)
        .style(stil::karte)
        .width(Length::Fill)
        .into()
}

/// Die ganze Ansicht: `zurueck`, Name der App und Aktionen links, die Karten rechts.
pub fn ansicht<'a, M: 'a>(
    app_name: &'a str,
    zurueck: Option<Element<'a, M>>,
    aktionen: Vec<Element<'a, M>>,
    karten: Vec<Element<'a, M>>,
) -> Element<'a, M> {
    let links = Column::new()
        .spacing(12)
        .width(Length::FillPortion(2))
        .push(zurueck)
        .push(halbfett(app_name, 28))
        .extend(aktionen);
    let inhalt = row![
        container(links).max_width(380),
        container(Column::with_children(karten).spacing(18)).width(Length::FillPortion(3))
    ]
    .spacing(40)
    .padding([40, 48]);
    scrollable(inhalt)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
