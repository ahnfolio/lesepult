//! Workspace „Seiten“ (Entwurf „Seiten“): Kacheln je Band/Ordner, Filter, Suche, rechts
//! die Vorschau-Karte; umschaltbar auf Karten mit Vorschaubild.
//!
//! Nur Anzeige: Die Ansicht liest nie von der Platte (Vorschaubilder kommen aus dem
//! `Bildspeicher`) und setzt nie einen Stand. Kleine Erklärungen stehen nur im Tooltip.

use std::collections::BTreeSet;

use iced::widget::{
    Column, Row, button, column, container, image, mouse_area, progress_bar, responsive, row,
    scrollable, space, stack, text, text_input,
};
use iced::{Alignment, ContentFit, Element, Length, Padding, Theme, mouse};
use lesepult_kern::ort::Muster;
use lesepult_kern::seite::{Seite, SeitenStand};
use lesepult_kern::uebersicht::SeiteKurz;

use crate::app::Message;
use crate::bildspeicher::Bildspeicher;
use crate::neu::NeuNachricht;
use crate::ohne_foto;
use crate::projekt::{NICHT_GELESEN, ProjektTab, seite_leer};
use crate::zusaetze::SeitenZahl;
use gestalt::{halbfett, hinweis, info, klein, mono, pfad, stil, symbol, t};

/// Filter der Seitenübersicht.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeitenFilter {
    Alle,
    Offen,
    Bearbeitung,
    Geprueft,
    /// Unsichere Stellen oder Fragen auf der Seite.
    MitHinweis,
}

impl SeitenFilter {
    pub const ALLE: [SeitenFilter; 5] = [
        SeitenFilter::Alle,
        SeitenFilter::Offen,
        SeitenFilter::Bearbeitung,
        SeitenFilter::Geprueft,
        SeitenFilter::MitHinweis,
    ];

    pub fn name(self) -> &'static str {
        match self {
            SeitenFilter::Alle => tr!("Alle", "All"),
            SeitenFilter::Offen => tr!("Offen", "Open"),
            SeitenFilter::Bearbeitung => tr!("In Bearbeitung", "In progress"),
            SeitenFilter::Geprueft => tr!("Geprüft", "Reviewed"),
            SeitenFilter::MitHinweis => tr!("Mit Hinweis", "With remark"),
        }
    }

    /// Passt die Seite zum Filter? Nicht lesbare Seiten zeigt nur „Alle“.
    pub fn passt(self, k: &SeiteKurz, ki: &BTreeSet<&str>) -> bool {
        if k.fehler.is_some() {
            return self == SeitenFilter::Alle;
        }
        match self {
            SeitenFilter::Alle => true,
            SeitenFilter::Offen => k.stand == SeitenStand::Offen,
            SeitenFilter::Bearbeitung => k.stand == SeitenStand::Bearbeitung,
            SeitenFilter::Geprueft => k.stand == SeitenStand::Geprueft,
            SeitenFilter::MitHinweis => hat_hinweis(k, ki),
        }
    }
}

/// Hinweis (Punkt an der Kachel): unsichere Stellen oder ein offener Merkzettel der KI (`ki`,
/// [`crate::merkzettel::Merkzettel::seiten_mit_ki`]).
pub fn hat_hinweis(k: &SeiteKurz, ki: &BTreeSet<&str>) -> bool {
    k.unsicher > 0 || ki.contains(k.pfad.as_str())
}

/// Passt die Seite zur Suche? Jedes Wort muss in Überschrift, Bild, Fotonummer, Pfad
/// oder Jahren vorkommen (ohne Groß/Klein).
pub fn passt_suche(k: &SeiteKurz, suche: &str) -> bool {
    let mut heu = format!("{} {} {} {}", k.kopf, k.bild, k.pfad, fotonummer(k));
    if let Some((a, b)) = &k.jahre {
        heu.push_str(&format!(" {a} {b}"));
    }
    let heu = heu.to_lowercase();
    suche
        .to_lowercase()
        .split_whitespace()
        .all(|w| heu.contains(w))
}

/// Die Seiten, die Filter und Suche zeigen, in der Reihenfolge der Seitendateien.
pub fn sichtbare(tab: &ProjektTab) -> Vec<&SeiteKurz> {
    let ki = tab.merkzettel.seiten_mit_ki();
    tab.seiten
        .iter()
        .filter(|k| tab.filter.passt(k, &ki))
        .filter(|k| passt_suche(k, &tab.seiten_suche))
        .collect()
}

