//! Inspektor (rechte Spalte, Task 27): Reiter „Unsicher · n“, „Merkzettel“, „Zeile“, „Nachschlagen“
//! (Task 32, [`crate::nachschlagen`]), dann die Reiter der eingeschalteten Zusätze (Einträge, Kurzschrift …);
//! ohne gewählte Zeile „Seite“.
//!
//! * In **Prüfen** steht der Inspektor immer rechts neben der Abschrift, in **Abschreiben**
//!   nur, wenn das Werkzeug „Inspektor“ an ist ([`sichtbar`]).
//! * Die „gewählte Zeile“ ist `OffeneSeite::auswahl` (die Schreibmarke der Spiegelseite
//!   folgt ihr), die gewählte Stelle `OffeneSeite::stelle` (Index in `unsicher`).
//! * Jede Aktion, die die Seite ändert, übernimmt vorher die offene Zeile der Spiegelseite
//!   bzw. das Feld der Liste (gelingt das nicht, geschieht nichts: kein Getipptes geht
//!   verloren, [`App::inspektor_bereit`]) und ist ein eigener Rückgängig-Schritt über den
//!   zentralen Änderungsweg; Eingabefelder (Lage, Lesarten, Seitenangaben) bündeln
//!   ihre Tasten zu einem Schritt.
//! * „n zu prüfen“ ([`zu_pruefen`]) zählt die offenen unsicheren Stellen (ohne Kurzschrift)
//!   auf ungeprüften Seiten, für die offene Seite sofort (nicht erst nach dem Speichern).
//!   Ein Klick ([`InspektorNachricht::ZuPruefenKlick`]) geht zur nächsten Stelle der Seite,
//!   nach der letzten zur nächsten ungeprüften Seite mit Stellen.
//!
//! **Kurzschrift liest nur ein Mensch:** Der Inspektor zeigt von einer Kurzschrift-Stelle
//! nie eine Lesung und setzt nie eine ein (siehe [`crate::inspektor_unsicher`]).

use std::collections::BTreeMap;

use iced::widget::{Column, Row, button, column, container, row, scrollable, space, text};
use iced::{Alignment, Element, Length, Task};
use lesepult_kern::ids;
use lesepult_kern::kurzschrift::{ist_kurz_u, stellen_zahl};
use lesepult_kern::seite::{Seite, SeitenStand};
use lesepult_kern::uebersicht::seite_kurz;
use lesepult_kern::zeilenmodell::geaenderte_woerter;
use lesepult_kern::zusatz::ZusatzId;
use serde_json::Value;

use crate::app::{App, Message, Schliessen, Workspace};
use crate::band::{kuerzen, wortbreite};
use crate::inspektor_seite::SeitenFeld;
use crate::ohne_foto::Angabe;
use crate::projekt::ProjektTab;
use crate::pruefen::OffeneSeite;
use crate::zusaetze::kontext::Kontext;
use gestalt::{hinweis, pfad, stil, symbol, symbole};

/// Breite der Spalte, solange niemand sie zieht.
pub const BREITE: f32 = 340.0;
const BREITE_MIN: f32 = 280.0;
const BREITE_MAX: f32 = 760.0;
/// Der Griff am linken Rand (für Tests).
pub const GRIFF: iced::widget::Id = iced::widget::Id::new("spalte-griff");

/// Tooltip von Ansicht › „Inspektor“ (Abschreiben).
pub const WERKZEUG_TIPP: sprache::Wort = sprache::Wort::neu(
    "Rechte Spalte mit unsicheren Stellen, Merkzetteln, Nachschlagen und den Zusätzen ein- oder ausblenden",
    "Show or hide the right-hand column with unclear passages, notes, reference and the add-ons",
);
/// Tooltip von „Nächste →“.
pub const NAECHSTE_TIPP: sprache::Wort = sprache::Wort::neu(
    "Zur nächsten unsicheren Stelle, nach der letzten auf die nächste ungeprüfte Seite (n)",
    "To the next unclear passage, after the last one to the next unreviewed page (n)",
);
/// Meldung, wenn die Seite keine Stelle der Maschine hat.
pub const KEINE_MASCHINE: sprache::Wort = sprache::Wort::neu(
    "Keine Stelle der Maschine auf dieser Seite.",
    "No machine-marked passage on this page.",
);
/// Meldung, wenn es keine offenen Stellen mehr gibt.
pub const KEINE_STELLEN: sprache::Wort = sprache::Wort::neu(
    "Keine unsicheren Stellen mehr zu prüfen.",
    "No more unclear passages to review.",
);

/// Reiter des Inspektors. Zusätze bringen eigene Reiter mit (`Zusatz(id)`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InspektorReiter {
    /// „Unsicher · n“.
    Unsicher,
    /// „Merkzettel“ ([`crate::merkzettel`]).
    Merkzettel,
    /// „Zeile“: einfügen, löschen, Quelltext, Lage.
    Zeile,
    /// „Nachschlagen“ (Task 32, [`crate::nachschlagen`]).
    Nachschlagen,
    /// Angaben zur Seite (ohne gewählte Zeile).
    Seite,
    /// Reiter eines Zusatzes.
    Zusatz(ZusatzId),
}

