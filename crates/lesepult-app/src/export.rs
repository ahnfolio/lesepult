//! Dialog „Exportieren“ (Task 33): Umfang, Format, Optionen, Ziel, Schreiben im Hintergrund.
//!
//! * **Öffnen:** Datei-Ansicht › „Exportieren …“, Menü Datei › „Exportieren …“, Strg/Cmd+E
//!   (`ExportZeigen`). Die letzten Wahlen (Umfang, Format, Optionen, Zielordner) merkt die
//!   App je Projekt in den Einstellungen (`export` › Projektname).
//! * **Umfang:** ganzes Projekt, ein Band bzw. Ordner, der aktuelle Filter (und die Suche)
//!   der Seitenübersicht oder diese Seite (die offene, sonst die gewählte). Nicht lesbare
//!   Seiten im Umfang führen zur Rückfrage „n Seiten nicht lesbar – ohne sie exportieren?“.
//! * **Formate:** Text, Word, ODT mit Textfeldern (je Block oder je Zeile, Foto als
//!   Hintergrund) und die Formate der eingeschalteten Zusätze ([`Zusatz::exportformate`]);
//!   PDF, TEI und PAGE-XML stehen deaktiviert da („kommt später“).
//! * **Text des Exports** kommt immer aus dem Kern ([`lesepult_kern::export`]): Kurzschrift
//!   bleibt Platzhalter (Regel R76), ohne Platzhalter das neutrale „…“ (R33).
//! * **Ablauf:** „Exportieren …“ → Speichern-Dialog des Systems (`ExportZiel` →
//!   `ExportZielGewaehlt`, in Tests direkt gesendet) → offene Zeile übernommen (sonst
//!   „Nicht exportiert: …“ mit der Ablehnung, R89) → offene Änderungen werden gespeichert und
//!   ausstehende Änderungen anderer Seiten aus „Fundstellen“/„Ersetzen“ abgewartet
//!   ([`App::export_weiter`] nach jedem `Gespeichert`, `Takt` und jeder Fundstellen-Nachricht)
//!   → Schreiben im Hintergrund
//!   (`task::blockierend`; Fotos und das Schreiben der Datei je mit der Frist des Projekts)
//!   → Meldung „37 Seiten exportiert“ mit „Im Ordner zeigen“. Die Seiten kommen aus dem
//!   Bestand des Tabs (nach dem Speichern auf dem Stand der Platte); eine Seite wird nie
//!   verändert.
//!
//! [`Zusatz::exportformate`]: crate::zusaetze::Zusatz::exportformate

use std::fmt;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use iced::widget::{Column, Row, button, checkbox, column, pick_list, row, space, text};
use iced::{Alignment, Element, Length, Task};
use lesepult_kern::bilder;
use lesepult_kern::datei::{FristFehler, mit_frist, mit_frist_ergebnis};
use lesepult_kern::export::{
    AuszeichnungAls, Docx, ExportOptionen, Exportformat, FotoFuerExport, OdtFelder, OdtJe, Text,
    UnsicherAls, export_schreiben,
};
use lesepult_kern::seite::{Seite, SeitenStand};
use lesepult_kern::uebersicht::SeiteKurz;
use serde_json::{Map, Value, json};

use crate::app::{App, Dialog, Message};
use crate::projekt::ProjektTab;
use crate::seiten::{self, anzahl, gruppen_titel};
use crate::speicherdienst::{HAENGT, SpeicherStatus};
use crate::task::blockierend;
use crate::weitergabe::WeitergabeNachricht;
use gestalt::{halbfett, hinweis, stil};

/// Foto zur `rel` einer Seite (wie `OdtFelder::foto`).
type FotoQuelle = Box<dyn Fn(&str) -> Option<FotoFuerExport> + Send + Sync>;

/// Nummer des Formats „Text“ in [`formate`].
pub const FORMAT_TEXT: usize = 0;
/// „Word“.
pub const FORMAT_WORD: usize = 1;
/// „ODT mit Textfeldern“.
pub const FORMAT_ODT: usize = 2;
/// Formate, die später kommen (deaktiviert, Tooltip [`KOMMT_SPAETER`]).
pub const SPAETER: [&str; 3] = ["PDF", "TEI", "PAGE-XML"];
pub const KOMMT_SPAETER: sprache::Wort = sprache::Wort::neu("kommt später", "coming later");
/// Meldung, solange vor dem Export gespeichert wird.
pub const VOR_DEM_EXPORT: sprache::Wort =
    sprache::Wort::neu("Wird vorher gespeichert …", "Saving first …");

const UNTERZEILE: sprache::Wort = sprache::Wort::neu(
    "Schreibt eine Datei aus den Abschriften; die Seiten bleiben unverändert.",
    "Writes a file from the transcriptions; the pages stay unchanged.",
);
const RUECKFRAGE_TIPP: sprache::Wort = sprache::Wort::neu(
    "Nicht lesbare Seiten fehlen im Export. „Erneut versuchen“ in der Seitenübersicht liest sie noch einmal.",
    "Unreadable pages are missing from the export. “Try again” in the page overview reads them once more.",
);

/// Umfang des Exports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExportUmfang {
    /// Alle Seiten des Projekts.
    Projekt,
    /// Die Seiten eines Bandes bzw. Ordners (`gruppe` der Übersicht, leer: ohne Ordner).
    Gruppe(String),
    /// Die Seiten, die Filter und Suche der Seitenübersicht gerade zeigen.
    Filter,
    /// Diese Seite (die offene, sonst die gewählte).
    Seite,
}

/// Eine Option des Dialogs (mit `bool`: an/aus bzw. bei Wahlen „gewählt“).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportOption {
    /// `true`: zeilengetreu, `false`: fließend.
    Zeilengetreu,
    Auszeichnung(AuszeichnungAls),
    /// Unsichere Stellen kennzeichnen (`[?]`).
    Unsicher,
    /// Lesarten als Fußnote (nur mit gekennzeichneten Stellen).
    Lesarten,
    /// `⟨?⟩` für ungelesene Kurzschrift (sonst das neutrale „…“).
    Platzhalter,
    NurGeprueft,
    /// Seitenköpfe mit Fotonummer.
    Seitenkoepfe,
    /// Im Seitenkopf auch die Quelle.
    Quelle,
    /// Nur ODT: ein Feld je Block oder je Zeile.
    OdtJe(OdtJe),
    /// Nur ODT: Foto als Hintergrund.
    FotoHintergrund,
}

/// Die Optionen des Dialogs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wahl {
    pub zeilengetreu: bool,
    pub auszeichnung: AuszeichnungAls,
    pub unsicher: bool,
    pub lesarten: bool,
    pub platzhalter: bool,
    pub nur_geprueft: bool,
    pub seitenkoepfe: bool,
    pub quelle: bool,
    pub odt_je: OdtJe,
    pub foto_hintergrund: bool,
}

