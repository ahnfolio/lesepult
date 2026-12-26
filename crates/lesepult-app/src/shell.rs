//! Meldung, Menüs im Fenster und Dialoge.

use std::path::PathBuf;

use iced::widget::{Column, Row, button, column, container, space, text};
use iced::{Alignment, Element, Length, Padding};

use crate::aktualisierung::AktualisierungNachricht;
use crate::app::{App, Dialog, Meldung, Menue, Message, Workspace};
use crate::bildspeicher::Bildspeicher;
use crate::felder_werkzeug::FeldNachricht;
use crate::inspektor::InspektorNachricht;
use crate::layout_vorschau::VorschauNachricht;
use crate::projekt::ProjektTab;
use crate::spiegelseite::SpiegelNachricht;
use crate::{hilfe, konflikt, pruefen, seiten, speicherdienst};
use gestalt::{hinweis, linie, pfad, stil, symbol, t};

/// Höhe der Titelzeile ([`crate::titel`]).
pub(crate) const LEISTE_HOEHE: f32 = crate::titel::HOEHE;

/// Meldungsleiste unter den Leisten; mit Aktion als Knopf.
pub fn meldung(m: &Meldung) -> Element<'_, Message> {
    let mut zeile = Row::new()
        .spacing(10)
        .align_y(Alignment::Center)
        .padding([6, 16])
        .push(t(m.text.as_str()).width(Length::Fill));
    if let Some((titel, nachricht)) = &m.aktion {
        zeile = zeile.push(
            button(t(titel.as_str()))
                .padding([4, 12])
                .style(stil::knopf)
                .on_press(nachricht.clone()),
        );
    }
    zeile = zeile.push(
        button(symbol(pfad::KREUZ, 14.0, stil::TEXT2))
            .padding(4)
            .style(stil::flach)
            .on_press(Message::MeldungSchliessen),
    );
    container(zeile)
        .style(stil::meldung(m.fehler))
        .width(Length::Fill)
        .into()
}

/// Bleibende Meldung: Die Einstellungsdatei ist kaputt (Regel R35), nichts wird
/// gespeichert. Ohne Schließen-Knopf; „Im Ordner zeigen“ öffnet ihren Ordner.
pub fn einstellungen_kaputt(text: &str, ordner: Option<PathBuf>) -> Element<'_, Message> {
    let mut zeile = Row::new()
        .spacing(10)
        .align_y(Alignment::Center)
        .padding([6, 16])
        .push(symbol(pfad::WARN, 16.0, stil::FEHLER_TEXT))
        .push(t(text).width(Length::Fill));
    if let Some(o) = ordner {
        zeile = zeile.push(
            button(t("Im Ordner zeigen"))
                .padding([4, 12])
                .style(stil::knopf)
                .on_press(Message::ImOrdnerZeigen(o)),
        );
    }
    container(zeile)
        .style(stil::meldung(true))
        .width(Length::Fill)
        .into()
}

/// Inhalt des aktiven Workspace: Seiten; Prüfen und Abschreiben zeigen die offene Seite
/// mit dem Foto links (Abschreiben baut Task 26 aus).
pub fn workspace<'a>(
    p: &'a ProjektTab,
    bilder: &'a Bildspeicher,
    skalierung: f32,
) -> Element<'a, Message> {
    match p.workspace {
        Workspace::Seiten => seiten::ansicht(p, bilder),
        Workspace::Pruefen => pruefen::ansicht(p, skalierung),
        Workspace::Abschreiben => crate::abschreiben::ansicht(p, skalierung),
        Workspace::Aufbereiten => crate::aufbereiten::liste::ansicht(p, skalierung),
    }
}

/// Eintrag eines aufgeklappten Menüs: Symbol, Titel, Kürzel rechts (wie im Menü des
/// Systems); die Erklärung nur als Tooltip.
fn eintrag<'a>(
    titel: &'static str,
    erklaerung: Option<&'a str>,
    kuerzel: &'static str,
    nachricht: Option<Message>,
    symbol_pfad: Option<&'static str>,
    aktiv: bool,
) -> Element<'a, Message> {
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

