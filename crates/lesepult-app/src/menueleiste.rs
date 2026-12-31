//! Menüleiste des Systems unter macOS (oben neben dem Apple-Symbol), nach dem Vorbild
//! der Hausgeschichte.
//!
//! Unter macOS stehen Lesepult (mit „Einstellungen …“), Datei, Bearbeiten, Ansicht,
//! Fenster und Hilfe in der Systemleiste; im Fenster bleibt nur „Datei“ für die
//! Datei-Ansicht. Unter Windows und Linux, und falls die Leiste nicht eingerichtet werden
//! konnte, stehen die Menüs im Fenster und „Einstellungen …“ unter Datei. `muda` gibt es
//! nur unter macOS (siehe `Cargo.toml`).

use iced::Subscription;

use crate::aktualisierung::AktualisierungNachricht;
use crate::app::{Message, Workspace};
use crate::felder_werkzeug::FeldNachricht;
use crate::inspektor::InspektorNachricht;
use crate::layout_vorschau::VorschauNachricht;
use crate::neu::NeuNachricht;
use crate::spiegelseite::SpiegelNachricht;
use crate::weitergabe::WeitergabeNachricht;

/// Kennungen aller eigenen Einträge (Standardeinträge wie „Dienste“ kommen von macOS).
/// „Beenden“ ist ein eigener Eintrag, damit es wie das Schließen des Fensters erst
/// speichert und auf das Ergebnis wartet (R38, R41).
pub const IDS: [&str; 38] = [
    "beenden",
    "einstellungen",
    "oeffnen",
    "datei-ansicht",
    "exportieren",
    "neues-projekt",
    "paket-einlesen",
    "beispiel",
    "weitergeben",
    "tab-schliessen",
    "rueckgaengig",
    "wiederholen",
    "suchen",
    "eintragsarten",
    "merkzettel",
    "ansicht-seiten",
    "ansicht-abschreiben",
    "ansicht-pruefen",
    "ansicht-aufbereiten",
    "ansicht-eintragen",
    "markierungen",
    "gekoppelt",
    "einpassen",
    "standardanordnung",
    "spiegelseite",
    "durchscheinen",
    "unterlage",
    "felder-zeigen",
    "inspektor",
    "nachschlagen",
    "zeile-darueber",
    "zeile-darunter",
    "zeile-teilen",
    "zeile-zusammenfuehren",
    "zeile-nach-oben",
    "zeile-nach-unten",
    "zeile-loeschen",
    "felder-erkennen",
];

/// Kennung von Hilfe › Tastenkürzel (getrennt, weil sie kein Projekt braucht).
pub const ID_TASTENKUERZEL: &str = "tastenkuerzel";
/// Kennung von Hilfe › „Nach neuer Fassung suchen“.
pub const ID_NEUE_FASSUNG: &str = "neue-fassung";

/// Kürzel (Zeichen klein, mit Umschalt?), die die Systemleiste selbst auslöst. Regel R34:
/// „Suchen“ ist Cmd+Umschalt+F; Cmd+F gehört im Zeileneditor zu „falsch gelesen“.
const KUERZEL_DER_LEISTE: [(&str, bool); 13] = [
    ("q", false),
    ("1", false),
    ("2", false),
    ("3", false),
    ("4", false),
    ("5", false),
    ("o", false),
    ("e", false),
    ("w", false),
    ("z", false),
    ("z", true),
    ("f", true),
    (",", false),
];

