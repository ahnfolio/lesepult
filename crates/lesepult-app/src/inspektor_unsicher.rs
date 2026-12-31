//! Inspektor, Reiter „Unsicher · n“ (Task 27; Stellenbox wie `stelleHTML`,
//! pruefen.html:1001-1025): das Wort der gewählten Stelle groß in `MONO`, die Lesarten als
//! Chips (die erste ist der Vorschlag), „Andere Lesung“ mit „Übernehmen“ (ohne Eingabe die
//! erste Lesart), „Unsicher lassen“ (= Prüfer unsicher), Menü „⋯“ mit „falsch gelesen“ und
//! „ich bin mir doch sicher“, aufklappbar „Details“ mit den Lesarten (durch `|`); darunter
//! die Abschnitte der Zusätze und die Karte „n unsichere Stellen … · Nächste →“.
//!
//! **Kurzschrift liest nur ein Mensch:** Für eine Kurzschrift-Stelle (`ist_kurz_u`) zeigt
//! der Reiter nur `∿` – weder ihren Text noch ihre Lesarten –, und Lesart oder eigene Lesung
//! setzen dort nichts ein (das Lesen geht über den Zusatz Bildausschnitte).
//!
//! Die Stelle ist der Index in `unsicher` der Zeile (wie `OffeneSeite::stelle`); der Kern
//! prüft beim Auflösen, ob die `k`-te Klammer im Text genau diese Stelle ist, sonst ändert
//! sich nichts (keine Zuordnung über Listenpositionen ohne diese Prüfung).

use iced::widget::{Column, Row, button, container, row, text, text_input};
use iced::{Alignment, Element, Length, Task};
use lesepult_kern::aufbereiten::besitzer::Hausname;
use lesepult_kern::aufbereiten::namenshilfe::Haushilfe;
use lesepult_kern::kurzschrift::ist_kurz_u;
use lesepult_kern::seite::Seite;
use lesepult_kern::unsicher::{
    falsch_umschalten, pruefer_umschalten, pruefer_unsicher, stelle_aufloesen,
    stelle_mit_hausgeschichte,
};
use serde_json::{Map, Value};

use crate::app::{App, Message};
use crate::aufbereiten::haus;
use crate::editor::zeilen_nummer;
use crate::inspektor::{
    Hausnamenwahl, InspektorNachricht as N, InspektorReiter, Puffer, abschnitte, gewaehlte_zeile,
    karte, klappe, spalte,
};
use crate::projekt::ProjektTab;
use crate::pruefen::OffeneSeite;
use crate::spiegelseite::bearbeiten::LESART_NICHT;
use gestalt::{hinweis, stil};

/// Tooltip des Vorschlags (erste Lesart).
pub const VORSCHLAG_TIPP: sprache::Wort =
    sprache::Wort::neu("Vorschlag übernehmen", "Apply suggestion");
/// Tooltip der übrigen Lesarten.
pub const LESART_TIPP: sprache::Wort =
    sprache::Wort::neu("Diese Lesung übernehmen", "Apply this reading");
/// Tooltip von „Übernehmen“.
pub const UEBERNEHMEN_TIPP: sprache::Wort = sprache::Wort::neu(
    "Die eingetippte Lesung übernehmen; ohne Eingabe die erste Lesart (Enter im Feld)",
    "Apply the typed reading; without input, the first reading (Enter in the field)",
);
/// Tooltip von „Unsicher lassen“.
pub const LASSEN_TIPP: sprache::Wort = sprache::Wort::neu(
    "Die Stelle bleibt unsicher und wird als „Prüfer unsicher“ gekennzeichnet – danach geht es zur nächsten Stelle",
    "The passage stays unclear and is marked “reviewer unsure” – then it goes to the next passage",
);
/// Tooltip von „⋯“.
pub const MENUE_TIPP: sprache::Wort = sprache::Wort::neu(
    "Weitere Kennzeichen der Stelle",
    "More marks for this passage",
);
/// Tooltip von „falsch gelesen“.
pub const FALSCH_TIPP: sprache::Wort = sprache::Wort::neu(
    "Die Lesung der Stelle ist falsch – danach mit ⇧+Ziehen im Foto das Zeichen einrahmen, damit die App daraus lernt",
    "The reading of the passage is wrong – then frame the character in the photo with ⇧+drag so that the app learns from it",
);
/// Tooltip von „ich bin mir doch sicher“ / „ich bin mir auch unsicher“.
pub const PRUEFER_TIPP: sprache::Wort = sprache::Wort::neu(
    "Kennzeichnet, ob auch ihr euch hier unsicher seid",
    "Marks whether you are unsure here too",
);
/// Tooltip der Lesarten in den Details.
pub const LESARTEN_TIPP: sprache::Wort = sprache::Wort::neu(
    "Lesarten durch | getrennt; die erste ist der Vorschlag",
    "Readings separated by |; the first is the suggestion",
);
/// Tooltip einer Kurzschrift-Stelle.
pub const KURZ_TIPP: sprache::Wort = sprache::Wort::neu(
    "Kurzschrift – liest nur ein Mensch; Lesung und Rahmen im Reiter des Zusatzes Bildausschnitte",
    "Shorthand – only a person reads it; reading and frame are in the tab of the “Bildausschnitte” add-on",
);
/// Meldung, wenn weder eingetippt noch eine Lesart da ist.
pub const ERST_LESUNG: sprache::Wort =
    sprache::Wort::neu("Erst eine Lesung eintippen.", "Type a reading first.");