/// Fotonummer für die Kachel: die letzte Ziffernfolge im Bildnamen (sonst im
/// Dateinamen) ohne führende Nullen („DSC04594“ → „4594“); ohne Ziffern der Name.
pub fn fotonummer(k: &SeiteKurz) -> String {
    let quelle = if k.bild.is_empty() {
        k.pfad.as_str()
    } else {
        k.bild.as_str()
    };
    let name = quelle.rsplit('/').next().unwrap_or(quelle);
    let stamm = match name.rfind('.') {
        Some(i) if i > 0 => &name[..i],
        _ => name,
    };
    let ende = stamm.rfind(|c: char| c.is_ascii_digit());
    let Some(ende) = ende else {
        return stamm.to_string();
    };
    let anfang = stamm[..=ende]
        .rfind(|c: char| !c.is_ascii_digit())
        .map_or(0, |i| i + 1);
    let ziffern = stamm[anfang..=ende].trim_start_matches('0');
    if ziffern.is_empty() {
        "0".into()
    } else {
        ziffern.into()
    }
}

/// Wert einer römischen Zahl (nur `I V X L C D M`), sonst `None`.
fn roemisch(s: &str) -> Option<u32> {
    if s.is_empty() {
        return None;
    }
    let wert = |c| match c {
        'I' => Some(1),
        'V' => Some(5),
        'X' => Some(10),
        'L' => Some(50),
        'C' => Some(100),
        'D' => Some(500),
        'M' => Some(1000),
        _ => None,
    };
    let werte: Vec<u32> = s.chars().map(wert).collect::<Option<_>>()?;
    let mut summe = 0;
    for (i, w) in werte.iter().enumerate() {
        if werte.get(i + 1).is_some_and(|n| n > w) {
            summe -= *w as i64;
        } else {
            summe += *w as i64;
        }
    }
    let wert = u32::try_from(summe)
        .ok()
        .filter(|w| (1..4000).contains(w))?;
    // Nur die kanonische Schreibweise zählt („IIII“, „VX“, „IC“ sind keine Bände).
    (roemisch_schreiben(wert) == s).then_some(wert)
}

/// Kanonische römische Schreibweise von 1 bis 3999.
fn roemisch_schreiben(mut n: u32) -> String {
    const STUFEN: [(u32, &str); 13] = [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    let mut aus = String::new();
    for (wert, zeichen) in STUFEN {
        while n >= wert {
            aus.push_str(zeichen);
            n -= wert;
        }
    }
    aus
}

/// Breite einer Karte samt Abstand (200 + 12).
const KARTE_SPALTE: f32 = 212.0;
/// Höhe einer Karte samt Abstand (Bild 150, Text etwa 100, Abstand 12).
const KARTE_REIHE: f32 = 262.0;
/// Rand links und rechts der Kartenliste (40 + 16).
const KARTEN_RAND: f32 = 56.0;
/// Geschätzte Höhe des Kopfes über den Karten (Titel, Chips, Suche).
const KARTEN_KOPF: f32 = 160.0;
/// Vor dem ersten Scrollen (ohne Maße) so viele Karten.
const KARTEN_ANFANG: usize = 24;

/// Welche Karten (Index in [`sichtbare`]) im gescrollten Ausschnitt `oben`, `hoehe`,
/// `breite` liegen, mit einer Reihe Vorlauf davor (Task-20-Review c).
///
/// Einfache Schätzung: feste Kartengröße, Spalten aus der Breite, Kopf und
/// Abschnittsüberschriften nur grob (die Überschriften verschieben die echten Karten
/// nach unten; die Reihe Vorlauf fängt das auf). Ohne Maße die ersten 24.
pub fn karten_fenster(oben: f32, hoehe: f32, breite: f32, anzahl: usize) -> std::ops::Range<usize> {
    if !(hoehe > 0.0 && breite > 0.0) {
        return 0..anzahl.min(KARTEN_ANFANG);
    }
    let spalten = (((breite - KARTEN_RAND + 12.0) / KARTE_SPALTE).floor() as usize).max(1);
    let erste = ((oben - KARTEN_KOPF).max(0.0) / KARTE_REIHE).floor() as usize;
    let reihen = (hoehe / KARTE_REIHE).ceil() as usize + 1;
    let start = erste.saturating_sub(1).saturating_mul(spalten).min(anzahl);
    let ende = (erste + reihen).saturating_mul(spalten).min(anzahl);
    start..ende.max(start)
}

/// Sortierschlüssel einer Gruppe: Bände nach römischem Wert, andere Ordner danach (in
/// der Reihenfolge der Seitendateien, beim Sortieren zählt nur die erste Stelle).
pub fn gruppen_folge(gruppe: &str) -> (u32, String) {
    (roemisch(gruppe).unwrap_or(u32::MAX), gruppe.to_string())
}

/// Ist die Gruppe ein nummerierter Band („VI“)?
pub fn ist_band(gruppe: &str) -> bool {
    roemisch(gruppe).is_some()
}

/// Überschrift einer Gruppe: „Band VI“ für einen Band, sonst der Ordnername.
pub fn gruppen_titel(gruppe: &str) -> String {
    match roemisch(gruppe) {
        Some(_) => trf!("Band {gruppe}", "Volume {gruppe}"),
        None => gruppe.to_string(),
    }
}

/// Größe eines Abschnitts in einer großen Gruppe (wie der Entwurf: 4600–4619).
const ABSCHNITT: u64 = 20;

/// Abschnitte der Übersicht: je Band/Ordner einer; Gruppen mit mehr als 20 Seiten in
/// Abschnitte zu 20 Fotonummern („Heft 1 · 4588–4599“).
pub fn abschnitte<'a>(seiten: &[&'a SeiteKurz]) -> Vec<(String, Vec<&'a SeiteKurz>)> {
    let mut gruppen: Vec<(&str, Vec<&SeiteKurz>)> = Vec::new();
    for k in seiten {
        match gruppen.iter_mut().find(|(g, _)| *g == k.gruppe) {
            Some((_, l)) => l.push(k),
            None => gruppen.push((&k.gruppe, vec![k])),
        }
    }
    gruppen.sort_by_key(|(g, _)| gruppen_folge(g).0);
    let mut aus = Vec::new();
    for (g, l) in gruppen {
        let titel = gruppen_titel(g);
        if l.len() <= ABSCHNITT as usize {
            aus.push((titel, l));
            continue;
        }
        let mut teile: Vec<(Option<u64>, Vec<&SeiteKurz>)> = Vec::new();
        for (i, k) in l.into_iter().enumerate() {
            let block = fotonummer(k)
                .parse::<u64>()
                .map_or(i as u64 / ABSCHNITT + u64::MAX / 2, |n| n / ABSCHNITT);
            match teile.last_mut() {
                Some((Some(b), t)) if *b == block => t.push(k),
                _ => teile.push((Some(block), vec![k])),
            }
        }
        for (_, t) in teile {
            let (a, b) = (fotonummer(t[0]), fotonummer(t[t.len() - 1]));
            let bereich = if a == b { a } else { format!("{a}–{b}") };
            let titel = if titel.is_empty() {
                bereich
            } else {
                format!("{titel} · {bereich}")
            };
            aus.push((titel, t));
        }
    }
    aus
}