/// Bearbeiten › „Zeile“ (Task 25a): Überschrift und die Befehle für die gewählte Zeile.
fn zeile_menue<'a>(offen: bool) -> Element<'a, Message> {
    let befehle: [(&'static str, &'static str, &'static str, Message); 7] = [
        (
            "Zeile darüber",
            "Neue leere Zeile über der gewählten",
            "",
            Message::ZeileDarueber,
        ),
        (
            "Zeile darunter",
            "Neue leere Zeile unter der gewählten",
            "",
            Message::ZeileDarunter,
        ),
        (
            "Zeile teilen",
            "Am ersten Tabulator; im Feld an der Schreibmarke, im Foto mit Cmd/Strg+Klick in den Kasten (Taste l)",
            hilfe::taste(hilfe::ZEILE_TEILEN),
            Message::ZeileTeilen,
        ),
        (
            "Mit nächster zusammenführen",
            "Die nächste Zeile mit Tabulator anhängen",
            "",
            Message::ZeilenZusammenfuehren,
        ),
        (
            "Nach oben",
            "In der Lesereihenfolge nach oben, die Lage bleibt",
            hilfe::taste_nr(hilfe::ZEILE_VERSCHIEBEN, 0),
            Message::ZeileNachOben,
        ),
        (
            "Nach unten",
            "In der Lesereihenfolge nach unten, die Lage bleibt",
            hilfe::taste_nr(hilfe::ZEILE_VERSCHIEBEN, 1),
            Message::ZeileNachUnten,
        ),
        (
            "Zeile löschen",
            "Eine Zeile mit Text erst nach Rückfrage",
            hilfe::taste_nr(hilfe::ZEILE_LOESCHEN, 0),
            Message::ZeileLoeschen,
        ),
    ];
    befehle
        .into_iter()
        .fold(
            Column::new()
                .spacing(2)
                .push(container(text("Zeile").size(11).style(stil::gedaempft)).padding([2, 12])),
            |spalte, (titel, tipp, taste, m)| {
                spalte.push(eintrag(
                    titel,
                    Some(tipp),
                    taste,
                    offen.then_some(m),
                    None,
                    false,
                ))
            },
        )
        .into()
}

/// Bearbeiten › „Felder und Zeilen aus dem Foto …“ (Task 25d): mit offener Seite; gesperrt
/// aus, der Tooltip nennt den Grund.
fn felder_eintrag(projekt: Option<&ProjektTab>) -> Element<'_, Message> {
    let offen = projekt.is_some_and(|p| p.offen.is_some() && p.workspace.mit_seite());
    let grund = projekt.and_then(crate::felder_werkzeug::sperrgrund);
    eintrag(
        crate::layout_vorschau::ERKENNEN_TEXT,
        Some(grund.unwrap_or(
            "Blöcke und Zeilen im Foto erkennen – erst eine Vorschau, übernommen wird nur auf Wunsch",
        )),
        "",
        (offen && grund.is_none()).then_some(Message::Vorschau(VorschauNachricht::Erkennen)),
        None,
        false,
    )
}

