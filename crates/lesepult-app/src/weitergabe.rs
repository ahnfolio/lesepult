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
                    self.melden(LAEUFT_SCHON.t(), false, None);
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
                            .set_title(tr!("Projekt weitergeben", "Share project"))
                            .set_file_name(format!("{name}.{ENDUNG}"))
                            .add_filter(tr!("Lesepult-Projekt", "Lesepult project"), &[ENDUNG])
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
                    self.melden(LAEUFT_SCHON.t(), false, None);
                    return Task::none();
                }
                return Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .set_title(tr!("Projektdatei einlesen", "Import project file"))
                            .add_filter(tr!("Lesepult-Projekt", "Lesepult project"), &[ENDUNG])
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
                        mit_frist_ergebnis(PRUEF_FRIST, move || paket::ansehen(&d)).map_err(
                            |_| {
                                tr!(
                                    "Der Speicherort antwortet nicht.",
                                    "The storage location is not responding."
                                )
                                .to_string()
                            },
                        )?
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
            W::Angesehen(_, Err(e)) => self.melden(
                e,
                true,
                Some((
                    tr!("Andere wählen …", "Choose another …"),
                    m(W::DateiWaehlen),
                )),
            ),
            W::AblageWaehlen => {
                let start = self
                    .einlesen_dialog()
                    .and_then(|d| d.ablage.parent().map(Path::to_path_buf));
                return ordnerwahl(
                    tr!(
                        "Wo soll das Projekt liegen?",
                        "Where should the project go?"
                    ),
                    start,
                    move |p| m(W::AblageGewaehlt(p)),
                );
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
    pub(crate) fn ablage_standard(&self) -> PathBuf {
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
        let titel = trf!("„{}“ wird gepackt", "Packing “{}”", t.anzeigename());
        let z = ziel.clone();
        self.lauf_starten(
            titel,
            tr!("Dateien", "files"),
            move |abbrechen, stand| {
                // Nach dem ergänzten Namen hat der Speichern-Dialog nicht gefragt.
                if ergaenzt && z.exists() {
                    return Err(trf!(
                        "„{}“ gibt es schon. Bitte einen anderen Namen wählen.",
                        "“{}” already exists. Please choose another name.",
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
                    trf!(
                        "„{}“ enthält {}{}.",
                        "“{}” contains {}{}.",
                        ziel.file_name().unwrap_or_default().to_string_lossy(),
                        anzahl(g.seiten, tr!("Seite", "page"), tr!("Seiten", "pages")),
                        if g.fotos > 0 {
                            trf!(
                                " und {}",
                                " and {}",
                                anzahl(g.fotos, tr!("Foto", "photo"), tr!("Fotos", "photos"))
                            )
                        } else {
                            tr!(" ohne Fotos", " without photos").into()
                        }
                    ),
                    tr!(
                        "Am anderen Rechner in Lesepult: „Projektdatei einlesen …“.",
                        "On the other computer, in Lesepult: “Import project file …”."
                    )
                    .into(),
                ];
                if !g.fotos_fehlen.is_empty() {
                    saetze.push(trf!(
                        "{} nicht dabei:",
                        "{} not included:",
                        anzahl(
                            g.fotos_fehlen.len(),
                            tr!("Foto ist", "photo"),
                            tr!("Fotos sind", "photos")
                        )
                    ));
                }
                self.bericht_zeigen(Bericht {
                    titel: tr!("Projekt gepackt", "Project packed").into(),
                    saetze,
                    einzeln: g.fotos_fehlen,
                    ordner: ziel.parent().map(Path::to_path_buf),
                });
            }
            Err(e) if e == ABGEBROCHEN => {
                self.melden(
                    tr!(
                        "Weitergeben abgebrochen, es wurde keine Datei geschrieben.",
                        "Sharing cancelled, no file was written."
                    ),
                    false,
                    None,
                );
            }
            Err(e) => self.melden(
                trf!(
                    "Projekt nicht weitergegeben: {e}",
                    "Project not shared: {e}"
                ),
                true,
                Some((
                    tr!("Erneut versuchen …", "Try again …"),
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
            trf!("„{}“ wird eingelesen", "Importing “{}”", d.inhalt.titel),
            tr!("Dateien", "files"),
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
                    tr!(
                        "Einlesen abgebrochen, es wurde nichts angelegt.",
                        "Import cancelled, nothing was created."
                    ),
                    false,
                    None,
                );
                return Task::none();
            }
            Err(e) => {
                self.melden(
                    trf!(
                        "Projektdatei nicht eingelesen: {e}",
                        "Project file not imported: {e}"
                    ),
                    true,
                    None,
                );
                return Task::none();
            }
        };
        let mut saetze = vec![trf!(
            "„{}“ mit {} liegt jetzt in:\n{}",
            "“{}” with {} is now in:\n{}",
            a.inhalt.titel,
            anzahl(
                a.inhalt.seiten,
                tr!("Seite", "page"),
                tr!("Seiten", "pages")
            ),
            a.daten.parent().unwrap_or(&a.daten).display()
        )];
        match &a.fotos {
            Some(f) => self.einstellungen.fotoordner_merken(&a.daten, f.clone()),
            None => saetze.push(
                tr!("Fotos sind nicht dabei. Den Ordner mit den Fotos wählst du unter Einstellungen › Projekt.", "Photos are not included. Choose the folder with the photos under Settings › Project.")
                    .into(),
            ),
        }
        if a.inhalt.fotos_fehlen > 0 {
            saetze.push(trf!(
                "{} schon beim Packen und {} nicht dabei.",
                "{} already missing when the project was packed and {} not included.",
                anzahl(
                    a.inhalt.fotos_fehlen,
                    tr!("Foto fehlte", "photo was"),
                    tr!("Fotos fehlten", "photos were")
                ),
                if a.inhalt.fotos_fehlen == 1 {
                    tr!("ist", "is")
                } else {
                    tr!("sind", "are")
                }
            ));
        }
        saetze.push(
            tr!("Das ist eine eigene Kopie: Änderungen hier kommen nicht von selbst auf den anderen Rechner.", "This is a separate copy: changes made here do not reach the other computer by themselves.")
                .into(),
        );
        self.bericht_zeigen(Bericht {
            titel: tr!("Projekt eingelesen", "Project imported").into(),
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
            tr!("Packt das ganze Projekt in eine Datei. Die kannst du auf einen Stick kopieren oder verschicken und am anderen Rechner in Lesepult einlesen.", "Packs the whole project into one file. You can copy it to a USB stick or send it, and import it in Lesepult on the other computer."),
        ))
        .push(hinweis(
            checkbox(d.fotos && hat_fotos)
                .label(tr!("Fotos beilegen", "Include photos"))
                .size(15)
                .text_size(13)
                .style(stil::kaestchen)
                .on_toggle_maybe(
                    hat_fotos.then_some(|b| Message::Weitergabe(WeitergabeNachricht::Fotos(b))),
                ),
            tr!("Die Originalfotos in voller Größe; die Datei wird dadurch groß", "The original photos in full size; this makes the file large"),
        ));
    if !hat_fotos {
        inhalt = inhalt.push(klein(tr!(
            "Für dieses Projekt ist kein Fotoordner gewählt (Einstellungen › Projekt).",
            "No photo folder is chosen for this project (Settings › Project)."
        )));
    }
    inhalt = inhalt.push(klein(
        tr!("Danach gibt es zwei getrennte Kopien. Wer gemeinsam an einem Projekt arbeitet, öffnet besser auf beiden Rechnern denselben Ordner in der Nextcloud.", "After this there are two separate copies. To work on a project together, it is better to open the same Nextcloud folder on both computers."),
    ));
    gestalt::dialog(
        tr!("Projekt weitergeben", "Share project"),
        None,
        inhalt.into(),
        vec![
            knopf(
                tr!("Abbrechen", "Cancel"),
                Some(Message::MenueSchliessen),
                false,
            ),
            knopf(
                tr!("Speichern unter …", "Save as …"),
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
        0 => tr!("ohne Fotos", "without photos").to_string(),
        n => anzahl(n, tr!("Foto", "photo"), tr!("Fotos", "photos")),
    };
    let inhalt = Column::new()
        .spacing(14)
        .push(t(format!(
            "„{}“: {}, {fotos}",
            d.inhalt.titel,
            anzahl(
                d.inhalt.seiten,
                tr!("Seite", "page"),
                tr!("Seiten", "pages")
            )
        )))
        .push(ordner_zeile(
            tr!("Ablegen in", "Save in"),
            Some(d.ablage.clone()),
            "",
            Some(m(WeitergabeNachricht::AblageWaehlen)),
        ))
        .push(klein(tr!(
            "Lesepult legt dort einen neuen Ordner an und überschreibt nichts.",
            "Lesepult creates a new folder there and overwrites nothing."
        )));
    gestalt::dialog(
        tr!("Projektdatei einlesen", "Import project file"),
        None,
        inhalt.into(),
        vec![
            knopf(
                tr!("Abbrechen", "Cancel"),
                Some(Message::MenueSchliessen),
                false,
            ),
            knopf(
                tr!("Einlesen", "Import"),
                Some(m(WeitergabeNachricht::Einlesen)),
                true,
            ),
        ],
        520.0,
        Message::MenueSchliessen,
    )
}
