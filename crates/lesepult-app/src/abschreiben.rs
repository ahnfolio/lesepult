//! Workspace „Abschreiben“ (Task 26): Foto und Spiegelseite nebeneinander, das Tippen ist der
//! Normalfall. Die Ansicht ist die der Spiegelseite ([`crate::spiegelseite`]) – die alte
//! Zeile-für-Zeile-Liste gibt es hier nicht (Nutzerentscheidung 07.12.), also auch keinen
//! Umschalter „Spiegelseite“/„Liste“; eine rechte Seitenleiste gibt es nicht.
//!
//! * **Schreibmarke immer aktiv:** Beim Öffnen einer Seite (und beim Wechsel nach Abschreiben)
//!   steht sie am Ende der ersten Zeile mit Text, sonst auf der ersten leeren Zeile, auf einer
//!   Seite ganz ohne Zeilen schwebend dort, wo Zeile 1 entstünde (erstes Feld). Die Spiegelseite
//!   hat dabei den Tastaturfokus ([`startmarke`]); Esc übernimmt die Zeile, nimmt aber die Marke
//!   nicht weg.
//! * **Foto folgt der Schreibmarke:** Wechselt die Zeile der Marke durch Tasten (Pfeile, Enter,
//!   Tippen, Diktat), springt das Foto wie bei „Zeile wählen“ ([`OffeneSeite::zu_zeile`],
//!   [`crate::app::App::update`]); nach einem Mausklick nicht (die Zeile steht schon dort).
//! * **„ich unsicher“** im Band und Strg/Cmd+I ([`AbschreibenNachricht::Unsicher`]): das Wort an der Schreibmarke,
//!   am Zeilenende das letzte Wort der Zeile, als vom Prüfer unsicher markieren – über dieselbe
//!   Format-Aktion „ich unsicher“ wie die Formatleiste (ein Rückgängig-Schritt, nichts
//!   Doppeltes).
//! * **Diktat (Etappe B):** Mikrofon im Band und F2, siehe [`crate::diktat`].
//! * Erkannte, noch leere Zeilen („Felder und Zeilen aus dem Foto …“ → Übernehmen) füllt Enter
//!   der Reihe nach (`schreibmarke::enter` springt in die leere Zeile darunter im selben Feld).

use iced::{Element, Task};
use lesepult_kern::schreibmarke::{self as kern, Auswahl, Marke, zeilen_laenge};
use lesepult_kern::zeilen_bearbeiten::{Lage, zeilenhoehe};
use lesepult_kern::zeilenmodell::FormatArt;

use crate::app::{App, Message, Workspace};
use crate::projekt::ProjektTab;
use crate::pruefen::OffeneSeite;
use crate::spiegelseite::Schreibmarke;
use crate::spiegelseite::bearbeiten::{anzeige, auswahl_an, klartext};
use crate::spiegelseite::treffer::Schwebend;

/// Meldung, wenn die Zeile kein Wort hat.
pub const KEIN_WORT: sprache::Wort = sprache::Wort::neu(
    "In dieser Zeile ist kein Wort zum Markieren.",
    "There is no word to mark in this line.",
);

/// Nachrichten des Workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AbschreibenNachricht {
    /// „ich unsicher“ im Band, Strg/Cmd+I.
    Unsicher,
}

/// Zeigt dieser Tab die Spiegelseite? In Abschreiben immer, in Prüfen nach Wahl.
pub fn spiegel_aktiv(tab: &ProjektTab) -> bool {
    tab.workspace == Workspace::Abschreiben || tab.spiegel
}

/// Inhalt des Workspace: Foto und Spiegelseite (wie in Prüfen mit Spiegelseite, ohne
/// Umschalter und ohne Seitenleiste).
pub fn ansicht(tab: &ProjektTab, skalierung: f32) -> Element<'_, Message> {
    crate::pruefen::ansicht(tab, skalierung)
}

/// Die Schreibmarke beim Öffnen: am Ende der ersten Zeile mit Text, sonst auf der ersten
/// (leeren) Zeile, auf einer Seite ohne Zeilen schwebend dort, wo Zeile 1 entstünde. Die
/// Spiegelseite bekommt den Fokus. Eine offene Zeile bleibt unberührt.
pub fn startmarke(o: &mut OffeneSeite) {
    if o.spiegel.zeile.is_some() {
        return;
    }
    o.spiegel.fokus = true;
    let n = o.seite.zeilen_anzahl();
    let mit_text = (0..n).find(|&i| klartext(&o.seite, i).iter().any(|c| !c.is_whitespace()));
    let ziel = match (mit_text, n) {
        (Some(i), _) => Some(Marke {
            zeile: i,
            pos: zeilen_laenge(&o.seite, i),
        }),
        (None, 0) => None,
        (None, _) => Some(Marke { zeile: 0, pos: 0 }),
    };
    match ziel {
        Some(m) => {
            o.schreibmarke = Some(Schreibmarke {
                auswahl: auswahl_an(m),
                schwebend: None,
            });
            o.auswahl = Some(m.zeile);
            o.stelle = None;
        }
        None => {
            o.schreibmarke = erste_zeile(o).map(|sw| Schreibmarke {
                auswahl: auswahl_an(sw.marke),
                schwebend: Some(sw),
            });
            o.auswahl = None;
            o.stelle = None;
        }
    }
}

