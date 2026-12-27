//! Inspektor, Reiter „Notiz“ (Task 27; wie der Zeilenteil von `apparat`,
//! pruefen.html:935-987): Notiz der Zeile, „Zeile darunter“, „Zeile löschen“ (mit
//! Rückfrage bei Text, Task 25a), „Ersetzen in Zeilen …“ (öffnet die Suche mit dem
//! gewählten Wort, Task 30), Quelltext (aufklappbar, Zustand je Projekt) mit „Auswahl
//! unsicher“, Lage (Zeilenmitte `y`, Anfang `x` je Stelle); darunter die Abschnitte der
//! Zusätze (KI-Lesung: Fremdlesungen).
//!
//! **Quelltext:** Jede vollständige Änderung im Quelltext wird gleich übernommen
//! (`unsicher::quelltext_uebernehmen`, Abgleich über den Text, Tippen bündelt sich zu einem
//! Rückgängig-Schritt); halb getippte Auszeichnung („[-“ ohne „-]“) wartet im Feld, bis
//! sie vollständig ist. Das Wortpaar geht an die Zusätze, wenn das Bearbeiten endet
//! ([`App::inspektor_abgleichen`]). Hat die Zeile Kurzschrift-Stellen der Maschine
//! (`[?…]` mit Kurzschrift-Eintrag), zeigt der Quelltext ihr Inneres nur als `∿` und lässt
//! sich nicht bearbeiten: die Lesung der Maschine erscheint nie.

use iced::widget::{Column, button, row, text, text_editor, text_input};
use iced::{Alignment, Element, Length, Task};
use lesepult_kern::kurzschrift::klammern;
use lesepult_kern::unsicher::quelltext_uebernehmen;
use serde_json::{Map, Value};

use crate::app::{App, Message};
use crate::editor::zeilen_nummer;
use crate::inspektor::veraltet_text;
use crate::inspektor::{
    InspektorNachricht as N, InspektorReiter, Puffer, abschnitte, gewaehlte_zeile, klappe, spalte,
    ueberschrift, zeilen_text,
};
use crate::inspektor_seite::zahl_js;
use crate::projekt::ProjektTab;
use crate::pruefen::OffeneSeite;
use gestalt::{hinweis, stil};

/// Tooltip von „Zeile darunter“.
pub const DARUNTER_TIPP: sprache::Wort = sprache::Wort::neu(
    "Neue leere Zeile unter dieser einfügen (die Zeilen werden neu nummeriert, Verweise der Einträge und Summen ziehen mit)",
    "Insert a new empty line below this one (the lines are renumbered, references from entries and totals follow)",
);
/// Tooltip von „Zeile löschen“.
pub const LOESCHEN_TIPP: sprache::Wort = sprache::Wort::neu(
    "Diese Zeile löschen – mit Text erst nach Rückfrage; Rückgängig holt sie zurück",
    "Delete this line – with text only after asking; Undo brings it back",
);
/// Tooltip von „Ersetzen in Zeilen …“.
pub const ERSETZEN_TIPP: sprache::Wort = sprache::Wort::neu(
    "Das gewählte Wort (Markierung oder unsichere Stelle) in allen Seiten suchen und in ausgewählten Zeilen ersetzen",
    "Search for the selected word (selection or unclear passage) in all pages and replace it in chosen lines",
);
/// Tooltip des Quelltexts.
pub const QUELLTEXT_TIPP: sprache::Wort = sprache::Wort::neu(
    "⟨…⟩ aus Kurzschrift gelesen · ⟨?⟩ Kurzschrift ungelesen · [?…] unsicher · _…_ unterstrichen · [-…-] gestrichen · [^…^] darüber · [v…v] darunter · [□…] umrahmt · {blei:…} Bleistift · Tab = Spaltenabstand",
    "⟨…⟩ read from shorthand · ⟨?⟩ shorthand unread · [?…] unclear · _…_ underlined · [-…-] struck out · [^…^] above · [v…v] below · [□…] framed · {blei:…} pencil · Tab = column gap",
);
/// Tooltip, wenn der Quelltext nur zu sehen ist.
pub const NUR_ANSEHEN_TIPP: sprache::Wort = sprache::Wort::neu(
    "Die Zeile hat Kurzschrift-Stellen der Maschine (∿): ihre Lesung zeigt die App nie, darum lässt sich der Quelltext hier nicht bearbeiten – bitte auf der Spiegelseite",
    "The line has shorthand passages from the machine (∿): the app never shows how they were read, so the source text cannot be edited here – please use the facing page",
);
/// Tooltip von „Auswahl unsicher“.
pub const AUSWAHL_TIPP: sprache::Wort = sprache::Wort::neu(
    "Den im Quelltext markierten Text als unsicher kennzeichnen (Prüfer)",
    "Mark the text selected in the source text as unclear (reviewer)",
);
/// Tooltip der Lage.
pub const LAGE_TIPP: sprache::Wort = sprache::Wort::neu(
    "Zeilenmitte und Anfang der Stellen als Bruchteile der Fotohöhe bzw. -breite (0 bis 1)",
    "Middle of the line and start of the passages as fractions of the photo’s height and width (0 to 1)",
);
/// Meldung ohne Auswahl im Quelltext.
pub const ERST_MARKIEREN: sprache::Wort = sprache::Wort::neu(
    "Erst im Quelltext Text markieren (ohne Klammern).",
    "First select text in the source text (without brackets).",
);

