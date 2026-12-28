//! „Felder und Zeilen aus dem Foto …“ (Task 25d, Entwurf „Spiegelseite und Textfelder“,
//! Abschnitt „Felder aus dem Foto“): die Erkennung aus dem Kern
//! ([`lesepult_kern::layout`]) mit **Vorschau** über dem Foto.
//!
//! * Menü Bearbeiten › „Felder und Zeilen aus dem Foto …“ und der Knopf „Aus dem Foto
//!   erkennen …“ im Band schicken [`VorschauNachricht::Erkennen`]. Die Erkennung (Arbeitskopie lesen,
//!   anlegen falls sie fehlt, `layout`) läuft nie im Oberflächen-Thread, sondern über
//!   [`crate::task::blockierend_ergebnis`] mit der Frist des Projekts; das Ergebnis kommt als
//!   [`VorschauNachricht::Erkannt`] zurück. Die Erkennung selbst ist austauschbar
//!   ([`Erkenner`], im Projekt-Tab), damit Tests eine hängende oder fehlerhafte nachspielen.
//! * Die Vorschau lebt nur in der App ([`crate::pruefen::OffeneSeite::felder_vorschau`]); die
//!   Seite bleibt unberührt bis „Übernehmen“. Gezeichnet werden die Blöcke als Rahmen
//!   (`BLAU`), die vorgeschlagenen Zeilen gestrichelt und die Zeilen „ohne Lage“
//!   (`BERNSTEIN`, ohne Vorschlag – sie behalten Text und alte Lage).
//! * „Übernehmen“ wendet [`anwenden`] auf die Seite an, wie sie dann ist: Hat sie sich seit
//!   der Erkennung geändert (andere Revision oder anderer Stand), wird vorher neu
//!   zugeordnet. Ein Rückgängig-Schritt über den zentralen Weg, Sperre R56 wie überall.
//!   **Kein Text geht verloren** (siehe `anwenden`).

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use iced::widget::canvas::{Frame, LineDash, Path, Stroke};
use iced::widget::{button, container, row};
use iced::{Alignment, Color, Element, Point, Size, Task};
use lesepult_kern::bilder;
use lesepult_kern::datei::{FristFehler, mit_frist_ergebnis};
use lesepult_kern::felder::zuschnitt;
use lesepult_kern::layout::{
    Layout, Paar, Zuordnung, anwenden, layout, layout_im_zuschnitt, zuordnen_seite,
};
use lesepult_kern::ort::Projekt;
use lesepult_kern::seite::Seite;
use lesepult_kern::zeilen_bearbeiten::zeilenhoehe;

use crate::app::{App, Message};
use crate::felder_werkzeug::{FOLGENDE_TEXT, FeldNachricht, lage_sperrgrund, werkzeuge_aus};
use crate::kopplung::Quelle;
use crate::projekt::ProjektTab;
use crate::pruefen::OffeneSeite;
use crate::rahmen;
use crate::task::blockierend_ergebnis;
use crate::zeilenlage::{KASTEN_HOEHE, zeilenkasten};
use gestalt::{hinweis, info, stil, t};

/// Längste Seite des Bildes, auf dem erkannt wird (wie die Arbeitskopie, ort.py:288).
pub const ERKENNUNG_SEITE: u32 = 1800;

/// Text des Menüeintrags (im Band kürzer, `felder_werkzeug::ERKENNEN_KURZ`).
pub const ERKENNEN_TEXT: sprache::Wort = sprache::Wort::neu(
    "Felder und Zeilen aus dem Foto …",
    "Regions and lines from the photo …",
);

/// Tooltip an der Zählung der Vorschau.
pub const KEIN_TEXT_VERLOREN: sprache::Wort = sprache::Wort::neu(
    "Kein Text geht verloren: Jede Zeile behält ihren Text. Zeilen ohne Vorschlag behalten auch ihre alte Lage und sind „ohne Lage“ markiert; neue Vorschläge werden leere Zeilen. Übernehmen ist ein Rückgängig-Schritt.",
    "No text is lost: every line keeps its text. Lines without a suggestion also keep their old position and are marked “no position”; new suggestions become empty lines. Applying is a single undo step.",
);

