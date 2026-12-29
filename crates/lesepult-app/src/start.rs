//! Datei-Ansicht (Entwurf „Start“): Aktionen links, das offene Projekt und
//! „Zuletzt geöffnet“ rechts.
//!
//! Unterzeilen und Tastenkürzel der Aktionen stehen nur im Tooltip.

use std::collections::BTreeSet;

use iced::Element;
use iced::widget::{button, text};

use crate::app::{App, Message};
use crate::neu::NeuNachricht;
use crate::projekt::ProjektTab;
use crate::seiten::ist_band;
use crate::weitergabe::WeitergabeNachricht;
use crate::{hilfe, menueleiste};
use gestalt::start::aktion;
use gestalt::{hinweis, pfad, stil};

pub fn datei_ansicht(app: &App) -> Element<'_, Message> {
    let projekt = app.projekt();
    let zurueck = projekt.map(|p| {
        gestalt::start::zurueck(
            trf!("Zurück zu {}", "Back to {}", p.anzeigename()),
            hilfe::taste(hilfe::ESC.t()),
            Message::ZurueckZumProjekt,
        )
    });
    let mut links = vec![
        aktion(
            pfad::PLUS,
            tr!("Neues Projekt …", "New project …"),
            tr!("Aus einem Ordner mit Fotos", "From a folder of photos"),
            Some(Message::Neu(NeuNachricht::Zeigen)),
        ),
        aktion(
            pfad::ORDNER,
            tr!("Öffnen …", "Open …"),
            hilfe::mit_taste(
                tr!(
                    "Projekt aus einem Ordner öffnen",
                    "Open a project from a folder"
                ),
                hilfe::OEFFNEN.t(),
            ),
            Some(Message::Oeffnen),
        ),
        aktion(
            pfad::DOKUMENT,
            tr!("Projektdatei einlesen …", "Import project file …"),
            tr!(
                "Ein weitergegebenes Projekt (.lesepult) auf diesen Rechner holen",
                "Bring a shared project (.lesepult) to this computer"
            ),
            Some(Message::Weitergabe(WeitergabeNachricht::DateiWaehlen)),
        ),
        aktion(
            pfad::HAUS,
            tr!("Beispiel öffnen", "Open example"),
            tr!(
                "Ein erfundenes Dorf zum Ausprobieren. Du arbeitest in einer eigenen Kopie.",
                "An invented village to try things out. You work in your own copy."
            ),
            Some(Message::BeispielOeffnen),
        ),
    ];
    if projekt.is_some() {
        links.push(aktion(
            pfad::EXPORT,
            tr!("Exportieren …", "Export …"),
            hilfe::mit_taste(
                tr!(
                    "Text, Word oder ODT aus den Abschriften",
                    "Text, Word or ODT from the transcriptions"
                ),
                hilfe::EXPORTIEREN.t(),
            ),
            Some(Message::ExportZeigen),
        ));
        links.push(aktion(
            pfad::PFEIL,
            tr!("Projekt weitergeben …", "Share project …"),
            tr!(
                "Das ganze Projekt als eine Datei, für einen anderen Rechner",
                "The whole project as one file, for another computer"
            ),
            Some(Message::Weitergabe(WeitergabeNachricht::Zeigen)),
        ));
        links.push(aktion(
            pfad::KREUZ,
            tr!("Projekt schließen", "Close project"),
            hilfe::mit_taste(
                tr!("Den Tab des Projekts schließen", "Close the project’s tab"),
                hilfe::SCHLIESSEN.t(),
            ),
            Some(Message::AktivenTabSchliessen),
        ));
    }
    // Unter Windows und Linux steht „Einstellungen …“ unter Datei, unter macOS im Menü
    // „Lesepult“ der Systemleiste.
    if !menueleiste::aktiv() {
        links.push(aktion(
            pfad::RASTER,
            tr!("Einstellungen …", "Settings …"),
            hilfe::mit_taste(
                tr!(
                    "Python-App, Fristen, Ansicht",
                    "Python app, time limits, view"
                ),
                hilfe::EINSTELLUNGEN.t(),
            ),
            Some(Message::EinstellungenZeigen),
        ));
    }

    let mut karten = Vec::new();
    if let Some(p) = projekt {
        karten.push(projekt_karte(p));
    }
    karten.push(zuletzt(app));
    gestalt::start::ansicht("Lesepult", zurueck, links, karten)
}

/// Karte des offenen Projekts: Seiten, Bände und was zu prüfen ist.
fn projekt_karte(p: &ProjektTab) -> Element<'_, Message> {
    let wort =
        |n: usize, eins: &'static str, mehr: &'static str| (n, if n == 1 { eins } else { mehr });
    let mut zahlen = vec![wort(
        p.seiten.len(),
        tr!("Seite", "page"),
        tr!("Seiten", "pages"),
    )];
    let gruppen: BTreeSet<&str> = p.seiten.iter().map(|k| k.gruppe.as_str()).collect();
    if gruppen.len() > 1 {
        // Nur nummerierte Ordner („VI“) heißen in der App „Band“.
        zahlen.push(if gruppen.iter().all(|g| ist_band(g)) {
            (gruppen.len(), tr!("Bände", "volumes"))
        } else {
            (gruppen.len(), tr!("Ordner", "folders"))
        });
    }
    zahlen.push((
        crate::inspektor::zu_pruefen(p) as usize,
        tr!("zu prüfen", "to review"),
    ));
    gestalt::start::projekt(
        p.anzeigename(),
        p.projekt.daten.display().to_string(),
        zahlen,
        None,
    )
}

/// Karte „Zuletzt geöffnet“: je Projektordner eine Zeile, der Pfad im Tooltip.
fn zuletzt(app: &App) -> Element<'_, Message> {
    let uebernehmen = app.einstellungen.programmordner.is_some().then(|| {
        hinweis(
            button(
                text(tr!(
                    "Aus der Python-App übernehmen",
                    "Import from the Python app"
                ))
                .size(13)
                .font(stil::SANS),
            )
            .padding([4, 8])
            .style(stil::flach)
            .on_press(Message::PythonProjekteUebernehmen),
            tr!(
                "Projekte aus einstellungen.json der Python-App in diese Liste holen",
                "Add the projects from the Python app’s einstellungen.json to this list"
            ),
        )
    });
    let projekte = app
        .einstellungen
        .zuletzt
        .iter()
        .map(|ordner| gestalt::start::Zuletzt {
            name: app.zuletzt_name(ordner).to_string(),
            ort: ordner.to_str().map(str::to_owned),
            nachricht: Message::ZuletztOeffnen(ordner.clone()),
        })
        .collect();
    gestalt::start::zuletzt(pfad::DOKUMENT, stil::GRUEN, uebernehmen, projekte)
}
