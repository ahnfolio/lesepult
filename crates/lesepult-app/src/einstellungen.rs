//! Einstellungen-Fenster (Datei › Einstellungen …, macOS Lesepult › Einstellungen …,
//! Strg/Cmd+,).
//!
//! Bereiche: „Allgemein“ (Python-App mit „Wählen …“ und „Projekte aus der Python-App
//! übernehmen“, Arbeitsordner, Ordner „Nachschlagewerk (alle Projekte)“, Frist für den
//! Speicherort), „Ansicht“ (Schriftgröße der Abschrift, Markierungen im Foto, Kopplung),
//! „Projekt“ (Zusätze des aktiven Projekts als Schalter, nur Anzeige: solange die
//! Python-App `projekt.json` liest, schaltet Lesepult dort nichts um) und je
//! eingeschaltetem Zusatz dessen Seite ([`crate::zusaetze::Zusatz::einstellungen`]).
//!
//! Jede Änderung gilt sofort und wird gespeichert ([`App::einstellungen_speichern`], im
//! Hintergrund); es gibt keinen OK-Knopf. Eine ungültige Frist wird sichtbar abgelehnt
//! und nicht gespeichert.

use iced::widget::{
    Column, Row, button, column, container, pick_list, row, scrollable, space, text, text_input,
    toggler,
};
use iced::{Alignment, Element, Length, Task};

use crate::aktualisierung::AktualisierungNachricht;
use crate::app::{App, Dialog, Message, Tab, Workspace};
use crate::aufbereiten::AufbereitenNachricht as HausN;
use crate::aufbereiten::uebergeben::UebergabeNachricht;
use crate::kopplung::Quelle;
use crate::task::blockierend_ergebnis;
use crate::zusaetze::kontext::Kontext;
use lesepult_kern::einstellungen::SprachWahl;
use lesepult_kern::ort;
use lesepult_kern::zusatz::ZusatzId;
use sprache::{Sprache, Wort};

use gestalt::{
    einstellungs_schalter as schalter, einstellungs_titel as titel, einstellungs_zeile as zeile,
    hinweis, stil, t,
};

/// Kleinste und größte Frist in Sekunden. Weniger als eine Sekunde meldet jeden
/// langsamen Speicherort als hängend; mehr als zehn Minuten hieße, dass die App bei einem
/// hängenden Speicherort praktisch ewig wartet.
pub const FRIST_MIN: u64 = 1;
pub const FRIST_MAX: u64 = 600;

/// Sichtbare Ablehnung einer ungültigen Frist.
pub const FRIST_UNGUELTIG: sprache::Wort = sprache::Wort::neu(
    "Eine ganze Zahl von 1 bis 600 eingeben – nicht gespeichert.",
    "Enter a whole number from 1 to 600 – not saved.",
);

/// Schriftgröße der Abschrift in Punkten.
pub const SCHRIFT_MIN: u16 = 13;
pub const SCHRIFT_MAX: u16 = 20;

/// Schriftgröße der Abschrift aus den Einstellungen, auf 13–20 begrenzt.
pub fn schrift(e: &lesepult_kern::einstellungen::AppEinstellungen) -> f32 {
    f32::from(e.schriftgroesse.clamp(SCHRIFT_MIN, SCHRIFT_MAX))
}

/// Die drei Bereiche des Kerns; danach kommen die Seiten der Zusätze.
pub const KERN_BEREICHE: [Wort; 3] = [
    Wort::neu("Allgemein", "General"),
    Wort::neu("Ansicht", "View"),
    Wort::neu("Projekt", "Project"),
];

/// Zustand des offenen Fensters.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Fenster {
    /// Gewählter Bereich (Index in [`bereiche`]); gibt es ihn nicht, gilt „Allgemein“.
    pub bereich: usize,
    /// Eingabe im Feld der Frist, wie getippt.
    pub frist_eingabe: String,
    /// Die Eingabe ist ungültig: der sichtbare Grund (nichts gespeichert).
    pub frist_fehler: Option<String>,
}