/// Meldung, wenn im Foto keine Schrift gefunden wurde.
pub const KEINE_SCHRIFT: sprache::Wort = sprache::Wort::neu(
    "Im Foto wurde keine Schrift gefunden – nichts zu übernehmen.",
    "No writing was found in the photo – nothing to apply.",
);

/// Die Erkennung: Projekt und Seite → Blöcke mit Zeilen. Läuft im Hintergrund.
pub type Erkenner = Arc<dyn Fn(&Projekt, &Seite) -> Result<Layout, String> + Send + Sync>;

/// Die Erkennung der App ([`erkennen`]).
pub fn standard_erkenner() -> Erkenner {
    Arc::new(erkennen)
}

/// Arbeitskopie der Seite lesen (fehlt sie, erst anlegen), als Graustufenbild höchstens
/// [`ERKENNUNG_SEITE`] Pixel, darauf [`layout`] mit `doppelseiten` des Projekts (R66) – hat
/// die Seite einen `zuschnitt` (Task 25m, Ruling R86), nur darin ([`layout_im_zuschnitt`]).
/// Liest Dateien und rechnet: nur außerhalb des Oberflächen-Threads aufrufen.
pub fn erkennen(p: &Projekt, s: &Seite) -> Result<Layout, String> {
    let pfad = bilder::arbeitskopie_pfad(p, s).ok_or_else(|| bilder::keine_kopie(s))?;
    if !pfad.is_file() {
        bilder::arbeitskopie_anlegen(p, s)?;
    }
    // Task 25n: die Kopie passend zur Drehung der Seite, gelesen unter ihrer Sperre
    let bild = bilder::arbeitskopie_lesen(p, s, |pfad| {
        bilder::bild_laden_hoechstens(pfad, ERKENNUNG_SEITE)
    })?;
    let grau = image::DynamicImage::ImageRgba8(bild).into_luma8();
    Ok(match zuschnitt(s) {
        Some(z) => layout_im_zuschnitt(&grau, z, p.doppelseiten),
        None => layout(&grau, p.doppelseiten),
    })
}

/// Nachrichten der Erkennung mit Vorschau.
#[derive(Debug, Clone)]
pub enum VorschauNachricht {
    /// Menü Bearbeiten › „Felder und Zeilen aus dem Foto …“, Knopf im Band.
    Erkennen,
    /// Ergebnis der Erkennung `nr` für die Seite `rel` im Tab `tab`.
    Erkannt {
        tab: u64,
        rel: String,
        nr: u64,
        ergebnis: Result<Layout, String>,
    },
    /// „Übernehmen“ in der Leiste der Vorschau.
    Uebernehmen,
    /// „Abbrechen“ (auch Esc): Vorschau bzw. laufende Erkennung verwerfen.
    Abbrechen,
}

/// Die Vorschau einer Erkennung (nur in der App, nie in der Seite).
#[derive(Debug, Clone)]
pub struct Vorschau {
    pub layout: Layout,
    pub zuordnung: Zuordnung,
    /// Zuordnung der Zeilen der Seite zu den Vorschlägen (für die Seite bei
    /// `revision`/`stand`).
    pub paare: Vec<Paar>,
    pub revision: u64,
    pub stand: Option<String>,
}

impl Vorschau {
    /// Vorschau für die Seite, wie sie jetzt ist.
    pub fn neu(o: &OffeneSeite, layout: Layout) -> Vorschau {
        let (zuordnung, paare) = zuordnen_seite(&o.seite, &layout);
        Vorschau {
            layout,
            zuordnung,
            paare,
            revision: o.revision,
            stand: o.stand.clone(),
        }
    }

    /// Zahl der Felder (Blöcke).
    pub fn felder(&self) -> usize {
        self.layout.bloecke.len()
    }

