//! Felder im Foto (Taste f und die Gruppe „Felder und Zeilen“ im Band, Task 25d/25o): die Felder der Seite ([`lesepult_kern::felder`])
//! als Rahmen im Foto, mit der Nummer ihrer Lesereihenfolge oben links.
//!
//! * Klick in ein Feld wählt es; das gewählte hat Anfasser ([`crate::rahmen`]), Ziehen
//!   setzt seine Lage ([`feld_lage_setzen`], ein Rückgängig-Schritt beim Loslassen, Esc
//!   bricht ab). Ziehen in einem nicht gewählten Feld verschiebt wie sonst das Foto.
//! * Alt+Ziehen auf freier Fläche legt ein Feld an ([`feld_anlegen`]), in der
//!   Lesereihenfolge hinter den Feldern darüber bzw. links daneben ([`einfuege_nach`]).
//! * Kontextmenü (Rechtsklick in ein Feld): „Früher lesen“ / „Später lesen“
//!   ([`felder_reihenfolge`], die Zeilen ziehen mit) und „Feld löschen“: ein Feld ohne
//!   Zeilen mit Text sofort, sonst erst die Frage [`FELD_LOESCHEN_FRAGE`]; „Übernehmen“
//!   gibt seine Zeilen ins Feld davor (beim ersten ins nächste). Kein Text geht verloren.
//! * Im Werkzeug „Lage“ tragen die Zeilenkästen die Nummer ihres Feldes ([`feld_je_zeile`]).
//! * Task 25m, **Rahmen ziehen** (Ruling R87): Im Modus „Rahmen ziehen“ (Knopf in der Leiste,
//!   Taste R schaltet) legt Ziehen – auf freier Fläche wie über bestehenden Feldern – ein Feld
//!   an; jedes Feld, das zu mindestens der Hälfte im Rahmen liegt, wird ersetzt (beim Ziehen
//!   hervorgehoben). Die Zeilen im Rahmen werden im Hintergrund aus dem Foto erkannt
//!   ([`lesepult_kern::layout::zeilen_im_rahmen`]) und den gewanderten Zeilen zugeordnet
//!   ([`felder_ersetzen`]); alles ein Rückgängig-Schritt, kein Text geht verloren.
//! * Task 25m, **Zuschnitt** (Ruling R86): „Zuschnitt …“ zeigt den Zuschnitt (sonst die
//!   Seitenfläche) als Rahmen mit acht Anfassern, außen abgedunkelt. „Übernehmen“ schreibt das
//!   Lagefeld `zuschnitt` (ein Rückgängig-Schritt), „Für folgende Seiten übernehmen“ setzt ihn
//!   außerdem im Hintergrund auf jeder folgenden Seite desselben Ordners (Band), die noch
//!   keinen hat (je Seite eine Änderung mit Sicherung). „Felder und Zeilen aus dem Foto …“
//!   erkennt dann nur im Zuschnitt.
//!
//! Task 25o: Es gibt keine Knöpfe „Felder“ und „Lage“ mehr. Ein Werkzeug der Gruppe blendet
//! Felder und Zeilen selbst ein ([`werkzeug_aktiv`]); Esc, ein zweiter Klick oder ein anderes
//! Werkzeug blendet sie wieder aus, außer Ansicht › „Felder und Zeilen im Foto zeigen“ ist
//! angehakt. Die Werkzeuge schließen einander aus. **Löschen** nimmt ein gewähltes Feld
//! sofort, sonst das, was man danach im Foto anklickt.
//!
//! Anfassen lassen sich entweder die Felder (f) oder die Zeilen (l). Jede Änderung geht über den zentralen Weg
//! (`aendern_als`, ein Schritt); gesperrt (eine andere Seite lädt, Notfassung offen,
//! Notablage wird gelesen) geschieht nichts, die Meldung der Sperre steht, und die Knöpfe
//! sind aus mit dem Grund im Tooltip ([`sperrgrund`]). Im Konflikt bleibt Bearbeiten
//! erlaubt (R56).

use iced::mouse;
use iced::widget::canvas::{self, Frame, LineDash, Path, Stroke, Text};
use iced::widget::{Column, button, column, container, mouse_area, opaque, space, stack};
use iced::{Color, Element, Length, Padding, Point, Size, Task};
use lesepult_kern::felder::{
    ERSETZT_AB, FeldFehler, ZeileWeg, anteil_im_rahmen, drehung, feld_anlegen, feld_lage_setzen,
    feld_loeschen, felder, felder_ersetzen, felder_reihenfolge, foto_drehen,
    zeile_im_foto_loeschen, zeile_nachzeichnen, zeilen_des_feldes, zuschnitt, zuschnitt_setzen,
};
use lesepult_kern::layout::LageVorschlag;
use lesepult_kern::ort::Projekt;
use lesepult_kern::seite::Seite;

use crate::app::{App, Dialog, Message, SEITE_LAEDT};
use crate::foto::rahmen_aus;
use crate::projekt::ProjektTab;
use crate::pruefen::OffeneSeite;
use crate::rahmen::{self, Griff, RahmenEreignis, RahmenZustand};
use crate::speicherdienst::{NOTABLAGE_LIEST, NOTFASSUNG_OFFEN};
use crate::task::{blockierend, blockierend_ergebnis};
use gestalt::{hinweis, linie, stil, t};

/// Frage vor dem Löschen eines Feldes mit Text.
pub const FELD_LOESCHEN_FRAGE: sprache::Wort = sprache::Wort::neu(
    "Zeilen ins Feld davor übernehmen?",
    "Move lines to the previous region?",
);

/// Kleinstes neues Feld (Alt+Ziehen), Breite und Höhe (Bruchteile).
pub const NEU_MIN: [f64; 2] = [0.01, 0.01];

/// Meldung, wenn sich die Felder zwischen Frage und „Übernehmen“ geändert haben.
pub const LOESCHEN_GEAENDERT: sprache::Wort = sprache::Wort::neu(
    "Die Felder haben sich seit der Frage geändert – nicht gelöscht.",
    "The regions have changed since the question – not deleted.",
);

/// Meldung, wenn das einzige Feld Text hat.
pub const EINZIGES_FELD: sprache::Wort = sprache::Wort::neu(
    "Das einzige Feld lässt sich nicht löschen, solange Text darin steht.",
    "The only region cannot be deleted while it contains text.",
);

/// Rückgängig-Text und Meldungen der Werkzeuge aus Task 25m.
pub const RAHMEN_SCHRITT: sprache::Wort = sprache::Wort::neu("Rahmen gezogen", "Frame drawn");
pub const ZUSCHNITT_SCHRITT: sprache::Wort = sprache::Wort::neu("Zuschnitt", "Crop");
pub const ZUSCHNITT_TEXT: sprache::Wort = sprache::Wort::neu("Zuschnitt …", "Crop …");
pub const RAHMEN_TEXT: sprache::Wort = sprache::Wort::neu("Rahmen ziehen", "Draw frame");
pub const FOLGENDE_TEXT: sprache::Wort =
    sprache::Wort::neu("Für folgende Seiten übernehmen", "Apply to following pages");
/// Task 25n: Knöpfe und Rückgängig-Texte der Werkzeuge für Sonderfälle.
pub const NACHZEICHNEN_TEXT: sprache::Wort = sprache::Wort::neu("Zeile nachzeichnen", "Trace line");
pub const NACHZEICHNEN_SCHRITT: sprache::Wort =
    sprache::Wort::neu("Zeile nachgezeichnet", "Line traced");
pub const LOESCHEN_TEXT: sprache::Wort = sprache::Wort::neu("Löschen", "Delete");
pub const DREHEN_TEXT: sprache::Wort = sprache::Wort::neu("Foto drehen", "Rotate photo");
/// Knopf der Erkennung im Band (im Menü [`crate::layout_vorschau::ERKENNEN_TEXT`]).
pub const ERKENNEN_KURZ: sprache::Wort =
    sprache::Wort::neu("Aus dem Foto erkennen …", "Detect from photo …");
pub const DREHEN_SCHRITT: sprache::Wort = sprache::Wort::neu("Foto gedreht", "Photo rotated");
pub const LAGE_WEG_SCHRITT: sprache::Wort =
    sprache::Wort::neu("Lage der Zeile entfernt", "Position of the line removed");
/// Meldung, wenn der Klick mit „Löschen“ nichts trifft.
pub const NICHTS_GETROFFEN: sprache::Wort = sprache::Wort::neu(
    "Dort ist weder eine Zeile noch ein Feld.",
    "There is neither a line nor a region there.",
);
/// Meldung, wenn „Löschen“ nichts Gewähltes hat.
pub const NICHTS_GEWAEHLT: sprache::Wort = sprache::Wort::neu(
    "Erst ein Feld (Klick ins Feld) oder eine Zeile wählen, dann „Löschen“.",
    "First select a region (click into it) or a line, then “Delete”.",
);
/// Meldung, wenn die nachgezeichnete Zeile zu kurz ist.
pub const NACHZEICHNEN_KURZ: sprache::Wort = sprache::Wort::neu(
    "Zu kurz für eine Zeile – mit gedrückter Maustaste die Schrift entlangfahren.",
    "Too short for a line – trace the writing with the mouse button held down.",
);

/// „Drehung auf n Seiten übernommen“ (Einzahl bei 1).
pub fn drehung_meldung(n: usize) -> String {
    trf!(
        "Drehung auf {n} {} übernommen",
        "Rotation applied to {n} {}",
        if n == 1 {
            tr!("Seite", "page")
        } else {
            tr!("Seiten", "pages")
        }
    )
}

/// Meldung, wenn beim Ende der Erkennung im Rahmen eine andere Seite vorn ist.
pub const RAHMEN_ANDERE_SEITE: sprache::Wort = sprache::Wort::neu(
    "Rahmen nicht übernommen – inzwischen ist eine andere Seite offen. Bitte dort erneut ziehen.",
    "Frame not applied – another page is open by now. Please draw it again there.",
);

