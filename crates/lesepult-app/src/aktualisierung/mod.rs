//! Automatische Aktualisierung (Entwurf `2026-12-25-aktualisierung-design.md`): beim Start
//! höchstens einmal am Tag nachsehen, ob es im öffentlichen Repository eine neuere Fassung
//! gibt ([`quelle`]), sie auf Klick laden, und wenn alles gespeichert ist, einbauen und neu
//! starten ([`einbau`]).
//!
//! Von selbst erscheint nur der Knopf in der Titelzeile. Der Einbau hängt am gewöhnlichen
//! Schließen: Bricht der Nutzer es ab, ist auch er abgesagt ([`App::einbau_absagen`]).

pub mod einbau;
pub mod quelle;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use iced::futures::channel::mpsc;
use iced::widget::{Column, button, progress_bar};
use iced::{Element, Task};
use lesepult_kern::einstellungen::Fassung;
use lesepult_kern::netz;

use crate::app::{App, Dialog, Message, Schliessen};
use crate::task::blockierend_ergebnis;
use einbau::{Einbau, Ort};
use gestalt::{halbfett, stil, t};

/// Die laufende Fassung.
pub const EIGENE: &str = env!("CARGO_PKG_VERSION");

const FEHLT_FUER_SYSTEM: sprache::Wort = sprache::Wort::neu(
    "Für diesen Rechner gibt es keine fertige Fassung zum Laden.",
    "There is no ready-made version to download for this computer.",
);

#[derive(Debug, Clone)]
pub enum AktualisierungNachricht {
    /// Hilfe › „Nach neuer Fassung suchen“.
    Suchen,
    /// Antwort; `wunsch`: Der Nutzer hat danach gefragt.
    Gefunden {
        wunsch: bool,
        ergebnis: Result<Option<Fassung>, String>,
    },
    /// Knopf in der Titelzeile.
    Zeigen,
    Spaeter,
    /// „Jetzt aktualisieren“, „Noch einmal versuchen“, „Jetzt neu starten“.
    Jetzt,
    /// Geladene Bytes.
    Fortschritt(u64),
    Abbrechen,
    Bereit(Result<Einbau, String>),
    /// Seite des Releases im Browser.
    Seite,
    SeiteOffen(Result<(), String>),
    /// Schalter in den Einstellungen.
    SuchenBeimStart(bool),
    /// Beim Start: Vorher sollte diese Fassung eingebaut werden.
    Neugestartet(Option<String>),
}

impl AktualisierungNachricht {
    /// Kommt aus dem Hintergrund, nicht vom Nutzer.
    pub(crate) fn hintergrund(&self) -> bool {
        use AktualisierungNachricht as N;
        matches!(
            self,
            N::Gefunden { .. }
                | N::Fortschritt(_)
                | N::Bereit(_)
                | N::SeiteOffen(_)
                | N::Neugestartet(_)
        )
    }
}

#[derive(Debug, Clone, Default)]
pub enum Phase {
    #[default]
    Ruhe,
    Laedt {
        bytes: u64,
        abbrechen: Arc<AtomicBool>,
    },
    Fehler(String),
    /// Hier geht es grundsätzlich nicht (etwa aus dem Abbild gestartet).
    Unmoeglich(String),
    /// Geladen und geprüft; es fehlt nur der Neustart.
    Bereit(Einbau),
}

#[derive(Debug, Default)]
pub struct Zustand {
    pub phase: Phase,
    /// Nur die echte App sieht beim Start nach, nie ein Test.
    pub(crate) beim_start: bool,
    /// Prüft vor dem Dialog, ob es hier geht; nur in der echten App gesetzt.
    pub ort: Option<fn() -> Result<Ort, String>>,
    /// Beim Schließen, das gerade läuft, einbauen.
    beim_schliessen: Option<Einbau>,
}

fn nachricht(n: AktualisierungNachricht) -> Message {
    Message::Aktualisierung(n)
}

