//! Projektdatei der Hausgeschichte: wählen, merken und im Hintergrund lesen (nie ändern).

use std::path::PathBuf;
use std::sync::Arc;

use iced::Task;
use lesepult_kern::aufbereiten::besitzer::{Besitzerbestand, aus_projektdatei};
use lesepult_kern::aufbereiten::namenshilfe::{Haushilfe, fuer_stelle};
use lesepult_kern::datei::mit_frist_ergebnis;

use super::fragen::datum_lang;
use super::{AufbereitenNachricht as N, senden};
use crate::app::{App, Message, Workspace};
use crate::projekt::ProjektTab;
use crate::task::blockierend_ergebnis;

#[derive(Debug, Clone, Default)]
pub(super) struct Hausdatei {
    pfad: Option<PathBuf>,
    pub(super) bestand: Option<Arc<Besitzerbestand>>,
    /// Zeitstempel des letzten Lesens (`JJJJMMTT-HHMMSS`).
    gelesen: Option<String>,
    /// „heute, 14:05“
    pub(super) zeit: String,
}

impl Hausdatei {
    pub(super) fn pfad(&self) -> Option<&std::path::Path> {
        self.pfad.as_deref()
    }

    /// Name der Projektdatei ohne Ordner.
    pub(super) fn name(&self) -> Option<String> {
        let n = self.pfad.as_ref()?.file_name()?;
        Some(n.to_string_lossy().into_owned())
    }

    pub(super) fn zeit_auffrischen(&mut self, jetzt: &str) {
        self.zeit = self
            .gelesen
            .as_deref()
            .and_then(|g| lesezeit(g, jetzt))
            .unwrap_or_default();
    }
}

/// „heute, 14:05“ oder „4. Dezember 2026, 14:05“
pub(super) fn lesezeit(gelesen: &str, jetzt: &str) -> Option<String> {
    let teil = |von: usize, bis: usize| gelesen.get(von..bis);
    let uhr = format!("{}:{}", teil(9, 11)?, teil(11, 13)?);
    let tag = if teil(0, 8) == jetzt.get(0..8) {
        tr!("heute", "today").into()
    } else {
        datum_lang(&format!("{}-{}-{}", teil(0, 4)?, teil(4, 6)?, teil(6, 8)?))
    };
    Some(format!("{tag}, {uhr}"))
}

fn lesen(
    pfad: PathBuf,
    frist: std::time::Duration,
    danach: impl Fn(Result<Arc<Besitzerbestand>, String>) -> N + Send + 'static,
) -> Task<Message> {
    Task::perform(
        blockierend_ergebnis(move || {
            mit_frist_ergebnis(frist, move || aus_projektdatei(&pfad))
                .map_err(|_| {
                    tr!(
                        "Der Speicherort antwortet nicht.",
                        "The storage location does not respond."
                    )
                    .to_string()
                })?
                .map(Arc::new)
        }),
        move |r| senden(danach(r)),
    )
}

/// Was die Hausgeschichte zur `k`-ten unsicheren Stelle der Zeile `zi` der offenen Seite kennt.
pub fn hilfe(tab: &ProjektTab, zi: usize, k: usize) -> Option<Haushilfe> {
    let a = &tab.aufbereiten;
    let o = tab.offen.as_ref()?;
    let bestand = a.haus.bestand.as_ref()?;
    fuer_stelle(&a.fassung()?.eintraege, &o.rel, &o.seite, zi, k, bestand)
}

impl App {
    pub(super) fn haus_waehlen(&self, danach: fn(u64, Option<PathBuf>) -> N) -> Task<Message> {
        let Some(t) = self.projekt() else {
            return Task::none();
        };
        let tab = t.id;
        let start = self
            .einstellungen
            .hausgeschichte(&t.projekt.daten)
            .and_then(|p| p.parent())
            .map(PathBuf::from);
        Task::perform(
            async move {
                let mut d = rfd::AsyncFileDialog::new()
                    .set_title(tr!(
                        "Projektdatei der Hausgeschichte wählen",
                        "Choose the Hausgeschichte project file"
                    ))
                    .add_filter(tr!("Hausgeschichte", "Hausgeschichte"), &["hausgeschichte"]);
                if let Some(s) = start {
                    d = d.set_directory(s);
                }
                d.pick_file().await.map(|h| h.path().to_path_buf())
            },
            move |p| senden(danach(tab, p)),
        )
    }

    pub(super) fn haus_nachricht(&mut self, n: N) -> Task<Message> {
        match n {
            N::HausWaehlen => return self.haus_waehlen(N::HausGewaehlt),
            N::HausGewaehlt(tab, Some(pfad)) => return self.haus_gewaehlt(tab, pfad, false),
            N::HausGelesen {
                tab,
                pfad,
                gewaehlt,
                automatisch,
                ergebnis,
            } => return self.haus_gelesen(tab, pfad, (gewaehlt, automatisch), ergebnis),
            N::HausEntfernen => {
                if let Some(daten) = self.projekt().map(|t| t.projekt.daten.clone()) {
                    self.einstellungen.hausgeschichte_merken(&daten, None);
                    return self.einstellungen_speichern();
                }
            }
            N::KiNachschlagen(an) => {
                if let Some(daten) = self.projekt().map(|t| t.projekt.daten.clone()) {
                    self.einstellungen.ki_nachschlagen_merken(&daten, an);
                    return self.einstellungen_speichern();
                }
            }
            _ => {}
        }
        Task::none()
    }