/// „Zuschnitt auf n Seiten übernommen“ (Einzahl bei 1).
pub fn zuschnitt_meldung(n: usize) -> String {
    trf!(
        "Zuschnitt auf {n} {} übernommen",
        "Crop applied to {n} {}",
        if n == 1 {
            tr!("Seite", "page")
        } else {
            tr!("Seiten", "pages")
        }
    )
}

/// Ergebnis von „Für folgende Seiten übernehmen“ je Seite: die geänderte Seite (`None`: hatte
/// schon einen Zuschnitt) oder der Fehler.
pub type FolgendeSeite = (String, Result<Option<Box<Seite>>, String>);

/// Nummern der Zeilenerkennungen im Rahmen (ein spätes Ergebnis gilt nicht).
static RAHMEN_NR: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// Zeilen aus dem Foto im Rahmen `kasten` (Arbeitskopie lesen, anlegen falls sie fehlt).
/// Liest Dateien und rechnet: nur außerhalb des Oberflächen-Threads.
pub fn rahmen_zeilen(
    p: &Projekt,
    s: &Seite,
    kasten: [f64; 4],
) -> Result<Vec<LageVorschlag>, String> {
    let pfad = lesepult_kern::bilder::arbeitskopie_pfad(p, s)
        .ok_or_else(|| lesepult_kern::bilder::keine_kopie(s))?;
    if !pfad.is_file() {
        lesepult_kern::bilder::arbeitskopie_anlegen(p, s)?;
    }
    let bild = lesepult_kern::bilder::arbeitskopie_lesen(p, s, |pfad| {
        lesepult_kern::bilder::bild_laden_hoechstens(pfad, crate::layout_vorschau::ERKENNUNG_SEITE)
    })?;
    let grau = image::DynamicImage::ImageRgba8(bild).into_luma8();
    Ok(lesepult_kern::layout::zeilen_im_rahmen(&grau, kasten))
}

/// Breite des Kontextmenüs und ungefähre Höhe (drei Einträge und Trennlinie).
const MENUE_BREITE: f32 = 220.0;
const MENUE_HOEHE: f32 = 120.0;

/// Schriftgröße der Nummern an den Rahmen (Bildschirmpunkte, fest beim Zoomen).
const NUMMER_SCHRIFT: f32 = 11.0;

/// Nachrichten des Werkzeugs „Felder“.
#[derive(Debug, Clone)]
pub enum FeldNachricht {
    /// Taste f: Felder und Zeilen im Foto zeigen und die Felder anfassen; noch einmal: aus.
    Umschalten,
    /// Task 25o: Ansicht › „Felder und Zeilen im Foto zeigen“.
    ZeigenUmschalten,
    /// Task 25o: Knopf „Löschen“ im Band: das gewählte Feld sofort, sonst an/aus – dann
    /// löscht ein Klick ins Foto, was dort liegt.
    LoeschenKnopf,
    /// Klick mit dem Werkzeug „Löschen“ bei diesem Punkt (Bruchteile): die Zeile dort, sonst
    /// das Feld.
    LoeschenBei([f64; 2]),
    /// Feld wählen (Klick in ein Feld) bzw. keins.
    Waehlen(Option<usize>),
    /// Rahmen des Feldes gezogen (ein Ereignis beim Loslassen).
    Geaendert { feld: usize, kasten: [f64; 4] },
    /// Alt+Ziehen auf freier Fläche: neues Feld.
    Neu([f64; 4]),
    /// Rechtsklick in ein Feld: Kontextmenü bei `ort` (Punkt im Foto-Feld).
    Menue { feld: usize, ort: Point },
    /// Kontextmenü schließen.
    MenueZu,
    /// „Feld löschen“: ohne Zeilen mit Text sofort, sonst erst die Frage.
    Loeschen(usize),
    /// „Übernehmen“ in der Frage.
    LoeschenBestaetigt,
    /// „Früher lesen“.
    Frueher(usize),
    /// „Später lesen“.
    Spaeter(usize),
    /// Task 25m: Modus „Rahmen ziehen“ an/aus (Knopf, Taste R).
    RahmenModus,
    /// Ein Rahmen ist gezogen: Zeilen darin erkennen, dann die überdeckten Felder ersetzen.
    Rahmen([f64; 4]),
    /// Ergebnis der Zeilenerkennung im Rahmen `nr` (Seite `rel` im Tab `tab`).
    RahmenErkannt {
        tab: u64,
        rel: String,
        nr: u64,
        kasten: [f64; 4],
        ergebnis: Result<Vec<LageVorschlag>, String>,
    },
    /// „Zuschnitt …“: Rahmen des Zuschnitts (sonst der Seitenfläche) mit Anfassern.
    ZuschnittBeginnen,
    /// Anfasser des Zuschnitts gezogen (beim Loslassen).
    ZuschnittGezogen([f64; 4]),
    /// „Übernehmen“: `zuschnitt` der Seite (ein Rückgängig-Schritt).
    ZuschnittUebernehmen,
    /// „Für folgende Seiten übernehmen“.
    ZuschnittFolgende,
    /// „Abbrechen“ (auch Esc).
    ZuschnittAbbrechen,
    /// F-I4: „Erneut versuchen“ für die Seiten `seiten` des Tabs `tab`, auf denen der
    /// Zuschnitt `kasten` nicht übernommen wurde (nur dort, nie im gerade aktiven Tab).
    ZuschnittErneut {
        tab: u64,
        seiten: Vec<String>,
        kasten: [f64; 4],
    },
    /// Task 25n: Modus „Zeile nachzeichnen“ an/aus.
    NachzeichnenModus,
    /// Eine Zeile ist nachgezeichnet: die Punkte des Zugs (Bruchteile, in Zugrichtung).
    Nachgezeichnet(Vec<[f64; 2]>),
    /// „Löschen“ (auch Entf im Werkzeug): das gewählte Feld, sonst die gewählte Zeile im Foto.
    Entfernen,
    /// „Foto drehen …“: Knöpfe der Drehung zeigen bzw. schließen.
    DrehenZeigen,
    /// Foto der offenen Seite um so viele Grad im Uhrzeigersinn drehen (90, 180, 270).
    Drehen(u16),
    /// „Für folgende Seiten übernehmen“: die Drehung der offenen Seite auch auf jeder
    /// folgenden Seite desselben Ordners.
    DrehenFolgende,
    /// „Erneut versuchen“ für die Seiten, auf denen die Drehung nicht übernommen wurde.
    DrehenErneut {
        tab: u64,
        seiten: Vec<String>,
        drehung: u16,
    },
    /// Ergebnis im Hintergrund: je folgender Seite die geänderte Seite (`None`: schon so
    /// gedreht) oder der Fehler.
    DrehenFolgendeFertig {
        tab: u64,
        ergebnisse: Vec<FolgendeSeite>,
        fremd: Vec<u64>,
        drehung: u16,
    },
    /// Ergebnis im Hintergrund: je folgender Seite die geänderte Seite (`None`: hatte schon
    /// einen Zuschnitt) oder der Fehler.
    ZuschnittFolgendeFertig {
        tab: u64,
        ergebnisse: Vec<FolgendeSeite>,
        /// D-I4: Nummern der fremden Schreiber dieser Seiten.
        fremd: Vec<u64>,
        /// Der übernommene Zuschnitt (für „Erneut versuchen“).
        kasten: [f64; 4],
    },
}

/// N2: Meldung, wenn „Erneut versuchen“ des Zuschnitts kommt, nachdem sein Tab geschlossen
/// wurde.
pub const ZUSCHNITT_TAB_ZU: sprache::Wort = sprache::Wort::neu(
    "Der Tab des Zuschnitts ist geschlossen – nichts wiederholt.",
    "The tab of the crop is closed – nothing repeated.",
);

/// Warum die offene Seite des Tabs gerade nicht geändert werden kann (Text für Tooltip
/// und Meldung); `None`, wenn sie es kann. Im Konflikt bleibt Bearbeiten erlaubt (R56).
pub fn sperrgrund(tab: &ProjektTab) -> Option<&'static str> {
    if tab.oeffnet.is_some() {
        return Some(SEITE_LAEDT.t());
    }
    let o = tab.offen.as_ref()?;
    if o.notfassung {
        Some(NOTFASSUNG_OFFEN.t())
    } else if o.notablage_offen {
        Some(NOTABLAGE_LIEST.t())
    } else {
        None
    }
}

/// Ruling R102: warum nichts Lagen aus dem Foto schreiben darf, solange es nicht geprüft ist.
pub const FOTO_UNGEPRUEFT: sprache::Wort = sprache::Wort::neu(
    "Gesperrt: Das Foto ist nicht geprüft – das Originalfoto ist nicht erreichbar, und es ist nicht gemerkt, ob das Foto zur Drehung der Seite passt. Lagen könnten falsch werden. „Erneut versuchen“ über dem Foto, sobald der Fotoordner erreichbar ist.",
    "Locked: the photo has not been checked – the original photo cannot be reached, and there is no record of whether the photo matches the rotation of the page. Positions could turn out wrong. Use “Try again” above the photo as soon as the photo folder is available.",
);
/// Warum die Werkzeuge im Foto auf einer Seite ohne Foto gesperrt sind.
pub const OHNE_FOTO: sprache::Wort =
    sprache::Wort::neu("Diese Seite hat kein Foto", "This page has no photo");
/// Meldung beim Drehen, solange das Foto noch lädt.
pub const FOTO_LAEDT: sprache::Wort = sprache::Wort::neu(
    "Das Foto wird noch geladen – danach drehen.",
    "The photo is still loading – rotate it afterwards.",
);
/// Überschrift der Warnung über dem Foto.
pub const UNGEPRUEFT_WARNUNG: sprache::Wort = sprache::Wort::neu(
    "Foto nicht geprüft – Original nicht erreichbar",
    "Photo not checked – original not available",
);

/// [`sperrgrund`] für alles, was Lagen aus dem Foto schreibt: auch, solange das Foto nicht
/// geprüft ist (R102).
pub fn lage_sperrgrund(tab: &ProjektTab) -> Option<&'static str> {
    sperrgrund(tab).or_else(|| {
        let o = tab.offen.as_ref()?;
        if o.ohne_foto() {
            Some(OHNE_FOTO.t())
        } else {
            o.foto_ungeprueft.is_some().then_some(FOTO_UNGEPRUEFT.t())
        }
    })
}