/// Nachrichten des Inspektors (`Message::Inspektor`). „Zeile darunter“, „Zeile löschen“
/// und die Rückfrage dazu sind die Nachrichten der Zeilen (`Message::ZeileDarunter`,
/// `Message::ZeileLoeschen`, `Message::ZeileLoeschenBestaetigt`, Task 25a).
#[derive(Debug, Clone)]
pub enum InspektorNachricht {
    /// Einen Reiter wählen.
    Reiter(InspektorReiter),
    /// Werkzeug „Inspektor“ (Abschreiben): ein- und ausblenden.
    Umschalten,
    // ---------- Unsicher ----------
    /// Stelle `k` (Index in `unsicher`) der gewählten Zeile wählen.
    StelleWaehlen(usize),
    /// Lesart `j` der gewählten Stelle übernehmen.
    LesartUebernehmen(usize),
    /// Eingabe „Andere Lesung“.
    EigeneLesung(String),
    /// „Übernehmen“: die eigene Lesung, ohne Eingabe die erste Lesart.
    EigeneUebernehmen,
    /// Einen Namen aus der Hausgeschichte ankreuzen.
    HausnameWaehlen(Hausnamenwahl),
    /// „Diesen Namen übernehmen“.
    HausnameUebernehmen,
    /// „Unsicher lassen“: Prüfer unsicher.
    UnsicherLassen,
    /// „⋯“ › „falsch gelesen“ / „nicht falsch“.
    FalschUmschalten,
    /// „⋯“ › „ich bin mir doch sicher“ / „ich bin mir auch unsicher“.
    PrueferUmschalten,
    /// „Details“ › Lesarten (durch `|` getrennt).
    LesartenFeld(String),
    /// Menü „⋯“ auf und zu.
    MenueUmschalten,
    /// „Details“ auf und zu.
    DetailsUmschalten,
    /// „n zu prüfen“ und „Nächste →“: nächste Stelle, nach der letzten die nächste Seite.
    ZuPruefenKlick,
    /// „Nächste Maschinen-Stelle“ (Zusatz KI-Lesung): wie „Nächste →“, aber nur über Stellen
    /// ohne `maschine: false`, rundum auf dieser Seite.
    NaechsteMaschine,
    // ---------- Zeile ----------
    /// „Ersetzen in Zeilen …“: öffnet die Suche mit dem gewählten Wort (Task 30).
    ErsetzenInZeilen,
    /// „Quelltext“ auf und zu (je Projekt gemerkt).
    QuelltextUmschalten,
    /// Eingabe im Quelltext der Zeile.
    Quelltext(iced::widget::text_editor::Action),
    /// „Auswahl unsicher“ im Quelltext.
    AuswahlUnsicher,
    /// „Verwerfen“ / „Neu laden“: den Quelltext des Tabs auf die Zeile der Seite setzen
    /// (ungespeicherter Text im Feld fällt weg).
    QuelltextVerwerfen(u64),
    /// „Lage“ auf und zu.
    LageUmschalten,
    /// Lage: Zeilenmitte `y`.
    ZeileY(String),
    /// Lage: Anfang `x` der Stelle `k`.
    StelleX(usize, String),
    // ---------- Seite ----------
    /// Überschrift oder Seitentyp.
    SeitenFeld(SeitenFeld, String),
    /// Spaltenanfänge als Text („0.40, 0.63“).
    StoppsGeaendert(String),
    /// „Quelle angeben“ auf- und zuklappen (Seiten mit Foto).
    QuelleUmschalten,
    /// Archiv, Signatur oder Link der Seite.
    Quelle(Angabe, String),
}

/// Ein Eingabefeld, dessen Text nicht eins zu eins in der Seite steht (Zahlen, Listen).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Puffer {
    /// Zeilenmitte der Zeile.
    Y(usize),
    /// Anfang der Stelle (Zeile, Stelle).
    X(usize, usize),
    /// Lesarten der Stelle (Zeile, Stelle).
    Lesarten(usize, usize),
    /// Spaltenanfänge der Seite.
    Stopps,
}

/// Der Quelltext der gewählten Zeile im Reiter „Zeile“.
#[derive(Debug, Clone)]
pub struct QuelltextPuffer {
    /// Seite, zu der der Puffer gehört.
    pub rel: String,
    pub zeile: usize,
    /// id der Zeile (bleibt beim Neunummerieren).
    pub id: Option<String>,
    pub inhalt: iced::widget::text_editor::Content,
    /// Text der Zeile in der Seite, zu dem `inhalt` zuletzt passte.
    pub basis: String,
    /// Text der Zeile, als das Bearbeiten im Quelltext begann (für das Wortpaar an die
    /// Zusätze, wenn es endet); Änderungen von außen schieben ihn mit.
    pub start: String,
    /// Die Zeile wurde von außen geändert, während im Feld ungespeicherter Text steht
    /// (R79; gemeldet, das Feld übernimmt nichts mehr bis „Neu laden“).
    pub veraltet: bool,
}

/// Ein angekreuzter Name und die Stelle, für die er gilt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hausnamenwahl {
    pub zeile: usize,
    pub k: usize,
    /// `stelle` des Eintrags, wie sie beim Ankreuzen dastand.
    pub stelle: String,
    pub name: String,
}

/// Zustand des Inspektors einer offenen Seite (nichts davon steht in der Seite).
#[derive(Debug, Clone, Default)]
pub struct InspektorZustand {
    /// Eingabe „Andere Lesung“.
    pub eigene: String,
    /// Angekreuzter Name aus der Hausgeschichte.
    pub hausname: Option<Hausnamenwahl>,
    /// Menü „⋯“ offen.
    pub menue: bool,
    /// „Details“ offen.
    pub details: bool,
    /// „Lage“ offen.
    pub lage: bool,
    /// „Quelle angeben“ offen.
    pub quelle: bool,
    /// Eingabepuffer: Text und der Wert in der Seite, zu dem er gehört. Gezeigt wird der
    /// Text nur, solange die Seite noch diesen Wert hat (nach Rückgängig, einer anderen
    /// Zeile usw. gilt wieder die Seite).
    pub puffer: BTreeMap<Puffer, (String, Value)>,
    /// Quelltext der gewählten Zeile (nur bei offenem „Quelltext“).
    pub quelltext: Option<QuelltextPuffer>,
}

