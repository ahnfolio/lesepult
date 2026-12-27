//! Zusatz „Zeichenkatalog“ (Grundstufe A): die Glossarzeichen des Projekts.
//!
//! * Lädt `glossar.json` des Projekts im Hintergrund (`task::blockierend` mit Frist, nie
//!   im Oberflächen-Thread). Fehlt die Datei, ist das Feld leer und es gibt keine
//!   Meldung; eine kaputte Datei steht sichtbar im Abschnitt mit „Erneut versuchen“.
//! * Inspektor, Reiter „Unsicher“: Feld „Glossarzeichen“ (`combo_box`) der gezeigten Stelle
//!   (`unsicher[].zeichen`); „Zeichen = Bedeutung, Sicherheit …“ als ⓘ-Tooltip.
//! * [`vorkommen`] liefert dem Fundstellen-Dialog (Task 29) auch Stellen mit demselben
//!   Zeichen.
//! * Der Zeichenkatalog ist eine Ausprägung von „Nachschlagen“ (Task 32): `nachschlagen()`
//!   gibt die Glossarzeichen auf der Projekt-Ebene.
//!
//! Gabelsberger-Systemurkunde, eigene Zeichen und „Gruppen verwalten“ (Benennen,
//! Ausblenden, Teilzeichen) kommen erst in Stufe C. Felder: `unsicher[].zeichen`,
//! `unsicher[].kurzschrift`.
//!
//! **Kurzschrift liest nur ein Mensch:** An Kurzschrift-Stellen gibt es kein Feld, und die
//! Fundstellen mit Zeichen lassen sie aus.

use std::path::{Path, PathBuf};
use std::time::Duration;

use gestalt::{info, stil};
use iced::widget::{Column, Row, button, combo_box, text};
use iced::{Alignment, Element, Length, Task};
use lesepult_kern::datei::{self, Lesefehler};
use lesepult_kern::nachschlagen::{Ebene, Nachschlag, glossar_als_nachschlag};
use lesepult_kern::sammeln::{self, Fundstelle};
use lesepult_kern::seite::Seite;
use lesepult_kern::zusatz::ZusatzId;
use serde_json::Value;

use super::kontext::{Kontext, KontextMut};
use super::{Feld, FeldEbene, NachschlagQuelle, Zusatz, ZusatzNachricht};
use crate::app::Message;
use crate::inspektor::InspektorReiter;
use crate::inspektor_unsicher::{eintrag, gezeigte_stelle};
use crate::task::blockierend;

/// Tooltip, solange kein Zeichen gewählt ist.
pub const GLOSSAR_INFO_LEER: sprache::Wort = sprache::Wort::neu(
    "Zeichen = Bedeutung, Sicherheit … – steht hier, sobald ein Glossarzeichen gewählt ist",
    "Character = meaning, certainty … – appears here once a glossary character is chosen",
);
/// Platzhalter im Suchfeld des Glossarzeichens.
pub const SUCHEN: sprache::Wort = sprache::Wort::neu("Zeichen suchen", "Search character");
/// Tooltip des Feldes.
pub const FELD_TIPP: sprache::Wort = sprache::Wort::neu(
    "Zeichen aus dem Glossar des Projekts, das hier gemeint ist; so lassen sich alle Vorkommen eines Zeichens zusammen ansehen",
    "The character from the project’s glossary that is meant here; this way all occurrences of a character can be viewed together",
);

/// Tooltip von „Gruppen verwalten“ (Stufe C, hier deaktiviert).
pub const GRUPPEN_TIPP: sprache::Wort = sprache::Wort::neu(
    "Zeichen benennen, ausblenden und in Gruppen ordnen – kommt in einer späteren Stufe",
    "Name characters, hide them and sort them into groups – coming in a later stage",
);

/// Unterseite „Gruppen verwalten“ des Zeichenkatalogs im Reiter Nachschlagen: in dieser
/// Stufe nur der deaktivierte Knopf mit Tooltip.
fn gruppen_verwalten<'a>() -> Element<'a, Message> {
    gestalt::hinweis(
        button(text(tr!("Gruppen verwalten", "Manage groups")).size(13))
            .padding([4, 10])
            .style(stil::knopf),
        GRUPPEN_TIPP.t(),
    )
}