/// Zahl mit Einheit: „1 Seite“, „3 Seiten“.
pub(crate) fn anzahl(n: usize, eins: &str, mehr: &str) -> String {
    if n == 1 {
        format!("1 {eins}")
    } else {
        format!("{n} {mehr}")
    }
}

/// Inhalt des Workspace „Seiten“.
pub fn ansicht<'a>(tab: &'a ProjektTab, bilder: &'a Bildspeicher) -> Element<'a, Message> {
    responsive(move |platz| ansicht_in(tab, bilder, platz.width)).into()
}

fn ansicht_in<'a>(
    tab: &'a ProjektTab,
    bilder: &'a Bildspeicher,
    breite: f32,
) -> Element<'a, Message> {
    let sichtbar = sichtbare(tab);
    let mut links = Column::new().spacing(14).push(kopf(tab, breite < SCHMAL));
    if let Some((fertig, gesamt)) = tab.laedt {
        links = links.push(
            row![
                t(trf!(
                    "Seiten werden gelesen: {fertig} von {gesamt}",
                    "Reading pages: {fertig} of {gesamt}"
                ))
                .style(stil::text2),
                progress_bar(0.0..=gesamt.max(1) as f32, fertig as f32)
                    .style(stil::fortschritt)
                    .length(220)
                    .girth(6),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        );
    }
    if !tab.ladefehler.is_empty() {
        links = links.push(ladefehler_band(tab));
    }
    if !tab.konfliktkopien.is_empty() {
        links = links.push(konflikt_band(tab));
    }
    for (titel, seiten) in abschnitte(&sichtbar) {
        if !titel.is_empty() {
            links = links.push(container(halbfett(titel, 16)).padding(Padding {
                top: 8.0,
                ..Padding::ZERO
            }));
        }
        let ki = tab.merkzettel.seiten_mit_ki();
        let elemente = seiten.into_iter().map(|k| {
            let gewaehlt = tab.gewaehlt.as_deref() == Some(k.pfad.as_str());
            if tab.karten {
                karte(tab, bilder, k, gewaehlt)
            } else {
                kachel(k, gewaehlt, hat_hinweis(k, &ki))
            }
        });
        links = links.push(
            Row::with_children(elemente)
                .spacing(if tab.karten { 12 } else { 8 })
                .wrap(),
        );
    }
    if sichtbar.is_empty() && tab.laedt.is_none() && !tab.seiten.is_empty() {
        links = links.push(
            t(tr!(
                "Keine Seite passt zu Filter und Suche.",
                "No page matches filter and search."
            ))
            .style(stil::text2),
        );
    }
    let links = scrollable(container(links).padding(Padding {
        top: 28.0,
        right: 16.0,
        bottom: 28.0,
        left: 40.0,
    }))
    .on_scroll(|v| Message::SeitenGescrollt {
        oben: v.absolute_offset().y,
        hoehe: v.bounds().height,
        breite: v.bounds().width,
    })
    .width(Length::Fill)
    .height(Length::Fill);
    if breite < OHNE_VORSCHAU {
        return links.into();
    }
    let rechts = container(vorschau_karte(tab, bilder))
        .width(340)
        .padding(Padding {
            top: 28.0,
            right: 40.0,
            bottom: 28.0,
            left: 8.0,
        });
    row![links, rechts].height(Length::Fill).into()
}

