//! „Neues Projekt …“, „Neue Fotos einlesen“ und „Fotoordner wählen …“ (Entwurf
//! `docs/superpowers/specs/2026-12-24-neues-projekt-design.md`); die Arbeit macht
//! [`lesepult_kern::anlegen`].
//!
//! * **Lauf:** Einlesen, Packen und Auspacken ([`crate::weitergabe`]) laufen im Hintergrund,
//!   höchstens eins zugleich ([`App::lauf`]), mit Fortschritt und „Abbrechen“ im Dialog
//!   [`Dialog::Lauf`]. Danach steht ein [`Bericht`] da.
//! * **Fotoordner** merkt die App je Rechner in den Einstellungen, nie in `projekt.json`: Der
//!   Pfad ist auf jedem Rechner anders.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use gestalt::{hinweis, klein, stil, t};
use iced::futures::channel::mpsc;
use iced::widget::{
    Column, button, column, container, progress_bar, row, scrollable, space, text, text_input,
};
use iced::{Alignment, Element, Length, Task};
use lesepult_kern::anlegen::{self, Auftrag, Fotoliste, NeueSeite, ablage_vorschlag, einige};
use lesepult_kern::bilder;
use lesepult_kern::datei::mit_frist_ergebnis;
use lesepult_kern::layout::Doppelseiten;
use lesepult_kern::ort::{self, Muster, Projekt};
use lesepult_kern::seite::Seite;

use crate::app::{App, Dialog, Message, Tab, kanonisch};
use crate::ohne_foto::Angabe;
use crate::seiten::anzahl;
use crate::task::blockierend_ergebnis;

/// Meldung, wenn schon etwas läuft.
pub const LAEUFT_SCHON: sprache::Wort = sprache::Wort::neu(
    "Es läuft schon eine Arbeit – bitte erst abwarten oder abbrechen.",
    "Something is already running – please wait for it or cancel it first.",
);
/// Meldung nach der Wahl eines Fotoordners ohne passendes Foto.
pub const KEIN_FOTO_PASST: sprache::Wort = sprache::Wort::neu(
    "In diesem Ordner liegt keins der Fotos dieses Projekts. Der bisherige Fotoordner bleibt.",
    "None of this project’s photos are in this folder. The previous photo folder stays.",
);
/// Das Prüfen der Angaben (Ordner durchsehen) darf länger dauern als eine Datei.
pub(crate) const PRUEF_FRIST: Duration = Duration::from_secs(60);
/// So viele Seiten werden mit einem neuen Fotoordner verglichen.
const PROBEN: usize = 12;

/// Angaben im Dialog „Neues Projekt“.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NeuDialog {
    pub name: String,
    pub fotos: Option<PathBuf>,
    /// „Ohne Fotos anfangen“: Statt des Fotoordners zählt `erste_seite`.
    pub ohne_fotos: bool,
    pub erste_seite: NeueSeite,
    /// Ablage eines Projekts ohne Fotos, solange keine gewählt ist.
    pub standard: PathBuf,
    /// Ordner, in dem der Ordner der Abschriften liegen soll; ohne Wahl neben den Fotos.
    pub ablage: Option<PathBuf>,
    pub doppelseiten: Doppelseiten,
    pub fehler: Option<String>,
    /// Nummer der laufenden Prüfung der Angaben.
    pub prueft: Option<u64>,
}

impl NeuDialog {
    /// Ordner der Abschriften; `None`, solange Name oder Fotoordner fehlt.
    pub fn daten(&self) -> Option<PathBuf> {
        let neben = if self.ohne_fotos {
            self.standard.join("x")
        } else {
            self.fotos.clone()?
        };
        if self.name.trim().is_empty() {
            return None;
        }
        Some(match &self.ablage {
            Some(a) => ablage_vorschlag(&self.name, &a.join("x")),
            None => ablage_vorschlag(&self.name, &neben),
        })
    }
}

/// Die eine Arbeit im Hintergrund.
#[derive(Debug)]
pub struct Lauf {
    pub nr: u64,
    pub titel: String,
    /// Was gezählt wird („Fotos“).
    pub was: &'static str,
    pub stand: (usize, usize),
    pub abbrechen: Arc<AtomicBool>,
    /// Nach „Abbrechen“ weggeklickt: Der Speicherort hängt vielleicht, die App bleibt nutzbar.
    pub versteckt: bool,
}