    /// Liest die gewählte Projektdatei; gemerkt wird sie erst, wenn das gelingt. `automatisch`:
    /// Dann beginnt auch das automatische Übergeben.
    pub(super) fn haus_gewaehlt(
        &mut self,
        tab: u64,
        pfad: PathBuf,
        automatisch: bool,
    ) -> Task<Message> {
        let Some(t) = self.tab_mit_id(tab) else {
            return Task::none();
        };
        lesen(pfad.clone(), t.frist, move |ergebnis| N::HausGelesen {
            tab,
            pfad: pfad.clone(),
            gewaehlt: true,
            automatisch,
            ergebnis,
        })
    }

    fn haus_gelesen(
        &mut self,
        tab: u64,
        pfad: PathBuf,
        (gewaehlt, automatisch): (bool, bool),
        ergebnis: Result<Arc<Besitzerbestand>, String>,
    ) -> Task<Message> {
        let jetzt = self.uhr.stempel();
        let Some(t) = self.tab_mit_id(tab) else {
            return Task::none();
        };
        let daten = t.projekt.daten.clone();
        let h = &mut t.aufbereiten.haus;
        // Inzwischen gilt eine andere Datei.
        if !gewaehlt && h.pfad.as_ref() != Some(&pfad) {
            return Task::none();
        }
        match ergebnis {
            Ok(b) => {
                h.pfad = Some(pfad.clone());
                h.gelesen = Some(jetzt);
                if h.bestand.as_ref() != Some(&b) {
                    h.bestand = Some(b);
                    t.aufbereiten.veraltet = true;
                }
                if gewaehlt {
                    let name = pfad.file_name().unwrap_or_default().to_string_lossy();
                    let text = trf!("Hausgeschichte: {name}", "Hausgeschichte: {name}");
                    self.einstellungen.hausgeschichte_merken(&daten, Some(pfad));
                    if automatisch {
                        self.einstellungen
                            .uebergabe_automatisch_merken(&daten, true);
                    }
                    self.melden(text, false, None);
                    return self.einstellungen_speichern();
                }
            }
            Err(e) => self.melden(
                trf!(
                    "Die Hausgeschichte ist nicht geladen: {e}",
                    "Hausgeschichte is not loaded: {e}"
                ),
                true,
                Some((
                    tr!("Datei wählen …", "Choose file …"),
                    senden(N::HausWaehlen),
                )),
            ),
        }
        Task::none()
    }

    /// Liest die gemerkte Projektdatei, sobald eine Seite offen ist oder automatisch übergeben
    /// wird; mit ihr wird auch ohne
    /// Besuch in „Aufbereiten“ gerechnet.
    pub(super) fn haus_abgleichen(&mut self, tab: u64) -> Task<Message> {
        let Some(t) = self.tab_mit_id(tab) else {
            return Task::none();
        };
        if !Workspace::fuer(t).contains(&Workspace::Eintragen)
            || (t.offen.is_none() && !t.aufbereiten.aktiv && !t.aufbereiten.uebergabe.automatisch())
        {
            return Task::none();
        }
        let daten = t.projekt.daten.clone();
        let soll = self.einstellungen.hausgeschichte(&daten).cloned();
        let Some(t) = self.tab_mit_id(tab) else {
            return Task::none();
        };
        let a = &mut t.aufbereiten;
        let laden = if a.haus.pfad == soll {
            Task::none()
        } else {
            a.veraltet |= a.haus.bestand.is_some();
            a.haus = Hausdatei {
                pfad: soll,
                ..Hausdatei::default()
            };
            self.haus_neu_lesen(tab)
        };
        let beginnt = self
            .tab_mit_id(tab)
            .is_some_and(|t| !t.aufbereiten.aktiv && t.aufbereiten.haus.bestand.is_some());
        if beginnt {
            return Task::batch([laden, self.aufbereiten_oeffnen(tab)]);
        }
        laden
    }

    /// Liest die Projektdatei (wieder); die Hausgeschichte kann sie geändert haben.
    pub(super) fn haus_neu_lesen(&mut self, tab: u64) -> Task<Message> {
        let Some(t) = self.tab_mit_id(tab) else {
            return Task::none();
        };
        let Some(pfad) = t.aufbereiten.haus.pfad.clone() else {
            return Task::none();
        };
        lesen(pfad.clone(), t.frist, move |ergebnis| N::HausGelesen {
            tab,
            pfad: pfad.clone(),
            gewaehlt: false,
            automatisch: false,
            ergebnis,
        })
    }
}

/// Wer laut Hausgeschichte in einem Haus genannt ist: „Michael Günter, Müller, 1801–1817“.
pub(super) fn im_haus(b: &Besitzerbestand, nummer: &str) -> Vec<String> {
    b.personen()
        .filter_map(|p| {
            let hier = || p.nennungen.iter().filter(|n| n.nummer == nummer);
            hier().next()?;
            let jahre = || hier().flat_map(|n| [n.von, n.bis]).flatten();
            let zeit = jahre().min().zip(jahre().max()).map(|(von, bis)| {
                if von == bis {
                    von.to_string()
                } else {
                    format!("{von}–{bis}")
                }
            });
            let teile = [Some(p.name()), p.beruf.clone(), p.zusatz.clone(), zeit];
            Some(teile.into_iter().flatten().collect::<Vec<_>>().join(", "))
        })
        .collect()
}
