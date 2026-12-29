//! Nachladen, was anderswo geändert wurde (KI über `--mcp`, anderer Rechner, Werkzeug).
//!
//! Die offene Seite nur, wenn hier nichts Eigenes offen ist: sonst entscheidet wie bisher der
//! Konfliktdialog beim Speichern ([`crate::konflikt`]). Für alles andere im Projekt (übrige und
//! neue Seiten, Antworten und Vorschläge in „Aufbereiten“) genügt ein Blick auf Änderungszeit und
//! Größe; gelesen wird nur, was sich geändert hat.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use iced::Task;
use lesepult_kern::aufbereiten::antworten::antwortdateien;
use lesepult_kern::datei::mit_frist_ergebnis;
use lesepult_kern::eintragsarten::Arten;
use lesepult_kern::merkzettel;
use lesepult_kern::ort::{self, Projekt};
use lesepult_kern::seite::Seite;

use crate::app::{App, Message, Tab};
use crate::diktat::Anzeige;
use crate::inspektor::Puffer;
use crate::inspektor_seite::zahl_js;
use crate::projekt::{Leser, ProjektTab, seite_lesen};
use crate::pruefen::{OffeneSeite, wiederfinden};
use crate::speicherdienst::SpeicherStatus;
use crate::task::blockierend;

/// So oft wird nachgesehen.
pub const TAKT: Duration = Duration::from_secs(3);
/// So oft wird das ganze Projekt angesehen.
pub const TAKT_PROJEKT: Duration = Duration::from_secs(5);
/// So viele geänderte Seiten werden auf einmal gelesen, der Rest beim nächsten Mal.
const AUF_EINMAL: usize = 100;
const SCHRITT: sprache::Wort = sprache::Wort::neu("Anderswo geändert", "Changed elsewhere");
pub const NACHGELADEN: sprache::Wort = sprache::Wort::neu(
    "Die Seite wurde anderswo geändert und neu geladen.",
    "The page was changed elsewhere and has been reloaded.",
);

impl App {
    /// Der aktive Tab, wenn seine offene Seite nachgeladen werden darf.
    pub(crate) fn platte_pruefbar(&self) -> Option<&ProjektTab> {
        let Some(Tab::Projekt(t)) = self.tabs.get(self.aktiv) else {
            return None;
        };
        let o = t.offen.as_ref()?;
        let frei = !o.geaendert
            && o.unterwegs.is_none()
            && o.faellig.is_none()
            && o.ausstehend.is_none()
            && matches!(
                o.speicher,
                SpeicherStatus::Sauber | SpeicherStatus::Gespeichert(_)
            )
            && o.editor.is_none()
            && o.spiegel.zeile.is_none()
            && !o.halbes()
            && self.menue.is_none()
            && !o.notfassung
            && !o.notablage_offen
            && t.oeffnet.is_none()
            && t.diktat == Anzeige::Aus
            && self.dialog.is_none()
            && !self.schreiber_laeuft(&(t.notablage_name(), o.rel.clone()));
        (frei && o.stand.is_some()).then_some(t)
    }

    pub(crate) fn platte_pruefen(&mut self) -> Task<Message> {
        // Antwortet der Speicherort nicht, wartet nur ein Leser.
        if Arc::strong_count(&self.platte_liest) > 1 {
            return Task::none();
        }
        let Some(t) = self.platte_pruefbar() else {
            return Task::none();
        };
        let Some(o) = t.offen.as_ref() else {
            return Task::none();
        };
        let Some(pfad) = t.pfad(&o.rel) else {
            return Task::none();
        };
        let (tab, rel, revision, stand) = (t.id, o.rel.clone(), o.revision, o.stand.clone());
        let (frist, leser) = (t.frist, t.leser.clone());
        // Der Lesethread hält `laeuft`, bis er wirklich fertig ist, nicht nur bis zur Frist.
        let laeuft = self.platte_liest.clone();
        let leser: Leser = Arc::new(move |p| {
            let _laeuft = &laeuft;
            leser(p)
        });
        Task::perform(
            blockierend(move || {
                // Nicht lesbar (weg, gesperrt, halb synchronisiert): beim nächsten Mal wieder.
                seite_lesen(&pfad, frist, leser)
                    .ok()
                    .filter(|(_, s)| Some(s) != stand.as_ref())
                    .map(Box::new)
            }),
            move |ergebnis| Message::PlatteGelesen {
                tab,
                rel: rel.clone(),
                revision,
                ergebnis: ergebnis.ok().flatten(),
            },
        )
    }