/// Liest die Frist aus der Eingabe: ganze Sekunden von [`FRIST_MIN`] bis [`FRIST_MAX`].
pub fn frist_lesen(eingabe: &str) -> Option<u64> {
    eingabe
        .trim()
        .parse::<u64>()
        .ok()
        .filter(|s| (FRIST_MIN..=FRIST_MAX).contains(s))
}

/// Namen der Bereiche: die des Kerns, dann je eingeschaltetem Zusatz mit eigener Seite
/// dessen Name.
pub fn bereiche(app: &App) -> Vec<&'static str> {
    let mut namen: Vec<&str> = KERN_BEREICHE.iter().map(|b| b.t()).collect();
    if let Some(p) = app.projekt() {
        let k = kontext(p);
        namen.extend(
            p.zusaetze
                .iter()
                .filter(|z| z.einstellungen(&k).is_some())
                .map(|z| z.name()),
        );
    }
    namen
}

fn kontext(p: &crate::projekt::ProjektTab) -> Kontext<'_> {
    Kontext {
        projekt: &p.projekt,
        seite: p.offen.as_ref(),
        workspace: p.workspace,
    }
}

impl App {
    /// Nachrichten des Fensters und der Hilfe.
    pub(crate) fn einstellungen_nachricht(&mut self, m: Message) -> Task<Message> {
        match m {
            Message::EinstellungenZeigen => {
                self.einstellungen_fenster.frist_eingabe = self.einstellungen.frist_s.to_string();
                self.einstellungen_fenster.frist_fehler = None;
                self.nutzer_dialog(Dialog::Einstellungen);
            }
            Message::EinstellungenSchliessen => {
                if self.dialog == Some(Dialog::Einstellungen) {
                    self.dialog = None;
                }
            }
            Message::EintraegeSchalten(an) => {
                let Some(p) = self.projekt() else {
                    return Task::none();
                };
                let (tab, projekt) = (p.id, p.projekt.clone());
                let zeit = self.uhr.stempel();
                return Task::perform(
                    blockierend_ergebnis(move || {
                        ort::eintraege_schalten(&projekt, an, &zeit).map_err(|e| e.to_string())
                    }),
                    move |ergebnis| Message::EintraegeGeschaltet { tab, ergebnis },
                );
            }
            Message::EintraegeGeschaltet { tab, ergebnis } => match ergebnis {
                Ok(namen) => {
                    if let Some(p) = self.tab_mit_id(tab) {
                        return p.zusaetze_setzen(namen);
                    }
                }
                Err(e) => self.melden(
                    trf!(
                        "projekt.json nicht geändert: {e}",
                        "projekt.json not changed: {e}"
                    ),
                    true,
                    None,
                ),
            },
            Message::TastenkuerzelZeigen => self.nutzer_dialog(Dialog::Tastenkuerzel),
            Message::TastenkuerzelSchliessen => {
                if self.dialog == Some(Dialog::Tastenkuerzel) {
                    self.dialog = None;
                }
            }
            Message::EinstellungenBereich(i) => self.einstellungen_fenster.bereich = i,
            Message::ProgrammordnerWaehlen => {
                let start = self.einstellungen.programmordner.clone();
                return Task::perform(
                    async move {
                        let mut dialog = rfd::AsyncFileDialog::new().set_title(tr!(
                            "Ordner der Python-App wählen (mit pruefen.py)",
                            "Choose the folder of the Python app (with pruefen.py)"
                        ));
                        if let Some(s) = start {
                            dialog = dialog.set_directory(s);
                        }
                        dialog.pick_folder().await.map(|h| h.path().to_path_buf())
                    },
                    Message::ProgrammordnerGewaehlt,
                );
            }
            Message::ProgrammordnerGewaehlt(None) => {}
            Message::ProgrammordnerGewaehlt(Some(ordner)) => {
                self.einstellungen.programmordner = Some(ordner);
                // Namen, Fotos und Arbeitsordner der Projekte aus dem neuen Ordner.
                return Task::batch([self.einstellungen_speichern(), self.python_lesen(false)]);
            }
            Message::FristGeaendert(eingabe) => {
                let frist = frist_lesen(&eingabe);
                self.einstellungen_fenster.frist_eingabe = eingabe;
                let Some(s) = frist else {
                    self.einstellungen_fenster.frist_fehler = Some(FRIST_UNGUELTIG.t().into());
                    return Task::none();
                };
                self.einstellungen_fenster.frist_fehler = None;
                if s == self.einstellungen.frist_s {
                    return Task::none();
                }
                self.einstellungen.frist_s = s;
                let frist = self.frist();
                for tab in &mut self.tabs {
                    if let Tab::Projekt(t) = tab {
                        t.frist = frist;
                    }
                }
                self.notablage_frist_setzen();
                return self.einstellungen_speichern();
            }
            Message::SchriftgroesseGeaendert(g) => {
                if (SCHRIFT_MIN..=SCHRIFT_MAX).contains(&g)
                    && g != self.einstellungen.schriftgroesse
                {
                    self.einstellungen.schriftgroesse = g;
                    let folgen = self.schrift_anwenden(f32::from(g));
                    return Task::batch([folgen, self.einstellungen_speichern()]);
                }
            }
            Message::SpracheGewaehlt(wahl) => {
                if wahl != self.einstellungen.sprache {
                    self.einstellungen.sprache = wahl;
                    self.sprache_anwenden();
                    return self.einstellungen_speichern();
                }
            }
            Message::MarkenStandard(an) => {
                self.einstellungen.marken = an;
                // Sofort wirksam: auf jeder offenen Seite.
                for tab in &mut self.tabs {
                    if let Tab::Projekt(t) = tab
                        && let Some(o) = t.offen.as_mut()
                    {
                        o.marken = an;
                    }
                }
                return self.einstellungen_speichern();
            }
            Message::KopplungStandard(an) => {
                self.einstellungen.gekoppelt = an;
                // Sofort wirksam in jedem Projekt ohne eigene Wahl (Werkzeug „Gekoppelt“).
                let mut aktiv_neu_gekoppelt = false;
                for (i, tab) in self.tabs.iter_mut().enumerate() {
                    let Tab::Projekt(t) = tab else { continue };
                    let eigene = self
                        .einstellungen
                        .ansicht
                        .get(&t.projekt.name)
                        .and_then(|a| a.gekoppelt);
                    if eigene.is_some() || t.gekoppelt == an {
                        continue;
                    }
                    t.gekoppelt = an;
                    if let Some(o) = t.offen.as_mut().filter(|_| !an) {
                        o.spiegel_ansicht = o.ansicht;
                    }
                    aktiv_neu_gekoppelt |= an && i == self.aktiv;
                }
                let folgen = if aktiv_neu_gekoppelt {
                    self.ansicht_geaendert(Quelle::Foto)
                } else {
                    Task::none()
                };
                return Task::batch([folgen, self.einstellungen_speichern()]);
            }
            _ => {}
        }
        Task::none()
    }

