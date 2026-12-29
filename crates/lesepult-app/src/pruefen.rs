//! Prüfen und Abschreiben: die offene Seite, Zeilenwahl im Foto, Spaltenanfänge,
//! Kasten einer Stelle (⇧+Ziehen) und die Ansicht mit dem Foto links (Entwurf „Prüfen“:
//! Zoom, Blättern und Ansicht stehen in der Fußleiste, [`crate::fussleiste`]).
//!
//! Reine Funktionen wie in `pruefen.html`: [`zeile_bei`] (`zeileBei`, Zeile 834),
//! [`stopp_setzen`] (`stoppSetzen`, Zeile 1931), [`marke_bei`] (Klick auf eine Marke).
//! Die Seite ändert nur [`OffeneSeite::aendern`] (setzt zentral `geaendert`, merkt den
//! Rückgängig-Schnappschuss, zählt die Revision); die App ruft danach
//! [`OffeneSeite::geaendert`] (Stand, Speicherzeitpunkt) und schreibt die Notablage
//! (siehe [`crate::speicherdienst`]). Eine Seite wird hier nie als geprüft markiert; das
//! tut nur der Nutzer (`g`, [`OffeneSeite::stand_aendern`]).

use iced::widget::{
    button, canvas, center, column, container, mouse_area, responsive, row, space, stack,
};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use iced::{Alignment, Element, Length, Point, Size};
use lesepult_kern::seite::{Seite, SeitenStand};
use lesepult_kern::unsicher::js_fest;
use serde_json::Value;

use crate::app::{Message, Workspace};
use crate::editor::Editor;
use crate::foto::{self, Foto, FotoAnsicht, FotoGrund, FotoUnterlage, marken};
use crate::inspektor::InspektorReiter;
use crate::layout_vorschau::Vorschau;
use crate::projekt::ProjektTab;
use crate::speicherdienst::{SPEICHER_PAUSE, SpeicherStatus};
use crate::verlauf::Verlauf;
use gestalt::{halbfett, hinweis, stil, symbol, t};

/// Spaltenanfang entfernen, wenn der Klick näher als das liegt (pruefen.html:1934).
pub const STOPP_ENTFERNEN: f64 = 0.012;
/// Spaltenanfang verschieben, wenn der Klick näher als das liegt (pruefen.html:1937).
pub const STOPP_VERSCHIEBEN: f64 = 0.07;
/// Ein Rahmen muss breiter und höher als das sein (pruefen.html:922-935).
pub const RAHMEN_MIN: f64 = 0.004;
/// Zoomschritt der Lupen-Knöpfe.
pub const LUPE_SCHRITT: f32 = 1.25;

/// Anteil des Fotos an der Breite von Foto und Abschrift, ohne gemerkten Wert
/// (Entwurf: 48 zu 52).
pub const FOTO_ANTEIL: f32 = 0.48;
/// Kleinster und größter Anteil des Fotos am Trenner.
pub const FOTO_ANTEIL_MIN: f32 = 0.25;
pub const FOTO_ANTEIL_MAX: f32 = 0.75;
/// Rand der Ansicht rundum.
const RAND: f32 = 12.0;
/// Breite des Trenners samt Abstand zu Foto und Abschrift (2 + 8 + 2).
const TEILER_BREITE: f32 = 12.0;
/// Der Trenner (für Tests).
pub const TEILER: iced::widget::Id = iced::widget::Id::new("teiler");
/// Abstand zwischen Abschrift und Inspektor (Task 27).
pub const INSPEKTOR_ABSTAND: f32 = 12.0;

/// Meldung, wenn die gewählte Stelle nicht falsch gelesen ist.
pub const NUR_FALSCH: sprache::Wort = sprache::Wort::neu(
    "Einen Kasten bekommt nur eine falsch gelesene Stelle – erst „falsch gelesen“ wählen",
    "Only a misread passage gets a box – choose “misread” first",
);