/// Ein Zeichen aus `glossar.json`.
#[derive(Debug, Clone, PartialEq)]
pub struct Glossarzeichen {
    pub id: String,
    /// Das Zeichen selbst (`zeichen`, sonst `name`, sonst die id).
    pub zeichen: String,
    pub bedeutung: String,
    /// `sicherheit` als Text (Zahl oder Wort), leer wenn es keine gibt.
    pub sicherheit: String,
    /// Der Eintrag, wie er in der Datei steht (für `nachschlagen`).
    pub roh: Value,
}

impl Glossarzeichen {
    /// „Zeichen = Bedeutung (Sicherheit …)“.
    pub fn info_text(&self) -> String {
        let mut t = format!("{} = {}", self.zeichen, self.bedeutung);
        if !self.sicherheit.is_empty() {
            t.push_str(&trf!(
                " (Sicherheit {})",
                " (certainty {})",
                self.sicherheit
            ));
        }
        t
    }
}

fn text_von(g: &serde_json::Map<String, Value>, namen: &[&str]) -> String {
    namen
        .iter()
        .filter_map(|k| g.get(*k))
        .find_map(|v| match v {
            Value::String(s) if !s.is_empty() => Some(s.clone()),
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        })
        .unwrap_or_default()
}

/// Die Zeichen aus dem Inhalt von `glossar.json` (Liste von Objekten mit `id`, `zeichen`
/// oder `name`, `bedeutung` oder `beschreibung`, `sicherheit`). Einträge ohne id und ohne
/// Zeichen entfallen.
pub fn glossar_aus_json(v: &Value) -> Vec<Glossarzeichen> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| {
            let g = e.as_object()?;
            let id = text_von(g, &["id"]);
            let zeichen = text_von(g, &["zeichen", "name", "id"]);
            if id.is_empty() && zeichen.is_empty() {
                return None;
            }
            Some(Glossarzeichen {
                id: if id.is_empty() { zeichen.clone() } else { id },
                zeichen,
                bedeutung: text_von(g, &["bedeutung", "beschreibung"]),
                sicherheit: text_von(g, &["sicherheit"]),
                roh: e.clone(),
            })
        })
        .collect()
}

/// Liest `glossar.json` (blockiert, nur im Hintergrund). Fehlt die Datei, ist das Ergebnis
/// leer (kein Fehler).
pub fn glossar_lesen(pfad: &Path, frist: Duration) -> Result<Vec<Glossarzeichen>, String> {
    match datei::lesen(pfad, frist) {
        Err(Lesefehler::Fehlt(_)) => Ok(Vec::new()),
        Err(e) => Err(e.to_string()),
        Ok(b) => serde_json::from_slice::<Value>(&b)
            .map_err(|e| {
                trf!(
                    "{} ist kein gültiges JSON: {e}",
                    "{} is not valid JSON: {e}",
                    pfad.display()
                )
            })
            .and_then(|v| {
                if v.is_array() {
                    Ok(glossar_aus_json(&v))
                } else {
                    Err(trf!(
                        "{} ist keine Liste",
                        "{} is not a list",
                        pfad.display()
                    ))
                }
            }),
    }
}

/// Stellen mit gleichem Text (`stelle`) oder gleichem Glossarzeichen für den Dialog
/// Fundstellen (Task 29; `sammel.vorkommen`). Kurzschrift-Stellen zählen mit (R80); der
/// Dialog zeigt für sie weder `stelle`-Lesung noch `grund` (Kurzschrift liest nur ein Mensch).
pub fn vorkommen(
    bestand: &[(String, Seite)],
    stelle: Option<&str>,
    zeichen: Option<&str>,
    grenze: usize,
) -> Vec<Fundstelle> {
    sammeln::vorkommen(bestand, stelle, zeichen, grenze)
}

/// Ein Eintrag der Auswahlliste: angezeigt „id · Zeichen = Bedeutung“, gewählt wird die id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wahl {
    pub id: String,
    anzeige: String,
}

impl std::fmt::Display for Wahl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.anzeige)
    }
}

/// Nachrichten des Zusatzes.
#[derive(Debug, Clone, PartialEq)]
pub enum Nachricht {
    /// `glossar.json` ist gelesen (oder der Fehler dabei).
    GlossarGeladen(Result<Vec<Glossarzeichen>, String>),
    /// Eine Glossar-id gewählt oder getippt; leer löscht das Zeichen. Unbekanntes (halb
    /// Getipptes) ändert nichts.
    ZeichenGewaehlt(String),
    /// „Erneut versuchen“ nach einem Lesefehler.
    GlossarNeuLaden,
    /// „entfernen“: das gespeicherte Zeichen ausdrücklich löschen.
    ZeichenEntfernen,
}