impl InspektorZustand {
    /// Text eines Feldes: der Puffer, wenn er zum Wert `jetzt` gehört, sonst `aus_seite`.
    pub fn text(&self, p: Puffer, jetzt: &Value, aus_seite: impl FnOnce() -> String) -> String {
        match self.puffer.get(&p) {
            Some((t, w)) if w == jetzt => t.clone(),
            _ => aus_seite(),
        }
    }
}

/// Steht der Inspektor da? In Prüfen immer, in Abschreiben mit dem Werkzeug „Inspektor“.
pub fn sichtbar(tab: &ProjektTab) -> bool {
    tab.offen.is_some()
        && match tab.workspace {
            Workspace::Pruefen | Workspace::Eintragen => true,
            Workspace::Abschreiben => tab.inspektor_an,
            Workspace::Seiten | Workspace::Aufbereiten | Workspace::Fehlt => false,
        }
}

/// Breite beim Ziehen am linken Rand: der Zeiger steht bei `x` in einem Fenster der Breite
/// `fenster`. Für Foto und Text bleibt mindestens die Hälfte.
pub fn gezogen(x: f32, fenster: f32) -> f32 {
    let breite = fenster - x - crate::pruefen::INSPEKTOR_ABSTAND;
    breite.min(fenster / 2.0).clamp(BREITE_MIN, BREITE_MAX)
}

/// Gemerkte Breite in den Grenzen.
pub fn breite_aus(gemerkt: Option<u16>) -> f32 {
    gemerkt.map_or(BREITE, |b| f32::from(b).clamp(BREITE_MIN, BREITE_MAX))
}

/// [`breite_aus`]; in einem schmalen Fenster weniger, damit für den Text genug bleibt. Die
/// gemerkte Breite gilt wieder, sobald Platz ist.
pub fn breite_im_fenster(gemerkt: Option<u16>, fenster: f32) -> f32 {
    let breite = breite_aus(gemerkt);
    if fenster < 800.0 {
        breite.min(fenster * 0.45).max(BREITE_MIN)
    } else {
        breite
    }
}

/// Die gewählte Zeile, wenn es sie gibt.
pub fn gewaehlte_zeile(o: &OffeneSeite) -> Option<usize> {
    o.auswahl.filter(|&i| i < o.seite.zeilen_anzahl())
}

/// Offene unsichere Stellen (ohne Kurzschrift) einer Seite.
pub fn stellen_der_seite(s: &Seite) -> u32 {
    (0..s.zeilen_anzahl())
        .filter_map(|i| s.zeile(i))
        .map(|z| stellen_zahl(z) as u32)
        .sum()
}

/// „n zu prüfen“: offene unsichere Stellen auf ungeprüften Seiten; die offene Seite zählt
/// so, wie sie gerade ist.
pub fn zu_pruefen(tab: &ProjektTab) -> u32 {
    let offen = tab.offen.as_ref();
    let andere: u32 = tab
        .seiten
        .iter()
        .filter(|k| offen.is_none_or(|o| o.rel != k.pfad))
        .filter(|k| k.stand != SeitenStand::Geprueft)
        .map(|k| k.unsicher)
        .sum();
    let hier = offen
        .map(|o| seite_kurz(&o.rel, &o.seite))
        .filter(|k| k.stand != SeitenStand::Geprueft)
        .map_or(0, |k| k.unsicher);
    andere + hier
}

/// Stellen der offenen Seite und (Stellen, Seiten) der anderen ungeprüften Seiten.
fn zaehlen(tab: &ProjektTab, o: &OffeneSeite) -> (u32, u32, u32) {
    let hier = stellen_der_seite(&o.seite);
    let (mut stellen, mut seiten) = (0, 0);
    for k in tab.seiten.iter().filter(|k| k.pfad != o.rel) {
        if k.stand != SeitenStand::Geprueft && k.unsicher > 0 {
            stellen += k.unsicher;
            seiten += 1;
        }
    }
    (hier, stellen, seiten)
}

/// Text der Karte „n unsichere Stellen auf dieser und m weiteren Seiten“: `n` zählt alle
/// Stellen (diese Seite und die anderen ungeprüften), `m` die anderen Seiten mit Stellen.
pub fn karten_text(hier: u32, andere: u32, seiten: u32) -> String {
    let n = hier + andere;
    if n == 0 {
        return tr!("Keine unsicheren Stellen mehr", "No more unclear passages").into();
    }
    let stellen = if n == 1 {
        tr!("1 unsichere Stelle", "1 unclear passage").to_string()
    } else {
        trf!("{n} unsichere Stellen", "{n} unclear passages")
    };
    let weitere = if seiten == 1 {
        tr!("1 weiteren Seite", "1 more page").to_string()
    } else {
        trf!("{seiten} weiteren Seiten", "{seiten} more pages")
    };
    match (hier > 0, seiten > 0) {
        (true, true) => trf!(
            "{stellen} auf dieser und {weitere}",
            "{stellen} on this page and {weitere}"
        ),
        (true, false) => trf!("{stellen} auf dieser Seite", "{stellen} on this page"),
        (false, _) => trf!("{stellen} auf {weitere}", "{stellen} on {weitere}"),
    }
}

/// Ein Reiter über der rechten Spalte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reiter {
    pub art: InspektorReiter,
    pub titel: String,
    pub symbol: &'static str,
    /// Offene Stellen, als kleine Zahl am Symbol.
    pub zahl: usize,
}

impl Reiter {
    fn neu(art: InspektorReiter, titel: impl Into<String>, symbol: &'static str) -> Reiter {
        Reiter {
            art,
            titel: titel.into(),
            symbol,
            zahl: 0,
        }
    }
}