/// Die Seite, die im Projekt-Tab gerade offen ist.
#[derive(Debug, Clone)]
pub struct OffeneSeite {
    /// Pfad der Seite im Projekt (`rel`, mit `/`).
    pub rel: String,
    pub seite: Seite,
    /// Stand der Datei beim Laden, nach jedem Speichern der vom Kern zurückgegebene
    /// (aus den geschriebenen Bytes, R14); Erwartung des nächsten Speicherns. `None` = neu.
    pub stand: Option<String>,
    /// Ungespeicherte Änderungen. Gesetzt zentral von [`OffeneSeite::aendern`] (auch über
    /// `KontextMut::seite_aendern`); zurückgesetzt nur von einem erfolgreichen Speichern
    /// genau dieser [`OffeneSeite::revision`] (oder „Neu laden“ im Konflikt).
    pub geaendert: bool,
    /// Revision: jede Änderung bekommt eine neue, nie wiederkehrende Nummer (für alle
    /// Seiten gemeinsam gezählt). Ein Speichervorgang trägt die Revision, die er schreibt.
    pub revision: u64,
    /// Zustand des Speicherns (Anzeige in der Titelzeile).
    pub speicher: SpeicherStatus,
    /// Wann gespeichert wird (1,2 s nach der letzten Änderung, 5 s nach einem Fehler).
    pub faellig: Option<Instant>,
    /// Revision, die gerade gespeichert wird (höchstens ein Vorgang je Seite). Bleibt
    /// gesetzt, bis das echte Ergebnis des Schreibers da ist, auch über die Frist hinaus
    /// (R44: nie ein zweiter Schreiber neben einem hängenden).
    pub unterwegs: Option<u64>,
    /// `stand` der Bytes jedes Speicherversuchs mit seiner Revision (die letzten
    /// [`VERSUCHE_MERKEN`]): Meldet ein späterer Versuch einen Konflikt und hat die Platte
    /// genau den `stand` eines Versuchs, hat dieser geschrieben (R44, kein falscher
    /// Konflikt).
    pub versuche: Vec<(u64, String)>,
    /// R45: Für diese Seite liegt eine Notfassung in der Notablage, über die noch nicht
    /// entschieden ist; bis dahin sind Änderungen gesperrt.
    pub notfassung: bool,
    /// R50: Die Notablage wird beim Start noch gelesen; bis dahin sind Änderungen gesperrt
    /// (sonst könnte eine Änderung eine noch unbekannte Notfassung überschreiben).
    pub notablage_offen: bool,
    /// Eine Änderung wurde wegen [`OffeneSeite::gesperrt`] abgelehnt (die App meldet es
    /// einmal).
    pub(crate) abgelehnt: bool,
    /// Rückgängig und Wiederholen (nur diese Seite).
    pub verlauf: Verlauf,
    /// Schnappschuss vor der ersten Änderung seit dem letzten [`OffeneSeite::geaendert`]
    /// und ihre Beschreibung.
    vorher: Option<(Seite, String)>,
    /// Eine Änderung wartet auf [`OffeneSeite::geaendert`].
    pub(crate) ausstehend: Option<Ausstehend>,
    /// D-I1: `als_bearbeitet` ist schon vor dem Speichern geschehen
    /// ([`OffeneSeite::vor_dem_speichern`]); [`OffeneSeite::geaendert`] meldet den Wechsel.
    bearbeitet_vorab: bool,
    /// Gewählte Zeile (Index in `zeilen`).
    pub auswahl: Option<usize>,
    /// Die Zeile im Feld (Task 25); bis „Fertig“ ändert sie die Seite nicht.
    pub editor: Option<Editor>,
    /// Gewählte unsichere Stelle der gewählten Zeile (Index in `unsicher`).
    pub stelle: Option<usize>,
    /// Decodierte Arbeitskopie (Bild, Breite, Höhe in Pixeln).
    pub bild: Option<(iced::widget::image::Handle, u32, u32)>,
    /// Warum das Foto fehlt (sichtbar im Foto-Feld).
    pub bildfehler: Option<String>,
    /// Ruling R102: Das gezeigte Foto ist nicht geprüft (Grund): nichts sagt, mit welcher
    /// Drehung die Arbeitskopie gebaut ist, und das Original ist nicht erreichbar. Solange
    /// ist alles gesperrt, was Lagen aus dem Foto schreibt
    /// ([`crate::felder_werkzeug::lage_sperrgrund`]).
    pub foto_ungeprueft: Option<String>,
    pub ansicht: FotoAnsicht,
    /// Markierungen (Zeile, Marken, Spaltenlinien, Ebenen der Zusätze) sichtbar.
    pub marken: bool,
    /// Task 34: Schriftgröße der Abschrift-Liste (Einstellung „Schriftgröße der
    /// Abschrift“, 13–20; Standard [`crate::abschrift::SCHRIFT`]). Die Zeilenhöhe folgt
    /// ([`OffeneSeite::zeile_hoehe`]), auch in der Kopplung. Die Spiegelseite nimmt ihre
    /// Größe aus dem Foto.
    pub schrift: f32,
    /// Reiter des Inspektors.
    pub inspektor: InspektorReiter,
    /// Task 27: Eingaben und Klappen des Inspektors (nichts davon steht in der Seite).
    pub inspektor_zustand: crate::inspektor::InspektorZustand,
    /// Größe des Foto-Feldes (vom Canvas gemeldet, `FotoFeld`).
    pub feld: Option<Size>,
    /// Einpassen, sobald Bild und Feld bekannt sind.
    pub einpassen_offen: bool,
    /// Kontrast an (Knopf „Kontrast“).
    pub kontrast: bool,
    /// Das Foto mit gestrecktem Kontrast (im Hintergrund gerechnet).
    pub kontrast_bild: Option<iced::widget::image::Handle>,
    /// Task 25j: Seitenfläche `[x0, y0, x1, y1]` in Bruchteilen des Fotos; `None`, bis sie
    /// berechnet ist (oder wenn das Rechnen scheiterte): dann gilt das ganze Foto.
    pub flaeche: Option<[f64; 4]>,
    /// Task 25j: „Unterlage ausblenden“ gilt (Wert des Tabs).
    pub unterlage: bool,
    /// Ansicht, wie [`OffeneSeite::einpassen`] sie zuletzt setzte: Ist sie noch unberührt,
    /// passt sich die Ansicht an, sobald die Seitenfläche da ist.
    pub eingepasst: Option<FotoAnsicht>,
    /// Abstand der Abschrift-Liste von oben (aus `ListeGescrollt`, nach `scroll_to`
    /// gleich mitgeführt).
    pub liste_oben: f32,
    /// Höhe des sichtbaren Ausschnitts der Liste; `None`, solange sie nicht gemeldet ist.
    pub liste_hoehe: Option<f32>,
    /// Ziel des letzten `scroll_to` der App: Das nächste `ListeGescrollt` mit diesem
    /// Abstand ist dessen Echo und bewegt das Foto nicht (siehe [`crate::kopplung`]).
    /// Jedes `ListeGescrollt` verbraucht es, es bleibt nie hängen.
    pub liste_erwartet: Vec<f32>,
    /// Task 25d: Vorschau der Erkennung „Felder und Zeilen aus dem Foto“ (nur hier, nie
    /// in der Seite, bis „Übernehmen“; siehe [`crate::layout_vorschau`]).
    pub felder_vorschau: Option<Vorschau>,
    /// Nummer der laufenden Erkennung (ein Ergebnis mit anderer Nummer gilt nicht).
    pub erkennung: Option<u64>,
    /// Werkzeug „Felder“: das gewählte Feld (Index in `felder`).
    pub feld_auswahl: Option<usize>,
    /// Werkzeug „Felder“: offenes Kontextmenü (Feld, Punkt im Foto-Feld).
    pub feld_menue: Option<(usize, Point)>,
    /// Task 25m: Modus „Rahmen ziehen“ (Ziehen legt ein Feld an, das überdeckte ersetzt).
    pub rahmen_modus: bool,
    /// Task 25n: Modus „Zeile nachzeichnen“ (Ziehen entlang der Schrift legt eine Zeile an).
    pub nachzeichnen: bool,
    /// Task 25o: Werkzeug „Löschen“ (ein Klick ins Foto löscht Zeile oder Feld).
    pub loeschen_modus: bool,
    /// Task 25n: die Knöpfe von „Foto drehen“ sind offen.
    pub drehen_offen: bool,
    /// Task 25m: Nummer der laufenden Zeilenerkennung eines gezogenen Rahmens.
    pub rahmen_erkennung: Option<u64>,
    /// Task 25m: der Zuschnitt in Arbeit („Zuschnitt …“, bis „Übernehmen“ nur hier).
    pub zuschnitt_entwurf: Option<[f64; 4]>,
    /// Task 25g: Schreibmarke der Spiegelseite (ändert die Seite nicht).
    pub schreibmarke: Option<crate::spiegelseite::Schreibmarke>,
    /// Task 25g: eigene Ansicht der Spiegelseite (nur entkoppelt; gekoppelt gilt
    /// `ansicht`, siehe [`OffeneSeite::spiegel_sicht`]).
    pub spiegel_ansicht: FotoAnsicht,
    /// Größe der Spiegelseite (vom Widget gemeldet).
    pub spiegel_feld: Option<Size>,
    /// Zeile unter dem Zeiger auf der Spiegelseite (im Foto hervorgehoben).
    pub spiegel_hover: Option<usize>,
    /// „Foto durchscheinen“ auf dieser Seite gewählt (sonst die Regel aus
    /// [`crate::spiegelseite::durchscheinen_an`]).
    pub durchscheinen: Option<bool>,
    /// Task 25h: Bearbeiten auf der Spiegelseite (offene Zeile, Kontextmenü, Lesarten).
    pub spiegel: crate::spiegelseite::bearbeiten::SpiegelBearbeitung,
}