/// Warnung über dem Foto mit „Erneut versuchen“; der Tooltip nennt den Grund.
pub fn ungeprueft_warnung<'a>(tab: u64, grund: &str) -> Element<'a, Message> {
    container(
        iced::widget::row![
            hinweis(
                t(UNGEPRUEFT_WARNUNG.t()).size(13),
                trf!(
                    "Lagen aus dem Foto (Felder, Rahmen, Zeilen, Zuschnitt, Drehen) sind gesperrt, bis die Arbeitskopie geprüft ist. Text lässt sich bearbeiten. Grund: {grund}", "Positions from the photo (regions, frames, lines, crop, rotation) are locked until the working copy has been checked. Text can be edited. Reason: {grund}"
                ),
            ),
            button(t(tr!("Erneut versuchen", "Try again")).size(13))
                .padding([4, 10])
                .style(stil::knopf)
                .on_press(Message::FotoErneutLaden(tab)),
        ]
        .spacing(10)
        .align_y(iced::Alignment::Center),
    )
    .padding([6, 10])
    .style(stil::meldung(true))
    .into()
}

/// Das Feld, in dessen Kasten `p` liegt (bei mehreren das kleinste).
pub fn feld_bei(s: &Seite, p: [f64; 2]) -> Option<usize> {
    let flaeche = |k: &[f64; 4]| (k[2] - k[0]) * (k[3] - k[1]);
    felder(s)
        .iter()
        .enumerate()
        .filter(|(_, f)| {
            let k = f.kasten;
            p[0] >= k[0] && p[0] <= k[2] && p[1] >= k[1] && p[1] <= k[3]
        })
        .min_by(|(_, a), (_, b)| flaeche(&a.kasten).total_cmp(&flaeche(&b.kasten)))
        .map(|(i, _)| i)
}

/// Hinter welchem Feld ein neues mit `kasten` in der Lesereihenfolge steht (siehe
/// [`lesepult_kern::felder::einfuege_nach`]).
pub fn einfuege_nach(s: &Seite, kasten: [f64; 4]) -> Option<usize> {
    lesepult_kern::felder::einfuege_nach(s, kasten)
}

/// Feld (Index in `felder`) jeder Zeile.
pub fn feld_je_zeile(s: &Seite) -> Vec<usize> {
    let mut aus = vec![0; s.zeilen_anzahl()];
    for f in 0..felder(s).len() {
        for i in zeilen_des_feldes(s, f) {
            if let Some(a) = aus.get_mut(i) {
                *a = f;
            }
        }
    }
    aus
}

/// Die Vertauschung, die Feld `f` mit seinem Nachbarn `g` tauscht (für
/// [`felder_reihenfolge`]).
fn getauscht(anzahl: usize, f: usize, g: usize) -> Vec<usize> {
    let mut neu: Vec<usize> = (0..anzahl).collect();
    neu.swap(f, g);
    neu
}

/// Ist auf der Seite ein Werkzeug der Gruppe „Felder und Zeilen“ aktiv, das Felder und Zeilen
/// einblendet? (Die Erkennung zeigt ihre eigene Vorschau.)
pub fn werkzeug_aktiv(o: &OffeneSeite) -> bool {
    o.rahmen_modus
        || o.nachzeichnen
        || o.loeschen_modus
        || o.drehen_offen
        || o.zuschnitt_entwurf.is_some()
}

/// Das Werkzeug in der Hand aus (beim Verlassen von Modus, Seite oder Tab); eine Erkennung
/// läuft weiter, ihre Vorschau bleibt.
pub fn werkzeug_ablegen(o: &mut OffeneSeite) {
    o.rahmen_modus = false;
    o.nachzeichnen = false;
    o.loeschen_modus = false;
    o.drehen_offen = false;
    o.zuschnitt_entwurf = None;
}

/// Alle Werkzeuge der Gruppe aus (ein Zuschnitt in Arbeit und eine Vorschau sind nur Entwürfe,
/// die Seite bleibt, wie sie ist).
pub fn werkzeuge_aus(o: &mut OffeneSeite) {
    werkzeug_ablegen(o);
    o.felder_vorschau = None;
    o.erkennung = None;
    o.feld_menue = None;
}

impl App {
    /// Ein Werkzeug löst das andere ab: alle aus, dann `f`.
    pub(crate) fn werkzeug_beginnen(&mut self, f: impl FnOnce(&mut OffeneSeite)) {
        if let Some(o) = self.navigierbar() {
            werkzeuge_aus(o);
            f(o);
        }
    }

    /// Schaltet die Nachricht ein Werkzeug aus, das gerade an ist? Das geht immer (auch R102).
    fn werkzeug_geht_aus(&self, m: &FeldNachricht) -> bool {
        self.projekt()
            .and_then(|t| t.offen.as_ref())
            .is_some_and(|o| match m {
                FeldNachricht::RahmenModus => o.rahmen_modus,
                FeldNachricht::NachzeichnenModus => o.nachzeichnen,
                _ => false,
            })
    }

    /// Tasten f und l: Felder und Zeilen im Foto zeigen, dabei die Felder (`zeilen`: die
    /// Zeilen) anfassen; dieselbe Taste noch einmal blendet sie aus.
    pub(crate) fn felder_anzeige(&mut self, zeilen: bool) {
        if let Some(t) = self.projekt_mut()
            && t.workspace.mit_seite()
        {
            t.felder_zeigen = !(t.felder_zeigen && t.zeilen_anfassen == zeilen);
            t.zeilen_anfassen = zeilen;
        }
    }

    /// Nachrichten dieses Moduls (siehe Moduldoku).
    pub(crate) fn feld_nachricht(&mut self, m: FeldNachricht) -> Task<Message> {
        if matches!(
            m,
            FeldNachricht::Geaendert { .. }
                | FeldNachricht::Neu(_)
                | FeldNachricht::RahmenModus
                | FeldNachricht::Rahmen(_)
                | FeldNachricht::NachzeichnenModus
                | FeldNachricht::Nachgezeichnet(_)
                | FeldNachricht::ZuschnittBeginnen
                | FeldNachricht::ZuschnittGezogen(_)
                | FeldNachricht::ZuschnittUebernehmen
                | FeldNachricht::ZuschnittFolgende
                | FeldNachricht::Drehen(_)
                | FeldNachricht::DrehenFolgende
        ) && !self.werkzeug_geht_aus(&m)
            && !self.lage_frei()
        {
            return Task::none();
        }
        match m {
            FeldNachricht::Umschalten => self.felder_anzeige(false),
            FeldNachricht::ZeigenUmschalten => {
                if let Some(t) = self.projekt_mut() {
                    t.felder_zeigen = !t.felder_zeigen;
                }
            }
            FeldNachricht::LoeschenKnopf => {
                let Some(o) = self.navigierbar() else {
                    return Task::none();
                };
                if o.loeschen_modus {
                    o.loeschen_modus = false;
                } else if o.feld_auswahl.is_some() {
                    self.entfernen();
                } else {
                    self.werkzeug_beginnen(|o| o.loeschen_modus = true);
                }
            }
            FeldNachricht::LoeschenBei(p) => {
                let Some(o) = self.navigierbar() else {
                    return Task::none();
                };
                if let Some(i) = crate::zeilenlage::kasten_bei(&o.seite, p) {
                    o.feld_auswahl = None;
                    o.zeile_waehlen(Some(i));
                } else if let Some(f) = feld_bei(&o.seite, p) {
                    o.feld_auswahl = Some(f);
                } else {
                    self.melden(NICHTS_GETROFFEN.t(), false, None);
                    return Task::none();
                }
                self.entfernen();
            }
            FeldNachricht::Waehlen(f) => {
                if let Some(o) = self.navigierbar() {
                    let n = felder(&o.seite).len();
                    o.feld_auswahl = f.filter(|&f| f < n);
                    o.feld_menue = None;
                }
            }
            FeldNachricht::Menue { feld, ort } => {
                if let Some(o) = self.navigierbar()
                    && feld < felder(&o.seite).len()
                {
                    o.feld_auswahl = Some(feld);
                    o.feld_menue = Some((feld, ort));
                }
            }
            FeldNachricht::MenueZu => {
                if let Some(o) = self.projekt_mut().and_then(|t| t.offen.as_mut()) {
                    o.feld_menue = None;
                }
            }
            FeldNachricht::LoeschenBestaetigt => self.feld_loeschen_bestaetigt(),
            FeldNachricht::RahmenModus => {
                let an = self.navigierbar().is_some_and(|o| o.rahmen_modus);
                self.werkzeug_beginnen(|o| o.rahmen_modus = !an);
            }
            FeldNachricht::NachzeichnenModus => {
                let an = self.navigierbar().is_some_and(|o| o.nachzeichnen);
                self.werkzeug_beginnen(|o| o.nachzeichnen = !an);
            }
            FeldNachricht::Nachgezeichnet(punkte) => return self.nachgezeichnet(&punkte),
            FeldNachricht::Entfernen => self.entfernen(),
            FeldNachricht::DrehenZeigen => {
                let an = self.navigierbar().is_some_and(|o| o.drehen_offen);
                self.werkzeug_beginnen(|o| o.drehen_offen = !an);
            }
            FeldNachricht::Drehen(grad) => return self.drehen(grad),
            FeldNachricht::DrehenFolgende => return self.drehen_folgende(),
            FeldNachricht::DrehenErneut {
                tab,
                seiten,
                drehung,
            } => {
                if self.tab_mit_id(tab).is_none() {
                    self.melden(ZUSCHNITT_TAB_ZU.t(), false, None);
                    return Task::none();
                }
                return self.drehung_auf(tab, seiten, drehung);
            }
            FeldNachricht::DrehenFolgendeFertig {
                tab,
                ergebnisse,
                fremd,
                drehung,
            } => {
                for nr in fremd {
                    self.fremd_fertig(nr);
                }
                self.drehen_folgende_fertig(tab, ergebnisse, drehung);
            }
            FeldNachricht::Rahmen(k) => return self.rahmen_starten(k),
            FeldNachricht::RahmenErkannt {
                tab,
                rel,
                nr,
                kasten,
                ergebnis,
            } => self.rahmen_erkannt(tab, &rel, nr, kasten, ergebnis),
            FeldNachricht::ZuschnittBeginnen => {
                self.werkzeug_beginnen(|o| {
                    o.zuschnitt_entwurf = Some(
                        zuschnitt(&o.seite)
                            .or(o.flaeche)
                            .unwrap_or([0.0, 0.0, 1.0, 1.0]),
                    );
                });
            }
            FeldNachricht::ZuschnittGezogen(k) => {
                if let Some(o) = self.navigierbar()
                    && o.zuschnitt_entwurf.is_some()
                {
                    let k = rahmen::ordnen(k).map(|v| v.clamp(0.0, 1.0));
                    o.zuschnitt_entwurf = Some(k);
                }
            }
            FeldNachricht::ZuschnittUebernehmen => {
                self.zuschnitt_uebernehmen();
            }
            FeldNachricht::ZuschnittFolgende => return self.zuschnitt_folgende(),
            FeldNachricht::ZuschnittAbbrechen => {
                if let Some(o) = self.projekt_mut().and_then(|t| t.offen.as_mut()) {
                    o.zuschnitt_entwurf = None;
                }
            }
            FeldNachricht::ZuschnittErneut {
                tab,
                seiten,
                kasten,
            } => {
                if self.tab_mit_id(tab).is_none() {
                    self.melden(ZUSCHNITT_TAB_ZU.t(), false, None);
                    return Task::none();
                }
                return self.zuschnitt_auf(tab, seiten, kasten);
            }
            FeldNachricht::ZuschnittFolgendeFertig {
                tab,
                ergebnisse,
                fremd,
                kasten,
            } => {
                for nr in fremd {
                    self.fremd_fertig(nr);
                }
                self.zuschnitt_folgende_fertig(tab, ergebnisse, kasten);
            }
            m => self.feld_befehl(m),
        }
        Task::none()
    }