/// Was nach einem Lauf dasteht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bericht {
    pub titel: String,
    pub saetze: Vec<String>,
    /// Einzelheiten zum Nachlesen (Fehler je Foto).
    pub einzeln: Vec<String>,
    /// Ordner für „Im Ordner zeigen“.
    pub ordner: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub enum NeuNachricht {
    /// „Neues Projekt …“
    Zeigen,
    Name(String),
    /// „Mit Fotos“ oder „Ohne Fotos anfangen“.
    OhneFotos(bool),
    /// Angabe zur ersten Seite eines Projekts ohne Fotos.
    ErsteSeite(Angabe, String),
    FotosWaehlen,
    FotosGewaehlt(Option<PathBuf>),
    AblageWaehlen,
    AblageGewaehlt(Option<PathBuf>),
    Doppelseiten(Doppelseiten),
    Anlegen,
    Geprueft(u64, Result<Box<(Auftrag, Fotoliste)>, String>),
    /// Datenordner (kanonisch), Fotoordner (`None`: ohne Fotos angefangen), Ergebnis.
    Angelegt(PathBuf, Option<PathBuf>, Result<anlegen::Bericht, String>),
    /// „Neue Fotos einlesen“ im aktiven Projekt.
    Einlesen,
    Eingelesen(u64, Result<anlegen::Bericht, String>),
    SeitenGefunden(u64, Result<Vec<(String, PathBuf)>, String>),
    /// „Fotoordner wählen …“ für das aktive Projekt.
    OrdnerWaehlen,
    OrdnerGewaehlt(u64, Option<PathBuf>),
    /// Tab, Nummer der Prüfung, der Ordner, unter dem die Fotos wirklich liegen, mit der Zahl
    /// der gefundenen und der gesuchten Fotos; `None`: keins gefunden.
    OrdnerGeprueft(u64, u64, Result<Option<(PathBuf, usize, usize)>, String>),
    Fortschritt(u64, usize, usize),
    Abbrechen,
    /// Den Fortschritt nach „Abbrechen“ wegklicken.
    Ausblenden,
    BerichtSchliessen,
}

impl NeuNachricht {
    /// Ergebnis aus dem Hintergrund (keine Nutzeraktion)?
    pub fn hintergrund(&self) -> bool {
        use NeuNachricht as N;
        matches!(
            self,
            N::FotosGewaehlt(_)
                | N::AblageGewaehlt(_)
                | N::Geprueft(..)
                | N::Angelegt(..)
                | N::Eingelesen(..)
                | N::SeitenGefunden(..)
                | N::OrdnerGewaehlt(..)
                | N::OrdnerGeprueft(..)
                | N::Fortschritt(..)
        )
    }
}

/// Ordnerwahl des Systems.
pub(crate) fn ordnerwahl(
    titel: &'static str,
    start: Option<PathBuf>,
    danach: impl Fn(Option<PathBuf>) -> Message + Send + 'static,
) -> Task<Message> {
    Task::perform(
        async move {
            let mut dialog = rfd::AsyncFileDialog::new().set_title(titel);
            if let Some(s) = start {
                dialog = dialog.set_directory(s);
            }
            dialog.pick_folder().await.map(|h| h.path().to_path_buf())
        },
        danach,
    )
}

/// Der Ordner, mit dem sich die Fotos der `proben` finden lassen: der gewählte selbst, der
/// darüber oder einer direkt darin (leicht verwählt). Es gilt der mit den meisten Treffern.
fn fotoordner_finden(
    p: &Projekt,
    proben: &[Seite],
    gewaehlt: &Path,
) -> Option<(PathBuf, usize, usize)> {
    let mut wege = vec![gewaehlt.to_path_buf()];
    // Dickert sucht ohnehin in allen Unterordnern.
    if p.muster == Muster::Frei {
        wege.extend(gewaehlt.parent().map(Path::to_path_buf));
        let mut innen: Vec<PathBuf> = std::fs::read_dir(gewaehlt)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|q| q.is_dir())
            .collect();
        innen.sort();
        wege.extend(innen);
    }
    let mut beste: Option<(usize, PathBuf)> = None;
    for w in wege {
        let mut q = p.clone();
        q.fotos = Some(w.clone());
        let n = proben
            .iter()
            .filter(|s| bilder::foto_finden(&q, s).is_ok())
            .count();
        if n > beste.as_ref().map_or(0, |(b, _)| *b) {
            beste = Some((n, w));
        }
        if n == proben.len() && n > 0 {
            break;
        }
    }
    beste.map(|(n, w)| (w, n, proben.len()))
}

impl App {
    /// Darf ein Dialog dieser Art erscheinen? Ein anderer offener bleibt.
    pub(crate) fn dialog_zeigen(&mut self, neu: Dialog) {
        if self.dialog.is_some() {
            return;
        }
        self.menue = None;
        self.dialog = Some(neu);
    }

    fn neu_dialog(&mut self) -> Option<&mut NeuDialog> {
        match &mut self.dialog {
            Some(Dialog::NeuesProjekt(d)) => Some(d),
            _ => None,
        }
    }

    /// Datenordner aller bekannten Projekte.
    pub(crate) fn bekannte_projekte(&self) -> Vec<PathBuf> {
        let mut alle = self.einstellungen.bekannte();
        alle.extend(self.python.iter().map(|p| p.daten.clone()));
        alle
    }