/// Wo steht die Zeile `i` von `alt` in `neu`? Über die id; sonst (die Datei hat noch keine)
/// über ihren Text, wenn er nur einmal vorkommt, sonst an derselben Stelle, solange die Zahl
/// der Zeilen gleich ist.
pub(crate) fn wiederfinden(alt: &Seite, neu: &Seite, i: usize) -> Option<usize> {
    let wert = |s: &Seite, i: usize, k: &str| {
        s.zeile(i)
            .and_then(|z| z.get(k))
            .and_then(serde_json::Value::as_str)
            .filter(|t| !t.trim().is_empty())
            .map(str::to_owned)
    };
    let einzig = |s: &Seite, k: &str, w: &Option<String>| {
        w.as_ref()?;
        let mut da = (0..s.zeilen_anzahl()).filter(|&j| wert(s, j, k) == *w);
        da.next().filter(|_| da.next().is_none())
    };
    if let Some(j) = einzig(neu, "id", &wert(alt, i, "id")) {
        return Some(j);
    }
    let text = wert(alt, i, "text");
    einzig(alt, "text", &text)
        .and_then(|_| einzig(neu, "text", &text))
        .or_else(|| {
            (i < neu.zeilen_anzahl() && alt.zeilen_anzahl() == neu.zeilen_anzahl()).then_some(i)
        })
}

/// Größte Breite des Blatts einer Seite ohne Foto beim Einpassen (Bildschirmpunkte).
const BLATT_BREITE: f32 = 1000.0;

impl OffeneSeite {
    /// Eine Abschrift ohne Foto: Nur der Text ist zu sehen.
    pub fn ohne_foto(&self) -> bool {
        lesepult_kern::bilder::ohne_foto(&self.seite)
    }

    /// Frisch geöffnete Seite: nichts gewählt, Markierungen an, Einpassen ausstehend.
    pub fn neu(rel: String, seite: Seite, stand: Option<String>) -> OffeneSeite {
        OffeneSeite {
            rel,
            seite,
            stand,
            geaendert: false,
            revision: naechste_revision(),
            speicher: SpeicherStatus::Sauber,
            faellig: None,
            unterwegs: None,
            versuche: Vec::new(),
            notfassung: false,
            notablage_offen: false,
            abgelehnt: false,
            verlauf: Verlauf::default(),
            vorher: None,
            ausstehend: None,
            bearbeitet_vorab: false,
            auswahl: None,
            editor: None,
            stelle: None,
            bild: None,
            bildfehler: None,
            foto_ungeprueft: None,
            ansicht: FotoAnsicht::default(),
            marken: true,
            schrift: crate::abschrift::SCHRIFT,
            inspektor: InspektorReiter::Unsicher,
            inspektor_zustand: Default::default(),
            feld: None,
            einpassen_offen: true,
            kontrast: false,
            kontrast_bild: None,
            flaeche: None,
            unterlage: true,
            eingepasst: None,
            liste_oben: 0.0,
            liste_hoehe: None,
            liste_erwartet: Vec::new(),
            felder_vorschau: None,
            erkennung: None,
            feld_auswahl: None,
            feld_menue: None,
            rahmen_modus: false,
            nachzeichnen: false,
            loeschen_modus: false,
            drehen_offen: false,
            rahmen_erkennung: None,
            zuschnitt_entwurf: None,
            schreibmarke: None,
            spiegel_ansicht: FotoAnsicht::default(),
            spiegel_feld: None,
            spiegel_hover: None,
            durchscheinen: None,
            spiegel: Default::default(),
        }
    }

    /// Der zentrale Änderungsweg ohne eigene Beschreibung („Änderung“), siehe
    /// [`OffeneSeite::aendern_als`].
    pub fn aendern<R>(&mut self, f: impl FnOnce(&mut Seite) -> R) -> R {
        self.aendern_als(tr!("Änderung", "Change"), f)
    }