/// Unter dieser Breite stehen Titel, Filter, Suche und Knöpfe untereinander.
const SCHMAL: f32 = 1080.0;
/// Unter dieser Breite entfällt die Vorschau rechts; ein Doppelklick öffnet die Seite.
pub(crate) const OHNE_VORSCHAU: f32 = 760.0;

/// Titel, Zahl der Seiten, Filter-Chips, Legende (Tooltip), Suche, Kacheln/Karten.
fn kopf(tab: &ProjektTab, schmal: bool) -> Element<'_, Message> {
    let gesamt = tab
        .laedt
        .map_or(tab.seiten.len(), |(_, g)| g.max(tab.seiten.len()));
    let titel = column![
        halbfett(tab.projekt.titel.as_str(), 28),
        t(anzahl(gesamt, tr!("Seite", "page"), tr!("Seiten", "pages"))).style(stil::text2),
    ]
    .spacing(6)
    .width(Length::Fill);
    let mut chips = Row::new().spacing(8).align_y(Alignment::Center);
    let ki = tab.merkzettel.seiten_mit_ki();
    for f in SeitenFilter::ALLE {
        let zahl = tab.seiten.iter().filter(|k| f.passt(k, &ki)).count();
        chips = chips.push(
            button(
                row![
                    t(f.name()),
                    text(zahl.to_string())
                        .size(13)
                        .font(stil::SANS)
                        .style(stil::gedaempft)
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([6, 14])
            .style(stil::filter(tab.filter == f))
            .on_press(Message::SeitenFilter(f)),
        );
    }
    chips = chips.push(info(
        tr!("Punkt: Hinweis (unsichere Stellen oder Fragen). Haken: geprüft. Warnzeichen: Seite nicht lesbar. Doppelklick öffnet die Seite.", "Dot: remark (unclear passages or questions). Check mark: reviewed. Warning sign: page not readable. Double-click opens the page."),
    ));
    let suche = text_input(
        tr!("Bild, Überschrift oder Jahr", "Image, heading or year"),
        &tab.seiten_suche,
    )
    .on_input(Message::SeitenSuche)
    .padding([7, 10])
    .size(14)
    .font(stil::SANS)
    .width(280)
    .style(stil::suchfeld);
    let umschalter = row![
        hinweis(
            button(t(tr!("Kacheln", "Tiles")))
                .padding([6, 14])
                .style(stil::filter(!tab.karten))
                .on_press(Message::SeitenKarten(false)),
            tr!(
                "Kleine Kacheln mit Fotonummer",
                "Small tiles with photo number"
            ),
        ),
        hinweis(
            button(t(tr!("Karten", "Cards")))
                .padding([6, 14])
                .style(stil::filter(tab.karten))
                .on_press(Message::SeitenKarten(true)),
            tr!(
                "Karten mit Vorschaubild, Überschrift und Zahlen",
                "Cards with preview image, heading and numbers"
            ),
        ),
    ]
    .spacing(4);
    let fotos: Option<Element<'_, Message>> = match &tab.projekt.fotos {
        None => Some((
            tr!("Fotoordner wählen …", "Choose photo folder …"),
            tr!("Lesepult kennt den Ordner mit den Fotos dieses Projekts auf diesem Rechner noch nicht", "Lesepult does not yet know the folder with this project’s photos on this computer"),
            NeuNachricht::OrdnerWaehlen,
        )),
        Some(_) => Some((
            tr!("Neue Fotos einlesen", "Import new photos"),
            tr!("Legt für Fotos ohne Seite eine an; vorhandene Seiten bleiben unverändert", "Creates a page for photos without one; existing pages stay unchanged"),
            NeuNachricht::Einlesen,
        )),
    }
    .map(|(wort, tipp, n)| {
        hinweis(
            button(t(wort))
                .padding([6, 14])
                .style(stil::knopf)
                .on_press(Message::Neu(n)),
            tipp,
        )
    });
    let ohne_foto = (tab.projekt.muster == Muster::Frei).then(|| {
        hinweis(
            button(t(ohne_foto::KNOPF.t()))
                .padding([6, 14])
                .style(stil::knopf)
                .on_press(Message::OhneFoto(ohne_foto::OhneFotoNachricht::Zeigen)),
            ohne_foto::KNOPF_TIPP.t(),
        )
    });
    if schmal {
        let knoepfe = row![]
            .push(ohne_foto)
            .push(fotos)
            .push(umschalter)
            .spacing(8)
            .align_y(Alignment::Center);
        return column![
            titel,
            chips.wrap().vertical_spacing(8),
            suche,
            knoepfe.wrap().vertical_spacing(8),
        ]
        .spacing(14)
        .into();
    }
    column![
        row![titel, chips].spacing(16).align_y(Alignment::End),
        row![suche, space().width(Length::Fill)]
            .push(ohne_foto)
            .push(fotos)
            .push(umschalter)
            .spacing(12)
            .align_y(Alignment::Center),
    ]
    .spacing(14)
    .into()
}