/// Aufgeklapptes Menü als Ebene über der Oberfläche.
pub fn menue_overlay(app: &App, menue: Menue) -> Element<'_, Message> {
    let projekt = app.projekt();
    let offen = projekt.is_some();
    let breite = app.fenster.map_or(1440.0, |f| f.width);
    let menue_x = |m| crate::titel::menue_x(app, m, breite);
    let ws_eintraege = |als_auswahl: bool| {
        projekt
            .map_or(Workspace::ALLE.to_vec(), Workspace::fuer)
            .into_iter()
            // „Seiten“ öffnet dort die Leiste daneben, die Übersicht steht in ihr.
            .filter(|ws| !als_auswahl || *ws != Workspace::Seiten)
            .fold(Column::new().spacing(2), |spalte, ws| {
                spalte.push(eintrag(
                    ws.name(),
                    Some(ws.beschreibung()),
                    ws.kuerzel(),
                    offen.then_some(Message::WorkspaceWaehlen(ws)),
                    Some(ws.pfad()),
                    als_auswahl && projekt.map(|p| p.workspace) == Some(ws),
                ))
            })
    };
    let (links, oben, inhalt): (f32, f32, Element<'_, Message>) = match menue {
        Menue::Workspace => (
            if projekt.is_some_and(|p| p.workspace == Workspace::Aufbereiten) {
                108.0
            } else {
                11.0
            },
            LEISTE_HOEHE
                + if projekt.is_some_and(|p| !p.workspace.mit_seite()) {
                    50.0
                } else {
                    80.0
                },
            ws_eintraege(true).into(),
        ),
        Menue::Gruppe(art) => {
            return match projekt {
                Some(p) => crate::band::gruppe_menue(p, art, LEISTE_HOEHE + 8.0),
                None => space().into(),
            };
        }
        Menue::Tabs => return crate::titel::tabs_menue(app),
        Menue::AnsichtFuss | Menue::Zoom => {
            return match projekt {
                Some(p) => crate::fussleiste::menue(p, menue),
                None => space().into(),
            };
        }
        Menue::Bearbeiten => {
            let zurueck = projekt.and_then(|p| p.rueckgaengig_text());
            let vor = projekt.and_then(|p| p.wiederholen_text());
            (
                menue_x(menue),
                LEISTE_HOEHE,
                column![
                    eintrag(
                        "Rückgängig",
                        zurueck,
                        hilfe::taste(hilfe::RUECKGAENGIG),
                        zurueck.map(|_| Message::Rueckgaengig),
                        None,
                        false
                    ),
                    eintrag(
                        "Wiederholen",
                        vor,
                        hilfe::taste_nr(hilfe::WIEDERHOLEN, 0),
                        vor.map(|_| Message::Wiederholen),
                        None,
                        false
                    ),
                    linie(),
                    zeile_menue(offen),
                    linie(),
                    felder_eintrag(projekt),
                    linie(),
                    eintrag(
                        "Suchen",
                        Some("In allen Seiten des Projekts"),
                        hilfe::taste_nr(hilfe::SUCHEN, 1),
                        offen.then_some(Message::SucheFokus),
                        Some(pfad::LUPE),
                        false
                    ),
                ]
                .spacing(2)
                .into(),
            )
        }
        Menue::Ansicht => (
            menue_x(menue),
            LEISTE_HOEHE,
            ws_eintraege(false)
                .push(linie())
                .push(eintrag(
                    "Markierungen",
                    Some("Marken der unsicheren Stellen im Foto"),
                    "",
                    offen.then_some(Message::MarkenUmschalten),
                    None,
                    false,
                ))
                .push(eintrag(
                    "Gekoppelt",
                    Some("Foto und Abschrift folgen einander"),
                    "",
                    offen.then_some(Message::KopplungUmschalten),
                    None,
                    false,
                ))
                .push(eintrag(
                    "Einpassen",
                    Some("Foto in der Breite einpassen"),
                    "",
                    offen.then_some(Message::FotoEinpassen),
                    Some(pfad::GANZ),
                    false,
                ))
                .push(linie())
                .push(eintrag(
                    "Spiegelseite / Liste",
                    Some("Abschrift an ihrer Stelle oder als Liste"),
                    "",
                    offen.then_some(Message::Spiegel(SpiegelNachricht::Umschalten)),
                    None,
                    false,
                ))
                .push(eintrag(
                    "Foto durchscheinen",
                    Some("Foto blass hinter der Spiegelseite"),
                    "",
                    offen.then_some(Message::Spiegel(SpiegelNachricht::Durchscheinen)),
                    None,
                    false,
                ))
                .push(eintrag(
                    "Unterlage ausblenden",
                    Some("Tisch, Tuch und Nachbarseiten im Foto blass überdecken"),
                    "",
                    offen.then_some(Message::UnterlageUmschalten),
                    None,
                    false,
                ))
                .push(eintrag(
                    "Felder und Zeilen im Foto",
                    Some("Bleiben zu sehen, auch ohne Werkzeug"),
                    hilfe::taste(hilfe::FELDER),
                    offen.then_some(Message::Feld(FeldNachricht::ZeigenUmschalten)),
                    None,
                    false,
                ))
                .push(linie())
                .push(eintrag(
                    "Inspektor in „Abschreiben“",
                    Some(crate::inspektor::WERKZEUG_TIPP),
                    "",
                    offen.then_some(Message::Inspektor(InspektorNachricht::Umschalten)),
                    None,
                    false,
                ))
                .push(eintrag(
                    "Nachschlagen",
                    Some("Reiter „Nachschlagen“: Einträge zum Wort an der Schreibmarke"),
                    "",
                    offen.then_some(Message::NachschlagenZeigen),
                    None,
                    false,
                ))
                .into(),
        ),
        Menue::Hilfe => (
            menue_x(menue),
            LEISTE_HOEHE,
            column![
                eintrag(
                    "Tastenkürzel",
                    None,
                    "",
                    Some(Message::TastenkuerzelZeigen),
                    None,
                    false
                ),
                eintrag(
                    "Nach neuer Fassung suchen",
                    Some("Auch ohne Klick sieht Lesepult einmal am Tag nach (abschaltbar unter Einstellungen › Allgemein)"),
                    "",
                    Some(Message::Aktualisierung(AktualisierungNachricht::Suchen)),
                    None,
                    false
                ),
                eintrag(
                    "Über Lesepult",
                    Some(concat!(
                        "Abschriften am Foto prüfen, Version ",
                        env!("CARGO_PKG_VERSION")
                    )),
                    "",
                    None,
                    None,
                    false
                ),
            ]
            .spacing(2)
            .into(),
        ),
    };
    container(container(inhalt).style(stil::menue).padding(6).width(300))
        .padding(Padding {
            top: oben,
            left: links,
            right: 0.0,
            bottom: 0.0,
        })
        .into()
}