/// Alle Tooltips des Reiters.
pub const TIPPS: &[sprache::Wort] = &[
    DARUNTER_TIPP,
    LOESCHEN_TIPP,
    ERSETZEN_TIPP,
    QUELLTEXT_TIPP,
    NUR_ANSEHEN_TIPP,
    AUSWAHL_TIPP,
    LAGE_TIPP,
];

fn nachricht(n: N) -> Message {
    Message::Inspektor(n)
}

/// Hat die Zeile Kurzschrift-Stellen der Maschine (`[?…]`, nach `kurzschrift::klammern`,
/// R94)? Dann zeigt der Quelltext ihr Inneres nur als `∿`.
fn mit_kurzschrift_der_maschine(z: &Map<String, Value>) -> bool {
    crate::editor::mit_kurzschrift(z)
}

/// Quelltext mit `∿` statt des Inneren jeder Kurzschrift-Stelle der Maschine.
fn quelltext_maskiert(z: &Map<String, Value>) -> String {
    let t = z.get("text").and_then(Value::as_str).unwrap_or("");
    let mut aus = String::new();
    let mut bis = 0;
    for s in klammern(z).into_iter().filter(|s| s.kurz) {
        aus.push_str(&t[bis..s.start]);
        aus.push_str("[?∿]");
        bis = s.ende;
    }
    aus.push_str(&t[bis..]);
    aus
}

fn zahl_text(v: &Value) -> String {
    match v {
        Value::Number(n) => n.to_string(),
        Value::Null => String::new(),
        v => v.to_string(),
    }
}

