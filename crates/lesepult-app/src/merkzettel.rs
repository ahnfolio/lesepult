//! Merkzettel ([`lesepult_kern::merkzettel`]): Reiter in der rechten Spalte und das Fenster
//! „Alle Merkzettel“.
//!
//! * Gespeichert wird je Zettel sofort im Hintergrund; bis dahin steht er schon in der Liste.
//!   Misslingt es, steht der alte Stand wieder da und der getippte Text im Feld.
//! * Ein angefangener Zettel gehört zu der Stelle, die beim Schreiben gewählt war. Beim Wechsel der
//!   Seite und vor dem Schließen wird er gespeichert.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use iced::widget::text_editor::{self, Action, Binding, Content, KeyPress};
use iced::widget::{Column, Row, button, column, container, pick_list, row, scrollable, text};
use iced::{Alignment, Border, Element, Length, Task, Theme, keyboard};
use lesepult_kern::datei::mit_frist_ergebnis;
use lesepult_kern::merkzettel::{self as kern, Geladen, Ort, Zettel};
use lesepult_kern::seite::Seite;
use lesepult_kern::speichern::SpeicherFehler;

use crate::app::{App, Dialog, Message};
use crate::inspektor::{gewaehlte_zeile, spalte, ueberschrift};
use crate::projekt::ProjektTab;
use crate::pruefen::OffeneSeite;
use crate::seiten::fotonummer;
use crate::task::blockierend;
use gestalt::{halbfett, hinweis, stil};

/// Eintrag im Menü „Bearbeiten“.
pub const MENUE_TEXT: sprache::Wort = sprache::Wort::neu("Alle Merkzettel …", "All notes …");
/// Meldung, wenn jemand anders denselben Zettel geändert hat.
pub const ANDERSWO: sprache::Wort = sprache::Wort::neu(
    "Der Merkzettel wurde inzwischen anderswo geändert. Dein Text steht noch im Feld.",
    "The note was changed elsewhere in the meantime. Your text is still in the field.",
);
pub const NICHT_GESPEICHERT: sprache::Wort = sprache::Wort::neu(
    "Ein Merkzettel ließ sich nicht speichern, das Schließen ist abgebrochen.",
    "A note could not be saved, closing was cancelled.",
);
const MERKEN_TIPP: sprache::Wort = sprache::Wort::neu(
    "Auch mit Strg oder Cmd und Enter",
    "Also with Ctrl or Cmd and Enter",
);
/// Das Schreibfeld (für Tests).
pub const FELD: iced::widget::Id = iced::widget::Id::new("merkzettel-neu");

/// Wofür ein neuer Zettel gilt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gilt {
    Wort,
    Zeile,
    Seite,
    Projekt,
}

#[derive(Debug, Clone)]
pub enum MerkNachricht {
    Tippen(Action),
    Gilt(Gilt),
    /// „Merken“.
    Merken,
    /// „Erledigt“ / „Wieder offen“.
    Erledigt(String),
    Aendern(String),
    AendernTippen(Action),
    Uebernehmen,
    Abbrechen,
    Loeschen(String),
    Zurueckholen(String),
    /// Eine Ergänzung der KI behalten (`true`) oder zurücknehmen.
    Entscheiden(String, bool),
    /// „Alle Merkzettel“ auf und zu.
    Alle(bool),
    Suche(String),
    /// Zu der Stelle des Zettels gehen.
    Hin(String),
    Geladen {
        tab: u64,
        nr: u64,
        ergebnis: Result<Geladen, String>,
    },
    Gespeichert {
        tab: u64,
        id: String,
        ergebnis: Result<String, SpeicherFehler>,
    },
}

impl MerkNachricht {
    pub fn hintergrund(&self) -> bool {
        matches!(
            self,
            MerkNachricht::Geladen { .. } | MerkNachricht::Gespeichert { .. }
        )
    }
}

fn m(n: MerkNachricht) -> Message {
    Message::Merkzettel(n)
}