impl Default for Wahl {
    fn default() -> Self {
        let o = ExportOptionen::default();
        Wahl {
            zeilengetreu: o.zeilengetreu,
            auszeichnung: o.auszeichnung,
            unsicher: o.unsicher != UnsicherAls::Unmarkiert,
            lesarten: o.unsicher == UnsicherAls::KlammerUndLesarten,
            platzhalter: o.platzhalter,
            nur_geprueft: o.nur_geprueft,
            seitenkoepfe: o.seitenkoepfe,
            quelle: o.quelle,
            odt_je: OdtJe::Block,
            foto_hintergrund: o.foto_hintergrund,
        }
    }
}

fn auszeichnung_name(a: AuszeichnungAls) -> &'static str {
    match a {
        AuszeichnungAls::Formatierung => "formatierung",
        AuszeichnungAls::Apparat => "apparat",
        AuszeichnungAls::Weglassen => "weglassen",
    }
}

impl Wahl {
    /// Setzt eine Option; bei Wahlen (Auszeichnung, ODT je …) zählt nur `an = true`.
    pub fn setzen(&mut self, o: ExportOption, an: bool) {
        match o {
            ExportOption::Zeilengetreu => self.zeilengetreu = an,
            ExportOption::Auszeichnung(a) if an => self.auszeichnung = a,
            ExportOption::Auszeichnung(_) => {}
            ExportOption::Unsicher => self.unsicher = an,
            ExportOption::Lesarten => self.lesarten = an,
            ExportOption::Platzhalter => self.platzhalter = an,
            ExportOption::NurGeprueft => self.nur_geprueft = an,
            ExportOption::Seitenkoepfe => self.seitenkoepfe = an,
            ExportOption::Quelle => self.quelle = an,
            ExportOption::OdtJe(j) if an => self.odt_je = j,
            ExportOption::OdtJe(_) => {}
            ExportOption::FotoHintergrund => self.foto_hintergrund = an,
        }
    }

    /// Die Optionen des Kerns für die Seiten `umfang` (`rel`, ausdrücklich, nie leer).
    pub fn optionen(&self, umfang: Vec<String>) -> ExportOptionen {
        ExportOptionen {
            umfang,
            zeilengetreu: self.zeilengetreu,
            auszeichnung: self.auszeichnung,
            unsicher: match (self.unsicher, self.lesarten) {
                (false, _) => UnsicherAls::Unmarkiert,
                (true, false) => UnsicherAls::Klammer,
                (true, true) => UnsicherAls::KlammerUndLesarten,
            },
            platzhalter: self.platzhalter,
            nur_geprueft: self.nur_geprueft,
            seitenkoepfe: self.seitenkoepfe,
            quelle: self.quelle,
            foto_hintergrund: self.foto_hintergrund,
        }
    }

    fn als_json(&self) -> Value {
        json!({
            "zeilengetreu": self.zeilengetreu,
            "auszeichnung": auszeichnung_name(self.auszeichnung),
            "unsicher": self.unsicher,
            "lesarten": self.lesarten,
            "platzhalter": self.platzhalter,
            "nur_geprueft": self.nur_geprueft,
            "seitenkoepfe": self.seitenkoepfe,
            "quelle": self.quelle,
            "odt_je": match self.odt_je { OdtJe::Block => "block", OdtJe::Zeile => "zeile" },
            "foto_hintergrund": self.foto_hintergrund,
        })
    }

    /// Aus den Einstellungen; Fehlendes und Unbekanntes bleibt beim Standard.
    fn aus_json(v: Option<&Value>) -> Wahl {
        let mut w = Wahl::default();
        let Some(v) = v.and_then(Value::as_object) else {
            return w;
        };
        let b = |k: &str, standard: bool| v.get(k).and_then(Value::as_bool).unwrap_or(standard);
        w.zeilengetreu = b("zeilengetreu", w.zeilengetreu);
        w.unsicher = b("unsicher", w.unsicher);
        w.lesarten = b("lesarten", w.lesarten);
        w.platzhalter = b("platzhalter", w.platzhalter);
        w.nur_geprueft = b("nur_geprueft", w.nur_geprueft);
        w.seitenkoepfe = b("seitenkoepfe", w.seitenkoepfe);
        w.quelle = b("quelle", w.quelle);
        w.foto_hintergrund = b("foto_hintergrund", w.foto_hintergrund);
        w.auszeichnung = match v.get("auszeichnung").and_then(Value::as_str) {
            Some("apparat") => AuszeichnungAls::Apparat,
            Some("weglassen") => AuszeichnungAls::Weglassen,
            _ => AuszeichnungAls::Formatierung,
        };
        w.odt_je = match v.get("odt_je").and_then(Value::as_str) {
            Some("zeile") => OdtJe::Zeile,
            _ => OdtJe::Block,
        };
        w
    }
}

fn umfang_als_json(u: &ExportUmfang) -> Value {
    match u {
        ExportUmfang::Projekt => json!("projekt"),
        ExportUmfang::Gruppe(g) => json!({ "gruppe": g }),
        ExportUmfang::Filter => json!("filter"),
        ExportUmfang::Seite => json!("seite"),
    }
}

fn umfang_aus_json(v: Option<&Value>) -> ExportUmfang {
    match v {
        Some(Value::String(s)) if s == "filter" => ExportUmfang::Filter,
        Some(Value::String(s)) if s == "seite" => ExportUmfang::Seite,
        Some(Value::Object(m)) => match m.get("gruppe").and_then(Value::as_str) {
            Some(g) => ExportUmfang::Gruppe(g.to_string()),
            None => ExportUmfang::Projekt,
        },
        _ => ExportUmfang::Projekt,
    }
}

/// Zustand des Dialogs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportDialog {
    /// [`ProjektTab::id`] des Projekts.
    pub tab: u64,
    pub umfang: ExportUmfang,
    /// Nummer in [`formate`].
    pub format: usize,
    pub wahl: Wahl,
    /// „Diese Seite“ (`rel`); `None`: keine offen oder gewählt.
    pub seite: Option<String>,
    /// Die Rückfrage zu nicht lesbaren Seiten, solange sie steht.
    pub rueckfrage: Option<String>,
}

