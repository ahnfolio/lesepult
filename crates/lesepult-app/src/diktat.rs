//! Diktat (Etappe B): sprechen statt tippen, in „Abschreiben“ und nur mit dem Zusatz „diktat“.
//!
//! * **Mikrofon** im Band (Gruppe „Zusätze“) und Taste F2 schalten um. Aufnahme und Erkennung
//!   laufen im Faden von [`lesepult_diktat::dienst`]; hier kommen nur Texte an. Der Ton wird nie
//!   gespeichert und verlässt den Rechner nicht.
//! * **Ein gesprochenes Stück** (zwischen zwei Pausen) kommt an die Schreibmarke und ist ein
//!   Rückgängig-Schritt; „rückgängig“ nimmt genau das letzte Stück zurück, nie Getipptes.
//! * **Nichts geht still verloren:** Beim Wechsel der Seite, des Projekts oder des Modus und unter
//!   einem Dialog geht das Mikrofon aus. Was dann noch erkannt wird, kommt vor einem Seitenwechsel
//!   noch auf die Seite ([`App::diktat_vor_wechsel`]), sonst steht es in einem Dialog.
//! * **Sprachmodell:** fehlt es, fragt ein Dialog, bevor es geladen wird.

use std::collections::{HashSet, VecDeque};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use gestalt::{klein, stil, t};
use iced::futures::channel::mpsc;
use iced::futures::{StreamExt, stream};
use iced::widget::{Column, button, column, container, progress_bar, row, scrollable, text};
use iced::{Element, Length, Task};
use lesepult_diktat::befehle::{Aktion, Befehle, Zustand, auswerten, klein_woerter};
use lesepult_diktat::dienst::{Dienst, Meldung};
use lesepult_diktat::modell::{self, Fortschritt};
use lesepult_diktat::namen::namen;
use lesepult_kern::datei::{Lesefehler, lesen};
use lesepult_kern::zusatz::ZusatzId;

use crate::app::{App, Dialog, Message, Schliessen, Tab, Workspace};
use crate::band::ERST_SEITE;
use crate::editor::ERST_FERTIG;
use crate::felder_werkzeug::sperrgrund;
use crate::hilfe;
use crate::projekt::ProjektTab;
use crate::spiegelseite::Schreibmarke;
use crate::spiegelseite::bearbeiten::{anzeige, auswahl_an, klartext};
use crate::task::blockierend_ergebnis;
use crate::zusaetze::kontext::{Kontext, KontextMut};
use crate::zusaetze::{Zusatz, ZusatzNachricht};

/// Beschreibung eines gesprochenen Stücks in „Rückgängig: …“.
pub const SCHRITT: sprache::Wort = sprache::Wort::neu("Diktat", "Dictation");
pub const KEIN_ZUSATZ: sprache::Wort = sprache::Wort::neu(
    "In diesem Projekt ist das Diktat nicht eingeschaltet (projekt.json, „zusaetze“: „diktat“).",
    "Dictation is not turned on in this project (projekt.json, “zusaetze”: “diktat”).",
);
pub const NUR_ABSCHREIBEN: sprache::Wort = sprache::Wort::neu(
    "Diktiert wird im Modus „Abschreiben“.",
    "Dictation works in “Transcribe” mode.",
);
pub const REST: sprache::Wort = sprache::Wort::neu(
    "Das zuletzt Gesprochene wird noch erkannt und eingesetzt.",
    "What you said last is still being recognized and inserted.",
);
pub const NICHTS_ZURUECK: sprache::Wort = sprache::Wort::neu(
    "Es gibt kein Diktat, das zurückzunehmen wäre.",
    "There is no dictation to take back.",
);
pub const SEITDEM_GEAENDERT: sprache::Wort = sprache::Wort::neu(
    "Seit dem letzten Diktat hat sich die Seite geändert – zurück geht es mit „Rückgängig“.",
    "The page has changed since the last dictation – use “Undo” to go back.",
);
pub const MODELL_DA: sprache::Wort = sprache::Wort::neu(
    "Das Sprachmodell ist da. Zum Diktieren auf das Mikrofon klicken.",
    "The speech model is ready. Click the microphone to dictate.",
);
/// Meldung, wenn vom Mikrofon nur Stille kommt.
pub const KEIN_TON: sprache::Wort = if cfg!(target_os = "macos") {
    sprache::Wort::neu(
        "Vom Mikrofon kommt kein Ton. Bitte in den Systemeinstellungen unter „Datenschutz & Sicherheit › Mikrofon“ Lesepult einschalten.",
        "No sound is coming from the microphone. Please turn on Lesepult in System Settings under “Privacy & Security › Microphone”.",
    )
} else if cfg!(windows) {
    sprache::Wort::neu(
        "Vom Mikrofon kommt kein Ton. Bitte in den Windows-Einstellungen unter „Datenschutz und Sicherheit › Mikrofon“ den Zugriff für Desktop-Apps erlauben und prüfen, ob es stumm geschaltet ist.",
        "No sound is coming from the microphone. Please allow desktop apps to use it in Windows Settings under “Privacy & security › Microphone”, and check whether it is muted.",
    )
} else {
    sprache::Wort::neu(
        "Vom Mikrofon kommt kein Ton. Ist es stumm geschaltet?",
        "No sound is coming from the microphone. Is it muted?",
    )
};