    /// Startet `arbeit` im Hintergrund mit Fortschritt; `danach` macht aus dem Ergebnis die
    /// Nachricht. Läuft schon etwas, kommt nur eine Meldung.
    pub(crate) fn lauf_starten<T: Send + 'static>(
        &mut self,
        titel: String,
        was: &'static str,
        arbeit: impl FnOnce(&AtomicBool, &mut dyn FnMut(usize, usize)) -> Result<T, String>
        + Send
        + 'static,
        danach: impl Fn(Result<T, String>) -> Message + Send + 'static,
    ) -> Task<Message> {
        if self.lauf.is_some() {
            self.melden(LAEUFT_SCHON.t(), false, None);
            return Task::none();
        }
        self.lauf_nr += 1;
        let nr = self.lauf_nr;
        let abbrechen = Arc::new(AtomicBool::new(false));
        self.lauf = Some(Lauf {
            nr,
            titel,
            was,
            stand: (0, 0),
            abbrechen: abbrechen.clone(),
            versteckt: false,
        });
        // Nur der eigene Dialog geht; ein anderer bleibt, der Fortschritt kommt danach
        // (`dialog_nachruecken`).
        if matches!(
            self.dialog,
            Some(Dialog::NeuesProjekt(_) | Dialog::PaketEinlesen(_) | Dialog::Weitergeben(_))
        ) {
            self.dialog = None;
        }
        let (sender, strom) = mpsc::unbounded();
        Task::batch([
            Task::run(strom, move |(n, g)| {
                Message::Neu(NeuNachricht::Fortschritt(nr, n, g))
            }),
            Task::perform(
                blockierend_ergebnis(move || {
                    arbeit(&abbrechen, &mut |n, g| {
                        let _ = sender.unbounded_send((n, g));
                    })
                }),
                danach,
            ),
        ])
    }

    /// Der Lauf ist fertig: sein Dialog verschwindet.
    pub(crate) fn lauf_fertig(&mut self) {
        self.lauf = None;
        if self.dialog == Some(Dialog::Lauf) {
            self.dialog = None;
        }
    }

    /// „Ausblenden“: erst nach „Abbrechen“.
    fn lauf_ausblenden(&mut self) {
        if let Some(l) = self
            .lauf
            .as_mut()
            .filter(|l| l.abbrechen.load(Ordering::Relaxed))
        {
            l.versteckt = true;
            if self.dialog == Some(Dialog::Lauf) {
                self.dialog = None;
            }
        }
    }

    /// Esc oder Klick daneben: erst abbrechen, danach ausblenden.
    pub(crate) fn lauf_esc(&mut self) {
        let halt = |l: &Lauf| l.abbrechen.load(Ordering::Relaxed);
        if self.lauf.as_ref().is_some_and(halt) {
            self.lauf_ausblenden();
        } else {
            self.lauf_abbrechen();
        }
    }

    /// „Abbrechen“: Der Dialog bleibt, bis die Arbeit aufhört oder jemand ihn ausblendet.
    pub(crate) fn lauf_abbrechen(&mut self) {
        if let Some(l) = &self.lauf {
            l.abbrechen.store(true, Ordering::Relaxed);
        }
    }

    pub(crate) fn bericht_zeigen(&mut self, b: Bericht) {
        self.dialog_einreihen(Dialog::Bericht(Box::new(b)));
    }

    pub(crate) fn neu_nachricht(&mut self, n: NeuNachricht) -> Task<Message> {
        use NeuNachricht as N;
        match n {
            N::Zeigen => {
                if self.lauf.is_some() {
                    self.melden(LAEUFT_SCHON.t(), false, None);
                    return Task::none();
                }
                self.dialog_zeigen(Dialog::NeuesProjekt(Box::new(NeuDialog {
                    name: String::new(),
                    fotos: None,
                    ohne_fotos: false,
                    erste_seite: NeueSeite::default(),
                    standard: self.ablage_standard(),
                    ablage: None,
                    doppelseiten: Doppelseiten::Auto,
                    fehler: None,
                    prueft: None,
                })));
            }
            N::Name(name) => {
                if let Some(d) = self.neu_dialog() {
                    d.name = name;
                    d.fehler = None;
                }
            }
            N::OhneFotos(an) => {
                if let Some(d) = self.neu_dialog() {
                    d.ohne_fotos = an;
                    d.fehler = None;
                }
            }
            N::ErsteSeite(a, wert) => {
                if let Some(d) = self.neu_dialog() {
                    *a.feld(&mut d.erste_seite) = wert;
                    d.fehler = None;
                }
            }
            N::FotosWaehlen => {
                let start = self.neu_dialog().and_then(|d| d.fotos.clone());
                return ordnerwahl(
                    tr!(
                        "Ordner mit den Fotos wählen",
                        "Choose the folder with the photos"
                    ),
                    start,
                    |p| Message::Neu(N::FotosGewaehlt(p)),
                );
            }
            N::FotosGewaehlt(Some(p)) => {
                if let Some(d) = self.neu_dialog() {
                    if d.name.trim().is_empty() {
                        d.name = p
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default();
                    }
                    d.fotos = Some(p);
                    d.fehler = None;
                }
            }
            N::AblageWaehlen => {
                let start = self
                    .neu_dialog()
                    .and_then(|d| d.daten())
                    .and_then(|p| p.parent().map(Path::to_path_buf));
                return ordnerwahl(
                    tr!(
                        "Wo soll der Ordner der Abschriften liegen?",
                        "Where should the folder for the transcriptions go?"
                    ),
                    start,
                    |p| Message::Neu(N::AblageGewaehlt(p)),
                );
            }
            N::AblageGewaehlt(Some(p)) => {
                if let Some(d) = self.neu_dialog() {
                    d.ablage = Some(p);
                    d.fehler = None;
                }
            }
            N::FotosGewaehlt(None) | N::AblageGewaehlt(None) => {}
            N::Doppelseiten(w) => {
                if let Some(d) = self.neu_dialog() {
                    d.doppelseiten = w;
                }
            }
            N::Anlegen => return self.neu_pruefen(),
            N::Geprueft(nr, ergebnis) => return self.neu_geprueft(nr, ergebnis),
            N::Angelegt(daten, fotos, ergebnis) => return self.angelegt(daten, fotos, ergebnis),
            N::Einlesen => return self.fotos_einlesen(),
            N::Eingelesen(tab, ergebnis) => {
                self.lauf_fertig();
                match ergebnis {
                    Ok(b) => {
                        self.bericht_zeigen(bericht(
                            tr!("Neue Fotos eingelesen", "New photos imported"),
                            &b,
                        ));
                        return self.seiten_nachlesen(tab);
                    }
                    Err(e) => self.melden(
                        trf!("Fotos nicht eingelesen: {e}", "Photos not imported: {e}"),
                        true,
                        None,
                    ),
                }
            }
            N::SeitenGefunden(tab, Ok(dateien)) => {
                if let Some(t) = self.tab_mit_id(tab) {
                    t.dateien_ergaenzen(dateien);
                    return t.lesen_starten();
                }
            }
            N::SeitenGefunden(_, Err(e)) => {
                self.melden(
                    trf!(
                        "Neue Seiten nicht gefunden: {e}",
                        "New pages not found: {e}"
                    ),
                    true,
                    None,
                );
            }
            N::OrdnerWaehlen => {
                let Some(t) = self.projekt() else {
                    return Task::none();
                };
                let (tab, start) = (t.id, t.projekt.fotos.clone());
                return ordnerwahl(
                    tr!(
                        "Ordner mit den Fotos dieses Projekts wählen",
                        "Choose the folder with this project’s photos"
                    ),
                    start,
                    move |p| Message::Neu(N::OrdnerGewaehlt(tab, p)),
                );
            }
            N::OrdnerGewaehlt(_, None) => {}
            N::OrdnerGewaehlt(tab, Some(ordner)) => {
                let frist = self.frist().max(PRUEF_FRIST);
                self.ordner_nr += 1;
                let nr = self.ordner_nr;
                let Some(t) = self.tab_mit_id(tab) else {
                    return Task::none();
                };
                let p = t.projekt.clone();
                let mit_foto = || t.bestand.values().filter(|s| !bilder::ohne_foto(s));
                let schritt = mit_foto().count().div_ceil(PROBEN).max(1);
                let proben: Vec<Seite> = mit_foto().step_by(schritt).cloned().collect();
                return Task::perform(
                    blockierend_ergebnis(move || {
                        mit_frist_ergebnis(frist, move || {
                            let ordner = kanonisch(&ordner);
                            // Noch keine Seite mit Foto: nichts zu vergleichen.
                            if proben.is_empty() {
                                return Some((ordner, 0, 0));
                            }
                            fotoordner_finden(&p, &proben, &ordner)
                        })
                        .map_err(|_| {
                            tr!(
                                "Der Speicherort antwortet nicht.",
                                "The storage location is not responding."
                            )
                            .to_string()
                        })
                    }),
                    move |r| Message::Neu(N::OrdnerGeprueft(tab, nr, r)),
                );
            }
            N::OrdnerGeprueft(tab, nr, ergebnis) => {
                // Inzwischen ist ein anderer Ordner gewählt.
                if nr == self.ordner_nr {
                    return self.fotoordner_setzen(tab, ergebnis);
                }
            }
            N::Fortschritt(nr, fertig, gesamt) => {
                if let Some(l) = self.lauf.as_mut().filter(|l| l.nr == nr) {
                    l.stand = (fertig, gesamt);
                }
            }
            N::Abbrechen => self.lauf_abbrechen(),
            N::Ausblenden => self.lauf_ausblenden(),
            N::BerichtSchliessen => {
                if matches!(self.dialog, Some(Dialog::Bericht(_))) {
                    self.dialog = None;
                }
            }
        }
        Task::none()
    }

    /// „Projekt anlegen“: alle Angaben im Hintergrund prüfen; ein Fehler steht im Dialog.
    fn neu_pruefen(&mut self) -> Task<Message> {
        let bekannt = self.bekannte_projekte();
        let frist = self.frist().max(PRUEF_FRIST);
        self.lauf_nr += 1;
        let nr = self.lauf_nr;
        let Some(d) = self.neu_dialog().filter(|d| d.prueft.is_none()) else {
            return Task::none();
        };
        let name = match anlegen::name_pruefen(&d.name) {
            Ok(n) => n,
            Err(e) => {
                d.fehler = Some(e);
                return Task::none();
            }
        };
        let ohne = d.ohne_fotos;
        let fotos = if ohne {
            Some(PathBuf::new())
        } else {
            d.fotos.clone()
        };
        let (Some(fotos), Some(daten)) = (fotos, d.daten()) else {
            d.fehler = Some(
                tr!(
                    "Bitte einen Fotoordner wählen.",
                    "Please choose a photo folder."
                )
                .into(),
            );
            return Task::none();
        };
        d.fehler = None;
        d.prueft = Some(nr);
        let a = Auftrag {
            name,
            fotos,
            daten,
            doppelseiten: d.doppelseiten,
            erste_seite: ohne.then(|| d.erste_seite.clone()),
        };
        Task::perform(
            blockierend_ergebnis(move || {
                mit_frist_ergebnis(frist, move || {
                    let mut a = a;
                    if a.erste_seite.is_none() {
                        a.fotos = kanonisch(&a.fotos);
                    }
                    anlegen::vorpruefen(&a, &bekannt).map(|l| Box::new((a, l)))
                })
                .map_err(|_| {
                    tr!(
                        "Der Speicherort antwortet nicht.",
                        "The storage location is not responding."
                    )
                    .to_string()
                })?
            }),
            move |r| Message::Neu(NeuNachricht::Geprueft(nr, r)),
        )
    }

    fn neu_geprueft(
        &mut self,
        nr: u64,
        ergebnis: Result<Box<(Auftrag, Fotoliste)>, String>,
    ) -> Task<Message> {
        // Inzwischen geschlossen (und vielleicht neu ausgefüllt): nichts anlegen.
        let Some(d) = self.neu_dialog().filter(|d| d.prueft == Some(nr)) else {
            return Task::none();
        };
        d.prueft = None;
        let (a, liste) = match ergebnis {
            Ok(b) => *b,
            Err(e) => {
                d.fehler = Some(e);
                return Task::none();
            }
        };
        let frist = self.frist();
        let arbeit = self
            .arbeit_wurzel
            .join(a.daten.file_name().unwrap_or_default());
        let titel = trf!("„{}“ wird angelegt", "Creating “{}”", a.name);
        let daten = a.daten.clone();
        let fotos = a.erste_seite.is_none().then(|| a.fotos.clone());
        self.lauf_starten(
            titel,
            tr!("Fotos", "Photos"),
            move |abbrechen, stand| {
                anlegen::anlegen(&a, &liste, &arbeit, frist, abbrechen, stand)
                    .map(|b| (kanonisch(&a.daten), b))
            },
            move |r| {
                let (ordner, r) = match r {
                    Ok((k, b)) => (k, Ok(b)),
                    Err(e) => (daten.clone(), Err(e)),
                };
                Message::Neu(NeuNachricht::Angelegt(ordner, fotos.clone(), r))
            },
        )
    }

    fn angelegt(
        &mut self,
        daten: PathBuf,
        fotos: Option<PathBuf>,
        ergebnis: Result<anlegen::Bericht, String>,
    ) -> Task<Message> {
        self.lauf_fertig();
        let b = match ergebnis {
            Ok(b) => b,
            Err(e) => {
                self.melden(
                    trf!("Projekt nicht angelegt: {e}", "Project not created: {e}"),
                    true,
                    None,
                );
                return Task::none();
            }
        };
        if b.angelegt + b.vorhanden == 0 {
            self.bericht_zeigen(bericht(
                tr!("Es wurde kein Projekt angelegt", "No project was created"),
                &b,
            ));
            return Task::none();
        }
        let zeigen = match &fotos {
            Some(f) => {
                self.einstellungen.fotoordner_merken(&daten, f.clone());
                self.bericht_zeigen(bericht(tr!("Projekt angelegt", "Project created"), &b));
                None
            }
            // Ohne Fotos gibt es nichts zu berichten: gleich die erste Seite.
            None => b.seiten.first().cloned(),
        };
        let gespeichert = self.einstellungen_speichern();
        // Zweiter Lauf bei offenem Projekt: Der Tab bekommt Fotoordner und neue Seiten.
        let offen = self.tabs.iter_mut().find_map(|t| match t {
            Tab::Projekt(p) if p.projekt.daten == daten => Some(p),
            _ => None,
        });
        let nachlesen = match offen {
            Some(t) => {
                if fotos.is_some() {
                    t.projekt.fotos = fotos;
                }
                let id = t.id;
                self.seiten_nachlesen(id)
            }
            None => Task::none(),
        };
        let oeffnen = self.oeffnen(daten.clone());
        let zeigen = zeigen.map_or_else(Task::none, |rel| self.seite_zeigen(daten, rel));
        Task::batch([gespeichert, nachlesen, oeffnen, zeigen])
    }

    fn fotos_einlesen(&mut self) -> Task<Message> {
        let frist = self.frist();
        let Some(t) = self.projekt() else {
            return Task::none();
        };
        let (tab, p) = (t.id, t.projekt.clone());
        let Some(fotos) = p.fotos.clone() else {
            return self.neu_nachricht(NeuNachricht::OrdnerWaehlen);
        };
        self.lauf_starten(
            tr!("Neue Fotos werden eingelesen", "Importing new photos").into(),
            tr!("Fotos", "Photos"),
            move |abbrechen, stand| {
                let liste = mit_frist_ergebnis(frist.max(PRUEF_FRIST), move || {
                    if !fotos.is_dir() {
                        return Err(trf!(
                            "Fotoordner nicht gefunden: {}",
                            "Photo folder not found: {}",
                            fotos.display()
                        ));
                    }
                    anlegen::fotos_finden(&fotos)
                })
                .map_err(|_| {
                    tr!(
                        "Der Speicherort antwortet nicht.",
                        "The storage location is not responding."
                    )
                    .to_string()
                })??;
                Ok(anlegen::einlesen(&p, &liste, frist, abbrechen, stand))
            },
            move |r| Message::Neu(NeuNachricht::Eingelesen(tab, r)),
        )
    }

    /// Sucht im Hintergrund Seitendateien, die der Tab noch nicht kennt.
    fn seiten_nachlesen(&mut self, tab: u64) -> Task<Message> {
        let frist = self.frist();
        let Some(t) = self.tab_mit_id(tab) else {
            return Task::none();
        };
        let p = t.projekt.clone();
        Task::perform(
            blockierend_ergebnis(move || {
                mit_frist_ergebnis(frist, move || {
                    ort::seitendateien(&p).map_err(|e| e.to_string())
                })
                .map_err(|_| {
                    tr!(
                        "Der Speicherort antwortet nicht.",
                        "The storage location is not responding."
                    )
                    .to_string()
                })?
            }),
            move |r| Message::Neu(NeuNachricht::SeitenGefunden(tab, r)),
        )
    }

    fn fotoordner_setzen(
        &mut self,
        tab: u64,
        ergebnis: Result<Option<(PathBuf, usize, usize)>, String>,
    ) -> Task<Message> {
        let (ordner, gefunden, gesucht) = match ergebnis {
            Ok(Some(o)) => o,
            Ok(None) => {
                self.melden(
                    KEIN_FOTO_PASST.t(),
                    true,
                    Some((
                        tr!("Anderen wählen …", "Choose another …"),
                        Message::Neu(NeuNachricht::OrdnerWaehlen),
                    )),
                );
                return Task::none();
            }
            Err(e) => {
                self.melden(
                    trf!(
                        "Fotoordner nicht geprüft: {e}",
                        "Photo folder not checked: {e}"
                    ),
                    true,
                    None,
                );
                return Task::none();
            }
        };
        let Some(t) = self.tab_mit_id(tab) else {
            return Task::none();
        };
        t.projekt.fotos = Some(ordner.clone());
        t.vorschau_fehler.clear();
        t.vorschau_gedrosselt.clear();
        let daten = t.projekt.daten.clone();
        let gewaehlt = t.gewaehlt.clone();
        let offen = t.offen.as_ref().map(|o| o.rel.clone());
        bilder::originale_erneut_versuchen();
        self.einstellungen.fotoordner_merken(&daten, ordner.clone());
        self.melden(
            if gefunden < gesucht {
                trf!(
                    "Fotoordner: {} – nur {gefunden} von {gesucht} geprüften Fotos gefunden. Ist es der richtige?", "Photo folder: {} – only {gefunden} of {gesucht} checked photos found. Is it the right one?",
                    ordner.display()
                )
            } else {
                trf!("Fotoordner: {}", "Photo folder: {}", ordner.display())
            },
            false,
            Some((tr!("Im Ordner zeigen", "Show in folder"), Message::ImOrdnerZeigen(ordner))),
        );
        let mut tasks = vec![self.einstellungen_speichern(), self.karten_vorschauen(tab)];
        if let Some(rel) = gewaehlt {
            tasks.push(self.vorschau_anfordern(tab, rel));
        }
        if let Some(rel) = offen {
            tasks.push(self.bild_anfordern(tab, rel, false));
        }
        Task::batch(tasks)
    }
}