    /// Stellt die Oberfläche auf die gewählte Sprache um, unter macOS auch die Menüleiste.
    pub(crate) fn sprache_anwenden(&mut self) {
        let neu = match self.einstellungen.sprache {
            SprachWahl::System => self.systemsprache,
            SprachWahl::Deutsch => Sprache::Deutsch,
            SprachWahl::Englisch => Sprache::Englisch,
        };
        if neu != sprache::aktuell() {
            sprache::setzen(neu);
            crate::menueleiste::sprache_geaendert();
            self.aufbereiten_neu_uebersetzen();
        }
    }

    /// Sofort wirksam: neue Schriftgröße der Abschrift auf jeder offenen Seite. Die
    /// Zeilenhöhe folgt; im aktiven Tab bleibt oben dieselbe Zeile stehen, gekoppelt folgt
    /// die Liste dem Foto (die Kopplung rechnet mit der neuen Zeilenhöhe).
    fn schrift_anwenden(&mut self, schrift: f32) -> Task<Message> {
        let mut folgen = Task::none();
        for (i, tab) in self.tabs.iter_mut().enumerate() {
            let Tab::Projekt(t) = tab else { continue };
            let gekoppelt = t.gekoppelt;
            let Some(o) = t.offen.as_mut() else { continue };
            let oben = crate::kopplung::oberste_zeile_bei(o.liste_oben, o.zeile_hoehe());
            o.schrift = schrift;
            let ziel = crate::kopplung::liste_oben_fuer_bei(oben, o.zeile_hoehe());
            if i != self.aktiv {
                o.liste_oben = ziel;
                continue;
            }
            let oben_bleibt = o.liste_scrollen(ziel);
            folgen = if gekoppelt {
                Task::batch([oben_bleibt, o.liste_folgt_foto()])
            } else {
                oben_bleibt
            };
        }
        folgen
    }

