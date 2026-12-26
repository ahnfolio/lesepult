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
use crate::zusaetze::kontext::Kontext;
use gestalt::{halbfett, hinweis, info, stil, t};

/// Kleinste und größte Frist in Sekunden. Weniger als eine Sekunde meldet jeden
/// langsamen Speicherort als hängend; mehr als zehn Minuten hieße, dass die App bei einem
/// hängenden Speicherort praktisch ewig wartet.
pub const FRIST_MIN: u64 = 1;
pub const FRIST_MAX: u64 = 600;

/// Sichtbare Ablehnung einer ungültigen Frist.
pub const FRIST_UNGUELTIG: &str = "Eine ganze Zahl von 1 bis 600 eingeben – nicht gespeichert.";

/// Schriftgröße der Abschrift in Punkten.
pub const SCHRIFT_MIN: u16 = 13;
pub const SCHRIFT_MAX: u16 = 20;

/// Schriftgröße der Abschrift aus den Einstellungen, auf 13–20 begrenzt.
pub fn schrift(e: &lesepult_kern::einstellungen::AppEinstellungen) -> f32 {
    f32::from(e.schriftgroesse.clamp(SCHRIFT_MIN, SCHRIFT_MAX))
}

/// Die drei Bereiche des Kerns; danach kommen die Seiten der Zusätze.
pub const KERN_BEREICHE: [&str; 3] = ["Allgemein", "Ansicht", "Projekt"];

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
    let mut namen = KERN_BEREICHE.to_vec();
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
                        let mut dialog = rfd::AsyncFileDialog::new()
                            .set_title("Ordner der Python-App wählen (mit pruefen.py)");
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
                    self.einstellungen_fenster.frist_fehler = Some(FRIST_UNGUELTIG.into());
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

/// Überschrift eines Abschnitts mit ⓘ.
fn titel<'a>(name: &'a str, tipp: &'a str) -> Element<'a, Message> {
    row![halbfett(name, 15), info(tipp)]
        .spacing(8)
        .align_y(Alignment::Center)
        .into()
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

/// Überschrift mit ⓘ links und einem Bedienelement rechts.
fn zeile<'a>(name: &'a str, tipp: &'a str, rechts: Element<'a, Message>) -> Element<'a, Message> {
    row![titel(name, tipp), space().width(Length::Fill), rechts]
        .spacing(8)
        .align_y(Alignment::Center)
        .into()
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
            text("Die Einstellungsdatei ist nicht lesbar – Änderungen gelten nur bis zum Beenden.")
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
        t("Sekunden"),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    c = c
        .push(zeile(
            "Python-App",
            "Ordner der Python-App (mit pruefen.py); ihre Projekte, Fotos und Arbeitsordner gelten auch hier.",
            knopf("Wählen …", Some(Message::ProgrammordnerWaehlen)),
        ))
        .push(pfad_text(e.programmordner.as_deref(), "nicht gefunden"))
        .push(hinweis(
            button(t("Projekte aus der Python-App übernehmen"))
                .padding([6, 12])
                .style(stil::knopf)
                .on_press_maybe(
                    e.programmordner
                        .is_some()
                        .then_some(Message::PythonProjekteUebernehmen),
                ),
            "Projekte aus einstellungen.json der Python-App unter „Zuletzt geöffnet“ holen",
        ))
        .push(space().height(8))
        .push(titel(
            "Arbeitsordner",
            "Arbeitskopien der Fotos (_bilder) und Sicherungen (_sicherung) für Projekte, die die Python-App nicht kennt; Projekte der Python-App nutzen deren Arbeitsordner.",
        ))
        .push(pfad_text(Some(&app.arbeit_wurzel), ""))
        .push(space().height(8))
        .push(zeile(
            "Nachschlagewerk (alle Projekte)",
            "Gemeinsamer Ordner der Einträge für alle Projekte. Ohne Wahl sucht Lesepult ihn am üblichen Ort in der Nextcloud; angelegt wird er nie ungefragt.",
            knopf("Wählen …", Some(Message::NachschlagenOrdnerWaehlen)),
        ))
        .push(pfad_text(
            e.nachschlagewerk.as_deref(),
            "nicht gewählt (wird gesucht)",
        ))
        .push(space().height(8))
        .push(zeile(
            "Frist für den Speicherort",
            "So lange wartet Lesepult auf Dateien (etwa in der Nextcloud), bevor es meldet, dass der Speicherort nicht antwortet. Ganze Sekunden von 1 bis 600.",
            frist.into(),
        ))
        .push(space().height(8))
        .push(schalter(
            "Nach neuen Fassungen suchen",
            "Beim Start, höchstens einmal am Tag. Lesepult fragt dafür bei GitHub nach und schickt nichts über dich oder deine Projekte mit. Eingebaut wird eine neue Fassung nur auf Klick.",
            e.aktualisierung.suchen,
            Some(|an| Message::Aktualisierung(AktualisierungNachricht::SuchenBeimStart(an))),
        ));
    if let Some(fehler) = &f.frist_fehler {
        c = c.push(text(fehler.as_str()).size(13).color(stil::ROT));
    }
    scrollable(c).height(Length::Fill).into()
}