/// Zustand je Projekt.
#[derive(Debug, Default)]
pub struct Merkzettel {
    dateien: BTreeMap<String, Zettel>,
    staende: BTreeMap<String, String>,
    fehler: Vec<String>,
    /// Zettel aus den gelesenen Seiten und zu welchem Bestand sie gehören.
    aus_bestand: BTreeMap<String, Vec<Zettel>>,
    bestand_nr: Option<u64>,
    /// Zettel aus der offenen Seite: `rel`, Revision, Zettel.
    aus_offen: Option<(String, u64, Vec<Zettel>)>,
    pub entwurf: Content,
    gilt: Option<Gilt>,
    /// Wo die Schreibmarke zuletzt stand: Zeile und, wenn dort eins ist, das Wort.
    stelle: Option<Ort>,
    aendern: Option<(String, Content)>,
    /// Eben gelöscht; steht noch da, zum Zurückholen.
    geloescht: Option<Zettel>,
    suche: String,
    /// Was gerade gespeichert wird, mit dem Zettel davor.
    unterwegs: BTreeMap<String, Option<Zettel>>,
    /// Zählt Schreibvorgänge: Was vorher gelesen wurde, ist danach veraltet.
    nr: u64,
    /// Ein Ergebnis des Lesens war veraltet; nach dem Speichern noch einmal lesen.
    neu_laden: bool,
    gescheitert: bool,
}

impl Merkzettel {
    pub fn ausstehend(&self) -> bool {
        !self.unterwegs.is_empty()
    }

    pub fn gescheitert(&self) -> bool {
        self.gescheitert
    }

    /// Alle geltenden Zettel.
    pub fn alle(&self) -> Vec<&Zettel> {
        let offen = self.aus_offen.as_ref();
        let bestand = (self.aus_bestand.iter())
            .filter(|(rel, _)| offen.is_none_or(|o| o.0 != **rel))
            .flat_map(|(_, l)| l);
        kern::zusammen(
            &self.dateien,
            offen.into_iter().flat_map(|o| &o.2).chain(bestand),
        )
    }

    fn zettel(&self, id: &str) -> Option<Zettel> {
        self.alle().into_iter().find(|z| z.id == id).cloned()
    }

    /// Seiten, zu denen die KI etwas gefragt oder angemerkt hat, das noch offen ist.
    pub fn seiten_mit_ki(&self) -> BTreeSet<&str> {
        self.alle()
            .into_iter()
            .filter(|z| z.offen() && (z.von_ki() || z.vorher.is_some()))
            .filter_map(|z| z.ort.seite.as_deref())
            .collect()
    }
}

/// Die Zettel der Seite `rel`, offene zuerst, darin nach Zeile.
fn der_seite<'a>(t: &'a ProjektTab, o: &OffeneSeite) -> Vec<(&'a Zettel, Option<usize>)> {
    let hier = gewaehlte_zeile(o);
    let mut l: Vec<_> = (t.merkzettel.alle().into_iter())
        .filter(|z| z.ort.seite.as_deref() == Some(o.rel.as_str()))
        .map(|z| (z, z.ort.index(&o.seite)))
        .collect();
    l.sort_by_key(|(z, i)| (z.erledigt, hier.is_none() || *i != hier, *i));
    l
}

/// Offene Zettel der offenen Seite, für die Zahl am Reiter.
pub fn zahl(t: &ProjektTab, o: &OffeneSeite) -> usize {
    der_seite(t, o).iter().filter(|(z, _)| z.offen()).count()
}

/// Wo auf der Spiegelseite Zettel hängen: Zeile und, wenn es noch dasteht, das Wort.
pub fn marken(t: &ProjektTab, o: &OffeneSeite, s: &Seite) -> Vec<(usize, Option<Range<usize>>)> {
    der_seite(t, o)
        .into_iter()
        .filter(|(z, _)| z.offen())
        .filter_map(|(z, i)| {
            let i = i?;
            let wort = z.ort.wort.as_ref().and_then(|w| {
                let text: String = crate::spiegelseite::bearbeiten::klartext(s, i)
                    .into_iter()
                    .collect();
                kern::wortstelle(&text, w, z.ort.ab.unwrap_or(0))
            });
            Some((i, wort))
        })
        .collect()
}

/// Die gewählte Zeile und das Wort an der Schreibmarke. Von Kurzschrift kein Wort.
fn stelle(t: &ProjektTab) -> Option<Ort> {
    let o = t.offen.as_ref()?;
    let Some(i) = gewaehlte_zeile(o) else {
        return Some(Ort::seite(&o.rel));
    };
    let mut ort = Ort::zeile(&o.rel, &o.seite, i);
    let satzzeichen = |c: char| c.is_ascii_punctuation() || "„“”–…".contains(c);
    if let Some(f) = crate::nachschlagen::anfrage(t).filter(|f| f.zeile == i && !f.kurzschrift) {
        ort.wort = f
            .wort
            .map(|w| w.trim_matches(satzzeichen).to_owned())
            .filter(|w| !w.is_empty());
    }
    if ort.wort.is_some() {
        ort.ab = (o.schreibmarke.as_ref())
            .map(|s| s.auswahl.anker.min(s.auswahl.marke).pos)
            .filter(|_| o.stelle.is_none());
    }
    Some(ort)
}

