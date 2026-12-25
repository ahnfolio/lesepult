//! „Projekt weitergeben …“ und „Projektdatei einlesen …“: ein Projekt als eine Datei
//! `<Titel>.lesepult` (siehe [`lesepult_kern::paket`]).
//!
//! * **Weitergeben:** Dialog mit „Fotos beilegen“, dann der Speichern-Dialog des Systems. Die
//!   offene Seite wird vorher gespeichert, auf demselben Weg wie vor einem Export
//!   ([`App::paket_vormerken`]).
//! * **Einlesen:** Datei wählen, Inhalt und Ablage zeigen, in einen neuen Ordner auspacken,
//!   Fotoordner merken, Projekt öffnen.

use std::path::{Path, PathBuf};

use gestalt::{hinweis, klein, stil, t};
use iced::widget::{Column, checkbox};
use iced::{Element, Task};
use lesepult_kern::anlegen::ordnername_belegt;
use lesepult_kern::datei::mit_frist_ergebnis;
use lesepult_kern::paket::{self, ABGEBROCHEN, Ausgepackt, ENDUNG, Gepackt, Inhalt};

use crate::app::{App, Dialog, Message, Tab};
use crate::neu::{Bericht, LAEUFT_SCHON, PRUEF_FRIST, knopf, ordner_zeile, ordnerwahl};
use crate::seiten::anzahl;
use crate::task::blockierend_ergebnis;

/// Dialog „Projekt weitergeben“.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeitergebenDialog {
    pub tab: u64,
    pub fotos: bool,
}

/// Dialog „Projektdatei einlesen“.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EinlesenDialog {
    pub datei: PathBuf,
    pub inhalt: Inhalt,
    pub ablage: PathBuf,
}

#[derive(Debug, Clone)]
pub enum WeitergabeNachricht {
    /// „Projekt weitergeben …“ für das aktive Projekt.
    Zeigen,
    Fotos(bool),
    /// Speichern-Dialog des Systems.
    Ziel,
    ZielGewaehlt(Option<PathBuf>),
    Gepackt(PathBuf, Result<Gepackt, String>),
    /// „Projektdatei einlesen …“
    DateiWaehlen,
    DateiGewaehlt(Option<PathBuf>),
    Angesehen(PathBuf, Result<Inhalt, String>),
    AblageWaehlen,
    AblageGewaehlt(Option<PathBuf>),
    Einlesen,
    Ausgepackt(Result<Ausgepackt, String>),
}

impl WeitergabeNachricht {
    /// Ergebnis aus dem Hintergrund (keine Nutzeraktion)?
    pub fn hintergrund(&self) -> bool {
        use WeitergabeNachricht as W;
        matches!(
            self,
            W::Gepackt(..)
                | W::DateiGewaehlt(_)
                | W::Angesehen(..)
                | W::AblageGewaehlt(_)
                | W::Ausgepackt(_)
        )
    }
}

impl App {
    fn einlesen_dialog(&mut self) -> Option<&mut EinlesenDialog> {
        match &mut self.dialog {
            Some(Dialog::PaketEinlesen(d)) => Some(d),
            _ => None,
        }
    }