impl ExportDialog {
    /// Die Seiten im Umfang (auch nicht lesbare), in der Reihenfolge der Seitendateien.
    fn im_umfang<'a>(&self, tab: &'a ProjektTab) -> Vec<&'a SeiteKurz> {
        match &self.umfang {
            ExportUmfang::Projekt => tab.seiten.iter().collect(),
            ExportUmfang::Gruppe(g) => tab.seiten.iter().filter(|k| k.gruppe == *g).collect(),
            ExportUmfang::Filter => seiten::sichtbare(tab),
            ExportUmfang::Seite => tab
                .seiten
                .iter()
                .filter(|k| Some(&k.pfad) == self.seite.as_ref())
                .collect(),
        }
    }

    /// Die Seiten (`rel`), die exportiert werden: lesbar und, mit „nur geprüfte Seiten“,
    /// geprüft.
    pub fn seiten(&self, tab: &ProjektTab) -> Vec<String> {
        self.im_umfang(tab)
            .into_iter()
            .filter(|k| k.fehler.is_none() && tab.bestand.contains_key(&k.pfad))
            .filter(|k| !self.wahl.nur_geprueft || k.stand == SeitenStand::Geprueft)
            .map(|k| k.pfad.clone())
            .collect()
    }

    /// Zahl der nicht lesbaren Seiten im Umfang.
    pub fn unlesbar(&self, tab: &ProjektTab) -> usize {
        self.im_umfang(tab)
            .into_iter()
            .filter(|k| k.fehler.is_some() || !tab.bestand.contains_key(&k.pfad))
            .count()
    }
}

/// Was nach dem Speichern geschrieben wird.
#[derive(Debug, Clone)]
enum Was {
    Export {
        seiten: Vec<String>,
        format: usize,
        wahl: Wahl,
    },
    /// Das ganze Projekt als eine Datei (siehe [`crate::weitergabe`]).
    /// `ergaenzt`: Die Endung kam erst nach dem Speichern-Dialog dazu.
    Paket { fotos: bool, ergaenzt: bool },
}

impl Was {
    /// Anfang der Fehlermeldung und ihre Aktion.
    fn meldung(&self) -> (&'static str, (&'static str, Message)) {
        match self {
            Was::Export { .. } => (
                tr!("Nicht exportiert", "Not exported"),
                (
                    tr!("Erneut exportieren …", "Export again …"),
                    Message::ExportZeigen,
                ),
            ),
            Was::Paket { .. } => (
                tr!("Nicht weitergegeben", "Not shared"),
                (
                    tr!("Erneut versuchen …", "Try again …"),
                    Message::Weitergabe(WeitergabeNachricht::Zeigen),
                ),
            ),
        }
    }
}

/// Ein Export, der auf das Speichern wartet.
#[derive(Debug, Clone)]
pub struct Auftrag {
    tab: u64,
    was: Was,
    ziel: PathBuf,
    /// Das Speichern der offenen Seite ist schon angestoßen.
    angestossen: bool,
    /// Wartet auf einen Eintrag im Nachschlagen (nur beim Weitergeben).
    nachschlagen: bool,
}

/// Export, der wartet oder läuft (höchstens einer).
#[derive(Debug, Default)]
pub struct ExportLauf {
    pub(crate) wartet: Option<Auftrag>,
    /// Ziel des laufenden Exports.
    pub laeuft: Option<PathBuf>,
}

impl ExportLauf {
    /// Wartet oder läuft ein Export?
    pub fn beschaeftigt(&self) -> bool {
        self.wartet.is_some() || self.laeuft.is_some()
    }
}

/// Namen der wählbaren Formate: Text, Word, ODT mit Textfeldern, dann die Formate der
/// eingeschalteten Zusätze.
pub fn formate(tab: &ProjektTab) -> Vec<&'static str> {
    let eigene = [Text.name(), Docx.name(), odt(OdtJe::Block, None).name()];
    eigene
        .into_iter()
        .chain(
            tab.zusaetze
                .iter()
                .flat_map(|z| z.exportformate())
                .map(|f| f.name()),
        )
        .collect()
}

/// Unter diesem Namen steht das Format in den Einstellungen, gleich in welcher Sprache.
fn gemerkter_name(name: &'static str) -> &'static str {
    let odt = lesepult_kern::export::ODT_NAME;
    if name == odt.t() { odt.de } else { name }
}

fn odt(je: OdtJe, foto: Option<FotoQuelle>) -> OdtFelder {
    OdtFelder {
        je,
        foto: foto.unwrap_or_else(|| Box::new(|_| None)),
    }
}

/// Das Format Nummer `i` (ODT ohne Fotos; die liefert [`format_bauen`]).
fn format_von(tab: &ProjektTab, i: usize) -> Option<Box<dyn Exportformat>> {
    match i {
        FORMAT_TEXT => Some(Box::new(Text)),
        FORMAT_WORD => Some(Box::new(Docx)),
        FORMAT_ODT => Some(Box::new(odt(OdtJe::Block, None))),
        _ => tab
            .zusaetze
            .iter()
            .flat_map(|z| z.exportformate())
            .nth(i - FORMAT_ODT - 1),
    }
}

/// Das Format für den Export; ODT bekommt die Arbeitskopien der Seiten als Fotos.
fn format_bauen(
    tab: &ProjektTab,
    format: usize,
    wahl: &Wahl,
    seiten: &Arc<Vec<(String, Seite)>>,
    frist: Duration,
) -> Option<Box<dyn Exportformat>> {
    if format != FORMAT_ODT {
        return format_von(tab, format);
    }
    let projekt = tab.projekt.clone();
    let seiten = Arc::clone(seiten);
    let hintergrund = wahl.foto_hintergrund;
    let foto: FotoQuelle = Box::new(move |rel: &str| {
        let seite = seiten.iter().find(|(r, _)| r == rel)?.1.clone();
        let projekt = projekt.clone();
        // Liest die Arbeitskopie (fehlt sie, wird sie aus dem Original angelegt), mit Frist.
        mit_frist(frist, move || {
            let pfad = bilder::arbeitskopie_pfad(&projekt, &seite)?;
            if !pfad.is_file() {
                bilder::arbeitskopie_anlegen(&projekt, &seite).ok()?;
            }
            // Task 25n: die Kopie passend zur Drehung der Seite, gelesen unter ihrer Sperre
            bilder::arbeitskopie_zeigen(&projekt, &seite, frist / 2, |pfad, _| {
                let (breite, hoehe) = image::image_dimensions(pfad).map_err(|e| e.to_string())?;
                let jpeg = if hintergrund {
                    Some(std::fs::read(pfad).map_err(|e| e.to_string())?)
                } else {
                    None
                };
                Ok(FotoFuerExport {
                    breite,
                    hoehe,
                    jpeg,
                })
            })
            .ok()
        })
        .flatten()
    });
    Some(Box::new(odt(wahl.odt_je, Some(foto))))
}

/// Ein schon gebautes Dokument (für [`export_schreiben`]: Zwischendatei, Umbenennen).
struct Fertig(Vec<u8>);

impl Exportformat for Fertig {
    fn name(&self) -> &'static str {
        "fertig"
    }

    fn endung(&self) -> &'static str {
        ""
    }

    fn schreiben(
        &self,
        _seiten: &[(String, &Seite)],
        _o: &ExportOptionen,
        ziel: &mut dyn Write,
    ) -> io::Result<()> {
        ziel.write_all(&self.0)
    }
}