/// Was sich wählen lässt und was gilt.
fn wahl(z: &Merkzettel) -> (Vec<Gilt>, Gilt) {
    let ort = z.stelle.as_ref();
    let mut l = Vec::new();
    if ort.is_some_and(|o| o.wort.is_some()) {
        l.push(Gilt::Wort);
    }
    if ort.is_some_and(Ort::hat_zeile) {
        l.push(Gilt::Zeile);
    }
    l.extend([Gilt::Seite, Gilt::Projekt]);
    let gilt = z.gilt.filter(|g| l.contains(g)).unwrap_or(l[0]);
    (l, gilt)
}

fn ort_fuer(gilt: Gilt, stelle: &Ort) -> Ort {
    let mut o = stelle.clone();
    match gilt {
        Gilt::Wort => {}
        Gilt::Zeile => (o.wort, o.ab) = (None, None),
        Gilt::Seite => o = Ort::seite(o.seite.as_deref().unwrap_or_default()),
        Gilt::Projekt => o = Ort::default(),
    }
    o
}

// ---------- Ansicht ----------

#[derive(Debug, Clone, PartialEq, Eq)]
struct Auswahl(Gilt, String);

impl std::fmt::Display for Auswahl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}

fn seitenname(t: &ProjektTab, rel: &str) -> String {
    match t.seiten.iter().find(|k| k.pfad == rel) {
        Some(k) => fotonummer(k),
        None => rel.trim_end_matches(".json").to_owned(),
    }
}

/// Wo der Zettel hingehört, mit `seite` auch auf welcher Seite.
fn ort_text(t: &ProjektTab, z: &Zettel, mit_seite: bool) -> String {
    let Some(rel) = &z.ort.seite else {
        return tr!("Ganzes Projekt", "Whole project").into();
    };
    let offen = t.offen.as_ref().filter(|o| o.rel == *rel).map(|o| &o.seite);
    let s = offen.or_else(|| t.bestand.get(rel));
    // Auf einer noch nicht gelesenen Seite gilt die gemerkte Nummer.
    let n = match s {
        Some(s) => (z.ort.index(s)).and_then(|i| Ort::zeile(rel, s, i).n),
        None => z.ort.n,
    };
    let zeile = match (n, &z.ort.wort) {
        (Some(n), Some(w)) => Some(trf!("Zeile {n}: „{w}“", "Line {n}: “{w}”")),
        (Some(n), None) => Some(trf!("Zeile {n}", "Line {n}")),
        (None, _) if z.ort.hat_zeile() => {
            Some(tr!("die Zeile gibt es nicht mehr", "the line no longer exists").into())
        }
        _ => None,
    };
    let seite = || trf!("Seite {}", "Page {}", seitenname(t, rel));
    match zeile {
        Some(z) if mit_seite => format!("{}, {z}", seite()),
        Some(z) => z,
        None if mit_seite => seite(),
        None => tr!("Ganze Seite", "Whole page").into(),
    }
}

fn feld_stil(_: &Theme, s: text_editor::Status) -> text_editor::Style {
    let fokus = matches!(s, text_editor::Status::Focused { .. });
    text_editor::Style {
        background: stil::FLAECHE.into(),
        border: Border {
            color: if fokus { stil::BLAU } else { stil::RAND },
            width: 1.0,
            radius: 6.0.into(),
        },
        placeholder: stil::GEDAEMPFT,
        value: stil::TINTE,
        selection: stil::WASSER,
    }
}

/// Mehrzeiliges Feld; Strg/Cmd+Enter schickt `fertig`.
fn schreibfeld<'a>(
    inhalt: &'a Content,
    tippen: fn(Action) -> MerkNachricht,
    fertig: MerkNachricht,
) -> iced::widget::TextEditor<'a, iced::advanced::text::highlighter::PlainText, Message> {
    iced::widget::text_editor(inhalt)
        .size(14)
        .padding(8)
        .min_height(58)
        .max_height(220)
        .style(feld_stil)
        .on_action(move |a| m(tippen(a)))
        .key_binding(move |k: KeyPress| {
            let enter = matches!(k.key, keyboard::Key::Named(keyboard::key::Named::Enter));
            if enter
                && k.modifiers.command()
                && matches!(k.status, text_editor::Status::Focused { .. })
            {
                return Some(Binding::Custom(m(fertig.clone())));
            }
            Binding::from_key_press(k)
        })
}

fn tat<'a>(titel: &'a str, n: Option<MerkNachricht>) -> Element<'a, Message> {
    button(text(titel).size(13).font(stil::SANS_HALBFETT))
        .padding([4, 7])
        .style(stil::flach)
        .on_press_maybe(n.map(m))
        .into()
}