/// Inhalt des Reiters.
pub fn ansicht<'a>(tab: &'a ProjektTab, o: &'a OffeneSeite) -> Element<'a, Message> {
    let Some(zi) = gewaehlte_zeile(o) else {
        return spalte().into();
    };
    let Some(z) = o.seite.zeile(zi) else {
        return spalte().into();
    };
    let zst = &o.inspektor_zustand;
    let mut c = spalte();
    let notiz = z.get("notiz").and_then(Value::as_str).unwrap_or("");
    c = c.push(
        Column::new()
            .spacing(4)
            .push(ueberschrift(tr!("Notiz", "Note")))
            .push(
                text_input(tr!("Notiz", "Note"), notiz)
                    .size(13)
                    .padding([5, 8])
                    .style(stil::feld)
                    .on_input(|s| nachricht(N::NotizGeaendert(s))),
            ),
    );
    let knopf = |titel: &'a str, m: Option<Message>, tipp: &'a str| {
        hinweis(
            button(text(titel).size(13))
                .padding([5, 10])
                .style(stil::knopf)
                .on_press_maybe(m),
            tipp,
        )
    };
    c = c.push(
        row![
            knopf(
                tr!("Zeile darunter", "Line below"),
                Some(Message::ZeileDarunter),
                DARUNTER_TIPP.t()
            ),
            knopf(
                tr!("Zeile löschen", "Delete line"),
                Some(Message::ZeileLoeschen),
                LOESCHEN_TIPP.t()
            ),
        ]
        .spacing(6),
    );
    // Task 30: füllt das Suchfeld der Titelzeile mit dem gewählten Wort.
    c = c.push(knopf(
        tr!("Ersetzen in Zeilen …", "Replace in lines …"),
        Some(nachricht(N::ErsetzenInZeilen)),
        ERSETZEN_TIPP.t(),
    ));
    // Quelltext (Zustand je Projekt).
    c = c.push(klappe(
        tr!("Quelltext", "Source text"),
        tab.quelltext_offen,
        N::QuelltextUmschalten,
    ));
    if tab.quelltext_offen {
        if mit_kurzschrift_der_maschine(z) {
            c = c.push(
                row![
                    text(quelltext_maskiert(z))
                        .size(13)
                        .font(stil::MONO)
                        .width(Length::Fill),
                    gestalt::info(NUR_ANSEHEN_TIPP.t()),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            );
        } else if let Some(q) = zst.quelltext.as_ref().filter(|q| q.zeile == zi) {
            c = c.push(
                row![
                    text_editor(&q.inhalt)
                        .size(13)
                        .font(stil::MONO)
                        .padding(6)
                        .on_action(|a| nachricht(N::Quelltext(a))),
                    gestalt::info(QUELLTEXT_TIPP.t()),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            );
            c = c.push(knopf(
                tr!("Auswahl unsicher", "Selection unclear"),
                Some(nachricht(N::AuswahlUnsicher)),
                AUSWAHL_TIPP.t(),
            ));
        }
    }
    // Lage.
    c = c.push(klappe(tr!("Lage", "Position"), zst.lage, N::LageUmschalten));
    if zst.lage {
        let y = z.get("y").cloned().unwrap_or(Value::Null);
        let wert = zst.text(Puffer::Y(zi), &y, || zahl_text(&y));
        let mut lage = Column::new().spacing(6).push(
            row![
                text(tr!("Zeilenmitte", "Middle of line"))
                    .size(13)
                    .width(110),
                text_input("", &wert)
                    .size(13)
                    .padding([4, 8])
                    .style(stil::feld)
                    .on_input(|s| nachricht(N::ZeileY(s))),
                gestalt::info(LAGE_TIPP.t()),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
        let liste = z
            .get("unsicher")
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice);
        for (k, u) in liste.iter().enumerate() {
            let Some(u) = u.as_object() else { continue };
            let x = u.get("x").cloned().unwrap_or(Value::Null);
            let wert = zst.text(Puffer::X(zi, k), &x, || zahl_text(&x));
            lage = lage.push(
                row![
                    text(trf!("Stelle {} ab", "Passage {} from", k + 1))
                        .size(13)
                        .width(110),
                    text_input("", &wert)
                        .size(13)
                        .padding([4, 8])
                        .style(stil::feld)
                        .on_input(move |s| nachricht(N::StelleX(k, s))),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            );
        }
        c = c.push(lage);
    }
    for a in abschnitte(tab, o, InspektorReiter::Notiz) {
        c = c.push(a);
    }
    c.into()
}

impl App {
    pub(crate) fn notiz_nachricht(&mut self, n: N) -> Task<Message> {
        match n {
            N::LageUmschalten => {
                if let Some(o) = self.navigierbar() {
                    o.inspektor_zustand.lage = !o.inspektor_zustand.lage;
                }
            }
            N::QuelltextUmschalten => return self.quelltext_umschalten(),
            N::NotizGeaendert(t) => self.notiz(t),
            N::ZeileY(t) => self.zahl_feld(Puffer::Y(0), t),
            N::StelleX(k, t) => self.zahl_feld(Puffer::X(0, k), t),
            N::Quelltext(a) => self.quelltext(a),
            N::AuswahlUnsicher => self.auswahl_unsicher(),
            N::QuelltextVerwerfen(tab) => self.quelltext_verwerfen(tab),
            N::ErsetzenInZeilen => return self.ersetzen_in_zeilen(),
            _ => {}
        }
        Task::none()
    }

    /// „Quelltext“ auf/zu, je Projekt in den Einstellungen gemerkt.
    fn quelltext_umschalten(&mut self) -> Task<Message> {
        let Some(t) = self.projekt_mut() else {
            return Task::none();
        };
        t.quelltext_offen = !t.quelltext_offen;
        let (name, an) = (t.projekt.name.clone(), t.quelltext_offen);
        self.einstellungen
            .ansicht
            .entry(name)
            .or_default()
            .quelltext_offen = an;
        self.einstellungen_speichern()
    }

    /// Notiz der gewählten Zeile; leer wird sie wie in der Web-App `null`
    /// (pruefen.html:982), fehlt sie, bleibt sie weg.
    fn notiz(&mut self, t: String) {
        if self.inspektor_bereit().is_none() {
            return;
        }
        let Some(o) = self.navigierbar() else {
            return;
        };
        let Some(zi) = gewaehlte_zeile(o) else {
            return;
        };
        let jetzt = o.seite.zeile(zi).and_then(|z| z.get("notiz")).cloned();
        let neu = if t.is_empty() {
            Value::Null
        } else {
            Value::String(t)
        };
        if jetzt.as_ref() == Some(&neu) || (jetzt.is_none() && neu.is_null()) {
            return;
        }
        let n = zeilen_nummer(&o.seite, zi);
        o.aendern_als(&trf!("Notiz der Zeile {n}", "Note on line {n}"), |s| {
            if let Some(z) = s.zeile_mut(zi) {
                z.insert("notiz".into(), neu);
            }
        });
    }

    /// Zeilenmitte (`Puffer::Y`) bzw. Anfang einer Stelle (`Puffer::X(_, k)`) der gewählten
    /// Zeile: eine Zahl wie `parseFloat` (pruefen.html:983-984), sonst bleibt die Seite.
    fn zahl_feld(&mut self, feld: Puffer, t: String) {
        if self.inspektor_bereit().is_none() {
            return;
        }
        let Some(o) = self.navigierbar() else {
            return;
        };
        let Some(zi) = gewaehlte_zeile(o) else {
            return;
        };
        let (feld, k) = match feld {
            Puffer::X(_, k) => (Puffer::X(zi, k), Some(k)),
            _ => (Puffer::Y(zi), None),
        };
        let lesen = |s: &lesepult_kern::seite::Seite| -> Option<Value> {
            let z = s.zeile(zi)?;
            match k {
                None => Some(z.get("y").cloned().unwrap_or(Value::Null)),
                Some(k) => {
                    let u = z.get("unsicher")?.as_array()?.get(k)?.as_object()?;
                    Some(u.get("x").cloned().unwrap_or(Value::Null))
                }
            }
        };
        let Some(jetzt) = lesen(&o.seite) else {
            return;
        };
        let Some(v) = zahl_js(&t) else {
            o.inspektor_zustand.puffer.insert(feld, (t, jetzt));
            return;
        };
        let neu = Value::from(v);
        if neu != jetzt {
            let n = zeilen_nummer(&o.seite, zi);
            let wert = neu.clone();
            o.aendern_als(&trf!("Lage der Zeile {n}", "Position of line {n}"), |s| {
                let Some(z) = s.zeile_mut(zi) else { return };
                match k {
                    None => {
                        z.insert("y".into(), wert);
                    }
                    Some(k) => {
                        if let Some(u) = z
                            .get_mut("unsicher")
                            .and_then(Value::as_array_mut)
                            .and_then(|l| l.get_mut(k))
                            .and_then(Value::as_object_mut)
                        {
                            u.insert("x".into(), wert);
                        }
                    }
                }
            });
        }
        o.inspektor_zustand.puffer.insert(feld, (t, neu));
    }

    /// Eingabe im Quelltext: Bewegungen nur im Feld; eine Änderung wird gleich übernommen,
    /// wenn die Auszeichnung vollständig ist (sonst wartet sie im Feld).
    fn quelltext(&mut self, a: text_editor::Action) {
        use text_editor::{Action, Edit};
        let bearbeitet = a.is_edit();
        if matches!(a, Action::Edit(Edit::Enter)) {
            return; // eine Zeile bleibt eine Zeile
        }
        if bearbeitet && self.inspektor_bereit().is_none() {
            return;
        }
        let Some(o) = self.navigierbar() else {
            return;
        };
        let Some(zi) = gewaehlte_zeile(o) else {
            return;
        };
        if o.seite.zeile(zi).is_none_or(mit_kurzschrift_der_maschine) {
            return;
        }
        let Some(q) = o
            .inspektor_zustand
            .quelltext
            .as_mut()
            .filter(|q| q.zeile == zi)
        else {
            return;
        };
        q.inhalt.perform(a);
        if !bearbeitet {
            return;
        }
        let neu = q.inhalt.text().replace(['\n', '\r'], " ");
        self.quelltext_setzen(
            zi,
            neu,
            tr!("Quelltext der Zeile", "Source text of the line"),
            false,
        );
    }

    /// Den Text `neu` als Quelltext der Zeile `zi` übernehmen (Abgleich über den Text).
    /// `true`, wenn er übernommen ist; unvollständige Auszeichnung wartet (`false`). R79: Hat
    /// sich die Zeile seit dem letzten Stand des Feldes geändert, wird nichts übernommen
    /// (das Feld überschriebe die neuere Fassung), Meldung mit „Neu laden“.
    fn quelltext_setzen(&mut self, zi: usize, neu: String, titel: &str, schritt: bool) -> bool {
        let tab = self.projekt().map_or(0, |t| t.id);
        let Some(o) = self.navigierbar() else {
            return false;
        };
        let vorher = zeilen_text(o, zi);
        if let Some(q) = o.inspektor_zustand.quelltext.as_mut()
            && q.basis != vorher
        {
            q.veraltet = true;
            let text = veraltet_text(&zeilen_nummer(&o.seite, zi), &neu);
            self.melden(
                text,
                false,
                Some((
                    tr!("Neu laden", "Reload"),
                    nachricht(N::QuelltextVerwerfen(tab)),
                )),
            );
            return false;
        }
        if neu == vorher {
            return true;
        }
        let mut probe = o.seite.clone();
        let Ok(u) = quelltext_uebernehmen(&mut probe, zi, &vorher, &neu) else {
            return false;
        };
        if u.geaendert {
            let n = zeilen_nummer(&o.seite, zi);
            if schritt {
                o.schritt_abschliessen();
            }
            o.aendern_als(&format!("{titel} {n}"), |s| *s = probe);
            if schritt {
                o.schritt_abschliessen();
            }
        }
        if let Some(q) = o.inspektor_zustand.quelltext.as_mut() {
            q.basis = neu;
        }
        true
    }

    /// „Auswahl unsicher“ (wie `aktion("markieren")`, pruefen.html:1657-1664): die
    /// Markierung im Quelltext wird `[?…]`, ihr neuer Eintrag bekommt `pruefer: true`,
    /// `maschine: false`, `grund: "Prüfer: unsicher"`. Ein Rückgängig-Schritt.
    fn auswahl_unsicher(&mut self) {
        if self.inspektor_bereit().is_none() {
            return;
        }
        let tab = self.projekt().map_or(0, |t| t.id);
        let Some(o) = self.navigierbar() else {
            return;
        };
        let Some(zi) = gewaehlte_zeile(o) else {
            return;
        };
        let Some(q) = o
            .inspektor_zustand
            .quelltext
            .as_ref()
            .filter(|q| q.zeile == zi)
        else {
            return;
        };
        let t = q.inhalt.text();
        let c = q.inhalt.cursor();
        let byte = |p: text_editor::Position| {
            let mut b = if p.line > 0 {
                t.len()
            } else {
                p.column.min(t.len())
            };
            while !t.is_char_boundary(b) {
                b -= 1;
            }
            b
        };
        let (a, b) = match c.selection {
            Some(s) => {
                let (x, y) = (byte(c.position), byte(s));
                (x.min(y), x.max(y))
            }
            None => (0, 0),
        };
        if zeilen_text(o, zi) != q.basis {
            let text = veraltet_text(&zeilen_nummer(&o.seite, zi), &t);
            self.melden(
                text,
                false,
                Some((
                    tr!("Neu laden", "Reload"),
                    nachricht(N::QuelltextVerwerfen(tab)),
                )),
            );
            return;
        }
        let wahl = &t[a..b];
        if t != q.basis || wahl.trim().is_empty() || wahl.contains(['[', ']', '\n']) {
            self.melden(ERST_MARKIEREN.t(), false, None);
            return;
        }
        let stelle = format!("[?{wahl}]");
        let neu = format!("{}{stelle}{}", &t[..a], &t[b..]);
        let vorher = zeilen_text(o, zi);
        let mut probe = o.seite.clone();
        if quelltext_uebernehmen(&mut probe, zi, &vorher, &neu).is_err() {
            return;
        }
        if let Some(u) = probe
            .zeile_mut(zi)
            .and_then(|z| z.get_mut("unsicher"))
            .and_then(Value::as_array_mut)
            .and_then(|l| {
                l.iter_mut().filter_map(Value::as_object_mut).find(|u| {
                    u.get("stelle").and_then(Value::as_str) == Some(stelle.as_str())
                        && u.get("grund")
                            .is_none_or(|g| g.is_null() || g.as_str() == Some(""))
                })
            })
        {
            u.insert("pruefer".into(), Value::Bool(true));
            u.insert("maschine".into(), Value::Bool(false));
            u.insert("grund".into(), Value::String("Prüfer: unsicher".into()));
        }
        o.schritt_abschliessen();
        o.aendern_als(tr!("Auswahl unsicher", "Selection unclear"), |s| *s = probe);
        o.schritt_abschliessen();
        if let Some(q) = o.inspektor_zustand.quelltext.as_mut() {
            q.inhalt = text_editor::Content::with_text(&neu);
            q.basis = neu;
        }
    }

    /// „Ersetzen in Zeilen …“: das gewählte Wort (Markierung der Spiegelseite, sonst das
    /// Wort der gewählten Stelle, nie Kurzschrift) ins Suchfeld, suchen und den Fokus ins
    /// Feld „ersetzen durch“ (Task 30); ohne Wort nur der Fokus ins Suchfeld.
    fn ersetzen_in_zeilen(&mut self) -> Task<Message> {
        let Some(o) = self.navigierbar() else {
            return Task::none();
        };
        let wort = crate::spiegelseite::bearbeiten::kopiertext(o).or_else(|| {
            let (zi, k) = crate::inspektor_unsicher::gezeigte_stelle(o)?;
            let u = o.seite.zeile(zi)?.get("unsicher")?.as_array()?.get(k)?;
            let u = u.as_object()?;
            // R94: auch ein Eintrag, auf den (im Zweifel) eine Kurzschrift-Stelle zeigt.
            if crate::inspektor_unsicher::kurz_bei(&o.seite, zi, k) {
                return None;
            }
            let s = u.get("stelle")?.as_str()?;
            Some(s.strip_prefix("[?")?.strip_suffix(']')?.to_owned())
        });
        let Some(wort) = wort.filter(|w| !w.trim().is_empty()) else {
            return Task::done(Message::SucheFokus);
        };
        if let Some(t) = self.projekt_mut() {
            t.suche.eingabe = wort;
        }
        // Gleich suchen (nicht über eine Nachricht): so steht das Feld „ersetzen durch“
        // schon in der Ansicht, wenn der Fokus kommt.
        self.suchen();
        // Hier geht es ums Ersetzen: gleich die ganze Liste.
        if let Some(l) = self.projekt_mut().and_then(|t| t.suche.liste.as_mut()) {
            l.kurz = false;
        }
        crate::suche::ersatz_fokus()
    }
}
