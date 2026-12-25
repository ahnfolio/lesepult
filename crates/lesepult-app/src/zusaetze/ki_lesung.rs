//! Zusatz „KI-Lesung“: zeigt Lesungen an, die schon vorliegen (etwa aus Transkribus oder
//! einer Datei) und lässt die Begründung der Maschine bearbeiten.
//!
//! * Inspektor, Reiter „Unsicher“: Schildchen „Maschine“ / „Prüfer“ (aus `maschine` und
//!   `pruefer` der gezeigten Stelle) und die aufklappbare „Begründung der Maschine“
//!   (Feld `grund`, bearbeitbar).
//! * Inspektor, Reiter „Notiz“: die Fremdlesungen der Zeile (`fremdlesungen`); ihr
//!   Erklärtext steht nur als Tooltip.
//! * Werkzeug „Nächste Maschinen-Stelle“: wie „Nächste →“, aber nur über Stellen ohne
//!   `maschine: false`.
//!
//! **Kurzschrift liest nur ein Mensch.** Dieser Zusatz erfindet nie eine Lesung für
//! ⟨?⟩ und setzt nie selbst eine ein. Für eine Kurzschrift-Stelle zeigt er weder Lesung
//! noch Begründung (die kann eine Lesung verraten), nur dass es eine Kurzschrift-Stelle ist.
//!
//! Felder, die der Zusatz führt (sie bleiben auch erhalten, wenn er aus ist):
//! `unsicher[].maschine`, `unsicher[].grund`, `fremdlesungen`, `spalten`, `grundlinie`.

use gestalt::{hinweis, info, stil, symbole};
use iced::widget::{Column, Row, container, text, text_input};
use iced::{Alignment, Element, Length, Task};
use lesepult_kern::kurzschrift::ist_kurz_u;
use lesepult_kern::zusatz::ZusatzId;
use serde_json::{Map, Value};

use super::kontext::{Kontext, KontextMut};
use super::{Feld, FeldEbene, Werkzeug, Zusatz, ZusatzNachricht};
use crate::app::{Message, Workspace};
use crate::inspektor::{InspektorNachricht, InspektorReiter, gewaehlte_zeile, klappe_msg};
use crate::inspektor_unsicher::{eintrag, gezeigte_stelle, kurz_bei};

/// Tooltip der Fremdlesungen.
pub const FREMD_TIPP: &str = "Maschinelle Lesung des ganzen Zeilenbilds – nur ein Hinweis";
/// Tooltip des Schildchens „Maschine“.
pub const MASCHINE_TIPP: &str = "Die Maschine ist sich unsicher";
/// Tooltip des Schildchens „Prüfer“.
pub const PRUEFER_TIPP: &str = "Der Prüfer ist sich unsicher";
/// Tooltip der Begründung.
pub const GRUND_TIPP: &str =
    "Warum die Maschine sich unsicher war; die Begründung lässt sich hier ändern";
/// Tooltip des Werkzeugs.
pub const WERKZEUG_TIPP: &str = "Zur nächsten unsicheren Stelle, die von der Maschine stammt (Stellen nur des Prüfers werden übersprungen)";
/// Tooltip einer Kurzschrift-Stelle.
pub const KURZ_TIPP: &str =
    "Kurzschrift – liest nur ein Mensch; die App zeigt hier keine Maschinenlesung";

/// Alle Tooltips des Zusatzes (keiner steht dauerhaft da).
pub const TIPPS: &[&str] = &[
    FREMD_TIPP,
    MASCHINE_TIPP,
    PRUEFER_TIPP,
    GRUND_TIPP,
    WERKZEUG_TIPP,
    KURZ_TIPP,
];

/// Nachrichten des Zusatzes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Nachricht {
    /// Eingabe im Feld „Begründung der Maschine“ der gezeigten Stelle.
    GrundGeaendert(String),
    /// „Begründung der Maschine“ auf- und zuklappen.
    GrundUmschalten,
    /// Werkzeug „Nächste Maschinen-Stelle“.
    NaechsteMaschine,
}

/// KI-Lesung.
#[derive(Debug, Default)]
pub struct KiLesung {
    /// „Begründung der Maschine“ ist aufgeklappt.
    grund_offen: bool,
}

