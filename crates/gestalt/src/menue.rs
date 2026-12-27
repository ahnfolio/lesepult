//! Aufgeklappte Menüs und der Dialog „Tastenkürzel“.

use iced::widget::{Column, Row, button, container, row, scrollable, text};
use iced::{Alignment, Element, Length};

use crate::{dialog, hinweis, stil, symbol, t};

/// Eintrag eines aufgeklappten Menüs: Symbol, Titel, Kürzel rechts (wie im Menü des
/// Systems); die Erklärung nur als Tooltip.
pub fn eintrag<'a, M: Clone + 'a>(
    titel: &'static str,
    erklaerung: Option<&'a str>,
    kuerzel: &'static str,
    nachricht: Option<M>,
    symbol_pfad: Option<&'static str>,
    aktiv: bool,
) -> Element<'a, M> {
    let mut zeile = Row::new().spacing(10).align_y(Alignment::Center);
    if let Some(p) = symbol_pfad {
        let farbe = if nachricht.is_some() {
            stil::BLAU
        } else {
            stil::RAND
        };
        zeile = zeile.push(symbol(p, 18.0, farbe));
    }
    zeile = zeile.push(t(titel).width(Length::Fill)).push(
        text(kuerzel)
            .size(11)
            .font(stil::MONO)
            .style(stil::gedaempft),
    );
    let knopf = button(zeile)
        .padding([8, 12])
        .width(Length::Fill)
        .style(if aktiv {
            stil::flach_aktiv
        } else {
            stil::flach
        })
        .on_press_maybe(nachricht);
    match erklaerung {
        Some(e) => hinweis(knopf, e),
        None => knopf.into(),
    }
}

/// Dialog „Tastenkürzel“: je Kürzel (Taste, Bedeutung) eine Zeile, die Taste in Mono links.
/// `hoehe` begrenzt die Liste, längere rollen.
pub fn tastenkuerzel<'a, M: Clone + 'a>(
    kuerzel: impl IntoIterator<Item = (&'static str, &'static str)>,
    hoehe: f32,
    schliessen: M,
) -> Element<'a, M> {
    let liste = kuerzel
        .into_iter()
        .fold(Column::new().spacing(6), |c, (taste, bedeutung)| {
            c.push(
                row![
                    text(taste)
                        .size(13)
                        .font(stil::MONO)
                        .color(stil::BLAU_DUNKEL)
                        .width(230),
                    text(bedeutung).size(13).width(Length::Fill),
                ]
                .spacing(12),
            )
        });
    dialog(
        tr!("Tastenkürzel", "Keyboard shortcuts"),
        None,
        container(scrollable(container(liste).padding([0, 12])).height(hoehe))
            .width(Length::Fill)
            .into(),
        vec![
            button(t(tr!("Schließen", "Close")))
                .padding([7, 14])
                .style(stil::knopf)
                .on_press(schliessen.clone())
                .into(),
        ],
        620.0,
        schliessen,
    )
}