/// Ein Schalter mit Namen links und Tooltip.
fn schalter<'a>(
    name: &'a str,
    tipp: &'a str,
    an: bool,
    nachricht: Option<fn(bool) -> Message>,
) -> Element<'a, Message> {
    row![
        hinweis(t(name), tipp),
        space().width(Length::Fill),
        toggler(an)
            .on_toggle_maybe(nachricht)
            .size(18)
            .style(stil::schalter),
    ]
    .align_y(Alignment::Center)
    .into()
}

/// Bereich „Ansicht“.
fn ansicht(app: &App) -> Element<'_, Message> {
    let e = &app.einstellungen;
    let groessen: Vec<u16> = (SCHRIFT_MIN..=SCHRIFT_MAX).collect();
    column![
        row![
            hinweis(
                t("Schriftgröße der Abschrift"),
                "Schrift der Abschrift-Liste und des Feldes beim Bearbeiten (13 bis 20 Punkt, Standard 14); die Zeilen werden mit ihr höher. Die Spiegelseite nimmt ihre Größe aus dem Foto."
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
            "Markierungen im Foto",
            "Zeilenmarkierung, Marken der unsicheren Stellen und Spaltenlinien im Foto (Ansicht › Markierungen schaltet sie je Seite um)",
            e.marken,
            Some(Message::MarkenStandard),
        ),
        schalter(
            "Foto und Abschrift gekoppelt",
            "Standard für Projekte ohne eigene Wahl unter Ansicht › „Foto und Text gekoppelt“: Foto und Abschrift folgen einander",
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
        return t("Kein Projekt geöffnet.").style(stil::gedaempft).into();
    };
    let ein = p.projekt.zusaetze_ein().ein;
    let tipp = "Nur Anzeige: Solange die Python-App projekt.json liest, schaltet Lesepult Zusätze dort nicht um.";
    let liste = crate::zusaetze::alle()
        .into_iter()
        .fold(Column::new().spacing(12), |c, z| {
            let an = ein.contains(&z.id());
            c.push(
                row![
                    t(z.name()),
                    space().width(Length::Fill),
                    hinweis(toggler(an).size(18).style(stil::schalter), tipp),
                ]
                .align_y(Alignment::Center),
            )
        });
    let fotos = column![
        zeile(
            "Fotoordner",
            "Ordner mit den Originalfotos dieses Projekts. Lesepult merkt ihn sich nur für diesen Rechner.",
            knopf(
                "Wählen …",
                Some(Message::Neu(crate::neu::NeuNachricht::OrdnerWaehlen)),
            ),
        ),
        pfad_text(p.projekt.fotos.as_deref(), "nicht gewählt"),
    ]
    .spacing(8);
    let hausgeschichte = Workspace::fuer(p)
        .contains(&Workspace::Aufbereiten)
        .then(|| {
            let datei = app.einstellungen.hausgeschichte(&p.projekt.daten);
            let m = |n| Message::Aufbereiten(n);
            let knoepfe = Row::new()
                .spacing(8)
                .push(datei.map(|_| knopf("Entfernen", Some(m(HausN::HausEntfernen)))))
                .push(knopf("Wählen …", Some(m(HausN::HausWaehlen))));
            column![
                zeile(
                    "Hausgeschichte",
                    "Projektdatei des Programms Hausgeschichte, falls du es benutzt. Lesepult liest daraus nur, welche Namen in einem Haus bekannt sind, und ändert sie nie. Gemerkt nur für diesen Rechner.",
                    knoepfe.into(),
                ),
                pfad_text(datei.map(|d| d.as_path()), "nicht gewählt"),
            ]
            .push(datei.map(|_| space().height(4)))
            .push(datei.map(|_| {
                zeile(
                    "KI darf Namen nachschlagen",
                    "Nur wenn du eine KI mit Lesepult verbunden hast: Sie darf zu unsicher gelesenen Namen nachsehen, wer in diesem Haus bekannt ist, und dir einen Namen vorschlagen. Diese Namen gehen dabei an den Anbieter der KI. In die Abschrift kommt nur, was du in „Prüfen“ übernimmst.",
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
                    "Änderungen automatisch übergeben",
                    "Nach jeder Änderung schreibt Lesepult die Übergabedatei neben die Projektdatei. Der Wortlaut der Abschrift, Fotos und ungelesene Kurzschrift sind nie dabei.",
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