/// Warnung „n Seiten nicht lesbar“ mit „erneut versuchen“; die Fehler im Tooltip.
fn ladefehler_band(tab: &ProjektTab) -> Element<'_, Message> {
    let n = tab.ladefehler.len();
    let mut text = trf!(
        "{} nicht lesbar",
        "{} not readable",
        anzahl(n, tr!("Seite", "page"), tr!("Seiten", "pages"))
    );
    if tab.ladefehler.iter().any(|(_, f)| f == NICHT_GELESEN.t()) {
        text.push_str(tr!(
            " – der Speicherort antwortet nicht",
            " – the storage location is not responding"
        ));
    }
    let mut einzeln: Vec<String> = tab
        .ladefehler
        .iter()
        .take(6)
        .map(|(r, f)| format!("{r}: {f}"))
        .collect();
    if n > 6 {
        einzeln.push(trf!("… und {} weitere", "… and {} more", n - 6));
    }
    band(
        true,
        text,
        einzeln.join("\n"),
        (tr!("erneut versuchen", "try again"), Message::ErneutLesen),
    )
}

/// Hinweis auf Konfliktkopien (Nextcloud, Dropbox, Syncthing, OneDrive) mit „Im Ordner zeigen“.
fn konflikt_band(tab: &ProjektTab) -> Element<'_, Message> {
    let n = tab.konfliktkopien.len();
    let ordner = |r: &str| {
        r.rsplit_once('/')
            .map_or(String::new(), |(o, _)| o.to_string())
    };
    let erster = ordner(&tab.konfliktkopien[0]);
    let ziel = if tab.konfliktkopien.iter().all(|r| ordner(r) == erster) && !erster.is_empty() {
        tab.projekt.daten.join(&erster)
    } else {
        tab.projekt.daten.clone()
    };
    band(
        false,
        trf!(
            "{} gefunden",
            "{} found",
            anzahl(
                n,
                tr!("Konfliktkopie", "conflicting copy"),
                tr!("Konfliktkopien", "conflicting copies")
            )
        ),
        trf!(
            "Werden nie als Seite geladen. Vergleichen und von Hand zusammenführen:\n{}",
            "Never loaded as pages. Compare and merge them by hand:\n{}",
            tab.konfliktkopien.join("\n")
        ),
        (
            tr!("Im Ordner zeigen", "Show in folder"),
            Message::ImOrdnerZeigen(ziel),
        ),
    )
}