#[derive(Debug, Clone)]
pub enum DiktatNachricht {
    /// Mikrofon im Band, F2.
    Umschalten,
    /// Befehle des Projekts für den Lauf (`projekt.json` → `befehle`).
    Befehle(u64, Result<Befehle, String>),
    /// Der Lauf mit dieser Nummer meldet etwas.
    Dienst(u64, Meldung),
    /// Dialog: Sprachmodell laden.
    Laden,
    LadenAbbrechen,
    Fortschritt(Fortschritt),
    Geladen(Result<(), String>),
    /// Nicht eingesetztes Diktat in die Zwischenablage; schließt den Dialog.
    Kopieren(String),
}

/// Was das Band vom Diktat zeigt (steht je Tab in [`ProjektTab::diktat`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Anzeige {
    #[default]
    Aus,
    /// Das Mikrofon ist an; `stimme`: gerade spricht jemand.
    An { stimme: bool },
    /// Das Mikrofon ist aus, der Rest wird noch erkannt.
    Rest,
}

/// Ein eingesetztes Stück, für „rückgängig“.
#[derive(Debug)]
struct Stueck {
    /// Fassung der Seite davor.
    vorher: u64,
    /// Fassung der Seite danach: Hat sie sich seither geändert, gilt „rückgängig“ nicht.
    revision: u64,
    /// Schreibmarke davor.
    marke: Option<Schreibmarke>,
    /// Hat es die Seite geändert (oder nur die Marke versetzt)?
    schritt: bool,
}

#[derive(Debug)]
enum Ankunft {
    Text(String),
    Ende(Option<String>),
}

/// Ein Lauf: vom Einschalten, bis alles Gesprochene eingesetzt ist.
#[derive(Debug)]
struct Lauf {
    nr: u64,
    tab: u64,
    rel: String,
    /// Das Mikrofon ist an.
    an: bool,
    stimme: bool,
    befehle: Befehle,
    zustand: Zustand,
    stuecke: Vec<Stueck>,
    /// Noch nicht eingesetzt (ein Dialog ist offen).
    wartet: VecDeque<Ankunft>,
}

struct Laden {
    fortschritt: Fortschritt,
    abbrechen: Arc<AtomicBool>,
}

/// Zustand des Diktats, einmal für die App.
#[derive(Default)]
pub struct Diktat {
    dienst: Option<Dienst>,
    lauf: Option<Lauf>,
    laeufe: u64,
    laden: Option<Laden>,
    /// Seitenwechsel oder Schließen, das auf den Rest wartet.
    danach: Option<Schliessen>,
    /// Ging nicht einzusetzen; steht im Dialog [`Dialog::DiktatRest`], bis er zu ist.
    rest: Vec<String>,
    /// Warum die Aufnahme endete, wenn es dort mit stehen soll.
    rest_grund: Option<String>,
    klein: HashSet<String>,
}

/// Wo ein Text gerade hinkann.
enum Platz {
    Da,
    /// Ein Dialog, die Datei-Ansicht oder eine Sperre liegt davor.
    Warten,
    /// Die Seite ist nicht mehr zu sehen.
    Weg,
}

/// Warum in diesem Tab gerade nicht diktiert werden kann.
pub fn grund(tab: &ProjektTab) -> Option<&'static str> {
    if !eingeschaltet(tab) {
        Some(KEIN_ZUSATZ.t())
    } else if tab.workspace != Workspace::Abschreiben {
        Some(NUR_ABSCHREIBEN.t())
    } else if tab.offen.is_none() {
        Some(ERST_SEITE.t())
    } else if tab.offen.as_ref().is_some_and(|o| o.editor.is_some()) {
        Some(ERST_FERTIG.t())
    } else {
        sperrgrund(tab)
    }
}

/// Hat das Projekt den Zusatz „diktat“?
pub fn eingeschaltet(tab: &ProjektTab) -> bool {
    tab.zusaetze.iter().any(|z| z.id() == ZusatzId::Diktat)
}

fn tippfehler(e: impl std::fmt::Display) -> String {
    trf!(
        "Sprachbefehle des Projekts gelten nicht: {e}",
        "The project’s voice commands do not apply: {e}"
    )
}