/// Bericht zu eingelesenen Fotos in ganzen Sätzen.
fn bericht(titel: &str, b: &anlegen::Bericht) -> Bericht {
    let mut saetze = Vec::new();
    if b.abgebrochen {
        saetze.push(
            if b.angelegt + b.vorhanden > 0 {
                tr!(
                    "Abgebrochen. Mit „Neue Fotos einlesen“ in der Seitenübersicht geht es weiter.",
                    "Cancelled. Continue with “Import new photos” in the page overview."
                )
            } else {
                tr!(
                    "Abgebrochen, bevor eine Seite fertig war.",
                    "Cancelled before a page was finished."
                )
            }
            .into(),
        );
    }
    if b.angelegt > 0 {
        saetze.push(trf!(
            "{} angelegt.",
            "{} created.",
            anzahl(b.angelegt, tr!("Seite", "page"), tr!("Seiten", "pages"))
        ));
    } else if b.fehler.is_empty() && !b.abgebrochen && b.vorhanden > 0 {
        saetze.push(
            tr!(
                "Keine neuen Fotos: Zu jedem Foto gibt es schon eine Seite.",
                "No new photos: every photo already has a page."
            )
            .into(),
        );
    }
    if b.vorhanden > 0 && b.angelegt > 0 {
        saetze.push(trf!(
            "{} gab es schon; sie sind unverändert.",
            "{} already existed and stayed unchanged.",
            anzahl(b.vorhanden, tr!("Seite", "page"), tr!("Seiten", "pages"))
        ));
    }
    if !b.ohne_zeilen.is_empty() {
        saetze.push(trf!(
            "In {} wurde keine Schrift gefunden ({}).",
            "No writing was found in {} ({}).",
            anzahl(
                b.ohne_zeilen.len(),
                tr!("Foto", "photo"),
                tr!("Fotos", "photos")
            ),
            einige(&b.ohne_zeilen, 3)
        ));
    }
    if !b.fremd.is_empty() {
        saetze.push(trf!(
            "{} nicht lesbar (nur JPG und PNG gehen): {}.",
            "{} not readable (only JPG and PNG work): {}.",
            anzahl(b.fremd.len(), tr!("Datei", "file"), tr!("Dateien", "files")),
            einige(&b.fremd, 3)
        ));
    }
    if !b.fehler.is_empty() {
        saetze.push(trf!(
            "{} nicht geklappt:",
            "{} failed:",
            if b.fehler.len() == 1 {
                tr!("1-mal hat es", "1 photo").into()
            } else {
                trf!("{}-mal hat es", "{} photos", b.fehler.len())
            }
        ));
    }
    Bericht {
        titel: titel.into(),
        saetze,
        einzeln: b.fehler.clone(),
        ordner: None,
    }
}

