//! Meldung, Menüs im Fenster und Dialoge.

use std::path::PathBuf;

use iced::widget::{Column, Row, button, column, container, space, text};
use iced::{Alignment, Element, Length, Padding};

use crate::aktualisierung::AktualisierungNachricht;
use crate::app::{App, Dialog, Meldung, Menue, Message, Workspace};
use crate::eintragsarten::ArtenNachricht;
use crate::felder_werkzeug::FeldNachricht;
use crate::inspektor::InspektorNachricht;
use crate::layout_vorschau::VorschauNachricht;
use crate::projekt::ProjektTab;
use crate::spiegelseite::SpiegelNachricht;
use crate::{hilfe, konflikt, seiten, speicherdienst};
use gestalt::menue::eintrag;
use gestalt::{linie, pfad, stil, symbol, t};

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
            button(t(tr!("Im Ordner zeigen", "Show in folder")))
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
pub fn workspace<'a>(app: &'a App, p: &'a ProjektTab) -> Element<'a, Message> {
    let skalierung = app.skalierung;
    match p.workspace {
        Workspace::Seiten => seiten::ansicht(p, &app.bilder),
        Workspace::Pruefen | Workspace::Abschreiben | Workspace::Eintragen => {
            let fenster = app.fenster.unwrap_or(iced::Size::new(1440.0, 900.0));
            crate::anordnung::ansicht(p, &app.lage, fenster, skalierung)
        }
        Workspace::Aufbereiten | Workspace::Fehlt => {
            crate::aufbereiten::liste::ansicht(p, skalierung)
        }
    }
}