    /// Der zentrale Änderungsweg: merkt den Schnappschuss für „Rückgängig: `text`“, ändert
    /// die Seite, setzt `geaendert` und eine neue Revision. Den Rest (Stand „in
    /// Bearbeitung“, Speicherzeitpunkt, Notablage) erledigt die App gleich danach über
    /// [`OffeneSeite::geaendert`].
    ///
    /// R45/R50: Solange über eine Notfassung nicht entschieden ist oder die Notablage noch
    /// gelesen wird ([`OffeneSeite::gesperrt`]), bleibt die Seite unverändert (`f` wirkt nur auf eine Kopie, die verworfen wird); die App meldet
    /// [`crate::speicherdienst::NOTFASSUNG_OFFEN`].
    pub fn aendern_als<R>(&mut self, text: &str, f: impl FnOnce(&mut Seite) -> R) -> R {
        if self.gesperrt() {
            self.abgelehnt = true;
            return f(&mut self.seite.clone());
        }
        if self.vorher.is_none() {
            self.vorher = Some((self.seite.clone(), text.to_string()));
        }
        let r = f(&mut self.seite);
        self.markieren(Ausstehend {
            bearbeitet: true,
            sofort: false,
        });
        r
    }

    /// Schließt den laufenden Rückgängig-Schritt ab: Eine schon geschehene Änderung (etwa
    /// das Übernehmen des Felds) wird ein eigener Schritt, die nächste beginnt einen neuen,
    /// auch mit gleicher Beschreibung (Task 25a).
    pub(crate) fn schritt_abschliessen(&mut self) {
        if let Some((vorher, text)) = self.vorher.take() {
            self.verlauf.merken(vorher, &text, Instant::now());
        }
        self.verlauf.schritt_beenden();
    }

    /// Kennzeichnet eine Änderung: `geaendert`, neue Revision, wartet auf
    /// [`OffeneSeite::geaendert`].
    fn markieren(&mut self, art: Ausstehend) {
        self.geaendert = true;
        self.revision = naechste_revision();
        self.ausstehend = Some(match self.ausstehend {
            Some(a) => Ausstehend {
                bearbeitet: a.bearbeitet || art.bearbeitet,
                sofort: a.sofort || art.sofort,
            },
            None => art,
        });
    }

    /// Nach einer Änderung (von der App gleich nach der Nachricht aufgerufen, wie
    /// `geaendert()` in pruefen.html:1011-1020): Rückgängig-Schritt ablegen (gebündelt,
    /// siehe [`crate::verlauf`]), bei einer gewöhnlichen Änderung `als_bearbeitet(heute)`
    /// (die erste Änderung einer nicht begonnenen Seite macht sie „in Bearbeitung“),
    /// Speicherzeitpunkt `jetzt + 1,2 s` (beim Stand sofort, pruefen.html:1009). Im
    /// Konflikt bleibt das Speichern pausiert. Die Notablage schreibt die App (sie kennt den
    /// Ordner). `true`, wenn die Seite dabei „in Bearbeitung“ wurde (Meldung).
    pub fn geaendert(&mut self, jetzt: Instant, heute: &str) -> bool {
        let Some(art) = self.ausstehend.take() else {
            return false;
        };
        if let Some((vorher, text)) = self.vorher.take() {
            self.verlauf.merken(vorher, &text, jetzt);
        }
        let wechsel = (art.bearbeitet && self.seite.als_bearbeitet(heute))
            | std::mem::take(&mut self.bearbeitet_vorab);
        match self.speicher {
            // Pausiert: kein Speicherzeitpunkt, also auch kein Takt ins Leere.
            SpeicherStatus::Konflikt => {}
            // Ein Schreiber läuft: sein Ergebnis entscheidet, danach wird wieder gespeichert.
            SpeicherStatus::Laeuft | SpeicherStatus::Haengt => {
                self.faellig = Some(self.speicherzeit(jetzt, art.sofort));
            }
            _ => {
                self.faellig = Some(self.speicherzeit(jetzt, art.sofort));
                self.speicher = SpeicherStatus::Offen;
            }
        }
        wechsel
    }

    /// D-I1: Beginnt das Speichern in derselben Nachricht wie eine Änderung (Schließen,
    /// ⌘S, Export gleich nach dem Übernehmen einer Zeile), steht `als_bearbeitet` („in
    /// Bearbeitung“, `bearbeitet`) schon im gespeicherten Stand – wie in der Web-App, die
    /// es vor dem Speichern setzt. Der Rest von [`OffeneSeite::geaendert`] folgt danach.
    pub(crate) fn vor_dem_speichern(&mut self, heute: &str) {
        if let Some(a) = self.ausstehend
            && a.bearbeitet
            && self.seite.als_bearbeitet(heute)
        {
            self.bearbeitet_vorab = true;
        }
    }

    /// Sind Änderungen gesperrt (Notfassung offen oder Notablage noch nicht gelesen)?
    pub fn gesperrt(&self) -> bool {
        self.notfassung || self.notablage_offen
    }

    fn speicherzeit(&self, jetzt: Instant, sofort: bool) -> Instant {
        if sofort {
            jetzt
        } else {
            jetzt + SPEICHER_PAUSE
        }
    }

    /// Stand der Seite setzen (`standSetzen`, pruefen.html:1006-1010): über den zentralen
    /// Änderungsweg, ohne `bearbeitet` zu setzen, gespeichert beim nächsten Takt. Derselbe
    /// Stand noch einmal ist keine Änderung (`false`).
    pub fn stand_aendern(&mut self, st: SeitenStand) -> bool {
        if self.gesperrt() {
            self.abgelehnt = true;
            return false;
        }
        if self.seite.stand_der_seite() == st {
            return false;
        }
        if self.vorher.is_none() {
            self.vorher = Some((
                self.seite.clone(),
                trf!("Stand: {}", "Status: {}", st.name()),
            ));
        }
        self.seite.stand_setzen(st);
        self.markieren(Ausstehend {
            bearbeitet: false,
            sofort: true,
        });
        true
    }