// ---------- Ansicht ----------

pub(crate) fn knopf<'a>(wort: &'a str, m: Option<Message>, haupt: bool) -> Element<'a, Message> {
    button(t(wort))
        .padding([7, 14])
        .style(if haupt {
            stil::knopf_primaer
        } else {
            stil::knopf
        })
        .on_press_maybe(m)
        .into()
}

/// Ein Ordner mit „Wählen …“ rechts.
pub(crate) fn ordner_zeile<'a>(
    name: &'a str,
    pfad: Option<PathBuf>,
    ohne: &'a str,
    wahl: Option<Message>,
) -> Element<'a, Message> {
    let wo: Element<'_, Message> = match pfad {
        Some(p) => text(p.display().to_string())
            .size(12)
            .font(stil::MONO)
            .into(),
        None => t(ohne).style(stil::gedaempft).into(),
    };
    row![
        column![t(name), wo].spacing(4).width(Length::Fill),
        knopf(tr!("Wählen …", "Choose …"), wahl, false),
    ]
    .spacing(12)
    .align_y(Alignment::Center)
    .into()
}

pub(crate) fn fehlertext<'a>(f: Option<&'a String>) -> Option<Element<'a, Message>> {
    f.map(|f| text(f.as_str()).size(13).color(stil::ROT).into())
}