    /// Zahl der vorgeschlagenen Zeilen.
    pub fn zeilen(&self) -> usize {
        self.layout.bloecke.iter().map(|b| b.zeilen.len()).sum()
    }

    /// Zeilen der Seite ohne Vorschlag (behalten Text und alte Lage: „ohne Lage“).
    pub fn ohne_lage(&self) -> Vec<usize> {
        self.paare
            .iter()
            .filter_map(|(z, v)| z.filter(|_| v.is_none()))
            .collect()
    }

    /// Mittlerer Zeilenabstand der Vorschläge (Median), sonst `ersatz`.
    fn abstand(&self, ersatz: f64) -> f64 {
        let mut d: Vec<f64> = self
            .layout
            .bloecke
            .iter()
            .flat_map(|b| b.zeilen.windows(2).map(|p| p[1].y - p[0].y))
            .filter(|d| *d > 0.004)
            .collect();
        d.sort_by(f64::total_cmp);
        d.get(d.len() / 2).copied().unwrap_or(ersatz)
    }
}

/// „n Felder · m Zeilen · k ohne Lage“ (Einzahl bei 1).
pub fn zaehlung(v: &Vorschau) -> String {
    let (n, m, k) = (v.felder(), v.zeilen(), v.ohne_lage().len());
    trf!(
        "{n} {} · {m} {} · {k} ohne Lage",
        "{n} {} · {m} {} · {k} without position",
        if n == 1 {
            tr!("Feld", "region")
        } else {
            tr!("Felder", "regions")
        },
        if m == 1 {
            tr!("Zeile", "line")
        } else {
            tr!("Zeilen", "lines")
        },
    )
}

/// Text, wenn die Erkennung nicht zurückkommt: Frist (Speicherort hängt) oder Absturz.
pub fn frist_text(fehler: FristFehler, frist: std::time::Duration) -> String {
    match fehler {
        FristFehler::Abgelaufen => trf!(
            "Die Erkennung kam nicht zurück (nach {} s) – der Speicherort antwortet nicht.",
            "The detection did not return (after {} s) – the storage location is not responding.",
            frist.as_secs()
        ),
        FristFehler::Abgestuerzt => tr!(
            "Die Erkennung der Felder ist abgestürzt.",
            "Detecting the regions crashed."
        )
        .into(),
    }
}

/// Nummern der Erkennungen (ein spätes Ergebnis einer abgebrochenen gilt nicht).
static ERKENNUNG: AtomicU64 = AtomicU64::new(1);

impl App {
    /// Nachrichten dieses Moduls (siehe Moduldoku).
    pub(crate) fn vorschau_nachricht(&mut self, m: VorschauNachricht) -> Task<Message> {
        // R102: nie Lagen aus einem ungeprüften Foto
        if matches!(
            m,
            VorschauNachricht::Erkennen | VorschauNachricht::Uebernehmen
        ) && !self.lage_frei()
        {
            return Task::none();
        }
        match m {
            VorschauNachricht::Erkennen => self.erkennen_starten(),
            VorschauNachricht::Erkannt {
                tab,
                rel,
                nr,
                ergebnis,
            } => {
                self.erkannt(tab, &rel, nr, ergebnis);
                Task::none()
            }
            VorschauNachricht::Uebernehmen => self.vorschau_uebernehmen(),
            VorschauNachricht::Abbrechen => {
                self.vorschau_abbrechen();
                Task::none()
            }
        }
    }

    /// Verwirft Vorschau und laufende Erkennung der offenen Seite; `true`, wenn es eine
    /// gab (Esc).
    pub(crate) fn vorschau_abbrechen(&mut self) -> bool {
        let Some(o) = self.projekt_mut().and_then(|t| t.offen.as_mut()) else {
            return false;
        };
        let war = o.felder_vorschau.is_some() || o.erkennung.is_some();
        o.felder_vorschau = None;
        o.erkennung = None;
        war
    }