/// Baut das Dokument und schreibt es nach `ziel` (läuft in `task::blockierend`). Das
/// Schreiben der Datei hat die Frist des Projekts; Fotos haben je ihre eigene.
fn schreiben(
    format: Box<dyn Exportformat>,
    seiten: Arc<Vec<(String, Seite)>>,
    o: ExportOptionen,
    ziel: PathBuf,
    frist: Duration,
) -> Result<usize, String> {
    let refs: Vec<(String, &Seite)> = seiten.iter().map(|(r, s)| (r.clone(), s)).collect();
    let mut inhalt = Vec::new();
    format
        .schreiben(&refs, &o, &mut inhalt)
        .map_err(|e| e.to_string())?;
    let fertig = Fertig(inhalt);
    match mit_frist_ergebnis(frist, move || {
        export_schreiben(&fertig, &[], &ExportOptionen::default(), &ziel)
    }) {
        Ok(Ok(())) => Ok(seiten.len()),
        Ok(Err(e)) => Err(e.to_string()),
        Err(FristFehler::Abgelaufen) => Err(trf!(
            "Der Speicherort antwortet nicht (nach {} s).",
            "The storage location is not responding (after {} s).",
            frist.as_secs()
        )),
        Err(FristFehler::Abgestuerzt) => {
            Err(tr!("Das Schreiben ist abgestürzt.", "Writing crashed.").into())
        }
    }
}

/// Hängt die Endung an, wenn das Ziel sie nicht schon hat.
fn mit_endung(p: PathBuf, endung: &str) -> PathBuf {
    let hat = p
        .extension()
        .is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case(endung));
    if endung.is_empty() || hat {
        return p;
    }
    let mut s = p.into_os_string();
    s.push(".");
    s.push(endung);
    PathBuf::from(s)
}

/// Vorschlag für den Dateinamen (ohne Endung).
fn dateiname(tab: &ProjektTab, d: &ExportDialog) -> String {
    let name = tab.anzeigename();
    let zusatz = match &d.umfang {
        ExportUmfang::Projekt => None,
        ExportUmfang::Gruppe(g) if g.is_empty() => {
            Some(tr!("ohne Ordner", "without folder").to_string())
        }
        ExportUmfang::Gruppe(g) => Some(gruppen_titel(g)),
        ExportUmfang::Filter => Some(tr!("Auswahl", "Selection").to_string()),
        ExportUmfang::Seite => d.seite.as_deref().map(|r| {
            let datei = r.rsplit('/').next().unwrap_or(r);
            datei.strip_suffix(".json").unwrap_or(datei).to_string()
        }),
    };
    let ganz = match zusatz {
        Some(z) => format!("{name} – {z}"),
        None => name.to_string(),
    };
    ganz.chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | ':') {
                '-'
            } else {
                c
            }
        })
        .collect()
}

impl App {
    fn export_dialog_mut(&mut self) -> Option<&mut ExportDialog> {
        match &mut self.dialog {
            Some(Dialog::Export(d)) => Some(d),
            _ => None,
        }
    }

    /// Die Nachrichten des Dialogs.
    pub(crate) fn export_nachricht(&mut self, m: Message) -> Task<Message> {
        match m {
            Message::ExportZeigen => self.export_zeigen(),
            Message::ExportUmfang(u) => match self.export_dialog_mut() {
                Some(d) => {
                    d.umfang = u;
                    d.rueckfrage = None;
                    self.export_merken(None)
                }
                None => Task::none(),
            },
            Message::ExportFormat(i) => {
                let gibt_es = self
                    .export_dialog_mut()
                    .map(|d| d.tab)
                    .and_then(|id| self.tab_ref(id))
                    .is_some_and(|t| i < formate(t).len());
                match self.export_dialog_mut() {
                    Some(d) if gibt_es => {
                        d.format = i;
                        d.rueckfrage = None;
                        self.export_merken(None)
                    }
                    _ => Task::none(),
                }
            }
            Message::ExportOption(o, an) => match self.export_dialog_mut() {
                Some(d) => {
                    d.wahl.setzen(o, an);
                    d.rueckfrage = None;
                    self.export_merken(None)
                }
                None => Task::none(),
            },
            Message::ExportZiel => self.export_ziel(),
            Message::ExportZielGewaehlt(None) => Task::none(),
            Message::ExportZielGewaehlt(Some(p)) => self.export_ziel_gewaehlt(p),
            Message::ExportFertig(ergebnis) => {
                self.export_fertig(ergebnis);
                Task::none()
            }
            Message::ExportSchliessen => {
                if self.export_dialog_mut().is_some() {
                    self.dialog = None;
                }
                Task::none()
            }
            _ => Task::none(),
        }
    }

    /// Zeigt den Dialog für das aktive Projekt mit den gemerkten Wahlen. Ein anderer
    /// offener Dialog bleibt (und dieser kommt nicht).
    fn export_zeigen(&mut self) -> Task<Message> {
        if self
            .dialog
            .as_ref()
            .is_some_and(|d| !matches!(d, Dialog::Export(_)))
        {
            return Task::none();
        }
        let Some(tab) = self.projekt() else {
            return Task::none();
        };
        let gemerkt = self.einstellungen.export.get(&tab.projekt.name);
        let wahl = Wahl::aus_json(gemerkt.and_then(|g| g.get("optionen")));
        let format = gemerkt
            .and_then(|g| g.get("format"))
            .and_then(Value::as_str)
            .and_then(|n| formate(tab).iter().position(|f| gemerkter_name(f) == n))
            .unwrap_or(FORMAT_TEXT);
        let seite = tab
            .offen
            .as_ref()
            .map(|o| o.rel.clone())
            .or_else(|| tab.gewaehlt.clone());
        // Den gemerkten Umfang nur, wenn es ihn hier noch gibt.
        let umfang = match umfang_aus_json(gemerkt.and_then(|g| g.get("umfang"))) {
            ExportUmfang::Gruppe(g) if !tab.seiten.iter().any(|k| k.gruppe == g) => {
                ExportUmfang::Projekt
            }
            ExportUmfang::Seite if seite.is_none() => ExportUmfang::Projekt,
            u => u,
        };
        let d = ExportDialog {
            tab: tab.id,
            umfang,
            format,
            wahl,
            seite,
            rueckfrage: None,
        };
        self.menue = None;
        self.datei_offen = false;
        self.dialog = Some(Dialog::Export(Box::new(d)));
        Task::none()
    }