    pub(crate) fn weitergabe_nachricht(&mut self, n: WeitergabeNachricht) -> Task<Message> {
        use WeitergabeNachricht as W;
        let m = Message::Weitergabe;
        match n {
            W::Zeigen => {
                if self.lauf.is_some() {
                    self.melden(LAEUFT_SCHON, false, None);
                    return Task::none();
                }
                let Some(t) = self.projekt() else {
                    return Task::none();
                };
                let d = WeitergebenDialog {
                    tab: t.id,
                    fotos: t.projekt.fotos.is_some(),
                };
                self.dialog_zeigen(Dialog::Weitergeben(d));
            }
            W::Fotos(an) => {
                if let Some(Dialog::Weitergeben(d)) = &mut self.dialog {
                    d.fotos = an;
                }
            }
            W::Ziel => {
                let Some(Dialog::Weitergeben(d)) = &self.dialog else {
                    return Task::none();
                };
                let Some(t) = self.tab_ref(d.tab) else {
                    return Task::none();
                };
                let name: String = t
                    .anzeigename()
                    .chars()
                    .map(|c| if "/\\:*?\"<>|".contains(c) { '-' } else { c })
                    .collect();
                return Task::perform(
                    async move {
                        rfd::AsyncFileDialog::new()
                            .set_title("Projekt weitergeben")
                            .set_file_name(format!("{name}.{ENDUNG}"))
                            .add_filter("Lesepult-Projekt", &[ENDUNG])
                            .save_file()
                            .await
                            .map(|h| h.path().to_path_buf())
                    },
                    move |p| m(W::ZielGewaehlt(p)),
                );
            }
            W::ZielGewaehlt(None) => {}
            W::ZielGewaehlt(Some(ziel)) => {
                let Some(Dialog::Weitergeben(d)) = self.dialog.clone() else {
                    return Task::none();
                };
                self.dialog = None;
                return self.paket_vormerken(d.tab, ziel, d.fotos);
            }
            W::Gepackt(ziel, ergebnis) => self.gepackt(ziel, ergebnis),
            W::DateiWaehlen => {
                if self.lauf.is_some() {
                    self.melden(LAEUFT_SCHON, false, None);
                    return Task::none();
                }
                return Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .set_title("Projektdatei einlesen")
                            .add_filter("Lesepult-Projekt", &[ENDUNG])
                            .pick_file()
                            .await
                            .map(|h| h.path().to_path_buf())
                    },
                    move |p| m(W::DateiGewaehlt(p)),
                );
            }
            W::DateiGewaehlt(None) => {}
            W::DateiGewaehlt(Some(datei)) => {
                let d = datei.clone();
                return Task::perform(
                    blockierend_ergebnis(move || {
                        mit_frist_ergebnis(PRUEF_FRIST, move || paket::ansehen(&d))
                            .map_err(|_| "Der Speicherort antwortet nicht.".to_string())?
                    }),
                    move |r| m(W::Angesehen(datei.clone(), r)),
                );
            }
            W::Angesehen(datei, Ok(inhalt)) => {
                let ablage = self.ablage_standard();
                self.dialog_einreihen(Dialog::PaketEinlesen(Box::new(EinlesenDialog {
                    datei,
                    inhalt,
                    ablage,
                })));
            }
            W::Angesehen(_, Err(e)) => {
                self.melden(e, true, Some(("Andere wählen …", m(W::DateiWaehlen))))
            }
            W::AblageWaehlen => {
                let start = self
                    .einlesen_dialog()
                    .and_then(|d| d.ablage.parent().map(Path::to_path_buf));
                return ordnerwahl("Wo soll das Projekt liegen?", start, move |p| {
                    m(W::AblageGewaehlt(p))
                });
            }
            W::AblageGewaehlt(None) => {}
            W::AblageGewaehlt(Some(p)) => {
                if let Some(d) = self.einlesen_dialog() {
                    d.ablage = p;
                }
            }
            W::Einlesen => return self.paket_einlesen(),
            W::Ausgepackt(ergebnis) => return self.ausgepackt(ergebnis),
        }
        Task::none()
    }

    /// Vorschlag für eingelesene Projekte: „Lesepult“ im Ordner „Dokumente“.
    fn ablage_standard(&self) -> PathBuf {
        let heim = self.heim.clone().unwrap_or_default();
        // Tests haben einen eigenen Heimordner; dort nie in die echten Dokumente.
        let echt = dirs::home_dir().is_some_and(|h| h == heim);
        echt.then(dirs::document_dir)
            .flatten()
            .unwrap_or(heim)
            .join("Lesepult")
    }

    /// Schreibt die Projektdatei; die offene Seite ist gespeichert.
    pub(crate) fn paket_starten(
        &mut self,
        tab: u64,
        ziel: PathBuf,
        fotos: bool,
        ergaenzt: bool,
    ) -> Task<Message> {
        let frist = self.frist();
        let Some(t) = self.tab_ref(tab) else {
            return Task::none();
        };
        let p = t.projekt.clone();
        let titel = format!("„{}“ wird gepackt", t.anzeigename());
        let z = ziel.clone();
        self.lauf_starten(
            titel,
            "Dateien",
            move |abbrechen, stand| {
                // Nach dem ergänzten Namen hat der Speichern-Dialog nicht gefragt.
                if ergaenzt && z.exists() {
                    return Err(format!(
                        "„{}“ gibt es schon. Bitte einen anderen Namen wählen.",
                        z.file_name().unwrap_or_default().to_string_lossy()
                    ));
                }
                paket::packen(&p, &z, fotos, frist, abbrechen, stand)
            },
            move |r| Message::Weitergabe(WeitergabeNachricht::Gepackt(ziel.clone(), r)),
        )
    }

    fn gepackt(&mut self, ziel: PathBuf, ergebnis: Result<Gepackt, String>) {
        self.lauf_fertig();
        match ergebnis {
            Ok(g) => {
                let mut saetze = vec![
                    format!(
                        "„{}“ enthält {}{}.",
                        ziel.file_name().unwrap_or_default().to_string_lossy(),
                        anzahl(g.seiten, "Seite", "Seiten"),
                        if g.fotos > 0 {
                            format!(" und {}", anzahl(g.fotos, "Foto", "Fotos"))
                        } else {
                            " ohne Fotos".into()
                        }
                    ),
                    "Am anderen Rechner in Lesepult: „Projektdatei einlesen …“.".into(),
                ];
                if !g.fotos_fehlen.is_empty() {
                    saetze.push(format!(
                        "{} nicht dabei:",
                        anzahl(g.fotos_fehlen.len(), "Foto ist", "Fotos sind")
                    ));
                }
                self.bericht_zeigen(Bericht {
                    titel: "Projekt gepackt".into(),
                    saetze,
                    einzeln: g.fotos_fehlen,
                    ordner: ziel.parent().map(Path::to_path_buf),
                });
            }
            Err(e) if e == ABGEBROCHEN => {
                self.melden(
                    "Weitergeben abgebrochen, es wurde keine Datei geschrieben.",
                    false,
                    None,
                );
            }
            Err(e) => self.melden(
                format!("Projekt nicht weitergegeben: {e}"),
                true,
                Some((
                    "Erneut versuchen …",
                    Message::Weitergabe(WeitergabeNachricht::Zeigen),
                )),
            ),
        }
    }

    fn paket_einlesen(&mut self) -> Task<Message> {
        let Some(d) = self.einlesen_dialog().map(|d| d.clone()) else {
            return Task::none();
        };
        let bekannt = self.bekannte_projekte();
        let arbeit = self.arbeit_wurzel.clone();
        self.lauf_starten(
            format!("„{}“ wird eingelesen", d.inhalt.titel),
            "Dateien",
            move |abbrechen, stand| {
                // Der Ordnername bestimmt auch den Arbeitsordner: beide müssen frei sein.
                let belegt = |n: &str| {
                    arbeit.join(n).exists()
                        || ordnername_belegt(&d.ablage.join("?").join(n), &bekannt).is_some()
                };
                paket::auspacken(&d.datei, &d.ablage, &belegt, abbrechen, stand)
            },
            |r| Message::Weitergabe(WeitergabeNachricht::Ausgepackt(r)),
        )
    }

    fn ausgepackt(&mut self, ergebnis: Result<Ausgepackt, String>) -> Task<Message> {
        self.lauf_fertig();
        let a = match ergebnis {
            Ok(a) => a,
            Err(e) if e == ABGEBROCHEN => {
                self.melden(
                    "Einlesen abgebrochen, es wurde nichts angelegt.",
                    false,
                    None,
                );
                return Task::none();
            }
            Err(e) => {
                self.melden(format!("Projektdatei nicht eingelesen: {e}"), true, None);
                return Task::none();
            }
        };
        let mut saetze = vec![format!(
            "„{}“ mit {} liegt jetzt in:\n{}",
            a.inhalt.titel,
            anzahl(a.inhalt.seiten, "Seite", "Seiten"),
            a.daten.parent().unwrap_or(&a.daten).display()
        )];
        match &a.fotos {
            Some(f) => self.einstellungen.fotoordner_merken(&a.daten, f.clone()),
            None => saetze.push(
                "Fotos sind nicht dabei. Den Ordner mit den Fotos wählst du unter Einstellungen › Projekt."
                    .into(),
            ),
        }
        if a.inhalt.fotos_fehlen > 0 {
            saetze.push(format!(
                "{} schon beim Packen und {} nicht dabei.",
                anzahl(a.inhalt.fotos_fehlen, "Foto fehlte", "Fotos fehlten"),
                if a.inhalt.fotos_fehlen == 1 {
                    "ist"
                } else {
                    "sind"
                }
            ));
        }
        saetze.push(
            "Das ist eine eigene Kopie: Änderungen hier kommen nicht von selbst auf den anderen Rechner."
                .into(),
        );
        self.bericht_zeigen(Bericht {
            titel: "Projekt eingelesen".into(),
            saetze,
            einzeln: Vec::new(),
            ordner: a.daten.parent().map(Path::to_path_buf),
        });
        Task::batch([self.einstellungen_speichern(), self.oeffnen(a.daten)])
    }

    pub(crate) fn tab_ref(&self, id: u64) -> Option<&crate::projekt::ProjektTab> {
        self.tabs.iter().find_map(|t| match t {
            Tab::Projekt(p) if p.id == id => Some(p.as_ref()),
            _ => None,
        })
    }
}