    /// Rahmen gezogen: Zeilen im Rahmen im Hintergrund erkennen (mit Frist), dann
    /// [`FeldNachricht::RahmenErkannt`].
    fn rahmen_starten(&mut self, k: [f64; 4]) -> Task<Message> {
        if k[2] - k[0] < NEU_MIN[0] || k[3] - k[1] < NEU_MIN[1] || !self.zeilen_bereit() {
            return Task::none();
        }
        let Some(t) = self.projekt_mut() else {
            return Task::none();
        };
        let (tab, frist, projekt) = (t.id, t.frist, t.projekt.clone());
        let Some(o) = t.offen.as_mut() else {
            return Task::none();
        };
        let nr = RAHMEN_NR.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        o.rahmen_erkennung = Some(nr);
        let (seite, rel) = (o.seite.clone(), o.rel.clone());
        Task::perform(
            blockierend_ergebnis(move || {
                lesepult_kern::datei::mit_frist_ergebnis(frist, move || {
                    rahmen_zeilen(&projekt, &seite, k)
                })
                .map_err(|f| crate::layout_vorschau::frist_text(f, frist))?
            }),
            move |ergebnis| {
                Message::Feld(FeldNachricht::RahmenErkannt {
                    tab,
                    rel: rel.clone(),
                    nr,
                    kasten: k,
                    ergebnis,
                })
            },
        )
    }

    /// Zeilen im Rahmen erkannt (oder nicht): die überdeckten Felder ersetzen, ein
    /// Rückgängig-Schritt. Ohne Erkennung (kein Foto) wandern die Zeilen nur, mit Meldung.
    fn rahmen_erkannt(
        &mut self,
        tab: u64,
        rel: &str,
        nr: u64,
        kasten: [f64; 4],
        ergebnis: Result<Vec<LageVorschlag>, String>,
    ) {
        let Some(o) = self
            .tab_mit_id(tab)
            .and_then(|t| t.offen.as_mut())
            .filter(|o| o.rel == rel && o.rahmen_erkennung == Some(nr))
        else {
            return;
        };
        o.rahmen_erkennung = None;
        // Nur auf die Seite, für die der Rahmen gezogen wurde: `zeilen_bereit`/`navigierbar`
        // wirken auf den aktiven Tab – ist inzwischen ein anderer Tab (oder eine andere Seite)
        // vorn, entfällt das Ergebnis mit Meldung (nie auf eine fremde Seite anwenden).
        let gleich = self
            .projekt()
            .is_some_and(|t| t.id == tab && t.offen.as_ref().is_some_and(|o| o.rel == rel));
        if !gleich {
            self.melden(RAHMEN_ANDERE_SEITE.t(), false, None);
            return;
        }
        if !self.lage_frei() {
            return;
        }
        if !self.zeilen_bereit() {
            return;
        }
        let Some(o) = self.navigierbar() else {
            return;
        };
        let (vorschlag, fehler) = match ergebnis {
            Ok(v) => (v, None),
            Err(e) => (Vec::new(), Some(e)),
        };
        let vorher = felder(&o.seite).len();
        let mut probe = o.seite.clone();
        let Ok(id) = felder_ersetzen(&mut probe, kasten, &vorschlag) else {
            return;
        };
        o.aendern_als(RAHMEN_SCHRITT.t(), |s| *s = probe);
        let alle = felder(&o.seite);
        o.feld_auswahl = alle
            .iter()
            .position(|f| f.id.as_deref() == Some(id.as_str()));
        o.zeile_waehlen(None);
        let ersetzt = (vorher + 1).saturating_sub(alle.len());
        if let Some(e) = &fehler {
            // F-I4: „Erneut versuchen“ zieht denselben Rahmen noch einmal (ersetzt das eben
            // angelegte Feld).
            let text = trf!(
                "Feld angelegt, {ersetzt} ersetzt – Zeilen nicht erkannt: {e}",
                "Region created, {ersetzt} replaced – lines not detected: {e}"
            );
            self.melden(
                text,
                true,
                Some((
                    tr!("Erneut versuchen", "Try again"),
                    Message::Feld(FeldNachricht::Rahmen(kasten)),
                )),
            );
            return;
        }
        let text = match fehler {
            Some(e) => trf!(
                "Feld angelegt, {ersetzt} ersetzt – Zeilen nicht erkannt: {e}",
                "Region created, {ersetzt} replaced – lines not detected: {e}"
            ),
            None => trf!(
                "Feld angelegt, {ersetzt} ersetzt · {} {} aus dem Foto",
                "Region created, {ersetzt} replaced · {} {} from the photo",
                vorschlag.len(),
                if vorschlag.len() == 1 {
                    tr!("Zeile", "line")
                } else {
                    tr!("Zeilen", "lines")
                }
            ),
        };
        self.melden(text, false, None);
    }

    /// „Übernehmen“: den Zuschnitt der offenen Seite setzen (ein Rückgängig-Schritt, nur bei
    /// einer Änderung). Gibt den Zuschnitt zurück, wenn es einen gab.
    fn zuschnitt_uebernehmen(&mut self) -> Option<[f64; 4]> {
        if self
            .navigierbar()
            .is_none_or(|o| o.zuschnitt_entwurf.is_none())
            || !self.zeilen_bereit()
        {
            return None;
        }
        let o = self.navigierbar()?;
        let k = o.zuschnitt_entwurf.take()?;
        let mut probe = o.seite.clone();
        zuschnitt_setzen(&mut probe, Some(k));
        if probe != o.seite {
            o.aendern_als(ZUSCHNITT_SCHRITT.t(), |s| *s = probe);
        }
        let k = zuschnitt(&o.seite).unwrap_or(k);
        self.melden(tr!("Zuschnitt übernommen", "Crop applied"), false, None);
        Some(k)
    }

    /// „Für folgende Seiten übernehmen“: wie „Übernehmen“, dann im Hintergrund auf jeder
    /// folgenden Seite desselben Ordners ohne `zuschnitt` (frisch gelesen, `stand` geprüft,
    /// Sicherung; eine Seite mit Zuschnitt bleibt unberührt).
    fn zuschnitt_folgende(&mut self) -> Task<Message> {
        let Some(k) = self.zuschnitt_uebernehmen() else {
            return Task::none();
        };
        let Some(t) = self.projekt() else {
            return Task::none();
        };
        let Some(rel) = t.offen.as_ref().map(|o| o.rel.clone()) else {
            return Task::none();
        };
        let gruppe = t
            .seiten
            .iter()
            .find(|s| s.pfad == rel)
            .map(|s| s.gruppe.clone());
        let alle: Vec<String> = t
            .seiten
            .iter()
            .skip_while(|s| s.pfad != rel)
            .skip(1)
            .filter(|s| Some(&s.gruppe) == gruppe.as_ref())
            .map(|s| s.pfad.clone())
            .collect();
        let tab = t.id;
        self.zuschnitt_auf(tab, alle, k)
    }

    /// Den Zuschnitt `k` im Hintergrund auf die Seiten `alle` des aktiven Tabs übernehmen
    /// (frisch gelesen, `stand` geprüft; eine Seite mit Zuschnitt bleibt unberührt).
    fn zuschnitt_auf(&mut self, tab: u64, alle: Vec<String>, k: [f64; 4]) -> Task<Message> {
        let zeit = self.uhr.stempel();
        let Some(t) = self.tab_mit_id(tab) else {
            return Task::none();
        };
        let (tab, projekt, frist, name) = (t.id, t.projekt.clone(), t.frist, t.notablage_name());
        // D-I4: nie neben einem anderen Schreiber derselben Seite; solche Seiten bleiben
        // (gemeldet).
        let (folgende, besetzt): (Vec<String>, Vec<String>) = alle
            .into_iter()
            .partition(|r| !self.schreiber_laeuft(&(name.clone(), r.clone())));
        let fremd: Vec<u64> = folgende
            .iter()
            .map(|r| self.fremd_beginnt(tab, (name.clone(), r.clone())))
            .collect();
        Task::perform(
            blockierend(move || {
                folgende
                    .into_iter()
                    .map(|rel| {
                        let mut neu = None;
                        let r = lesepult_kern::sammeln::seite_aendern(
                            &projekt,
                            &rel,
                            frist,
                            &zeit,
                            &mut |s| {
                                if zuschnitt(s).is_some() {
                                    return 0;
                                }
                                zuschnitt_setzen(s, Some(k));
                                neu = Some(Box::new(s.clone()));
                                1
                            },
                        );
                        let e = match r {
                            Ok((n, _)) if n > 0 => Ok(neu),
                            Ok(_) => Ok(None),
                            Err(e) => Err(e.to_string()),
                        };
                        (rel, e)
                    })
                    .chain(besetzt.into_iter().map(|rel| {
                        (
                            rel,
                            Err(tr!(
                                "die Seite wird gerade gespeichert – erneut versuchen",
                                "the page is being saved – try again"
                            )
                            .to_owned()),
                        )
                    }))
                    .collect::<Vec<_>>()
            }),
            move |r| {
                Message::Feld(FeldNachricht::ZuschnittFolgendeFertig {
                    tab,
                    ergebnisse: r.unwrap_or_else(|e| vec![(String::new(), Err(e))]),
                    fremd,
                    kasten: k,
                })
            },
        )
    }