    /// Rückgängig (`true`) oder Wiederholen (`false`) über den zentralen Änderungsweg
    /// (ohne neuen Schnappschuss, ohne `bearbeitet`). `false`, wenn nichts zu tun ist.
    pub fn verlauf_anwenden(&mut self, zurueck: bool) -> bool {
        if self.gesperrt() {
            self.abgelehnt = true;
            return false;
        }
        let jetzt = self.seite.clone();
        let alt = if zurueck {
            self.verlauf.rueckgaengig(jetzt)
        } else {
            self.verlauf.wiederholen(jetzt)
        };
        let Some(alt) = alt else {
            return false;
        };
        self.seite = alt;
        self.vorher = None;
        self.markieren(Ausstehend {
            bearbeitet: false,
            sofort: false,
        });
        if self
            .auswahl
            .is_some_and(|i| i >= self.seite.zeilen_anzahl())
        {
            self.auswahl = None;
        }
        self.stelle = None;
        self.spiegel_klemmen();
        true
    }

    /// Eine frisch von der Platte gelesene Fassung übernehmen (nach „Neu laden“ im
    /// Konflikt): ohne Änderung, mit neuem `stand`, leerem Verlauf. Ein offener Editor
    /// folgt seiner Zeile über die id (R55); `false`, wenn es sie nicht mehr gibt (der
    /// Editor bleibt mit seinem Text, „Fertig“ lehnt dann ab).
    pub fn neu_geladen(&mut self, seite: Seite, stand: String) -> bool {
        let alt = std::mem::replace(&mut self.seite, seite);
        let neu = |i: usize| wiederfinden(&alt, &self.seite, i);
        // Auswahl und Schreibmarke bleiben bei ihrer Zeile, die Stelle, wenn sie noch gilt.
        let auswahl = self.auswahl.and_then(neu);
        let unsicher = |s: &Seite, i: Option<usize>| {
            i.and_then(|i| s.zeile(i))
                .and_then(|z| z.get("unsicher"))
                .cloned()
        };
        let stelle = self
            .stelle
            .filter(|_| unsicher(&alt, self.auswahl) == unsicher(&self.seite, auswahl));
        let schreibmarke = self.schreibmarke.take().and_then(|mut m| {
            if m.schwebend.is_none() {
                m.auswahl.anker.zeile = neu(m.auswahl.anker.zeile)?;
                m.auswahl.marke.zeile = neu(m.auswahl.marke.zeile)?;
            }
            Some(m)
        });
        if alt.doc().get("felder") != self.seite.doc().get("felder") {
            self.feld_auswahl = None;
            self.feld_menue = None;
        }
        if alt.zeilen_anzahl() != self.seite.zeilen_anzahl() {
            self.inspektor_zustand.puffer.clear();
        }
        self.schreibmarke = schreibmarke;
        self.stand = Some(stand);
        self.geaendert = false;
        self.revision = naechste_revision();
        self.speicher = SpeicherStatus::Sauber;
        self.faellig = None;
        self.unterwegs = None;
        self.versuche.clear();
        self.verlauf = Verlauf::default();
        self.vorher = None;
        self.ausstehend = None;
        self.auswahl = auswahl;
        self.stelle = stelle;
        self.spiegel_klemmen();
        let seite = &self.seite;
        match self.editor.as_mut() {
            Some(e) => match e.id.as_deref() {
                Some(id) => match (0..seite.zeilen_anzahl()).find(|&i| {
                    seite
                        .zeile(i)
                        .and_then(|z| z.get("id"))
                        .and_then(serde_json::Value::as_str)
                        == Some(id)
                }) {
                    Some(i) => {
                        e.zeile = i;
                        e.verwaist = false;
                        self.auswahl = Some(i);
                        true
                    }
                    None => {
                        // Task 25a: das Feld steht nicht mehr an einer fremden Zeile.
                        e.verwaist = true;
                        false
                    }
                },
                None => e.zeile < seite.zeilen_anzahl(),
            },
            None => true,
        }
    }

    /// Zeilenabstand der Seite (Median, `abstand` in `pruefen.html`).
    pub fn abstand(&self) -> f64 {
        foto::abstand(&self.seite)
    }

    /// `y` der ersten Zeile.
    fn erste_y(&self) -> Option<f64> {
        self.seite.zeile(0)?.get("y")?.as_f64()
    }

    /// Größe des Bildes in Pixeln; ohne Foto die des gedachten Blatts, auf dem der Text steht.
    pub fn bildgroesse(&self) -> Option<Size> {
        match &self.bild {
            Some((_, w, h)) => Some(Size::new(*w as f32, *h as f32)),
            None if self.ohne_foto() => {
                let hoehe = lesepult_kern::satz::blatt_hoehe(&self.seite);
                Some(Size::new(1000.0, (1000.0 * hoehe) as f32))
            }
            None => None,
        }
    }

    /// Die Seitenfläche, die im Foto gilt: berechnet und „Unterlage ausblenden“ an.
    pub fn flaeche_sichtbar(&self) -> Option<[f64; 4]> {
        self.flaeche.filter(|_| self.unterlage)
    }

    /// Einpassen (Ansicht › Einpassen, „Anpassen“); fehlt noch Bild oder Feld, geschieht
    /// es, sobald beides da ist. Mit sichtbarer Seitenfläche passt es auf sie (Task 25j).
    pub fn einpassen(&mut self) {
        match (self.bildgroesse(), self.feld) {
            (Some(bild), Some(feld)) => {
                self.ansicht =
                    FotoAnsicht::einpassen_auf(bild, feld, self.erste_y(), self.flaeche_sichtbar());
                self.eingepasst = Some(self.ansicht);
                if self.ohne_foto() {
                    // Das Blatt füllt nur eine lesbare Breite und steht in der Mitte.
                    let breite = feld.width * foto::EINPASSEN_BREITE;
                    self.ansicht.s = breite.min(BLATT_BREITE) / bild.width;
                    self.ansicht.tx = (feld.width - self.ansicht.s * bild.width) / 2.0;
                    self.ansicht.ty = 0.0;
                    self.eingepasst = Some(self.ansicht);
                }
                self.spiegel_ansicht = self.ansicht;
                self.einpassen_offen = false;
            }
            _ => self.einpassen_offen = true,
        }
    }