    fn erkennen_starten(&mut self) -> Task<Message> {
        if self.navigierbar().is_none() || self.laedt_sperrt() {
            return Task::none();
        }
        let Some(t) = self.projekt_mut() else {
            return Task::none();
        };
        let (tab, frist, erkenner, projekt) =
            (t.id, t.frist, t.erkenner.clone(), t.projekt.clone());
        let Some(o) = t.offen.as_mut() else {
            return Task::none();
        };
        if o.erkennung.is_some() {
            return Task::none();
        }
        let nr = ERKENNUNG.fetch_add(1, Ordering::SeqCst);
        // Task 25o: ein Werkzeug löst das andere ab
        werkzeuge_aus(o);
        o.erkennung = Some(nr);
        let (seite, rel) = (o.seite.clone(), o.rel.clone());
        Task::perform(
            blockierend_ergebnis(move || {
                mit_frist_ergebnis(frist, move || erkenner(&projekt, &seite))
                    .map_err(|f| frist_text(f, frist))?
            }),
            move |ergebnis| {
                Message::Vorschau(VorschauNachricht::Erkannt {
                    tab,
                    rel: rel.clone(),
                    nr,
                    ergebnis,
                })
            },
        )
    }

    fn erkannt(&mut self, tab: u64, rel: &str, nr: u64, ergebnis: Result<Layout, String>) {
        let Some(o) = self
            .tab_mit_id(tab)
            .and_then(|t| t.offen.as_mut())
            .filter(|o| o.rel == rel && o.erkennung == Some(nr))
        else {
            return; // abgebrochen, andere Seite oder veraltet
        };
        o.erkennung = None;
        if let Err(e) = ergebnis {
            // F-I4: ein Fehler mit Aktion.
            self.melden(
                trf!("Felder nicht erkannt: {e}", "Regions not detected: {e}"),
                true,
                Some((
                    tr!("Erneut versuchen", "Try again"),
                    Message::Vorschau(VorschauNachricht::Erkennen),
                )),
            );
            return;
        }
        let meldung = match ergebnis {
            Err(_) => None,
            Ok(l) if l.bloecke.is_empty() => Some((KEINE_SCHRIFT.t().to_string(), false)),
            Ok(l) => {
                o.felder_vorschau = Some(Vorschau::neu(o, l));
                None
            }
        };
        if let Some((text, fehler)) = meldung {
            self.melden(text, fehler, None);
        }
    }

    fn vorschau_uebernehmen(&mut self) -> Task<Message> {
        if self
            .navigierbar()
            .is_none_or(|o| o.felder_vorschau.is_none())
        {
            return Task::none();
        }
        // Gesperrt: Meldung, die Vorschau bleibt.
        if !self.zeilen_bereit() {
            return Task::none();
        }
        let abschreiben = self
            .projekt()
            .is_some_and(|t| t.workspace == crate::app::Workspace::Abschreiben);
        let Some(o) = self.navigierbar() else {
            return Task::none();
        };
        let Some(v) = o.felder_vorschau.take() else {
            return Task::none();
        };
        let paare = if v.revision == o.revision && v.stand == o.stand {
            v.paare.clone()
        } else {
            zuordnen_seite(&o.seite, &v.layout).1
        };
        o.aendern_als(tr!("Felder aus dem Foto", "Regions from the photo"), |s| {
            anwenden(s, &v.layout, &paare)
        });
        o.feld_auswahl = None;
        o.zeile_waehlen(None);
        // Task 26: In Abschreiben steht die Schreibmarke gleich in der ersten Zeile (Enter
        // füllt dann die erkannten Zeilen der Reihe nach).
        if abschreiben {
            o.schreibmarke = None;
            crate::abschreiben::startmarke(o);
        }
        let text = trf!(
            "Übernommen: {}",
            "Applied: {}",
            zaehlung(&Vorschau { paare, ..v })
        );
        self.melden(text, false, None);
        self.ansicht_geaendert(Quelle::Auswahl)
    }
}

// ---------- Ansicht ----------