/// Warnband mit Text, Erklärung (Tooltip) und Aktion.
fn band<'a>(
    fehler: bool,
    text: String,
    erklaerung: String,
    (aktion, nachricht): (&'a str, Message),
) -> Element<'a, Message> {
    let farbe = if fehler {
        stil::FEHLER_TEXT
    } else {
        stil::BERNSTEIN
    };
    container(
        row![
            symbol(pfad::WARN, 16.0, farbe),
            t(text).color(farbe),
            info(erklaerung),
            space().width(Length::Fill),
            button(t(aktion))
                .padding([4, 12])
                .style(stil::knopf)
                .on_press(nachricht),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .padding([8, 12])
    .width(Length::Fill)
    .style(move |_: &Theme| container::Style {
        background: Some(
            if fehler {
                stil::FEHLER_GRUND
            } else {
                stil::BERNSTEIN_GRUND
            }
            .into(),
        ),
        border: stil::rand(farbe, 0.0, 6.0),
        text_color: Some(farbe),
        ..Default::default()
    })
    .into()
}

/// Klick wählt, Doppelklick öffnet.
fn klickbar<'a>(inhalt: impl Into<Element<'a, Message>>, rel: &str) -> Element<'a, Message> {
    mouse_area(inhalt)
        .on_press(Message::SeiteWaehlen(rel.to_string()))
        .on_double_click(Message::SeiteOeffnen(rel.to_string()))
        .interaction(mouse::Interaction::Pointer)
        .into()
}

/// Kachel mit Fotonummer; Punkt für Hinweis, Haken für geprüft, Warnzeichen für eine
/// nicht lesbare Seite (Fehler im Tooltip), sonst die Überschrift im Tooltip.
fn kachel(k: &SeiteKurz, gewaehlt: bool, mit_hinweis: bool) -> Element<'_, Message> {
    let fehler = k.fehler.is_some();
    let nummer = text(fotonummer(k)).size(15).font(if gewaehlt {
        stil::SANS_HALBFETT
    } else {
        stil::SANS
    });
    let flaeche = container(nummer)
        .center_x(76)
        .center_y(44)
        .style(move |_: &Theme| container::Style {
            background: Some(
                if gewaehlt {
                    stil::HELLBLAU
                } else if fehler {
                    stil::FEHLER_GRUND
                } else {
                    stil::FLAECHE
                }
                .into(),
            ),
            border: stil::rand(
                if gewaehlt {
                    stil::BLAU
                } else if fehler {
                    stil::ROT
                } else {
                    stil::LINIE
                },
                1.0,
                6.0,
            ),
            text_color: Some(if fehler {
                stil::FEHLER_TEXT
            } else {
                stil::TINTE
            }),
            ..Default::default()
        });
    let marke: Option<Element<'_, Message>> = if fehler {
        Some(
            container(symbol(pfad::WARN, 12.0, stil::FEHLER_TEXT))
                .align_right(76)
                .padding([3, 4])
                .into(),
        )
    } else if k.stand == SeitenStand::Geprueft {
        Some(
            container(symbol(pfad::HAKEN, 11.0, stil::GRUEN))
                .align_right(76)
                .align_bottom(44)
                .padding([3, 5])
                .into(),
        )
    } else if mit_hinweis {
        Some(
            container(
                container(space().width(7).height(7)).style(|_: &Theme| container::Style {
                    background: Some(stil::BERNSTEIN_PUNKT.into()),
                    border: stil::rand(stil::BERNSTEIN_PUNKT, 0.0, 3.5),
                    ..Default::default()
                }),
            )
            .align_right(76)
            .padding([5, 6])
            .into(),
        )
    } else {
        None
    };
    let inhalt: Element<'_, Message> = match marke {
        Some(m) => stack![flaeche, m].into(),
        None => flaeche.into(),
    };
    let inhalt = klickbar(inhalt, &k.pfad);
    match (&k.fehler, k.kopf.is_empty()) {
        (Some(f), _) => hinweis(inhalt, f.as_str()),
        (None, false) => hinweis(inhalt, k.kopf.as_str()),
        (None, true) => inhalt,
    }
}

/// Zahlen der eingeschalteten Zusätze für eine Seite (etwa „∿ 3“).
fn zusatz_zahlen(tab: &ProjektTab, seite: Option<&Seite>) -> Vec<SeitenZahl> {
    seite.map_or_else(Vec::new, |s| {
        tab.zusaetze
            .iter()
            .flat_map(|z| z.seiten_zahlen(s))
            .collect()
    })
}

/// Zahlenzeile: Zeilen, unsichere Stellen, Zahlen der Zusätze.
fn zahlen_zeile<'a>(tab: &'a ProjektTab, k: &'a SeiteKurz) -> Element<'a, Message> {
    let mut zeile = Row::new().spacing(12).align_y(Alignment::Center).push(
        t(anzahl(
            k.zeilen as usize,
            tr!("Zeile", "line"),
            tr!("Zeilen", "lines"),
        ))
        .style(stil::text2),
    );
    if k.unsicher > 0 {
        zeile = zeile.push(hinweis(
            t(trf!("{} unsicher", "{} unclear", k.unsicher)).style(stil::bernstein),
            tr!(
                "Offene unsichere Stellen (ohne Kurzschrift)",
                "Open unclear passages (without shorthand)"
            ),
        ));
    }
    for z in zusatz_zahlen(tab, tab.bestand.get(&k.pfad)) {
        zeile = zeile.push(hinweis(
            t(format!("{} {}", z.zeichen, z.zahl)).style(stil::violett),
            z.hinweis,
        ));
    }
    zeile.into()
}