    /// Klick ins Foto (Bild-Bruchteile): Trifft er eine Marke der gewählten Zeile (nur
    /// dort stehen Marken), wird ihre Stelle gewählt; sonst die nächste Zeile wie
    /// `zeileBei` (ohne Stelle).
    pub fn klick(&mut self, p: [f64; 2]) {
        let abstand = self.abstand();
        if self.marken
            && let Some(i) = self.auswahl
        {
            let schild = self
                .bildgroesse()
                .map_or(0.0, |g| foto::schild_hoehe(&self.ansicht, g.height));
            if let Some(k) = marke_bei(&self.seite, i, p, abstand, schild) {
                self.stelle = Some(k);
                return;
            }
        }
        self.auswahl = zeile_bei_punkt(&self.seite, p, abstand);
        self.stelle = None;
    }

    /// Zeile wählen (ohne Stelle); eine Zeile, die es nicht gibt, heißt „keine“.
    pub fn zeile_waehlen(&mut self, i: Option<usize>) {
        self.auswahl = i.filter(|i| *i < self.seite.zeilen_anzahl());
        self.stelle = None;
    }

    /// Spaltenanfänge der Seite (`tabstopps`, nur Zahlen).
    pub fn tabstopps(&self) -> Vec<f64> {
        self.seite
            .doc()
            .get("tabstopps")
            .and_then(Value::as_array)
            .map(|l| l.iter().filter_map(Value::as_f64).collect())
            .unwrap_or_default()
    }

    /// Alt+Klick bei `x` (`stoppSetzen`): setzt, verschiebt oder entfernt einen
    /// Spaltenanfang; leer fällt das Feld weg (`shift_remove`, Reihenfolge bleibt).
    /// Gibt die Meldung zurück.
    pub fn spalte(&mut self, x: f64) -> String {
        let (neu, art) = stopp_setzen(&self.tabstopps(), x);
        self.aendern_als(tr!("Spaltenanfang", "Column start"), |s| {
            let d = s.doc_mut();
            if neu.is_empty() {
                d.shift_remove("tabstopps");
            } else {
                d.insert(
                    "tabstopps".into(),
                    Value::Array(neu.into_iter().map(Value::from).collect()),
                );
            }
        });
        if art == "entfernt" {
            tr!("Spaltenanfang entfernt", "Column start removed").into()
        } else {
            trf!(
                "Spaltenanfang bei {} % gesetzt",
                "Column start set at {} %",
                (js_fest(x, 3) * 100.0).round()
            )
        }
    }
}

/// Was nach einer Änderung noch zu tun ist (siehe [`OffeneSeite::geaendert`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Ausstehend {
    /// `als_bearbeitet(heute)` (nicht bei Stand, Rückgängig, Wiederholen).
    bearbeitet: bool,
    /// Gleich speichern statt nach 1,2 s (Stand, wie pruefen.html:1009).
    sofort: bool,
}

/// Revisionen für alle Seiten: nie zweimal dieselbe Nummer, so passt ein spätes
/// `Gespeichert` nie zu einer anderen Fassung.
static REVISION: AtomicU64 = AtomicU64::new(1);

/// So viele Speicherversuche merkt sich eine Seite (siehe `OffeneSeite::versuche`).
pub const VERSUCHE_MERKEN: usize = 20;

pub(crate) fn naechste_revision() -> u64 {
    REVISION.fetch_add(1, Ordering::SeqCst)
}

/// Nächste Zeile zu `y` (Bruchteil der Höhe) innerhalb 0,6 × Zeilenabstand (`zeileBei`,
/// pruefen.html:834-845). Zeilen ohne `y` zählen nicht; bei Gleichstand die erste.
pub fn zeile_bei(seite: &Seite, y: f64, abstand: f64) -> Option<usize> {
    let mut beste = None;
    let mut d0 = abstand * 0.6;
    for i in 0..seite.zeilen_anzahl() {
        let Some(zy) = seite
            .zeile(i)
            .and_then(|z| z.get("y"))
            .and_then(Value::as_f64)
        else {
            continue;
        };
        let d = (y - zy).abs();
        if d < d0 {
            d0 = d;
            beste = Some(i);
        }
    }
    beste
}

/// Wie [`zeile_bei`], aber bei Blöcken nebeneinander (Task 25a) zählen zuerst die Zeilen,
/// deren waagerechter Bereich (`x0`/`x1`, sonst Hälfte bzw. ganze Breite) `p` enthält;
/// enthält ihn keine, gilt [`zeile_bei`].
pub fn zeile_bei_punkt(seite: &Seite, p: [f64; 2], abstand: f64) -> Option<usize> {
    let mut beste = None;
    let mut d0 = abstand * 0.6;
    for i in 0..seite.zeilen_anzahl() {
        let Some(z) = seite.zeile(i) else { continue };
        let Some(zy) = z.get("y").and_then(Value::as_f64) else {
            continue;
        };
        let (x0, x1) = foto::zeilen_x(seite, i);
        let d = (p[1] - zy).abs();
        if p[0] >= x0 && p[0] <= x1 && d < d0 {
            d0 = d;
            beste = Some(i);
        }
    }
    beste.or_else(|| zeile_bei(seite, p[1], abstand))
}

/// Marke der Zeile `zeile`, die der Punkt `p` (Bruchteile) trifft: Fläche der Marke,
/// nach oben um das Nummernschild (`schild`, Anteil der Höhe) erweitert.
pub fn marke_bei(
    seite: &Seite,
    zeile: usize,
    p: [f64; 2],
    abstand: f64,
    schild: f64,
) -> Option<usize> {
    marken(seite, zeile, abstand)
        .into_iter()
        .find(|m| {
            let [x0, y0, x1, y1] = m.bereich;
            p[0] >= x0 - 0.005 && p[0] <= x1 && p[1] >= y0 - schild && p[1] <= y1
        })
        .map(|m| m.k)
}