    /// Die folgenden Seiten sind geändert: Bestand nachziehen, „Zuschnitt auf n Seiten
    /// übernommen“ (Fehler werden mitgemeldet).
    fn zuschnitt_folgende_fertig(
        &mut self,
        tab: u64,
        ergebnisse: Vec<FolgendeSeite>,
        kasten: [f64; 4],
    ) {
        let Some(t) = self.tab_mit_id(tab) else {
            return;
        };
        let mut n = 0;
        let mut fehler = Vec::new();
        let mut nochmal = Vec::new();
        for (rel, e) in ergebnisse {
            match e {
                Ok(Some(seite)) => {
                    n += 1;
                    t.bestand_setzen(rel, *seite);
                }
                Ok(None) => {}
                Err(e) => {
                    fehler.push(format!("{rel}: {e}"));
                    if !rel.is_empty() {
                        nochmal.push(rel);
                    }
                }
            }
        }
        let mut text = zuschnitt_meldung(n);
        if !fehler.is_empty() {
            text.push_str(&trf!(
                " – nicht übernommen: {}",
                " – not applied: {}",
                fehler.join("; ")
            ));
        }
        let ist_fehler = !fehler.is_empty();
        // F-I4: „Erneut versuchen“ über die Seiten, die nicht gingen.
        let aktion = (!nochmal.is_empty()).then(|| {
            (
                tr!("Erneut versuchen", "Try again"),
                Message::Feld(FeldNachricht::ZuschnittErneut {
                    tab,
                    seiten: nochmal,
                    kasten,
                }),
            )
        });
        self.melden(text, ist_fehler, aktion);
    }

    // ---------- Task 25n: Zeile nachzeichnen, Löschen, Foto drehen ----------

    /// Eine Zeile ist nachgezeichnet: als neue leere Zeile mit `grundlinie` anlegen (ein
    /// Rückgängig-Schritt) und wählen; zu kurz: nur eine Meldung.
    fn nachgezeichnet(&mut self, punkte: &[[f64; 2]]) -> Task<Message> {
        if !self.zeilen_bereit() {
            return Task::none();
        }
        let Some(o) = self.navigierbar() else {
            return Task::none();
        };
        let mut probe = o.seite.clone();
        let Some(i) = zeile_nachzeichnen(&mut probe, punkte) else {
            self.melden(NACHZEICHNEN_KURZ.t(), false, None);
            return Task::none();
        };
        crate::zeilenlage::mit_id(&mut probe, i);
        o.aendern_als(NACHZEICHNEN_SCHRITT.t(), |s| *s = probe);
        o.feld_auswahl = None;
        let n = crate::editor::zeilen_nummer(&o.seite, i);
        self.melden(
            trf!("Zeile {n} nachgezeichnet", "Line {n} traced"),
            false,
            None,
        );
        self.zeile_zeigen(Some(i))
    }

    /// „Löschen“ (Entf): das gewählte Feld (mit Text erst die Frage, die Zeilen kommen ins
    /// Feld davor), sonst die gewählte Zeile im Foto (leer: weg; mit Text: sie bleibt, nur ihre
    /// Lage fällt weg). Ein Rückgängig-Schritt, kein Text geht verloren.
    fn entfernen(&mut self) {
        if !self.zeilen_bereit() {
            return;
        }
        let Some(o) = self.navigierbar() else {
            return;
        };
        if let Some(f) = o.feld_auswahl.filter(|&f| f < felder(&o.seite).len()) {
            self.feld_befehl(FeldNachricht::Loeschen(f));
            return;
        }
        let Some(i) = o.auswahl.filter(|&i| i < o.seite.zeilen_anzahl()) else {
            self.melden(NICHTS_GEWAEHLT.t(), false, None);
            return;
        };
        let n = crate::editor::zeilen_nummer(&o.seite, i);
        let mut probe = o.seite.clone();
        let text = match zeile_im_foto_loeschen(&mut probe, i) {
            ZeileWeg::Geloescht => {
                o.aendern_als(tr!("Zeile gelöscht", "Line deleted"), |s| *s = probe);
                o.zeile_waehlen(None);
                trf!("Zeile {n} gelöscht", "Line {n} deleted")
            }
            ZeileWeg::OhneLage => {
                o.aendern_als(LAGE_WEG_SCHRITT.t(), |s| *s = probe);
                trf!(
                    "Zeile {n}: Lage im Foto entfernt – der Text bleibt (ohne Lage)",
                    "Line {n}: position in the photo removed – the text stays (without position)"
                )
            }
            ZeileWeg::Nichts => trf!(
                "Zeile {n} hat keine Lage im Foto",
                "Line {n} has no position in the photo"
            ),
        };
        self.melden(text, false, None);
    }

    /// Foto der offenen Seite um `grad` drehen: `drehung` und alle Lagen (ein
    /// Rückgängig-Schritt), dann die Arbeitskopie im Hintergrund drehen und neu laden.
    fn drehen(&mut self, grad: u16) -> Task<Message> {
        if !matches!(grad, 90 | 180 | 270) || !self.zeilen_bereit() {
            return Task::none();
        }
        let Some(o) = self.navigierbar() else {
            return Task::none();
        };
        // Ob das Foto geprüft ist (R102), steht erst fest, wenn es geladen ist
        if o.bild.is_none() && o.bildfehler.is_none() {
            self.melden(FOTO_LAEDT.t(), false, None);
            return Task::none();
        }
        let mut probe = o.seite.clone();
        foto_drehen(&mut probe, grad);
        o.aendern_als(DREHEN_SCHRITT.t(), |s| *s = probe);
        let d = drehung(&o.seite);
        self.melden(
            trf!("Foto gedreht ({d}°)", "Photo rotated ({d}°)"),
            false,
            None,
        );
        let Some(tab) = self.projekt().map(|t| t.id) else {
            return Task::none();
        };
        self.drehung_geaendert(tab)
    }

    /// Die `drehung` der offenen Seite im Tab `tab` hat sich geändert (gedreht, Rückgängig/
    /// Wiederholen, „Neue Fassung laden“): Foto, Seitenfläche, Auswahl und Entwurf im Foto
    /// und jede laufende oder fertige Erkennung gelten der alten Drehung – alles verwerfen
    /// und das Foto (danach die Fläche) neu laden.
    pub(crate) fn drehung_geaendert(&mut self, tab: u64) -> Task<Message> {
        let Some(o) = self.tab_mit_id(tab).and_then(|t| t.offen.as_mut()) else {
            return Task::none();
        };
        o.felder_vorschau = None;
        o.erkennung = None;
        o.rahmen_erkennung = None;
        o.feld_auswahl = None;
        o.feld_menue = None;
        o.zuschnitt_entwurf = None;
        o.flaeche = None;
        o.bild = None;
        o.bildfehler = None;
        o.kontrast_bild = None;
        o.foto_ungeprueft = None;
        let rel = o.rel.clone();
        self.bild_anfordern(tab, rel, true)
    }

    /// R102: Dürfen Lagen aus dem Foto der offenen Seite geschrieben werden? Sonst die
    /// Meldung mit „Erneut versuchen“.
    pub(crate) fn lage_frei(&mut self) -> bool {
        let Some(tab) = self
            .projekt()
            .filter(|t| {
                t.offen
                    .as_ref()
                    .is_some_and(|o| o.foto_ungeprueft.is_some())
            })
            .map(|t| t.id)
        else {
            return true;
        };
        self.melden(
            FOTO_UNGEPRUEFT.t(),
            true,
            Some((
                tr!("Erneut versuchen", "Try again"),
                Message::FotoErneutLaden(tab),
            )),
        );
        false
    }

    /// Rückgängig/Wiederholen; hat sich dabei die Drehung der offenen Seite geändert, wird
    /// die Arbeitskopie im Hintergrund nachgedreht und das Foto neu geladen; ebenso nach „Foto
    /// ergänzt“.
    pub(crate) fn verlauf_mit_foto(&mut self, zurueck: bool) -> Task<Message> {
        let vorher = self
            .projekt()
            .and_then(|t| t.offen.as_ref())
            .map(|o| (o.rel.clone(), drehung(&o.seite), o.ohne_foto()));
        self.verlauf(zurueck);
        let Some(t) = self.projekt() else {
            return Task::none();
        };
        let tab = t.id;
        match (vorher, t.offen.as_ref()) {
            (Some((rel, _, ohne)), Some(o)) if o.rel == rel && o.ohne_foto() != ohne => {
                self.foto_gewechselt(tab)
            }
            (Some((rel, d, _)), Some(o)) if o.rel == rel && drehung(&o.seite) != d => {
                self.drehung_geaendert(tab)
            }
            _ => Task::none(),
        }
    }

