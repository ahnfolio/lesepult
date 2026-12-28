//! Seiten ohne Foto: Das Bild steht nur auf einer Webseite (Entwurf
//! `docs/superpowers/specs/2026-12-27-seite-ohne-foto-design.md`).
//!
//! * **Anlegen:** Dialog [`Dialog::SeiteOhneFoto`]; geschrieben wird im Hintergrund
//!   ([`lesepult_kern::anlegen::seite_ohne_foto`]), danach geht die Seite auf.
//! * **Quelle:** eine Zeile über dem Text. Den Link öffnet der Browser, nur auf Klick;
//!   **Lesepult ruft ihn nie selbst ab.**
//! * **Foto ergänzen:** kopiert eine Bilddatei in den Fotoordner und trägt sie ein.

use std::path::{Path, PathBuf};

use gestalt::{halbfett, hinweis, klein, stil, t};
use iced::widget::{Column, button, column, container, row, text, text_input};
use iced::{Alignment, Element, Length, Task};
use lesepult_kern::anlegen::{self, NeueSeite, naechste_nummer};
use lesepult_kern::datei::mit_frist_ergebnis;
use lesepult_kern::fundort::{Fundort, link_pruefen};
use lesepult_kern::ort::{self, Muster};

use crate::app::{App, Dialog, Message};
use crate::inspektor::InspektorReiter;
use crate::layout_vorschau::VorschauNachricht;
use crate::neu::{NeuNachricht, PRUEF_FRIST, fehlertext, knopf};
use crate::projekt::ProjektTab;
use crate::pruefen::OffeneSeite;
use crate::task::blockierend_ergebnis;

/// Knopf in Seitenübersicht und Seitenleiste.
pub const KNOPF: sprache::Wort = sprache::Wort::neu("Seite ohne Foto …", "Page without photo …");
pub const KNOPF_TIPP: sprache::Wort = sprache::Wort::neu(
    "Zum Abschreiben, wenn das Bild nur auf einer Webseite zu sehen ist",
    "For transcribing when the image can only be seen on a website",
);
pub const FOTO_ERGAENZEN: sprache::Wort = sprache::Wort::neu("Foto ergänzen …", "Add photo …");

fn antwortet_nicht() -> String {
    tr!(
        "Der Speicherort antwortet nicht.",
        "The storage location is not responding."
    )
    .into()
}

/// Eine Angabe zu einer neuen Seite.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Angabe {
    Buch,
    Seite,
    Archiv,
    Signatur,
    Link,
}

impl Angabe {
    pub fn titel(self) -> &'static str {
        match self {
            Angabe::Buch => tr!("Buch", "Book"),
            Angabe::Seite => tr!("Seite", "Page"),
            Angabe::Archiv => tr!("Archiv", "Archive"),
            Angabe::Signatur => tr!("Signatur", "Reference"),
            Angabe::Link => tr!("Link zum Bild", "Link to the image"),
        }
    }

    fn beispiel(self) -> &'static str {
        match self {
            Angabe::Buch => tr!("z. B. Taufbuch 1790–1812", "e.g. Baptisms 1790–1812"),
            Angabe::Seite => tr!("z. B. 013", "e.g. 013"),
            Angabe::Archiv => tr!("z. B. Staatsarchiv Musterstadt", "e.g. Sampletown Archive"),
            Angabe::Signatur => tr!("z. B. KB 004-01", "e.g. KB 004-01"),
            Angabe::Link => "https://…",
        }
    }

    /// Das Feld dazu in `n`.
    pub fn feld(self, n: &mut NeueSeite) -> &mut String {
        match self {
            Angabe::Buch => &mut n.buch,
            Angabe::Seite => &mut n.seite,
            a => a.quelle(&mut n.fundort),
        }
    }

    /// Das Feld dazu in der Quelle (Buch und Seite gehören nicht dazu; sie zählen als Link).
    pub fn quelle(self, f: &mut Fundort) -> &mut String {
        match self {
            Angabe::Archiv => &mut f.archiv,
            Angabe::Signatur => &mut f.signatur,
            _ => &mut f.link,
        }
    }
}