/// `stoppSetzen(x)` (pruefen.html:1931-1944): `x` auf 3 Stellen; liegt ein Spaltenanfang
/// näher als 0,012, wird er entfernt („entfernt“); sonst wird der erste (sortiert) näher
/// als 0,07 auf `x` verschoben („verschoben“) oder `x` neu gesetzt („gesetzt“). Ergebnis
/// sortiert.
pub fn stopp_setzen(stopps: &[f64], x: f64) -> (Vec<f64>, &'static str) {
    let x = js_fest(x, 3);
    let mut st = stopps.to_vec();
    st.sort_by(f64::total_cmp);
    let art = if let Some(i) = st.iter().position(|s| (s - x).abs() < STOPP_ENTFERNEN) {
        st.remove(i);
        "entfernt"
    } else if let Some(j) = st.iter().position(|s| (s - x).abs() < STOPP_VERSCHIEBEN) {
        st[j] = x;
        "verschoben"
    } else {
        st.push(x);
        "gesetzt"
    };
    st.sort_by(f64::total_cmp);
    (st, art)
}

/// Meldung, wenn ⇧+Ziehen kein Ziel hat; `ziel` ist das, was ein Zusatz einrahmen kann
/// („ein Wortbild“).
pub fn ohne_ziel_text(ziel: Option<&str>) -> String {
    match ziel {
        Some(z) => trf!(
            "Erst eine unsichere Stelle wählen (Nummer anklicken) oder {z} „einrahmen“, dann mit ⇧ einrahmen",
            "First choose an unclear passage (click its number) or “frame” {z}, then frame it with ⇧"
        ),
        None => tr!(
            "Erst eine unsichere Stelle wählen (Nummer anklicken), dann mit ⇧ einrahmen",
            "First choose an unclear passage (click its number), then frame it with ⇧"
        )
        .into(),
    }
}

/// Ergebnis von ⇧+Ziehen (Regel R5).
#[derive(Debug)]
pub enum RahmenErgebnis {
    /// Ein Zusatz hat den Rahmen genommen.
    Zusatz(iced::Task<Message>),
    /// Die gewählte Stelle `k` (falsch gelesen) hat ihren Kasten.
    Kasten(usize),
    /// Rahmen zu klein, nichts geschieht.
    ZuKlein,
    /// Die gewählte Stelle ist nicht falsch gelesen.
    NichtFalsch,
    /// Kein Ziel; Text der Meldung.
    OhneZiel(String),
}

/// Inhalt der Workspaces Prüfen und Abschreiben: links das Foto (Canvas), rechts die
/// Abschrift (Spiegelseite oder Liste), darunter die Fußleiste ([`crate::fussleiste`]).
/// `skalierung` ist der Skalierungsfaktor des Fensters (für das Mausrad im Foto).
pub fn ansicht(tab: &ProjektTab, skalierung: f32) -> Element<'_, Message> {
    let Some(o) = &tab.offen else {
        return keine_seite(tab);
    };
    // Task 25g: Spiegelseite oder Liste (eine im Feld bearbeitete Zeile steht bis
    // Task 25h in der Liste).
    let rechts = move || -> Element<'_, Message> {
        if crate::abschreiben::spiegel_aktiv(tab) && o.editor.is_none() {
            container(crate::spiegelseite::ansicht(tab, o))
                .style(stil::foto_feld)
                .clip(true)
                .into()
        } else {
            crate::abschrift::ansicht(tab, o, skalierung)
        }
    };
    let inhalt = if o.ohne_foto() {
        row![responsive(move |platz| {
            column![
                crate::ohne_foto::quellenzeile(tab, o, platz.width),
                container(rechts()).width(Length::Fill).height(Length::Fill),
            ]
            .spacing(RAND)
            .into()
        })]
    } else {
        let promille = foto_promille(tab);
        let abschrift = container(rechts())
            .width(Length::FillPortion(1000 - promille))
            .height(Length::Fill);
        let teiler = griff(
            TEILER,
            TEILER_BREITE,
            Message::TeilerGreifen,
            tr!(
                "Ziehen: mehr Platz für Foto oder Abschrift",
                "Drag: more room for photo or transcription"
            ),
        );
        row![foto_flaeche(tab, o, skalierung), teiler, abschrift]
    };
    // Task 25o: die Fußleiste liegt als obere Schicht unter beiden (ein Klick darauf nimmt der
    // Spiegelseite den Fokus nicht).
    let links = stack![
        container(inhalt.height(Length::Fill))
            .padding(iced::Padding::new(RAND).bottom(RAND + crate::fussleiste::HOEHE)),
        column![
            space().height(Length::Fill),
            crate::fussleiste::ansicht(tab, o)
        ],
    ]
    .width(Length::Fill)
    .height(Length::Fill);
    // Task 27: der Inspektor rechts (in Prüfen immer, in Abschreiben mit Ansicht › Inspektor).
    let inspektor: Element<'_, Message> = if crate::inspektor::sichtbar(tab) {
        // Der Griff liegt auf dem Rand der Karte und nimmt keinen Platz weg.
        let griff = griff(
            crate::inspektor::GRIFF,
            8.0,
            Message::SpalteGreifen,
            tr!(
                "Ziehen: rechte Spalte breiter oder schmaler",
                "Drag: make the right column wider or narrower"
            ),
        );
        container(stack![crate::inspektor::ansicht(tab, o), griff])
            .padding(
                iced::Padding::ZERO
                    .top(RAND)
                    .bottom(RAND)
                    .right(INSPEKTOR_ABSTAND),
            )
            .into()
    } else {
        space().into()
    };
    row![links, inspektor].height(Length::Fill).into()
}

fn foto_promille(tab: &ProjektTab) -> u16 {
    (tab.foto_anteil * 1000.0).round() as u16
}

