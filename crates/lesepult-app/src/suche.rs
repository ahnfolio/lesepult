//! „Suchen und nachschlagen“ in der Titelzeile und Ersetzen in Zeilen (Task 30/25o; `zeigeSuche`,
//! pruefen.html:2150-2178).
//!
//! * **Suchfeld** „Suchen und nachschlagen“ rechts in der Titelzeile (Task 25o); `/` und
//!   Strg/Cmd+⇧F (Bearbeiten › Suchen) setzen den Fokus. Enter sucht im Suchbestand des
//!   Projekts (`ProjektTab::bestand`, nach jedem Speichern aufgefrischt; die offene Seite,
//!   wie sie gerade ist) ohne Auszeichnung, höchstens [`GRENZE`] Zeilen („die ersten 400“).
//!   Seiten, deren Bild, Überschrift oder Jahre passen, stehen darüber (Klick öffnet sie).
//!   Eine leere Suche hat keine Treffer und keine Liste.
//! * **Ergebnisse** unter dem Feld ([`ergebnisse`]): Einträge des Nachschlagewerks (Klick
//!   öffnet den Eintrag im Inspektor) und die ersten Treffer in den Seiten (Klick springt zur
//!   Zeile); „alle n Treffer zeigen …“ öffnet die Trefferliste.
//! * **Trefferliste** als Karte über dem Inhalt (nicht modal; ✕ oder Esc schließt sie):
//!   Klick auf eine Zeile öffnet Seite und Zeile. Auswahlkästchen und „alle“ wählen Zeilen,
//!   „ersetzen durch“ und „in ausgewählten Zeilen ersetzen“ fragen nach und öffnen dann das
//!   Feld „Fundstellen“ mit [`FundArt::Ersetzen`](crate::fundstellen::FundArt), das in
//!   jeder Zeile ersetzt – derselbe Ablauf wie dort (Sicherung, `stand`-Prüfung, eine
//!   Änderung zur Zeit, Fehler bleiben an der Zeile), kein zweiter Weg.
//! * **Nicht durchsucht:** Seiten mit Ladefehler (und noch nicht gelesene) fehlen im
//!   Suchbestand; die Liste meldet „n Seiten nicht durchsucht“ mit „erneut versuchen“.
//! * **Kurzschrift liest nur ein Mensch (R82):** Kurzschrift-Stellen der Maschine werden
//!   nicht durchsucht und nur als `∿` gezeigt (`sammeln::suche_ohne_kurzschrift`);
//!   ersetzt wird nie darin.
//! * **Nur ganze Wörter (R81):** wählbar ist eine Zeile nur, wo der Suchtext genau so als
//!   ganzes Wort außerhalb der Kurzschrift steht; geprüfte Seiten (✓) sind nicht
//!   vorausgewählt.
//! * **Tasten:** iced kennt im Tastendruck keine Abfrage des Fokus. Darum fangen die Felder
//!   der Suche Pfeile, Bild↑/↓, Enter und Entf selbst ab, solange sie den Fokus haben
//!   ([`tasten_fangen`]); sonst verschöbe Alt+↑/↓ die Zeile der offenen Seite.

use std::collections::HashMap;

use gestalt::{hinweis, info, linie, pfad, stil, symbol, symbole};
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::operation::Focusable;
use iced::advanced::widget::{Operation, Tree, Widget, tree};
use iced::advanced::{Clipboard, Shell, mouse, overlay, renderer};
use iced::keyboard::{self, Key, key::Named};
use iced::widget::text::Span;
use iced::widget::{
    Column, Id, button, checkbox, column, container, opaque, operation, rich_text, row, scrollable,
    space, span, stack, text, text_input,
};
use iced::{
    Alignment, Element, Event, Font, Length, Rectangle, Renderer, Size, Task, Theme, Vector,
};
use lesepult_kern::auszeichnung::{ohne_auszeichnung, schlicht};
use lesepult_kern::sammeln::{self, Treffer};
use lesepult_kern::seite::Seite;
use serde_json::Value;

use crate::app::{App, Dialog, Message, Schliessen, Workspace};
use crate::fundstellen::{bestand_von, ersetzbar, ort};
use crate::nachschlagen::EintragTreffer;
use crate::projekt::ProjektTab;
use crate::seiten::{anzahl, passt_suche, seiten_titel};

/// Platzhalter des Suchfelds.
pub const PLATZHALTER: sprache::Wort =
    sprache::Wort::neu("Suchen und nachschlagen", "Search and look up");
/// Die Karte mit den Ergebnissen unter dem Suchfeld (Task 25o).
pub const ERGEBNISSE: Id = Id::new("suche-ergebnisse");
/// So viele Einträge, Seiten und Zeilen stehen in den Ergebnissen; „alle n Treffer zeigen …“
/// öffnet die ganze Liste.
const KURZ_EINTRAEGE: usize = 4;
const KURZ_SEITEN: usize = 2;
const KURZ_ZEILEN: usize = 5;
/// Breite der Ergebnisse.
const KURZ_BREITE: f32 = 380.0;
/// Das Suchfeld (für den Fokus).
pub const SUCHFELD: Id = Id::new("suche-feld");
/// Das Feld „ersetzen durch“.
pub const ERSATZFELD: Id = Id::new("suche-ersatz");
/// Höchstens so viele Zeilen (`sammel.suche`).
pub const GRENZE: usize = 400;
/// Höchstens so viele passende Seiten über den Zeilen.
pub const GRENZE_SEITEN: usize = 50;
/// Meldung, wenn ein Eintrag gezeigt werden soll, aber keine Seite da ist.
pub const ERST_SEITE_OEFFNEN: sprache::Wort = sprache::Wort::neu(
    "Erst eine Seite öffnen – der Eintrag steht dann rechts.",
    "Open a page first – the entry then appears on the right.",
);
/// Meldung ohne angekreuzte Zeile.
pub const KEINE_AUSGEWAEHLT: sprache::Wort =
    sprache::Wort::neu("Keine Zeile ausgewählt", "No line selected");