/// Eigene Befehle aus `projekt.json`, sonst die mitgelieferten.
fn projekt_befehle(daten: &Path, frist: Duration) -> Result<Befehle, String> {
    let b = match lesen(&daten.join("projekt.json"), frist) {
        Ok(b) => b,
        Err(Lesefehler::Fehlt(_)) => return Ok(Befehle::default()),
        Err(e) => return Err(tippfehler(e)),
    };
    let v: serde_json::Value = serde_json::from_slice(&b).map_err(tippfehler)?;
    match v.get("befehle") {
        Some(b) => Befehle::mit_projekt(&b.to_string()).map_err(tippfehler),
        None => Ok(Befehle::default()),
    }
}

impl App {
    pub(crate) fn diktat_nachricht(&mut self, n: DiktatNachricht) -> Task<Message> {
        match n {
            DiktatNachricht::Umschalten => return self.diktat_umschalten(),
            DiktatNachricht::Befehle(nr, b) => {
                let fehler = match (self.lauf(nr), b) {
                    (Some(l), Ok(b)) => {
                        l.befehle = b;
                        None
                    }
                    (Some(_), Err(e)) => Some(e),
                    (None, _) => None,
                };
                if let Some(e) = fehler {
                    self.melden(e, true, None);
                }
            }
            DiktatNachricht::Dienst(nr, m) => self.diktat_meldung(nr, m),
            DiktatNachricht::Laden => return self.modell_laden(),
            DiktatNachricht::LadenAbbrechen => {
                match &self.diktat.laden {
                    Some(l) => l.abbrechen.store(true, Ordering::Relaxed),
                    None => self.melden(
                        tr!(
                            "Das Sprachmodell wird nicht mehr geladen.",
                            "The speech model is no longer being downloaded."
                        ),
                        false,
                        None,
                    ),
                }
                self.modell_dialog_zu();
            }
            DiktatNachricht::Fortschritt(f) => {
                if let Some(l) = self.diktat.laden.as_mut() {
                    l.fortschritt = f;
                }
            }
            DiktatNachricht::Geladen(r) => {
                self.diktat.laden = None;
                self.modell_dialog_zu();
                match r {
                    Ok(()) => self.melden(MODELL_DA.t(), false, None),
                    Err(e) => self.melden(
                        e,
                        true,
                        Some((
                            tr!("Erneut versuchen", "Try again"),
                            Message::Diktat(DiktatNachricht::Laden),
                        )),
                    ),
                }
            }
            DiktatNachricht::Kopieren(text) => {
                if self.dialog == Some(Dialog::DiktatRest) {
                    self.dialog = None;
                }
                return iced::clipboard::write(text);
            }
        }
        Task::none()
    }

    fn lauf(&mut self, nr: u64) -> Option<&mut Lauf> {
        self.diktat.lauf.as_mut().filter(|l| l.nr == nr)
    }

    fn diktat_umschalten(&mut self) -> Task<Message> {
        if let Some(l) = &self.diktat.lauf {
            if l.an {
                self.mikrofon_aus();
            } else {
                self.melden(REST.t(), false, None);
            }
            return Task::none();
        }
        if self.diktat.laden.is_some() {
            self.dialog_einreihen(Dialog::DiktatModell);
            return Task::none();
        }
        let Some(nr) = self.diktat_beginnen() else {
            return Task::none();
        };
        if self.diktat.dienst.is_none() {
            // Neben dem Arbeitsordner, also in den lokalen Daten der App.
            match Dienst::starten(self.arbeit_wurzel.with_file_name("modelle")) {
                Ok(d) => self.diktat.dienst = Some(d),
                Err(e) => {
                    self.diktat.lauf = None;
                    self.melden(
                        trf!(
                            "Das Diktat startet nicht: {e}",
                            "Dictation does not start: {e}"
                        ),
                        true,
                        None,
                    );
                    return Task::none();
                }
            }
        }
        let frist = self.frist();
        let (Some(dienst), Some(Tab::Projekt(tab))) =
            (self.diktat.dienst.as_mut(), self.tabs.get(self.aktiv))
        else {
            return Task::none();
        };
        let daten = tab.projekt.daten.clone();
        let seite = tab.offen.as_ref().map(|o| anzeige(o).into_owned());
        let (sender, strom) = mpsc::unbounded();
        let vorab = sender.clone();
        dienst.an(
            move || {
                let _ = vorab
                    .unbounded_send(DiktatNachricht::Befehle(nr, projekt_befehle(&daten, frist)));
                let woerter = lesen(&daten.join("woerter.txt"), frist).unwrap_or_default();
                seite.map_or_else(Vec::new, |s| namen(&s, &String::from_utf8_lossy(&woerter)))
            },
            move |m| {
                let _ = sender.unbounded_send(DiktatNachricht::Dienst(nr, m));
            },
        );
        // Endet der Strom ohne `Aus`, bliebe der Lauf sonst hängen.
        let ende = DiktatNachricht::Dienst(
            nr,
            Meldung::Aus(Some(
                tr!(
                    "Die Spracherkennung hat sich beendet.",
                    "Speech recognition has stopped."
                )
                .into(),
            )),
        );
        Task::run(strom.chain(stream::iter([ende])), Message::Diktat)
    }