/// Nachricht der App zu einem Menüeintrag.
pub fn nachricht(id: &str) -> Option<Message> {
    Some(match id {
        "beenden" => Message::Beenden,
        "einstellungen" => Message::EinstellungenZeigen,
        "oeffnen" => Message::Oeffnen,
        "datei-ansicht" => Message::DateiAnsicht,
        "exportieren" => Message::ExportZeigen,
        "neues-projekt" => Message::Neu(NeuNachricht::Zeigen),
        "paket-einlesen" => Message::Weitergabe(WeitergabeNachricht::DateiWaehlen),
        "beispiel" => Message::BeispielOeffnen,
        "weitergeben" => Message::Weitergabe(WeitergabeNachricht::Zeigen),
        "tab-schliessen" => Message::AktivenTabSchliessen,
        "rueckgaengig" => Message::Rueckgaengig,
        "wiederholen" => Message::Wiederholen,
        "suchen" => Message::SucheFokus,
        "eintragsarten" => Message::Eintragsarten(crate::eintragsarten::ArtenNachricht::Oeffnen),
        "merkzettel" => Message::Merkzettel(crate::merkzettel::MerkNachricht::Alle(true)),
        "ansicht-seiten" => Message::WorkspaceWaehlen(Workspace::Seiten),
        "ansicht-abschreiben" => Message::WorkspaceWaehlen(Workspace::Abschreiben),
        "ansicht-pruefen" => Message::WorkspaceWaehlen(Workspace::Pruefen),
        "ansicht-aufbereiten" => Message::WorkspaceWaehlen(Workspace::Aufbereiten),
        "ansicht-eintragen" => Message::WorkspaceWaehlen(Workspace::Eintragen),
        "markierungen" => Message::MarkenUmschalten,
        "gekoppelt" => Message::KopplungUmschalten,
        "einpassen" => Message::FotoEinpassen,
        "standardanordnung" => Message::Anordnung(crate::anordnung::AnordnungNachricht::Standard),
        "spiegelseite" => Message::Spiegel(SpiegelNachricht::Umschalten),
        "durchscheinen" => Message::Spiegel(SpiegelNachricht::Durchscheinen),
        "unterlage" => Message::UnterlageUmschalten,
        "felder-zeigen" => Message::Feld(FeldNachricht::ZeigenUmschalten),
        "inspektor" => Message::Inspektor(InspektorNachricht::Umschalten),
        "nachschlagen" => Message::NachschlagenZeigen,
        "zeile-darueber" => Message::ZeileDarueber,
        "zeile-darunter" => Message::ZeileDarunter,
        "zeile-teilen" => Message::ZeileTeilen,
        "zeile-zusammenfuehren" => Message::ZeilenZusammenfuehren,
        "zeile-nach-oben" => Message::ZeileNachOben,
        "zeile-nach-unten" => Message::ZeileNachUnten,
        "zeile-loeschen" => Message::ZeileLoeschen,
        "felder-erkennen" => Message::Vorschau(VorschauNachricht::Erkennen),
        ID_NEUE_FASSUNG => Message::Aktualisierung(AktualisierungNachricht::Suchen),
        ID_TASTENKUERZEL => Message::TastenkuerzelZeigen,
        _ => return None,
    })
}

/// Richtet die Leiste ein (einmal, nur unter macOS und nur auf dem Haupt-Thread).
pub fn einrichten() {
    #[cfg(target_os = "macos")]
    macos::einrichten();
}

/// Baut die eingerichtete Leiste in der neuen Sprache auf.
pub fn sprache_geaendert() {
    #[cfg(target_os = "macos")]
    macos::neu_bauen();
}

/// Steht das Menü in der Systemleiste?
pub fn aktiv() -> bool {
    #[cfg(target_os = "macos")]
    return macos::aktiv();
    #[cfg(not(target_os = "macos"))]
    false
}

/// Gehört Strg/Cmd (+ Umschalt) + `zeichen` (klein) zu einem Eintrag der Systemleiste?
pub fn von_leiste(zeichen: &str, umschalt: bool) -> bool {
    KUERZEL_DER_LEISTE.contains(&(zeichen, umschalt))
}

/// Löst die eingerichtete Systemleiste das Kürzel selbst aus? Dann übergeht es die
/// Tastenverteilung der App.
pub fn hat_kuerzel(zeichen: &str, umschalt: bool) -> bool {
    aktiv() && von_leiste(zeichen, umschalt)
}

/// Passt Rückgängig/Wiederholen und die Projekteinträge an den Zustand der App an.
pub fn zustand(zurueck: Option<&str>, vor: Option<&str>, projekt_offen: bool) {
    #[cfg(target_os = "macos")]
    macos::zustand(zurueck, vor, projekt_offen);
    #[cfg(not(target_os = "macos"))]
    let _ = (zurueck, vor, projekt_offen);
}

/// Menüereignisse als Nachrichten.
pub fn abo() -> Subscription<Message> {
    #[cfg(target_os = "macos")]
    return Subscription::run(macos::strom);
    #[cfg(not(target_os = "macos"))]
    Subscription::none()
}