/// Meldung, wenn der Ersatz derselbe Text ist (es gäbe nichts zu ändern).
pub const GLEICHER_ERSATZ: sprache::Wort = sprache::Wort::neu(
    "Der Ersatz ist derselbe Text – nichts zu ersetzen.",
    "The replacement is the same text – nothing to replace.",
);

/// Tooltip des Suchfelds.
pub const SUCHFELD_TIPP: sprache::Wort = sprache::Wort::neu(
    "Enter sucht im Nachschlagewerk und in allen Seiten (Taste: /), ohne Auszeichnung; Kurzschrift (∿) wird nicht durchsucht",
    "Enter searches the reference and all pages (key: /), without markup; shorthand (∿) is not searched",
);
/// Tooltip ⓘ der Trefferliste.
pub const LISTE_TIPP: sprache::Wort = sprache::Wort::neu(
    "Klick auf eine Zeile öffnet sie. Ersetzt wird nur, wo der Suchtext genau so als ganzes Wort steht, nie in Kurzschrift (∿); geprüfte Seiten (✓) sind nicht vorausgewählt.",
    "Clicking a line opens it. Text is replaced only where the search text stands exactly like this as a whole word, never in shorthand (∿); reviewed pages (✓) are not preselected.",
);
/// Tooltip von „in ausgewählten Zeilen ersetzen“.
pub const ERSETZEN_TIPP: sprache::Wort = sprache::Wort::neu(
    "Nach einer Rückfrage in den angekreuzten Zeilen ersetzen; von jeder geänderten Seite wird vorher eine Sicherung angelegt",
    "After asking, replaces in the ticked lines; every changed page is backed up first",
);
/// Tooltip eines Kästchens, das nicht wählbar ist.
pub const NICHT_WAEHLBAR_TIPP: sprache::Wort = sprache::Wort::neu(
    "Hier steht der Suchtext nicht genau so als ganzes Wort (oder nur in Kurzschrift)",
    "The search text does not stand here exactly as a whole word (or only in shorthand)",
);
/// Tooltip ⓘ der Rückfrage.
pub const RUECKFRAGE_TIPP: sprache::Wort = sprache::Wort::neu(
    "Ersetzt wird nur, wo der Suchtext genau so als ganzes Wort steht, nie in Kurzschrift (∿). Von jeder geänderten Seite wird vorher eine Sicherung der vorigen Fassung angelegt; das Feld „Fundstellen“ zeigt danach jede Zeile.",
    "Text is replaced only where the search text stands exactly like this as a whole word, never in shorthand (∿). The previous version of every changed page is backed up first; the “Places” window then shows every line.",
);
/// Tooltip von „erneut versuchen“.
pub const ERNEUT_TIPP: sprache::Wort = sprache::Wort::neu(
    "Die nicht lesbaren Seiten noch einmal lesen; danach neu suchen",
    "Read the unreadable pages once more; then search again",
);

/// Alle Tooltips (nie dauerhaft sichtbar).
pub const TIPPS: &[sprache::Wort] = &[
    SUCHFELD_TIPP,
    LISTE_TIPP,
    ERSETZEN_TIPP,
    NICHT_WAEHLBAR_TIPP,
    RUECKFRAGE_TIPP,
    ERNEUT_TIPP,
];

/// Breite der Trefferliste.
const LISTE_BREITE: f32 = 620.0;
/// Höchste Höhe der Zeilen in der Liste.
const LISTE_HOEHE: f32 = 420.0;

/// Zustand der Suche eines Projekt-Tabs.
#[derive(Debug, Default)]
pub struct Suche {
    /// Text im Suchfeld.
    pub eingabe: String,
    /// Feld „ersetzen durch“.
    pub ersatz: String,
    /// Die Trefferliste (nach Enter), sonst `None`.
    pub liste: Option<Trefferliste>,
    /// Unter dem leeren Feld steht, was zum Wort an der Schreibmarke bekannt ist.
    pub wort: bool,
}

/// Ergebnis einer Suche.
#[derive(Debug, Clone)]
pub struct Trefferliste {
    /// Der gesuchte Text (ohne Leerraum außen).
    pub q: String,
    /// Die Zeilen (höchstens [`GRENZE`]).
    pub reihen: Vec<SuchReihe>,
    /// Passende Seiten: (`rel`, Überschrift).
    pub seiten: Vec<(String, String)>,
    /// Die Grenze ist erreicht („die ersten 400“).
    pub voll: bool,
    /// Seiten, die nicht durchsucht sind (Ladefehler, noch nicht gelesen).
    pub nicht_durchsucht: usize,
    /// „alle“ ist angekreuzt.
    pub alle: bool,
    /// Task 25o: Einträge des Nachschlagewerks.
    pub eintraege: Vec<EintragTreffer>,
    /// Task 25o: nur die Ergebnisse unter dem Suchfeld, noch nicht die ganze Liste.
    pub kurz: bool,
}

impl Trefferliste {
    /// Treffer in den Seiten: Zeilen und passende Seiten.
    pub fn in_seiten(&self) -> usize {
        self.reihen.len() + self.seiten.len()
    }
}

/// Eine Zeile der Trefferliste.
#[derive(Debug, Clone)]
pub struct SuchReihe {
    /// Der Treffer (Kurzschrift schon als `∿`).
    pub treffer: Treffer,
    /// „A · Zeile 3“.
    pub ort: String,
    /// Gezeigter Text: Kurzschrift als `∿`, Spalten als Abstand.
    pub text: String,
    /// Der Suchtext steht hier genau so als ganzes Wort außerhalb der Kurzschrift.
    pub ersetzbar: bool,
    /// Angekreuzt.
    pub gewaehlt: bool,
}

/// Index der ersten Zeile mit der Nummer `n` (`1` und `1.0` sind gleich).
pub fn zeile_mit_n(s: &Seite, n: i64) -> Option<usize> {
    (0..s.zeilen_anzahl())
        .find(|&i| s.zeile(i).and_then(|z| z.get("n")).and_then(Value::as_f64) == Some(n as f64))
}

/// Fokus ins Feld „ersetzen durch“ (nach „Ersetzen in Zeilen …“ im Reiter Notiz).
pub fn ersatz_fokus() -> Task<Message> {
    operation::focus(ERSATZFELD)
}