    pub(crate) fn platte_gelesen(
        &mut self,
        tab: u64,
        rel: String,
        revision: u64,
        ergebnis: Option<Box<(Seite, String)>>,
    ) -> Task<Message> {
        let Some(neu) = ergebnis else {
            return Task::none();
        };
        // Inzwischen hier geändert oder gewechselt: nichts anfassen.
        let gilt = self.platte_pruefbar().is_some_and(|t| {
            t.id == tab
                && t.offen
                    .as_ref()
                    .is_some_and(|o| o.rel == rel && o.revision == revision)
        });
        if !gilt {
            return Task::none();
        }
        let (seite, stand) = *neu;
        let Some(o) = self.tab_mit_id(tab).and_then(|t| t.offen.as_mut()) else {
            return Task::none();
        };
        let alt = o.seite.clone();
        let mut verlauf = std::mem::take(&mut o.verlauf);
        let sitzung = o.spiegel.sitzung.take();
        let (_, foto) = self.fassung_einsetzen(tab, &rel, seite, stand);
        if let Some(o) = self.tab_mit_id(tab).and_then(|t| t.offen.as_mut()) {
            verlauf.nachgeladen(alt.clone(), SCHRITT.t());
            o.verlauf = verlauf;
            // Die Sitzung in einer Zeile geht weiter, wenn die Zeile dieselbe blieb.
            o.spiegel.sitzung = sitzung.and_then(|mut s| {
                let i = s.zeile?;
                let j = wiederfinden(&alt, &o.seite, i)?;
                let (vorher, jetzt) = (alt.zeile(i)?, o.seite.zeile(j)?);
                if vorher.get("text") != jetzt.get("text") {
                    return None;
                }
                s.zeile = Some(j);
                s.id = jetzt.get("id").and_then(|v| v.as_str()).map(str::to_owned);
                Some(s)
            });
        }
        // Einen Fehler oder eine Meldung mit Knopf nicht verdrängen.
        if !self
            .meldung
            .as_ref()
            .is_some_and(|m| m.fehler || m.aktion.is_some())
        {
            self.melden(NACHGELADEN.t(), false, None);
        }
        foto
    }
}

/// Änderungszeit und Größe.
type Marke = (SystemTime, u64);
type Marken = HashMap<PathBuf, Marke>;

/// Was beim letzten Blick auf der Platte stand.
#[derive(Debug)]
pub(crate) struct Platte {
    /// `None`: noch nie nachgesehen.
    marken: Option<Marken>,
    /// Seitdem ist das Projekt offen; vor dem ersten Blick zählt, was danach geändert wurde.
    seit: SystemTime,
}

impl Default for Platte {
    fn default() -> Platte {
        Platte {
            marken: None,
            seit: SystemTime::now(),
        }
    }
}

impl Platte {
    fn geaendert(&self, pfad: &Path, neu: &Marke) -> bool {
        match &self.marken {
            Some(m) => m.get(pfad) != Some(neu),
            None => neu.0 >= self.seit,
        }
    }
}

/// Was ein Blick auf das Projekt ergab.
#[derive(Debug, Clone)]
pub struct Abgleich {
    dateien: Vec<(String, PathBuf)>,
    marken: Marken,
    seiten: Vec<(String, Seite, String)>,
    /// Antworten, Regeln oder Vorschläge sind anders; das sind ihre Dateien.
    antworten: Option<Vec<PathBuf>>,
    /// Merkzettel sind anders.
    zettel: bool,
    /// Die Eintragsarten sind anders.
    arten: Option<Arten>,
}