/// Dialog „Neues Projekt“.
pub fn dialog(d: &NeuDialog) -> Element<'_, Message> {
    let n = |n| Message::Neu(n);
    let frei = d.prueft.is_none();
    let wahl = |titel: &'static str, w: Doppelseiten| {
        button(text(titel).size(13))
            .padding([4, 12])
            .style(stil::chip(d.doppelseiten == w))
            .on_press_maybe(frei.then(|| n(NeuNachricht::Doppelseiten(w))))
    };
    let doppel = row![
        hinweis(
            t(tr!("Doppelseiten", "Double pages")),
            tr!("Zeigt ein Foto zwei Buchseiten? „Erkennen“ entscheidet bei jedem Foto nach dem Schatten in der Mitte.", "Does a photo show two pages of a book? “Detect” decides for each photo by the shadow in the middle.")
        ),
        space().width(Length::Fill),
        wahl(tr!("Erkennen", "Detect"), Doppelseiten::Auto),
        wahl(tr!("Ja", "Yes"), Doppelseiten::An),
        wahl(tr!("Nein", "No"), Doppelseiten::Aus),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    let art = |titel: &'static str, ohne: bool| {
        button(text(titel).size(13))
            .padding([4, 12])
            .style(stil::chip(d.ohne_fotos == ohne))
            .on_press_maybe(frei.then(|| n(NeuNachricht::OhneFotos(ohne))))
    };
    let mut inhalt = Column::new()
        .spacing(16)
        .push(
            row![
                art(tr!("Mit Fotos", "With photos"), false),
                hinweis(
                    art(tr!("Ohne Fotos anfangen", "Start without photos"), true),
                    tr!("Wenn die Bilder nur auf einer Webseite zu sehen sind. Fotos können später dazukommen.", "If the images can only be seen on a website. Photos can be added later."),
                ),
            ]
            .spacing(6),
        )
        .push((!d.ohne_fotos).then(|| ordner_zeile(
            tr!("Fotoordner", "Photo folder"),
            d.fotos.clone(),
            tr!("noch nicht gewählt", "not chosen yet"),
            frei.then(|| n(NeuNachricht::FotosWaehlen)),
        )))
        .push(
            column![
                t(tr!("Name", "Name")),
                text_input(tr!("z. B. Tagebuch 1899", "e.g. Diary 1899"), &d.name)
                    .on_input_maybe(
                        frei.then_some(|s| Message::Neu(NeuNachricht::Name(s)))
                    )
                    .on_submit(n(NeuNachricht::Anlegen))
                    .size(14)
                    .padding([7, 10])
                    .style(stil::feld),
            ]
            .spacing(4),
        )
        .push(ordner_zeile(
            tr!("Abschriften in", "Transcriptions in"),
            d.daten(),
            if d.ohne_fotos {
                tr!("im Ordner „Lesepult“ in deinen Dokumenten", "in the folder “Lesepult” in your documents")
            } else {
                tr!("neben dem Fotoordner", "next to the photo folder")
            },
            (frei && (d.ohne_fotos || d.fotos.is_some())).then(|| n(NeuNachricht::AblageWaehlen)),
        ))
        .push((!d.ohne_fotos).then_some(doppel))
        .push(d.ohne_fotos.then(|| {
            column![
                gestalt::halbfett(tr!("Erste Seite", "First page"), 14),
                crate::ohne_foto::angaben(
                    &d.erste_seite,
                    frei,
                    |a, s| Message::Neu(NeuNachricht::ErsteSeite(a, s)),
                    n(NeuNachricht::Anlegen),
                ),
            ]
            .spacing(8)
        }))
        .push((!d.ohne_fotos).then(|| klein(
            tr!("Je Foto entsteht eine Seite mit den erkannten Zeilen, noch ohne Text. Die Fotos bleiben unverändert.", "Every photo becomes a page with the detected lines, still without text. The photos stay unchanged."),
        )));
    if !frei && !d.ohne_fotos {
        inhalt = inhalt.push(
            t(tr!(
                "Ordner wird durchgesehen …",
                "Looking through the folder …"
            ))
            .style(stil::text2),
        );
    }
    inhalt = inhalt.push(fehlertext(d.fehler.as_ref()));
    let womit = if d.ohne_fotos {
        !d.erste_seite.seite.trim().is_empty()
    } else {
        d.fotos.is_some()
    };
    let bereit = frei && womit && !d.name.trim().is_empty();
    gestalt::dialog(
        tr!("Neues Projekt", "New project"),
        None,
        inhalt.into(),
        vec![
            knopf(
                tr!("Abbrechen", "Cancel"),
                Some(Message::MenueSchliessen),
                false,
            ),
            knopf(
                tr!("Projekt anlegen", "Create project"),
                bereit.then(|| n(NeuNachricht::Anlegen)),
                true,
            ),
        ],
        560.0,
        Message::MenueSchliessen,
    )
}