impl App {
    /// Nachrichten der Suche (siehe Moduldoku).
    pub(crate) fn suche_nachricht(&mut self, m: Message) -> Task<Message> {
        match m {
            Message::SucheFokus => return self.suche_fokus(),
            Message::Suche(s) => {
                if let Some(t) = self.projekt_mut() {
                    t.suche.wort = s.is_empty() && t.offen.is_some();
                    t.suche.eingabe = s;
                }
            }
            Message::SucheAbschicken => self.suchen(),
            Message::TrefferOeffnen(i) => return self.treffer_oeffnen(i),
            Message::SucheEintrag(i) => return self.eintrag_oeffnen(i),
            Message::SucheWort => return self.suche_wort(),
            Message::SucheWortEintrag(i) => {
                let e = self
                    .projekt()
                    .and_then(|t| crate::nachschlagen::wort_treffer(t).into_iter().nth(i));
                if let Some(e) = e {
                    return self.nachschlag_zeigen(e);
                }
            }
            Message::SucheAlleEintraege => {
                if let Some(t) = self.projekt_mut()
                    && let Some(l) = t.suche.liste.take()
                {
                    if !t.workspace.mit_seite() {
                        t.workspace = Workspace::Pruefen;
                    }
                    t.nachschlagen.suche = l.q;
                    return self.nachschlagen_verarbeiten(Message::NachschlagenZeigen);
                }
            }
            Message::SucheSeite(i) => return self.suche_seite(i),
            Message::SucheAlle => {
                if let Some(l) = self.liste_mut() {
                    l.kurz = false;
                }
            }
            Message::TrefferAuswahl(i, an) => {
                if let Some(l) = self.liste_mut() {
                    if let Some(r) = l.reihen.get_mut(i).filter(|r| r.ersetzbar) {
                        r.gewaehlt = an;
                    }
                    l.alle = l.reihen.iter().filter(|r| r.ersetzbar).all(|r| r.gewaehlt)
                        && l.reihen.iter().any(|r| r.ersetzbar);
                }
            }
            Message::TrefferAlle(an) => {
                if let Some(l) = self.liste_mut() {
                    l.alle = an;
                    for r in l.reihen.iter_mut().filter(|r| r.ersetzbar) {
                        r.gewaehlt = an;
                    }
                }
            }
            Message::Ersatz(s) => {
                if let Some(t) = self.projekt_mut() {
                    t.suche.ersatz = s;
                }
            }
            Message::ErsetzenAusgewaehlt => self.ersetzen_fragen(),
            Message::ErsetzenBestaetigt => return self.ersetzen_bestaetigt(),
            Message::SucheSchliessen => {
                if let Some(t) = self.projekt_mut() {
                    t.suche.liste = None;
                    t.suche.wort = false;
                }
            }
            _ => {}
        }
        Task::none()
    }

    fn liste_mut(&mut self) -> Option<&mut Trefferliste> {
        self.projekt_mut()?.suche.liste.as_mut()
    }

    /// `/`, Strg/Cmd+⇧F: Fokus ins Suchfeld, der Text markiert. Eine Zeile im Feld der Liste
    /// wird vorher übernommen (die Suche liest die Seite); die Datei-Ansicht geht zu.
    fn suche_fokus(&mut self) -> Task<Message> {
        if self.projekt().is_none() {
            return Task::none();
        }
        if self.editor().is_some() && !self.editor_uebernehmen() {
            return Task::none();
        }
        self.datei_offen = false;
        let wort = self.suche_wort();
        Task::batch([
            wort,
            operation::focus(SUCHFELD),
            operation::select_all(SUCHFELD),
        ])
    }

    /// Zum leeren Suchfeld gehört das Wort an der Schreibmarke.
    fn suche_wort(&mut self) -> Task<Message> {
        let Some(t) = self.projekt_mut() else {
            return Task::none();
        };
        let mit_seite = t.offen.is_some() && t.workspace.mit_seite();
        t.suche.wort = mit_seite && t.suche.eingabe.is_empty() && t.suche.liste.is_none();
        if t.suche.wort {
            self.nachschlagen_starten()
        } else {
            Task::none()
        }
    }

    /// Sucht den Text des Suchfelds im aktiven Tab (ohne Dateizugriff: im Suchbestand und
    /// in der offenen Seite). Ohne Suchtext keine Liste.
    pub(crate) fn suchen(&mut self) {
        let Some(t) = self.projekt() else { return };
        let q = t.suche.eingabe.trim().to_owned();
        let liste = (!schlicht(&q).is_empty()).then(|| trefferliste(t, q));
        if let Some(t) = self.projekt_mut() {
            t.suche.wort = false;
            t.suche.liste = liste;
        }
    }

    /// Klick auf einen Treffer: Seite und Zeile öffnen (eine andere Seite erst nach dem
    /// Speichern der offenen, wie jeder Wechsel). Die Liste bleibt offen.
    fn treffer_oeffnen(&mut self, i: usize) -> Task<Message> {
        let Some(t) = self.projekt_mut() else {
            return Task::none();
        };
        let Some((rel, n)) = t
            .suche
            .liste
            .as_ref()
            .and_then(|l| l.reihen.get(i))
            .map(|r| (r.treffer.pfad.clone(), r.treffer.n))
        else {
            return Task::none();
        };
        // Die Ergebnisse unter dem Suchfeld gehen zu, die ganze Liste bleibt.
        if t.suche.liste.as_ref().is_some_and(|l| l.kurz) {
            t.suche.liste = None;
        }
        self.zeile_oeffnen(rel, n)
    }

    /// Klick auf Seite `i` der Ergebnisse: öffnen, die Ergebnisse gehen zu.
    fn suche_seite(&mut self, i: usize) -> Task<Message> {
        let Some(t) = self.projekt_mut() else {
            return Task::none();
        };
        let Some((rel, _)) = t
            .suche
            .liste
            .as_ref()
            .and_then(|l| l.seiten.get(i))
            .cloned()
        else {
            return Task::none();
        };
        t.suche.liste = None;
        let tab = t.id;
        self.nach_speichern(Schliessen::Wechseln { tab, rel })
    }