// ---------- Ansicht ----------

/// Dialog „Projekt weitergeben“.
pub fn weitergeben_dialog<'a>(app: &'a App, d: &'a WeitergebenDialog) -> Element<'a, Message> {
    let hat_fotos = app
        .tab_ref(d.tab)
        .is_some_and(|t| t.projekt.fotos.is_some());
    let m = Message::Weitergabe;
    let mut inhalt = Column::new()
        .spacing(14)
        .push(t(
            "Packt das ganze Projekt in eine Datei. Die kannst du auf einen Stick kopieren oder verschicken und am anderen Rechner in Lesepult einlesen.",
        ))
        .push(hinweis(
            checkbox(d.fotos && hat_fotos)
                .label("Fotos beilegen")
                .size(15)
                .text_size(13)
                .style(stil::kaestchen)
                .on_toggle_maybe(
                    hat_fotos.then_some(|b| Message::Weitergabe(WeitergabeNachricht::Fotos(b))),
                ),
            "Die Originalfotos in voller Größe; die Datei wird dadurch groß",
        ));
    if !hat_fotos {
        inhalt = inhalt.push(klein(
            "Für dieses Projekt ist kein Fotoordner gewählt (Einstellungen › Projekt).",
        ));
    }
    inhalt = inhalt.push(klein(
        "Danach gibt es zwei getrennte Kopien. Wer gemeinsam an einem Projekt arbeitet, öffnet besser auf beiden Rechnern denselben Ordner in der Nextcloud.",
    ));
    gestalt::dialog(
        "Projekt weitergeben",
        None,
        inhalt.into(),
        vec![
            knopf("Abbrechen", Some(Message::MenueSchliessen), false),
            knopf(
                "Speichern unter …",
                Some(m(WeitergabeNachricht::Ziel)),
                true,
            ),
        ],
        520.0,
        Message::MenueSchliessen,
    )
}

/// Dialog „Projektdatei einlesen“.
pub fn einlesen_dialog(d: &EinlesenDialog) -> Element<'_, Message> {
    let m = Message::Weitergabe;
    let fotos = match d.inhalt.fotos {
        0 => "ohne Fotos".to_string(),
        n => anzahl(n, "Foto", "Fotos"),
    };
    let inhalt = Column::new()
        .spacing(14)
        .push(t(format!(
            "„{}“: {}, {fotos}",
            d.inhalt.titel,
            anzahl(d.inhalt.seiten, "Seite", "Seiten")
        )))
        .push(ordner_zeile(
            "Ablegen in",
            Some(d.ablage.clone()),
            "",
            Some(m(WeitergabeNachricht::AblageWaehlen)),
        ))
        .push(klein(
            "Lesepult legt dort einen neuen Ordner an und überschreibt nichts.",
        ));
    gestalt::dialog(
        "Projektdatei einlesen",
        None,
        inhalt.into(),
        vec![
            knopf("Abbrechen", Some(Message::MenueSchliessen), false),
            knopf("Einlesen", Some(m(WeitergabeNachricht::Einlesen)), true),
        ],
        520.0,
        Message::MenueSchliessen,
    )
}