    /// Merkt Format und Optionen des Dialogs (und, wenn gegeben, den Zielordner) je
    /// Projekt in den Einstellungen.
    fn export_merken(&mut self, ordner: Option<&Path>) -> Task<Message> {
        let Some(Dialog::Export(d)) = &self.dialog else {
            return Task::none();
        };
        let Some(tab) = self.tab_ref(d.tab) else {
            return Task::none();
        };
        let name = tab.projekt.name.clone();
        let format = formate(tab)
            .get(d.format)
            .copied()
            .unwrap_or(tr!("Text", "Text"));
        let optionen = d.wahl.als_json();
        let umfang = umfang_als_json(&d.umfang);
        let eintrag = self
            .einstellungen
            .export
            .entry(name)
            .or_insert_with(|| Value::Object(Map::new()));
        if !eintrag.is_object() {
            *eintrag = Value::Object(Map::new());
        }
        if let Some(m) = eintrag.as_object_mut() {
            m.insert("format".into(), json!(gemerkter_name(format)));
            m.insert("optionen".into(), optionen);
            m.insert("umfang".into(), umfang);
            if let Some(o) = ordner {
                m.insert("ordner".into(), json!(o.to_string_lossy()));
            }
        }
        self.einstellungen_speichern()
    }

    /// „Exportieren …“: erst die Rückfrage zu nicht lesbaren Seiten, dann der
    /// Speichern-Dialog des Systems (Ergebnis `ExportZielGewaehlt`).
    fn export_ziel(&mut self) -> Task<Message> {
        if self.export.beschaeftigt() {
            return Task::none();
        }
        let Some(Dialog::Export(d)) = &self.dialog else {
            return Task::none();
        };
        let Some(tab) = self.tab_ref(d.tab) else {
            return Task::none();
        };
        if tab.laedt.is_some() || d.seiten(tab).is_empty() {
            return Task::none();
        }
        let unlesbar = d.unlesbar(tab);
        if unlesbar > 0 && d.rueckfrage.is_none() {
            let frage = trf!(
                "{} nicht lesbar – ohne sie exportieren?",
                "{} not readable – export without them?",
                anzahl(unlesbar, tr!("Seite", "page"), tr!("Seiten", "pages"))
            );
            if let Some(d) = self.export_dialog_mut() {
                d.rueckfrage = Some(frage);
            }
            return Task::none();
        }
        let Some(format) = format_von(tab, d.format) else {
            return Task::none();
        };
        let (name, endung) = (format.name(), format.endung());
        let datei = format!("{}.{endung}", dateiname(tab, d));
        let ordner = self
            .einstellungen
            .export
            .get(&tab.projekt.name)
            .and_then(|g| g.get("ordner"))
            .and_then(Value::as_str)
            .map(PathBuf::from);
        Task::perform(
            async move {
                let mut dialog = rfd::AsyncFileDialog::new()
                    .set_title(tr!("Exportieren", "Export"))
                    .set_file_name(datei);
                if !endung.is_empty() {
                    dialog = dialog.add_filter(name, &[endung]);
                }
                if let Some(o) = ordner {
                    dialog = dialog.set_directory(o);
                }
                dialog.save_file().await.map(|h| h.path().to_path_buf())
            },
            Message::ExportZielGewaehlt,
        )
    }

    /// Das Ziel ist gewählt: Dialog zu, Zielordner merken, offene Zeile übernehmen, dann
    /// (nach dem Speichern) exportieren.
    fn export_ziel_gewaehlt(&mut self, ziel: PathBuf) -> Task<Message> {
        if self.export.beschaeftigt() {
            return Task::none();
        }
        let Some(Dialog::Export(d)) = self.dialog.clone() else {
            return Task::none();
        };
        let Some(tab) = self.tab_ref(d.tab) else {
            return Task::none();
        };
        let seiten = d.seiten(tab);
        let Some(format) = format_von(tab, d.format) else {
            return Task::none();
        };
        if seiten.is_empty() {
            return Task::none();
        }
        let ziel = mit_endung(ziel, format.endung());
        let merken = self.export_merken(ziel.parent());
        self.dialog = None;
        if !self.offenes_uebernehmen(
            d.tab,
            tr!("Nicht exportiert", "Not exported"),
            (
                tr!("Erneut exportieren …", "Export again …"),
                Message::ExportZeigen,
            ),
        ) {
            return merken;
        }
        self.export.wartet = Some(Auftrag {
            tab: d.tab,
            was: Was::Export {
                seiten,
                format: d.format,
                wahl: d.wahl,
            },
            ziel,
            angestossen: false,
            nachschlagen: false,
        });
        let weiter = self.export_weiter();
        Task::batch([merken, weiter])
    }

    /// „Projekt weitergeben“: packt, sobald die offene Seite gespeichert ist (derselbe Weg wie
    /// vor einem Export).
    pub(crate) fn paket_vormerken(
        &mut self,
        tab: u64,
        ziel: PathBuf,
        fotos: bool,
    ) -> Task<Message> {
        if self.export.beschaeftigt() || self.lauf.is_some() {
            self.melden(crate::neu::LAEUFT_SCHON.t(), false, None);
            return Task::none();
        }
        let mit = mit_endung(ziel.clone(), lesepult_kern::paket::ENDUNG);
        let was = Was::Paket {
            fotos,
            ergaenzt: mit != ziel,
        };
        let (vor, aktion) = was.meldung();
        if !self.offenes_uebernehmen(tab, vor, aktion) {
            return Task::none();
        }
        self.export.wartet = Some(Auftrag {
            tab,
            was,
            ziel: mit,
            angestossen: false,
            nachschlagen: false,
        });
        // Die Datei enthält auch das Nachschlagen: einen offenen Eintrag wie beim Schließen
        // des Tabs erst speichern.
        let eintrag = match self.tab_ref(tab) {
            Some(t) if t.nachschlagen.karte_ungespeichert().is_some() => {
                self.nachschlag_fertig_in(tab)
            }
            _ => Task::none(),
        };
        Task::batch([eintrag, self.export_weiter()])
    }

    /// Übernimmt die offene Zeile; geht das nicht, steht der Grund mit `vor` davor da.
    fn offenes_uebernehmen(&mut self, tab: u64, vor: &str, erneut: (&str, Message)) -> bool {
        // Eine Zeile im Feld wird erst übernommen. Geht das nicht, wird nicht exportiert:
        // die Ablehnung steht sichtbar mit „Nicht exportiert:“ davor (R89); ihre eigene Aktion
        // bleibt, sonst „Erneut exportieren …“ (die Wahlen sind schon gemerkt).
        let nr = self.meldung_nr;
        if self.editoren_uebernehmen(&[tab]) && self.quelltexte_vor_wechsel(&[tab]) {
            return true;
        }
        let (grund, aktion) = match &self.meldung {
            Some(m) if self.meldung_nr != nr => (m.text.clone(), m.aktion.clone()),
            _ => (
                tr!(
                    "Die offene Zeile ist nicht übernommen.",
                    "The open line has not been applied."
                )
                .to_string(),
                None,
            ),
        };
        let (titel, nachricht) = aktion.unwrap_or_else(|| (erneut.0.into(), erneut.1));
        self.melden(
            format!("{vor}: {grund}"),
            true,
            Some((titel.as_str(), nachricht)),
        );
        false
    }