    /// Klick auf Eintrag `i` „Im Nachschlagewerk“: im Inspektor-Reiter „Nachschlagen“ zeigen.
    /// In „Seiten“ geht es dafür zur offenen Seite, ohne offene zur gewählten.
    fn eintrag_oeffnen(&mut self, i: usize) -> Task<Message> {
        let Some(t) = self.projekt_mut() else {
            return Task::none();
        };
        let Some(e) = t
            .suche
            .liste
            .as_ref()
            .and_then(|l| l.eintraege.get(i))
            .cloned()
        else {
            return Task::none();
        };
        t.suche.liste = None;
        if t.offen.is_some() {
            if !t.workspace.mit_seite() {
                t.workspace = Workspace::Pruefen;
            }
            return self.nachschlag_zeigen(e);
        }
        let Some(rel) = t.gewaehlt.clone() else {
            self.melden(ERST_SEITE_OEFFNEN.t(), false, None);
            return Task::none();
        };
        t.eintrag_nach_oeffnen = Some((rel.clone(), e));
        let tab = t.id;
        self.nach_speichern(Schliessen::Wechseln { tab, rel })
    }

    /// Öffnet die Seite `rel` (erst speichern, dann wechseln) und wählt die Zeile mit der
    /// Nummer `n` (Treffer der Suche, Belege des Nachschlagens).
    pub(crate) fn zeile_oeffnen(&mut self, rel: String, n: i64) -> Task<Message> {
        let Some(t) = self.projekt_mut() else {
            return Task::none();
        };
        let tab = t.id;
        let hier = t.oeffnet.is_none() && t.offen.as_ref().is_some_and(|o| o.rel == rel);
        if !hier {
            t.zeile_nach_oeffnen = Some((rel.clone(), n));
            return self.nach_speichern(Schliessen::Wechseln { tab, rel });
        }
        if !t.workspace.mit_seite() && !t.seite_oeffnen(&rel) {
            t.workspace = Workspace::Pruefen;
        }
        let zeile = t.offen.as_ref().and_then(|o| zeile_mit_n(&o.seite, n));
        self.datei_offen = false;
        match zeile {
            Some(zi) => self.navigieren(move |o| o.zeile_waehlen(Some(zi))),
            None => Task::none(),
        }
    }

    /// „in ausgewählten Zeilen ersetzen“: die Rückfrage (oder eine Meldung, wenn keine
    /// Zeile angekreuzt ist).
    fn ersetzen_fragen(&mut self) {
        let Some(t) = self.projekt() else { return };
        let Some(l) = &t.suche.liste else { return };
        let ziele: Vec<(String, i64)> = l
            .reihen
            .iter()
            .filter(|r| r.gewaehlt && r.ersetzbar)
            .map(|r| (r.treffer.pfad.clone(), r.treffer.n))
            .collect();
        let (tab, alt, neu) = (t.id, l.q.clone(), t.suche.ersatz.clone());
        if ziele.is_empty() {
            self.melden(KEINE_AUSGEWAEHLT.t(), false, None);
            return;
        }
        if alt == neu {
            self.melden(GLEICHER_ERSATZ.t(), false, None);
            return;
        }
        let zeilen = anzahl(ziele.len(), tr!("Zeile", "line"), tr!("Zeilen", "lines"));
        let frage = if neu.is_empty() {
            trf!(
                "„{alt}“ in {zeilen} entfernen?",
                "Remove “{alt}” in {zeilen}?"
            )
        } else {
            trf!(
                "„{alt}“ in {zeilen} durch „{neu}“ ersetzen?",
                "Replace “{alt}” with “{neu}” in {zeilen}?"
            )
        };
        self.dialog = Some(Dialog::Ersetzen {
            tab,
            frage,
            alt,
            neu,
            ziele,
        });
    }

    /// „Ersetzen“ in der Rückfrage: das Feld „Fundstellen“ ersetzt in den Zeilen; die
    /// Trefferliste (jetzt veraltet) geht zu.
    fn ersetzen_bestaetigt(&mut self) -> Task<Message> {
        let Some(Dialog::Ersetzen {
            tab,
            alt,
            neu,
            ziele,
            ..
        }) = self.dialog.clone()
        else {
            return Task::none();
        };
        self.dialog = None;
        let Some(t) = self.tab_mit_id(tab) else {
            return Task::none();
        };
        let treffer: Vec<Treffer> = t
            .suche
            .liste
            .take()
            .map(|l| {
                l.reihen
                    .into_iter()
                    .filter(|r| {
                        ziele
                            .iter()
                            .any(|(p, n)| *p == r.treffer.pfad && *n == r.treffer.n)
                    })
                    .map(|r| r.treffer)
                    .collect()
            })
            .unwrap_or_default();
        self.ersetzen_in_ausgewaehlten(tab, &alt, &neu, &treffer)
    }

    /// Esc: die Trefferliste des aktiven Tabs schließen (`true`, wenn eine offen war).
    pub(crate) fn suche_esc(&mut self) -> bool {
        if self.datei_offen {
            return false;
        }
        self.projekt_mut().is_some_and(|t| {
            let wort = std::mem::take(&mut t.suche.wort);
            t.suche.liste.take().is_some() || wort
        })
    }
}