/// Die Reiter, die gerade zu sehen sind.
pub fn reiter(tab: &ProjektTab) -> Vec<Reiter> {
    let Some(o) = tab.offen.as_ref() else {
        return Vec::new();
    };
    // Kein fester Reiter: Er kommt aus der Suchzeile und bleibt, bis er geschlossen wird.
    let nachschlagen = tab.nachschlagen.zu_sehen().then(|| {
        Reiter::neu(
            InspektorReiter::Nachschlagen,
            tr!("Nachschlagen", "Reference"),
            symbole::BUCH,
        )
    });
    let merkzettel = Reiter {
        zahl: crate::merkzettel::zahl(tab, o),
        ..Reiter::neu(
            InspektorReiter::Merkzettel,
            tr!("Merkzettel", "Notes"),
            symbole::ZETTEL,
        )
    };
    let k = kontext(tab, o);
    if tab.workspace == Workspace::Eintragen {
        let eintraege = (tab.zusaetze.iter())
            .filter(|z| z.id() == ZusatzId::Eintraege)
            .filter_map(|z| Some((z.id(), z.inspektor(&k)?)))
            .map(|(id, r)| Reiter::neu(InspektorReiter::Zusatz(id), r.titel, r.symbol));
        return eintraege.chain([merkzettel]).chain(nachschlagen).collect();
    }
    let Some(i) = gewaehlte_zeile(o) else {
        let seite = Reiter::neu(InspektorReiter::Seite, tr!("Seite", "Page"), pfad::DOKUMENT);
        return [Some(seite), Some(merkzettel), nachschlagen]
            .into_iter()
            .flatten()
            .collect();
    };
    let mut aus = vec![
        Reiter {
            zahl: o.seite.zeile(i).map_or(0, stellen_zahl),
            ..Reiter::neu(
                InspektorReiter::Unsicher,
                tr!("Unsicher", "Unclear"),
                symbole::ICH_UNSICHER,
            )
        },
        merkzettel,
    ];
    for z in &tab.zusaetze {
        if let Some(r) = z.inspektor(&k) {
            aus.push(Reiter::neu(
                InspektorReiter::Zusatz(z.id()),
                r.titel,
                r.symbol,
            ));
        }
    }
    aus.push(Reiter::neu(
        InspektorReiter::Zeile,
        tr!("Zeile", "Line"),
        pfad::STIFT,
    ));
    // Ohne Foto gehören Quelle und „Foto ergänzen …“ zur Seite; beim Schreiben ist immer eine
    // Zeile gewählt.
    if o.ohne_foto() {
        aus.push(Reiter::neu(
            InspektorReiter::Seite,
            tr!("Seite", "Page"),
            pfad::DOKUMENT,
        ));
    }
    aus.extend(nachschlagen);
    aus
}

/// Der Reiter, der gezeigt wird: der gewählte, wenn es ihn gerade gibt, sonst der erste.
pub fn aktiver(tab: &ProjektTab) -> Option<InspektorReiter> {
    let o = tab.offen.as_ref()?;
    let liste = reiter(tab);
    liste
        .iter()
        .find(|r| r.art == o.inspektor)
        .or(liste.first())
        .map(|r| r.art)
}

fn kontext<'a>(tab: &'a ProjektTab, o: &'a OffeneSeite) -> Kontext<'a> {
    Kontext {
        projekt: &tab.projekt,
        seite: Some(o),
        workspace: tab.workspace,
    }
}

/// Die Abschnitte der Zusätze für einen Reiter.
pub(crate) fn abschnitte<'a>(
    tab: &'a ProjektTab,
    o: &'a OffeneSeite,
    reiter: InspektorReiter,
) -> Vec<Element<'a, Message>> {
    let k = kontext(tab, o);
    tab.zusaetze
        .iter()
        .filter_map(|z| z.inspektor_abschnitt(reiter, &k))
        .collect()
}

/// Überschrift eines Abschnitts.
pub(crate) fn ueberschrift<'a>(titel: &'a str) -> Element<'a, Message> {
    text(titel)
        .size(12)
        .font(stil::SANS_HALBFETT)
        .color(stil::GEDAEMPFT)
        .into()
}

/// Knopf, der einen Abschnitt auf- und zuklappt („Details ▸“).
pub(crate) fn klappe<'a>(
    titel: &'a str,
    offen: bool,
    n: InspektorNachricht,
) -> Element<'a, Message> {
    klappe_msg(titel, offen, Message::Inspektor(n))
}