/// Dialog „Seite ohne Foto“.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeiteDialog {
    pub tab: u64,
    pub neu: NeueSeite,
    /// Archiv und Signatur, wie sie vom Buch vorgeschlagen sind; wer ein anderes Buch angibt,
    /// bekommt dessen Vorschlag, solange er selbst nichts eingetragen hat.
    vorschlag: (String, String),
    pub fehler: Option<String>,
    pub laeuft: bool,
}

/// Pfad der angelegten Seite, ob sie neu ist, und alle Seitendateien des Projekts.
pub type Angelegt = (String, bool, Vec<(String, PathBuf)>);

#[derive(Debug, Clone)]
pub enum OhneFotoNachricht {
    /// „Seite ohne Foto …“ im aktiven Projekt.
    Zeigen,
    /// „Nächste Seite“ über dem Text.
    Naechste,
    Angabe(Angabe, String),
    Anlegen,
    Angelegt(u64, Result<Angelegt, String>),
    /// Klick auf die Quelle über dem Text: Reiter „Seite“ rechts zeigen.
    Quelle,
    /// Den Link der offenen Seite dem Browser geben.
    ImBrowser,
    Geoeffnet(Result<(), String>),
    FotoWaehlen,
    /// Tab, Seite, gewählte Datei.
    FotoGewaehlt(u64, String, Option<PathBuf>),
    /// Tab, Seite, Pfad der Kopie im Fotoordner.
    FotoKopiert(u64, String, Result<String, String>),
}

impl OhneFotoNachricht {
    /// Ergebnis aus dem Hintergrund (keine Nutzeraktion)?
    pub fn hintergrund(&self) -> bool {
        use OhneFotoNachricht as N;
        matches!(
            self,
            N::Angelegt(..) | N::Geoeffnet(_) | N::FotoGewaehlt(..) | N::FotoKopiert(..)
        )
    }
}

/// Buch (Ordner) und Seite (Name) aus dem Pfad einer Seitendatei.
fn teilen(rel: &str) -> (&str, &str) {
    let stamm = rel.strip_suffix(".json").unwrap_or(rel);
    stamm.rsplit_once('/').unwrap_or(("", stamm))
}

/// Öffnet einen Link im Browser des Systems, nie über eine Shell. Der Link kommt aus einer
/// Datei, die jemand anders geschrieben haben kann: Es gehen nur Webadressen.
fn im_browser(link: &str) -> Result<(), String> {
    let link = link_pruefen(link)?;
    #[cfg(target_os = "macos")]
    let (programm, vorn): (_, &[&str]) = ("open", &[]);
    // `explorer` nimmt manche Adressen mit `?` nicht als Link.
    #[cfg(target_os = "windows")]
    let (programm, vorn): (_, &[&str]) = ("rundll32", &["url.dll,FileProtocolHandler"]);
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let (programm, vorn): (_, &[&str]) = ("xdg-open", &[]);
    let status = std::process::Command::new(programm)
        .args(vorn)
        .arg(link)
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(trf!(
            "{programm} endete mit {status}",
            "{programm} ended with {status}"
        ))
    }
}

/// Archiv und Signatur der letzten Seite dieses Buchs, die etwas davon nennt.
fn quelle_im_buch(t: &ProjektTab, buch: &str) -> (String, String) {
    let offen = t.offen.as_ref();
    t.seiten
        .iter()
        .rev()
        .filter(|k| teilen(&k.pfad).0 == buch.trim())
        .filter_map(|k| match offen.filter(|o| o.rel == k.pfad) {
            Some(o) => Some(&o.seite),
            None => t.bestand.get(&k.pfad),
        })
        .map(Fundort::von)
        .find(|f| !f.archiv.is_empty() || !f.signatur.is_empty())
        .map(|f| (f.archiv, f.signatur))
        .unwrap_or_default()
}