fn karte<'a>(t: &'a ProjektTab, z: &'a Zettel, mit_seite: bool) -> Element<'a, Message> {
    use MerkNachricht as N;
    let mz = &t.merkzettel;
    let frei = !mz.unterwegs.contains_key(&z.id);
    let wenn = |n: N| frei.then_some(n);
    let id = || z.id.clone();
    let mut kopf = Row::new().spacing(6).align_y(Alignment::Center);
    if z.von_ki() || z.vorher.is_some() {
        kopf = kopf.push(
            container(text(tr!("KI", "AI")).size(11).font(stil::SANS_HALBFETT))
                .padding([1, 6])
                .style(stil::hinweis_band),
        );
    }
    let ort = text(ort_text(t, z, mit_seite)).size(12);
    kopf = if z.ort.hat_zeile() || (mit_seite && z.ort.seite.is_some()) {
        kopf.push(
            button(ort.color(stil::BLAU_DUNKEL))
                .padding(0)
                .style(stil::flach)
                .on_press(m(N::Hin(id()))),
        )
    } else {
        kopf.push(ort.color(stil::GEDAEMPFT))
    };
    let mut c = Column::new().spacing(5).push(kopf);
    if let Some((_, inhalt)) = mz.aendern.as_ref().filter(|(i, _)| *i == z.id) {
        c = c
            .push(schreibfeld(inhalt, N::AendernTippen, N::Uebernehmen))
            .push(
                row![
                    tat(tr!("Übernehmen", "Apply"), wenn(N::Uebernehmen)),
                    tat(tr!("Abbrechen", "Cancel"), Some(N::Abbrechen)),
                ]
                .spacing(4),
            );
    } else {
        let inhalt = text(z.text.as_str()).size(14).width(Length::Fill);
        c = c.push(if z.erledigt {
            inhalt.color(stil::GEDAEMPFT)
        } else {
            inhalt
        });
        let taten = if let Some(alt) = &z.vorher {
            c = c.push(
                text(trf!(
                    "Von der KI ergänzt. Vorher: {alt}",
                    "Extended by the AI. Before: {alt}"
                ))
                .size(12)
                .style(stil::text2),
            );
            row![
                tat(tr!("Behalten", "Keep"), wenn(N::Entscheiden(id(), true))),
                tat(
                    tr!("Alten Text zurück", "Restore old text"),
                    wenn(N::Entscheiden(id(), false))
                ),
            ]
        } else {
            let ok = if z.erledigt {
                tr!("Wieder offen", "Reopen")
            } else {
                tr!("Erledigt", "Done")
            };
            row![
                tat(ok, wenn(N::Erledigt(id()))),
                tat(tr!("Ändern", "Edit"), wenn(N::Aendern(id()))),
                tat(tr!("Löschen", "Delete"), wenn(N::Loeschen(id()))),
            ]
        };
        c = c.push(taten.spacing(4));
    }
    container(c)
        .padding([8, 10])
        .width(Length::Fill)
        .style(stil::karte)
        .into()
}

/// „Gelöscht. Zurückholen“, solange nichts anderes geschieht.
fn eben_geloescht(t: &ProjektTab) -> Option<Element<'_, Message>> {
    let z = t.merkzettel.geloescht.as_ref()?;
    Some(
        row![
            text(tr!("Merkzettel gelöscht.", "Note deleted."))
                .size(13)
                .style(stil::text2),
            tat(
                tr!("Zurückholen", "Restore"),
                Some(MerkNachricht::Zurueckholen(z.id.clone()))
            ),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .into(),
    )
}

fn fehler(t: &ProjektTab) -> Option<Element<'_, Message>> {
    let l = &t.merkzettel.fehler;
    (!l.is_empty()).then(|| {
        text(trf!("Nicht gelesen: {}", "Not read: {}", l.join("; ")))
            .size(12)
            .color(stil::ROT)
            .into()
    })
}

