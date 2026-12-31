//! Was die Abkürzungen der gewählten Zeile heißen, über ihren Einträgen in „Eintragen“: Die
//! Abschrift bleibt bei „Joh.“, „Johann“ steht dabei.

use gestalt::{halbfett, stil, t};
use iced::widget::{Column, Row, button, container, space};
use iced::{Alignment, Element, Length, Padding};
use lesepult_kern::aufbereiten::abkuerzungen::enthaelt;
use lesepult_kern::kurzschrift::text_verdeckt;

use super::abkuerzungen::Schluessel;
use super::{AufbereitenNachricht as N, senden};
use crate::app::{Message, Workspace};
use crate::inspektor::gewaehlte_zeile;
use crate::projekt::ProjektTab;
use crate::pruefen::OffeneSeite;

/// Eine Abkürzung der Zeile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InZeile {
    pub schluessel: Schluessel,
    /// `None`: noch offen.
    pub heisst: Option<String>,
    /// Das sagt die KI, und noch niemand hat es geprüft.
    pub ki: bool,
}

/// Die Abkürzungen der gewählten Zeile, in der Reihenfolge, in der sie dastehen.
pub fn der_zeile(tab: &ProjektTab, o: &OffeneSeite) -> Vec<InZeile> {
    let Some(z) = gewaehlte_zeile(o).and_then(|i| o.seite.zeile(i)) else {
        return Vec::new();
    };
    let text = text_verdeckt(z);
    let mut aus: Vec<InZeile> = Vec::new();
    let alle = tab.aufbereiten.abkuerzungen().iter();
    for k in alle.filter(|k| !k.keine_abkuerzung() && enthaelt(&text, &k.kurz)) {
        // „Joh.“ kann es als Vorname und für die ganze Abschrift geben: Das Festgelegte zählt.
        let schon = aus.iter().position(|a| a.schluessel.1 == k.kurz);
        let ki = k.ki.as_ref().filter(|ki| k.ki_ueberall && ki.gilt);
        let neu = InZeile {
            schluessel: k.schluessel(),
            heisst: (k.bedeutung())
                .or(ki.map(|ki| ki.wert.as_str()))
                .map(str::to_owned),
            ki: ki.is_some(),
        };
        match schon {
            Some(i) if aus[i].heisst.is_none() => aus[i] = neu,
            Some(_) => {}
            None => aus.push(neu),
        }
    }
    aus.sort_by_key(|a| text.find(&a.schluessel.1));
    aus
}

pub(crate) fn ansicht<'a>(tab: &'a ProjektTab, o: &'a OffeneSeite) -> Element<'a, Message> {
    let alle = match tab.workspace {
        Workspace::Eintragen => der_zeile(tab, o),
        _ => Vec::new(),
    };
    if alle.is_empty() {
        return space().into();
    }
    let (klar, offen): (Vec<_>, Vec<_>) = alle.into_iter().partition(|a| a.heisst.is_some());
    let mut c = Column::new().spacing(4);
    for a in klar {
        let h = a.heisst.unwrap_or_default();
        let satz = if a.ki {
            trf!("heißt {h} (KI, ungeprüft)", "means {h} (AI, not reviewed)")
        } else {
            trf!("heißt {h}", "means {h}")
        };
        let r = Row::new()
            .spacing(6)
            .align_y(Alignment::Center)
            .push(halbfett(a.schluessel.1, 13))
            .push(t(satz).size(13).style(stil::text2));
        c = c.push(r.wrap());
    }
    if !offen.is_empty() {
        let mut r = Row::new().spacing(4).align_y(Alignment::Center).push(
            t(tr!("Offene Abkürzungen:", "Open abbreviations:"))
                .size(13)
                .color(stil::BERNSTEIN),
        );
        // Ein Klick zeigt die Abkürzung in „Aufbereiten“.
        for a in offen {
            r = r.push(
                button(halbfett(a.schluessel.1.clone(), 13).color(stil::BLAU_DUNKEL))
                    .padding([1, 5])
                    .style(stil::flach)
                    .on_press(senden(N::KurzZeigen(a.schluessel))),
            );
        }
        c = c.push(r.wrap());
    }
    container(
        container(c)
            .padding([8, 10])
            .width(Length::Fill)
            .style(stil::karte),
    )
    .padding(Padding::ZERO.bottom(10))
    .into()
}