/// Wie [`klappe`] mit beliebiger Nachricht (etwa eines Zusatzes).
pub(crate) fn klappe_msg<'a>(titel: &'a str, offen: bool, n: Message) -> Element<'a, Message> {
    button(
        row![
            text(titel).size(13).font(stil::SANS_HALBFETT),
            text(if offen { "▾" } else { "▸" }).size(12),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .padding([4, 6])
    .style(stil::flach)
    .on_press(n)
    .into()
}

/// Karte „n unsichere Stellen auf dieser und m weiteren Seiten · Nächste →“.
pub(crate) fn karte<'a>(tab: &'a ProjektTab, o: &'a OffeneSeite) -> Element<'a, Message> {
    let (hier, andere, seiten) = zaehlen(tab, o);
    let mut r = Row::new().spacing(8).align_y(Alignment::Center).push(
        text(karten_text(hier, andere, seiten))
            .size(13)
            .width(Length::Fill),
    );
    if hier + andere > 0 {
        r = r.push(hinweis(
            button(
                text(tr!("Nächste →", "Next →"))
                    .size(13)
                    .font(stil::SANS_HALBFETT),
            )
            .padding([4, 10])
            .style(stil::knopf)
            .on_press(Message::Inspektor(InspektorNachricht::ZuPruefenKlick)),
            NAECHSTE_TIPP.t(),
        ));
    }
    container(r)
        .padding([8, 10])
        .width(Length::Fill)
        .style(stil::hinweis_band)
        .into()
}

const REITER_SCHRIFT: f32 = 12.0;
/// Platz links und rechts eines Worts.
const REITER_RAND: f32 = 4.0;

/// Die Reiter in einer Zeile, Symbol über dem Wort, je nach Wortlänge breit.
fn reiter_leiste<'a>(
    alle: Vec<Reiter>,
    aktiv: Option<InspektorReiter>,
    spalte: f32,
) -> Element<'a, Message> {
    let platz = |r: &Reiter| wortbreite(&r.titel, REITER_SCHRIFT) + 2.0 * REITER_RAND;
    let je = (spalte - 12.0) / alle.iter().map(platz).sum::<f32>().max(1.0);
    let zeile = alle.into_iter().fold(Row::new(), |zeile, r| {
        let an = Some(r.art) == aktiv;
        let breite = platz(&r) * je;
        let farbe = if an {
            stil::BLAU_DUNKEL
        } else {
            stil::GEDAEMPFT
        };
        // Reicht die Zeile nicht für alle Namen, wird jeder etwas kürzer.
        let titel = kuerzen(&r.titel, REITER_SCHRIFT, breite - 2.0);
        let zahl: Element<'a, Message> = if r.zahl > 0 {
            container(text(r.zahl.to_string()).size(11).color(stil::BERNSTEIN))
                .padding([0, 5])
                .style(stil::zahl)
                .into()
        } else {
            space().into()
        };
        let kopf = row![
            space().width(Length::Fill),
            symbol(r.symbol, 20.0, farbe),
            container(zahl).width(Length::Fill),
        ];
        let knopf = button(
            column![
                kopf,
                text(titel)
                    .size(REITER_SCHRIFT)
                    .color(farbe)
                    .wrapping(text::Wrapping::None),
            ]
            .spacing(4)
            .width(Length::Fill)
            .align_x(Alignment::Center),
        )
        .padding(iced::Padding::ZERO.top(8).bottom(5))
        .width(Length::Fill)
        .style(stil::flach)
        .on_press(Message::Inspektor(InspektorNachricht::Reiter(r.art)));
        let strich = container(space().width(Length::Fill).height(3));
        let strich = if an {
            strich.style(stil::reiter_strich)
        } else {
            strich
        };
        zeile.push(column![knopf, strich].width(breite))
    });
    column![
        container(zeile)
            .center_x(Length::Fill)
            .style(stil::reiter_leiste),
        gestalt::linie(),
    ]
    .into()
}

/// Die Spalte des Inspektors.
pub fn ansicht<'a>(tab: &'a ProjektTab, o: &'a OffeneSeite, breite: f32) -> Element<'a, Message> {
    let aktiv = aktiver(tab);
    let inhalt: Element<'a, Message> = match aktiv {
        Some(InspektorReiter::Unsicher) => crate::inspektor_unsicher::ansicht(tab, o),
        Some(InspektorReiter::Merkzettel) => crate::merkzettel::ansicht(tab, o),
        Some(InspektorReiter::Zeile) => crate::inspektor_zeile::ansicht(tab, o),
        Some(InspektorReiter::Seite) => crate::inspektor_seite::ansicht(tab, o),
        Some(InspektorReiter::Nachschlagen) => crate::nachschlagen::ansicht(tab, o),
        Some(InspektorReiter::Zusatz(id)) => {
            let k = kontext(tab, o);
            tab.zusaetze
                .iter()
                .find(|z| z.id() == id)
                .and_then(|z| z.inspektor(&k))
                .map_or_else(
                    || space().into(),
                    |r| {
                        column![crate::aufbereiten::kurz_in_zeile::ansicht(tab, o), r.inhalt].into()
                    },
                )
        }
        None => space().into(),
    };
    container(column![
        reiter_leiste(reiter(tab), aktiv, breite),
        // Der Balken steht neben dem Inhalt, nicht darüber (sonst verdeckt er rechte
        // Knöpfe wie „+ Eintrag“; Task 35, Bildschirmfoto „Nachschlagen“).
        container(
            scrollable(container(inhalt).padding([6, 4]).width(Length::Fill))
                .direction(scrollable::Direction::Vertical(
                    scrollable::Scrollbar::new().spacing(4),
                ))
                .height(Length::Fill)
        )
        .padding([8, 12]),
    ])
    .padding(1)
    .width(Length::Fill)
    .height(Length::Fill)
    .style(stil::karte)
    .into()
}

/// Spalte für Abschnitte: Abstand zwischen den Teilen.
pub(crate) fn spalte<'a>() -> Column<'a, Message> {
    Column::new().spacing(12).width(Length::Fill)
}

// ---------- Ablauf ----------

impl App {
    /// Nachrichten des Inspektors.
    pub(crate) fn inspektor_nachricht(&mut self, n: InspektorNachricht) -> Task<Message> {
        use InspektorNachricht as N;
        match n {
            N::Reiter(r) => {
                if let Some(o) = self.navigierbar() {
                    o.inspektor = r;
                }
                Task::none()
            }
            N::Umschalten => {
                if let Some(t) = self.projekt_mut() {
                    t.inspektor_an = !t.inspektor_an;
                }
                Task::none()
            }
            N::ZuPruefenKlick => self.zu_pruefen_klick(),
            N::NaechsteMaschine => self.naechste_maschine(),
            N::StelleWaehlen(_)
            | N::LesartUebernehmen(_)
            | N::EigeneLesung(_)
            | N::EigeneUebernehmen
            | N::HausnameWaehlen(_)
            | N::HausnameUebernehmen
            | N::UnsicherLassen
            | N::FalschUmschalten
            | N::PrueferUmschalten
            | N::LesartenFeld(_)
            | N::MenueUmschalten
            | N::DetailsUmschalten => self.unsicher_nachricht(n),
            N::ErsetzenInZeilen
            | N::QuelltextUmschalten
            | N::Quelltext(_)
            | N::AuswahlUnsicher
            | N::QuelltextVerwerfen(_)
            | N::LageUmschalten
            | N::ZeileY(_)
            | N::StelleX(..) => self.zeile_nachricht(n),
            N::SeitenFeld(..) | N::StoppsGeaendert(_) | N::QuelleUmschalten | N::Quelle(..) => {
                self.seite_nachricht(n)
            }
        }
    }