impl App {
    pub(crate) fn ohne_foto_nachricht(&mut self, n: OhneFotoNachricht) -> Task<Message> {
        use OhneFotoNachricht as N;
        match n {
            N::Zeigen => self.seite_dialog_zeigen(),
            N::Naechste => return self.naechste_ohne_foto(),
            N::Angabe(a, wert) => self.angabe(a, wert),
            N::Anlegen => return self.seite_anlegen(),
            N::Angelegt(tab, ergebnis) => return self.seite_angelegt(tab, ergebnis),
            N::Quelle => {
                if let Some(t) = self.projekt_mut() {
                    t.inspektor_an = true;
                    if let Some(o) = t.offen.as_mut() {
                        o.inspektor = InspektorReiter::Seite;
                    }
                }
            }
            N::ImBrowser => {
                let Some(o) = self.projekt().and_then(|t| t.offen.as_ref()) else {
                    return Task::none();
                };
                let link = Fundort::von(&o.seite).link;
                return Task::perform(blockierend_ergebnis(move || im_browser(&link)), |r| {
                    Message::OhneFoto(N::Geoeffnet(r))
                });
            }
            N::Geoeffnet(Ok(())) => {}
            N::Geoeffnet(Err(e)) => self.melden(
                trf!("Link nicht geöffnet: {e}", "Link not opened: {e}"),
                true,
                None,
            ),
            N::FotoWaehlen => return self.foto_waehlen(),
            N::FotoGewaehlt(_, _, None) => {}
            N::FotoGewaehlt(tab, rel, Some(quelle)) => {
                return self.foto_kopieren(tab, rel, quelle);
            }
            N::FotoKopiert(tab, rel, ergebnis) => {
                return self.foto_kopiert(tab, &rel, ergebnis);
            }
        }
        Task::none()
    }

    fn seite_dialog(&mut self) -> Option<&mut SeiteDialog> {
        match &mut self.dialog {
            Some(Dialog::SeiteOhneFoto(d)) => Some(d),
            _ => None,
        }
    }

    /// Vorgefüllt aus dem Buch der gewählten Seite. Die Nummer nur, wenn dessen letzte Seite
    /// auch kein Foto hat: Nach „DSC04746“ ist „DSC04747“ kein guter Name.
    fn seite_dialog_zeigen(&mut self) {
        let Some(t) = self.projekt().filter(|t| t.projekt.muster == Muster::Frei) else {
            return;
        };
        let jetzt = t.offen.as_ref().map(|o| &o.rel).or(t.gewaehlt.as_ref());
        let buch = jetzt.map_or("", |r| teilen(r).0).to_owned();
        let seite = t
            .seiten
            .iter()
            .rev()
            .map(|k| k.pfad.as_str())
            .find(|r| teilen(r).0 == buch)
            .filter(|r| {
                t.bestand
                    .get(*r)
                    .is_some_and(lesepult_kern::bilder::ohne_foto)
            })
            .map(|r| naechste_nummer(teilen(r).1))
            .unwrap_or_default();
        let quelle = quelle_im_buch(t, &buch);
        let tab = t.id;
        self.seite_dialog_mit(tab, buch, seite, quelle);
    }

    fn seite_dialog_mit(
        &mut self,
        tab: u64,
        buch: String,
        seite: String,
        (archiv, signatur): (String, String),
    ) {
        self.dialog_zeigen(Dialog::SeiteOhneFoto(Box::new(SeiteDialog {
            tab,
            vorschlag: (archiv.clone(), signatur.clone()),
            neu: NeueSeite {
                buch,
                seite,
                fundort: Fundort {
                    archiv,
                    signatur,
                    link: String::new(),
                },
            },
            fehler: None,
            laeuft: false,
        })));
    }