/// Bearbeiten › „Zeile“ (Task 25a): Überschrift und die Befehle für die gewählte Zeile.
fn zeile_menue<'a>(offen: bool) -> Element<'a, Message> {
    let befehle: [(&'static str, &'static str, &'static str, Message); 7] = [
        (
            tr!("Zeile darüber", "Line above"),
            tr!(
                "Neue leere Zeile über der gewählten",
                "New empty line above the selected one"
            ),
            "",
            Message::ZeileDarueber,
        ),
        (
            tr!("Zeile darunter", "Line below"),
            tr!(
                "Neue leere Zeile unter der gewählten",
                "New empty line below the selected one"
            ),
            "",
            Message::ZeileDarunter,
        ),
        (
            tr!("Zeile teilen", "Split line"),
            tr!(
                "Am ersten Tabulator; im Feld an der Schreibmarke, im Foto mit Cmd/Strg+Klick in den Kasten (Taste l)",
                "At the first tab; in the field at the cursor, in the photo with Cmd/Ctrl+click into the box (key l)"
            ),
            hilfe::taste(hilfe::ZEILE_TEILEN.t()),
            Message::ZeileTeilen,
        ),
        (
            tr!("Mit nächster zusammenführen", "Merge with next"),
            tr!(
                "Die nächste Zeile mit Tabulator anhängen",
                "Append the next line with a tab"
            ),
            "",
            Message::ZeilenZusammenfuehren,
        ),
        (
            tr!("Nach oben", "Move up"),
            tr!(
                "In der Lesereihenfolge nach oben, die Lage bleibt",
                "Up in the reading order, the position stays"
            ),
            hilfe::taste_nr(hilfe::ZEILE_VERSCHIEBEN.t(), 0),
            Message::ZeileNachOben,
        ),
        (
            tr!("Nach unten", "Move down"),
            tr!(
                "In der Lesereihenfolge nach unten, die Lage bleibt",
                "Down in the reading order, the position stays"
            ),
            hilfe::taste_nr(hilfe::ZEILE_VERSCHIEBEN.t(), 1),
            Message::ZeileNachUnten,
        ),
        (
            tr!("Zeile löschen", "Delete line"),
            tr!(
                "Eine Zeile mit Text erst nach Rückfrage",
                "A line with text only after asking"
            ),
            hilfe::taste_nr(hilfe::ZEILE_LOESCHEN.t(), 0),
            Message::ZeileLoeschen,
        ),
    ];
    befehle
        .into_iter()
        .fold(
            Column::new().spacing(2).push(
                container(text(tr!("Zeile", "Line")).size(11).style(stil::gedaempft))
                    .padding([2, 12]),
            ),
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
        crate::layout_vorschau::ERKENNEN_TEXT.t(),
        Some(grund.unwrap_or(
            tr!("Blöcke und Zeilen im Foto erkennen – erst eine Vorschau, übernommen wird nur auf Wunsch", "Detect blocks and lines in the photo – a preview first, applied only if you want"),
        )),
        "",
        (offen && grund.is_none()).then_some(Message::Vorschau(VorschauNachricht::Erkennen)),
        None,
        false,
    )
}

/// Das aufgeklappte Menü (für Tests).
pub const MENUE: iced::widget::Id = iced::widget::Id::new("menue");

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
                    als_auswahl && projekt.is_some_and(|p| p.workspace.punkt() == ws),
                ))
            })
    };
    let (links, oben, inhalt): (f32, f32, Element<'_, Message>) = match menue {
        Menue::Workspace => {
            let (x, y) = crate::band::auswahl_ort(projekt.map_or(Workspace::Seiten, |p| p.workspace));
            (x, LEISTE_HOEHE + y, ws_eintraege(true).into())
        }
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
                        tr!("Rückgängig", "Undo"),
                        zurueck,
                        hilfe::taste(hilfe::RUECKGAENGIG.t()),
                        zurueck.map(|_| Message::Rueckgaengig),
                        None,
                        false
                    ),
                    eintrag(
                        tr!("Wiederholen", "Redo"),
                        vor,
                        hilfe::taste_nr(hilfe::WIEDERHOLEN.t(), 0),
                        vor.map(|_| Message::Wiederholen),
                        None,
                        false
                    ),
                    linie(),
                    zeile_menue(offen),
                    linie(),
                    felder_eintrag(projekt),
                    eintrag(
                        crate::eintragsarten::MENUE_TEXT.t(),
                        Some(tr!("Welche Angaben zu Personen, Häusern und anderem du festhältst", "Which details about people, houses and more you record")),
                        "",
                        projekt
                            .is_some_and(crate::eintragsarten::moeglich)
                            .then_some(Message::Eintragsarten(ArtenNachricht::Oeffnen)),
                        None,
                        false,
                    ),
                    eintrag(
                        crate::merkzettel::MENUE_TEXT.t(),
                        Some(tr!("Was dir beim Abschreiben aufgefallen ist", "What you noticed while transcribing")),
                        "",
                        projekt.map(|_| {
                            Message::Merkzettel(crate::merkzettel::MerkNachricht::Alle(true))
                        }),
                        None,
                        false,
                    ),
                    linie(),
                    eintrag(
                        tr!("Suchen", "Search"),
                        Some(tr!("In allen Seiten des Projekts", "In all pages of the project")),
                        hilfe::taste_nr(hilfe::SUCHEN.t(), 1),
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
                    tr!("Markierungen", "Markers"),
                    Some(tr!("Marken der unsicheren Stellen im Foto", "Marks of the unclear passages in the photo")),
                    "",
                    offen.then_some(Message::MarkenUmschalten),
                    None,
                    false,
                ))
                .push(eintrag(
                    tr!("Gekoppelt", "Linked"),
                    Some(tr!("Foto und Abschrift folgen einander", "Photo and transcription follow each other")),
                    "",
                    offen.then_some(Message::KopplungUmschalten),
                    None,
                    false,
                ))
                .push(eintrag(
                    tr!("Einpassen", "Fit"),
                    Some(tr!("Foto in der Breite einpassen", "Fit the width of the photo")),
                    "",
                    offen.then_some(Message::FotoEinpassen),
                    Some(pfad::GANZ),
                    false,
                ))
                .push(eintrag(
                    crate::anordnung::STANDARD.t(),
                    Some(tr!("Foto, Text und Reiter wie am Anfang", "Photo, text and tabs as they were at first")),
                    "",
                    offen.then_some(Message::Anordnung(crate::anordnung::AnordnungNachricht::Standard)),
                    None,
                    false,
                ))
                .push(linie())
                .push(eintrag(
                    tr!("Spiegelseite / Liste", "Facing page / list"),
                    Some(tr!("Abschrift an ihrer Stelle oder als Liste", "Transcription in its place or as a list")),
                    "",
                    offen.then_some(Message::Spiegel(SpiegelNachricht::Umschalten)),
                    None,
                    false,
                ))
                .push(eintrag(
                    tr!("Foto durchscheinen", "Show photo through text"),
                    Some(tr!("Foto blass hinter der Spiegelseite", "Photo faintly behind the facing page")),
                    "",
                    offen.then_some(Message::Spiegel(SpiegelNachricht::Durchscheinen)),
                    None,
                    false,
                ))
                .push(eintrag(
                    tr!("Unterlage ausblenden", "Hide background"),
                    Some(tr!("Tisch, Tuch und Nachbarseiten im Foto blass überdecken", "Cover table, cloth and neighbouring pages in the photo")),
                    "",
                    offen.then_some(Message::UnterlageUmschalten),
                    None,
                    false,
                ))
                .push(eintrag(
                    tr!("Felder und Zeilen im Foto", "Regions and lines in the photo"),
                    Some(tr!("Bleiben zu sehen, auch ohne Werkzeug", "Stay visible, even without a tool")),
                    hilfe::taste(hilfe::FELDER.t()),
                    offen.then_some(Message::Feld(FeldNachricht::ZeigenUmschalten)),
                    None,
                    false,
                ))
                .push(linie())
                .push(eintrag(
                    tr!("Inspektor in „Abschreiben“", "Inspector in “Transcribe”"),
                    Some(crate::inspektor::WERKZEUG_TIPP.t()),
                    "",
                    offen.then_some(Message::Inspektor(InspektorNachricht::Umschalten)),
                    None,
                    false,
                ))
                .push(eintrag(
                    tr!("Nachschlagen", "Reference"),
                    Some(tr!("Alle Einträge des Nachschlagewerks rechts neben dem Text", "All reference entries to the right of the text")),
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
                    tr!("Tastenkürzel", "Keyboard shortcuts"),
                    None,
                    "",
                    Some(Message::TastenkuerzelZeigen),
                    None,
                    false
                ),
                eintrag(
                    tr!("Nach neuer Fassung suchen", "Check for new version"),
                    Some(tr!("Auch ohne Klick sieht Lesepult einmal am Tag nach (abschaltbar unter Einstellungen › Allgemein)", "Lesepult also checks once a day by itself (can be turned off under Settings › General)")),
                    "",
                    Some(Message::Aktualisierung(AktualisierungNachricht::Suchen)),
                    None,
                    false
                ),
                eintrag(
                    tr!("Über Lesepult", "About Lesepult"),
                    Some(tr!(
                        concat!(
                            "Abschriften am Foto prüfen, Version ",
                            env!("CARGO_PKG_VERSION")
                        ),
                        concat!(
                            "Check transcriptions against the photo, version ",
                            env!("CARGO_PKG_VERSION")
                        )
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
    container(
        container(inhalt)
            .id(MENUE)
            .style(stil::menue)
            .padding(6)
            .width(300),
    )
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
        Dialog::Konflikt { tab, bestaetigen } => konflikt::dialog(app, *tab, *bestaetigen),
        Dialog::NichtGespeichert { was, fehler } => {
            speicherdienst::nicht_gespeichert_dialog(app, was, fehler)
        }
        Dialog::Notablage => speicherdienst::notablage_dialog(app),
        Dialog::ZeileLoeschen { frage, .. } => crate::zeilenlage::loesch_dialog(frage),
        Dialog::FeldLoeschen { .. } => crate::felder_werkzeug::loesch_dialog(),
        Dialog::Ersetzen { frage, .. } => crate::suche::rueckfrage(frage),
        Dialog::Export(e) => crate::export::dialog(app, e),
        Dialog::KiListe => app
            .projekt()
            .map_or_else(|| space().into(), crate::ki_liste::dialog),
        Dialog::Merkzettel => app
            .projekt()
            .map_or_else(|| space().into(), crate::merkzettel::dialog),
        Dialog::Eintragsarten(f) => crate::eintragsarten::dialog(f),
        Dialog::NeuesProjekt(d) => crate::neu::dialog(d),
        Dialog::SeiteOhneFoto(d) => crate::ohne_foto::dialog(d),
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