#[cfg(target_os = "macos")]
mod macos {
    use std::cell::RefCell;
    use std::sync::atomic::{AtomicBool, Ordering};

    use iced::futures::{SinkExt, Stream, StreamExt};
    use muda::accelerator::Accelerator;
    use muda::{AboutMetadata, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};

    use crate::app::{Message, Workspace};

    static AKTIV: AtomicBool = AtomicBool::new(false);

    struct Griffe {
        _menue: Menu,
        zurueck: MenuItem,
        vor: MenuItem,
        /// Einträge, die ein offenes Projekt brauchen.
        projekt: Vec<MenuItem>,
    }

    thread_local! {
        static GRIFFE: RefCell<Option<Griffe>> = const { RefCell::new(None) };
    }

    pub fn aktiv() -> bool {
        AKTIV.load(Ordering::Relaxed)
    }

    fn eintrag(id: &str, text: &str, kuerzel: Option<&str>) -> MenuItem {
        let kuerzel = kuerzel.and_then(|k| k.parse::<Accelerator>().ok());
        MenuItem::with_id(id, text, true, kuerzel)
    }

    pub fn einrichten() {
        if aktiv() || std::thread::current().name() != Some("main") {
            return;
        }
        aufbauen();
    }

    pub fn neu_bauen() {
        if aktiv() && std::thread::current().name() == Some("main") {
            aufbauen();
        }
    }

    fn aufbauen() {
        match bauen() {
            Ok(griffe) => {
                griffe._menue.init_for_nsapp();
                GRIFFE.with(|g| *g.borrow_mut() = Some(griffe));
                AKTIV.store(true, Ordering::Relaxed);
            }
            Err(e) => eprintln!("Menüleiste nicht eingerichtet: {e}"),
        }
    }