    /// „Nächste Seite“: Gibt es sie schon, geht sie auf, sonst der Dialog.
    fn naechste_ohne_foto(&mut self) -> Task<Message> {
        let Some((t, o)) = self
            .projekt()
            .and_then(|t| Some((t, t.offen.as_ref()?)))
            .filter(|(t, _)| t.projekt.muster == Muster::Frei)
        else {
            return Task::none();
        };
        let (buch, seite) = teilen(&o.rel);
        let naechste = naechste_nummer(seite);
        let da = t
            .seiten
            .iter()
            .map(|k| &k.pfad)
            .find(|r| {
                let (b, s) = teilen(r);
                !naechste.is_empty() && b == buch && s.to_lowercase() == naechste.to_lowercase()
            })
            .cloned();
        if let Some(rel) = da {
            return self.seite_zeigen(t.projekt.daten.clone(), rel);
        }
        let f = Fundort::von(&o.seite);
        let (tab, buch) = (t.id, buch.to_owned());
        self.seite_dialog_mit(tab, buch, naechste, (f.archiv, f.signatur));
        Task::none()
    }

    fn angabe(&mut self, a: Angabe, wert: String) {
        let Some(tab) = self.seite_dialog().filter(|d| !d.laeuft).map(|d| d.tab) else {
            return;
        };
        let vorschlag = match a {
            Angabe::Buch => self.tab_mit_id(tab).map(|t| quelle_im_buch(t, &wert)),
            _ => None,
        };
        let Some(d) = self.seite_dialog() else {
            return;
        };
        d.fehler = None;
        *a.feld(&mut d.neu) = wert;
        let f = &mut d.neu.fundort;
        if let Some(neu) = vorschlag
            && (&f.archiv, &f.signatur) == (&d.vorschlag.0, &d.vorschlag.1)
        {
            (f.archiv, f.signatur) = neu.clone();
            d.vorschlag = neu;
        }
    }

    fn seite_anlegen(&mut self) -> Task<Message> {
        let frist = self.frist();
        let Some((tab, neu)) = self
            .seite_dialog()
            .filter(|d| !d.laeuft)
            .map(|d| (d.tab, d.neu.clone()))
        else {
            return Task::none();
        };
        let Some(p) = self.tab_mit_id(tab).map(|t| t.projekt.clone()) else {
            self.dialog = None;
            return Task::none();
        };
        if let Some(d) = self.seite_dialog() {
            d.laeuft = true;
            d.fehler = None;
        }
        Task::perform(
            blockierend_ergebnis(move || {
                mit_frist_ergebnis(frist, move || {
                    let (rel, neu) = anlegen::seite_ohne_foto(&p, &neu)?;
                    let alle = ort::seitendateien(&p).map_err(|e| e.to_string())?;
                    Ok((rel, neu, alle))
                })
                .map_err(|_| antwortet_nicht())?
            }),
            move |r| Message::OhneFoto(OhneFotoNachricht::Angelegt(tab, r)),
        )
    }

    fn seite_angelegt(&mut self, tab: u64, ergebnis: Result<Angelegt, String>) -> Task<Message> {
        // Ohne den Dialog (Esc) bleibt offen, was der Nutzer inzwischen tut.
        let wartet = self
            .seite_dialog()
            .is_some_and(|d| d.tab == tab && d.laeuft);
        let (rel, neu, dateien) = match ergebnis {
            Ok(a) => a,
            Err(e) => {
                match self.seite_dialog().filter(|_| wartet) {
                    Some(d) => {
                        d.laeuft = false;
                        d.fehler = Some(e);
                    }
                    None => self.melden(
                        trf!("Seite nicht angelegt: {e}", "Page not created: {e}"),
                        true,
                        None,
                    ),
                }
                return Task::none();
            }
        };
        if wartet {
            self.dialog = None;
        }
        let Some(t) = self.tab_mit_id(tab) else {
            return Task::none();
        };
        t.dateien_ergaenzen(dateien);
        let daten = t.projekt.daten.clone();
        let lesen = t.lesen_starten();
        if !wartet {
            return lesen;
        }
        if !neu {
            self.melden(
                tr!(
                    "Diese Seite gibt es schon. Sie ist jetzt offen, die Angaben aus dem Dialog sind nicht eingetragen.",
                    "This page already exists. It is open now; the details from the dialog were not entered."
                ),
                false,
                None,
            );
        }
        Task::batch([lesen, self.seite_zeigen(daten, rel)])
    }

