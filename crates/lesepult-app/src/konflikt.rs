//! Konflikt beim Speichern: Die Datei wurde seit dem Laden anderswo geändert
//! (`SpeicherFehler::Konflikt`, pruefen.py:138 und 731-732, Antwort 409). Ersetzt das
//! `confirm()` von pruefen.html:1035-1040. Nie wird still überschrieben.
//!
//! Das Speichern der Seite pausiert (`SpeicherStatus::Konflikt`), die Notablage bleibt,
//! und der Dialog bietet drei Wege:
//! * **Neue Fassung laden:** erst meine Fassung als
//!   `_sicherung/<Ordner>/<Name>.<Zeit>.meine.json` sichern (`als_kopie_sichern`), dann
//!   die Fassung der Platte laden. Scheitert das Sichern, wird nichts geladen. Wurde
//!   inzwischen weiter bearbeitet, wird auch nichts geladen (der Dialog kommt wieder).
//! * **Meine Fassung behalten:** nur nach zweiter Bestätigung; der `stand` der Platte wird
//!   im Hintergrund neu gelesen und ist die Erwartung, dann wird gespeichert (der Kern legt
//!   die fremde Fassung vorher in `_sicherung`).
//! * **Später:** weiter bearbeiten, Speichern bleibt pausiert, der Status zeigt „Konflikt“.

use std::path::PathBuf;

use iced::widget::{button, column};
use iced::{Element, Task};
use lesepult_kern::datei::mit_frist_ergebnis;
use lesepult_kern::felder::drehung;
use lesepult_kern::format::stand_datei;
use lesepult_kern::ids;
use lesepult_kern::seite::Seite;
use lesepult_kern::speichern::als_kopie_sichern;

use crate::app::{App, Dialog, Message};
use crate::projekt::seite_lesen;
use crate::speicherdienst::SpeicherStatus;
use crate::task::blockierend;
use gestalt::{hinweis, klein, stil, t};

/// Erklärung im Dialog (pruefen.html:1037).
pub const KONFLIKT_TEXT: sprache::Wort = sprache::Wort::neu(
    "Diese Seite wurde inzwischen anderswo geändert (am Speicherort oder durch ein Werkzeug).",
    "This page has been changed elsewhere in the meantime (at the storage location or by a tool).",
);

/// Zusatz der Sicherung meiner Fassung vor „Neue Fassung laden“.
pub const MEINE: &str = "meine";

impl App {
    /// Tab des offenen Konfliktdialogs.
    fn konflikt_tab(&self) -> Option<u64> {
        match self.dialog {
            Some(Dialog::Konflikt { tab, .. }) => Some(tab),
            _ => None,
        }
    }

    /// Zeigt den Konfliktdialog des Tabs, wenn seine Seite im Konflikt ist.
    pub(crate) fn konflikt_zeigen(&mut self, tab: u64) {
        let konflikt = self
            .tab_mit_id(tab)
            .and_then(|t| t.offen.as_ref())
            .is_some_and(|o| o.speicher == SpeicherStatus::Konflikt);
        if konflikt {
            self.dialog = Some(Dialog::Konflikt {
                tab,
                bestaetigen: false,
            });
        }
    }

    /// „Neue Fassung laden“: meine Fassung sichern, dann neu lesen (im Hintergrund).
    pub(crate) fn konflikt_neu_laden(&mut self) -> Task<Message> {
        let Some(tab) = self.konflikt_tab() else {
            return Task::none();
        };
        self.dialog = None;
        // R55: erst die Zeile im Feld übernehmen (sie kommt so in „meine Fassung“). Geht
        // das nicht, wartet das Neuladen; der Editor bleibt mit seinem Text.
        if !self.editor_uebernehmen_in(tab) {
            if let Some(m) = self.meldung.as_mut() {
                m.aktion = Some((
                    tr!("Konflikt", "Conflict").into(),
                    Message::KonfliktZeigen(tab),
                ));
            }
            return Task::none();
        }
        let zeit = self.uhr.stempel();
        let Some(t) = self.tab_mit_id(tab) else {
            return Task::none();
        };
        let Some(o) = t.offen.as_ref() else {
            return Task::none();
        };
        let Some(pfad) = t.pfad(&o.rel) else {
            return Task::none();
        };
        let (rel, seite, revision) = (o.rel.clone(), o.seite.clone(), o.revision);
        let (projekt, frist, leser) = (t.projekt.clone(), t.frist, t.leser.clone());
        let r = rel.clone();
        Task::perform(
            blockierend(move || -> Result<(PathBuf, Seite, String), String> {
                let kopie = als_kopie_sichern(&projekt, &r, &seite, MEINE, &zeit).map_err(|e| {
                    trf!(
                        "Deine Fassung ließ sich nicht sichern ({e}) – nichts neu geladen.",
                        "Your version could not be backed up ({e}) – nothing reloaded."
                    )
                })?;
                let (neu, stand) = seite_lesen(&pfad, frist, leser).map_err(|e| {
                    trf!(
                        "Deine Fassung liegt in _sicherung ({}); die neue Fassung kam nicht: {e}",
                        "Your version is in _sicherung ({}); the new version did not arrive: {e}",
                        kopie.display()
                    )
                })?;
                Ok((kopie, neu, stand))
            }),
            move |e| Message::KonfliktGeladen {
                tab,
                rel: rel.clone(),
                revision,
                ergebnis: e.and_then(|r| r),
            },
        )
    }