    fn bauen() -> muda::Result<Griffe> {
        let trenner = PredefinedMenuItem::separator;
        let ueber = AboutMetadata {
            name: Some("Lesepult".into()),
            version: Some(env!("CARGO_PKG_VERSION").into()),
            comments: Some(
                tr!(
                    "Abschriften am Foto prüfen",
                    "Check transcriptions against the photo"
                )
                .into(),
            ),
            ..Default::default()
        };
        let app = Submenu::with_items(
            "Lesepult",
            true,
            &[
                &PredefinedMenuItem::about(
                    Some(tr!("Über Lesepult", "About Lesepult")),
                    Some(ueber),
                ),
                &trenner(),
                &eintrag(
                    "einstellungen",
                    tr!("Einstellungen …", "Settings …"),
                    Some("CmdOrCtrl+,"),
                ),
                &trenner(),
                &PredefinedMenuItem::services(Some(tr!("Dienste", "Services"))),
                &trenner(),
                &PredefinedMenuItem::hide(Some(tr!("Lesepult ausblenden", "Hide Lesepult"))),
                &PredefinedMenuItem::hide_others(Some(tr!("Andere ausblenden", "Hide Others"))),
                &PredefinedMenuItem::show_all(Some(tr!("Alle einblenden", "Show All"))),
                &trenner(),
                &eintrag(
                    "beenden",
                    tr!("Lesepult beenden", "Quit Lesepult"),
                    Some("CmdOrCtrl+Q"),
                ),
            ],
        )?;

        let exportieren = eintrag(
            "exportieren",
            tr!("Exportieren …", "Export …"),
            Some("CmdOrCtrl+E"),
        );
        let weitergeben = eintrag(
            "weitergeben",
            tr!("Projekt weitergeben …", "Share project …"),
            None,
        );
        let schliessen = eintrag(
            "tab-schliessen",
            tr!("Projekt schließen", "Close project"),
            Some("CmdOrCtrl+W"),
        );
        let datei = Submenu::with_items(
            tr!("Datei", "File"),
            true,
            &[
                &eintrag(
                    "neues-projekt",
                    tr!("Neues Projekt …", "New project …"),
                    None,
                ),
                &eintrag("oeffnen", tr!("Öffnen …", "Open …"), Some("CmdOrCtrl+O")),
                &eintrag(
                    "paket-einlesen",
                    tr!("Projektdatei einlesen …", "Import project file …"),
                    None,
                ),
                &eintrag("beispiel", tr!("Beispiel öffnen", "Open example"), None),
                &trenner(),
                &eintrag("datei-ansicht", tr!("Datei-Ansicht", "File view"), None),
                &exportieren,
                &weitergeben,
                &trenner(),
                &schliessen,
            ],
        )?;

        let zurueck = eintrag(
            "rueckgaengig",
            tr!("Rückgängig", "Undo"),
            Some("CmdOrCtrl+Z"),
        );
        let vor = eintrag(
            "wiederholen",
            tr!("Wiederholen", "Redo"),
            Some("CmdOrCtrl+Shift+Z"),
        );
        let suchen = eintrag("suchen", tr!("Suchen", "Search"), Some("CmdOrCtrl+Shift+F"));
        // Task 25a: Untermenü „Zeile“ (ohne Kürzel in der Leiste: Alt+↑/↓ und Entf gehören
        // der Liste, Cmd+⇧+Enter dem Feld).
        let zeile_eintraege = [
            eintrag("zeile-darueber", tr!("Zeile darüber", "Line above"), None),
            eintrag("zeile-darunter", tr!("Zeile darunter", "Line below"), None),
            eintrag("zeile-teilen", tr!("Zeile teilen", "Split line"), None),
            eintrag(
                "zeile-zusammenfuehren",
                tr!("Mit nächster zusammenführen", "Merge with next"),
                None,
            ),
            eintrag("zeile-nach-oben", tr!("Nach oben", "Move up"), None),
            eintrag("zeile-nach-unten", tr!("Nach unten", "Move down"), None),
            eintrag("zeile-loeschen", tr!("Zeile löschen", "Delete line"), None),
        ];
        let zeile = Submenu::with_items(
            tr!("Zeile", "Line"),
            true,
            &[
                &zeile_eintraege[0],
                &zeile_eintraege[1],
                &trenner(),
                &zeile_eintraege[2],
                &zeile_eintraege[3],
                &trenner(),
                &zeile_eintraege[4],
                &zeile_eintraege[5],
                &trenner(),
                &zeile_eintraege[6],
            ],
        )?;
        // Task 25d: Erkennung mit Vorschau (gesperrt meldet die App den Grund).
        let felder = eintrag(
            "felder-erkennen",
            crate::layout_vorschau::ERKENNEN_TEXT.t(),
            None,
        );
        let arten = eintrag("eintragsarten", crate::eintragsarten::MENUE_TEXT.t(), None);
        let merkzettel = eintrag("merkzettel", crate::merkzettel::MENUE_TEXT.t(), None);
        let bearbeiten = Submenu::with_items(
            tr!("Bearbeiten", "Edit"),
            true,
            &[
                &zurueck,
                &vor,
                &trenner(),
                &zeile,
                &felder,
                &arten,
                &merkzettel,
                &trenner(),
                &suchen,
            ],
        )?;

        let ansichten = [
            eintrag(
                "ansicht-seiten",
                tr!("Seiten", "Pages"),
                Some("CmdOrCtrl+1"),
            ),
            eintrag(
                "ansicht-abschreiben",
                tr!("Abschreiben", "Transcribe"),
                Some("CmdOrCtrl+2"),
            ),
            eintrag(
                "ansicht-pruefen",
                tr!("Prüfen", "Review"),
                Some("CmdOrCtrl+3"),
            ),
            eintrag(
                "ansicht-aufbereiten",
                Workspace::Aufbereiten.name(),
                Some("CmdOrCtrl+4"),
            ),
            eintrag(
                "ansicht-eintragen",
                Workspace::Eintragen.name(),
                Some("CmdOrCtrl+5"),
            ),
        ];
        let schalter = [
            eintrag("markierungen", tr!("Markierungen", "Markers"), None),
            eintrag("gekoppelt", tr!("Gekoppelt", "Linked"), None),
            eintrag("einpassen", tr!("Einpassen", "Fit"), None),
            eintrag("standardanordnung", crate::anordnung::STANDARD.t(), None),
            // Task 25g: Spiegelseite ↔ Liste, Foto hinter der Spiegelseite.
            eintrag(
                "spiegelseite",
                tr!("Spiegelseite / Liste", "Facing page / list"),
                None,
            ),
            eintrag(
                "durchscheinen",
                tr!("Foto durchscheinen", "Show photo through text"),
                None,
            ),
            // Task 25j: Tisch, Tuch und Nachbarseiten im Foto blass überdecken.
            eintrag(
                "unterlage",
                tr!("Unterlage ausblenden", "Hide background"),
                None,
            ),
            // Task 25o: was früher Knöpfe der Werkzeugleiste waren.
            eintrag(
                "felder-zeigen",
                tr!(
                    "Felder und Zeilen im Foto zeigen",
                    "Show regions and lines in the photo"
                ),
                None,
            ),
            eintrag(
                "inspektor",
                tr!("Inspektor in „Abschreiben“", "Inspector in “Transcribe”"),
                None,
            ),
            eintrag("nachschlagen", tr!("Nachschlagen", "Reference"), None),
        ];
        let ansicht = Submenu::with_items(
            tr!("Ansicht", "View"),
            true,
            &[
                &ansichten[0],
                &ansichten[1],
                &ansichten[2],
                &ansichten[3],
                &ansichten[4],
                &trenner(),
                &schalter[0],
                &schalter[1],
                &schalter[2],
                &trenner(),
                &schalter[3],
                &schalter[4],
                &schalter[5],
                &schalter[6],
                &trenner(),
                &schalter[7],
                &schalter[8],
                &trenner(),
                &PredefinedMenuItem::fullscreen(Some(tr!("Vollbild", "Full screen"))),
            ],
        )?;

        let fenster = Submenu::with_items(
            tr!("Fenster", "Window"),
            true,
            &[
                &PredefinedMenuItem::minimize(Some(tr!("Im Dock ablegen", "Minimize"))),
                &PredefinedMenuItem::maximize(Some(tr!("Zoomen", "Zoom"))),
            ],
        )?;
        fenster.set_as_windows_menu_for_nsapp();
        let hilfe = Submenu::with_items(
            tr!("Hilfe", "Help"),
            true,
            &[
                &eintrag(
                    super::ID_TASTENKUERZEL,
                    tr!("Tastenkürzel", "Keyboard shortcuts"),
                    None,
                ),
                &eintrag(
                    super::ID_NEUE_FASSUNG,
                    tr!("Nach neuer Fassung suchen", "Check for new version"),
                    None,
                ),
            ],
        )?;
        hilfe.set_as_help_menu_for_nsapp();

        let menue = Menu::with_items(&[&app, &datei, &bearbeiten, &ansicht, &fenster, &hilfe])?;
        let mut projekt = vec![exportieren, weitergeben, schliessen, suchen, felder, arten];
        projekt.extend(zeile_eintraege);
        projekt.extend(ansichten);
        projekt.extend(schalter);
        Ok(Griffe {
            _menue: menue,
            zurueck,
            vor,
            projekt,
        })
    }