/// Leiste über dem Foto: während der Erkennung „Felder werden erkannt …“, mit Vorschau
/// „Übernehmen“ (primär), „Abbrechen“ und die Zählung (Tooltip: kein Text geht verloren);
/// beim Zuschnitt und beim Drehen deren Knöpfe. Gesperrt sind sie aus, der Tooltip nennt den
/// Grund.
pub fn leiste<'a>(tab: &'a ProjektTab, o: &'a OffeneSeite) -> Option<Element<'a, Message>> {
    // Alles hier schreibt Lagen aus dem Foto (R102)
    let grund = lage_sperrgrund(tab);
    let knopf = |text: &'static str, m: Option<VorschauNachricht>, haupt: bool| {
        button(t(text).size(13))
            .padding([6, 12])
            .style(if haupt {
                stil::knopf_primaer
            } else {
                stil::knopf
            })
            .on_press_maybe(m.map(Message::Vorschau))
    };
    let inhalt: Element<'a, Message> = if o.erkennung.is_some() {
        row![
            t(tr!("Felder werden erkannt …", "Detecting regions …")).size(13),
            knopf(
                tr!("Abbrechen", "Cancel"),
                Some(VorschauNachricht::Abbrechen),
                false
            ),
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .into()
    } else if let Some(v) = &o.felder_vorschau {
        let uebernehmen = hinweis(
            knopf(
                tr!("Übernehmen", "Apply"),
                grund.is_none().then_some(VorschauNachricht::Uebernehmen),
                true,
            ),
            grund.unwrap_or(tr!(
                "Felder und Zeilen in die Seite übernehmen",
                "Apply regions and lines to the page"
            )),
        );
        row![
            uebernehmen,
            knopf(
                tr!("Abbrechen", "Cancel"),
                Some(VorschauNachricht::Abbrechen),
                false
            ),
            t(zaehlung(v)).size(13),
            info(KEIN_TEXT_VERLOREN.t()),
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .into()
    } else if o.zuschnitt_entwurf.is_some() {
        // Task 25m: Zuschnitt in Arbeit
        let feld = |text: &'static str, m: Option<FeldNachricht>, haupt: bool| {
            button(t(text).size(13))
                .padding([6, 12])
                .style(if haupt {
                    stil::knopf_primaer
                } else {
                    stil::knopf
                })
                .on_press_maybe(m.map(Message::Feld))
        };
        let frei = grund.is_none();
        row![
            hinweis(
                feld(
                    tr!("Übernehmen", "Apply"),
                    frei.then_some(FeldNachricht::ZuschnittUebernehmen),
                    true
                ),
                grund.unwrap_or(tr!("Den Zuschnitt für diese Seite speichern (ein Rückgängig-Schritt)", "Save the crop for this page (a single undo step)")),
            ),
            hinweis(
                feld(
                    FOLGENDE_TEXT.t(),
                    frei.then_some(FeldNachricht::ZuschnittFolgende),
                    false
                ),
                grund.unwrap_or(tr!("Auch auf allen folgenden Seiten dieses Ordners, die noch keinen Zuschnitt haben", "Also on all following pages of this folder that have no crop yet")),
            ),
            feld(tr!("Abbrechen", "Cancel"), Some(FeldNachricht::ZuschnittAbbrechen), false),
            info(tr!("Nur im Zuschnitt werden Felder und Zeilen erkannt; außerhalb (Unterlage, Nachbarseite, Finger) nichts. Der Zuschnitt gehört zur Seite und wird mit ihr gespeichert.", "Regions and lines are detected only inside the crop; nothing outside it (table, neighbouring page, fingers). The crop belongs to the page and is saved with it.")),
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .into()
    } else if o.drehen_offen {
        // Task 25n: „Foto drehen …“
        let frei = grund.is_none();
        let feld = |text: &'static str, m: FeldNachricht, haupt: bool| {
            button(t(text).size(13))
                .padding([6, 12])
                .style(if haupt {
                    stil::knopf_primaer
                } else {
                    stil::knopf
                })
                .on_press_maybe(frei.then_some(Message::Feld(m)))
        };
        let gesperrt = |tipp: &'static str| grund.unwrap_or(tipp);
        row![
            hinweis(
                feld("↻ 90°", FeldNachricht::Drehen(90), false),
                gesperrt(tr!("Foto um 90° im Uhrzeigersinn drehen – Felder und Zeilen drehen mit (ein Rückgängig-Schritt)", "Rotate photo 90° clockwise – regions and lines rotate with it (a single undo step)")),
            ),
            hinweis(
                feld("180°", FeldNachricht::Drehen(180), false),
                gesperrt(tr!("Foto auf den Kopf stellen – Felder und Zeilen drehen mit (ein Rückgängig-Schritt)", "Turn photo upside down – regions and lines rotate with it (a single undo step)")),
            ),
            hinweis(
                feld("↺ 90°", FeldNachricht::Drehen(270), false),
                gesperrt(tr!("Foto um 90° gegen den Uhrzeigersinn drehen – Felder und Zeilen drehen mit (ein Rückgängig-Schritt)", "Rotate photo 90° counter-clockwise – regions and lines rotate with it (a single undo step)")),
            ),
            hinweis(
                feld(FOLGENDE_TEXT.t(), FeldNachricht::DrehenFolgende, false),
                gesperrt(tr!("Alle folgenden Seiten dieses Ordners genauso drehen wie diese (ihre Felder und Zeilen drehen mit)", "Rotate all following pages of this folder like this one (their regions and lines rotate with them)")),
            ),
            button(t(tr!("Fertig", "Done")).size(13))
                .padding([6, 12])
                .style(stil::knopf_primaer)
                .on_press(Message::Feld(FeldNachricht::DrehenZeigen)),
            info(tr!("Die Drehung gehört zur Seite und wird mit ihr gespeichert; das Foto wird dafür aus dem Originalfoto neu angelegt, die Erkennung, die Kopplung und der Export folgen ihr.", "The rotation belongs to the page and is saved with it; the photo is created anew from the original for this, and detection, linking and export follow it.")),
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .into()
    } else {
        return None;
    };
    Some(
        container(inhalt)
            .padding([6, 10])
            .style(stil::foto_schild)
            .into(),
    )
}