    /// Ein Dialog, den der Nutzer aufruft (Einstellungen, Tastenkürzel): ersetzt nur einen
    /// dieser beiden; ein Dialog, der eine Antwort braucht (Konflikt, Rückfrage …), bleibt,
    /// der neue kommt danach.
    fn nutzer_dialog(&mut self, neu: Dialog) {
        match &self.dialog {
            None | Some(Dialog::Einstellungen | Dialog::Tastenkuerzel) => self.dialog = Some(neu),
            Some(_) => {
                if !self.dialoge_danach.contains(&neu) {
                    self.dialoge_danach.push(neu);
                }
            }
        }
    }
}

/// Ein Pfad in Mono; ohne Pfad gedämpft `ohne`.
fn pfad_text<'a>(pfad: Option<&std::path::Path>, ohne: &'a str) -> Element<'a, Message> {
    match pfad {
        Some(p) => text(p.display().to_string())
            .size(12)
            .font(stil::MONO)
            .into(),
        None => t(ohne).style(stil::gedaempft).into(),
    }
}

fn knopf<'a>(name: &'a str, nachricht: Option<Message>) -> Element<'a, Message> {
    button(t(name))
        .padding([6, 12])
        .style(stil::knopf)
        .on_press_maybe(nachricht)
        .into()
}

/// Eine Sprache zur Wahl. Die Namen der Sprachen stehen immer in der eigenen Sprache da,
/// damit man auch aus einer fremden zurückfindet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SprachZeile(SprachWahl);

const SPRACHEN: [SprachZeile; 3] = [
    SprachZeile(SprachWahl::System),
    SprachZeile(SprachWahl::Deutsch),
    SprachZeile(SprachWahl::Englisch),
];

impl std::fmt::Display for SprachZeile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self.0 {
            SprachWahl::System => tr!("Wie das System", "Same as system"),
            SprachWahl::Deutsch => "Deutsch",
            SprachWahl::Englisch => "English",
        })
    }
}

