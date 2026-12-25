//! Kleine Bausteine: Texte, Symbole, Abstände (wie Hausgeschichte).

use iced::widget::{Text, container, space, svg, text};
use iced::{Color, Element, Length};

use crate::stil;

pub fn t<'a>(s: impl text::IntoFragment<'a>) -> Text<'a> {
    text(s).size(14).font(stil::SANS)
}

pub fn klein<'a>(s: impl text::IntoFragment<'a>) -> Text<'a> {
    text(s).size(12).font(stil::SANS).style(stil::gedaempft)
}

pub fn halbfett<'a>(s: impl text::IntoFragment<'a>, groesse: u32) -> Text<'a> {
    text(s).size(groesse).font(stil::SANS_HALBFETT)
}

pub fn mono<'a>(s: impl text::IntoFragment<'a>) -> Text<'a> {
    text(s).size(12.5).font(stil::MONO)
}

/// Senkrechter Trennstrich in Leisten.
pub fn trenner<'a, M: 'a>(hoehe: f32) -> Element<'a, M> {
    container(space().width(1).height(hoehe))
        .style(stil::trenner)
        .into()
}

/// Waagrechte Linie über die ganze Breite.
pub fn linie<'a, M: 'a>() -> Element<'a, M> {
    container(space().width(Length::Fill).height(1))
        .style(stil::trenner)
        .into()
}

pub fn abstand<'a, M: 'a>(px: f32) -> Element<'a, M> {
    space().width(px).height(px).into()
}

/// Strichsymbol aus einer kleinen SVG-Pfadangabe (24er Raster), eingefärbt.
pub fn symbol<'a>(pfade: &str, groesse: f32, farbe: Color) -> svg::Svg<'a> {
    let code = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">{pfade}</svg>"#
    );
    svg(svg::Handle::from_memory(code.into_bytes()))
        .width(groesse)
        .height(groesse)
        .style(move |_, _| svg::Style { color: Some(farbe) })
}