/// Unter den Namen aus der Hausgeschichte.
pub const HAUSNAMEN_TEXT: sprache::Wort = sprache::Wort::neu(
    "Aus der Hausgeschichte. Entscheide nach dem Foto. Die Stelle behält den Vermerk „mit Hilfe der Hausgeschichte gelesen“.",
    "From Hausgeschichte. Decide by the photo. The passage keeps the note “read with the help of Hausgeschichte”.",
);

/// Alle Tooltips des Reiters (keiner steht dauerhaft da).
pub const TIPPS: &[sprache::Wort] = &[
    VORSCHLAG_TIPP,
    LESART_TIPP,
    UEBERNEHMEN_TIPP,
    LASSEN_TIPP,
    MENUE_TIPP,
    FALSCH_TIPP,
    PRUEFER_TIPP,
    LESARTEN_TIPP,
    KURZ_TIPP,
    crate::inspektor::NAECHSTE_TIPP,
];

fn eintraege(s: &Seite, zi: usize) -> &[Value] {
    s.zeile(zi)
        .and_then(|z| z.get("unsicher"))
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// Die Stelle, die der Reiter zeigt: die gewählte, sonst die erste ohne Kurzschrift, sonst
/// die erste. (Zeile, Index in `unsicher`.)
pub fn gezeigte_stelle(o: &OffeneSeite) -> Option<(usize, usize)> {
    let zi = gewaehlte_zeile(o)?;
    let l = eintraege(&o.seite, zi);
    let ist = |k: usize| l.get(k).and_then(Value::as_object).is_some();
    if let Some(k) = o.stelle.filter(|&k| ist(k)) {
        return Some((zi, k));
    }
    let kurz = |k: usize| kurz_bei(&o.seite, zi, k);
    (0..l.len())
        .find(|&k| ist(k) && !kurz(k))
        .or_else(|| (0..l.len()).find(|&k| ist(k)))
        .map(|k| (zi, k))
}

/// Gehört Eintrag `k` der Zeile `zi` (im Zweifel) zu Kurzschrift? Wie
/// `kurzschrift::kurz_eintraege` (R94): auch ein Eintrag ohne Kurzschrift-Kennzeichen,
/// auf den eine Kurzschrift-Stelle zeigt. Dann keine Lesart, keine Lesung der Maschine.
pub(crate) fn kurz_bei(s: &Seite, zi: usize, k: usize) -> bool {
    s.zeile(zi).is_some_and(|z| {
        z.get("unsicher")
            .and_then(Value::as_array)
            .and_then(|l| l.get(k))
            .and_then(Value::as_object)
            .is_some_and(ist_kurz_u)
            || lesepult_kern::kurzschrift::ist_kurz_eintrag(z, k)
    })
}

pub(crate) fn eintrag(o: &OffeneSeite, zi: usize, k: usize) -> Option<&Map<String, Value>> {
    eintraege(&o.seite, zi).get(k)?.as_object()
}

fn lesarten(u: &Map<String, Value>) -> Vec<String> {
    u.get("lesarten")
        .and_then(Value::as_array)
        .map(|l| {
            l.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// Inneres einer Stelle `[?…]` ohne `⟨⟩` (das Wort, wie es dasteht).
fn wort(u: &Map<String, Value>) -> String {
    let s = u.get("stelle").and_then(Value::as_str).unwrap_or("");
    let i = s
        .strip_prefix("[?")
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(s);
    let i = i.replace(['⟨', '⟩'], "");
    if i.trim().is_empty() { "?".into() } else { i }
}

fn wahr(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => true,
    }
}

fn nachricht(n: N) -> Message {
    Message::Inspektor(n)
}

/// Inhalt des Reiters.
pub fn ansicht<'a>(tab: &'a ProjektTab, o: &'a OffeneSeite) -> Element<'a, Message> {
    let mut c = spalte();
    match gezeigte_stelle(o) {
        Some((zi, k)) => {
            let l = eintraege(&o.seite, zi);
            let mehrere = l.iter().filter(|u| u.is_object()).count() > 1;
            if mehrere {
                let mut wahl = Row::new().spacing(4);
                for (j, u) in l.iter().enumerate() {
                    if !u.is_object() {
                        continue;
                    }
                    let titel = if kurz_bei(&o.seite, zi, j) {
                        "∿".to_string()
                    } else {
                        (j + 1).to_string()
                    };
                    wahl = wahl.push(
                        button(text(titel).size(12).font(stil::SANS_HALBFETT))
                            .padding([2, 9])
                            .style(stil::chip(j == k))
                            .on_press(nachricht(N::StelleWaehlen(j))),
                    );
                }
                c = c.push(wahl.wrap());
            }
            if let Some(u) = eintrag(o, zi, k) {
                c = c.push(stellenbox(o, zi, k, u));
                if let Some(h) = haus::hilfe(tab, zi, k) {
                    c = c.push(hausnamen(o, zi, k, u, h));
                }
            }
        }
        None => {
            c = c.push(
                text(tr!(
                    "Keine unsicheren Stellen in dieser Zeile",
                    "No unclear passages in this line"
                ))
                .size(13)
                .style(stil::text2),
            );
        }
    }
    for a in abschnitte(tab, o, InspektorReiter::Unsicher) {
        c = c.push(a);
    }
    c.push(crate::ki_liste::knopf(tab))
        .push(karte(tab, o))
        .into()
}

/// Die Box der Stelle `k` der Zeile `zi`.
fn stellenbox<'a>(
    o: &'a OffeneSeite,
    zi: usize,
    k: usize,
    u: &'a Map<String, Value>,
) -> Element<'a, Message> {
    let z = &o.inspektor_zustand;
    let kurz = kurz_bei(&o.seite, zi, k);
    let pruefer = wahr(u.get("pruefer")) || u.get("maschine") == Some(&Value::Bool(false));
    let mut c = Column::new().spacing(10).width(Length::Fill);
    // Das Wort groß, hervorgehoben wie in der Abschrift (Maschine Bernstein, Prüfer violett).
    let gross: Element<'a, Message> = if kurz {
        hinweis(
            container(text("∿").size(26).font(stil::MONO).color(stil::VIOLETT))
                .padding([4, 12])
                .style(stil::unsicher_pruefer),
            KURZ_TIPP.t(),
        )
    } else {
        container(text(wort(u)).size(24).font(stil::MONO))
            .padding([4, 12])
            .style(if pruefer {
                stil::unsicher_pruefer
            } else {
                unsicher_maschine
            })
            .into()
    };
    let mut kopf = Row::new().spacing(8).align_y(Alignment::Center).push(gross);
    if wahr(u.get("falsch")) {
        kopf = kopf.push(
            text(tr!("falsch gelesen", "misread"))
                .size(12)
                .color(stil::ROT),
        );
    }
    c = c.push(kopf);
    if !kurz {
        let l = lesarten(u);
        if !l.is_empty() {
            let mut chips = Row::new().spacing(6);
            for (j, lesart) in l.into_iter().enumerate() {
                chips = chips.push(hinweis(
                    button(text(lesart).size(13).font(stil::MONO))
                        .padding([4, 10])
                        .style(stil::chip(j == 0))
                        .on_press(nachricht(N::LesartUebernehmen(j))),
                    if j == 0 {
                        VORSCHLAG_TIPP.t()
                    } else {
                        LESART_TIPP.t()
                    },
                ));
            }
            c = c.push(chips.wrap().vertical_spacing(6));
        }
        c = c.push(
            row![
                text_input(tr!("Andere Lesung", "Other reading"), &z.eigene)
                    .size(13)
                    .padding([5, 8])
                    .style(stil::feld)
                    .on_input(|s| nachricht(N::EigeneLesung(s)))
                    .on_submit(nachricht(N::EigeneUebernehmen)),
                hinweis(
                    button(text(tr!("Übernehmen", "Apply")).size(13))
                        .padding([5, 12])
                        .style(stil::knopf_primaer)
                        .on_press(nachricht(N::EigeneUebernehmen)),
                    UEBERNEHMEN_TIPP.t(),
                ),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
    }
    c = c.push(
        row![
            hinweis(
                button(text(tr!("Unsicher lassen", "Leave unclear")).size(13))
                    .padding([5, 12])
                    .style(stil::knopf)
                    .on_press(nachricht(N::UnsicherLassen)),
                LASSEN_TIPP.t(),
            ),
            hinweis(
                button(text("⋯").size(14))
                    .padding([4, 10])
                    .style(if z.menue {
                        stil::flach_aktiv
                    } else {
                        stil::flach
                    })
                    .on_press(nachricht(N::MenueUmschalten)),
                MENUE_TIPP.t(),
            ),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    );
    if z.menue {
        let falsch = wahr(u.get("falsch"));
        let mut m = Column::new().spacing(2).push(hinweis(
            button(
                text(if falsch {
                    tr!("nicht falsch", "not misread")
                } else {
                    tr!("falsch gelesen", "misread")
                })
                .size(13),
            )
            .padding([4, 8])
            .style(stil::flach)
            .on_press(nachricht(N::FalschUmschalten)),
            FALSCH_TIPP.t(),
        ));
        // Bei einer Stelle nur des Prüfers (`maschine: false`) gibt es den Knopf nicht
        // (pruefen.html:1022).
        if u.get("maschine") != Some(&Value::Bool(false)) {
            let titel = if wahr(u.get("pruefer")) {
                tr!("ich bin mir doch sicher", "I’m sure after all")
            } else {
                tr!("ich bin mir auch unsicher", "I’m unsure too")
            };
            m = m.push(hinweis(
                button(text(titel).size(13))
                    .padding([4, 8])
                    .style(stil::flach)
                    .on_press(nachricht(N::PrueferUmschalten)),
                PRUEFER_TIPP.t(),
            ));
        }
        c = c.push(container(m).padding(4).style(stil::menue));
    }
    if !kurz {
        c = c.push(klappe(
            tr!("Details", "Details"),
            z.details,
            N::DetailsUmschalten,
        ));
        if z.details {
            let jetzt = u.get("lesarten").cloned().unwrap_or(Value::Null);
            let wert = z.text(Puffer::Lesarten(zi, k), &jetzt, || lesarten(u).join(" | "));
            c = c.push(
                row![
                    text(tr!("Lesarten", "Readings"))
                        .size(13)
                        .style(stil::text2),
                    text_input("", &wert)
                        .size(13)
                        .padding([5, 8])
                        .style(stil::feld)
                        .on_input(|s| nachricht(N::LesartenFeld(s))),
                    gestalt::info(LESARTEN_TIPP.t()),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            );
        }
    }
    container(c).width(Length::Fill).into()
}

/// „In Haus 114 bekannt“: Namen aus der Hausgeschichte, nichts vorausgewählt.
fn hausnamen<'a>(
    o: &'a OffeneSeite,
    zi: usize,
    k: usize,
    u: &'a Map<String, Value>,
    h: Haushilfe,
) -> Element<'a, Message> {
    let stelle = u.get("stelle").and_then(Value::as_str).unwrap_or("");
    let gewaehlt = angekreuzt(o, zi, k, stelle);
    let namen = nach_namen(&h.namen);
    let ki = |feld: &str| u.get("ki_vorschlag")?.get(feld)?.as_str();
    let mut c = Column::new()
        .spacing(8)
        .width(Length::Fill)
        .push(gestalt::linie())
        .push(gestalt::halbfett(
            trf!("In Haus {} bekannt", "Known in house {}", h.haus),
            14,
        ));
    for (name, belege) in namen {
        let an = gewaehlt == Some(name.as_str());
        let mut text = belege.into_iter().fold(
            Column::new()
                .spacing(2)
                .push(gestalt::halbfett(name.clone(), 14)),
            |c, b| c.push(iced::widget::text(b).size(13).style(stil::text2)),
        );
        if ki("name") == Some(name.as_str()) {
            text = text
                .push(
                    gestalt::halbfett(tr!("KI schlägt vor", "AI suggests"), 13)
                        .color(stil::VIOLETT),
                )
                .push(ki("grund").map(|g| iced::widget::text(g).size(13)));
        }
        c = c.push(
            button(row![kreis(an), text].spacing(10).align_y(Alignment::Center))
                .width(Length::Fill)
                .padding([9, 12])
                .style(stil::karten_knopf(an))
                .on_press(nachricht(N::HausnameWaehlen(Hausnamenwahl {
                    zeile: zi,
                    k,
                    stelle: stelle.to_owned(),
                    name,
                }))),
        );
    }
    let knopf = button(text(tr!("Diesen Namen übernehmen", "Apply this name")).size(13))
        .padding([6, 12])
        .style(stil::knopf_primaer)
        .on_press_maybe(gewaehlt.map(|_| nachricht(N::HausnameUebernehmen)));
    c.push(knopf)
        .push(text(HAUSNAMEN_TEXT.t()).size(13).style(stil::text2))
        .into()
}

/// Je Name seine Belege: Derselbe Name aus mehreren Quellen ist eine Wahl.
pub(crate) fn nach_namen(alle: &[Hausname]) -> Vec<(String, Vec<String>)> {
    let mut namen: Vec<(String, Vec<String>)> = Vec::new();
    for n in alle {
        let i = namen
            .iter()
            .position(|(name, _)| *name == n.name)
            .unwrap_or_else(|| {
                namen.push((n.name.clone(), Vec::new()));
                namen.len() - 1
            });
        namen[i].1.extend(Some(beleg(n)).filter(|b| !b.is_empty()));
    }
    namen
}

/// „Brandkataster, 1801–1817“
fn beleg(n: &Hausname) -> String {
    let jahre = match (n.von, n.bis) {
        (Some(a), Some(b)) if a != b => format!("{a}–{b}"),
        (Some(a), _) | (None, Some(a)) => a.to_string(),
        (None, None) => String::new(),
    };
    [n.quelle.trim(), &jahre]
        .into_iter()
        .filter(|t| !t.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Der Name, der für genau diese Stelle angekreuzt ist.
fn angekreuzt<'a>(o: &'a OffeneSeite, zi: usize, k: usize, stelle: &str) -> Option<&'a str> {
    o.inspektor_zustand
        .hausname
        .as_ref()
        .filter(|w| w.zeile == zi && w.k == k && w.stelle == stelle)
        .map(|w| w.name.as_str())
}

/// Der Kreis vor einer Auswahl, von der nur eine gilt.
fn kreis<'a>(an: bool) -> Element<'a, Message> {
    let punkt =
        container(iced::widget::space().width(8).height(8)).style(move |_: &iced::Theme| {
            container::Style {
                background: an.then(|| stil::BLAU.into()),
                border: stil::rand(iced::Color::TRANSPARENT, 0.0, 4.0),
                ..Default::default()
            }
        });
    container(punkt)
        .padding(4)
        .style(move |_: &iced::Theme| container::Style {
            border: stil::rand(if an { stil::BLAU } else { stil::RAND }, 1.5, 8.0),
            ..Default::default()
        })
        .into()
}

/// Stelle der Maschine (Bernstein, wie in der Abschrift).
fn unsicher_maschine(_: &iced::Theme) -> container::Style {
    container::Style {
        background: Some(stil::BERNSTEIN_GRUND.into()),
        border: stil::rand(stil::BERNSTEIN_PUNKT, 1.0, 4.0),
        text_color: Some(stil::TINTE),
        ..Default::default()
    }
}

/// Welche Lesung übernommen wird.
enum Lesung {
    Lesart(usize),
    Eigene,
    /// Der angekreuzte Name aus der Hausgeschichte.
    Hausname,
}

impl App {
    pub(crate) fn unsicher_nachricht(&mut self, n: N) -> Task<Message> {
        match n {
            N::StelleWaehlen(k) => {
                if let Some(o) = self.navigierbar()
                    && let Some(zi) = gewaehlte_zeile(o)
                    && eintrag(o, zi, k).is_some()
                {
                    o.stelle = Some(k);
                    o.inspektor = InspektorReiter::Unsicher;
                    o.inspektor_zustand.eigene.clear();
                    o.inspektor_zustand.menue = false;
                }
            }
            N::EigeneLesung(s) => {
                if let Some(o) = self.navigierbar() {
                    o.inspektor_zustand.eigene = s;
                }
            }
            N::MenueUmschalten => {
                if let Some(o) = self.navigierbar() {
                    o.inspektor_zustand.menue = !o.inspektor_zustand.menue;
                }
            }
            N::DetailsUmschalten => {
                if let Some(o) = self.navigierbar() {
                    o.inspektor_zustand.details = !o.inspektor_zustand.details;
                }
            }
            N::LesartUebernehmen(j) => self.lesung_setzen(Lesung::Lesart(j)),
            N::HausnameWaehlen(w) => {
                if let Some(o) = self.navigierbar() {
                    o.inspektor_zustand.hausname = Some(w);
                }
            }
            N::HausnameUebernehmen => self.lesung_setzen(Lesung::Hausname),
            N::EigeneUebernehmen => self.lesung_setzen(Lesung::Eigene),
            N::UnsicherLassen => {
                let ging = self.stelle_aendern(
                    tr!("Unsicher gelassen", "Left as unclear"),
                    |s, zi, k, stelle| pruefer_unsicher(s, zi, stelle, Some(k), None) > 0,
                );
                if ging == Some(true) {
                    return self.navigieren(|o| o.stelle_springen(true));
                }
            }
            N::FalschUmschalten => {
                self.stelle_aendern(tr!("Falsch gelesen", "Misread"), |s, zi, k, _| {
                    falsch_umschalten(s, zi, k)
                });
            }
            N::PrueferUmschalten => {
                self.stelle_aendern(tr!("Prüfer unsicher", "Reviewer unsure"), |s, zi, k, _| {
                    pruefer_umschalten(s, zi, k)
                });
            }
            N::LesartenFeld(t) => self.lesarten_feld(t),
            _ => {}
        }
        Task::none()
    }

    /// Eine Änderung an der gezeigten Stelle (Zeile, Index, `stelle`-Text): erst
    /// übernehmen (siehe [`App::inspektor_bereit`]), dann `f` auf einer Kopie; nur ganz
    /// übernommen, ein Rückgängig-Schritt `titel`. `None`, wenn nichts geändert werden darf
    /// (die Meldung steht schon) oder es keine Stelle gibt; sonst, ob `f` gelang.
    fn stelle_aendern(
        &mut self,
        titel: &str,
        f: impl FnOnce(&mut Seite, usize, usize, &str) -> bool,
    ) -> Option<bool> {
        self.inspektor_bereit()?;
        let o = self.navigierbar()?;
        let (zi, k) = gezeigte_stelle(o)?;
        let stelle = eintrag(o, zi, k)
            .and_then(|u| u.get("stelle"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let mut probe = o.seite.clone();
        if !f(&mut probe, zi, k, &stelle) {
            return Some(false);
        }
        if probe != o.seite {
            o.schritt_abschliessen();
            o.aendern_als(titel, |s| *s = probe);
            o.schritt_abschliessen();
        }
        Some(true)
    }

    /// Lesart `j` bzw. die eigene Lesung (leer: die erste Lesart) für die gezeigte Stelle
    /// übernehmen (`unsicher::stelle_aufloesen`, Beleg in `aufgeloest`). Nie bei einer
    /// Kurzschrift-Stelle.
    fn lesung_setzen(&mut self, wahl: Lesung) {
        // F-C1: die Stelle, die der Reiter beim Klick zeigt …
        let gezeigt = self.navigierbar().and_then(|o| {
            let (zi, k) = gezeigte_stelle(o)?;
            let st = eintrag(o, zi, k)?.get("stelle")?.as_str()?.to_owned();
            Some((zi, k, st))
        });
        let Some((zi_vorher, _, gezeigt)) = gezeigt else {
            return;
        };
        // … dann erst die offene Zeile (Liste oder Spiegelseite) übernehmen und alles neu
        // lesen: das Übernehmen kann die Stellen verschieben oder eine zu Kurzschrift machen.
        if self.inspektor_bereit().is_none() {
            return;
        }
        let Some(o) = self.navigierbar() else {
            return;
        };
        let Some((zi, k)) = gezeigte_stelle(o) else {
            self.melden(LESART_NICHT.t(), false, None);
            return;
        };
        let Some(u) = eintrag(o, zi, k) else {
            return;
        };
        if kurz_bei(&o.seite, zi, k) {
            return; // Kurzschrift liest nur ein Mensch – über den Zusatz Bildausschnitte.
        }
        if zi != zi_vorher || u.get("stelle").and_then(Value::as_str) != Some(gezeigt.as_str()) {
            // Eine andere Stelle als die gezeigte: nichts setzen.
            self.melden(LESART_NICHT.t(), false, None);
            return;
        }
        let l = lesarten(u);
        let mit_haus = matches!(wahl, Lesung::Hausname);
        let lesung = match wahl {
            Lesung::Hausname => match angekreuzt(o, zi, k, &gezeigt) {
                Some(n) => Some(n.to_owned()),
                None => return,
            },
            Lesung::Lesart(j) => l.get(j).cloned(),
            Lesung::Eigene => {
                let e = o.inspektor_zustand.eigene.trim();
                if e.is_empty() {
                    l.first().cloned()
                } else {
                    Some(e.to_owned())
                }
            }
        };
        let Some(lesung) = lesung else {
            self.melden(ERST_LESUNG.t(), false, None);
            return;
        };
        let n = zeilen_nummer(&o.seite, zi);
        // Task 29: Stelle und Glossarzeichen vor dem Auflösen für den Dialog „Fundstellen“.
        let stelle = gezeigt;
        let zeichen = u.get("zeichen").and_then(Value::as_str).map(str::to_owned);
        let ging = self.stelle_aendern(
            tr!("Lesart übernommen", "Reading applied"),
            |s, zi, k, st| {
                st == stelle
                    && !kurz_bei(s, zi, k)
                    && if mit_haus {
                        stelle_mit_hausgeschichte(s, zi, k, &lesung)
                    } else {
                        stelle_aufloesen(s, zi, k, &lesung, "Prüfer")
                    }
            },
        );
        match ging {
            None => return,
            Some(false) => {
                self.melden(LESART_NICHT.t(), false, None);
                return;
            }
            Some(true) => {}
        }
        if let Some(o) = self.navigierbar() {
            o.stelle = None;
            o.inspektor_zustand.eigene.clear();
            o.inspektor_zustand.hausname = None;
        }
        self.melden(
            trf!(
                "„{lesung}“ in Zeile {n} übernommen",
                "“{lesung}” applied in line {n}"
            ),
            false,
            None,
        );
        // Ein Name aus der Hausgeschichte gilt nur für diese eine Stelle.
        if let Some(tab) = self.projekt().map(|t| t.id).filter(|_| !mit_haus) {
            self.gleiche_stelle_anbieten(tab, &stelle, zeichen.as_deref(), &lesung);
        }
    }

    /// „Details“ › Lesarten: durch `|` getrennt, leere fallen weg (wie
    /// pruefen.html:1581). Tippen bündelt sich zu einem Rückgängig-Schritt.
    fn lesarten_feld(&mut self, t: String) {
        if self.inspektor_bereit().is_none() {
            return;
        }
        let Some(o) = self.navigierbar() else {
            return;
        };
        let Some((zi, k)) = gezeigte_stelle(o) else {
            return;
        };
        if eintrag(o, zi, k).is_none() || kurz_bei(&o.seite, zi, k) {
            return;
        }
        let neu = Value::Array(
            t.split('|')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| Value::String(s.into()))
                .collect(),
        );
        let jetzt = eintrag(o, zi, k).and_then(|u| u.get("lesarten")).cloned();
        if jetzt.as_ref() == Some(&neu) {
            o.inspektor_zustand
                .puffer
                .insert(Puffer::Lesarten(zi, k), (t, neu));
            return;
        }
        let n = zeilen_nummer(&o.seite, zi);
        let wert = neu.clone();
        o.aendern_als(
            &trf!("Lesarten in Zeile {n}", "Readings in line {n}"),
            |s| {
                if let Some(u) = s
                    .zeile_mut(zi)
                    .and_then(|z| z.get_mut("unsicher"))
                    .and_then(Value::as_array_mut)
                    .and_then(|l| l.get_mut(k))
                    .and_then(Value::as_object_mut)
                {
                    u.insert("lesarten".into(), wert);
                }
            },
        );
        o.inspektor_zustand
            .puffer
            .insert(Puffer::Lesarten(zi, k), (t, neu));
    }
}