    /// „Für folgende Seiten übernehmen“: die Drehung der offenen Seite im Hintergrund auch
    /// auf jede folgende Seite desselben Ordners (ihre Lagen drehen mit; eine Seite, die schon
    /// so gedreht ist, bleibt).
    fn drehen_folgende(&mut self) -> Task<Message> {
        if !self.zeilen_bereit() {
            return Task::none();
        }
        let Some(t) = self.projekt() else {
            return Task::none();
        };
        let Some((rel, d)) = t.offen.as_ref().map(|o| (o.rel.clone(), drehung(&o.seite))) else {
            return Task::none();
        };
        let gruppe = t
            .seiten
            .iter()
            .find(|s| s.pfad == rel)
            .map(|s| s.gruppe.clone());
        let alle: Vec<String> = t
            .seiten
            .iter()
            .skip_while(|s| s.pfad != rel)
            .skip(1)
            .filter(|s| Some(&s.gruppe) == gruppe.as_ref())
            .map(|s| s.pfad.clone())
            .collect();
        let tab = t.id;
        self.drehung_auf(tab, alle, d)
    }

    /// Die Drehung `soll` im Hintergrund auf die Seiten `alle` des Tabs `tab` übernehmen
    /// (frisch gelesen, `stand` geprüft, Sicherung; je Seite eine Änderung).
    fn drehung_auf(&mut self, tab: u64, alle: Vec<String>, soll: u16) -> Task<Message> {
        let zeit = self.uhr.stempel();
        let Some(t) = self.tab_mit_id(tab) else {
            return Task::none();
        };
        let (tab, projekt, frist, name) = (t.id, t.projekt.clone(), t.frist, t.notablage_name());
        let (folgende, besetzt): (Vec<String>, Vec<String>) = alle
            .into_iter()
            .partition(|r| !self.schreiber_laeuft(&(name.clone(), r.clone())));
        let fremd: Vec<u64> = folgende
            .iter()
            .map(|r| self.fremd_beginnt(tab, (name.clone(), r.clone())))
            .collect();
        Task::perform(
            blockierend(move || {
                folgende
                    .into_iter()
                    .map(|rel| {
                        let mut neu = None;
                        let r = lesepult_kern::sammeln::seite_aendern(
                            &projekt,
                            &rel,
                            frist,
                            &zeit,
                            &mut |s| {
                                let ist = drehung(s);
                                if ist == soll {
                                    return 0;
                                }
                                foto_drehen(s, (soll + 360 - ist) % 360);
                                neu = Some(Box::new(s.clone()));
                                1
                            },
                        );
                        let e = match r {
                            Ok((n, _)) if n > 0 => Ok(neu),
                            Ok(_) => Ok(None),
                            Err(e) => Err(e.to_string()),
                        };
                        (rel, e)
                    })
                    .chain(besetzt.into_iter().map(|rel| {
                        (
                            rel,
                            Err(tr!(
                                "die Seite wird gerade gespeichert – erneut versuchen",
                                "the page is being saved – try again"
                            )
                            .to_owned()),
                        )
                    }))
                    .collect::<Vec<_>>()
            }),
            move |r| {
                Message::Feld(FeldNachricht::DrehenFolgendeFertig {
                    tab,
                    ergebnisse: r.unwrap_or_else(|e| vec![(String::new(), Err(e))]),
                    fremd,
                    drehung: soll,
                })
            },
        )
    }

    /// Die folgenden Seiten sind gedreht: Bestand nachziehen, „Drehung auf n Seiten
    /// übernommen“ (Fehler mit „Erneut versuchen“). Ihre Arbeitskopien drehen sich, sobald
    /// ihr Foto geladen wird.
    fn drehen_folgende_fertig(&mut self, tab: u64, ergebnisse: Vec<FolgendeSeite>, soll: u16) {
        let Some(t) = self.tab_mit_id(tab) else {
            return;
        };
        let mut n = 0;
        let mut fehler = Vec::new();
        let mut nochmal = Vec::new();
        for (rel, e) in ergebnisse {
            match e {
                Ok(Some(seite)) => {
                    n += 1;
                    t.bestand_setzen(rel, *seite);
                }
                Ok(None) => {}
                Err(e) => {
                    fehler.push(format!("{rel}: {e}"));
                    if !rel.is_empty() {
                        nochmal.push(rel);
                    }
                }
            }
        }
        let mut text = drehung_meldung(n);
        if !fehler.is_empty() {
            text.push_str(&trf!(
                " – nicht übernommen: {}",
                " – not applied: {}",
                fehler.join("; ")
            ));
        }
        let ist_fehler = !fehler.is_empty();
        let aktion = (!nochmal.is_empty()).then(|| {
            (
                tr!("Erneut versuchen", "Try again"),
                Message::Feld(FeldNachricht::DrehenErneut {
                    tab,
                    seiten: nochmal,
                    drehung: soll,
                }),
            )
        });
        self.melden(text, ist_fehler, aktion);
    }

    /// Esc: schließt das Kontextmenü, sonst beendet es das aktive Werkzeug, sonst verwirft es
    /// eine Vorschau der Erkennung.
    /// `true`, wenn etwas geschlossen wurde.
    pub(crate) fn felder_esc(&mut self) -> bool {
        if let Some(o) = self.projekt_mut().and_then(|t| t.offen.as_mut())
            && (o.feld_menue.take().is_some()
                || o.zuschnitt_entwurf.take().is_some()
                || std::mem::take(&mut o.drehen_offen)
                || std::mem::take(&mut o.rahmen_modus)
                || std::mem::take(&mut o.nachzeichnen)
                || std::mem::take(&mut o.loeschen_modus))
        {
            return true;
        }
        self.vorschau_abbrechen()
    }

    /// Befehle, die die Seite ändern (bereit wie die Zeilenbefehle: offene Seite in
    /// Prüfen/Abschreiben, Feld übernommen, nicht gesperrt).
    fn feld_befehl(&mut self, m: FeldNachricht) {
        if let Some(o) = self.projekt_mut().and_then(|t| t.offen.as_mut()) {
            o.feld_menue = None;
        }
        if !self.zeilen_bereit() {
            return;
        }
        let Some(o) = self.navigierbar() else {
            return;
        };
        let anzahl = felder(&o.seite).len();
        match m {
            FeldNachricht::Geaendert { feld, kasten } if feld < anzahl => {
                let mut probe = o.seite.clone();
                feld_lage_setzen(&mut probe, feld, kasten);
                if probe != o.seite {
                    o.aendern_als(
                        &trf!("Lage des Feldes {}", "Position of region {}", feld + 1),
                        |s| *s = probe,
                    );
                }
            }
            FeldNachricht::Neu(k) => {
                if k[2] - k[0] < NEU_MIN[0] || k[3] - k[1] < NEU_MIN[1] {
                    return;
                }
                let nach = einfuege_nach(&o.seite, k);
                let f = o.aendern_als(tr!("Feld angelegt", "Region created"), |s| {
                    feld_anlegen(s, k, nach)
                });
                o.feld_auswahl = Some(f);
            }
            FeldNachricht::Frueher(f) | FeldNachricht::Spaeter(f) if f < anzahl => {
                let frueher = matches!(m, FeldNachricht::Frueher(_));
                let g = if frueher {
                    f.checked_sub(1)
                } else {
                    Some(f + 1).filter(|&g| g < anzahl)
                };
                let Some(g) = g else {
                    return;
                };
                o.aendern_als(
                    tr!("Lesereihenfolge der Felder", "Reading order of the regions"),
                    |s| {
                        felder_reihenfolge(s, &getauscht(anzahl, f, g));
                    },
                );
                o.feld_auswahl = match o.feld_auswahl {
                    Some(a) if a == f => Some(g),
                    Some(a) if a == g => Some(f),
                    a => a,
                };
                o.zeile_waehlen(None);
            }
            FeldNachricht::Loeschen(f) if f < anzahl => {
                let mut probe = o.seite.clone();
                match feld_loeschen(&mut probe, f, None) {
                    Ok(()) => self.feld_geloescht(f, probe),
                    Err(FeldFehler::NichtLeer) if anzahl < 2 => {
                        self.melden(EINZIGES_FELD.t(), false, None);
                    }
                    Err(FeldFehler::NichtLeer) => {
                        let id = felder(&o.seite)[f].id.clone();
                        let rel = o.rel.clone();
                        let tab = self.projekt().map_or(0, |t| t.id);
                        self.dialog = Some(Dialog::FeldLoeschen {
                            tab,
                            rel,
                            feld: f,
                            ziel: if f == 0 { 1 } else { f - 1 },
                            id,
                            anzahl,
                        });
                    }
                    Err(e) => self.melden(e.to_string(), false, None),
                }
            }
            _ => {}
        }
    }

    /// Feld `f` ist in `neu` gelöscht: übernehmen (ein Schritt), Wahl anpassen, melden.
    fn feld_geloescht(&mut self, f: usize, neu: Seite) {
        let Some(o) = self.navigierbar() else {
            return;
        };
        o.aendern_als(tr!("Feld gelöscht", "Region deleted"), |s| *s = neu);
        o.feld_auswahl = match o.feld_auswahl {
            Some(a) if a == f => None,
            Some(a) if a > f => Some(a - 1),
            a => a,
        };
        o.zeile_waehlen(None);
        self.melden(
            trf!("Feld {} gelöscht", "Region {} deleted", f + 1),
            false,
            None,
        );
    }

    /// „Übernehmen“ in der Frage: nur, wenn Tab, Seite, Zahl und Kennung der Felder noch
    /// wie bei der Frage sind; sonst nichts und eine Meldung.
    fn feld_loeschen_bestaetigt(&mut self) {
        let Some(Dialog::FeldLoeschen {
            tab,
            rel,
            feld,
            ziel,
            id,
            anzahl,
        }) = self.dialog.clone()
        else {
            return;
        };
        self.dialog = None;
        if self.projekt().map(|t| t.id) != Some(tab) || !self.zeilen_bereit() {
            return;
        }
        let Some(o) = self.navigierbar() else {
            return;
        };
        let alle = felder(&o.seite);
        if o.rel != rel || alle.len() != anzahl || alle.get(feld).map(|f| &f.id) != Some(&id) {
            self.melden(LOESCHEN_GEAENDERT.t(), false, None);
            return;
        }
        let mut probe = o.seite.clone();
        match feld_loeschen(&mut probe, feld, Some(ziel)) {
            Ok(()) => self.feld_geloescht(feld, probe),
            Err(e) => self.melden(e.to_string(), false, None),
        }
    }
}