/// Bereich „Allgemein“.
fn allgemein(app: &App) -> Element<'_, Message> {
    let e = &app.einstellungen;
    let f = &app.einstellungen_fenster;
    let mut c = Column::new().spacing(8).padding(iced::Padding {
        right: 16.0,
        ..Default::default()
    });
    if app.einstellungen_fehler.is_some() {
        c = c.push(
            text(tr!(
                "Die Einstellungsdatei ist nicht lesbar – Änderungen gelten nur bis zum Beenden.",
                "The settings file cannot be read – changes only apply until you quit."
            ))
            .size(13)
            .color(stil::ROT),
        );
    }
    let frist = row![
        text_input("20", &f.frist_eingabe)
            .on_input(Message::FristGeaendert)
            .size(14)
            .padding([5, 8])
            .width(80)
            .style(stil::feld),
        t(tr!("Sekunden", "seconds")),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let sprache = pick_list(SPRACHEN, Some(SprachZeile(e.sprache)), |s| {
        Message::SpracheGewaehlt(s.0)
    })
    .text_size(14)
    .padding([4, 8]);
    c = c
        .push(zeile(
            "Sprache / Language",
            tr!(
                "Sprache der Oberfläche. Abschriften und andere Inhalte bleiben, wie sie sind.",
                "Language of the interface. Transcriptions and other content stay as they are."
            ),
            sprache.into(),
        ))
        .push(space().height(8))
        .push(zeile(
            tr!("Python-App", "Python app"),
            tr!("Ordner der Python-App (mit pruefen.py); ihre Projekte, Fotos und Arbeitsordner gelten auch hier.", "Folder of the Python app (with pruefen.py); its projects, photos and working folders also apply here."),
            knopf(tr!("Wählen …", "Choose …"), Some(Message::ProgrammordnerWaehlen)),
        ))
        .push(pfad_text(e.programmordner.as_deref(), tr!("nicht gefunden", "not found")))
        .push(hinweis(
            button(t(tr!("Projekte aus der Python-App übernehmen", "Import projects from the Python app")))
                .padding([6, 12])
                .style(stil::knopf)
                .on_press_maybe(
                    e.programmordner
                        .is_some()
                        .then_some(Message::PythonProjekteUebernehmen),
                ),
            tr!("Projekte aus einstellungen.json der Python-App unter „Zuletzt geöffnet“ holen", "Add the projects from the Python app’s einstellungen.json to “Recently opened”"),
        ))
        .push(space().height(8))
        .push(titel(
            tr!("Arbeitsordner", "Working folder"),
            tr!("Arbeitskopien der Fotos (_bilder) und Sicherungen (_sicherung) für Projekte, die die Python-App nicht kennt; Projekte der Python-App nutzen deren Arbeitsordner.", "Working copies of the photos (_bilder) and backups (_sicherung) for projects the Python app does not know; projects of the Python app use its working folder."),
        ))
        .push(pfad_text(Some(&app.arbeit_wurzel), ""))
        .push(space().height(8))
        .push(zeile(
            tr!("Nachschlagewerk (alle Projekte)", "Reference (all projects)"),
            tr!("Gemeinsamer Ordner der Einträge für alle Projekte. Ohne Wahl sucht Lesepult ihn am üblichen Ort in der Nextcloud; angelegt wird er nie ungefragt.", "Shared folder of the entries for all projects. If none is chosen, Lesepult looks in the usual place in Nextcloud; it is never created without asking."),
            knopf(tr!("Wählen …", "Choose …"), Some(Message::NachschlagenOrdnerWaehlen)),
        ))
        .push(pfad_text(
            e.nachschlagewerk.as_deref(),
            tr!("nicht gewählt (wird gesucht)", "not chosen (being searched for)"),
        ))
        .push(space().height(8))
        .push(zeile(
            tr!("Frist für den Speicherort", "Time limit for the storage location"),
            tr!("So lange wartet Lesepult auf Dateien (etwa in der Nextcloud), bevor es meldet, dass der Speicherort nicht antwortet. Ganze Sekunden von 1 bis 600.", "How long Lesepult waits for files (in Nextcloud, for example) before it reports that the storage location is not responding. Whole seconds from 1 to 600."),
            frist.into(),
        ))
        .push(space().height(8))
        .push(schalter(
            tr!("Nach neuen Fassungen suchen", "Check for new versions"),
            tr!("Beim Start, höchstens einmal am Tag. Lesepult fragt dafür bei GitHub nach und schickt nichts über dich oder deine Projekte mit. Eingebaut wird eine neue Fassung nur auf Klick.", "At startup, at most once a day. Lesepult asks GitHub for this and sends nothing about you or your projects. A new version is only installed when you click."),
            e.aktualisierung.suchen,
            Some(|an| Message::Aktualisierung(AktualisierungNachricht::SuchenBeimStart(an))),
        ));
    if let Some(fehler) = &f.frist_fehler {
        c = c.push(text(fehler.as_str()).size(13).color(stil::ROT));
    }
    scrollable(c).height(Length::Fill).into()
}

