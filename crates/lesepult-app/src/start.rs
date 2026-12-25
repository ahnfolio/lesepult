//! Datei-Ansicht (Entwurf „Start“): Aktionen links, „Zuletzt geöffnet“ rechts.
//!
//! Unterzeilen und Tastenkürzel der Aktionen stehen nur im Tooltip.

use iced::widget::{Column, button, column, container, row, scrollable, space, text};
use iced::{Alignment, Color, Element, Length, Theme};

use crate::app::{App, Message};
use crate::neu::NeuNachricht;
use crate::weitergabe::WeitergabeNachricht;
use crate::{hilfe, menueleiste};
use gestalt::{halbfett, hinweis, klein, linie, pfad, stil, symbol, t};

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
fn aktion<'a>(
    p: &'static str,
    titel: &'a str,
    tipp: &'a str,
    nachricht: Option<Message>,
) -> Element<'a, Message> {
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

pub fn datei_ansicht(app: &App) -> Element<'_, Message> {
    let projekt = app.projekt();
    let mut links = Column::new().spacing(12).width(Length::FillPortion(2));
    if let Some(p) = projekt {
        links = links.push(hinweis(
            button(
                row![
                    symbol(pfad::ZURUECK, 16.0, stil::TINTE),
                    t(format!("Zurück zu {}", p.anzeigename()))
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding([8, 12])
            .style(stil::flach)
            .on_press(Message::ZurueckZumProjekt),
            hilfe::taste(hilfe::ESC),
        ));
    }
    links = links
        .push(container(halbfett("Lesepult", 28)).padding([0, 0]))
        .push(aktion(
            pfad::PLUS,
            "Neues Projekt …",
            "Aus einem Ordner mit Fotos",
            Some(Message::Neu(NeuNachricht::Zeigen)),
        ))
        .push(aktion(
            pfad::ORDNER,
            "Öffnen …",
            hilfe::mit_taste("Projekt aus einem Ordner öffnen", hilfe::OEFFNEN),
            Some(Message::Oeffnen),
        ))
        .push(aktion(
            pfad::DOKUMENT,
            "Projektdatei einlesen …",
            "Ein weitergegebenes Projekt (.lesepult) auf diesen Rechner holen",
            Some(Message::Weitergabe(WeitergabeNachricht::DateiWaehlen)),
        ));
    if projekt.is_some() {
        links = links.push(aktion(
            pfad::EXPORT,
            "Exportieren …",
            hilfe::mit_taste(
                "Text, Word oder ODT aus den Abschriften",
                hilfe::EXPORTIEREN,
            ),
            Some(Message::ExportZeigen),
        ));
        links = links.push(aktion(
            pfad::PFEIL,
            "Projekt weitergeben …",
            "Das ganze Projekt als eine Datei, für einen anderen Rechner",
            Some(Message::Weitergabe(WeitergabeNachricht::Zeigen)),
        ));
        links = links.push(aktion(
            pfad::KREUZ,
            "Projekt schließen",
            hilfe::mit_taste("Den Tab des Projekts schließen", hilfe::SCHLIESSEN),
            Some(Message::AktivenTabSchliessen),
        ));
    }
    // Unter Windows und Linux steht „Einstellungen …“ unter Datei, unter macOS im Menü
    // „Lesepult“ der Systemleiste.
    if !menueleiste::aktiv() {
        links = links.push(aktion(
            pfad::RASTER,
            "Einstellungen …",
            hilfe::mit_taste("Python-App, Fristen, Ansicht", hilfe::EINSTELLUNGEN),
            Some(Message::EinstellungenZeigen),
        ));
    }

    let inhalt = row![
        container(links).max_width(380),
        container(zuletzt(app)).width(Length::FillPortion(3))
    ]
    .spacing(40)
    .padding([40, 48]);
    scrollable(inhalt)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// Karte „Zuletzt geöffnet“: je Projektordner eine Zeile, der Pfad im Tooltip.
fn zuletzt(app: &App) -> Element<'_, Message> {
    let mut kopf = row![
        halbfett("Zuletzt geöffnet", 17),
        space().width(Length::Fill)
    ]
    .align_y(Alignment::Center)
    .padding([14, 16]);
    if app.einstellungen.programmordner.is_some() {
        kopf = kopf.push(hinweis(
            button(
                text("Aus der Python-App übernehmen")
                    .size(13)
                    .font(stil::SANS),
            )
            .padding([4, 8])
            .style(stil::flach)
            .on_press(Message::PythonProjekteUebernehmen),
            "Projekte aus einstellungen.json der Python-App in diese Liste holen",
        ));
    }
    let mut liste = Column::new().push(kopf);
    if app.einstellungen.zuletzt.is_empty() {
        liste = liste
            .push(linie())
            .push(container(klein("Noch keine Projekte geöffnet.")).padding([14, 16]));
    }
    for ordner in &app.einstellungen.zuletzt {
        let zeile = button(
            row![
                symbol(pfad::DOKUMENT, 24.0, stil::GRUEN),
                text(app.zuletzt_name(ordner))
                    .size(15)
                    .font(stil::SANS_HALBFETT)
            ]
            .spacing(14)
            .align_y(Alignment::Center),
        )
        .padding([14, 16])
        .width(Length::Fill)
        .style(stil::zeile(false))
        .on_press(Message::ZuletztOeffnen(ordner.clone()));
        let zeile: Element<'_, Message> = match ordner.to_str() {
            Some(pfad) => hinweis(zeile, pfad),
            None => zeile.into(),
        };
        liste = liste.push(linie()).push(zeile);
    }
    container(column![liste])
        .style(stil::karte)
        .width(Length::Fill)
        .into()
}