/// Zeichenkatalog.
#[derive(Debug)]
pub struct Zeichenkatalog {
    zeichen: Vec<Glossarzeichen>,
    optionen: combo_box::State<Wahl>,
    /// Lesefehler (sichtbar im Abschnitt).
    fehler: Option<String>,
    /// Pfad, Frist und Lauf, damit „Erneut versuchen“ dieselbe Datei liest.
    ziel: Option<(PathBuf, Duration)>,
}

impl Default for Zeichenkatalog {
    fn default() -> Self {
        Zeichenkatalog {
            zeichen: Vec::new(),
            optionen: combo_box::State::new(Vec::new()),
            fehler: None,
            ziel: None,
        }
    }
}

impl Zeichenkatalog {
    fn laden(&self) -> Task<Message> {
        let Some((pfad, frist)) = self.ziel.clone() else {
            return Task::none();
        };
        Task::perform(blockierend(move || glossar_lesen(&pfad, frist)), |r| {
            Message::Zusatz(ZusatzNachricht::Zeichenkatalog(Nachricht::GlossarGeladen(
                r.unwrap_or_else(Err),
            )))
        })
    }

    fn wahl_von(&self, id: &str) -> Option<Wahl> {
        self.zeichen.iter().find(|g| g.id == id).map(wahl)
    }

    fn feld<'a>(&'a self, k: &Kontext<'a>) -> Option<Element<'a, Message>> {
        let o = k.seite?;
        let (zi, ki) = gezeigte_stelle(o)?;
        let u = eintrag(o, zi, ki)?;
        let id = u.get("zeichen").and_then(Value::as_str).unwrap_or("");
        // Eine gespeicherte id, die nicht im Glossar steht, bleibt roh stehen (nie leer).
        let gewaehlt = (!id.is_empty()).then(|| {
            self.wahl_von(id).unwrap_or_else(|| Wahl {
                id: id.to_owned(),
                anzeige: id.to_owned(),
            })
        });
        let tipp = self.zeichen.iter().find(|g| g.id == id).map_or_else(
            || GLOSSAR_INFO_LEER.t().to_owned(),
            Glossarzeichen::info_text,
        );
        let mut c = Column::new().spacing(6).width(Length::Fill);
        c = c.push(
            Row::new()
                .spacing(6)
                .align_y(Alignment::Center)
                .push(
                    text(tr!("Glossarzeichen", "Glossary character"))
                        .size(12)
                        .font(stil::SANS_HALBFETT)
                        .color(stil::GEDAEMPFT),
                )
                .push(info(tipp)),
        );
        c = c.push(
            combo_box(&self.optionen, SUCHEN.t(), gewaehlt.as_ref(), |w: Wahl| {
                Message::Zusatz(ZusatzNachricht::Zeichenkatalog(Nachricht::ZeichenGewaehlt(
                    w.id,
                )))
            })
            .size(13)
            .padding([5, 8])
            .width(Length::Fill),
        );
        if !id.is_empty() {
            c = c.push(
                Row::new()
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .push(text(id).size(13).font(stil::MONO).width(Length::Fill))
                    .push(
                        button(text(tr!("entfernen", "remove")).size(12))
                            .padding([3, 8])
                            .style(stil::knopf)
                            .on_press(Message::Zusatz(ZusatzNachricht::Zeichenkatalog(
                                Nachricht::ZeichenEntfernen,
                            ))),
                    ),
            );
        }
        if let Some(f) = &self.fehler {
            c = c.push(
                Row::new()
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .push(
                        text(trf!("Glossar nicht gelesen: {f}", "Glossary not read: {f}"))
                            .size(12)
                            .color(stil::FEHLER_TEXT)
                            .width(Length::Fill),
                    )
                    .push(
                        button(text(tr!("Erneut versuchen", "Try again")).size(12))
                            .padding([3, 8])
                            .style(stil::knopf)
                            .on_press(Message::Zusatz(ZusatzNachricht::Zeichenkatalog(
                                Nachricht::GlossarNeuLaden,
                            ))),
                    ),
            );
        }
        Some(c.into())
    }
}