    /// Öffnet die Seite `rel` des Projekts in `daten`, sobald sie gelesen ist.
    pub(crate) fn seite_zeigen(&mut self, daten: PathBuf, rel: String) -> Task<Message> {
        self.oeffnen_sobald = Some((daten, rel));
        self.seite_zeigen_weiter()
    }

    /// Nach jedem Lesen: Ist die Seite aus [`App::seite_zeigen`] da, geht sie auf.
    pub(crate) fn seite_zeigen_weiter(&mut self) -> Task<Message> {
        let Some((daten, rel)) = self.oeffnen_sobald.clone() else {
            return Task::none();
        };
        let Some(t) = self.projekt().filter(|t| t.projekt.daten == daten) else {
            return Task::none();
        };
        let fehlt = t.ladefehler.iter().any(|(r, _)| *r == rel);
        if fehlt || t.bestand.contains_key(&rel) {
            self.oeffnen_sobald = None;
        }
        if fehlt || self.oeffnen_sobald.is_some() {
            return Task::none();
        }
        Task::done(Message::SeiteOeffnen(rel))
    }

    fn foto_waehlen(&mut self) -> Task<Message> {
        let Some((tab, fotos, rel)) = self.projekt().and_then(|t| {
            let o = t.offen.as_ref().filter(|o| o.ohne_foto())?;
            Some((t.id, t.projekt.fotos.is_some(), o.rel.clone()))
        }) else {
            return Task::none();
        };
        if !fotos {
            self.melden(
                tr!(
                    "Das Foto kommt in den Fotoordner des Projekts. Bitte erst einen Ordner dafür wählen.",
                    "The photo goes into the project’s photo folder. Please choose a folder for it first."
                ),
                false,
                Some((
                    tr!("Fotoordner wählen …", "Choose photo folder …"),
                    Message::Neu(NeuNachricht::OrdnerWaehlen),
                )),
            );
            return Task::none();
        }
        Task::perform(
            async {
                rfd::AsyncFileDialog::new()
                    .set_title(tr!(
                        "Foto dieser Seite wählen",
                        "Choose the photo of this page"
                    ))
                    .add_filter(tr!("Fotos", "Photos"), &["jpg", "jpeg", "png"])
                    .pick_file()
                    .await
                    .map(|h| h.path().to_path_buf())
            },
            move |p| Message::OhneFoto(OhneFotoNachricht::FotoGewaehlt(tab, rel.clone(), p)),
        )
    }

    fn foto_kopieren(&mut self, tab: u64, rel: String, quelle: PathBuf) -> Task<Message> {
        let frist = self.frist().max(PRUEF_FRIST);
        let Some(p) = self.tab_mit_id(tab).map(|t| t.projekt.clone()) else {
            return Task::none();
        };
        let r = rel.clone();
        Task::perform(
            blockierend_ergebnis(move || {
                mit_frist_ergebnis(frist, move || {
                    anlegen::foto_ergaenzen(&p, &r, Path::new(&quelle))
                })
                .map_err(|_| antwortet_nicht())?
            }),
            move |e| Message::OhneFoto(OhneFotoNachricht::FotoKopiert(tab, rel.clone(), e)),
        )
    }