    /// Bricht den wartenden Export ab (Meldung mit Aktion).
    fn export_abbrechen(&mut self, grund: &str) {
        let Some(a) = self.export.wartet.take() else {
            return;
        };
        let (vor, aktion) = a.was.meldung();
        self.melden(format!("{vor}: {grund}"), true, Some(aktion));
    }

    /// Wartet ein Export auf das Speichern der offenen Seite seines Tabs? Dann je nach
    /// Stand: speichern, weiter warten, abbrechen (Konflikt, Fehler, Hängen) oder, wenn alles
    /// gespeichert ist, exportieren. Läuft nach jedem `Gespeichert` und `Takt`.
    pub(crate) fn export_weiter(&mut self) -> Task<Message> {
        let Some(a) = self.export.wartet.clone() else {
            return Task::none();
        };
        let Some(tab) = self.tab_ref(a.tab) else {
            self.export_abbrechen(tr!(
                "Das Projekt ist geschlossen.",
                "The project is closed."
            ));
            return Task::none();
        };
        // Änderungen anderer Seiten aus „Fundstellen“/„Ersetzen“ erreichen den Bestand erst
        // mit `FundSeite`: bis dahin warten (danach läuft dies wieder).
        if self.fund_offen_fuer(a.tab) {
            if self.meldung.is_none() {
                self.melden(VOR_DEM_EXPORT.t(), false, None);
            }
            return Task::none();
        }
        if matches!(a.was, Was::Paket { .. }) {
            if tab.nachschlagen.karte_ungespeichert().is_some() {
                self.export_abbrechen(tr!(
                    "Ein Eintrag im Nachschlagen ist nicht gespeichert.",
                    "An entry in the reference is not saved."
                ));
                return Task::none();
            }
            let wartet = tab.nachschlagen.ausstehend().is_some();
            if let Some(w) = self.export.wartet.as_mut() {
                w.nachschlagen = wartet;
            }
            if wartet {
                return Task::none();
            }
        }
        let Some(tab) = self.tab_ref(a.tab) else {
            return Task::none();
        };
        let offen = tab
            .offen
            .as_ref()
            .filter(|o| o.geaendert || o.unterwegs.is_some())
            .map(|o| (o.speicher.clone(), o.unterwegs.is_some()));
        let Some((speicher, unterwegs)) = offen else {
            return self.export_starten(a);
        };
        match speicher {
            SpeicherStatus::Konflikt => {
                self.export_abbrechen(tr!(
                    "Die offene Seite hat einen Konflikt beim Speichern.",
                    "The open page has a saving conflict."
                ));
                Task::none()
            }
            SpeicherStatus::Haengt => {
                self.export_abbrechen(HAENGT.t());
                Task::none()
            }
            SpeicherStatus::Fehler { text, .. } if a.angestossen => {
                self.export_abbrechen(&trf!(
                    "Die offene Seite ist nicht gespeichert – {text}",
                    "The open page is not saved – {text}"
                ));
                Task::none()
            }
            _ if unterwegs => Task::none(),
            _ => {
                if let Some(w) = self.export.wartet.as_mut() {
                    w.angestossen = true;
                }
                let t = self.speichern_starten(a.tab);
                // Startet kein Speichern (gesperrt) und läuft auch kein früheres, das danach
                // speichert, käme nie ein Ergebnis: dann nicht weiter warten.
                let wartet_auf_frueher = self
                    .tab_ref(a.tab)
                    .and_then(|t| t.offen.as_ref())
                    .is_some_and(|o| {
                        o.unterwegs.is_some() || o.speicher == SpeicherStatus::FrueherLaeuft
                    });
                if t.units() == 0 && !wartet_auf_frueher {
                    self.export_abbrechen(tr!(
                        "Die offene Seite lässt sich gerade nicht speichern.",
                        "The open page cannot be saved right now."
                    ));
                    return Task::none();
                }
                if self.meldung.is_none() {
                    self.melden(VOR_DEM_EXPORT.t(), false, None);
                }
                t
            }
        }
    }

    /// Nach jeder Nachricht: Wartet „Weitergeben“ auf das Nachschlagen und ist der Eintrag
    /// geschrieben (oder gescheitert), geht es weiter.
    pub(crate) fn paket_weiter(&mut self) -> Task<Message> {
        let Some(a) = self.export.wartet.as_ref().filter(|a| a.nachschlagen) else {
            return Task::none();
        };
        let bereit = self.tab_ref(a.tab).is_none_or(|t| {
            t.nachschlagen.ausstehend().is_none() || t.nachschlagen.karte_ungespeichert().is_some()
        });
        if bereit {
            self.export_weiter()
        } else {
            Task::none()
        }
    }

    fn vor_dem_export_weg(&mut self) {
        if self
            .meldung
            .as_ref()
            .is_some_and(|m| m.text == VOR_DEM_EXPORT.t())
        {
            self.meldung = None;
        }
    }

    /// Schreibt den Export im Hintergrund (Ergebnis `ExportFertig`).
    fn export_starten(&mut self, a: Auftrag) -> Task<Message> {
        // Bis hier wartet der Auftrag noch: Scheitert der Start, nennt die Meldung ihn.
        let (rels, format, wahl) = match a.was {
            Was::Export {
                seiten,
                format,
                wahl,
            } => (seiten, format, wahl),
            Was::Paket { fotos, ergaenzt } => {
                self.export.wartet = None;
                self.vor_dem_export_weg();
                return self.paket_starten(a.tab, a.ziel, fotos, ergaenzt);
            }
        };
        let frist = self.frist();
        let Some(tab) = self.tab_ref(a.tab) else {
            return Task::none();
        };
        let seiten: Arc<Vec<(String, Seite)>> = Arc::new(
            rels.iter()
                .filter_map(|r| tab.bestand.get(r).map(|s| (r.clone(), s.clone())))
                .collect(),
        );
        let Some(format) = format_bauen(tab, format, &wahl, &seiten, frist) else {
            self.export_abbrechen(tr!(
                "Das Format ist nicht mehr verfügbar.",
                "The format is no longer available."
            ));
            return Task::none();
        };
        self.export.wartet = None;
        let o = wahl.optionen(seiten.iter().map(|(r, _)| r.clone()).collect());
        self.vor_dem_export_weg();
        self.export.laeuft = Some(a.ziel.clone());
        let ziel = a.ziel;
        Task::perform(
            blockierend(move || schreiben(format, seiten, o, ziel, frist)),
            |r| Message::ExportFertig(r.and_then(|x| x)),
        )
    }