/// Inhalt des Reiters.
pub fn ansicht<'a>(t: &'a ProjektTab, o: &'a OffeneSeite) -> Element<'a, Message> {
    use MerkNachricht as N;
    let mz = &t.merkzettel;
    let (moeglich, gilt) = wahl(mz);
    let ort = mz.stelle.as_ref();
    let name = |g: Gilt| match g {
        Gilt::Wort => trf!(
            "Zu „{}“",
            "For “{}”",
            ort.and_then(|o| o.wort.as_deref()).unwrap_or_default()
        ),
        Gilt::Zeile => trf!(
            "Zur Zeile {}",
            "For line {}",
            ort.and_then(|o| o.n).unwrap_or_default()
        ),
        Gilt::Seite => tr!("Zu dieser Seite", "For this page").into(),
        Gilt::Projekt => tr!("Zum ganzen Projekt", "For the whole project").into(),
    };
    let liste: Vec<Auswahl> = moeglich.into_iter().map(|g| Auswahl(g, name(g))).collect();
    let neu = column![
        halbfett(tr!("Was fällt dir auf?", "What do you notice?"), 14),
        schreibfeld(&mz.entwurf, N::Tippen, N::Merken)
            .id(FELD)
            .placeholder(tr!("Einfach losschreiben", "Just start writing")),
        row![
            pick_list(liste, Some(Auswahl(gilt, name(gilt))), |a| m(N::Gilt(a.0)))
                .text_size(13)
                .padding([5, 8])
                .style(stil::auswahl)
                .width(Length::Fill),
            hinweis(
                button(halbfett(tr!("Merken", "Save"), 13))
                    .padding([6, 12])
                    .style(stil::knopf_primaer)
                    .on_press_maybe((!mz.entwurf.text().trim().is_empty()).then(|| m(N::Merken))),
                MERKEN_TIPP.t(),
            ),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    ]
    .spacing(6);
    let mut c = spalte().push(neu);
    if let Some(e) = eben_geloescht(t) {
        c = c.push(e);
    }
    if let Some(e) = fehler(t) {
        c = c.push(e);
    }
    let hier = der_seite(t, o);
    let mut teil = Column::new()
        .spacing(8)
        .push(ueberschrift(tr!("Diese Seite", "This page")));
    if hier.is_empty() {
        teil = teil.push(
            text(tr!("Noch nichts", "Nothing yet"))
                .size(13)
                .style(stil::gedaempft),
        );
    }
    c = c.push(teil.extend(hier.into_iter().map(|(z, _)| karte(t, z, false))));
    let alle = mz.alle();
    let offen = alle.iter().filter(|z| z.offen()).count();
    let mut projekt: Vec<_> = alle.into_iter().filter(|z| z.ort.seite.is_none()).collect();
    projekt.sort_by_key(|z| z.erledigt);
    if !projekt.is_empty() {
        c = c.push(
            Column::new()
                .spacing(8)
                .push(ueberschrift(tr!("Ganzes Projekt", "Whole project")))
                .extend(projekt.into_iter().map(|z| karte(t, z, false))),
        );
    }
    c.push(
        button(
            text(trf!(
                "Alle Merkzettel ({offen} offen)",
                "All notes ({offen} open)"
            ))
            .size(13),
        )
        .padding([6, 10])
        .style(stil::knopf)
        .on_press(m(N::Alle(true))),
    )
    .into()
}

/// Fenster „Alle Merkzettel“.
pub fn dialog(t: &ProjektTab) -> Element<'_, Message> {
    use MerkNachricht as N;
    let mz = &t.merkzettel;
    let q = mz.suche.trim().to_lowercase();
    let mut l: Vec<_> = (mz.alle().into_iter())
        .filter(|z| {
            let heu = format!("{} {}", z.text, ort_text(t, z, true)).to_lowercase();
            q.split_whitespace().all(|w| heu.contains(w))
        })
        .collect();
    let gesamt = l.len();
    l.sort_by_key(|z| z.erledigt);
    l.truncate(HOECHSTENS);
    let mut c = Column::new().spacing(10).padding([0, 14]);
    if let Some(e) = eben_geloescht(t) {
        c = c.push(e);
    }
    if let Some(e) = fehler(t) {
        c = c.push(e);
    }
    if l.is_empty() {
        let leer = if q.is_empty() {
            tr!("Noch keine Merkzettel", "No notes yet")
        } else {
            tr!("Nichts gefunden", "Nothing found")
        };
        c = c.push(text(leer).size(14).style(stil::text2));
    }
    // Zwei Spalten; wer links steht, kommt auch in der Reihenfolge zuerst.
    for paar in l.chunks(2) {
        let mut r = Row::new().spacing(10);
        for z in paar {
            r = r.push(container(karte(t, z, true)).width(Length::FillPortion(1)));
        }
        if paar.len() == 1 {
            r = r.push(iced::widget::space().width(Length::FillPortion(1)));
        }
        c = c.push(r);
    }
    if gesamt > HOECHSTENS {
        c = c.push(
            text(trf!(
                "Die ersten {HOECHSTENS} von {gesamt}. Mit der Suche werden es weniger.",
                "The first {HOECHSTENS} of {gesamt}. Search to narrow them down."
            ))
            .size(13)
            .style(stil::text2),
        );
    }
    let suche = iced::widget::text_input(
        tr!("Wort oder Seite suchen", "Search for a word or page"),
        &mz.suche,
    )
    .size(14)
    .padding([7, 10])
    .style(stil::feld)
    .on_input(|s| m(N::Suche(s)));
    gestalt::dialog(
        tr!("Alle Merkzettel", "All notes"),
        None,
        column![suche, scrollable(c.width(Length::Fill)).height(460)]
            .spacing(12)
            .into(),
        vec![
            button(halbfett(tr!("Schließen", "Close"), 13))
                .padding([6, 12])
                .style(stil::knopf)
                .on_press(m(N::Alle(false)))
                .into(),
        ],
        860.0,
        m(N::Alle(false)),
    )
}