/// Wo Zeile 1 einer Seite ohne Zeilen entstünde (der Kern legt sie im ersten Feld an):
/// die Lage kommt von seiner Zeile, das Feld ist das erste.
fn erste_zeile(o: &OffeneSeite) -> Option<Schwebend> {
    let mut probe = o.seite.clone();
    let m = kern::enter(&mut probe, Marke { zeile: 0, pos: 0 });
    let z = probe.zeile(m.zeile)?;
    let zahl = |k: &str| z.get(k).and_then(serde_json::Value::as_f64);
    Some(Schwebend {
        feld: 0,
        lage: Lage {
            y: zahl("y").unwrap_or_else(|| zeilenhoehe(&o.seite) / 2.0),
            x0: zahl("x0"),
            x1: zahl("x1"),
        },
        marke: Marke { zeile: 0, pos: 0 },
    })
}

/// Das letzte Wort der Zeile (Buchstaben und Ziffern), Satzzeichen und Leerraum am Ende
/// zählen nicht: sein Bereich in Zeichen.
fn letztes_wort(k: &[char]) -> Option<(usize, usize)> {
    let wort = |c: &char| c.is_alphanumeric();
    let ende = k.iter().rposition(wort)? + 1;
    let anfang = k[..ende]
        .iter()
        .rposition(|c| !wort(c))
        .map_or(0, |i| i + 1);
    Some((anfang, ende))
}

impl App {
    pub(crate) fn abschreiben_nachricht(&mut self, m: AbschreibenNachricht) -> Task<Message> {
        match m {
            AbschreibenNachricht::Unsicher => self.unsicher_werkzeug(),
        }
    }

    /// „Unsicher“: ohne Markierung am Zeilenende das letzte Wort markieren (die Marke steht
    /// danach wieder dahinter, nichts bleibt markiert), sonst wie die Formatleiste das Wort
    /// an der Marke bzw. die Markierung.
    /// Im Feld der Liste ist es der gewöhnliche Formatknopf.
    pub(crate) fn unsicher_werkzeug(&mut self) -> Task<Message> {
        if self.editor().is_some() {
            return self.formatieren_knopf(FormatArt::IchUnsicher);
        }
        let Some(tab) = self.spiegel_tab() else {
            return Task::none();
        };
        let Some(o) = self.seite_von(tab) else {
            return Task::none();
        };
        let Some(sm) = o.schreibmarke.clone().filter(|s| s.schwebend.is_none()) else {
            return Task::none();
        };
        let a = sm.auswahl;
        let mut eigene = false;
        if a.anker == a.marke {
            let k = klartext(&anzeige(o), a.marke.zeile);
            if a.marke.pos >= k.len() {
                let Some((von, bis)) = letztes_wort(&k) else {
                    self.melden(KEIN_WORT.t(), false, None);
                    return Task::none();
                };
                let zeile = a.marke.zeile;
                if let Some(s) = o.schreibmarke.as_mut() {
                    s.auswahl = Auswahl {
                        anker: Marke { zeile, pos: von },
                        marke: Marke { zeile, pos: bis },
                    };
                }
                eigene = true;
            }
        }
        let task = self.formatieren_knopf(FormatArt::IchUnsicher);
        if eigene && let Some(s) = self.seite_von(tab).and_then(|o| o.schreibmarke.as_mut()) {
            s.auswahl = auswahl_an(s.auswahl.marke);
        }
        task
    }

    /// Die Zeile der Marke (für „Foto folgt“): nur in Abschreiben.
    pub(crate) fn abschreiben_stand(&self) -> Option<(String, Option<usize>)> {
        let t = self.projekt()?;
        let o = t.offen.as_ref()?;
        (t.workspace == Workspace::Abschreiben).then(|| (o.rel.clone(), o.auswahl))
    }

    /// Setzt die Startmarke der offenen Seite des Tabs `tab`, wenn dort Abschreiben ist und
    /// noch keine Schreibmarke steht (nach dem Öffnen, beim Wechsel des Workspace).
    pub(crate) fn abschreiben_start(&mut self, tab: u64) -> Task<Message> {
        let Some(t) = self.tab_mit_id(tab) else {
            return Task::none();
        };
        if t.workspace != Workspace::Abschreiben {
            return Task::none();
        }
        let Some(o) = t.offen.as_mut() else {
            return Task::none();
        };
        if o.schreibmarke.is_some() {
            return Task::none();
        }
        // Task 25o: Ist schon eine Zeile gewählt (aus Prüfen), steht die Marke dort; das Foto
        // bleibt, wie es ist.
        if o.spiegel.zeile.is_none()
            && let Some(a) = o.spiegel_auswahl()
        {
            o.schreibmarke = Some(Schreibmarke {
                auswahl: a,
                schwebend: None,
            });
            o.spiegel.fokus = true;
            return Task::none();
        }
        startmarke(o);
        self.ansicht_geaendert(crate::kopplung::Quelle::Auswahl)
    }
}