    /// Ergebnis des Exports: Meldung „n Seiten exportiert“ mit „Im Ordner zeigen“ bzw. der
    /// Fehler mit „Erneut exportieren …“.
    fn export_fertig(&mut self, ergebnis: Result<usize, String>) {
        let ziel = self.export.laeuft.take();
        match ergebnis {
            Ok(n) => {
                let ordner = ziel
                    .as_deref()
                    .and_then(Path::parent)
                    .map(Path::to_path_buf);
                self.melden(
                    trf!(
                        "{} exportiert",
                        "{} exported",
                        anzahl(n, tr!("Seite", "page"), tr!("Seiten", "pages"))
                    ),
                    false,
                    ordner.map(|o| {
                        (
                            tr!("Im Ordner zeigen", "Show in folder"),
                            Message::ImOrdnerZeigen(o),
                        )
                    }),
                );
            }
            Err(e) => self.melden(
                trf!("Nicht exportiert: {e}", "Not exported: {e}"),
                true,
                Some((
                    tr!("Erneut exportieren …", "Export again …"),
                    Message::ExportZeigen,
                )),
            ),
        }
    }
}

// ---------- Ansicht ----------

/// Eintrag der Auswahl „Band / Ordner“.
#[derive(Debug, Clone, PartialEq, Eq)]
struct GruppenWahl(String);

impl fmt::Display for GruppenWahl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.is_empty() {
            f.write_str(tr!("ohne Ordner", "without folder"))
        } else {
            f.write_str(&gruppen_titel(&self.0))
        }
    }
}

fn chip<'a>(titel: &'a str, aktiv: bool, m: Option<Message>) -> Element<'a, Message> {
    button(text(titel).size(13))
        .padding([4, 12])
        .style(stil::chip(aktiv))
        .on_press_maybe(m)
        .into()
}

fn tipp<'a>(inhalt: Element<'a, Message>, t: &'a str) -> Element<'a, Message> {
    hinweis(inhalt, t)
}

fn kaestchen<'a>(
    titel: &'a str,
    an: bool,
    o: ExportOption,
    geht: bool,
    erklaerung: &'a str,
) -> Element<'a, Message> {
    tipp(
        checkbox(an)
            .label(titel)
            .size(15)
            .text_size(13)
            .style(stil::kaestchen)
            .on_toggle_maybe(geht.then_some(move |b| Message::ExportOption(o, b)))
            .into(),
        erklaerung,
    )
}

fn abschnitt<'a>(titel: &'a str, inhalt: Element<'a, Message>) -> Element<'a, Message> {
    column![halbfett(titel, 14), inhalt].spacing(8).into()
}