/// Die Schildchen einer Stelle: „Maschine“, außer die Stelle stammt nur vom Prüfer
/// (`maschine: false`), und „Prüfer“, wenn auch der Prüfer unsicher ist.
pub fn schildchen(u: &Map<String, Value>) -> Vec<&'static str> {
    let mut s = Vec::new();
    if u.get("maschine") != Some(&Value::Bool(false)) {
        s.push("Maschine");
    }
    if wahr(u.get("pruefer")) {
        s.push("Prüfer");
    }
    s
}

fn wahr(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => true,
    }
}

fn schild<'a>(titel: &'static str) -> Element<'a, Message> {
    let (grund, schrift, tipp) = if titel == "Prüfer" {
        (stil::VIOLETT_GRUND, stil::VIOLETT, PRUEFER_TIPP)
    } else {
        (stil::BERNSTEIN_GRUND, stil::BERNSTEIN, MASCHINE_TIPP)
    };
    hinweis(
        container(
            text(titel)
                .size(12)
                .font(stil::SANS_HALBFETT)
                .color(schrift),
        )
        .padding([2, 8])
        .style(move |_: &iced::Theme| container::Style {
            background: Some(grund.into()),
            border: stil::rand(schrift, 1.0, 10.0),
            ..Default::default()
        }),
        tipp,
    )
}

impl KiLesung {
    fn unsicher<'a>(&'a self, k: &Kontext<'a>) -> Option<Element<'a, Message>> {
        let o = k.seite?;
        let (zi, ki) = gezeigte_stelle(o)?;
        let u = eintrag(o, zi, ki)?;
        if ist_kurz_u(u) || kurz_bei(&o.seite, zi, ki) {
            // Nur der Hinweis, nie Lesung oder Begründung.
            return Some(hinweis(
                text("Kurzschrift-Stelle").size(13).color(stil::GEDAEMPFT),
                KURZ_TIPP,
            ));
        }
        let mut reihe = Row::new().spacing(6).align_y(Alignment::Center);
        for s in schildchen(u) {
            reihe = reihe.push(schild(s));
        }
        let mut c = Column::new().spacing(8).width(Length::Fill).push(reihe);
        if u.get("maschine") != Some(&Value::Bool(false)) {
            c = c.push(klappe_msg(
                "Begründung der Maschine",
                self.grund_offen,
                Message::Zusatz(ZusatzNachricht::KiLesung(Nachricht::GrundUmschalten)),
            ));
            if self.grund_offen {
                let grund = u.get("grund").and_then(Value::as_str).unwrap_or("");
                c = c.push(
                    Row::new()
                        .spacing(8)
                        .align_y(Alignment::Center)
                        .push(
                            text_input("", grund)
                                .size(13)
                                .padding([5, 8])
                                .style(stil::feld)
                                .on_input(|s| {
                                    Message::Zusatz(ZusatzNachricht::KiLesung(
                                        Nachricht::GrundGeaendert(s),
                                    ))
                                }),
                        )
                        .push(info(GRUND_TIPP)),
                );
            }
        }
        Some(c.into())
    }

    fn fremdlesungen<'a>(&'a self, k: &Kontext<'a>) -> Option<Element<'a, Message>> {
        let o = k.seite?;
        let zi = gewaehlte_zeile(o)?;
        let z = o.seite.zeile(zi)?;
        // R93: auf einer Zeile mit Kurzschrift (`⟨…⟩`, `⟨?⟩` oder einer Kurzschrift-Stelle
        // `[?…]`) läse die Fremdlesung das Wortbild mit – sie bleibt verborgen.
        if !lesepult_kern::kurzschrift::kurz_stellen(z).is_empty()
            || crate::editor::mit_kurzschrift(z)
        {
            return None;
        }
        let liste = z
            .get("fremdlesungen")?
            .as_array()?
            .iter()
            .filter_map(Value::as_object)
            .collect::<Vec<_>>();
        if liste.is_empty() {
            return None;
        }
        let mut c = Column::new().spacing(6).width(Length::Fill).push(
            Row::new()
                .spacing(6)
                .align_y(Alignment::Center)
                .push(
                    text("Fremdlesung")
                        .size(12)
                        .font(stil::SANS_HALBFETT)
                        .color(stil::GEDAEMPFT),
                )
                .push(info(FREMD_TIPP)),
        );
        for f in liste {
            let feld = |s: &str| f.get(s).and_then(Value::as_str).unwrap_or("").to_owned();
            c = c.push(
                container(
                    Column::new()
                        .spacing(2)
                        .push(text(feld("quelle")).size(12).color(stil::GEDAEMPFT))
                        .push(text(feld("text")).size(13).font(stil::MONO)),
                )
                .padding([6, 10])
                .width(Length::Fill)
                .style(stil::karte),
            );
        }
        Some(c.into())
    }
}