    /// Beginnt einen Lauf auf der offenen Seite, noch ohne Mikrofon (für sich allein nur in
    /// Tests); gibt seine Nummer zurück, `None` mit Meldung, wenn es nicht geht.
    pub fn diktat_beginnen(&mut self) -> Option<u64> {
        let nein = match self.projekt() {
            Some(t) => grund(t),
            None => Some(ERST_SEITE.t()),
        };
        if let Some(g) = nein {
            self.melden(g, false, None);
            return None;
        }
        self.diktat.laeufe += 1;
        let nr = self.diktat.laeufe;
        let t = self.projekt_mut()?;
        let tab = t.id;
        let o = t.offen.as_mut()?;
        o.spiegel.fokus = true;
        let rel = o.rel.clone();
        if self.diktat.klein.is_empty() {
            self.diktat.klein = klein_woerter();
        }
        self.diktat.lauf = Some(Lauf {
            nr,
            tab,
            rel,
            an: true,
            stimme: false,
            befehle: Befehle::default(),
            zustand: Zustand::default(),
            stuecke: Vec::new(),
            wartet: VecDeque::new(),
        });
        Some(nr)
    }

    fn mikrofon_aus(&mut self) {
        if let Some(d) = &self.diktat.dienst {
            d.aus();
        }
        if let Some(l) = self.diktat.lauf.as_mut() {
            l.an = false;
        }
    }

    fn diktat_meldung(&mut self, nr: u64, m: Meldung) {
        let Some(l) = self.lauf(nr) else {
            // Der Lauf ist schon abgelöst; sein Text geht trotzdem nicht still verloren.
            if let Meldung::Text(t) = m {
                self.nicht_eingesetzt(vec![t], None);
            }
            return;
        };
        match m {
            Meldung::Stimme(s) => l.stimme = s,
            Meldung::Text(t) => l.wartet.push_back(Ankunft::Text(t)),
            Meldung::Aus(grund) => {
                l.an = false;
                l.wartet.push_back(Ankunft::Ende(grund));
            }
            Meldung::ModellFehlt => self.dialog_einreihen(Dialog::DiktatModell),
            Meldung::Stumm => self.melden(KEIN_TON.t(), true, None),
        }
    }

    /// Zeigt, was nicht auf die Seite konnte, bis es jemand kopiert oder den Dialog schließt.
    fn nicht_eingesetzt(&mut self, texte: Vec<String>, grund: Option<String>) {
        self.diktat.rest.extend(texte);
        if grund.is_some() {
            self.diktat.rest_grund = grund;
        }
        if self.dialog != Some(Dialog::DiktatRest) {
            self.dialog_einreihen(Dialog::DiktatRest);
        }
    }

    /// Vor einem Seitenwechsel oder Schließen: Mikrofon aus. Wird der Rest noch erkannt, wartet
    /// `was` darauf (`true`) – aber nur einmal, damit nichts das Schließen auf Dauer aufhält.
    /// Erkanntes, das hinter einem Dialog wartet, wird stattdessen gezeigt.
    pub fn diktat_vor_wechsel(&mut self, was: &Schliessen) -> bool {
        // Text, der noch hinter einem anderen Dialog wartet, vor dem Beenden zeigen. Steht er
        // schon da, geht das Beenden weiter.
        if *was == Schliessen::Fenster && self.dialoge_danach.contains(&Dialog::DiktatRest) {
            self.dialoge_danach.retain(|d| *d != Dialog::DiktatRest);
            if let Some(d) = self.dialog.replace(Dialog::DiktatRest) {
                self.dialoge_danach.insert(0, d);
            }
            return true;
        }
        let betrifft = self.diktat.lauf.as_ref().is_some_and(|l| match was {
            Schliessen::Fenster => true,
            Schliessen::Tab(t) | Schliessen::Wechseln { tab: t, .. } => *t == l.tab,
        });
        if !betrifft {
            return false;
        }
        self.mikrofon_aus();
        let zweimal = self.diktat.danach.as_ref() == Some(was);
        if let Some(l) = self.diktat.lauf.as_mut() {
            let fertig = l.wartet.iter().any(|a| matches!(a, Ankunft::Ende(_)));
            if !l.wartet.is_empty() && (fertig || zweimal) {
                let mut rest = Vec::new();
                let mut grund = None;
                for a in l.wartet.drain(..) {
                    match a {
                        Ankunft::Text(t) => rest.push(t),
                        Ankunft::Ende(g) => {
                            rest.extend(texte(&l.zustand.abschliessen()));
                            grund = g;
                        }
                    }
                }
                if fertig {
                    self.diktat.lauf = None;
                }
                self.diktat.danach = None;
                if rest.is_empty() && grund.is_none() {
                    return false;
                }
                // vor den offenen Dialog, sonst sähe man nicht, was das Schließen aufhält
                if let Some(d) = self.dialog.take()
                    && d != Dialog::DiktatRest
                {
                    self.dialoge_danach.insert(0, d);
                }
                self.nicht_eingesetzt(rest, grund);
                return true;
            }
        }
        if zweimal {
            self.diktat.danach = None;
            return false;
        }
        self.diktat.danach = Some(was.clone());
        self.melden(REST.t(), false, None);
        true
    }