    /// Bereit für eine Änderung aus dem Inspektor: offene Seite in Prüfen/Abschreiben, die
    /// Zeile der Liste übernommen, keine offene Zeile der Spiegelseite mehr (das Übernehmen
    /// lief vor jeder Nachricht; ging es nicht, steht die Meldung und der Text bleibt), keine
    /// andere Seite lädt. Gibt die Tab-Id zurück.
    pub(crate) fn inspektor_bereit(&mut self) -> Option<u64> {
        self.navigierbar()?;
        if !self.editor_uebernehmen() || self.laedt_sperrt() {
            return None;
        }
        let tab = self.projekt()?.id;
        let offen = self.navigierbar()?.spiegel.zeile.is_some();
        if offen && !self.spiegel_uebernehmen_in(tab) {
            return None;
        }
        Some(tab)
    }

    /// „n zu prüfen“ und „Nächste →“: die nächste Stelle der Seite (ohne Kurzschrift);
    /// nach der letzten die nächste ungeprüfte Seite mit Stellen (in der Reihenfolge der
    /// Seitenübersicht, rundum), dort die erste Stelle; gibt es keine, rundum auf dieser
    /// Seite.
    fn zu_pruefen_klick(&mut self) -> Task<Message> {
        let Some(o) = self.navigierbar() else {
            return Task::none();
        };
        // Stellen ohne Kurzschrift in Textreihenfolge; ohne gewählte Stelle zählen die der
        // gewählten Zeile mit (nach „Übernehmen“ geht es in derselben Zeile weiter).
        let orte = stellen_orte(&o.seite);
        let nach = |z: &&(usize, usize)| match (o.auswahl, o.stelle) {
            (None, _) => true,
            (Some(i), None) => z.0 >= i,
            (Some(i), Some(k)) => **z > (i, k),
        };
        if let Some(&(i, k)) = orte.iter().find(nach) {
            return self.navigieren(move |o| {
                o.auswahl = Some(i);
                o.stelle = Some(k);
            });
        }
        let erste = orte.first().copied();
        let rel = o.rel.clone();
        let Some(t) = self.projekt_mut() else {
            return Task::none();
        };
        let pos = t.seiten.iter().position(|k| k.pfad == rel).unwrap_or(0);
        let (vorn, hinten) = t.seiten.split_at((pos + 1).min(t.seiten.len()));
        let andere = hinten
            .iter()
            .chain(vorn)
            .find(|k| {
                k.pfad != rel
                    && k.fehler.is_none()
                    && k.stand != SeitenStand::Geprueft
                    && k.unsicher > 0
            })
            .map(|k| k.pfad.clone());
        match (andere, erste) {
            (Some(neu), _) => {
                t.stelle_nach_oeffnen = Some(neu.clone());
                let tab = t.id;
                self.nach_speichern(Schliessen::Wechseln { tab, rel: neu })
            }
            (None, Some((i, k))) => self.navigieren(move |o| {
                o.auswahl = Some(i);
                o.stelle = Some(k);
            }),
            (None, None) => {
                self.melden(KEINE_STELLEN.t(), false, None);
                Task::none()
            }
        }
    }

    /// „Nächste Maschinen-Stelle“: die nächste unsichere Stelle (ohne Kurzschrift) nach der
    /// gewählten, die nicht nur vom Prüfer stammt (`maschine: false`), rundum auf dieser
    /// Seite (wie „Nächste →“ in der Reihenfolge des Textes).
    fn naechste_maschine(&mut self) -> Task<Message> {
        let Some(o) = self.navigierbar() else {
            return Task::none();
        };
        let orte: Vec<(usize, usize)> = stellen_orte(&o.seite)
            .into_iter()
            .filter(|&(i, k)| {
                o.seite
                    .zeile(i)
                    .and_then(|z| z.get("unsicher"))
                    .and_then(Value::as_array)
                    .and_then(|l| l.get(k))
                    .and_then(Value::as_object)
                    .is_some_and(|u| u.get("maschine") != Some(&Value::Bool(false)))
            })
            .collect();
        let nach = |z: &&(usize, usize)| match (o.auswahl, o.stelle) {
            (None, _) => true,
            (Some(i), None) => z.0 >= i,
            (Some(i), Some(k)) => **z > (i, k),
        };
        let Some(&(i, k)) = orte.iter().find(nach).or(orte.first()) else {
            self.melden(KEINE_MASCHINE.t(), false, None);
            return Task::none();
        };
        self.navigieren(move |o| {
            o.auswahl = Some(i);
            o.stelle = Some(k);
        })
    }

