//! Zusammengesetzte Bauteile: Hinweis (Tooltip), ⓘ, Dialog, Einstellungen, Leistenknöpfe, Logo.

use iced::widget::{
    Column, Row, button, center, column, container, mouse_area, opaque, row, space, stack, svg,
    toggler, tooltip,
};
use iced::{Alignment, Color, Element, Length};

use crate::pfad;
use crate::stil;
use crate::ui::{halbfett, linie, symbol, t};

/// Hängt `text` als Tooltip (unten, höchstens 320 breit) an `inhalt`.
///
/// Der Text erscheint nur beim Darüberfahren, nie dauerhaft.
/// Der Text darf geliehen (`&'a str`) oder eigen (`String`) sein.
pub fn hinweis<'a, M: 'a>(
    inhalt: impl Into<Element<'a, M>>,
    text: impl iced::widget::text::IntoFragment<'a>,
) -> Element<'a, M> {
    tooltip(
        inhalt,
        // Klein wie `klein`, aber in Tinte statt gedämpft: im Tooltip ist der Text die
        // ganze Botschaft und steht auf weißer Karte (Task 35, mit den Bildschirmfotos
        // entschieden).
        container(
            iced::widget::text(text)
                .size(12)
                .font(stil::SANS)
                .color(stil::TINTE),
        )
        .padding([6, 10])
        .max_width(320)
        .style(stil::tooltip),
        tooltip::Position::Bottom,
    )
    .gap(6)
    .into()
}

/// Wie [`hinweis`], mit einem Titel darüber (der Name des Knopfs, wichtig, wenn nur sein
/// Symbol zu sehen ist).
pub fn hinweis_mit_titel<'a, M: 'a>(
    inhalt: impl Into<Element<'a, M>>,
    titel: impl iced::widget::text::IntoFragment<'a>,
    text: impl iced::widget::text::IntoFragment<'a>,
) -> Element<'a, M> {
    tooltip(
        inhalt,
        container(
            column![
                halbfett(titel, 12).color(stil::TINTE),
                iced::widget::text(text)
                    .size(12)
                    .font(stil::SANS)
                    .color(stil::TINTE),
            ]
            .spacing(2),
        )
        .padding([6, 10])
        .max_width(300)
        .style(stil::tooltip),
        tooltip::Position::Bottom,
    )
    .gap(6)
    .into()
}

/// Symbol ⓘ (14 px, gedämpft), dessen Tooltip `text` zeigt.
pub fn info<'a, M: 'a>(text: impl iced::widget::text::IntoFragment<'a>) -> Element<'a, M> {
    hinweis(symbol(pfad::INFO, 14.0, stil::GEDAEMPFT), text)
}

/// Modaler Dialog: abgedunkelter Grund (Klick schließt), Karte mit Titel,
/// Inhalt und Knopfreihe rechts.
///
/// Die Unterzeile erscheint nur als ⓘ-Tooltip neben dem Titel.
pub fn dialog<'a, M: Clone + 'a>(
    titel: &'a str,
    unterzeile: Option<&'a str>,
    inhalt: Element<'a, M>,
    knoepfe: Vec<Element<'a, M>>,
    breite: f32,
    schliessen: M,
) -> Element<'a, M> {
    let mut kopf = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(halbfett(titel, 20));
    if let Some(u) = unterzeile {
        kopf = kopf.push(info(u));
    }
    let karte = container(
        column![
            kopf,
            inhalt,
            linie(),
            Row::new()
                .push(space().width(Length::Fill))
                .extend(knoepfe)
                .spacing(8)
                .align_y(Alignment::Center)
        ]
        .spacing(14),
    )
    .padding(20)
    .width(breite)
    .style(stil::menue);
    modal(karte.into(), schliessen)
}