/// Die Trefferliste zu `q` im Tab `t`.
fn trefferliste(t: &ProjektTab, q: String) -> Trefferliste {
    let bestand = bestand_von(t);
    let treffer = sammeln::suche_ohne_kurzschrift(&bestand, &q, GRENZE);
    let seiten: HashMap<&str, &Seite> = bestand.iter().map(|(r, s)| (r.as_str(), s)).collect();
    let vorwahl = !t.suche.ersatz.is_empty();
    let reihen: Vec<SuchReihe> = treffer
        .into_iter()
        .map(|tr| {
            let ersetzbar = seiten
                .get(tr.pfad.as_str())
                .and_then(|s| s.zeile(zeile_mit_n(s, tr.n)?))
                .is_some_and(|z| ersetzbar(z, &q));
            SuchReihe {
                ort: ort(&tr.bild, &tr.pfad, tr.n),
                text: tr.text.replace('\t', "   "),
                gewaehlt: vorwahl && ersetzbar && !tr.geprueft,
                ersetzbar,
                treffer: tr,
            }
        })
        .collect();
    let passende = t
        .seiten
        .iter()
        .filter(|k| k.fehler.is_none() && passt_suche(k, &q))
        .take(GRENZE_SEITEN)
        .map(|k| (k.pfad.clone(), seiten_titel(k)))
        .collect();
    let alle = reihen.iter().any(|r| r.ersetzbar)
        && reihen.iter().filter(|r| r.ersetzbar).all(|r| r.gewaehlt);
    Trefferliste {
        eintraege: crate::nachschlagen::suchen(t, &q),
        kurz: true,
        voll: reihen.len() >= GRENZE,
        reihen,
        seiten: passende,
        nicht_durchsucht: t.nicht_durchsucht(),
        alle,
        q,
    }
}

// ---------- Ansicht ----------

/// Größte Breite des Suchfelds der Titelzeile (im schmalen Fenster wird es schmaler, siehe
/// `titel::plan`).
pub use gestalt::titelzeile::SUCHFELD_BREITE;

/// Das Suchfeld der Titelzeile, `breite` Punkte breit.
pub fn suchfeld(p: &ProjektTab, breite: f32) -> Element<'_, Message> {
    // Im schmalen Feld ein kurzer Platzhalter statt eines abgeschnittenen.
    let platzhalter = if crate::band::wortbreite(PLATZHALTER.t(), 14.0) + 44.0 <= breite {
        PLATZHALTER.t()
    } else {
        tr!("Suchen …", "Searching …")
    };
    let feld = text_input(platzhalter, &p.suche.eingabe)
        .id(SUCHFELD)
        .on_input(Message::Suche)
        .on_submit(Message::SucheAbschicken)
        .padding(iced::Padding::new(5.0).left(32).right(10))
        .size(14)
        .font(stil::SANS)
        .width(breite)
        .style(stil::feld);
    // Die Lupe liegt über dem Rand links im Feld.
    let lupe = container(symbol(symbole::LUPE, 16.0, stil::GEDAEMPFT))
        .padding(iced::Padding::ZERO.left(9))
        .center_y(Length::Fill);
    let esc = (p.suche.liste.is_some() || p.suche.wort).then_some(Message::SucheSchliessen);
    let leer = p.suche.eingabe.is_empty() && !p.suche.wort;
    let feld: Element<'_, Message> = Element::new(TastenFangen {
        innen: feld.into(),
        esc,
        klick: leer.then_some(Message::SucheWort),
    });
    hinweis(stack![feld, lupe], SUCHFELD_TIPP.t())
}

/// Text mit dem Suchtext hervorgehoben (ohne Groß/Klein, wo das die Länge nicht ändert).
fn markiert<'a>(satz: &'a str, q: &str) -> Element<'a, Message> {
    let klein = satz.to_lowercase();
    let q_klein = q.to_lowercase();
    let (heu, nadel) = if klein.len() == satz.len() && q_klein.len() == q.len() {
        (klein.as_str(), q_klein.as_str())
    } else {
        (satz, q)
    };
    let mut teile: Vec<Span<'a, (), Font>> = Vec::new();
    let mut bis = 0;
    if !nadel.is_empty() {
        for (p, _) in heu.match_indices(nadel) {
            if p < bis || !satz.is_char_boundary(p) || !satz.is_char_boundary(p + nadel.len()) {
                continue;
            }
            if p > bis {
                teile.push(span(&satz[bis..p]).font(stil::MONO));
            }
            teile.push(
                span(&satz[p..p + nadel.len()])
                    .font(stil::MONO)
                    .background(stil::MARKIERT),
            );
            bis = p + nadel.len();
        }
    }
    if bis < satz.len() {
        teile.push(span(&satz[bis..]).font(stil::MONO));
    }
    rich_text(teile).size(13).into()
}

/// Text eines Treffers in den Ergebnissen: „V/SAM_6158, Zeile 4: Georg Beispiel, Bauer“ (die
/// Kurzschrift schon als `∿`); steht der Suchtext weit hinten, beginnt er davor mit „…“.
pub fn ergebnis_text(r: &SuchReihe, q: &str) -> String {
    let seite = r.treffer.pfad.trim_end_matches(".json");
    trf!(
        "{seite}, Zeile {}: {}",
        "{seite}, line {}: {}",
        r.treffer.n,
        auszug(&ohne_auszeichnung(&r.text), q)
    )
}

/// Der Text ab kurz vor dem ersten Treffer.
fn auszug(satz: &str, q: &str) -> String {
    const DAVOR: usize = 14;
    let klein = satz.to_lowercase();
    let vor = klein
        .find(&q.to_lowercase())
        .map_or(0, |b| klein[..b].chars().count());
    if vor <= DAVOR + 4 {
        return satz.to_owned();
    }
    let rest: String = satz.chars().skip(vor - DAVOR).collect();
    // am Wortanfang beginnen
    let ab = rest.find(' ').map_or(0, |i| i + 1);
    format!("… {}", &rest[ab..])
}

/// Text mit dem Suchtext halbfett.
fn halbfett_markiert<'a>(satz: String, ab: usize, q: &str) -> Element<'a, Message> {
    let klein = satz.to_lowercase();
    let nadel = q.to_lowercase();
    let mut teile: Vec<Span<'a, (), Font>> = Vec::new();
    let mut bis = 0;
    if !nadel.is_empty() && klein.len() == satz.len() {
        for (p, _) in klein.match_indices(&nadel) {
            let e = p + nadel.len();
            if p < ab.max(bis) || !satz.is_char_boundary(p) || !satz.is_char_boundary(e) {
                continue;
            }
            teile.push(span(satz[bis..p].to_owned()));
            teile.push(span(satz[p..e].to_owned()).font(stil::SANS_HALBFETT));
            bis = e;
        }
    }
    teile.push(span(satz[bis..].to_owned()));
    rich_text(teile)
        .size(13)
        .font(stil::SANS)
        .wrapping(text::Wrapping::None)
        .into()
}