/// So viele Zettel zeigt das Fenster auf einmal.
const HOECHSTENS: usize = 200;

// ---------- Ablauf ----------

/// Liest die Zetteldateien im Hintergrund.
pub fn laden(t: &ProjektTab) -> Task<Message> {
    let (tab, nr, frist, daten) = (t.id, t.merkzettel.nr, t.frist, t.projekt.daten.clone());
    Task::perform(
        blockierend(move || kern::laden(&daten, frist).map_err(|e| e.to_string())),
        move |r: Result<Result<Geladen, String>, String>| {
            m(MerkNachricht::Geladen {
                tab,
                nr,
                ergebnis: r.and_then(|x| x),
            })
        },
    )
}

impl App {
    /// Nach jeder Nachricht: die Zettel aus den Seiten nachführen und die Stelle, für die ein
    /// neuer gilt. Ein angefangener Zettel bleibt bei der Seite, auf der er begonnen wurde.
    pub(crate) fn merkzettel_abgleichen(&mut self) -> Task<Message> {
        let Some(t) = self.projekt_mut() else {
            return Task::none();
        };
        let nr = t.bestand_nr();
        if t.laedt.is_none() && t.merkzettel.bestand_nr != Some(nr) {
            t.merkzettel.aus_bestand = (t.bestand.iter())
                .map(|(rel, s)| (rel.clone(), kern::aus_seite(rel, s)))
                .filter(|(_, l)| !l.is_empty())
                .collect();
            t.merkzettel.bestand_nr = Some(nr);
        }
        let Some(o) = t.offen.as_ref() else {
            t.merkzettel.aus_offen = None;
            return Task::none();
        };
        if (t.merkzettel.aus_offen.as_ref())
            .is_none_or(|(rel, r, _)| *rel != o.rel || *r != o.revision)
        {
            let l = kern::aus_seite(&o.rel, &o.seite);
            t.merkzettel.aus_offen = Some((o.rel.clone(), o.revision, l));
        }
        let neu = stelle(t);
        let mz = &mut t.merkzettel;
        if mz.stelle == neu {
            return Task::none();
        }
        let seite = |o: &Option<Ort>| o.as_ref().and_then(|o| o.seite.clone());
        let mut task = Task::none();
        if seite(&mz.stelle).is_some() && seite(&mz.stelle) != seite(&neu) {
            let tab = t.id;
            task = self.merken(tab);
        }
        if let Some(t) = self.projekt_mut() {
            t.merkzettel.stelle = neu;
            t.merkzettel.gilt = None;
        }
        task
    }

    /// Speichert, was in den Feldern steht (vor dem Schließen).
    pub(crate) fn merkzettel_sichern(&mut self, tab: u64) -> Task<Message> {
        if let Some(t) = self.tab_mit_id(tab) {
            t.merkzettel.gescheitert = false;
        }
        Task::batch([self.merken(tab), self.zettel_uebernehmen(tab)])
    }

    fn merken(&mut self, tab: u64) -> Task<Message> {
        let heute = self.uhr.heute();
        let Some(t) = self.tab_mit_id(tab) else {
            return Task::none();
        };
        let mz = &mut t.merkzettel;
        let text = mz.entwurf.text();
        let Some(stelle) = mz.stelle.as_ref().filter(|_| !text.trim().is_empty()) else {
            return Task::none();
        };
        let z = Zettel::neu(&text, ort_fuer(wahl(mz).1, stelle), "", &heute);
        mz.entwurf = Content::new();
        self.zettel_speichern(tab, z)
    }