impl Zusatz for KiLesung {
    fn id(&self) -> ZusatzId {
        ZusatzId::KiLesung
    }

    fn name(&self) -> &'static str {
        "KI-Lesung"
    }

    fn felder(&self) -> &'static [Feld] {
        &[
            Feld {
                ebene: FeldEbene::Stelle,
                name: "maschine",
            },
            Feld {
                ebene: FeldEbene::Stelle,
                name: "grund",
            },
            Feld {
                ebene: FeldEbene::Zeile,
                name: "fremdlesungen",
            },
            Feld {
                ebene: FeldEbene::Zeile,
                name: "spalten",
            },
            Feld {
                ebene: FeldEbene::Zeile,
                name: "grundlinie",
            },
        ]
    }

    fn werkzeuge(&self, _k: &Kontext<'_>) -> Vec<Werkzeug> {
        vec![Werkzeug {
            pfad: symbole::NAECHSTE_STELLE,
            name: "Nächste Maschinen-Stelle",
            hinweis: WERKZEUG_TIPP,
            workspaces: &[Workspace::Abschreiben, Workspace::Pruefen],
            nachricht: Some(Message::Zusatz(ZusatzNachricht::KiLesung(
                Nachricht::NaechsteMaschine,
            ))),
        }]
    }

    fn inspektor_abschnitt<'a>(
        &'a self,
        reiter: InspektorReiter,
        k: &Kontext<'a>,
    ) -> Option<Element<'a, Message>> {
        match reiter {
            InspektorReiter::Unsicher => self.unsicher(k),
            InspektorReiter::Notiz => self.fremdlesungen(k),
            _ => None,
        }
    }

    fn update(&mut self, n: ZusatzNachricht, k: &mut KontextMut<'_>) -> Task<Message> {
        let ZusatzNachricht::KiLesung(n) = n else {
            return Task::none();
        };
        match n {
            Nachricht::GrundUmschalten => self.grund_offen = !self.grund_offen,
            Nachricht::NaechsteMaschine => {
                // Die Wahl liegt bei der App (wie „Nächste →“ des Inspektors).
                return Task::done(Message::Inspektor(InspektorNachricht::NaechsteMaschine));
            }
            Nachricht::GrundGeaendert(t) => {
                if k.workspace == Workspace::Seiten {
                    return Task::none();
                }
                let Some((zi, ki)) = k.seite().and_then(gezeigte_stelle) else {
                    return Task::none();
                };
                let Some(u) = k.seite().and_then(|o| eintrag(o, zi, ki)) else {
                    return Task::none();
                };
                if ist_kurz_u(u) || k.seite().is_some_and(|o| kurz_bei(&o.seite, zi, ki)) {
                    return Task::none(); // Kurzschrift: kein Grund, der eine Lesung verrät.
                }
                let neu = if t.is_empty() {
                    Value::Null
                } else {
                    Value::String(t)
                };
                if u.get("grund") == Some(&neu) || (u.get("grund").is_none() && neu.is_null()) {
                    return Task::none();
                }
                let n = k
                    .seite()
                    .map(|o| crate::editor::zeilen_nummer(&o.seite, zi))
                    .unwrap_or_default();
                k.seite_aendern_als(&format!("Begründung in Zeile {n}"), |s| {
                    if let Some(u) = s
                        .zeile_mut(zi)
                        .and_then(|z| z.get_mut("unsicher"))
                        .and_then(Value::as_array_mut)
                        .and_then(|l| l.get_mut(ki))
                        .and_then(Value::as_object_mut)
                    {
                        u.insert("grund".into(), neu);
                    }
                });
            }
        }
        Task::none()
    }
}
