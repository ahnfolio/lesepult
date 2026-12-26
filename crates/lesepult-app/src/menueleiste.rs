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
pub const IDS: [&str; 33] = [
    "beenden",
    "einstellungen",
    "oeffnen",
    "datei-ansicht",
    "exportieren",
    "neues-projekt",
    "paket-einlesen",
    "weitergeben",
    "tab-schliessen",
    "rueckgaengig",
    "wiederholen",
    "suchen",
    "ansicht-seiten",
    "ansicht-abschreiben",
    "ansicht-pruefen",
    "ansicht-aufbereiten",
    "markierungen",
    "gekoppelt",
    "einpassen",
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
const KUERZEL_DER_LEISTE: [(&str, bool); 12] = [
    ("q", false),
    ("1", false),
    ("2", false),
    ("3", false),
    ("4", false),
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
        "weitergeben" => Message::Weitergabe(WeitergabeNachricht::Zeigen),
        "tab-schliessen" => Message::AktivenTabSchliessen,
        "rueckgaengig" => Message::Rueckgaengig,
        "wiederholen" => Message::Wiederholen,
        "suchen" => Message::SucheFokus,
        "ansicht-seiten" => Message::WorkspaceWaehlen(Workspace::Seiten),
        "ansicht-abschreiben" => Message::WorkspaceWaehlen(Workspace::Abschreiben),
        "ansicht-pruefen" => Message::WorkspaceWaehlen(Workspace::Pruefen),
        "ansicht-aufbereiten" => Message::WorkspaceWaehlen(Workspace::Aufbereiten),
        "markierungen" => Message::MarkenUmschalten,
        "gekoppelt" => Message::KopplungUmschalten,
        "einpassen" => Message::FotoEinpassen,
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

    use crate::app::Message;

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
            comments: Some("Abschriften am Foto prüfen".into()),
            ..Default::default()
        };
        let app = Submenu::with_items(
            "Lesepult",
            true,
            &[
                &PredefinedMenuItem::about(Some("Über Lesepult"), Some(ueber)),
                &trenner(),
                &eintrag("einstellungen", "Einstellungen …", Some("CmdOrCtrl+,")),
                &trenner(),
                &PredefinedMenuItem::services(Some("Dienste")),
                &trenner(),
                &PredefinedMenuItem::hide(Some("Lesepult ausblenden")),
                &PredefinedMenuItem::hide_others(Some("Andere ausblenden")),
                &PredefinedMenuItem::show_all(Some("Alle einblenden")),
                &trenner(),
                &eintrag("beenden", "Lesepult beenden", Some("CmdOrCtrl+Q")),
            ],
        )?;

        let exportieren = eintrag("exportieren", "Exportieren …", Some("CmdOrCtrl+E"));
        let weitergeben = eintrag("weitergeben", "Projekt weitergeben …", None);
        let schliessen = eintrag("tab-schliessen", "Projekt schließen", Some("CmdOrCtrl+W"));
        let datei = Submenu::with_items(
            "Datei",
            true,
            &[
                &eintrag("neues-projekt", "Neues Projekt …", None),
                &eintrag("oeffnen", "Öffnen …", Some("CmdOrCtrl+O")),
                &eintrag("paket-einlesen", "Projektdatei einlesen …", None),
                &trenner(),
                &eintrag("datei-ansicht", "Datei-Ansicht", None),
                &exportieren,
                &weitergeben,
                &trenner(),
                &schliessen,
            ],
        )?;

        let zurueck = eintrag("rueckgaengig", "Rückgängig", Some("CmdOrCtrl+Z"));
        let vor = eintrag("wiederholen", "Wiederholen", Some("CmdOrCtrl+Shift+Z"));
        let suchen = eintrag("suchen", "Suchen", Some("CmdOrCtrl+Shift+F"));
        // Task 25a: Untermenü „Zeile“ (ohne Kürzel in der Leiste: Alt+↑/↓ und Entf gehören
        // der Liste, Cmd+⇧+Enter dem Feld).
        let zeile_eintraege = [
            eintrag("zeile-darueber", "Zeile darüber", None),
            eintrag("zeile-darunter", "Zeile darunter", None),
            eintrag("zeile-teilen", "Zeile teilen", None),
            eintrag("zeile-zusammenfuehren", "Mit nächster zusammenführen", None),
            eintrag("zeile-nach-oben", "Nach oben", None),
            eintrag("zeile-nach-unten", "Nach unten", None),
            eintrag("zeile-loeschen", "Zeile löschen", None),
        ];
        let zeile = Submenu::with_items(
            "Zeile",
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
            crate::layout_vorschau::ERKENNEN_TEXT,
            None,
        );
        let bearbeiten = Submenu::with_items(
            "Bearbeiten",
            true,
            &[
                &zurueck,
                &vor,
                &trenner(),
                &zeile,
                &felder,
                &trenner(),
                &suchen,
            ],
        )?;

        let ansichten = [
            eintrag("ansicht-seiten", "Seiten", Some("CmdOrCtrl+1")),
            eintrag("ansicht-abschreiben", "Abschreiben", Some("CmdOrCtrl+2")),
            eintrag("ansicht-pruefen", "Prüfen", Some("CmdOrCtrl+3")),
            eintrag("ansicht-aufbereiten", "Aufbereiten", Some("CmdOrCtrl+4")),
        ];
        let schalter = [
            eintrag("markierungen", "Markierungen", None),
            eintrag("gekoppelt", "Gekoppelt", None),
            eintrag("einpassen", "Einpassen", None),
            // Task 25g: Spiegelseite ↔ Liste, Foto hinter der Spiegelseite.
            eintrag("spiegelseite", "Spiegelseite / Liste", None),
            eintrag("durchscheinen", "Foto durchscheinen", None),
            // Task 25j: Tisch, Tuch und Nachbarseiten im Foto blass überdecken.
            eintrag("unterlage", "Unterlage ausblenden", None),
            // Task 25o: was früher Knöpfe der Werkzeugleiste waren.
            eintrag("felder-zeigen", "Felder und Zeilen im Foto zeigen", None),
            eintrag("inspektor", "Inspektor in „Abschreiben“", None),
            eintrag("nachschlagen", "Nachschlagen", None),
        ];
        let ansicht = Submenu::with_items(
            "Ansicht",
            true,
            &[
                &ansichten[0],
                &ansichten[1],
                &ansichten[2],
                &ansichten[3],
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
                &PredefinedMenuItem::fullscreen(Some("Vollbild")),
            ],
        )?;

        let fenster = Submenu::with_items(
            "Fenster",
            true,
            &[
                &PredefinedMenuItem::minimize(Some("Im Dock ablegen")),
                &PredefinedMenuItem::maximize(Some("Zoomen")),
            ],
        )?;
        fenster.set_as_windows_menu_for_nsapp();
        let hilfe = Submenu::with_items(
            "Hilfe",
            true,
            &[
                &eintrag(super::ID_TASTENKUERZEL, "Tastenkürzel", None),
                &eintrag(super::ID_NEUE_FASSUNG, "Nach neuer Fassung suchen", None),
            ],
        )?;
        hilfe.set_as_help_menu_for_nsapp();

        let menue = Menu::with_items(&[&app, &datei, &bearbeiten, &ansicht, &fenster, &hilfe])?;
        let mut projekt = vec![exportieren, weitergeben, schliessen, suchen, felder];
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
                Some(was) => format!("Rückgängig: {was}"),
                None => "Rückgängig".into(),
            });
            v.set_enabled(vor.is_some());
            v.set_text(match vor {
                Some(was) => format!("Wiederholen: {was}"),
                None => "Wiederholen".into(),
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
