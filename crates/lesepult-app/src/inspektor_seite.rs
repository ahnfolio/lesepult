//! Inspektor, Reiter „Seite“ (Task 27; ohne gewählte Zeile, wie `seitenApparat`,
//! pruefen.html:1680-1716): Überschrift (`seite_kopf`), Seitentyp (`seitentyp`),
//! Spaltenanfänge als Text („0.40, 0.63“ → `tabstopps`), Fragen; darunter die Abschnitte der
//! Zusätze (Einträge: Summen).

use iced::widget::{Column, button, row, text, text_input};
use iced::{Alignment, Element, Task};
use lesepult_kern::fundort::{Fundort, link_pruefen};
use lesepult_kern::ort::Muster;
use serde_json::Value;

use crate::app::{App, Message};
use crate::inspektor::{
    InspektorNachricht as N, InspektorReiter, Puffer, abschnitte, klappe, spalte, ueberschrift,
};
use crate::ohne_foto::{Angabe, FOTO_ERGAENZEN, OhneFotoNachricht};
use crate::projekt::ProjektTab;
use crate::pruefen::OffeneSeite;
use gestalt::{hinweis, info, stil};

/// Ein Textfeld der Seite.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeitenFeld {
    /// „Überschrift“ (`seite_kopf`).
    Ueberschrift,
    /// „Seitentyp“ (`seitentyp`).
    Seitentyp,
}

impl SeitenFeld {
    /// Schlüssel in der Seite.
    pub fn schluessel(self) -> &'static str {
        match self {
            SeitenFeld::Ueberschrift => "seite_kopf",
            SeitenFeld::Seitentyp => "seitentyp",
        }
    }

    fn titel(self) -> &'static str {
        match self {
            SeitenFeld::Ueberschrift => tr!("Überschrift", "Heading"),
            SeitenFeld::Seitentyp => tr!("Seitentyp", "Page type"),
        }
    }
}

/// Tooltip der Spaltenanfänge.
pub const STOPPS_TIPP: sprache::Wort = sprache::Wort::neu(
    "Der 1. Tabulator einer Zeile springt an den 1. Spaltenanfang, der 2. an den 2. … Alt + Klick ins Foto setzt oder verschiebt einen Spaltenanfang, Alt + Klick genau auf eine Linie entfernt ihn.",
    "The 1st tab of a line jumps to the 1st column start, the 2nd to the 2nd … Alt + click in the photo sets or moves a column start, Alt + click exactly on a line removes it.",
);
/// Tooltip des Seitentyps.
pub const SEITENTYP_TIPP: sprache::Wort = sprache::Wort::neu(
    "Art der Seite, wie das Projekt seine Seiten einteilt",
    "Kind of page, as the project classifies its pages",
);

/// Alle Tooltips des Reiters.
pub const TIPPS: &[sprache::Wort] = &[STOPPS_TIPP, SEITENTYP_TIPP];

/// Eine Zahl am Anfang von `s` wie JavaScript `parseFloat` (Leerraum vorn zählt nicht,
/// danach die längste Zahl: Ziffern, Vorzeichen, Punkt, Exponent); `None` ohne Zahl.
pub fn zahl_js(s: &str) -> Option<f64> {
    let s = s.trim_start();
    let ende = s
        .char_indices()
        .find(|(_, c)| !matches!(c, '0'..='9' | '+' | '-' | '.' | 'e' | 'E'))
        .map_or(s.len(), |(i, _)| i);
    (1..=ende)
        .rev()
        .find_map(|n| s[..n].parse::<f64>().ok().filter(|v| v.is_finite()))
}

/// Spaltenanfänge aus dem Text wie `#stoppsFeld` (pruefen.html:1711-1715): getrennt durch
/// Leerraum, Komma oder Semikolon, `parseFloat`, nur Werte zwischen 0 und 1, sortiert.
pub fn stopps_aus_text(s: &str) -> Vec<f64> {
    let mut st: Vec<f64> = s
        .split(|c: char| c == ',' || c == ';' || c.is_whitespace())
        .filter(|t| !t.is_empty())
        .filter_map(zahl_js)
        .filter(|x| *x > 0.0 && *x < 1.0)
        .collect();
    st.sort_by(f64::total_cmp);
    st
}

fn nachricht(n: N) -> Message {
    Message::Inspektor(n)
}