// ---------- Ansicht ----------

/// Unterzeile der Rückfrage „Feld löschen“ (Taste aus [`crate::hilfe::KUERZEL`]).
pub static FELD_LOESCHEN_TIPP: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    trf!(
        "Das Feld wird gelöscht, seine Zeilen mit Text kommen ins Feld davor (beim ersten Feld ins nächste). Kein Text geht verloren; Rückgängig ({}) holt das Feld zurück.",
        "The region is deleted, its lines with text move to the previous region (for the first region, to the next). No text is lost; Undo ({}) brings the region back.",
        crate::hilfe::taste(crate::hilfe::RUECKGAENGIG.t())
    )
});

/// Frage vor dem Löschen eines Feldes mit Text: „Übernehmen“ (primär) / „Abbrechen“.
pub fn loesch_dialog<'a>() -> Element<'a, Message> {
    let knopf = |text: &'static str, m: Message, haupt: bool| {
        button(t(text))
            .padding([7, 14])
            .style(if haupt {
                stil::knopf_primaer
            } else {
                stil::knopf
            })
            .on_press(m)
    };
    gestalt::dialog(
        FELD_LOESCHEN_FRAGE.t(),
        Some(FELD_LOESCHEN_TIPP.as_str()),
        column![].into(),
        vec![
            knopf(tr!("Abbrechen", "Cancel"), Message::MenueSchliessen, false).into(),
            knopf(
                tr!("Übernehmen", "Apply"),
                Message::Feld(FeldNachricht::LoeschenBestaetigt),
                true,
            )
            .into(),
        ],
        440.0,
        Message::MenueSchliessen,
    )
}

/// Kontextmenü eines Feldes über dem Foto (Klick daneben schließt es). Gesperrt sind die
/// Einträge aus, der Tooltip nennt den Grund.
pub fn kontextmenue<'a>(tab: &'a ProjektTab, o: &'a OffeneSeite) -> Option<Element<'a, Message>> {
    let (f, ort) = o.feld_menue?;
    let anzahl = felder(&o.seite).len();
    let grund = sperrgrund(tab);
    let eintrag = |titel: &'static str, tipp: &'static str, m: Option<FeldNachricht>| {
        let k = button(t(titel).size(13))
            .padding([6, 12])
            .width(Length::Fill)
            .style(stil::flach)
            .on_press_maybe(m.filter(|_| grund.is_none()).map(Message::Feld));
        hinweis(k, grund.unwrap_or(tipp))
    };
    let menue = Column::new()
        .spacing(2)
        .push(eintrag(
            tr!("Früher lesen", "Read earlier"),
            tr!("In der Lesereihenfolge vor das Feld davor; die Zeilen ziehen mit", "Moves it before the previous region in the reading order; the lines move along"),
            (f > 0).then_some(FeldNachricht::Frueher(f)),
        ))
        .push(eintrag(
            tr!("Später lesen", "Read later"),
            tr!("In der Lesereihenfolge hinter das nächste Feld; die Zeilen ziehen mit", "Moves it after the next region in the reading order; the lines move along"),
            (f + 1 < anzahl).then_some(FeldNachricht::Spaeter(f)),
        ))
        .push(linie())
        .push(eintrag(
            tr!("Feld löschen", "Delete region"),
            tr!("Ein leeres Feld sofort; mit Text erst nach Rückfrage, die Zeilen gehen ins Feld davor", "An empty region at once; with text only after asking, the lines move to the previous region"),
            Some(FeldNachricht::Loeschen(f)),
        ));
    let karte = opaque(
        container(menue)
            .style(stil::menue)
            .padding(6)
            .width(MENUE_BREITE),
    );
    let schliessen = mouse_area(space().width(Length::Fill).height(Length::Fill))
        .on_press(Message::Feld(FeldNachricht::MenueZu))
        .on_right_press(Message::Feld(FeldNachricht::MenueZu));
    // Am Rand des Foto-Feldes bleibt das Menü ganz sichtbar (das Feld schneidet ab).
    let (links, oben) = match o.feld {
        Some(g) => (
            ort.x.min(g.width - MENUE_BREITE - 8.0).max(0.0),
            ort.y.min(g.height - MENUE_HOEHE - 8.0).max(0.0),
        ),
        None => (ort.x, ort.y),
    };
    Some(
        stack![
            schliessen,
            container(karte).padding(Padding {
                top: oben,
                left: links,
                right: 0.0,
                bottom: 0.0,
            }),
        ]
        .into(),
    )
}

// ---------- Canvas ----------

/// Zustand des Werkzeugs im Foto-Canvas.
#[derive(Debug, Default)]
pub struct FelderZustand {
    /// Der gezogene Rahmen und sein Feld.
    zug: RahmenZustand,
    feld: Option<usize>,
    /// Alt+Ziehen: Anfang im Feld, Anfang und aktueller Punkt (Bruchteile).
    neu: Option<(Point, [f64; 2], [f64; 2])>,
    /// Druck ohne Griff: das Feld unter dem Zeiger (gewählt, wenn es ein Klick bleibt).
    klick: Option<Option<usize>>,
    /// Task 25m: der Zug gilt dem Zuschnitt (nicht einem Feld).
    zuschnitt: bool,
    /// Task 25m: das neue Feld ist ein Rahmen (ersetzt überdeckte Felder).
    rahmen: bool,
    /// Task 25n: „Zeile nachzeichnen“ – Anfang im Feld und die Punkte des Zugs (Bruchteile).
    spur: Option<(Point, Vec<[f64; 2]>)>,
    /// Task 25o: Druck mit dem Werkzeug „Löschen“.
    loeschen: bool,
}

impl FelderZustand {
    /// Wird gerade gezogen (Rahmen oder neues Feld)?
    pub fn aktiv(&self) -> bool {
        self.zug.aktiv() || self.neu.is_some() || self.spur.is_some()
    }

    /// Esc: Ziehen verwerfen.
    pub fn abbrechen(&mut self) {
        self.zug.abbrechen();
        self.feld = None;
        self.neu = None;
        self.klick = None;
        self.loeschen = false;
        self.zuschnitt = false;
        self.rahmen = false;
        self.spur = None;
    }

    /// Der gegriffene Griff (Mauszeiger).
    pub fn griff(&self) -> Option<Griff> {
        self.zug.griff()
    }

    /// Ein neues Feld wird gezogen.
    pub fn zieht_neu(&self) -> bool {
        self.neu.is_some()
    }

    /// War der letzte Druck einer mit dem Werkzeug „Löschen“ (einmal abholen)?
    pub fn loeschen_nehmen(&mut self) -> bool {
        std::mem::take(&mut self.loeschen)
    }

    /// Das Feld des letzten Drucks ohne Griff (einmal abholen, beim Loslassen).
    pub fn klick_nehmen(&mut self) -> Option<Option<usize>> {
        self.klick.take()
    }
}

/// Maustaste gedrückt bei `b` (Bruchteile), Feldpunkt `p`, Anfasser-Toleranz `tol`. `None`:
/// kein Ziel des Werkzeugs, das Foto wird wie sonst verschoben (das Feld unter dem Zeiger
/// wird gewählt, wenn es ein Klick bleibt).
pub fn druck(
    o: &OffeneSeite,
    z: &mut FelderZustand,
    alt: bool,
    p: Point,
    b: [f64; 2],
    tol: [f64; 2],
) -> Option<canvas::Action<Message>> {
    // Task 25m: Zuschnitt in Arbeit – nur seine Anfasser
    if let Some(k) = o.zuschnitt_entwurf {
        if z.zug.greifen_bei(k, b, tol, p, crate::foto::KLICK_WEG) {
            z.zuschnitt = true;
            z.feld = None;
            return Some(canvas::Action::request_redraw().and_capture());
        }
        return None;
    }
    // Task 25n: Zeile nachzeichnen – der Zug sammelt Punkte
    if o.nachzeichnen && !alt {
        z.spur = Some((p, vec![b]));
        return Some(canvas::Action::request_redraw().and_capture());
    }
    // Task 25o: „Löschen“ – ein Klick trifft (Ziehen verschiebt wie sonst das Foto)
    if o.loeschen_modus && !alt {
        z.loeschen = true;
        return None;
    }
    if alt || o.rahmen_modus {
        z.neu = Some((p, b, b));
        z.rahmen = o.rahmen_modus && !alt;
        return Some(canvas::Action::request_redraw().and_capture());
    }
    let alle = felder(&o.seite);
    if let Some(f) = o.feld_auswahl.filter(|&f| f < alle.len())
        && z.zug
            .greifen_bei(alle[f].kasten, b, tol, p, crate::foto::KLICK_WEG)
    {
        z.feld = Some(f);
        return Some(canvas::Action::request_redraw().and_capture());
    }
    z.klick = Some(feld_bei(&o.seite, b));
    None
}

/// Zeiger bewegt (Feldpunkt `p`, Bruchteile `b`): zieht Rahmen bzw. neues Feld.
pub fn bewegen(z: &mut FelderZustand, p: Point, b: [f64; 2]) -> Option<canvas::Action<Message>> {
    if z.zug.aktiv() {
        z.zug.ziehen_bei(b, p);
        return Some(canvas::Action::request_redraw());
    }
    if let Some((start, a, _)) = z.neu {
        z.neu = Some((start, a, b));
        return Some(canvas::Action::request_redraw());
    }
    if let Some((_, punkte)) = z.spur.as_mut() {
        punkte.push(b);
        return Some(canvas::Action::request_redraw());
    }
    None
}