fn marke(pfad: &Path) -> Option<Marke> {
    let m = std::fs::metadata(pfad).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// Alle Seiten-, Antwort- und Zetteldateien mit ihren Marken.
type Blick = (Vec<(String, PathBuf)>, Vec<PathBuf>, Vec<PathBuf>, Marken);

fn ansehen(p: &Projekt) -> Option<Blick> {
    let dateien = ort::seitendateien(p).ok()?;
    let antworten = antwortdateien(p).ok()?;
    let zettel = merkzettel::dateien(&p.daten).ok()?;
    let pfade = dateien.iter().map(|(_, p)| p);
    let pfade = pfade.chain(&antworten).chain(&zettel);
    let marken = pfade.filter_map(|p| Some((p.clone(), marke(p)?))).collect();
    Some((dateien, antworten, zettel, marken))
}

impl App {
    /// Der aktive Tab, wenn sein Projekt fertig geladen ist und gerade kein Dialog offen ist
    /// (der etwa Fundstellen im bisherigen Stand zeigt) und „Aufbereiten“ nichts schreibt.
    pub(crate) fn projekt_pruefbar(&self) -> Option<&ProjektTab> {
        let Some(Tab::Projekt(t)) = self.tabs.get(self.aktiv) else {
            return None;
        };
        let frei = t.laedt.is_none()
            && self.dialog.is_none()
            && self.lauf.is_none()
            && t.aufbereiten.ausstehend().is_none();
        frei.then_some(t)
    }

    pub(crate) fn projekt_pruefen(&mut self) -> Task<Message> {
        if Arc::strong_count(&self.projekt_liest) > 1 {
            return Task::none();
        }
        let Some(t) = self.projekt_pruefbar() else {
            return Task::none();
        };
        let (tab, frist, p) = (t.id, t.frist, t.projekt.clone());
        let offen = t.offen.as_ref().map(|o| o.rel.clone());
        let bekannt: HashSet<String> = t.dateien().map(str::to_owned).collect();
        let alt = Platte {
            marken: t.platte.marken.clone(),
            seit: t.platte.seit,
        };
        let laeuft = self.projekt_liest.clone();
        let (l, leser) = (laeuft.clone(), t.leser.clone());
        let leser: Leser = Arc::new(move |p| {
            let _laeuft = &l;
            leser(p)
        });
        Task::perform(
            blockierend(move || {
                let blick = mit_frist_ergebnis(frist, move || {
                    let _laeuft = &laeuft;
                    // Halb synchronisiert: beim nächsten Mal wieder.
                    let arten = Arten::laden(&p.daten);
                    let arten = (arten.fehler.is_none() && arten != *p.arten).then_some(arten);
                    ansehen(&p).map(|b| (b, arten))
                });
                let ((dateien, antworten, zettel, mut marken), arten) = blick.ok().flatten()?;
                // Der Ordner ist gerade nicht da (Netzlaufwerk): nichts daraus schließen.
                if dateien.is_empty() && !bekannt.is_empty() {
                    return None;
                }
                let anders = |pfad: &PathBuf| match marken.get(pfad) {
                    Some(m) => alt.geaendert(pfad, m),
                    None => alt.marken.as_ref().is_some_and(|m| m.contains_key(pfad)),
                };
                let zettel = zettel.iter().any(anders);
                let antworten = antworten.iter().any(anders).then_some(antworten);
                let mut faellig: Vec<_> = dateien
                    .iter()
                    .filter(|(rel, pfad)| bekannt.contains(rel) && anders(pfad))
                    .cloned()
                    .collect();
                // Die offene Seite hat ihr eigenes Nachladen; danach ist sie hier wieder dran.
                faellig.retain(|(rel, pfad)| {
                    let hier = offen.as_ref() == Some(rel);
                    if hier {
                        marken.remove(pfad);
                    }
                    !hier
                });
                let mut seiten = Vec::new();
                let mut weiter = true;
                for (i, (rel, pfad)) in faellig.into_iter().enumerate() {
                    let gelesen = (weiter && i < AUF_EINMAL)
                        .then(|| seite_lesen(&pfad, frist, leser.clone()).ok())
                        .flatten();
                    match gelesen {
                        Some((s, stand)) => seiten.push((rel, s, stand)),
                        // Nicht lesbar (gesperrt, halb synchronisiert): beim nächsten Mal wieder.
                        None => {
                            marken.remove(&pfad);
                            weiter &= Arc::strong_count(&leser) == 1;
                        }
                    }
                }
                Some(Box::new(Abgleich {
                    dateien,
                    marken,
                    seiten,
                    antworten,
                    zettel,
                    arten,
                }))
            }),
            move |ergebnis| Message::ProjektGeprueft {
                tab,
                ergebnis: ergebnis.ok().flatten(),
            },
        )
    }

    pub(crate) fn projekt_geprueft(
        &mut self,
        tab: u64,
        ergebnis: Option<Box<Abgleich>>,
    ) -> Task<Message> {
        let Some(neu) = ergebnis else {
            return Task::none();
        };
        // Inzwischen gewechselt oder ein Dialog offen: beim nächsten Mal wieder.
        let Some(t) = self.projekt_pruefbar().filter(|t| t.id == tab) else {
            return Task::none();
        };
        let Abgleich {
            dateien,
            mut marken,
            mut seiten,
            antworten,
            zettel,
            arten,
        } = *neu;
        let name = t.notablage_name();
        // Hier inzwischen geöffnet, oder das Speichern läuft noch: Der Stand hier ist neuer.
        seiten.retain(|(rel, _, _)| {
            let hier = t.offen.as_ref().is_some_and(|o| o.rel == *rel)
                || t.oeffnet.as_ref() == Some(rel)
                || self.schreiber_laeuft(&(name.clone(), rel.clone()));
            if hier && let Some(p) = t.pfad(rel) {
                marken.remove(&p);
            }
            !hier
        });
        let ladbar = App::antworten_ladbar(t);
        let laden = antworten.is_some() && ladbar;
        if let (Some(pfade), false) = (antworten, laden) {
            // Gerade wird geschrieben oder geladen: Die alten Marken bleiben bis zum nächsten Mal.
            for p in pfade {
                match t.platte.marken.as_ref().and_then(|m| m.get(&p)) {
                    Some(m) => marken.insert(p, *m),
                    None => marken.remove(&p),
                };
            }
        }
        let Some(t) = self.tab_mit_id(tab) else {
            return Task::none();
        };
        t.platte.marken = Some(marken);
        let mut anders = false;
        for (rel, seite, stand) in seiten {
            if t.bestand.get(&rel) != Some(&seite) {
                t.gelesen(rel, Ok((seite, stand)));
                anders = true;
            }
        }
        t.dateien_ergaenzen(dateien);
        let mut tasks = vec![t.lesen_starten()];
        if anders {
            tasks.push(self.karten_vorschauen(tab));
        }
        if zettel && let Some(t) = self.tab_mit_id(tab) {
            tasks.push(crate::merkzettel::laden(t));
        }
        if let Some(a) = arten {
            tasks.push(self.arten_setzen(tab, a));
        }
        if laden {
            tasks.push(self.antworten_nachladen(tab));
        }
        Task::batch(tasks)
    }
}

impl OffeneSeite {
    /// Steht hier etwas, das noch nicht in der Seite ist: halb Getipptes, ein offenes Menü,
    /// ein Entwurf, eine laufende Erkennung?
    fn halbes(&self) -> bool {
        let i = &self.inspektor_zustand;
        !i.eigene.is_empty()
            || i.menue
            || i.quelltext
                .as_ref()
                .is_some_and(|q| q.inhalt.text().trim_end_matches('\n') != q.basis)
            || i.puffer.iter().any(|(p, (t, _))| match p {
                Puffer::Y(z) | Puffer::X(z, _) => self.auswahl == Some(*z) && zahl_js(t).is_none(),
                Puffer::Lesarten(..) | Puffer::Stopps => false,
            })
            || self.spiegel.menue.is_some()
            || self.feld_menue.is_some()
            || self.zuschnitt_entwurf.is_some()
            || self.felder_vorschau.is_some()
            || self.erkennung.is_some()
            || self.rahmen_erkennung.is_some()
    }
}