/// Dialog als Ebene über allem.
pub fn dialog<'a>(app: &'a App, d: &'a Dialog) -> Element<'a, Message> {
    match d {
        Dialog::Einstellungen => crate::einstellungen::dialog(app),
        Dialog::Tastenkuerzel => crate::hilfe::dialog(),
        Dialog::Uebergabe => app
            .projekt()
            .map_or_else(|| space().into(), crate::aufbereiten::uebergeben::dialog),
        Dialog::Vorauswahl => app.projekt().map_or_else(
            || space().into(),
            |t| crate::aufbereiten::regeln::dialog(&t.aufbereiten),
        ),
        Dialog::Konflikt { tab, bestaetigen } => konflikt::dialog(app, *tab, *bestaetigen),
        Dialog::NichtGespeichert { was, fehler } => {
            speicherdienst::nicht_gespeichert_dialog(app, was, fehler)
        }
        Dialog::Notablage => speicherdienst::notablage_dialog(app),
        Dialog::ZeileLoeschen { frage, .. } => crate::zeilenlage::loesch_dialog(frage),
        Dialog::FeldLoeschen { .. } => crate::felder_werkzeug::loesch_dialog(),
        Dialog::Ersetzen { frage, .. } => crate::suche::rueckfrage(frage),
        Dialog::Export(e) => crate::export::dialog(app, e),
        Dialog::NeuesProjekt(d) => crate::neu::dialog(d),
        Dialog::Lauf => crate::neu::lauf_dialog(app),
        Dialog::Bericht(b) => crate::neu::bericht_dialog(b),
        Dialog::Weitergeben(d) => crate::weitergabe::weitergeben_dialog(app, d),
        Dialog::PaketEinlesen(d) => crate::weitergabe::einlesen_dialog(d),
        Dialog::DiktatRest => crate::diktat::rest_dialog(app),
        Dialog::Aktualisierung => crate::aktualisierung::dialog(app),
        Dialog::DiktatModell => crate::diktat::modell_dialog(app),
        Dialog::Haengt { was } => speicherdienst::haengt_dialog(app, was),
    }
}