    pub fn zustand(zurueck: Option<&str>, vor: Option<&str>, projekt_offen: bool) {
        GRIFFE.with(|g| {
            let Some((z, v, projekt)) = g
                .borrow()
                .as_ref()
                .map(|g| (g.zurueck.clone(), g.vor.clone(), g.projekt.clone()))
            else {
                return;
            };
            z.set_enabled(zurueck.is_some());
            z.set_text(match zurueck {
                Some(was) => trf!("Rückgängig: {was}", "Undo: {was}"),
                None => tr!("Rückgängig", "Undo").into(),
            });
            v.set_enabled(vor.is_some());
            v.set_text(match vor {
                Some(was) => trf!("Wiederholen: {was}", "Redo: {was}"),
                None => tr!("Wiederholen", "Redo").into(),
            });
            for e in projekt {
                e.set_enabled(projekt_offen);
            }
        });
    }

    pub fn strom() -> impl Stream<Item = Message> {
        iced::stream::channel(16, async |mut ausgang| {
            let (tx, mut rx) = iced::futures::channel::mpsc::unbounded::<String>();
            std::thread::spawn(move || {
                while let Ok(e) = MenuEvent::receiver().recv() {
                    if tx.unbounded_send(e.id.0).is_err() {
                        break;
                    }
                }
            });
            while let Some(id) = rx.next().await {
                if let Some(m) = super::nachricht(&id) {
                    let _ = ausgang.send(m).await;
                }
            }
        })
    }
}