fn wahl(g: &Glossarzeichen) -> Wahl {
    Wahl {
        id: g.id.clone(),
        anzeige: if g.bedeutung.is_empty() {
            g.id.clone()
        } else {
            format!("{} · {}", g.id, g.bedeutung)
        },
    }
}

impl Zusatz for Zeichenkatalog {
    fn id(&self) -> ZusatzId {
        ZusatzId::Zeichenkatalog
    }

    fn name(&self) -> &'static str {
        tr!("Zeichenkatalog", "Character catalogue")
    }

    fn felder(&self) -> &'static [Feld] {
        &[
            Feld {
                ebene: FeldEbene::Stelle,
                name: "zeichen",
            },
            Feld {
                ebene: FeldEbene::Stelle,
                name: "kurzschrift",
            },
        ]
    }

    fn start(&mut self, k: &Kontext<'_>, frist: Duration) -> Task<Message> {
        self.ziel = Some((k.projekt.glossar(), frist));
        self.laden()
    }

    fn inspektor_abschnitt<'a>(
        &'a self,
        reiter: InspektorReiter,
        k: &Kontext<'a>,
    ) -> Option<Element<'a, Message>> {
        match reiter {
            InspektorReiter::Unsicher => self.feld(k),
            InspektorReiter::Nachschlagen => Some(gruppen_verwalten()),
            _ => None,
        }
    }

    fn nachschlagen(
        &self,
        _k: &Kontext<'_>,
        _q: &NachschlagQuelle<'_>,
    ) -> Vec<(Ebene, Vec<Nachschlag>)> {
        let liste = Value::Array(self.zeichen.iter().map(|g| g.roh.clone()).collect());
        vec![(Ebene::Projekt, glossar_als_nachschlag(&liste))]
    }

    fn update(&mut self, n: ZusatzNachricht, k: &mut KontextMut<'_>) -> Task<Message> {
        let ZusatzNachricht::Zeichenkatalog(n) = n else {
            return Task::none();
        };
        match n {
            Nachricht::GlossarGeladen(r) => {
                match r {
                    Ok(liste) => {
                        self.optionen =
                            combo_box::State::new(liste.iter().map(wahl).collect::<Vec<_>>());
                        self.zeichen = liste;
                        self.fehler = None;
                    }
                    Err(e) => self.fehler = Some(e),
                }
                Task::none()
            }
            Nachricht::GlossarNeuLaden => self.laden(),
            Nachricht::ZeichenEntfernen => self.zeichen_setzen(k, String::new()),
            Nachricht::ZeichenGewaehlt(id) => {
                let id = id.trim().to_owned();
                // Nur eine ausdrücklich gewählte Glossar-id ändert etwas.
                if id.is_empty() || !self.zeichen.iter().any(|g| g.id == id) {
                    return Task::none();
                }
                self.zeichen_setzen(k, id)
            }
        }
    }
}

impl Zeichenkatalog {
    /// Setzt `zeichen` der gezeigten Stelle (leer: `null`), ein Rückgängig-Schritt. Auch
    /// für Kurzschrift-Stellen (R80): ein Mensch wählt das Zeichen, es ist keine Lesung.
    fn zeichen_setzen(&mut self, k: &mut KontextMut<'_>, id: String) -> Task<Message> {
        if !k.workspace.mit_seite() {
            return Task::none();
        }
        let Some((zi, ki)) = k.seite().and_then(gezeigte_stelle) else {
            return Task::none();
        };
        let Some(u) = k.seite().and_then(|o| eintrag(o, zi, ki)) else {
            return Task::none();
        };
        let neu = if id.is_empty() {
            Value::Null
        } else {
            Value::String(id)
        };
        if u.get("zeichen").unwrap_or(&Value::Null) == &neu {
            return Task::none();
        }
        let n = k
            .seite()
            .map(|o| crate::editor::zeilen_nummer(&o.seite, zi))
            .unwrap_or_default();
        k.seite_aendern_als(
            &trf!(
                "Glossarzeichen in Zeile {n}",
                "Glossary character in line {n}"
            ),
            |s| {
                if let Some(u) = s
                    .zeile_mut(zi)
                    .and_then(|z| z.get_mut("unsicher"))
                    .and_then(Value::as_array_mut)
                    .and_then(|l| l.get_mut(ki))
                    .and_then(Value::as_object_mut)
                {
                    u.insert("zeichen".into(), neu);
                }
            },
        );
        Task::none()
    }
}