/// Die neuere Fassung, die die Titelzeile anbietet.
pub fn angebot(app: &App) -> Option<&Fassung> {
    let a = &app.einstellungen.aktualisierung;
    let laeuft = matches!(
        app.aktualisierung.phase,
        Phase::Laedt { .. } | Phase::Bereit(_)
    );
    neue_fassung(app).filter(|_| laeuft || a.spaeter.as_deref() != Some(&app.uhr.heute()))
}

fn neue_fassung(app: &App) -> Option<&Fassung> {
    let f = app.einstellungen.aktualisierung.gefunden.as_ref()?;
    (quelle::neuer(&f.version, EIGENE) && quelle::gueltig(f)).then_some(f)
}

/// Ist beim Start nachzusehen?
pub fn faellig(app: &App) -> bool {
    let a = &app.einstellungen.aktualisierung;
    a.suchen
        && app.einstellungen_fehler.is_none()
        && quelle::DATEI.is_some()
        && a.gesucht.as_deref() != Some(&app.uhr.heute())
}

fn suchen(wunsch: bool, datei: &'static str) -> Task<Message> {
    Task::perform(
        blockierend_ergebnis(move || {
            let antwort = netz::text(quelle::ADRESSE).map_err(|e| e.to_string())?;
            quelle::aus_antwort(&antwort, datei)
        }),
        move |ergebnis| nachricht(AktualisierungNachricht::Gefunden { wunsch, ergebnis }),
    )
}

impl App {
    /// Downloads und Merkzettel, neben den Arbeitskopien.
    fn aktualisierung_ablage(&self) -> PathBuf {
        self.arbeit_wurzel.with_file_name("aktualisierung")
    }

    /// Wenn die Einstellungen da sind (nur in der echten App).
    pub(crate) fn aktualisierung_beim_start(&mut self) -> Task<Message> {
        if !std::mem::take(&mut self.aktualisierung.beim_start) {
            return Task::none();
        }
        let ablage = self.aktualisierung_ablage();
        let vorher = Task::perform(
            blockierend_ergebnis(move || Ok::<_, String>(einbau::nach_neustart(&ablage))),
            |r| nachricht(AktualisierungNachricht::Neugestartet(r.ok().flatten())),
        );
        let suche = match quelle::DATEI {
            Some(datei) if faellig(self) => suchen(false, datei),
            _ => Task::none(),
        };
        Task::batch([vorher, suche])
    }

    /// Ein gewöhnliches Schließen baut nichts ein.
    pub(crate) fn einbau_absagen(&mut self) {
        self.aktualisierung.beim_schliessen = None;
    }

