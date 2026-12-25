//! Die offene Seite nachladen, wenn sie anderswo geändert wurde (KI über `--mcp`, anderer
//! Rechner, Werkzeug). Nur wenn hier nichts Eigenes offen ist: sonst entscheidet wie bisher der
//! Konfliktdialog beim Speichern ([`crate::konflikt`]).

use std::sync::Arc;
use std::time::Duration;

use iced::Task;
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
const SCHRITT: &str = "Anderswo geändert";
pub const NACHGELADEN: &str = "Die Seite wurde anderswo geändert und neu geladen.";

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
            verlauf.nachgeladen(alt.clone(), SCHRITT);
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
            self.melden(NACHGELADEN, false, None);
        }
        foto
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
            || self.spiegel.lesarten.is_some()
            || self.spiegel.menue.is_some()
            || self.feld_menue.is_some()
            || self.zuschnitt_entwurf.is_some()
            || self.felder_vorschau.is_some()
            || self.erkennung.is_some()
            || self.rahmen_erkennung.is_some()
    }
}