/// Das Foto mit seinen Markierungen, Meldungen und Werkzeugen.
fn foto_flaeche<'a>(
    tab: &'a ProjektTab,
    o: &'a OffeneSeite,
    skalierung: f32,
) -> Element<'a, Message> {
    // Zwei Canvas übereinander: Ein Stack zeichnet jede weitere Schicht in eine eigene
    // Ebene, so liegen die Markierungen über dem Foto (siehe `foto::FotoGrund`).
    let mut ebenen: Vec<Element<'_, Message>> = vec![
        canvas(FotoGrund(o))
            .width(Length::Fill)
            .height(Length::Fill)
            .into(),
        canvas(FotoUnterlage(o))
            .width(Length::Fill)
            .height(Length::Fill)
            .into(),
        canvas(
            Foto::neu(o, &tab.zusaetze, &tab.projekt, tab.workspace)
                .skaliert(skalierung)
                .mit_lage(tab.lage)
                .mit_felder(tab.felder),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .into(),
    ];
    if o.bild.is_none() {
        let innen: Element<'_, Message> = match &o.bildfehler {
            Some(f) => container(t(f.as_str()).color(stil::FEHLER_TEXT))
                .padding([10, 14])
                .max_width(460)
                .style(stil::meldung(true))
                .into(),
            None => t(tr!("Foto wird geladen …", "Loading photo …"))
                .color(stil::LINIE)
                .into(),
        };
        ebenen.push(center(innen).into());
    }
    // Task 25d: Leiste der Erkennung (Vorschau) bzw. Knopf des Werkzeugs „Felder“ oben.
    // Darüber die Warnung zu einem ungeprüften Foto (R102).
    let warnung = o
        .foto_ungeprueft
        .as_deref()
        .map(|grund| crate::felder_werkzeug::ungeprueft_warnung(tab.id, grund));
    let leiste = crate::layout_vorschau::leiste(tab, o);
    if warnung.is_some() || leiste.is_some() {
        ebenen.push(
            container(
                iced::widget::Column::new()
                    .spacing(8)
                    .push(warnung)
                    .push(leiste),
            )
            .padding(12)
            .into(),
        );
    }
    if let Some(menue) = crate::felder_werkzeug::kontextmenue(tab, o) {
        ebenen.push(menue);
    }
    container(stack(ebenen))
        .style(stil::foto_feld)
        .width(Length::FillPortion(foto_promille(tab)))
        .height(Length::Fill)
        .clip(true)
        .into()
}

/// Mitte der Fuge zwischen Foto und Abschrift, wenn beide (samt Rändern) `breite` Punkte
/// breit sind; darunter steht das Blättern.
pub fn fuge_x(breite: f32, anteil: f32) -> f32 {
    let promille = (anteil * 1000.0).round();
    let nutzbar = (breite - 2.0 * RAND - TEILER_BREITE).max(0.0);
    RAND + nutzbar * promille / 1000.0 + TEILER_BREITE / 2.0
}

/// Anteil des Fotos, wenn der Zeiger beim Ziehen des Trenners bei `x` im Fenster der
/// Breite `fenster` steht: zwischen [`FOTO_ANTEIL_MIN`] und [`FOTO_ANTEIL_MAX`]; bei
/// unsinnigen Werten [`FOTO_ANTEIL`].
pub fn teiler_anteil(x: f32, fenster: f32) -> f32 {
    let nutzbar = fenster - 2.0 * RAND - TEILER_BREITE;
    let a = (x - RAND) / nutzbar;
    if nutzbar <= 0.0 || !a.is_finite() {
        return FOTO_ANTEIL;
    }
    a.clamp(FOTO_ANTEIL_MIN, FOTO_ANTEIL_MAX)
}

/// Gemerkter Anteil (Promille, `ProjektAnsicht::foto_promille`) in den Grenzen.
pub fn teiler_anteil_aus(promille: u16) -> f32 {
    (f32::from(promille) / 1000.0).clamp(FOTO_ANTEIL_MIN, FOTO_ANTEIL_MAX)
}

/// Ein senkrechter Griff zum Ziehen (Ziehen und Loslassen meldet das Abo der App), etwa der
/// Trenner zwischen Foto und Abschrift. Das Foto behält dabei seine Ansicht; eingepasst wird
/// nur auf Wunsch.
fn griff<'a>(
    id: iced::widget::Id,
    breite: f32,
    greifen: Message,
    tipp: &'static str,
) -> Element<'a, Message> {
    let griff = container(
        container(space())
            .width(2)
            .height(36)
            .style(|_| container::Style {
                background: Some(stil::LINIE.into()),
                border: iced::Border {
                    radius: 1.0.into(),
                    ..iced::Border::default()
                },
                ..container::Style::default()
            }),
    )
    .width(breite)
    .height(Length::Fill)
    .center_x(breite)
    .center_y(Length::Fill);
    container(hinweis(
        mouse_area(griff)
            .on_press(greifen)
            .interaction(iced::mouse::Interaction::ResizingHorizontally),
        tipp,
    ))
    .id(id)
    .into()
}

/// Ohne offene Seite: „Seite wird geladen …“ oder der Weg zur Seitenübersicht.
fn keine_seite(tab: &ProjektTab) -> Element<'_, Message> {
    let inhalt: Element<'_, Message> = if tab.oeffnet.is_some() {
        t(tr!("Seite wird geladen …", "Loading page …"))
            .style(stil::text2)
            .into()
    } else {
        column![
            symbol(tab.workspace.pfad(), 40.0, stil::LINIE),
            halbfett(tr!("Keine Seite offen", "No page open"), 16),
            button(t(tr!("Seiten", "Pages")))
                .padding([7, 16])
                .style(stil::knopf)
                .on_press(Message::WorkspaceWaehlen(Workspace::Seiten)),
        ]
        .spacing(12)
        .align_x(Alignment::Center)
        .into()
    };
    center(inhalt).into()
}