/// Abdunklung über allem, `karte` in der Mitte; Klick daneben liefert `schliessen`.
fn modal<'a, M: Clone + 'a>(karte: Element<'a, M>, schliessen: M) -> Element<'a, M> {
    let dunkel = mouse_area(
        container(space().width(Length::Fill).height(Length::Fill)).style(|_| container::Style {
            background: Some(
                Color {
                    a: 0.38,
                    ..stil::TINTE
                }
                .into(),
            ),
            ..Default::default()
        }),
    )
    .on_press(schliessen);
    stack![dunkel, center(opaque(karte))].into()
}

/// Einstellungen-Fenster (760×520): Bereichsliste links, Inhalt rechts, „Schließen“.
pub fn einstellungen<'a, M: Clone + 'a>(
    bereiche: &[(&'a str, M)],
    gewaehlt: usize,
    inhalt: Element<'a, M>,
    schliessen: M,
) -> Element<'a, M> {
    let liste = bereiche.iter().enumerate().fold(
        Column::new().spacing(2).width(190),
        |spalte, (i, (name, nachricht))| {
            spalte.push(
                button(t(*name))
                    .width(Length::Fill)
                    .padding([8, 12])
                    .style(stil::zeile(i == gewaehlt))
                    .on_press(nachricht.clone()),
            )
        },
    );
    let fuss = row![
        space().width(Length::Fill),
        button(t(tr!("Schließen", "Close")))
            .padding([7, 14])
            .style(stil::knopf)
            .on_press(schliessen.clone())
    ]
    .align_y(Alignment::Center);
    let karte = container(
        column![
            halbfett(tr!("Einstellungen", "Settings"), 20),
            row![
                container(liste).padding(6),
                container(space().width(1).height(Length::Fill)).style(stil::trenner),
                container(inhalt).padding(16).width(Length::Fill)
            ]
            .height(Length::Fill),
            linie(),
            fuss
        ]
        .spacing(12),
    )
    .padding(20)
    .width(760)
    .height(520)
    .style(stil::menue);
    modal(karte.into(), schliessen)
}

/// Überschrift einer Einstellung mit ⓘ.
pub fn einstellungs_titel<'a, M: 'a>(name: &'a str, tipp: &'a str) -> Element<'a, M> {
    row![halbfett(name, 15), info(tipp)]
        .spacing(8)
        .align_y(Alignment::Center)
        .into()
}

/// Überschrift mit ⓘ links und einem Bedienelement rechts.
pub fn einstellungs_zeile<'a, M: 'a>(
    name: &'a str,
    tipp: &'a str,
    rechts: Element<'a, M>,
) -> Element<'a, M> {
    row![
        einstellungs_titel(name, tipp),
        space().width(Length::Fill),
        rechts
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}

/// Ein Schalter mit Namen links und Tooltip; ohne `nachricht` nur Anzeige.
pub fn einstellungs_schalter<'a, M: 'a>(
    name: &'a str,
    tipp: &'a str,
    an: bool,
    nachricht: Option<fn(bool) -> M>,
) -> Element<'a, M> {
    row![
        hinweis(t(name), tipp),
        space().width(Length::Fill),
        toggler(an)
            .on_toggle_maybe(nachricht)
            .size(18)
            .style(stil::schalter),
    ]
    .align_y(Alignment::Center)
    .into()
}

/// Werkzeugknopf der Leiste: Symbol und Name, optional mit Tooltip.
///
/// Ohne `nachricht` ist der Knopf inaktiv.
pub fn werkzeug<'a, M: Clone + 'a>(
    pfad: &'static str,
    name: &'static str,
    hinweis_text: Option<&'a str>,
    nachricht: Option<M>,
) -> Element<'a, M> {
    let farbe = if nachricht.is_some() {
        stil::TEXT2
    } else {
        stil::RAND
    };
    let inhalt = row![symbol(pfad, 16.0, farbe), t(name)]
        .spacing(6)
        .align_y(Alignment::Center);
    let knopf = button(inhalt)
        .padding([6, 10])
        .style(stil::flach)
        .on_press_maybe(nachricht);
    match hinweis_text {
        Some(text) => hinweis(knopf, text),
        None => knopf.into(),
    }
}

/// Tab der Anwendungsleiste; mit `schliessen` erscheint ein Kreuz.
pub fn tab_knopf<'a, M: Clone + 'a>(
    name: &'a str,
    aktiv: bool,
    waehlen: M,
    schliessen: Option<M>,
) -> Element<'a, M> {
    tab_knopf_warnung(name, aktiv, waehlen, schliessen, false)
}

/// Wie [`tab_knopf`]; mit `warnung` steht vor dem Namen ein rotes Warnzeichen (etwas im
/// Tab braucht Aufmerksamkeit, auch wenn er im Hintergrund ist).
pub fn tab_knopf_warnung<'a, M: Clone + 'a>(
    name: impl iced::widget::text::IntoFragment<'a>,
    aktiv: bool,
    waehlen: M,
    schliessen: Option<M>,
    warnung: bool,
) -> Element<'a, M> {
    let mut inhalt = Row::new().spacing(8).align_y(Alignment::Center);
    if warnung {
        inhalt = inhalt.push(symbol(pfad::WARN, 13.0, stil::ROT));
    }
    inhalt = inhalt.push(t(name).wrapping(iced::widget::text::Wrapping::None));
    if let Some(zu) = schliessen {
        inhalt = inhalt.push(
            button(symbol(pfad::KREUZ, 12.0, stil::GEDAEMPFT))
                .padding(2)
                .style(stil::flach)
                .on_press(zu),
        );
    }
    button(inhalt)
        .padding([7, 12])
        .style(stil::tab(aktiv))
        .on_press(waehlen)
        .into()
}

/// Logo aus SVG-Bytes (z. B. `include_bytes!("../assets/lesepult-logo.svg")`).
pub fn logo<'a>(svg_bytes: &'static [u8]) -> svg::Svg<'a> {
    svg(svg::Handle::from_memory(svg_bytes))
        .width(22)
        .height(22)
}