/// Maustaste los bei `p` (Feldpunkt, falls bekannt) bzw. `b` (Bruchteile): ein Ereignis
/// für das ganze Ziehen. `None`, wenn das Werkzeug nicht zog.
pub fn loslassen(
    z: &mut FelderZustand,
    p: Option<Point>,
    b: Option<[f64; 2]>,
) -> Option<canvas::Action<Message>> {
    if z.zug.aktiv() && std::mem::take(&mut z.zuschnitt) {
        return Some(match z.zug.loslassen() {
            Some(RahmenEreignis::RahmenGeaendert(k)) => {
                canvas::Action::publish(Message::Feld(FeldNachricht::ZuschnittGezogen(k)))
            }
            _ => canvas::Action::request_redraw(),
        });
    }
    if z.zug.aktiv() {
        let feld = z.feld.take();
        return Some(match (z.zug.loslassen(), feld) {
            (Some(RahmenEreignis::RahmenGeaendert(kasten)), Some(feld)) => {
                canvas::Action::publish(Message::Feld(FeldNachricht::Geaendert { feld, kasten }))
            }
            _ => canvas::Action::request_redraw(),
        });
    }
    if let Some((start, mut punkte)) = z.spur.take() {
        let p = p.unwrap_or(start);
        let d = p - start;
        if d.x.abs() + d.y.abs() <= crate::foto::KLICK_WEG {
            return Some(canvas::Action::request_redraw());
        }
        if let Some(b) = b {
            punkte.push(b);
        }
        return Some(canvas::Action::publish(Message::Feld(
            FeldNachricht::Nachgezeichnet(punkte),
        )));
    }
    let (start, a, letzt) = z.neu.take()?;
    let ist_rahmen = std::mem::take(&mut z.rahmen);
    let p = p.unwrap_or(start);
    let d = p - start;
    if d.x.abs() + d.y.abs() <= crate::foto::KLICK_WEG {
        return Some(canvas::Action::request_redraw());
    }
    let ende = b.unwrap_or(letzt);
    let k = rahmen_aus(a, ende);
    Some(canvas::Action::publish(Message::Feld(if ist_rahmen {
        FeldNachricht::Rahmen(k)
    } else {
        FeldNachricht::Neu(k)
    })))
}

/// Rechtsklick bei `b`: Kontextmenü des Feldes dort.
pub fn rechtsklick(o: &OffeneSeite, p: Point, b: [f64; 2]) -> Option<canvas::Action<Message>> {
    let feld = feld_bei(&o.seite, b)?;
    Some(
        canvas::Action::publish(Message::Feld(FeldNachricht::Menue { feld, ort: p })).and_capture(),
    )
}

/// Mauszeiger über `b` (ohne Ziehen).
pub fn mauszeiger(
    o: &OffeneSeite,
    alt: bool,
    b: [f64; 2],
    tol: [f64; 2],
) -> Option<mouse::Interaction> {
    if let Some(k) = o.zuschnitt_entwurf {
        return rahmen::griff_bei(k, b, tol).map(Griff::mauszeiger);
    }
    if alt || o.rahmen_modus || o.nachzeichnen {
        return Some(mouse::Interaction::Crosshair);
    }
    if o.loeschen_modus {
        let trifft =
            crate::zeilenlage::kasten_bei(&o.seite, b).is_some() || feld_bei(&o.seite, b).is_some();
        return trifft.then_some(mouse::Interaction::Pointer);
    }
    let alle = felder(&o.seite);
    if let Some(g) = o
        .feld_auswahl
        .and_then(|f| alle.get(f))
        .and_then(|f| rahmen::griff_bei(f.kasten, b, tol))
    {
        return Some(g.mauszeiger());
    }
    feld_bei(&o.seite, b).map(|_| mouse::Interaction::Pointer)
}

/// Breite des Schilds für die Nummer `n` (Bildschirmpunkte).
pub fn nummer_breite(n: usize) -> f32 {
    (n.to_string().chars().count() as f32 * 0.62 + 0.8) * NUMMER_SCHRIFT
}

/// Nummer `n` als kleines Schild mit der linken oberen Ecke bei `ecke`.
pub fn nummer_zeichnen(frame: &mut Frame, ecke: Point, n: usize, farbe: Color) {
    let text = n.to_string();
    let schild = Path::rectangle(ecke, Size::new(nummer_breite(n), 1.3 * NUMMER_SCHRIFT));
    frame.fill(&schild, farbe);
    frame.fill_text(Text {
        content: text,
        position: Point::new(
            ecke.x + 0.4 * NUMMER_SCHRIFT,
            ecke.y + 0.12 * NUMMER_SCHRIFT,
        ),
        color: Color::WHITE,
        size: NUMMER_SCHRIFT.into(),
        font: stil::SANS_HALBFETT,
        ..Text::default()
    });
}

/// Farbe der Umrisse, die nur zur Anzeige da sind (nicht anzufassen).
pub const ZEILE_DUENN: Color = Color {
    a: 0.55,
    ..stil::BLAU
};

/// Dünner Umriss des Kastens `k` (Bruchteile).
pub fn umriss(
    frame: &mut Frame,
    k: [f64; 4],
    pt: &impl Fn(f64, f64) -> Point,
    farbe: Color,
    breite: f32,
) {
    let (lo, ru) = (pt(k[0], k[1]), pt(k[2], k[3]));
    frame.stroke(
        &Path::rectangle(lo, Size::new(ru.x - lo.x, ru.y - lo.y)),
        Stroke::default().with_color(farbe).with_width(breite),
    );
}

/// Werkzeug „Felder“: alle Felder als Rahmen mit Nummer, das gewählte (bzw. gezogene) mit
/// Anfassern, ein neues (Alt+Ziehen) gestrichelt.
pub fn zeichnen(
    frame: &mut Frame,
    o: &OffeneSeite,
    z: &FelderZustand,
    pt: &impl Fn(f64, f64) -> Point,
) {
    let gezogen = z.zug.kasten().zip(z.feld);
    let gewaehlt = o.feld_auswahl;
    // Task 25o: auch die Zeilen sind zu sehen, dünn (anfassen: Taste l)
    for (_, k) in crate::zeilenlage::zeilenkaesten(&o.seite) {
        umriss(frame, k, pt, ZEILE_DUENN, 1.0);
    }
    for (i, f) in felder(&o.seite).iter().enumerate() {
        let k = match gezogen {
            Some((k, j)) if j == i => k,
            _ => f.kasten,
        };
        let aktiv = Some(i) == gewaehlt || gezogen.is_some_and(|(_, j)| j == i);
        let farbe = if aktiv {
            stil::BERNSTEIN_PUNKT
        } else {
            stil::BLAU
        };
        rahmen::zeichnen(frame, k, pt, farbe, aktiv);
        nummer_zeichnen(frame, pt(k[0], k[1]), i + 1, farbe);
    }
    if let Some((_, a, b)) = z.neu {
        let k = rahmen_aus(a, b);
        let farbe = if z.rahmen {
            stil::VIOLETT
        } else {
            stil::BERNSTEIN_PUNKT
        };
        // Rahmen ziehen: die Felder, die er ersetzt (≥ 50 % darin), hervorgehoben
        if z.rahmen {
            for f in felder(&o.seite) {
                if anteil_im_rahmen(f.kasten, k) >= ERSETZT_AB {
                    let (lo, ru) = (pt(f.kasten[0], f.kasten[1]), pt(f.kasten[2], f.kasten[3]));
                    frame.fill(
                        &Path::rectangle(lo, Size::new(ru.x - lo.x, ru.y - lo.y)),
                        Color {
                            a: 0.45,
                            ..stil::VIOLETT_GRUND
                        },
                    );
                }
            }
        }
        let (lo, ru) = (pt(k[0], k[1]), pt(k[2], k[3]));
        frame.stroke(
            &Path::rectangle(lo, Size::new(ru.x - lo.x, ru.y - lo.y)),
            Stroke {
                line_dash: LineDash {
                    segments: &[5.0, 3.0],
                    offset: 0,
                },
                ..Stroke::default().with_color(farbe).with_width(2.0)
            },
        );
    }
    // Task 25n: die gewählte Zeile (Ziel von „Löschen“, wenn kein Feld gewählt ist)
    if gewaehlt.is_none()
        && let Some(k) = o
            .auswahl
            .and_then(|i| crate::zeilenlage::zeilenkasten(&o.seite, i))
    {
        let (lo, ru) = (pt(k[0], k[1]), pt(k[2], k[3]));
        frame.stroke(
            &Path::rectangle(lo, Size::new(ru.x - lo.x, ru.y - lo.y)),
            Stroke::default()
                .with_color(stil::BERNSTEIN_PUNKT)
                .with_width(1.5),
        );
    }
    // Task 25n: Zeile nachzeichnen – der Zug als Linie, die Sehne (so wird die Zeile)
    // gestrichelt
    if let Some((_, punkte)) = &z.spur
        && punkte.len() >= 2
    {
        let zug = Path::new(|b| {
            b.move_to(pt(punkte[0][0], punkte[0][1]));
            for q in &punkte[1..] {
                b.line_to(pt(q[0], q[1]));
            }
        });
        frame.stroke(
            &zug,
            Stroke::default().with_color(stil::VIOLETT).with_width(2.0),
        );
        let (a, e) = (punkte[0], punkte[punkte.len() - 1]);
        frame.stroke(
            &Path::line(pt(a[0], a[1]), pt(e[0], e[1])),
            Stroke {
                line_dash: LineDash {
                    segments: &[5.0, 3.0],
                    offset: 0,
                },
                ..Stroke::default().with_color(stil::BLAU).with_width(1.5)
            },
        );
    }
    // Zuschnitt in Arbeit: außen abgedunkelt, Rahmen mit acht Anfassern
    if let Some(k) = o.zuschnitt_entwurf {
        let k = if z.zuschnitt {
            z.zug.kasten().unwrap_or(k)
        } else {
            k
        };
        let dunkel = Color {
            a: 0.45,
            ..Color::BLACK
        };
        let (lo, ru) = (pt(k[0], k[1]), pt(k[2], k[3]));
        let (a0, a1) = (pt(0.0, 0.0), pt(1.0, 1.0));
        for (p, q) in [
            (a0, Point::new(a1.x, lo.y)),
            (Point::new(a0.x, ru.y), a1),
            (Point::new(a0.x, lo.y), Point::new(lo.x, ru.y)),
            (Point::new(ru.x, lo.y), Point::new(a1.x, ru.y)),
        ] {
            if q.x > p.x && q.y > p.y {
                frame.fill(&Path::rectangle(p, Size::new(q.x - p.x, q.y - p.y)), dunkel);
            }
        }
        rahmen::zeichnen(frame, k, pt, stil::VIOLETT, true);
    }
}