/// Fortschritt der laufenden Arbeit.
pub fn lauf_dialog(app: &App) -> Element<'_, Message> {
    let Some(l) = &app.lauf else {
        return space().into();
    };
    let halt = l.abbrechen.load(Ordering::Relaxed);
    let (fertig, gesamt) = l.stand;
    let was = if halt {
        tr!("Wird abgebrochen … Antwortet der Speicherort nicht, kannst du diese Anzeige ausblenden.", "Cancelling … If the storage location is not responding, you can hide this display.")
            .to_string()
    } else if gesamt == 0 {
        tr!("Wird vorbereitet …", "Preparing …").into()
    } else {
        trf!("{fertig} von {gesamt} {}", "{fertig} of {gesamt} {}", l.was)
    };
    gestalt::dialog(
        &l.titel,
        None,
        column![
            t(was),
            progress_bar(0.0..=gesamt.max(1) as f32, fertig as f32)
                .style(stil::fortschritt)
                .girth(6),
        ]
        .spacing(10)
        .into(),
        vec![if halt {
            knopf(
                tr!("Ausblenden", "Hide"),
                Some(Message::Neu(NeuNachricht::Ausblenden)),
                false,
            )
        } else {
            knopf(
                tr!("Abbrechen", "Cancel"),
                Some(Message::Neu(NeuNachricht::Abbrechen)),
                false,
            )
        }],
        460.0,
        Message::MenueSchliessen,
    )
}

/// Bericht nach einem Lauf.
pub fn bericht_dialog(b: &Bericht) -> Element<'_, Message> {
    let mut inhalt = Column::new().spacing(8);
    for s in &b.saetze {
        inhalt = inhalt.push(t(s.as_str()));
    }
    if !b.einzeln.is_empty() {
        let liste = b
            .einzeln
            .iter()
            .fold(Column::new().spacing(6), |c, z| c.push(klein(z.as_str())));
        inhalt = inhalt.push(
            container(scrollable(liste.width(Length::Fill)))
                .max_height(220)
                .padding([8, 10])
                .width(Length::Fill)
                .style(stil::grund_hell),
        );
    }
    let zu = Message::Neu(NeuNachricht::BerichtSchliessen);
    let mut knoepfe = Vec::new();
    if let Some(o) = &b.ordner {
        knoepfe.push(knopf(
            tr!("Im Ordner zeigen", "Show in folder"),
            Some(Message::ImOrdnerZeigen(o.clone())),
            false,
        ));
    }
    knoepfe.push(knopf(tr!("Schließen", "Close"), Some(zu.clone()), true));
    gestalt::dialog(&b.titel, None, inhalt.into(), knoepfe, 520.0, zu)
}