/// Bereich „Ansicht“.
fn ansicht(app: &App) -> Element<'_, Message> {
    let e = &app.einstellungen;
    let groessen: Vec<u16> = (SCHRIFT_MIN..=SCHRIFT_MAX).collect();
    column![
        row![
            hinweis(
                t(tr!("Schriftgröße der Abschrift", "Font size of the transcription")),
                tr!("Schrift der Abschrift-Liste und des Feldes beim Bearbeiten (13 bis 20 Punkt, Standard 14); die Zeilen werden mit ihr höher. Die Spiegelseite nimmt ihre Größe aus dem Foto.", "Font of the transcription list and of the field while editing (13 to 20 points, default 14); the lines get taller with it. The facing page takes its size from the photo.")
            ),
            space().width(Length::Fill),
            pick_list(
                groessen,
                Some(e.schriftgroesse),
                Message::SchriftgroesseGeaendert
            )
            .text_size(14)
            .padding([4, 8]),
        ]
        .align_y(Alignment::Center),
        schalter(
            tr!("Markierungen im Foto", "Markers in the photo"),
            tr!("Zeilenmarkierung, Marken der unsicheren Stellen und Spaltenlinien im Foto (Ansicht › Markierungen schaltet sie je Seite um)", "Line marker, marks of the unclear passages and column lines in the photo (View › Markers switches them per page)"),
            e.marken,
            Some(Message::MarkenStandard),
        ),
        schalter(
            tr!("Foto und Abschrift gekoppelt", "Photo and transcription linked"),
            tr!("Standard für Projekte ohne eigene Wahl unter Ansicht › „Foto und Text gekoppelt“: Foto und Abschrift folgen einander", "Default for projects without their own choice under View › “Photo and text linked”: photo and transcription follow each other"),
            e.gekoppelt,
            Some(Message::KopplungStandard),
        ),
    ]
    .spacing(14)
    .into()
}

/// Bereich „Projekt“: Fotoordner des aktiven Projekts und seine Zusätze (nur Anzeige).
fn projekt(app: &App) -> Element<'_, Message> {
    let Some(p) = app.projekt() else {
        return t(tr!("Kein Projekt geöffnet.", "No project open."))
            .style(stil::gedaempft)
            .into();
    };
    let ein = p.projekt.zusaetze_ein().ein;
    let tipp = tr!(
        "Nur Anzeige: Solange die Python-App projekt.json liest, schaltet Lesepult Zusätze dort nicht um.",
        "Display only: as long as the Python app reads projekt.json, Lesepult does not switch add-ons there."
    );
    // Das Diktat gibt es in jedem Projekt, also ohne Schalter.
    let liste = crate::zusaetze::alle()
        .into_iter()
        .filter(|z| z.id() != ZusatzId::Diktat)
        .fold(Column::new().spacing(12), |c, z| {
            let an = ein.contains(&z.id());
            let schalter = toggler(an).size(18).style(stil::schalter);
            let schalter: Element<'_, Message> = if z.id() == ZusatzId::Eintraege {
                hinweis(
                    schalter.on_toggle(Message::EintraegeSchalten),
                    tr!("Personen, Daten und andere Angaben zu den Zeilen festhalten, dazu der Bereich „Aufbereiten“. Beim Ausschalten bleiben vorhandene Einträge erhalten.", "Record people, dates and other details for the lines, plus the “Prepare entries” area. Existing entries are kept when you switch this off."),
                )
            } else {
                hinweis(schalter, tipp)
            };
            c.push(
                row![
                    t(z.name()),
                    space().width(Length::Fill),
                    schalter,
                ]
                .align_y(Alignment::Center),
            )
        });
    let fotos = column![
        zeile(
            tr!("Fotoordner", "Photo folder"),
            tr!("Ordner mit den Originalfotos dieses Projekts. Lesepult merkt ihn sich nur für diesen Rechner.", "Folder with the original photos of this project. Lesepult remembers it for this computer only."),
            knopf(
                tr!("Wählen …", "Choose …"),
                Some(Message::Neu(crate::neu::NeuNachricht::OrdnerWaehlen)),
            ),
        ),
        pfad_text(p.projekt.fotos.as_deref(), tr!("nicht gewählt", "not chosen")),
    ]
    .spacing(8);
    let hausgeschichte = Workspace::fuer(p)
        .contains(&Workspace::Aufbereiten)
        .then(|| {
            let datei = app.einstellungen.hausgeschichte(&p.projekt.daten);
            let m = |n| Message::Aufbereiten(n);
            let knoepfe = Row::new()
                .spacing(8)
                .push(datei.map(|_| knopf(tr!("Entfernen", "Remove"), Some(m(HausN::HausEntfernen)))))
                .push(knopf(tr!("Wählen …", "Choose …"), Some(m(HausN::HausWaehlen))));
            column![
                zeile(
                    "Hausgeschichte",
                    tr!("Projektdatei des Programms Hausgeschichte, falls du es benutzt. Lesepult liest daraus nur, welche Namen in einem Haus bekannt sind, und ändert sie nie. Gemerkt nur für diesen Rechner.", "Project file of the Hausgeschichte app, if you use it. Lesepult only reads which names are known in a house and never changes it. Remembered for this computer only."),
                    knoepfe.into(),
                ),
                pfad_text(datei.map(|d| d.as_path()), tr!("nicht gewählt", "not chosen")),
            ]
            .push(datei.map(|_| space().height(4)))
            .push(datei.map(|_| {
                zeile(
                    tr!("KI darf Namen nachschlagen", "AI may look up names"),
                    tr!("Nur wenn du eine KI mit Lesepult verbunden hast: Sie darf zu unsicher gelesenen Namen nachsehen, wer in diesem Haus bekannt ist, und dir einen Namen vorschlagen. Diese Namen gehen dabei an den Anbieter der KI. In die Abschrift kommt nur, was du in „Prüfen“ übernimmst.", "Only if you have connected an AI to Lesepult: for names read as unclear, it may look up who is known in this house and suggest a name to you. These names are then sent to the AI’s provider. Only what you accept in “Review” goes into the transcription."),
                    toggler(app.einstellungen.ki_darf_nachschlagen(&p.projekt.daten))
                        .size(18)
                        .style(stil::schalter)
                        .on_toggle(move |an| m(HausN::KiNachschlagen(an)))
                        .into(),
                )
            }))
            .push(datei.map(|_| space().height(4)))
            .push(datei.map(|_| {
                zeile(
                    tr!("Änderungen automatisch übergeben", "Hand over changes automatically"),
                    tr!("Nach jeder Änderung schreibt Lesepult die Übergabedatei neben die Projektdatei. Der Wortlaut der Abschrift, Fotos und ungelesene Kurzschrift sind nie dabei.", "After every change, Lesepult writes the handover file next to the project file. The wording of the transcription, photos and unread shorthand are never included."),
                    toggler(app.einstellungen.uebergibt_automatisch(&p.projekt.daten))
                        .size(18)
                        .style(stil::schalter)
                        .on_toggle(move |an| {
                            m(HausN::Uebergabe(UebergabeNachricht::Automatisch(an)))
                        })
                        .into(),
                )
            }))
            .spacing(8)
        });
    column![
        fotos,
        hausgeschichte,
        space().height(4),
        titel(p.anzeigename(), tipp),
        liste
    ]
    .spacing(14)
    .into()
}