    /// Alles ist gespeichert, das Fenster schließt gleich: jetzt einbauen, falls gewünscht.
    /// `false`: Das ging nicht; Lesepult bleibt offen.
    pub(crate) fn einbauen_vor_dem_ende(&mut self) -> bool {
        // Ein laufender Download soll Lesepult nicht überleben. Der Faden hält die zweite Kopie
        // von `abbrechen` und sieht alle 250 ms danach.
        if let Phase::Laedt { abbrechen, .. } = &self.aktualisierung.phase {
            abbrechen.store(true, Ordering::Relaxed);
            for _ in 0..20 {
                if Arc::strong_count(abbrechen) == 1 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        let Some(e) = self.aktualisierung.beim_schliessen.take() else {
            return true;
        };
        match e.ausfuehren() {
            Ok(()) => true,
            Err(grund) => {
                self.aktualisierung.phase = Phase::Fehler(grund);
                self.dialog_einreihen(Dialog::Aktualisierung);
                false
            }
        }
    }

    fn neu_starten(&mut self, e: Einbau) -> Task<Message> {
        self.aktualisierungsdialog_zu();
        self.aktualisierung.phase = Phase::Bereit(e.clone());
        self.aktualisierung.beim_schliessen = Some(e);
        self.nach_speichern(Schliessen::Fenster)
    }

    fn aktualisierungsdialog_zeigen(&mut self) {
        if matches!(
            self.aktualisierung.phase,
            Phase::Ruhe | Phase::Unmoeglich(_)
        ) {
            self.aktualisierung.phase = match self.aktualisierung.ort.map(|ort| ort()) {
                Some(Err(grund)) => Phase::Unmoeglich(grund),
                _ => Phase::Ruhe,
            };
        }
        self.dialog_einreihen(Dialog::Aktualisierung);
    }

    /// Die Kopie neben der alten Fassung verschwindet; die geladene Datei bleibt.
    fn einbau_verwerfen(e: Einbau) -> Task<Message> {
        Task::future(crate::task::blockierend(move || e.verwerfen())).discard()
    }

    fn aktualisierungsdialog_zu(&mut self) {
        if self.dialog == Some(Dialog::Aktualisierung) {
            self.dialog = None;
        }
        self.dialoge_danach.retain(|d| *d != Dialog::Aktualisierung);
    }

    pub(crate) fn aktualisierung_nachricht(&mut self, n: AktualisierungNachricht) -> Task<Message> {
        use AktualisierungNachricht as N;
        match n {
            N::Suchen => match quelle::DATEI {
                Some(datei) => {
                    self.melden(
                        tr!(
                            "Suche nach einer neuen Fassung …",
                            "Checking for a new version …"
                        ),
                        false,
                        None,
                    );
                    return suchen(true, datei);
                }
                None => self.melden(
                    FEHLT_FUER_SYSTEM.t(),
                    false,
                    Some((
                        tr!("Zur Download-Seite", "Go to download page"),
                        nachricht(N::Seite),
                    )),
                ),
            },
            N::Gefunden {
                wunsch,
                ergebnis: Ok(f),
            } => {
                let heute = self.uhr.heute();
                let laeuft = matches!(
                    self.aktualisierung.phase,
                    Phase::Laedt { .. } | Phase::Bereit(_)
                );
                let a = &mut self.einstellungen.aktualisierung;
                a.gesucht = Some(heute);
                if !laeuft {
                    a.gefunden = f.filter(|f| quelle::neuer(&f.version, EIGENE));
                }
                if wunsch {
                    a.spaeter = None;
                    if neue_fassung(self).is_some() {
                        self.meldung = None;
                        self.aktualisierungsdialog_zeigen();
                    } else {
                        self.melden(
                            trf!(
                                "Lesepult ist aktuell ({EIGENE}).",
                                "Lesepult is up to date ({EIGENE})."
                            ),
                            false,
                            None,
                        );
                    }
                }
                return self.einstellungen_speichern();
            }
            // Beim Start still: Morgen (oder beim nächsten Start) geht es wieder.
            N::Gefunden { wunsch: false, .. } => {}
            N::Gefunden {
                ergebnis: Err(e), ..
            } => self.melden(
                trf!(
                    "Ob es eine neue Fassung gibt, lässt sich gerade nicht feststellen ({e}).",
                    "Cannot check for a new version right now ({e})."
                ),
                true,
                Some((
                    tr!("Zur Download-Seite", "Go to download page"),
                    nachricht(N::Seite),
                )),
            ),
            N::Zeigen => self.aktualisierungsdialog_zeigen(),
            N::Spaeter => {
                self.aktualisierungsdialog_zu();
                let vorher = std::mem::take(&mut self.aktualisierung.phase);
                self.einstellungen.aktualisierung.spaeter = Some(self.uhr.heute());
                let speichern = self.einstellungen_speichern();
                return match vorher {
                    Phase::Bereit(e) => Task::batch([Self::einbau_verwerfen(e), speichern]),
                    _ => speichern,
                };
            }
            N::Jetzt => return self.aktualisieren(),
            N::Fortschritt(b) => {
                if let Phase::Laedt { bytes, .. } = &mut self.aktualisierung.phase {
                    *bytes = b;
                }
            }
            N::Abbrechen => {
                if let Phase::Laedt { abbrechen, .. } = &self.aktualisierung.phase {
                    abbrechen.store(true, Ordering::Relaxed);
                }
                self.aktualisierungsdialog_zu();
            }
            N::Bereit(ergebnis) => {
                let abgebrochen = match &self.aktualisierung.phase {
                    Phase::Laedt { abbrechen, .. } => abbrechen.load(Ordering::Relaxed),
                    _ => true,
                };
                if abgebrochen {
                    self.aktualisierung.phase = Phase::Ruhe;
                    return ergebnis.map_or_else(|_| Task::none(), Self::einbau_verwerfen);
                }
                match ergebnis {
                    // Ist der Dialog zu, arbeitet der Nutzer weiter: nicht ungefragt schließen.
                    Ok(e) if self.dialog == Some(Dialog::Aktualisierung) => {
                        return self.neu_starten(e);
                    }
                    Ok(e) => self.aktualisierung.phase = Phase::Bereit(e),
                    Err(e) => self.aktualisierung.phase = Phase::Fehler(e),
                }
            }
            N::Seite => {
                let seite =
                    neue_fassung(self).map_or(quelle::SEITE.to_owned(), |f| f.seite.clone());
                return Task::perform(
                    blockierend_ergebnis(move || crate::app::ordner_zeigen(seite.as_ref())),
                    |r| nachricht(N::SeiteOffen(r)),
                );
            }
            N::SeiteOffen(Ok(())) => {}
            N::SeiteOffen(Err(e)) => self.melden(
                trf!(
                    "Der Browser öffnet sich nicht ({e}). Die Seite: {}",
                    "The browser does not open ({e}). The page: {}",
                    quelle::SEITE
                ),
                true,
                None,
            ),
            N::SuchenBeimStart(an) => {
                self.einstellungen.aktualisierung.suchen = an;
                return self.einstellungen_speichern();
            }
            N::Neugestartet(None) => {}
            N::Neugestartet(Some(v)) if v == EIGENE => {
                self.melden(
                    trf!(
                        "Lesepult ist jetzt auf dem neuesten Stand ({v}).",
                        "Lesepult is now up to date ({v})."
                    ),
                    false,
                    None,
                );
            }
            N::Neugestartet(Some(v)) => self.melden(
                trf!(
                    "Die Aktualisierung auf {v} hat nicht geklappt. Es läuft weiter {EIGENE}.",
                    "The update to {v} did not work. You are still running {EIGENE}."
                ),
                true,
                Some((
                    tr!("Zur Download-Seite", "Go to download page"),
                    nachricht(N::Seite),
                )),
            ),
        }
        Task::none()
    }

    fn aktualisieren(&mut self) -> Task<Message> {
        match &self.aktualisierung.phase {
            Phase::Laedt { .. } => return Task::none(),
            Phase::Bereit(e) => {
                let e = e.clone();
                return self.neu_starten(e);
            }
            Phase::Unmoeglich(_) => return Task::none(),
            Phase::Ruhe | Phase::Fehler(_) => {}
        }
        let Some(f) = neue_fassung(self).cloned() else {
            return Task::none();
        };
        let abbrechen = Arc::new(AtomicBool::new(false));
        self.aktualisierung.phase = Phase::Laedt {
            bytes: 0,
            abbrechen: abbrechen.clone(),
        };
        let ablage = self.aktualisierung_ablage();
        let (sender, strom) = mpsc::unbounded();
        Task::batch([
            Task::run(strom, |b| {
                nachricht(AktualisierungNachricht::Fortschritt(b))
            }),
            Task::perform(
                blockierend_ergebnis(move || {
                    let ort = einbau::ort()?;
                    einbau::vorbereiten(&ort, &f, &ablage, &abbrechen, &mut |b| {
                        let _ = sender.unbounded_send(b);
                    })
                }),
                |r| nachricht(AktualisierungNachricht::Bereit(r)),
            ),
        ])
    }
}

fn mb(bytes: u64) -> u64 {
    bytes.div_ceil(1_000_000)
}

/// Der Dialog nach dem Klick auf „Neue Fassung“.
pub fn dialog(app: &App) -> Element<'_, Message> {
    use AktualisierungNachricht as N;
    let knopf = |wort: &'static str, n: N, haupt: bool| -> Element<'_, Message> {
        button(t(wort))
            .padding([7, 14])
            .style(if haupt {
                stil::knopf_primaer
            } else {
                stil::knopf
            })
            .on_press(nachricht(n))
            .into()
    };
    let f = app.einstellungen.aktualisierung.gefunden.as_ref();
    let version = f.map_or("", |f| f.version.as_str());
    let groesse = f.map_or(1, |f| f.groesse.max(1));
    let kopf = Column::new()
        .spacing(10)
        .push(halbfett(
            trf!(
                "Lesepult {version} ist da",
                "Lesepult {version} is available"
            ),
            16,
        ))
        .push(t(trf!("Du hast {EIGENE}.", "You have {EIGENE}.")));
    let (inhalt, knoepfe) = match &app.aktualisierung.phase {
        Phase::Ruhe => (
            kopf.push(t(trf!(
                "Lesepult speichert, schließt sich kurz und startet neu. Dafür werden {} MB geladen.", "Lesepult saves, closes briefly and restarts. This downloads {} MB.",
                mb(groesse)
            ))),
            vec![
                knopf(tr!("Was ist neu?", "What’s new?"), N::Seite, false),
                knopf(tr!("Später", "Later"), N::Spaeter, false),
                knopf(tr!("Jetzt aktualisieren", "Update now"), N::Jetzt, true),
            ],
        ),
        Phase::Unmoeglich(grund) => (
            kopf.push(t(grund)).push(t(
                tr!("Du kannst die neue Fassung selbst von der Download-Seite laden.", "You can download the new version yourself from the download page."),
            )),
            vec![
                knopf(tr!("Später", "Later"), N::Spaeter, false),
                knopf(tr!("Zur Download-Seite", "Go to download page"), N::Seite, true),
            ],
        ),
        Phase::Laedt { bytes, .. } => (
            kopf.push(t(if *bytes >= groesse {
                tr!("Geladen, wird geprüft …", "Downloaded, checking …").to_owned()
            } else {
                trf!("{} von {} MB geladen", "{} of {} MB downloaded", bytes / 1_000_000, mb(groesse))
            }))
            .push(
                progress_bar(0.0..=groesse as f32, *bytes as f32)
                    .style(stil::fortschritt)
                    .girth(6),
            )
            .push(t(tr!("Danach speichert Lesepult und startet neu.", "Lesepult then saves and restarts."))),
            vec![knopf(tr!("Abbrechen", "Cancel"), N::Abbrechen, false)],
        ),
        Phase::Fehler(grund) => (
            kopf.push(t(trf!("Das hat nicht geklappt: {grund}", "That did not work: {grund}")))
                .push(t(
                    tr!("Deine Fassung ist unverändert. Du kannst die neue auch selbst von der Download-Seite laden.", "Your version is unchanged. You can also download the new one yourself from the download page."),
                )),
            vec![
                knopf(tr!("Später", "Later"), N::Spaeter, false),
                knopf(tr!("Noch einmal versuchen", "Try again"), N::Jetzt, false),
                knopf(tr!("Zur Download-Seite", "Go to download page"), N::Seite, true),
            ],
        ),
        Phase::Bereit(_) => (
            kopf.push(t(
                tr!("Die neue Fassung ist geladen. Lesepult speichert, schließt sich kurz und startet neu.", "The new version has been downloaded. Lesepult saves, closes briefly and restarts."),
            )),
            vec![
                knopf(tr!("Später", "Later"), N::Spaeter, false),
                knopf(tr!("Jetzt neu starten", "Restart now"), N::Jetzt, true),
            ],
        ),
    };
    gestalt::dialog(
        tr!("Neue Fassung", "New version"),
        None,
        inhalt.into(),
        knoepfe,
        480.0,
        Message::MenueSchliessen,
    )
}