/// Der Dialog (bzw. die Rückfrage zu nicht lesbaren Seiten).
pub fn dialog<'a>(app: &'a App, d: &'a ExportDialog) -> Element<'a, Message> {
    let Some(tab) = app.tab_ref(d.tab) else {
        return space().into();
    };
    let knopf = |titel: &'static str, m: Option<Message>, haupt: bool| {
        button(text(titel).size(14))
            .padding([7, 14])
            .style(if haupt {
                stil::knopf_primaer
            } else {
                stil::knopf
            })
            .on_press_maybe(m)
    };
    if let Some(frage) = &d.rueckfrage {
        return gestalt::dialog(
            frage,
            Some(RUECKFRAGE_TIPP.t()),
            column![].into(),
            vec![
                knopf(
                    tr!("Zurück", "Back"),
                    Some(Message::ExportUmfang(d.umfang.clone())),
                    false,
                )
                .into(),
                knopf(
                    tr!("Ohne sie exportieren …", "Export without them …"),
                    Some(Message::ExportZiel),
                    true,
                )
                .into(),
            ],
            520.0,
            Message::ExportSchliessen,
        );
    }

    // Umfang
    let mut gruppen: Vec<GruppenWahl> = Vec::new();
    for k in &tab.seiten {
        if !gruppen.iter().any(|g| g.0 == k.gruppe) {
            gruppen.push(GruppenWahl(k.gruppe.clone()));
        }
    }
    gruppen.sort_by_key(|g| seiten::gruppen_folge(&g.0).0);
    let gewaehlt = match &d.umfang {
        ExportUmfang::Gruppe(g) => Some(GruppenWahl(g.clone())),
        _ => None,
    };
    let filter_tipp = if tab.seiten_suche.trim().is_empty() {
        trf!(
            "Filter „{}“ der Seitenübersicht",
            "Filter “{}” of the page overview",
            tab.filter.name()
        )
    } else {
        trf!(
            "Filter „{}“ und Suche „{}“ der Seitenübersicht",
            "Filter “{}” and search “{}” of the page overview",
            tab.filter.name(),
            tab.seiten_suche.trim()
        )
    };
    let seite_tipp = d
        .seite
        .as_deref()
        .and_then(|r| tab.seiten.iter().find(|k| k.pfad == r))
        .map(seiten::seiten_titel)
        .unwrap_or_else(|| {
            tr!("Keine Seite offen oder gewählt", "No page open or selected").into()
        });
    let n = d.seiten(tab).len();
    let umfang = row![
        chip(
            tr!("Ganzes Projekt", "Whole project"),
            d.umfang == ExportUmfang::Projekt,
            Some(Message::ExportUmfang(ExportUmfang::Projekt))
        ),
        tipp(
            pick_list(gruppen, gewaehlt, |g: GruppenWahl| {
                Message::ExportUmfang(ExportUmfang::Gruppe(g.0))
            })
            .placeholder(tr!("Band / Ordner", "Volume / folder"))
            .text_size(13)
            .padding([3, 8])
            .style(stil::auswahl)
            .into(),
            tr!(
                "Nur die Seiten eines Bandes bzw. Ordners",
                "Only the pages of one volume or folder"
            ),
        ),
        hinweis(
            chip(
                tr!("Aktueller Filter", "Current filter"),
                d.umfang == ExportUmfang::Filter,
                Some(Message::ExportUmfang(ExportUmfang::Filter))
            ),
            filter_tipp
        ),
        hinweis(
            chip(
                tr!("Diese Seite", "This page"),
                d.umfang == ExportUmfang::Seite,
                d.seite
                    .is_some()
                    .then_some(Message::ExportUmfang(ExportUmfang::Seite))
            ),
            seite_tipp
        ),
        space().width(Length::Fill),
        halbfett(anzahl(n, tr!("Seite", "page"), tr!("Seiten", "pages")), 14),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    // Format
    let mut format = Row::new().spacing(6).align_y(Alignment::Center);
    for (i, name) in formate(tab).into_iter().enumerate() {
        format = format.push(chip(name, d.format == i, Some(Message::ExportFormat(i))));
    }
    for name in SPAETER {
        format = format.push(tipp(chip(name, false, None), KOMMT_SPAETER.t()));
    }
    let mut format_spalte = Column::new().spacing(8).push(format.wrap());
    if d.format == FORMAT_ODT {
        let w = &d.wahl;
        format_spalte = format_spalte.push(
            row![
                tipp(
                    chip(
                        tr!("Ein Feld je Block", "One box per block"),
                        w.odt_je == OdtJe::Block,
                        Some(Message::ExportOption(
                            ExportOption::OdtJe(OdtJe::Block),
                            true
                        ))
                    ),
                    tr!(
                        "Ein Textrahmen je Feld, die Zeilen als Absätze darin",
                        "One text frame per region, with the lines as paragraphs inside"
                    )
                ),
                tipp(
                    chip(
                        tr!("Ein Feld je Zeile", "One box per line"),
                        w.odt_je == OdtJe::Zeile,
                        Some(Message::ExportOption(
                            ExportOption::OdtJe(OdtJe::Zeile),
                            true
                        ))
                    ),
                    tr!(
                        "Ein Textrahmen je Zeile, gedreht nach der Grundlinie",
                        "One text frame per line, rotated along the baseline"
                    )
                ),
                kaestchen(
                    tr!("Foto als Hintergrund", "Photo as background"),
                    w.foto_hintergrund,
                    ExportOption::FotoHintergrund,
                    true,
                    tr!(
                        "Das Foto blass hinter dem Text (gesperrt)",
                        "The photo faintly behind the text (locked)"
                    )
                ),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        );
    }

    // Optionen
    let w = &d.wahl;
    let zeilen = row![
        tipp(
            chip(
                tr!("Zeilengetreu", "Line by line"),
                w.zeilengetreu,
                Some(Message::ExportOption(ExportOption::Zeilengetreu, true))
            ),
            tr!(
                "Jede Zeile wie im Original",
                "Every line as in the original"
            )
        ),
        tipp(
            chip(
                tr!("Fließend", "Continuous"),
                !w.zeilengetreu,
                Some(Message::ExportOption(ExportOption::Zeilengetreu, false))
            ),
            tr!(
                "Eine Seite als Absatz; Trennungen am Zeilenende werden zusammengeführt",
                "One page as a paragraph; hyphenations at line ends are joined"
            )
        ),
    ]
    .spacing(6);
    let auszeichnung = row![
        text(tr!("Auszeichnung", "Markup")).size(13).style(stil::text2),
        tipp(
            chip(
                tr!("als Formatierung", "as formatting"),
                w.auszeichnung == AuszeichnungAls::Formatierung,
                Some(Message::ExportOption(
                    ExportOption::Auszeichnung(AuszeichnungAls::Formatierung),
                    true
                ))
            ),
            tr!("Gestrichen, unterstrichen, hochgestellt … als Formatierung (im Text als Klammerschrift)", "Struck out, underlined, superscript … as formatting (in plain text as bracket notation)")
        ),
        tipp(
            chip(
                tr!("als Apparat", "as apparatus"),
                w.auszeichnung == AuszeichnungAls::Apparat,
                Some(Message::ExportOption(
                    ExportOption::Auszeichnung(AuszeichnungAls::Apparat),
                    true
                ))
            ),
            tr!("Lesetext; Streichungen, Einfügungen und Überschreibungen in Fußnoten", "Reading text; deletions, insertions and overwritings in footnotes")
        ),
        tipp(
            chip(
                tr!("weglassen", "omit"),
                w.auszeichnung == AuszeichnungAls::Weglassen,
                Some(Message::ExportOption(
                    ExportOption::Auszeichnung(AuszeichnungAls::Weglassen),
                    true
                ))
            ),
            tr!("Nur der Wortlaut", "Wording only")
        ),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    let kaesten = column![
        kaestchen(
            tr!("Unsichere Stellen kennzeichnen", "Mark unclear passages"),
            w.unsicher,
            ExportOption::Unsicher,
            true,
            tr!(
                "Hinter unsicheren Wörtern steht [?]",
                "Unclear words are followed by [?]"
            )
        ),
        kaestchen(
            tr!("Lesarten als Fußnote", "Readings as footnote"),
            w.unsicher && w.lesarten,
            ExportOption::Lesarten,
            w.unsicher,
            tr!(
                "Die gespeicherten Lesarten einer unsicheren Stelle als Fußnote „Lesarten: a | b“",
                "The stored readings of an unclear passage as a footnote “Readings: a | b”"
            )
        ),
        kaestchen(
            tr!("Platzhalter", "Placeholders"),
            w.platzhalter,
            ExportOption::Platzhalter,
            true,
            tr!(
                "Ungelesene Kurzschrift als ⟨?⟩; sonst steht dort ein neutrales „…“",
                "Unread shorthand as ⟨?⟩; otherwise a neutral “…” stands there"
            )
        ),
        kaestchen(
            tr!("Nur geprüfte Seiten", "Reviewed pages only"),
            w.nur_geprueft,
            ExportOption::NurGeprueft,
            true,
            tr!(
                "Seiten mit dem Stand „geprüft“",
                "Pages with the status “reviewed”"
            )
        ),
        kaestchen(
            tr!(
                "Seitenköpfe mit Fotonummer",
                "Page headers with photo number"
            ),
            w.seitenkoepfe,
            ExportOption::Seitenkoepfe,
            true,
            tr!(
                "Überschrift und „Band · Foto“ über jeder Seite",
                "Heading and “volume · photo” above every page"
            )
        ),
        kaestchen(
            tr!("Quelle im Seitenkopf", "Source in the page header"),
            w.quelle,
            ExportOption::Quelle,
            w.seitenkoepfe || d.format == FORMAT_ODT,
            tr!(
                "Archiv, Signatur und Link, soweit bei der Seite angegeben",
                "Archive, reference and link, as far as given for the page"
            )
        ),
    ]
    .spacing(6);

    let inhalt = column![
        abschnitt(tr!("Umfang", "Scope"), umfang.into()),
        abschnitt(tr!("Format", "Format"), format_spalte.into()),
        abschnitt(
            tr!("Optionen", "Options"),
            column![zeilen, auszeichnung, kaesten].spacing(10).into()
        ),
    ]
    .spacing(16);

    let warum = if app.export.beschaeftigt() {
        Some(tr!("Ein Export läuft noch", "An export is still running"))
    } else if tab.laedt.is_some() {
        Some(tr!(
            "Die Seiten werden noch gelesen",
            "The pages are still being read"
        ))
    } else if n == 0 {
        Some(tr!("Keine Seite im Umfang", "No page in scope"))
    } else {
        None
    };
    let exportieren = knopf(
        tr!("Exportieren …", "Export …"),
        warum.is_none().then_some(Message::ExportZiel),
        true,
    );
    let exportieren: Element<'a, Message> = match warum {
        Some(w) => hinweis(exportieren, w),
        None => exportieren.into(),
    };
    gestalt::dialog(
        tr!("Exportieren", "Export"),
        Some(UNTERZEILE.t()),
        inhalt.into(),
        vec![
            knopf(
                tr!("Abbrechen", "Cancel"),
                Some(Message::ExportSchliessen),
                false,
            )
            .into(),
            exportieren,
        ],
        680.0,
        Message::ExportSchliessen,
    )
}