    fn diktat_platz(&mut self) -> Platz {
        let Some(l) = &self.diktat.lauf else {
            return Platz::Weg;
        };
        let (tab, rel) = (l.tab, l.rel.clone());
        let da = self.projekt().is_some_and(|t| {
            t.id == tab
                && t.workspace == Workspace::Abschreiben
                && t.offen.as_ref().is_some_and(|o| o.rel == rel)
        });
        if !da {
            Platz::Weg
        } else if self.navigierbar().is_none()
            || self.editor().is_some()
            || self.projekt().and_then(sperrgrund).is_some()
        {
            Platz::Warten
        } else {
            Platz::Da
        }
    }

    /// Nach jeder Nachricht: setzt Angekommenes ein, schaltet das Mikrofon aus, wenn die Seite
    /// nicht mehr vorn ist, und sagt dem Band Bescheid.
    pub(crate) fn diktat_abgleichen(&mut self) -> Task<Message> {
        let mut tasks = Vec::new();
        while self.diktat.lauf.is_some() {
            let platz = self.diktat_platz();
            if !matches!(platz, Platz::Da) && self.diktat.lauf.as_ref().is_some_and(|l| l.an) {
                self.mikrofon_aus();
            }
            // Ein Ende ohne Text (kein Sprachmodell) braucht die Seite nicht.
            let nur_ende = self.diktat.lauf.as_ref().is_some_and(|l| {
                matches!(l.wartet.front(), Some(Ankunft::Ende(_))) && !l.zustand.buchstabiert()
            });
            if matches!(platz, Platz::Warten) && !nur_ende {
                break;
            }
            let Some(l) = self.diktat.lauf.as_mut() else {
                break;
            };
            let Some(ankunft) = l.wartet.pop_front() else {
                break;
            };
            let aktionen = match &ankunft {
                Ankunft::Text(t) => auswerten(t, &mut l.zustand, &l.befehle, &self.diktat.klein),
                Ankunft::Ende(_) => l.zustand.abschliessen(),
            };
            let verloren = if matches!(platz, Platz::Weg) {
                match &ankunft {
                    // Auch der rohe Text ist besser als keiner.
                    Ankunft::Text(t) => vec![t.clone()],
                    Ankunft::Ende(_) => texte(&aktionen),
                }
            } else {
                let (task, verloren) = self.stueck_einsetzen(aktionen);
                tasks.push(task);
                verloren
            };
            if !verloren.is_empty() {
                self.mikrofon_aus();
                self.nicht_eingesetzt(verloren, None);
            }
            if let Ankunft::Ende(grund) = ankunft {
                self.diktat.lauf = None;
                let danach = self.diktat.danach.take();
                if !self.diktat.rest.is_empty() || (danach.is_some() && grund.is_some()) {
                    // Erst lesen: Der Seitenwechsel oder das Schließen geht beim nächsten Mal.
                    self.nicht_eingesetzt(Vec::new(), grund);
                } else {
                    if let Some(g) = grund {
                        self.melden(g, true, None);
                    }
                    if let Some(was) = danach {
                        if self.meldung.as_ref().is_some_and(|m| m.text == REST.t()) {
                            self.meldung = None;
                        }
                        tasks.push(self.nach_speichern(was));
                    }
                }
            }
        }
        if self.dialog != Some(Dialog::DiktatRest)
            && !self.dialoge_danach.contains(&Dialog::DiktatRest)
        {
            self.diktat.rest.clear();
            self.diktat.rest_grund = None;
        }
        let (stand, id) = match &self.diktat.lauf {
            Some(l) if l.an => (Anzeige::An { stimme: l.stimme }, l.tab),
            Some(l) => (Anzeige::Rest, l.tab),
            None => (Anzeige::Aus, 0),
        };
        for t in &mut self.tabs {
            if let Tab::Projekt(p) = t {
                p.diktat = if p.id == id { stand } else { Anzeige::Aus };
            }
        }
        Task::batch(tasks)
    }