    /// Nach jeder Nachricht: den Quelltext-Puffer an die gewählte Zeile anpassen. Er entsteht
    /// bei offenem „Quelltext“ im Reiter Zeile und bleibt, solange dieselbe Zeile gewählt ist.
    ///
    /// * Ändert sich die Zeile von außen (Lesart, Spiegelseite, Rückgängig …) und ist im Feld
    ///   nichts ungespeichert, zeigt das Feld die neue Fassung; das Wortpaar der eigenen
    ///   Änderungen im Quelltext geht vorher an die Zusätze, das der fremden nie (es meldet
    ///   dort, wer es änderte).
    /// * Steht im Feld ungespeicherter Text, bleibt er (R79): Meldung „… inzwischen
    ///   geändert …“ mit „Neu laden“, und das Feld übernimmt nichts mehr über die neuere
    ///   Fassung, bis man neu lädt ([`InspektorNachricht::QuelltextVerwerfen`]).
    /// * Wechselt die Zeile (oder schließt „Quelltext“), geht das im Quelltext geänderte
    ///   Wortpaar an die Zusätze (`nach_wortaenderung`, nur wenn sich wirklich etwas
    ///   änderte); ungespeicherter Text steht in einer Meldung (nichts verschwindet still).
    pub(crate) fn inspektor_abgleichen(&mut self) {
        let Some(t) = self.projekt_mut() else {
            return;
        };
        let tab = t.id;
        let zeile = aktiver(t) == Some(InspektorReiter::Zeile);
        let auf = t.quelltext_offen && sichtbar(t);
        let Some(o) = t.offen.as_mut() else {
            return;
        };
        let ziel = gewaehlte_zeile(o).filter(|_| auf);
        // Dieselbe Zeile (über die id, sonst die Stelle)?
        if let (Some(q), Some(i)) = (o.inspektor_zustand.quelltext.as_ref(), ziel)
            && q.rel == o.rel
            && match &q.id {
                Some(id) => zeilen_id(o, i).as_deref() == Some(id.as_str()),
                None => q.zeile == i,
            }
        {
            let jetzt = zeilen_text(o, i);
            let n = crate::editor::zeilen_nummer(&o.seite, i);
            let Some(q) = o.inspektor_zustand.quelltext.as_mut() else {
                return;
            };
            q.zeile = i;
            if jetzt == q.basis {
                q.veraltet = false;
                return;
            }
            let offen = q.inhalt.text();
            if offen != q.basis {
                // R79: das Feld behält den Text, übernimmt aber nichts über die neuere Fassung.
                if !q.veraltet {
                    q.veraltet = true;
                    self.melden(
                        veraltet_text(&n, &offen),
                        false,
                        Some((tr!("Neu laden", "Reload"), neu_laden(tab))),
                    );
                }
                return;
            }
            let paar = eigenes_paar(q);
            q.inhalt = iced::widget::text_editor::Content::with_text(&jetzt);
            q.basis = jetzt.clone();
            q.start = jetzt;
            q.veraltet = false;
            if let Some((a, b)) = paar {
                self.wort_in_zeile(tab, i, &a, &b);
            }
            return;
        }
        // F-I5: Steht im Quelltext ungespeicherter Text und wird eine andere Zeile derselben
        // Seite gewählt, bleibt die Wahl bei seiner Zeile (wie beim Seitenwechsel): nichts
        // fällt weg, die Meldung bietet „Verwerfen“.
        if let (Some(q), Some(_)) = (o.inspektor_zustand.quelltext.as_ref(), ziel)
            && q.rel == o.rel
            && q.inhalt.text() != q.basis
            && let Some(zi) = puffer_zeile(o, q)
        {
            let offen = q.inhalt.text();
            let n = crate::editor::zeilen_nummer(&o.seite, zi);
            o.zeile_waehlen(Some(zi));
            self.melden(
                trf!(
                    "Quelltext der Zeile {n} ist nicht übernommen (Auszeichnung unvollständig oder die Zeile inzwischen geändert): „{offen}“ – erst vervollständigen oder verwerfen.", "Source text of line {n} has not been applied (markup incomplete or the line has changed in the meantime): “{offen}” – complete or discard it first."
                ),
                false,
                Some((tr!("Verwerfen", "Discard"), Message::Inspektor(InspektorNachricht::QuelltextVerwerfen(tab)))),
            );
            return;
        }
        // Der Puffer endet (oder beginnt): Wortpaar, ungespeicherten Text melden.
        let alt = o.inspektor_zustand.quelltext.take();
        if let Some(i) = ziel.filter(|_| zeile) {
            let jetzt = zeilen_text(o, i);
            o.inspektor_zustand.quelltext = Some(QuelltextPuffer {
                rel: o.rel.clone(),
                zeile: i,
                id: zeilen_id(o, i),
                inhalt: iced::widget::text_editor::Content::with_text(&jetzt),
                basis: jetzt.clone(),
                start: jetzt,
                veraltet: false,
            });
        }
        // Nur auf derselben Seite (eine andere Seite hat ihren eigenen Zustand).
        let Some(q) = alt.filter(|q| q.rel == o.rel) else {
            return;
        };
        let alte_zeile = puffer_zeile(o, &q);
        let offen = q.inhalt.text();
        if offen != q.basis {
            let text = trf!(
                "Quelltext nicht übernommen: „{offen}“",
                "Source text not applied: “{offen}”"
            );
            self.melden(text, false, None);
        }
        if let (Some(zi), Some((a, b))) = (alte_zeile, eigenes_paar(&q)) {
            self.wort_in_zeile(tab, zi, &a, &b);
        }
    }

    /// „Verwerfen“ / „Neu laden“: Der Quelltext des Tabs `tab` zeigt wieder die Zeile der
    /// Seite; ungespeicherter Text im Feld fällt weg. Das Wortpaar schon übernommener
    /// Änderungen geht vorher an die Zusätze.
    pub(crate) fn quelltext_verwerfen(&mut self, tab: u64) {
        let Some(o) = self.seite_von(tab) else {
            return;
        };
        let Some(q) = o.inspektor_zustand.quelltext.as_ref() else {
            return;
        };
        let zi = puffer_zeile(o, q);
        let paar = eigenes_paar(q);
        let jetzt = zi.map(|i| zeilen_text(o, i));
        if let Some(q) = o.inspektor_zustand.quelltext.as_mut() {
            let jetzt = jetzt.unwrap_or_else(|| q.basis.clone());
            q.inhalt = iced::widget::text_editor::Content::with_text(&jetzt);
            q.basis = jetzt.clone();
            q.start = jetzt;
            q.veraltet = false;
        }
        if let (Some(zi), Some((a, b))) = (zi, paar) {
            self.wort_in_zeile(tab, zi, &a, &b);
        }
        self.meldung = None;
    }