/// Überschrift einer Seite: „9001 · Taufen Januar 1878“ (ohne Kopf nur die Nummer).
pub(crate) fn seiten_titel(k: &SeiteKurz) -> String {
    if k.kopf.is_empty() {
        fotonummer(k)
    } else {
        format!("{} · {}", fotonummer(k), k.kopf)
    }
}

/// Karte mit Vorschaubild (umschaltbar „Kacheln/Karten“, wie die Übersicht der Web-App).
fn karte<'a>(
    tab: &'a ProjektTab,
    bilder: &'a Bildspeicher,
    k: &'a SeiteKurz,
    gewaehlt: bool,
) -> Element<'a, Message> {
    let bild: Element<'_, Message> = match bilder.vorschau(tab.id, &k.pfad) {
        Some(b) => image(b.bild.clone())
            .width(Length::Fill)
            .height(150)
            .content_fit(ContentFit::Cover)
            .into(),
        None => container(symbol(
            if k.fehler.is_some() {
                pfad::WARN
            } else {
                pfad::DOKUMENT
            },
            28.0,
            stil::RAND,
        ))
        .center_x(Length::Fill)
        .center_y(150)
        .style(stil::grund_hell)
        .into(),
    };
    let titel = if k.kopf.is_empty() {
        fotonummer(k)
    } else {
        k.kopf.clone()
    };
    let mut unter = fotonummer(k);
    if let Some((a, b)) = &k.jahre {
        unter.push_str(&if a == b {
            format!(" · {a}")
        } else {
            format!(" · {a}–{b}")
        });
    }
    let mut spalte = column![halbfett(titel, 14), klein(unter),].spacing(4);
    match &k.fehler {
        Some(f) => {
            spalte = spalte.push(hinweis(
                t(tr!("nicht lesbar", "not readable")).color(stil::FEHLER_TEXT),
                f.as_str(),
            ))
        }
        None => {
            spalte = spalte
                .push(
                    t(k.stand.name()).style(if k.stand == SeitenStand::Geprueft {
                        stil::text2
                    } else {
                        stil::gedaempft
                    }),
                )
                .push(zahlen_zeile(tab, k))
        }
    }
    let inhalt = container(column![bild, container(spalte).padding([10, 12])])
        .width(200)
        .style(stil::auswahl_karte(gewaehlt));
    klickbar(inhalt, &k.pfad)
}