/// Überschrift eines Abschnitts der Ergebnisse.
fn kopf<'a>(sym: &'static str, titel: String) -> Element<'a, Message> {
    container(
        row![
            symbol(sym, 15.0, stil::GEDAEMPFT),
            text(titel)
                .size(12)
                .font(stil::SANS_HALBFETT)
                .color(stil::GEDAEMPFT),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding([4, 14])
    .into()
}

/// Eine anklickbare Zeile der Ergebnisse.
fn zeile<'a>(id: String, inhalt: Element<'static, Message>, m: Message) -> Element<'a, Message> {
    container(
        button(container(inhalt).clip(true).width(Length::Fill))
            .padding(iced::Padding {
                top: 5.0,
                right: 14.0,
                bottom: 5.0,
                left: 37.0,
            })
            .width(Length::Fill)
            .style(stil::zeile(false))
            .on_press(m),
    )
    .id(Id::from(id))
    .into()
}

fn nichts<'a>(was: &'static str) -> Element<'a, Message> {
    container(text(was).size(13).color(stil::GEDAEMPFT))
        .padding(iced::Padding {
            top: 3.0,
            right: 14.0,
            bottom: 5.0,
            left: 37.0,
        })
        .into()
}

fn eintrag_zeile<'a>(id: String, e: &EintragTreffer, m: Message) -> Element<'a, Message> {
    zeile(
        id,
        column![
            text(e.titel.clone())
                .size(13.5)
                .wrapping(text::Wrapping::None),
            text(e.wo.clone()).size(12).color(stil::GEDAEMPFT),
        ]
        .into(),
        m,
    )
}

/// Eine Handlung am Ende eines Abschnitts.
fn handlung<'a>(id: &str, was: String, m: Message) -> Element<'a, Message> {
    zeile(id.into(), text(was).size(13).color(stil::BLAU).into(), m)
}

/// Unter dem leeren Suchfeld: was zum Wort an der Schreibmarke bekannt ist.
fn wort_ergebnisse(t: &ProjektTab) -> Element<'_, Message> {
    let wort = crate::nachschlagen::anfrage(t).and_then(|f| f.wort);
    let titel = match &wort {
        Some(w) => trf!("Zum Wort „{w}“", "For the word “{w}”"),
        None => tr!("Im Nachschlagewerk", "In the reference").into(),
    };
    let mut karte = Column::new().push(kopf(symbole::BUCH, titel));
    let treffer = crate::nachschlagen::wort_treffer(t);
    for (i, e) in treffer.iter().take(KURZ_EINTRAEGE).enumerate() {
        let id = format!("suche-wort-{i}");
        karte = karte.push(eintrag_zeile(id, e, Message::SucheWortEintrag(i)));
    }
    if treffer.is_empty() {
        karte = karte.push(nichts(match wort {
            Some(_) => tr!("kein Eintrag", "no entry"),
            None => tr!("kein Wort an der Schreibmarke", "no word at the cursor"),
        }));
    }
    let neu = match &wort {
        Some(w) => trf!("„{w}“ neu eintragen …", "New entry for “{w}” …"),
        None => tr!("Neuer Eintrag …", "New entry …").into(),
    };
    karte = karte
        .push(container(linie()).padding([6, 0]))
        .push(handlung("suche-neu", neu, Message::NachschlagNeu))
        .push(handlung(
            "suche-alle-eintraege",
            tr!("Alle Einträge zeigen", "Show all entries").into(),
            Message::NachschlagenZeigen,
        ));
    unter_dem_feld(karte)
}

/// Die Ergebnisse unter dem Suchfeld (Task 25o): Einträge des Nachschlagewerks, dann die
/// ersten Treffer in den Seiten und „alle n Treffer zeigen …“. Ein Klick daneben schließt sie.
pub fn ergebnisse(app: &App) -> Option<Element<'_, Message>> {
    let t = app.projekt().filter(|_| !app.datei_offen)?;
    if t.suche.wort && t.suche.liste.is_none() && t.offen.is_some() {
        return Some(wort_ergebnisse(t));
    }
    let l = t.suche.liste.as_ref().filter(|l| l.kurz)?;
    let mut karte = Column::new()
        .push(
            container(
                text(trf!("„{}“", "“{}”", l.q))
                    .size(13)
                    .color(stil::GEDAEMPFT)
                    .wrapping(text::Wrapping::None),
            )
            .clip(true)
            .padding([4, 14]),
        )
        .push(kopf(
            symbole::BUCH,
            trf!(
                "Im Nachschlagewerk · {}",
                "In the reference · {}",
                l.eintraege.len()
            ),
        ));
    for (i, e) in l.eintraege.iter().take(KURZ_EINTRAEGE).enumerate() {
        let id = format!("suche-eintrag-{i}");
        karte = karte.push(eintrag_zeile(id, e, Message::SucheEintrag(i)));
    }
    if l.eintraege.is_empty() {
        karte = karte.push(nichts(tr!("kein Eintrag", "no entry")));
    } else if l.eintraege.len() > KURZ_EINTRAEGE && t.offen.is_some() {
        karte = karte.push(handlung(
            "suche-alle-eintraege",
            trf!(
                "alle {} Einträge zeigen …",
                "show all {} entries …",
                l.eintraege.len()
            ),
            Message::SucheAlleEintraege,
        ));
    }
    karte = karte.push(container(linie()).padding([6, 0])).push(kopf(
        symbole::LUPE,
        trf!(
            "In den Seiten · {}{}",
            "In the pages · {}{}",
            l.in_seiten(),
            if l.voll { "+" } else { "" }
        ),
    ));
    if l.nicht_durchsucht > 0 {
        let mut warnung = row![
            symbol(pfad::WARN, 13.0, stil::BERNSTEIN),
            text(trf!(
                "{} nicht durchsucht",
                "{} not searched",
                anzahl(
                    l.nicht_durchsucht,
                    tr!("Seite", "page"),
                    tr!("Seiten", "pages")
                )
            ))
            .size(12)
            .color(stil::BERNSTEIN)
            .width(Length::Fill),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        if !t.ladefehler.is_empty() {
            warnung = warnung.push(hinweis(
                button(text(tr!("erneut versuchen", "try again")).size(12))
                    .padding([2, 8])
                    .style(stil::knopf)
                    .on_press(Message::ErneutLesen),
                ERNEUT_TIPP.t(),
            ));
        }
        karte = karte.push(container(warnung).padding(iced::Padding::new(3.0).left(37).right(14)));
    }
    for (i, (_, titel)) in l.seiten.iter().take(KURZ_SEITEN).enumerate() {
        karte = karte.push(zeile(
            format!("suche-seite-{i}"),
            text(trf!("Seite {titel}", "Page {titel}"))
                .size(13)
                .wrapping(text::Wrapping::None)
                .into(),
            Message::SucheSeite(i),
        ));
    }
    for (i, r) in l.reihen.iter().take(KURZ_ZEILEN).enumerate() {
        let satz = crate::band::kuerzen(&ergebnis_text(r, &l.q), 13.0, KURZ_BREITE - 56.0);
        let ab = satz.find(": ").map_or(0, |p| p + 2);
        karte = karte.push(zeile(
            format!("suche-treffer-{i}"),
            halbfett_markiert(satz, ab, &l.q),
            Message::TrefferOeffnen(i),
        ));
    }
    if l.in_seiten() == 0 {
        karte = karte.push(nichts(tr!("kein Treffer", "no match")));
    } else {
        karte = karte.push(handlung(
            "suche-alle",
            trf!(
                "alle {}{} Treffer zeigen …",
                "show all {}{} matches …",
                l.in_seiten(),
                if l.voll { "+" } else { "" }
            ),
            Message::SucheAlle,
        ));
    }
    Some(unter_dem_feld(karte))
}