    /// Setzt ein gesprochenes Stück ein: ein Rückgängig-Schritt, was davor getippt war ein eigener.
    /// Gibt auch die Texte zurück, die nicht auf die Seite gingen.
    fn stueck_einsetzen(&mut self, aktionen: Vec<Aktion>) -> (Task<Message>, Vec<String>) {
        let mut tasks = Vec::new();
        let Some(tab) = self.diktat.lauf.as_ref().map(|l| l.tab) else {
            return (Task::none(), texte(&aktionen));
        };
        let mut rest = aktionen.into_iter();
        let mut fehlt = Vec::new();
        if self.spiegel_pause_uebernehmen_in(tab) {
            let mut davor = self.vor_dem_stueck(tab);
            for a in rest.by_ref() {
                let ok = match &a {
                    Aktion::Text { text, anhaengen } => self.diktat_text(tab, text, *anhaengen),
                    Aktion::ZeileWeiter => self.zeilenende(),
                    Aktion::Tab => {
                        self.spiegel_zeichen(false);
                        true
                    }
                    Aktion::Unsicher => {
                        tasks.push(self.unsicher_werkzeug());
                        true
                    }
                    Aktion::Rueckgaengig => {
                        self.stueck_fertig(tab, davor);
                        self.stueck_zurueck(tab);
                        davor = self.vor_dem_stueck(tab);
                        true
                    }
                };
                if !ok {
                    fehlt.push(a);
                    break;
                }
            }
            self.stueck_fertig(tab, davor);
        }
        fehlt.extend(rest);
        (Task::batch(tasks), texte(&fehlt))
    }

    /// Zähler des Verlaufs, Fassung der Seite und Schreibmarke vor einem Stück.
    fn vor_dem_stueck(&mut self, tab: u64) -> (u64, u64, Option<Schreibmarke>) {
        match self.seite_von(tab) {
            Some(o) => {
                o.schritt_abschliessen();
                (o.verlauf.gemerkt(), o.revision, o.schreibmarke.clone())
            }
            None => (0, 0, None),
        }
    }

    fn stueck_fertig(&mut self, tab: u64, (seit, vorher, marke): (u64, u64, Option<Schreibmarke>)) {
        self.spiegel_pause_uebernehmen_in(tab);
        let Some(o) = self.seite_von(tab) else {
            return;
        };
        o.schritt_abschliessen();
        let schritt = o.verlauf.zusammenfassen(seit, SCHRITT.t());
        let (revision, versetzt) = (o.revision, o.schreibmarke != marke);
        if (schritt || versetzt)
            && let Some(l) = self.diktat.lauf.as_mut()
        {
            l.stuecke.push(Stueck {
                vorher,
                revision,
                marke,
                schritt,
            });
        }
    }

    /// „rückgängig“: nimmt das letzte Stück zurück, wenn sich die Seite seither nicht änderte.
    fn stueck_zurueck(&mut self, tab: u64) {
        let Some(letztes) = self.diktat.lauf.as_mut().and_then(|l| l.stuecke.pop()) else {
            self.melden(NICHTS_ZURUECK.t(), false, None);
            return;
        };
        let Some(o) = self.seite_von(tab) else {
            return;
        };
        if o.revision != letztes.revision {
            self.melden(SEITDEM_GEAENDERT.t(), false, None);
            if let Some(l) = self.diktat.lauf.as_mut() {
                l.stuecke.clear();
            }
            return;
        }
        if letztes.schritt {
            o.verlauf_anwenden(true);
        }
        o.auswahl = letztes
            .marke
            .as_ref()
            .filter(|m| m.schwebend.is_none())
            .map(|m| m.auswahl.marke.zeile);
        o.schreibmarke = letztes.marke;
        let revision = o.revision;
        // Nur wenn dazwischen niemand tippte; sonst gilt „rückgängig“ für das Stück davor nicht.
        if let Some(davor) = self.diktat.lauf.as_mut().and_then(|l| l.stuecke.last_mut())
            && davor.revision == letztes.vorher
        {
            davor.revision = revision;
        }
    }

    /// Text an der Schreibmarke mit den Leerzeichen, die er braucht. `false`: nicht eingesetzt.
    fn diktat_text(&mut self, tab: u64, text: &str, anhaengen: bool) -> bool {
        let Some(o) = self.seite_von(tab) else {
            return false;
        };
        let Some(sm) = o.schreibmarke.as_ref() else {
            return false;
        };
        let (davor, danach) = if sm.schwebend.is_some() {
            (None, None)
        } else {
            let a = sm.auswahl;
            let (von, bis) = (a.anker.min(a.marke), a.anker.max(a.marke));
            let s = anzeige(o);
            let zeichen = |zeile, pos: usize| klartext(&s, zeile).get(pos).copied();
            (
                von.pos.checked_sub(1).and_then(|p| zeichen(von.zeile, p)),
                zeichen(bis.zeile, bis.pos),
            )
        };
        let mut neu = String::new();
        if !anhaengen && davor.is_some_and(|c| !c.is_whitespace() && !"([„‚".contains(c)) {
            neu.push(' ');
        }
        neu.push_str(text);
        let vor_wort = danach.is_some_and(char::is_alphanumeric);
        if vor_wort {
            neu.push(' ');
        }
        let stand = |a: &mut App| Some(a.seite_von(tab)?.spiegel.zeile.as_ref()?.stand);
        let vorher = stand(self);
        self.spiegel_text(&neu, true);
        let nachher = stand(self);
        if nachher.is_none() || nachher == vorher {
            return false;
        }
        // Weiter geht es direkt hinter dem Diktierten.
        if vor_wort
            && let Some(sm) = self.seite_von(tab).and_then(|o| o.schreibmarke.as_mut())
            && sm.auswahl.marke.pos > 0
        {
            let mut m = sm.auswahl.marke;
            m.pos -= 1;
            sm.auswahl = auswahl_an(m);
        }
        true
    }