    fn foto_kopiert(
        &mut self,
        tab: u64,
        rel: &str,
        ergebnis: Result<String, String>,
    ) -> Task<Message> {
        let foto = match ergebnis {
            Ok(f) => f,
            Err(e) => {
                self.melden(
                    trf!("Foto nicht ergänzt: {e}", "Photo not added: {e}"),
                    true,
                    None,
                );
                return Task::none();
            }
        };
        let offen = self
            .tab_mit_id(tab)
            .and_then(|t| t.offen.as_mut())
            .filter(|o| o.rel == rel && o.ohne_foto() && !o.gesperrt());
        let Some(o) = offen else {
            self.melden(
                trf!(
                    "Das Foto liegt jetzt im Fotoordner ({foto}), ist aber noch nicht eingetragen. Öffne die Seite und wähle es dort noch einmal.",
                    "The photo is now in the photo folder ({foto}) but not entered yet. Open the page and choose it there once more."
                ),
                true,
                None,
            );
            return Task::none();
        };
        o.schritt_abschliessen();
        o.aendern_als(tr!("Foto ergänzt", "Photo added"), |s| {
            anlegen::foto_eintragen(s, rel, &foto);
        });
        o.schritt_abschliessen();
        self.melden(
            tr!(
                "Foto ergänzt. Der Text ist noch nicht den Zeilen im Foto zugeordnet.",
                "Photo added. The text is not matched to the lines in the photo yet."
            ),
            false,
            Some((
                tr!(
                    "Felder und Zeilen aus dem Foto …",
                    "Regions and lines from the photo …"
                ),
                Message::Vorschau(VorschauNachricht::Erkennen),
            )),
        );
        self.foto_gewechselt(tab)
    }

    /// Die offene Seite hat ein Foto bekommen oder (Rückgängig) wieder keins.
    pub(crate) fn foto_gewechselt(&mut self, tab: u64) -> Task<Message> {
        let laden = self.drehung_geaendert(tab);
        if let Some(o) = self.tab_mit_id(tab).and_then(|t| t.offen.as_mut()) {
            // Das Foto hat ein eigenes Feld; ohne Foto zählt das der Seite.
            o.feld = o.spiegel_feld.filter(|_| o.ohne_foto());
            o.einpassen();
        }
        laden
    }
}

// ---------- Ansicht ----------

fn n(n: OhneFotoNachricht) -> Message {
    Message::OhneFoto(n)
}

/// Beschriftetes Feld einer Angabe.
pub(crate) fn angabe_feld<'a>(
    a: Angabe,
    wert: &'a str,
    frei: bool,
    aendern: impl Fn(Angabe, String) -> Message + 'a,
    fertig: Message,
) -> Element<'a, Message> {
    column![
        t(a.titel()),
        text_input(a.beispiel(), wert)
            .on_input_maybe(frei.then_some(move |s| aendern(a, s)))
            .on_submit(fertig)
            .size(14)
            .padding([7, 10])
            .style(stil::feld),
    ]
    .spacing(4)
    .width(Length::Fill)
    .into()
}

/// Die Felder für Buch, Seite und Quelle, wie im Dialog und in „Neues Projekt“.
pub(crate) fn angaben<'a>(
    s: &'a NeueSeite,
    frei: bool,
    aendern: impl Fn(Angabe, String) -> Message + Copy + 'a,
    fertig: Message,
) -> Element<'a, Message> {
    let feld = |a, wert| angabe_feld(a, wert, frei, aendern, fertig.clone());
    column![
        row![
            container(feld(Angabe::Buch, &s.buch)).width(Length::FillPortion(3)),
            container(feld(Angabe::Seite, &s.seite)).width(Length::FillPortion(1)),
        ]
        .spacing(12),
        column![
            halbfett(tr!("Quelle", "Source"), 13),
            klein(tr!(
                "Freiwillig. Den Link öffnet dein Browser, Lesepult lädt nichts herunter.",
                "Optional. Your browser opens the link; Lesepult downloads nothing."
            )),
        ]
        .spacing(2),
        row![
            feld(Angabe::Archiv, &s.fundort.archiv),
            feld(Angabe::Signatur, &s.fundort.signatur),
        ]
        .spacing(12),
        feld(Angabe::Link, &s.fundort.link),
    ]
    .spacing(12)
    .into()
}