/// Einstellungen-Fenster als Dialog.
pub fn dialog(app: &App) -> Element<'_, Message> {
    let namen = bereiche(app);
    let gewaehlt = if app.einstellungen_fenster.bereich < namen.len() {
        app.einstellungen_fenster.bereich
    } else {
        0
    };
    let inhalt: Element<'_, Message> = match gewaehlt {
        0 => allgemein(app),
        1 => ansicht(app),
        2 => projekt(app),
        i => app
            .projekt()
            .and_then(|p| {
                let k = kontext(p);
                p.zusaetze
                    .iter()
                    .filter_map(|z| z.einstellungen(&k))
                    .nth(i - KERN_BEREICHE.len())
            })
            .unwrap_or_else(|| space().into()),
    };
    let bereiche: Vec<(&str, Message)> = namen
        .iter()
        .enumerate()
        .map(|(i, n)| (*n, Message::EinstellungenBereich(i)))
        .collect();
    gestalt::einstellungen(
        &bereiche,
        gewaehlt,
        container(inhalt).width(Length::Fill).into(),
        Message::EinstellungenSchliessen,
    )
}

/// Liste kurzer Namen als umbrechende Reihe von Marken (für die Seiten der Zusätze).
pub fn marken<'a>(namen: impl IntoIterator<Item = &'a str>) -> Element<'a, Message> {
    namen
        .into_iter()
        .fold(Row::new().spacing(6), |r, n| {
            r.push(
                container(text(n).size(13))
                    .padding([3, 8])
                    .style(stil::karte),
            )
        })
        .wrap()
        .vertical_spacing(6)
        .into()
}