    /// Ergebnis von „Neue Fassung laden“.
    pub(crate) fn konflikt_geladen(
        &mut self,
        tab: u64,
        rel: String,
        revision: u64,
        ergebnis: Result<(PathBuf, Seite, String), String>,
    ) -> Task<Message> {
        let notablage = self.notablage.clone();
        let Some(t) = self.tab_mit_id(tab) else {
            return Task::none();
        };
        let name = t.notablage_name();
        let Some(o) = t.offen.as_ref().filter(|o| o.rel == rel) else {
            return Task::none();
        };
        match ergebnis {
            Ok((kopie, _, _)) if o.revision != revision => {
                // Inzwischen weiter bearbeitet: das Neue nicht wegwerfen.
                let text = trf!(
                    "Inzwischen weiter bearbeitet – nicht neu geladen. Die frühere Fassung liegt in _sicherung ({}).",
                    "Edited further in the meantime – not reloaded. The earlier version is in _sicherung ({}).",
                    datei_name(&kopie)
                );
                self.dialog = Some(Dialog::Konflikt {
                    tab,
                    bestaetigen: false,
                });
                self.melden(text, true, None);
                Task::none()
            }
            Ok((kopie, seite, stand)) => {
                let (zeile_da, foto) = self.fassung_einsetzen(tab, &rel, seite, stand);
                let mut text = trf!(
                    "Neue Fassung geladen – deine Fassung liegt in _sicherung ({}).",
                    "New version loaded – your version is in _sicherung ({}).",
                    datei_name(&kopie)
                );
                if !zeile_da {
                    text = format!("{text} {}", crate::editor::ZEILE_WEG.t());
                }
                self.melden(text, !zeile_da, None);
                let ablage = match notablage {
                    Some(d) => d.entfernen(name, rel),
                    None => Task::none(),
                };
                Task::batch([foto, ablage])
            }
            Err(e) => {
                self.melden(
                    e,
                    true,
                    Some((tr!("Konflikt", "Conflict"), Message::KonfliktZeigen(tab))),
                );
                Task::none()
            }
        }
    }

    /// Setzt eine Fassung von der Platte in die offene Seite `rel` ein. `false`, wenn es die
    /// Zeile im Feld nicht mehr gibt.
    pub(crate) fn fassung_einsetzen(
        &mut self,
        tab: u64,
        rel: &str,
        mut seite: Seite,
        stand: String,
    ) -> (bool, Task<Message>) {
        let Some(t) = self.tab_mit_id(tab) else {
            return (true, Task::none());
        };
        let Some(o) = t.offen.as_mut().filter(|o| o.rel == rel) else {
            return (true, Task::none());
        };
        // R27: ids gleich nach dem Laden, geschrieben nur mit dem Speichern.
        ids::ids_vergeben(&mut seite, &mut ids::neue_id);
        let gedreht = drehung(&o.seite) != drehung(&seite);
        let zeile_da = o.neu_geladen(seite.clone(), stand);
        t.uebersicht_auffrischen(rel, &seite);
        // Auf dem anderen Rechner gedreht: Foto und Fläche passen nicht mehr.
        let foto = if gedreht {
            self.drehung_geaendert(tab)
        } else {
            Task::none()
        };
        (zeile_da, foto)
    }

    /// „Meine Fassung behalten“: beim ersten Mal nur nachfragen; beim zweiten den `stand`
    /// der Platte im Hintergrund lesen (Ergebnis `KonfliktStand`).
    pub(crate) fn konflikt_meine_behalten(&mut self) -> Task<Message> {
        let Some(Dialog::Konflikt { tab, bestaetigen }) = self.dialog.clone() else {
            return Task::none();
        };
        if !bestaetigen {
            self.dialog = Some(Dialog::Konflikt {
                tab,
                bestaetigen: true,
            });
            return Task::none();
        }
        self.dialog = None;
        let Some(t) = self.tab_mit_id(tab) else {
            return Task::none();
        };
        let Some(rel) = t.offen.as_ref().map(|o| o.rel.clone()) else {
            return Task::none();
        };
        let Some(pfad) = t.pfad(&rel) else {
            return Task::none();
        };
        let frist = t.frist;
        Task::perform(
            blockierend(move || {
                mit_frist_ergebnis(frist, move || stand_datei(&pfad).map_err(|e| e.to_string()))
                    .map_err(|_| {
                        trf!(
                            "Die Seite lässt sich nicht lesen (nach {} s; der Speicherort antwortet nicht).", "The page cannot be read (after {} s; the storage location is not responding).",
                            frist.as_secs()
                        )
                    })?
            }),
            move |e| Message::KonfliktStand {
                tab,
                rel: rel.clone(),
                ergebnis: e.and_then(|r| r),
            },
        )
    }