pub fn dialog(d: &SeiteDialog) -> Element<'_, Message> {
    let frei = !d.laeuft;
    let inhalt = Column::new()
        .spacing(16)
        .push(angaben(
            &d.neu,
            frei,
            |a, s| n(OhneFotoNachricht::Angabe(a, s)),
            n(OhneFotoNachricht::Anlegen),
        ))
        .push(fehlertext(d.fehler.as_ref()));
    let bereit = frei && !d.neu.seite.trim().is_empty();
    gestalt::dialog(
        tr!("Seite ohne Foto", "Page without photo"),
        None,
        inhalt.into(),
        vec![
            knopf(
                tr!("Abbrechen", "Cancel"),
                Some(Message::MenueSchliessen),
                false,
            ),
            knopf(
                tr!("Seite anlegen", "Create page"),
                bereit.then(|| n(OhneFotoNachricht::Anlegen)),
                true,
            ),
        ],
        560.0,
        Message::MenueSchliessen,
    )
}

/// Unter dieser Breite stehen die Knöpfe der Quellenzeile unter der Quelle.
const ZWEI_REIHEN: f32 = 480.0;

/// Die Zeile über dem Text einer Seite ohne Foto: Quelle, Browser, nächste Seite. `breite`
/// ist der Platz dafür.
pub(crate) fn quellenzeile<'a>(
    tab: &'a ProjektTab,
    o: &'a OffeneSeite,
    breite: f32,
) -> Element<'a, Message> {
    let f = Fundort::von(&o.seite);
    let knopf = |wort: &'static str, m: OhneFotoNachricht| {
        button(t(wort).wrapping(text::Wrapping::None))
            .padding([5, 12])
            .style(stil::knopf)
            .on_press(n(m))
    };
    let quelle = f
        .kurz()
        .unwrap_or_else(|| tr!("Quelle angeben …", "Add source …").into());
    let titel = hinweis(
        button(
            column![
                text(crate::abschrift::kopf_titel(o))
                    .size(13)
                    .font(stil::SANS_HALBFETT)
                    .wrapping(text::Wrapping::None),
                t(quelle).style(stil::text2).wrapping(text::Wrapping::None),
            ]
            .spacing(2),
        )
        .padding([2, 4])
        .width(Length::Fill)
        .clip(true)
        .style(stil::flach)
        .on_press(n(OhneFotoNachricht::Quelle)),
        tr!(
            "Quelle ändern oder ein Foto ergänzen",
            "Change the source or add a photo"
        ),
    );
    let mut knoepfe = row![].spacing(8);
    if link_pruefen(&f.link).is_ok() {
        knoepfe = knoepfe.push(hinweis(
            knopf(
                tr!("Im Browser öffnen", "Open in browser"),
                OhneFotoNachricht::ImBrowser,
            ),
            f.link.clone(),
        ));
    }
    if tab.projekt.muster == Muster::Frei {
        knoepfe = knoepfe.push(hinweis(
            knopf(
                tr!("Nächste Seite", "Next page"),
                OhneFotoNachricht::Naechste,
            ),
            tr!(
                "Öffnet die nächste Seite dieses Buchs; gibt es sie noch nicht, legst du sie an",
                "Opens the next page of this book; if it does not exist yet, you create it"
            ),
        ));
    }
    let inhalt: Element<'a, Message> = if breite < ZWEI_REIHEN {
        column![titel, knoepfe].spacing(6).into()
    } else {
        row![titel, knoepfe]
            .spacing(8)
            .align_y(Alignment::Center)
            .into()
    };
    container(inhalt)
        .padding([8, 12])
        .width(Length::Fill)
        .style(stil::karte)
        .into()
}