    fn zettel_uebernehmen(&mut self, tab: u64) -> Task<Message> {
        let Some(t) = self.tab_mit_id(tab) else {
            return Task::none();
        };
        let mz = &mut t.merkzettel;
        let Some((id, inhalt)) = mz.aendern.as_ref() else {
            return Task::none();
        };
        if mz.unterwegs.contains_key(id) {
            return Task::none();
        }
        let (neu, alt) = (inhalt.text(), mz.zettel(id));
        mz.aendern = None;
        match alt {
            Some(mut z) if !neu.trim().is_empty() && neu.trim() != z.text => {
                z.schreiben(&neu);
                self.zettel_speichern(tab, z)
            }
            _ => Task::none(),
        }
    }

    /// Ändert den Zettel `id` und speichert ihn.
    fn zettel_aendern(&mut self, id: &str, f: impl FnOnce(&mut Zettel)) -> Task<Message> {
        let Some(t) = self.projekt() else {
            return Task::none();
        };
        let tab = t.id;
        let Some(mut z) = t.merkzettel.zettel(id) else {
            return Task::none();
        };
        f(&mut z);
        self.zettel_speichern(tab, z)
    }

    fn zettel_speichern(&mut self, tab: u64, mut z: Zettel) -> Task<Message> {
        let (zeit, heute) = (self.uhr.stempel(), self.uhr.heute());
        let Some(t) = self.tab_mit_id(tab) else {
            return Task::none();
        };
        let (frist, daten) = (t.frist, t.projekt.daten.clone());
        let mz = &mut t.merkzettel;
        if mz.unterwegs.contains_key(&z.id) {
            return Task::none();
        }
        z.geaendert = heute;
        let id = z.id.clone();
        let erwartet = mz.staende.get(&id).cloned();
        let alt = mz.dateien.insert(id.clone(), z.clone());
        mz.unterwegs.insert(id.clone(), alt);
        mz.nr += 1;
        Task::perform(
            blockierend(move || {
                mit_frist_ergebnis(frist, move || {
                    kern::speichern(&daten, &z, erwartet.as_deref(), &zeit)
                })
                .unwrap_or_else(|f| Err(crate::nachschlagen::frist_fehler(f, frist)))
            }),
            move |r| {
                m(MerkNachricht::Gespeichert {
                    tab,
                    id: id.clone(),
                    ergebnis: r.unwrap_or_else(|e| Err(SpeicherFehler::Io(e))),
                })
            },
        )
    }

    fn zettel_gespeichert(
        &mut self,
        tab: u64,
        id: String,
        ergebnis: Result<String, SpeicherFehler>,
    ) -> Task<Message> {
        let Some(t) = self.tab_mit_id(tab) else {
            return Task::none();
        };
        let mz = &mut t.merkzettel;
        let Some(alt) = mz.unterwegs.remove(&id) else {
            return Task::none();
        };
        mz.nr += 1;
        let f = match ergebnis {
            Ok(stand) => {
                mz.staende.insert(id, stand);
                let nachholen = mz.neu_laden && !mz.ausstehend();
                return if nachholen { laden(t) } else { Task::none() };
            }
            Err(f) => f,
        };
        mz.gescheitert = true;
        let neu = mz.dateien.remove(&id);
        let text_vorher = alt.as_ref().map(|z| z.text.clone());
        let ist_neu = alt.is_none() && !mz.staende.contains_key(&id);
        if let Some(z) = alt {
            mz.dateien.insert(id.clone(), z);
        }
        // Was getippt wurde, bleibt im Feld.
        if mz.geloescht.as_ref().is_some_and(|z| z.id == id) {
            mz.geloescht = None;
        } else if let Some(z) = neu.filter(|z| text_vorher.as_ref() != Some(&z.text)) {
            if !ist_neu && mz.aendern.is_none() {
                mz.aendern = Some((id, Content::with_text(&z.text)));
            } else {
                let da = mz.entwurf.text();
                let da = da.trim_end();
                let text = if da.is_empty() {
                    z.text
                } else {
                    format!("{}\n{da}", z.text)
                };
                mz.entwurf = Content::with_text(&text);
            }
        }
        let konflikt = matches!(
            f,
            SpeicherFehler::EintragKonflikt { .. } | SpeicherFehler::EintragExistiert
        );
        let neu_laden = laden(t);
        let meldung = if konflikt {
            ANDERSWO.t().to_owned()
        } else {
            trf!("Merkzettel nicht gespeichert: {f}", "Note not saved: {f}")
        };
        self.melden(meldung, true, None);
        neu_laden
    }