    /// `stand` der Platte gelesen: er wird die Erwartung, und meine Fassung wird gleich
    /// gespeichert.
    pub(crate) fn konflikt_stand(
        &mut self,
        tab: u64,
        rel: String,
        ergebnis: Result<String, String>,
    ) -> Task<Message> {
        match ergebnis {
            Ok(jetzt) => {
                let Some(o) = self
                    .tab_mit_id(tab)
                    .and_then(|t| t.offen.as_mut())
                    .filter(|o| o.rel == rel && o.speicher == SpeicherStatus::Konflikt)
                else {
                    return Task::none();
                };
                o.stand = Some(jetzt);
                o.speicher = SpeicherStatus::Offen;
                self.speichern_starten(tab)
            }
            Err(e) => {
                self.melden(
                    trf!("Nicht gespeichert: {e}", "Not saved: {e}"),
                    true,
                    Some((tr!("Konflikt", "Conflict"), Message::KonfliktZeigen(tab))),
                );
                Task::none()
            }
        }
    }
}

fn datei_name(p: &std::path::Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Der Konfliktdialog; mit `bestaetigen` die zweite Frage vor „Meine Fassung behalten“.
/// Projekt und Seite der offenen Seite im Tab `tab` („Projekt · Seite“), damit ein Dialog
/// auch für einen Tab im Hintergrund sagt, worum es geht.
pub fn ort_text(app: &App, tab: u64) -> String {
    app.tabs
        .iter()
        .find_map(|t| match t {
            crate::app::Tab::Projekt(p) if p.id == tab => Some(match p.offen.as_ref() {
                Some(o) => format!("{} · {}", p.anzeigename(), o.rel),
                None => p.anzeigename().to_string(),
            }),
            _ => None,
        })
        .unwrap_or_default()
}

pub fn dialog(app: &App, tab: u64, bestaetigen: bool) -> Element<'_, Message> {
    let rel = ort_text(app, tab);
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
    if bestaetigen {
        return gestalt::dialog(
            tr!("Meine Fassung behalten?", "Keep my version?"),
            None,
            column![
                t(tr!(
                    "Die andere Fassung auf der Platte wird ersetzt; sie bleibt in _sicherung.",
                    "The other version on disk is replaced; it stays in _sicherung."
                )),
                klein(rel).style(stil::gedaempft),
            ]
            .spacing(10)
            .into(),
            vec![
                knopf(tr!("Zurück", "Back"), Message::KonfliktZeigen(tab), false).into(),
                knopf(
                    tr!("Meine Fassung speichern", "Save my version"),
                    Message::KonfliktMeineBehalten,
                    true,
                )
                .into(),
            ],
            520.0,
            Message::KonfliktSpaeter,
        );
    }
    gestalt::dialog(
        tr!("Seite anderswo geändert", "Page changed elsewhere"),
        None,
        column![t(KONFLIKT_TEXT.t()), klein(rel).style(stil::gedaempft)]
            .spacing(10)
            .into(),
        vec![
            hinweis(
                knopf(tr!("Später", "Later"), Message::KonfliktSpaeter, false),
                tr!(
                    "Hier weiter bearbeiten; gespeichert wird erst nach einer Entscheidung",
                    "Keep editing here; nothing is saved until you decide"
                ),
            ),
            hinweis(
                knopf(
                    tr!("Meine Fassung behalten", "Keep my version"),
                    Message::KonfliktMeineBehalten,
                    false,
                ),
                tr!(
                    "Die andere Fassung kommt in _sicherung, deine wird gespeichert (fragt noch einmal)",
                    "The other version goes to _sicherung, yours is saved (asks once more)"
                ),
            ),
            hinweis(
                knopf(
                    tr!("Neue Fassung laden", "Load new version"),
                    Message::KonfliktNeuLaden,
                    true,
                ),
                tr!(
                    "Deine Fassung wird vorher in _sicherung abgelegt (….meine.json), dann kommt die andere Fassung",
                    "Your version is first stored in _sicherung (….meine.json), then the other version is loaded"
                ),
            ),
        ],
        560.0,
        Message::KonfliktSpaeter,
    )
}