    /// Vor dem Verlassen einer Seite (Wechseln, Blättern, Tab oder Fenster schließen; aus
    /// [`App::nach_speichern`]): Steht im Quelltext eines der Tabs ungespeicherter Text
    /// (unvollständige Auszeichnung oder eine inzwischen geänderte Zeile), bleibt alles mit
    /// Meldung samt Text und „Verwerfen“ (`false`). Sonst geht das Wortpaar der Änderungen
    /// im Quelltext jetzt an die Zusätze (vor dem Speichern).
    pub(crate) fn quelltexte_vor_wechsel(&mut self, tabs: &[u64]) -> bool {
        for &tab in tabs {
            let Some(o) = self.seite_von(tab) else {
                continue;
            };
            let Some(q) = o.inspektor_zustand.quelltext.as_ref() else {
                continue;
            };
            let offen = q.inhalt.text();
            if offen != q.basis {
                let n = crate::editor::zeilen_nummer(&o.seite, q.zeile);
                let text = trf!(
                    "Quelltext der Zeile {n} ist nicht übernommen (Auszeichnung unvollständig oder die Zeile inzwischen geändert): „{offen}“ – erst vervollständigen oder verwerfen.",
                    "Source text of line {n} has not been applied (markup incomplete or the line has changed in the meantime): “{offen}” – complete or discard it first."
                );
                self.melden(
                    text,
                    false,
                    Some((
                        tr!("Verwerfen", "Discard"),
                        Message::Inspektor(InspektorNachricht::QuelltextVerwerfen(tab)),
                    )),
                );
                return false;
            }
            let zi = puffer_zeile(o, q);
            let paar = eigenes_paar(q);
            if let Some(q) = o.inspektor_zustand.quelltext.as_mut() {
                q.start = q.basis.clone();
            }
            if let (Some(zi), Some((a, b))) = (zi, paar) {
                self.wort_in_zeile(tab, zi, &a, &b);
            }
        }
        true
    }

    /// Das Wortpaar an `nach_wortaenderung` der Zusätze, während die Zeile `zi` gewählt ist
    /// (die Zusätze lesen die bearbeitete Zeile aus der Wahl); danach gilt die Wahl wieder.
    pub(crate) fn wort_in_zeile(&mut self, tab: u64, zi: usize, alt: &str, neu: &str) {
        let Some(o) = self.seite_von(tab) else {
            return;
        };
        let (auswahl, stelle) = (o.auswahl, o.stelle);
        o.auswahl = Some(zi);
        self.wort_geaendert(tab, zi, alt, neu);
        if let Some(o) = self.seite_von(tab) {
            o.auswahl = auswahl;
            o.stelle = stelle;
        }
    }
}

/// Alle unsicheren Stellen ohne Kurzschrift (Zeile, Index in `unsicher`) in
/// Textreihenfolge; leere (`null`) Einträge zählen nicht.
pub fn stellen_orte(s: &Seite) -> Vec<(usize, usize)> {
    let mut aus = Vec::new();
    for i in 0..s.zeilen_anzahl() {
        let Some(l) = s
            .zeile(i)
            .and_then(|z| z.get("unsicher"))
            .and_then(Value::as_array)
        else {
            continue;
        };
        let kurz = s
            .zeile(i)
            .map(lesepult_kern::kurzschrift::kurz_eintraege)
            .unwrap_or_default();
        for (k, u) in l.iter().enumerate() {
            if u.as_object().is_some_and(|u| !ist_kurz_u(u))
                && !kurz.get(k).copied().unwrap_or(false)
            {
                aus.push((i, k));
            }
        }
    }
    aus
}

/// Meldung, wenn die Zeile von außen geändert wurde, während im Quelltext ungespeicherter
/// Text steht (R79).
pub fn veraltet_text(n: &str, offen: &str) -> String {
    trf!(
        "Zeile {n} wurde inzwischen geändert – der Quelltext im Inspektor ist nicht übernommen: „{offen}“. „Neu laden“ zeigt die neue Fassung (der Text im Feld fällt weg).",
        "Line {n} has changed in the meantime – the source text in the inspector has not been applied: “{offen}”. “Reload” shows the new version (the text in the field is lost)."
    )
}

fn neu_laden(tab: u64) -> Message {
    Message::Inspektor(InspektorNachricht::QuelltextVerwerfen(tab))
}

/// Das Wortpaar der Änderungen im Quelltext (`start` → `basis`); keins, wenn nichts anders
/// ist (der Kern liefert für gleiche Texte sonst das letzte Wort doppelt).
fn eigenes_paar(q: &QuelltextPuffer) -> Option<(String, String)> {
    if q.start == q.basis {
        return None;
    }
    geaenderte_woerter(&q.start, &q.basis).filter(|(a, b)| a != b)
}

/// Die Zeile des Puffers in der Seite (über die id, sonst die Stelle).
fn puffer_zeile(o: &OffeneSeite, q: &QuelltextPuffer) -> Option<usize> {
    match &q.id {
        Some(id) => ids::zeile_nach_id(&o.seite, id),
        None => (q.zeile < o.seite.zeilen_anzahl()).then_some(q.zeile),
    }
}

/// Text der Zeile `i` (leer, wenn es ihn nicht gibt).
pub(crate) fn zeilen_text(o: &OffeneSeite, i: usize) -> String {
    o.seite
        .zeile(i)
        .and_then(|z| z.get("text"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned()
}

/// id der Zeile `i`.
fn zeilen_id(o: &OffeneSeite, i: usize) -> Option<String> {
    o.seite
        .zeile(i)
        .and_then(|z| z.get("id"))
        .and_then(Value::as_str)
        .map(str::to_owned)
}