fn stopps_text(v: &Value) -> String {
    v.as_array()
        .map(|l| {
            l.iter()
                .map(|x| match x {
                    Value::Number(n) => n.to_string(),
                    x => x.to_string(),
                })
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default()
}

/// Inhalt des Reiters.
pub fn ansicht<'a>(tab: &'a ProjektTab, o: &'a OffeneSeite) -> Element<'a, Message> {
    let d = o.seite.doc();
    let mut c = spalte();
    for f in [SeitenFeld::Ueberschrift, SeitenFeld::Seitentyp] {
        let wert = d.get(f.schluessel()).and_then(Value::as_str).unwrap_or("");
        let mut kopf = row![ueberschrift(f.titel())]
            .spacing(6)
            .align_y(Alignment::Center);
        if f == SeitenFeld::Seitentyp {
            kopf = kopf.push(info(SEITENTYP_TIPP.t()));
        }
        c = c.push(
            Column::new().spacing(4).push(kopf).push(
                text_input("", wert)
                    .size(13)
                    .padding([5, 8])
                    .style(stil::feld)
                    .on_input(move |s| nachricht(N::SeitenFeld(f, s))),
            ),
        );
    }
    c = c.push(quelle(tab, o));
    let jetzt = d.get("tabstopps").cloned().unwrap_or(Value::Null);
    let wert = o
        .inspektor_zustand
        .text(Puffer::Stopps, &jetzt, || stopps_text(&jetzt));
    c = c.push(
        Column::new()
            .spacing(4)
            .push(
                row![
                    ueberschrift(tr!("Spaltenanfänge", "Column starts")),
                    info(STOPPS_TIPP.t())
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .push(
                text_input("0.40, 0.63", &wert)
                    .size(13)
                    .padding([5, 8])
                    .style(stil::feld)
                    .on_input(|s| nachricht(N::StoppsGeaendert(s))),
            ),
    );
    let fragen: Vec<&str> = d
        .get("fragen")
        .and_then(Value::as_array)
        .map(|l| l.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let mut f = Column::new()
        .spacing(4)
        .push(ueberschrift(tr!("Fragen", "Questions")));
    if fragen.is_empty() {
        f = f.push(
            text(tr!("Keine offenen Fragen", "No open questions"))
                .size(13)
                .style(stil::text2),
        );
    }
    for (i, frage) in fragen.into_iter().enumerate() {
        f = f.push(text(format!("{}. {frage}", i + 1)).size(13));
    }
    c = c.push(f);
    // Task 32: „Schreiber dieser Seite“.
    c = c.push(crate::nachschlagen::schreiber_abschnitt(tab, o));
    for a in abschnitte(tab, o, InspektorReiter::Seite) {
        c = c.push(a);
    }
    c.into()
}

/// Woher das Bild ist. Auf Seiten mit Foto zugeklappt, solange nichts dasteht.
fn quelle<'a>(tab: &'a ProjektTab, o: &'a OffeneSeite) -> Element<'a, Message> {
    let mut f = Fundort::von(&o.seite);
    let offen = o.ohne_foto() || !f.ist_leer();
    let auf = offen || o.inspektor_zustand.quelle;
    let mut c = Column::new().spacing(6).push(if offen {
        ueberschrift(tr!("Quelle", "Source"))
    } else {
        klappe(
            tr!("Quelle angeben", "Add source"),
            auf,
            N::QuelleUmschalten,
        )
    });
    if auf {
        for a in [Angabe::Archiv, Angabe::Signatur, Angabe::Link] {
            let wert = std::mem::take(a.quelle(&mut f));
            let ungueltig = a == Angabe::Link && !wert.is_empty();
            let ungueltig = ungueltig.then(|| link_pruefen(&wert).err()).flatten();
            c = c.push(
                Column::new()
                    .spacing(2)
                    .push(text(a.titel()).size(12).style(stil::text2))
                    .push(
                        text_input("", &wert)
                            .size(13)
                            .padding([5, 8])
                            .style(stil::feld)
                            .on_input(move |s| nachricht(N::Quelle(a, s))),
                    )
                    .push(ungueltig.map(|e| text(e).size(12).color(stil::ROT))),
            );
        }
    }
    if o.ohne_foto() && tab.projekt.muster == Muster::Frei {
        c = c.push(hinweis(
            button(text(FOTO_ERGAENZEN.t()).size(13))
                .padding([6, 12])
                .style(stil::knopf)
                .on_press(Message::OhneFoto(OhneFotoNachricht::FotoWaehlen)),
            tr!(
                "Kopiert eine Bilddatei in den Fotoordner und zeigt sie neben dem Text; der Text bleibt",
                "Copies an image file into the photo folder and shows it next to the text; the text stays"
            ),
        ));
    }
    c.into()
}

impl App {
    pub(crate) fn seite_nachricht(&mut self, n: N) -> Task<Message> {
        if self.inspektor_bereit().is_none() {
            return Task::none();
        }
        let Some(o) = self.navigierbar() else {
            return Task::none();
        };
        match n {
            // Wie `data-sk` (pruefen.html:1710): leer wird `null`.
            N::SeitenFeld(f, t) => {
                let neu = if t.is_empty() {
                    Value::Null
                } else {
                    Value::String(t)
                };
                let jetzt = o.seite.doc().get(f.schluessel());
                if jetzt == Some(&neu) || (jetzt.is_none() && neu.is_null()) {
                    return Task::none();
                }
                o.aendern_als(f.titel(), |s| {
                    s.doc_mut().insert(f.schluessel().into(), neu);
                });
            }
            N::QuelleUmschalten => o.inspektor_zustand.quelle = !o.inspektor_zustand.quelle,
            N::Quelle(a, wert) => {
                let mut f = Fundort::von(&o.seite);
                if *a.quelle(&mut f) == wert {
                    return Task::none();
                }
                *a.quelle(&mut f) = wert;
                // Leer getippt klappt das Feld nicht unter der Hand zu.
                o.inspektor_zustand.quelle = true;
                o.aendern_als(tr!("Quelle", "Source"), |s| f.setzen(s));
            }
            // Wie `#stoppsFeld`: leer entfernt das Feld (`shift_remove`).
            N::StoppsGeaendert(t) => {
                let st = stopps_aus_text(&t);
                let neu = if st.is_empty() {
                    Value::Null
                } else {
                    Value::Array(st.into_iter().map(Value::from).collect())
                };
                let jetzt = o
                    .seite
                    .doc()
                    .get("tabstopps")
                    .cloned()
                    .unwrap_or(Value::Null);
                if jetzt != neu {
                    let wert = neu.clone();
                    o.aendern_als(tr!("Spaltenanfänge", "Column starts"), |s| {
                        let d = s.doc_mut();
                        if wert.is_null() {
                            d.shift_remove("tabstopps");
                        } else {
                            d.insert("tabstopps".into(), wert);
                        }
                    });
                }
                o.inspektor_zustand.puffer.insert(Puffer::Stopps, (t, neu));
            }
            _ => {}
        }
        Task::none()
    }
}