/// Zeichnet die Vorschau über dem Foto: Blöcke als Rahmen `BLAU`, vorgeschlagene Zeilen
/// gestrichelt, Zeilen „ohne Lage“ `BERNSTEIN`. `pt` rechnet Bruchteile in Feldpunkte.
pub fn zeichnen(frame: &mut Frame, o: &OffeneSeite, pt: &impl Fn(f64, f64) -> Point) {
    let Some(v) = &o.felder_vorschau else {
        return;
    };
    let halb = KASTEN_HOEHE * v.abstand(zeilenhoehe(&o.seite)) / 2.0;
    let gestrichelt = Stroke {
        line_dash: LineDash {
            segments: &[5.0, 3.0],
            offset: 0,
        },
        ..Stroke::default()
            .with_color(Color {
                a: 0.85,
                ..stil::BLAU
            })
            .with_width(1.5)
    };
    for b in &v.layout.bloecke {
        rahmen::zeichnen(frame, b.kasten, pt, stil::BLAU, false);
        for z in &b.zeilen {
            let (lo, ru) = (pt(z.x0, z.y - halb), pt(z.x1, z.y + halb));
            frame.stroke(
                &Path::rectangle(lo, Size::new(ru.x - lo.x, ru.y - lo.y)),
                gestrichelt,
            );
        }
    }
    for i in v.ohne_lage() {
        let Some(k) = zeilenkasten(&o.seite, i) else {
            continue;
        };
        let (lo, ru) = (pt(k[0], k[1]), pt(k[2], k[3]));
        let r = Path::rectangle(lo, Size::new(ru.x - lo.x, ru.y - lo.y));
        frame.fill(
            &r,
            Color {
                a: 0.35,
                ..stil::BERNSTEIN_GRUND
            },
        );
        frame.stroke(
            &r,
            Stroke::default()
                .with_color(stil::BERNSTEIN)
                .with_width(2.0),
        );
    }
}