/// Die Karte rechts oben unter dem Suchfeld.
fn unter_dem_feld(karte: Column<'_, Message>) -> Element<'_, Message> {
    let karte = opaque(
        container(container(karte).padding([8, 0]))
            .id(ERGEBNISSE)
            .width(KURZ_BREITE)
            .style(stil::menue),
    );
    // Die Titelzeile bleibt frei (weiter tippen, andere Tabs); darunter schließt ein Klick
    // daneben die Ergebnisse.
    let daneben = iced::widget::mouse_area(space().width(Length::Fill).height(Length::Fill))
        .on_press(Message::SucheSchliessen);
    column![
        space().height(crate::shell::LEISTE_HOEHE),
        stack![
            daneben,
            container(karte)
                .width(Length::Fill)
                .align_x(Alignment::End)
                .padding(iced::Padding::ZERO.top(2).right(12)),
        ],
    ]
    .into()
}

/// Die ganze Trefferliste als Karte oben rechts über dem Inhalt (nur im Tab, zu dem sie gehört).
pub fn ansicht(app: &App) -> Element<'_, Message> {
    let Some((t, l)) = app
        .projekt()
        .filter(|_| !app.datei_offen)
        .and_then(|t| Some((t, t.suche.liste.as_ref().filter(|l| !l.kurz)?)))
    else {
        return space().height(0).into();
    };
    let zahl = if l.voll {
        trf!(
            "{} Zeilen (die ersten {GRENZE})",
            "{} lines (the first {GRENZE})",
            l.reihen.len()
        )
    } else {
        anzahl(l.reihen.len(), tr!("Zeile", "line"), tr!("Zeilen", "lines"))
    };
    let kopf = row![
        text(trf!("Suche „{}“", "Search “{}”", l.q))
            .size(16)
            .font(stil::SANS_HALBFETT),
        text(zahl).size(13).color(stil::GEDAEMPFT),
        info(LISTE_TIPP.t()),
        space().width(Length::Fill),
        button(text("✕").size(13))
            .padding([2, 8])
            .style(stil::flach)
            .on_press(Message::SucheSchliessen),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let mut karte = Column::new().spacing(10).push(kopf);
    if l.nicht_durchsucht > 0 {
        let mut warnung = row![
            symbol(pfad::WARN, 14.0, stil::BERNSTEIN),
            text(trf!(
                "{} nicht durchsucht",
                "{} not searched",
                anzahl(
                    l.nicht_durchsucht,
                    tr!("Seite", "page"),
                    tr!("Seiten", "pages")
                )
            ))
            .size(13)
            .color(stil::BERNSTEIN),
            space().width(Length::Fill),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        if !t.ladefehler.is_empty() {
            warnung = warnung.push(hinweis(
                button(text(tr!("erneut versuchen", "try again")).size(13))
                    .padding([3, 10])
                    .style(stil::knopf)
                    .on_press(Message::ErneutLesen),
                ERNEUT_TIPP.t(),
            ));
        }
        karte = karte.push(
            container(warnung)
                .padding([6, 10])
                .width(Length::Fill)
                .style(stil::hinweis_band),
        );
    }
    let ersatz = text_input("", &t.suche.ersatz)
        .id(ERSATZFELD)
        .on_input(Message::Ersatz)
        .padding([5, 8])
        .size(13)
        .font(stil::SANS)
        .width(170)
        .style(stil::feld);
    karte = karte.push(
        row![
            text(tr!("ersetzen durch", "replace with")).size(13),
            tasten_fangen(ersatz),
            hinweis(
                button(
                    text(tr!(
                        "in ausgewählten Zeilen ersetzen",
                        "replace in selected lines"
                    ))
                    .size(13)
                )
                .padding([5, 12])
                .style(stil::knopf)
                .on_press(Message::ErsetzenAusgewaehlt),
                ERSETZEN_TIPP.t(),
            ),
            space().width(Length::Fill),
            checkbox(l.alle)
                .label("alle")
                .size(15)
                .text_size(13)
                .style(stil::kaestchen)
                .on_toggle_maybe(
                    l.reihen
                        .iter()
                        .any(|r| r.ersetzbar)
                        .then_some(Message::TrefferAlle)
                ),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    );
    let mut liste = Column::new().spacing(2);
    for (rel, titel) in &l.seiten {
        liste = liste.push(
            button(
                row![
                    symbol(pfad::DOKUMENT, 14.0, stil::TEXT2),
                    text(titel.as_str()).size(13).font(stil::SANS_HALBFETT),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding([4, 8])
            .width(Length::Fill)
            .style(stil::zeile(false))
            .on_press(Message::SeiteOeffnen(rel.clone())),
        );
    }
    if !l.seiten.is_empty() && !l.reihen.is_empty() {
        liste = liste.push(linie());
    }
    for (i, r) in l.reihen.iter().enumerate() {
        let kaestchen = checkbox(r.gewaehlt)
            .size(15)
            .style(stil::kaestchen)
            .on_toggle_maybe(
                r.ersetzbar
                    .then_some(move |an| Message::TrefferAuswahl(i, an)),
            );
        let kaestchen: Element<'_, Message> = if r.ersetzbar {
            kaestchen.into()
        } else {
            hinweis(kaestchen, NICHT_WAEHLBAR_TIPP.t())
        };
        let ort = if r.treffer.geprueft {
            format!("✓ {}", r.ort)
        } else {
            r.ort.clone()
        };
        liste = liste.push(
            row![
                kaestchen,
                button(
                    row![
                        text(ort)
                            .size(12)
                            .color(stil::GEDAEMPFT)
                            .width(Length::Fixed(150.0)),
                        markiert(&r.text, &l.q),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .padding([4, 8])
                .width(Length::Fill)
                .style(stil::zeile(false))
                .on_press(Message::TrefferOeffnen(i)),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
    }
    karte = karte
        .push(linie())
        .push(container(scrollable(liste).height(Length::Shrink)).max_height(LISTE_HOEHE));
    let karte = container(karte)
        .padding(14)
        .width(LISTE_BREITE)
        .style(stil::menue);
    container(opaque(karte))
        .width(Length::Fill)
        .height(Length::Fill)
        .align_right(Length::Fill)
        .padding([8, 18])
        .into()
}

/// Die Rückfrage vor dem Ersetzen.
pub fn rueckfrage(frage: &str) -> Element<'_, Message> {
    let knopf = |titel: &'static str, m: Message, haupt: bool| {
        button(text(titel).size(14))
            .padding([7, 14])
            .style(if haupt {
                stil::knopf_primaer
            } else {
                stil::knopf
            })
            .on_press(m)
    };
    gestalt::dialog(
        frage,
        Some(RUECKFRAGE_TIPP.t()),
        column![].into(),
        vec![
            knopf(tr!("Abbrechen", "Cancel"), Message::MenueSchliessen, false).into(),
            knopf(
                tr!("Ersetzen", "Replace"),
                Message::ErsetzenBestaetigt,
                true,
            )
            .into(),
        ],
        480.0,
        Message::MenueSchliessen,
    )
}

// ---------- Tasten im Feld ----------

/// Fragt, ob ein Feld im Inhalt den Fokus hat.
struct FokusFrage(bool);

impl Operation for FokusFrage {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn focusable(&mut self, _id: Option<&Id>, _bounds: Rectangle, state: &mut dyn Focusable) {
        self.0 |= state.is_focused();
    }
}

/// Hülle um ein Eingabefeld: Hat es den Fokus, fängt sie die Tasten ab, die sonst die
/// Abschrift bedienten (↑/↓ und Alt+↑/↓, Bild↑/↓, Enter, Entf/⌫), damit `app::taste` sie
/// nicht bekommt. Kürzel mit Strg/Cmd bleiben frei. Sonst ganz durchlässig.
pub fn tasten_fangen<'a>(innen: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    Element::new(TastenFangen {
        innen: innen.into(),
        esc: None,
        klick: None,
    })
}

struct TastenFangen<'a> {
    innen: Element<'a, Message>,
    /// Esc im Feld (das nimmt die Taste sonst für sich): dazu diese Nachricht.
    esc: Option<Message>,
    /// Klick ins Feld.
    klick: Option<Message>,
}

impl Widget<Message, Theme, Renderer> for TastenFangen<'_> {
    fn tag(&self) -> tree::Tag {
        self.innen.as_widget().tag()
    }

    fn state(&self) -> tree::State {
        self.innen.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.innen.as_widget().children()
    }

    fn diff(&self, tree: &mut Tree) {
        self.innen.as_widget().diff(tree);
    }

    fn size(&self) -> Size<Length> {
        self.innen.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.innen.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.innen.as_widget_mut().layout(tree, renderer, limits)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.innen
            .as_widget()
            .draw(tree, renderer, theme, style, layout, cursor, viewport);
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.innen
            .as_widget_mut()
            .operate(tree, layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        if let Some(m) = &self.esc
            && let Event::Keyboard(keyboard::Event::KeyPressed {
                key: Key::Named(Named::Escape),
                ..
            }) = event
        {
            let mut frage = FokusFrage(false);
            self.innen
                .as_widget_mut()
                .operate(tree, layout, renderer, &mut frage);
            if frage.0 {
                shell.publish(m.clone());
            }
        }
        if let Some(m) = &self.klick
            && matches!(
                event,
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            )
            && cursor.is_over(layout.bounds())
        {
            shell.publish(m.clone());
        }
        self.innen.as_widget_mut().update(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
        if shell.is_event_captured() {
            return;
        }
        let Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) = event else {
            return;
        };
        if modifiers.command() || modifiers.control() {
            return;
        }
        let abschrift_taste = matches!(
            key.as_ref(),
            Key::Named(
                Named::ArrowUp
                    | Named::ArrowDown
                    | Named::PageUp
                    | Named::PageDown
                    | Named::Enter
                    | Named::Delete
                    | Named::Backspace
            )
        );
        if !abschrift_taste {
            return;
        }
        let mut frage = FokusFrage(false);
        self.innen
            .as_widget_mut()
            .operate(tree, layout, renderer, &mut frage);
        if frage.0 {
            shell.capture_event();
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.innen
            .as_widget()
            .mouse_interaction(tree, layout, cursor, viewport, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.innen
            .as_widget_mut()
            .overlay(tree, layout, renderer, viewport, translation)
    }
}