/// Vorschau-Karte rechts: Foto, Überschrift, Stand, Zahlen, Anfang der Abschrift,
/// „Prüfen“ (bzw. „Abschreiben“ bei einer leeren Seite) und „Foto öffnen“.
fn vorschau_karte<'a>(tab: &'a ProjektTab, bilder: &'a Bildspeicher) -> Element<'a, Message> {
    let Some(k) = tab
        .gewaehlt
        .as_deref()
        .and_then(|r| tab.seiten.iter().find(|k| k.pfad == r))
    else {
        return space().into();
    };
    let seite = tab.bestand.get(&k.pfad);
    let bild: Element<'_, Message> = match bilder.vorschau(tab.id, &k.pfad) {
        Some(b) => image(b.bild.clone())
            .width(Length::Fill)
            .height(300)
            .content_fit(ContentFit::Cover)
            .into(),
        None => {
            let fehler = tab
                .vorschau_fehler
                .get(&k.pfad)
                .map(String::as_str)
                .or_else(|| {
                    tab.vorschau_gedrosselt.contains(&k.pfad).then_some(tr!(
                        "Der Speicherort antwortet nicht",
                        "The storage location is not responding"
                    ))
                })
                .or_else(|| {
                    tab.vorschau_dauert.contains(&k.pfad).then_some(tr!(
                        "Das Foto wird noch geholt …",
                        "The photo is still being fetched …"
                    ))
                });
            let innen: Element<'_, Message> = match fehler {
                Some(f) => column![symbol(pfad::DOKUMENT, 28.0, stil::RAND), klein(f).center(),]
                    .spacing(8)
                    .align_x(Alignment::Center)
                    .into(),
                None => symbol(pfad::DOKUMENT, 28.0, stil::RAND).into(),
            };
            container(innen)
                .padding(16)
                .center_x(Length::Fill)
                .center_y(160)
                .style(stil::grund_hell)
                .into()
        }
    };
    let mut spalte = Column::new()
        .spacing(10)
        .push(halbfett(seiten_titel(k), 16));
    match &k.fehler {
        Some(f) => {
            spalte = spalte
                .push(
                    container(t(f.as_str()).color(stil::FEHLER_TEXT))
                        .padding([8, 10])
                        .width(Length::Fill)
                        .style(stil::meldung(true)),
                )
                .push(
                    button(t(tr!("erneut versuchen", "try again")))
                        .padding([7, 16])
                        .style(stil::knopf)
                        .on_press(Message::ErneutLesen),
                );
        }
        None => {
            spalte = spalte
                .push(t(k.stand.name()).style(stil::text2))
                .push(zahlen_zeile(tab, k));
            if let Some(s) = seite {
                let anfang: Vec<String> = (0..s.zeilen_anzahl().min(3))
                    .filter_map(|i| s.zeile(i)?.get("text")?.as_str())
                    .map(|z| z.replace('\t', "  "))
                    .collect();
                if !anfang.is_empty() {
                    let mut text = anfang.join("\n");
                    if s.zeilen_anzahl() > 3 {
                        text.push_str(" …");
                    }
                    spalte = spalte.push(mono(text).style(stil::text2));
                }
            }
            let leer = seite.is_none_or(seite_leer);
            spalte = spalte.push(
                row![
                    button(t(if leer {
                        tr!("Abschreiben", "Transcribe")
                    } else {
                        tr!("Prüfen", "Review")
                    }))
                    .padding([8, 16])
                    .style(stil::knopf_primaer)
                    .on_press(Message::SeiteOeffnen(k.pfad.clone())),
                    hinweis(
                        button(t(tr!("Foto öffnen", "Open photo")))
                            .padding([8, 16])
                            .style(stil::knopf)
                            .on_press_maybe(
                                (!seite.is_some_and(lesepult_kern::bilder::ohne_foto))
                                    .then(|| Message::FotoOeffnen(k.pfad.clone())),
                            ),
                        tr!(
                            "Originalfoto im Bildprogramm des Systems",
                            "Original photo in the system’s image viewer"
                        ),
                    ),
                ]
                .spacing(8),
            );
        }
    }
    container(column![bild, container(spalte).padding([14, 16])])
        .width(Length::Fill)
        .style(stil::karte)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use lesepult_kern::uebersicht::seite_fehler;

    fn kurz(pfad: &str, bild: &str) -> SeiteKurz {
        SeiteKurz {
            bild: bild.into(),
            fehler: None,
            ..seite_fehler(pfad, "")
        }
    }

    #[test]
    fn fotonummern() {
        assert_eq!(
            fotonummer(&kurz("VI/SAM_9001.json", "SAM_9001.JPG")),
            "9001"
        );
        assert_eq!(fotonummer(&kurz("H/DSC04594.json", "DSC04594")), "4594");
        assert_eq!(fotonummer(&kurz("Foto 3.json", "")), "3");
        assert_eq!(fotonummer(&kurz("a/Titel.json", "")), "Titel");
        assert_eq!(fotonummer(&kurz("a/IMG_0000.json", "")), "0");
        assert_eq!(fotonummer(&kurz("a/x.json", "Bild 12a.jpg")), "12");
    }

    #[test]
    fn roemische_zahlen() {
        assert_eq!(roemisch("IV"), Some(4));
        assert_eq!(roemisch("IX"), Some(9));
        assert_eq!(roemisch("XIV"), Some(14));
        assert_eq!(roemisch("Heft"), None);
        assert_eq!(roemisch(""), None);
        // Nur kanonische Schreibweise (Task-20-Review f).
        assert_eq!(roemisch("MCMXCIV"), Some(1994));
        assert_eq!(roemisch("VII"), Some(7));
        for falsch in ["IIII", "VX", "IC", "IIV", "VV", "XXXX", "IL", "MMMM", "IIX"] {
            assert_eq!(roemisch(falsch), None, "{falsch}");
        }
    }

    #[test]
    fn grosse_gruppe_in_abschnitten() {
        let l: Vec<SeiteKurz> = (4588..4641)
            .map(|n| kurz(&format!("Heft 1/DSC0{n}.json"), ""))
            .collect();
        let r: Vec<&SeiteKurz> = l.iter().collect();
        let a: Vec<(String, usize)> = abschnitte(&r)
            .into_iter()
            .map(|(t, s)| (t, s.len()))
            .collect();
        assert_eq!(
            a,
            [
                ("Heft 1 · 4588–4599".into(), 12),
                ("Heft 1 · 4600–4619".into(), 20),
                ("Heft 1 · 4620–4639".into(), 20),
                ("Heft 1 · 4640".into(), 1),
            ]
        );
    }
}