    fn modell_dialog_zu(&mut self) {
        if self.dialog == Some(Dialog::DiktatModell) {
            self.dialog = None;
        }
        self.dialoge_danach.retain(|d| *d != Dialog::DiktatModell);
    }

    fn modell_laden(&mut self) -> Task<Message> {
        self.dialog_einreihen(Dialog::DiktatModell);
        if self.diktat.laden.is_some() {
            return Task::none();
        }
        let abbrechen = Arc::new(AtomicBool::new(false));
        self.diktat.laden = Some(Laden {
            fortschritt: Fortschritt::Laden(0),
            abbrechen: abbrechen.clone(),
        });
        let ablage = self.arbeit_wurzel.with_file_name("modelle");
        let (sender, strom) = mpsc::unbounded();
        Task::batch([
            Task::run(strom, |f| Message::Diktat(DiktatNachricht::Fortschritt(f))),
            Task::perform(
                blockierend_ergebnis(move || {
                    modell::laden(&ablage, &abbrechen, |f| {
                        let _ = sender.unbounded_send(f);
                    })
                    .map(|_| ())
                    .map_err(|e| e.to_string())
                }),
                |r| Message::Diktat(DiktatNachricht::Geladen(r)),
            ),
        ])
    }
}

/// Die Texte darin, für die Meldung.
fn texte(aktionen: &[Aktion]) -> Vec<String> {
    aktionen
        .iter()
        .filter_map(|a| match a {
            Aktion::Text { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

/// Dialog mit dem Diktat, das nicht auf die Seite kam.
pub fn rest_dialog(app: &App) -> Element<'_, Message> {
    let d = &app.diktat;
    let mut inhalt = Column::new().spacing(10);
    if let Some(g) = &d.rest_grund {
        inhalt = inhalt.push(t(g.clone()));
    }
    let mut knoepfe = vec![knopf(
        tr!("Schließen", "Close"),
        Message::MenueSchliessen,
        d.rest.is_empty(),
    )];
    if !d.rest.is_empty() {
        let text = d.rest.join(" ");
        inhalt = inhalt
            .push(klein(tr!(
                "Das konnte nicht auf die Seite geschrieben werden:",
                "This could not be written to the page:"
            )))
            .push(t(text.clone()));
        knoepfe.push(knopf(
            tr!("Kopieren", "Copy"),
            Message::Diktat(DiktatNachricht::Kopieren(text)),
            true,
        ));
    }
    gestalt::dialog(
        tr!("Diktat", "Dictation"),
        None,
        scrollable(inhalt).into(),
        knoepfe,
        460.0,
        Message::MenueSchliessen,
    )
}

fn knopf(wort: &'static str, m: Message, haupt: bool) -> Element<'static, Message> {
    button(t(wort))
        .padding([7, 14])
        .style(if haupt {
            stil::knopf_primaer
        } else {
            stil::knopf
        })
        .on_press(m)
        .into()
}

/// Dialog „Sprachmodell laden“ mit Fortschritt.
pub fn modell_dialog(app: &App) -> Element<'_, Message> {
    let laden = |n| Message::Diktat(n);
    let (inhalt, knoepfe): (Element<'_, Message>, _) = match &app.diktat.laden {
        None => (
            t(trf!(
                "Zum Diktieren braucht Lesepult einmal ein Sprachmodell. Es wird aus dem Internet geladen ({} MB) und bleibt auf diesem Rechner. Was du sprichst, wird nur hier erkannt und nie gespeichert.", "Lesepult needs to download a speech model once before you can dictate. It comes from the internet ({} MB) and stays on this computer. What you say is recognized only here and never stored.",
                modell::MB
            ))
            .into(),
            vec![
                knopf(tr!("Nicht jetzt", "Not now"), Message::MenueSchliessen, false),
                knopf(tr!("Laden", "Download"), laden(DiktatNachricht::Laden), true),
            ],
        ),
        Some(l) => {
            let (was, mb) = match l.fortschritt {
                Fortschritt::Laden(mb) => (trf!("{mb} von {} MB geladen", "{mb} of {} MB downloaded", modell::MB), mb),
                Fortschritt::Auspacken => (
                    tr!("Wird geprüft und ausgepackt, das dauert etwa eine Minute …", "Checking and unpacking, this takes about a minute …").into(),
                    modell::MB,
                ),
            };
            (
                column![
                    t(was),
                    progress_bar(0.0..=modell::MB as f32, mb as f32).style(stil::fortschritt).girth(6),
                ]
                .spacing(10)
                .into(),
                vec![
                    knopf(tr!("Abbrechen", "Cancel"), laden(DiktatNachricht::LadenAbbrechen), false),
                    knopf(tr!("Im Hintergrund weiter", "Continue in background"), Message::MenueSchliessen, true),
                ],
            )
        }
    };
    gestalt::dialog(
        tr!("Sprachmodell laden", "Download speech model"),
        Some(tr!(
            "Parakeet TDT 0.6B v3 von NVIDIA (Lizenz CC BY 4.0), geladen von GitHub (Projekt sherpa-onnx).",
            "Parakeet TDT 0.6B v3 by NVIDIA (licence CC BY 4.0), downloaded from GitHub (sherpa-onnx project)."
        )),
        inhalt,
        knoepfe,
        460.0,
        Message::MenueSchliessen,
    )
}

/// Gesprochene Befehle für die Einstellungen (mitgeliefert: `lesepult-diktat/daten/befehle.json`).
pub const BEFEHLE: &[(&str, sprache::Wort)] = &[
    (
        "Punkt, Komma, Doppelpunkt, Strichpunkt, Fragezeichen, Ausrufezeichen, Bindestrich, Anführungszeichen, Klammer auf, Klammer zu",
        sprache::Wort::neu(
            "das Zeichen; Satzzeichen immer ansagen",
            "the character; always say the punctuation",
        ),
    ),
    (
        "neue Zeile",
        sprache::Wort::neu("weiter in der nächsten Zeile", "continue in the next line"),
    ),
    (
        "Einrückung",
        sprache::Wort::neu("Abstand zur nächsten Spalte", "gap to the next column"),
    ),
    (
        "unsicher",
        sprache::Wort::neu(
            "das letzte Wort als unsicher markieren",
            "mark the last word as unclear",
        ),
    ),
    (
        "rückgängig",
        sprache::Wort::neu(
            "das zuletzt Gesprochene zurücknehmen",
            "take back what was said last",
        ),
    ),
    (
        "buchstabieren … fertig",
        sprache::Wort::neu(
            "Buchstabe für Buchstabe („ha ö ess ell“)",
            "letter by letter (“ha ö ess ell”)",
        ),
    ),
    (
        "wörtlich Komma",
        sprache::Wort::neu("das Wort selbst schreiben", "write the word itself"),
    ),
];

/// Der Zusatz „Diktat“: nur die Seite in den Einstellungen, der Rest steht oben.
#[derive(Debug, Default)]
pub struct DiktatZusatz;

impl Zusatz for DiktatZusatz {
    fn id(&self) -> ZusatzId {
        ZusatzId::Diktat
    }

    fn name(&self) -> &'static str {
        tr!("Diktat", "Dictation")
    }

    fn einstellungen<'a>(&'a self, _k: &Kontext<'a>) -> Option<Element<'a, Message>> {
        let liste = BEFEHLE.iter().fold(Column::new().spacing(10), |c, (s, w)| {
            c.push(
                row![
                    container(text(*s).size(13)).width(Length::FillPortion(1)),
                    container(klein(w.t())).width(Length::FillPortion(1)),
                ]
                .spacing(12),
            )
        });
        Some(
            scrollable(
                column![
                    t(trf!(
                        "In „Abschreiben“ auf das Mikrofon klicken oder {} drücken, sprechen und kurz Pause machen: Dann erscheint der Text an der Schreibmarke.", "In “Transcribe”, click the microphone or press {}, speak and pause briefly: the text then appears at the cursor.",
                        hilfe::taste(hilfe::DIKTAT.t())
                    )),
                    gestalt::halbfett(tr!("Gesprochene Befehle", "Voice commands (in German)"), 15),
                    liste,
                    klein(tr!("Der Ton bleibt auf diesem Rechner und wird nicht gespeichert. Erkennung: Parakeet TDT 0.6B v3 von NVIDIA (CC BY 4.0) mit sherpa-onnx (Apache 2.0).", "The sound stays on this computer and is not stored. Recognition: Parakeet TDT 0.6B v3 by NVIDIA (CC BY 4.0) with sherpa-onnx (Apache 2.0).")),
                ]
                .spacing(14),
            )
            .into(),
        )
    }

    fn update(&mut self, _n: ZusatzNachricht, _k: &mut KontextMut<'_>) -> Task<Message> {
        Task::none()
    }
}