    pub(crate) fn merkzettel_nachricht(&mut self, n: MerkNachricht) -> Task<Message> {
        use MerkNachricht as N;
        // Das Zurückholen gilt nur, bis etwas anderes geschieht.
        if !n.hintergrund()
            && !matches!(n, N::Zurueckholen(_))
            && let Some(t) = self.projekt_mut()
        {
            t.merkzettel.geloescht = None;
        }
        match n {
            N::Geladen { tab, nr, ergebnis } => {
                let Some(t) = self.tab_mit_id(tab) else {
                    return Task::none();
                };
                let mz = &mut t.merkzettel;
                match ergebnis {
                    // Seit dem Lesen hier geschrieben: noch einmal, sobald nichts mehr läuft.
                    Ok(_) if mz.nr != nr => {
                        mz.neu_laden = true;
                        return if mz.ausstehend() {
                            Task::none()
                        } else {
                            laden(t)
                        };
                    }
                    Ok(g) => {
                        mz.neu_laden = false;
                        mz.fehler = g.fehler.iter().map(ToString::to_string).collect();
                        mz.staende = g.staende;
                        mz.dateien = (g.eintraege.into_iter())
                            .map(|z| (z.id.clone(), z))
                            .collect();
                    }
                    Err(f) => mz.fehler = vec![f],
                }
                Task::none()
            }
            N::Gespeichert { tab, id, ergebnis } => self.zettel_gespeichert(tab, id, ergebnis),
            N::Erledigt(id) => self.zettel_aendern(&id, |z| z.erledigt = !z.erledigt),
            N::Entscheiden(id, ja) => self.zettel_aendern(&id, |z| z.entscheiden(ja)),
            N::Loeschen(id) => {
                let z = self.projekt().and_then(|t| t.merkzettel.zettel(&id));
                let task = self.zettel_aendern(&id, |z| z.geloescht = true);
                if let Some(t) = self.projekt_mut() {
                    t.merkzettel.geloescht = z;
                }
                task
            }
            N::Zurueckholen(id) => {
                let Some(t) = self.projekt_mut() else {
                    return Task::none();
                };
                let tab = t.id;
                let mz = &mut t.merkzettel;
                // Läuft das Löschen noch, bleibt der Knopf stehen.
                if mz.unterwegs.contains_key(&id) {
                    return Task::none();
                }
                match mz.geloescht.take().filter(|z| z.id == id) {
                    Some(z) => self.zettel_speichern(tab, z),
                    None => Task::none(),
                }
            }
            N::Merken => match self.projekt().map(|t| t.id) {
                Some(tab) => self.merken(tab),
                None => Task::none(),
            },
            N::Uebernehmen => match self.projekt().map(|t| t.id) {
                Some(tab) => self.zettel_uebernehmen(tab),
                None => Task::none(),
            },
            N::Aendern(id) => {
                let Some(tab) = self.projekt().map(|t| t.id) else {
                    return Task::none();
                };
                let task = self.zettel_uebernehmen(tab);
                if let Some(t) = self.projekt_mut()
                    && let Some(z) = t.merkzettel.zettel(&id)
                {
                    t.merkzettel.aendern = Some((id, Content::with_text(&z.text)));
                }
                task
            }
            N::Hin(id) => {
                let Some(t) = self.projekt() else {
                    return Task::none();
                };
                let Some(ort) = t.merkzettel.zettel(&id).map(|z| z.ort) else {
                    return Task::none();
                };
                let Some(rel) = ort.seite.clone() else {
                    return Task::none();
                };
                let offen = t.offen.as_ref().filter(|o| o.rel == rel).map(|o| &o.seite);
                let s = offen.or_else(|| t.bestand.get(&rel));
                let n = s.and_then(|s| Ort::zeile(&rel, s, ort.index(s)?).n);
                self.dialog = None;
                match n {
                    Some(n) => self.zeile_oeffnen(rel, n),
                    None => self.update(Message::SeiteOeffnen(rel)),
                }
            }
            N::Alle(true) => {
                if self.dialog.is_none() && self.projekt().is_some() {
                    self.dialog = Some(Dialog::Merkzettel);
                }
                Task::none()
            }
            N::Alle(false) => {
                if self.dialog == Some(Dialog::Merkzettel) {
                    self.dialog = None;
                }
                Task::none()
            }
            N::Tippen(_) | N::Gilt(_) | N::AendernTippen(_) | N::Abbrechen | N::Suche(_) => {
                let Some(t) = self.projekt_mut() else {
                    return Task::none();
                };
                let mz = &mut t.merkzettel;
                match n {
                    N::Tippen(a) => mz.entwurf.perform(a),
                    N::Gilt(g) => mz.gilt = Some(g),
                    N::AendernTippen(a) => {
                        if let Some((_, c)) = mz.aendern.as_mut() {
                            c.perform(a);
                        }
                    }
                    N::Abbrechen => mz.aendern = None,
                    N::Suche(s) => mz.suche = s,
                    _ => {}
                }
                Task::none()
            }
        }
    }
}
