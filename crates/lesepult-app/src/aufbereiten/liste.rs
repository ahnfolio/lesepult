//! Der Bereich „Aufbereiten“ und seine Ansicht „Fehlende Angaben“: links die Tabelle, rechts die
//! Stellen der gewählten Frage mit ihren Ausschnitten aus dem Foto. Lange Listen zeichnen nur, was zu sehen ist.

use iced::widget::image::Handle;
use iced::widget::{
    Column, Row, button, checkbox, column, container, image, mouse_area, responsive, row,
    scrollable, space, text, text_input,
};
use iced::{Alignment, ContentFit, Element, Length, Padding, Theme, mouse};

use gestalt::{halbfett, hinweis, linie, mono, stil, t};

use super::abkuerzungen::Filter;
use super::fragen::{Knopf, Punkt, PunktArt, Stelle, Wahl, Zeile, zahlwort};
use super::{
    Ansicht, Aufbereiten, AufbereitenNachricht as N, Umfang, abkuerzungen_ansicht, personen,
    personen_ansicht, senden, vorschlag,
};
use crate::app::Message;
use crate::projekt::ProjektTab;
use lesepult_kern::aufbereiten::vergleich::FallArt;
use lesepult_kern::auszeichnung::ohne_auszeichnung;
use lesepult_kern::bilder;

/// Id der Tabelle (für `scroll_to`).
pub(super) const TABELLE: &str = "aufbereiten-tabelle";
/// Höhe einer Stelle in der Liste rechts.
pub(super) const STELLE_HOEHE: f32 = 118.0;
const EINTRAG_BREITE: f32 = 128.0;
/// Platz für Titel, Frage und Antworten über und unter den Stellen.
const FRAGE_PLATZ: f32 = 190.0;
const FUSS_HOEHE: f32 = 38.0;
/// Breite zu Höhe der Ausschnitte: Liste, einzelne Stelle.
pub(super) const SEITENVERHAELTNIS: [f64; 2] = [4.9, 1.9];
/// So viele Einträge der Familie stehen rechts mit Foto.
pub(super) const BELEGE_MAX: usize = 6;

fn zeilen_bei(text: &str, breite: f32) -> f32 {
    // Mittlere Breite eines Zeichens bei 14 Punkten.
    (text.chars().count() as f32 * 7.4 / breite.max(60.0))
        .ceil()
        .max(1.0)
}

/// Ungefähre Höhe einer Zeile der Tabelle. Nur Zeilen außerhalb des Fensters bekommen sie;
/// die sichtbaren sind so hoch, wie sie eben sind.
pub(super) fn zeilen_hoehe(z: &Zeile, breite: f32) -> f32 {
    let rest = (breite - EINTRAG_BREITE - 60.0).max(200.0);
    let geschrieben: f32 = (z.geschrieben.iter())
        .map(|g| zeilen_bei(g, rest * 0.38) * 20.0)
        .sum();
    let fehlt = z.punkte.iter().filter(|p| p.fehlt()).count() as f32;
    (fehlt * 64.0).max(geschrieben).max(40.0) + 25.0
}

pub(super) fn umfang_name(u: &Umfang) -> String {
    match u {
        Umfang::Alles => tr!("Ganzes Projekt", "Whole project").into(),
        Umfang::Ordner(o) => crate::seiten::gruppen_titel(o),
        Umfang::Seite(s) => seite_name(s).into(),
    }
}

/// „SAM_9002“ aus „V/SAM_9002.json“.
pub(crate) fn seite_name(rel: &str) -> &str {
    let n = rel.rsplit('/').next().unwrap_or(rel);
    n.strip_suffix(".json").unwrap_or(n)
}

pub fn ansicht(tab: &ProjektTab, _skalierung: f32) -> Element<'_, Message> {
    let a = &tab.aufbereiten;
    let mitte: Element<'_, Message> = if let Some(e) = &a.ladefehler {
        leer(
            tr!(
                "Die Antworten sind nicht geladen.",
                "The answers are not loaded."
            ),
            Some(e.clone()),
            Some((tr!("Erneut versuchen", "Try again"), N::NochmalLaden)),
        )
    } else if a.wartet() {
        leer(
            tr!("Einträge werden gelesen …", "Reading entries …"),
            None,
            None,
        )
    } else if a.ansicht() == Ansicht::Personen {
        personen_ansicht::ansicht(tab, a)
    } else if a.ansicht() == Ansicht::Abkuerzungen {
        abkuerzungen_ansicht::ansicht(tab, a)
    } else {
        responsive(move |platz| {
            let rechts = (platz.width * 0.27).clamp(300.0, 425.0);
            row![
                container(tabelle(a))
                    .padding(Padding::new(18.0).bottom(0))
                    .width(Length::Fill)
                    .height(Length::Fill),
                container(space().width(1).height(Length::Fill)).style(stil::trenner),
                container(rechts_ansicht(tab, a))
                    .padding(18)
                    .width(rechts)
                    .height(Length::Fill)
                    .style(stil::weiss),
            ]
            .into()
        })
        .into()
    };
    column![
        container(mitte).width(Length::Fill).height(Length::Fill),
        linie(),
        fuss(a),
    ]
    .into()
}

pub(super) fn leer<'a>(
    titel: &'a str,
    text: Option<String>,
    knopf: Option<(&'a str, N)>,
) -> Element<'a, Message> {
    let mut c = Column::new()
        .spacing(12)
        .align_x(Alignment::Center)
        .push(halbfett(titel, 16));
    if let Some(x) = text {
        c = c.push(t(x).style(stil::text2));
    }
    if let Some((x, n)) = knopf {
        c = c.push(knopf_text(x, false, Some(n)));
    }
    container(c).center(Length::Fill).padding(24).into()
}

pub(super) fn knopf_text<'a>(
    beschriftung: &str,
    primaer: bool,
    n: Option<N>,
) -> Element<'a, Message> {
    button(halbfett(beschriftung.to_owned(), 13).wrapping(text::Wrapping::None))
        .padding([6, 12])
        .style(if primaer {
            stil::knopf_primaer
        } else {
            stil::knopf
        })
        .on_press_maybe(n.map(senden))
        .into()
}

/// „Abkürzungen n offen | Fehlende Angaben n offen | Personen n offen“
pub(super) fn reiter(a: &Aufbereiten) -> Element<'_, Message> {
    let pille = |ansicht: Ansicht, name: &'static str, offen: usize| {
        let an = a.ansicht() == ansicht;
        let farbe = if an { stil::BLAU_DUNKEL } else { stil::TINTE };
        button(
            row![
                halbfett(name, 14)
                    .color(farbe)
                    .wrapping(text::Wrapping::None),
                t(trf!("{offen} offen", "{offen} open"))
                    .color(farbe)
                    .wrapping(text::Wrapping::None),
            ]
            .spacing(8),
        )
        .padding([6, 12])
        .style(stil::filter(an))
        .on_press(senden(N::Ansicht(ansicht)))
    };
    container(row![
        pille(
            Ansicht::Abkuerzungen,
            tr!("Abkürzungen", "Abbreviations"),
            a.kurz.anzahl(Filter::Offen)
        ),
        pille(
            Ansicht::Fehlt,
            tr!("Fehlende Angaben", "Missing details"),
            a.zahlen().0
        ),
        pille(
            Ansicht::Personen,
            tr!("Personen", "Persons"),
            a.karten(FallArt::Vergleichen).len()
        ),
    ])
    .padding(3)
    .style(stil::karte)
    .into()
}

// ---------- Tabelle ----------

fn tabelle(a: &Aufbereiten) -> Element<'_, Message> {
    let (offen, alle) = a.zahlen();
    let wo = umfang_name(&a.umfang);
    let wort = if alle == 1 {
        tr!("Eintrag", "Entry")
    } else {
        tr!("Einträgen", "entries")
    };
    let kopf = column![
        row![
            reiter(a),
            space().width(Length::Fill),
            t(trf!(
                "{wo}, {offen} von {alle} {wort}",
                "{wo}, {offen} of {alle} {wort}"
            ))
            .size(13)
            .style(stil::gedaempft),
        ]
        .spacing(16)
        .align_y(Alignment::Center),
        t(tr!(
            "Was die Hausgeschichte braucht, aber nicht in der Quelle steht.",
            "What Hausgeschichte needs but the source does not say."
        ))
        .style(stil::text2),
    ]
    .spacing(12);

    let zeilen = a.zeilen();
    if zeilen.is_empty() {
        let inhalt = if alle == 0 {
            leer(
                tr!(
                    "Hier gibt es noch keine Einträge",
                    "There are no entries here yet"
                ),
                Some(
                    tr!(
                        "Einträge entstehen in „Prüfen“ und „Abschreiben“.",
                        "Entries are created in “Review” and “Transcribe”."
                    )
                    .into(),
                ),
                None,
            )
        } else {
            leer(tr!("Alles geklärt", "Everything resolved"), None, None)
        };
        return column![kopf, inhalt].spacing(16).into();
    }

    let kopfwort = |s| halbfett(s, 13).color(stil::TEXT2).into();
    let titel = tabellenkopf(spalten(
        kopfwort(tr!("Eintrag", "Entry")),
        kopfwort(tr!("steht da", "it says")),
        kopfwort(tr!("fehlt", "missing")),
    ));

    let (von, bis) = a.im_fenster();
    let hoehe = |z: &[&Zeile]| -> f32 { z.iter().map(|z| zeilen_hoehe(z, a.tabelle_breite)).sum() };
    let mut liste = Column::new().push(space().height(hoehe(&zeilen[..von])));
    for z in &zeilen[von..bis] {
        liste = liste.push(linie()).push(zeile(a, z));
    }
    liste = liste.push(space().height(hoehe(&zeilen[bis..])));
    let karte = container(column![
        titel,
        scrollable(liste)
            .id(TABELLE)
            .on_scroll(|v| {
                senden(N::TabelleGescrollt {
                    ab: v.absolute_offset().y,
                    hoehe: v.bounds().height,
                    breite: v.bounds().width,
                })
            })
            .width(Length::Fill),
    ])
    .padding(1)
    .style(stil::karte);
    column![kopf, container(karte).padding(Padding::ZERO.bottom(18))]
        .spacing(16)
        .into()
}

pub(super) fn tabellenkopf(inhalt: Element<'_, Message>) -> Element<'_, Message> {
    container(inhalt)
        .padding([11, 14])
        .width(Length::Fill)
        .style(|_: &Theme| container::Style {
            background: Some(stil::LEISTE.into()),
            border: iced::Border {
                radius: iced::border::top(10.0),
                ..Default::default()
            },
            ..Default::default()
        })
        .into()
}

/// Was offen ist, gelb hinterlegt.
pub(super) fn gelb<'a>(was: String) -> Element<'a, Message> {
    container(halbfett(was, 14).color(stil::BERNSTEIN))
        .padding([1, 6])
        .style(|_: &Theme| container::Style {
            background: Some(stil::BERNSTEIN_GRUND.into()),
            border: stil::rand(stil::BERNSTEIN_GRUND, 0.0, 4.0),
            ..Default::default()
        })
        .into()
}

fn spalten<'a>(
    a: Element<'a, Message>,
    b: Element<'a, Message>,
    c: Element<'a, Message>,
) -> Element<'a, Message> {
    row![
        container(a).width(EINTRAG_BREITE),
        container(b).width(Length::FillPortion(38)),
        container(c).width(Length::FillPortion(62)),
    ]
    .spacing(16)
    .into()
}

fn zeile<'a>(a: &'a Aufbereiten, z: &'a Zeile) -> Element<'a, Message> {
    let gewaehlt = a.gewaehlt.as_ref().is_some_and(|g| g.ort == z.ort);
    let eintrag = column![
        t(z.titel.as_str()),
        text(z.unter.as_str())
            .size(12.5)
            .font(stil::SANS)
            .style(stil::gedaempft),
    ]
    .spacing(3);
    let geschrieben = Column::with_children(
        z.geschrieben
            .iter()
            .map(|g| t(g.as_str()).style(stil::text2).into()),
    )
    .spacing(3);
    let mut fehlt = Column::new().spacing(6);
    for p in z.punkte.iter().filter(|p| p.fehlt()) {
        let mut marke = Row::new().spacing(8).align_y(Alignment::Center);
        marke = marke.push(gelb(p.marke()));
        if p.ki.is_some() {
            marke = marke.push(ki_marke());
        }
        let mut r = Row::new().spacing(8).align_y(Alignment::Center);
        if p.ki.is_none() {
            r = r.push(t(p.text.as_str()).style(stil::text2));
        }
        let mut knoepfe = Row::new().spacing(6);
        for k in &p.knoepfe {
            knoepfe = knoepfe.push(antwort_knopf(z, &p.schluessel, k, &k.text, false));
        }
        fehlt = fehlt
            .push(marke.wrap())
            .push(r.push(knoepfe).wrap().vertical_spacing(4));
    }
    let inhalt = container(spalten(eintrag.into(), geschrieben.into(), fehlt.into()))
        .padding([12, 14])
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: gewaehlt.then(|| stil::BLAU_GRUND.into()),
            ..Default::default()
        });
    let punkt = z
        .punkte
        .iter()
        .find(|p| p.fehlt())
        .map(|p| p.schluessel.clone());
    mouse_area(inhalt)
        .on_press(senden(N::Waehlen {
            ort: z.ort.clone(),
            punkt,
        }))
        .interaction(mouse::Interaction::Pointer)
        .into()
}

pub(super) fn ki_marke<'a>() -> Element<'a, Message> {
    container(halbfett(tr!("KI schlägt vor", "AI suggests"), 13).color(stil::VIOLETT))
        .padding([3, 8])
        .style(|_: &Theme| container::Style {
            background: Some(stil::VIOLETT_GRUND.into()),
            border: stil::rand(stil::VIOLETT_GRUND, 0.0, 11.0),
            ..Default::default()
        })
        .into()
}

pub(super) fn ki_kasten<'a>(was: &str, grund: &'a str) -> Element<'a, Message> {
    container(
        column![
            halbfett(trf!("KI schlägt vor: {was}", "AI suggests: {was}"), 15).color(stil::VIOLETT),
            t(grund),
        ]
        .spacing(6),
    )
    .padding([12, 14])
    .width(Length::Fill)
    .style(|_: &Theme| container::Style {
        background: Some(stil::VIOLETT_GRUND.into()),
        border: stil::rand(stil::VIOLETT_GRUND, 0.0, 8.0),
        ..Default::default()
    })
    .into()
}

fn antwort_knopf<'a>(
    z: &Zeile,
    punkt: &str,
    k: &Knopf,
    beschriftung: &str,
    primaer: bool,
) -> Element<'a, Message> {
    knopf_text(
        beschriftung,
        primaer,
        Some(N::Antworten {
            ort: z.ort.clone(),
            punkt: punkt.to_owned(),
            wahl: k.wahl.clone(),
        }),
    )
}

// ---------- Rechts ----------

fn rechts_ansicht<'a>(tab: &'a ProjektTab, a: &'a Aufbereiten) -> Element<'a, Message> {
    let Some((z, punkt)) = a.auswahl() else {
        return container(
            t(tr!(
                "Wähle links einen Eintrag.",
                "Choose an entry on the left."
            ))
            .style(stil::text2),
        )
        .center(Length::Fill)
        .into();
    };
    let oeffnen = knopf_text(
        tr!("Seite öffnen", "Open page"),
        false,
        Some(N::SeiteOeffnen(z.ort.clone())),
    );
    let stellen = a.stellen();
    if let (Some(p), true) = (punkt, stellen.len() > 1) {
        // Passen alle Stellen, steht die Frage gleich darunter, sonst unten am Rand.
        let n = stellen.len();
        return responsive(move |platz| {
            let kopf = row![
                halbfett(p.text.as_str(), 15).width(Length::Fill),
                knopf_text(
                    tr!("Seite öffnen", "Open page"),
                    false,
                    Some(N::SeiteOeffnen(z.ort.clone()))
                ),
            ]
            .spacing(10)
            .align_y(Alignment::Center);
            let hoehe = if n as f32 * STELLE_HOEHE + FRAGE_PLATZ <= platz.height {
                Length::Shrink
            } else {
                Length::Fill
            };
            column![
                kopf,
                stellen_liste(tab, a, z, hoehe),
                fragebereich(a, z, true),
            ]
            .spacing(14)
            .into()
        })
        .into();
    }

    if let Some(p) = punkt.filter(|p| !p.belege.is_empty()) {
        return warum_haus(tab, a, z, p);
    }

    let (n, y) = zeile_im_foto(tab, &z.ort.rel, &z.zeilen, stellen.first().map(|s| s.1));
    let titel = stellen
        .first()
        .map(|s| s.1.geschrieben.as_str())
        .filter(|s| !s.is_empty())
        .or(z.geschrieben.first().map(String::as_str))
        .unwrap_or(tr!("Eintrag", "Entry"));
    let wo = match n {
        Some(n) => trf!("{}, Zeile {n}", "{}, line {n}", seite_name(&z.ort.rel)),
        None => seite_name(&z.ort.rel).to_owned(),
    };
    let art = z.unter.split(" · ").next().unwrap_or_default();
    let kopf = row![
        column![
            halbfett(titel, 15),
            t(format!("{wo} · {art}, {}", z.titel)).style(stil::text2),
        ]
        .spacing(3)
        .width(Length::Fill),
        oeffnen,
    ]
    .spacing(10);
    let bild = stelle_zeigen(tab, a, &z.ort.rel, n, y, true);
    let mut c = column![kopf, bild].spacing(14);
    if punkt.is_some() {
        c = c.push(fragebereich(a, z, false));
    }
    scrollable(c).into()
}

/// Der Eintrag ohne Haus und die Einträge, die eines nennen, untereinander.
fn warum_haus<'a>(
    tab: &'a ProjektTab,
    a: &'a Aufbereiten,
    z: &'a Zeile,
    p: &'a Punkt,
) -> Element<'a, Message> {
    let foto = |rel: &'a str, zeilen: &'a [i64], s: Option<&'a Stelle>, wann: &'a str| {
        let (n, lage) = zeile_im_foto(tab, rel, zeilen, s);
        let wo = match n {
            Some(n) => trf!(
                "{}, Zeile {n} · {wann}",
                "{}, line {n} · {wann}",
                seite_name(rel)
            ),
            None => format!("{} · {wann}", seite_name(rel)),
        };
        column![
            t(wo).size(13).style(stil::text2),
            stelle_zeigen(tab, a, rel, n, lage, false),
        ]
        .spacing(6)
    };
    let mut haeuser: Vec<&str> = p.belege.iter().map(|b| b.0.as_str()).collect();
    haeuser.dedup();
    let titel = match haeuser.as_slice() {
        [eines] => trf!("Warum Haus {eines}?", "Why house {eines}?"),
        _ => p.marke(),
    };
    let kopf = row![
        halbfett(titel, 16).width(Length::Fill),
        knopf_text(
            tr!("Seite öffnen", "Open page"),
            false,
            Some(N::SeiteOeffnen(z.ort.clone()))
        ),
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    let hier = a.stellen().first().map(|s| s.1);
    let mut c = column![
        kopf,
        halbfett(tr!("Dieser Eintrag", "This entry"), 14),
        foto(&z.ort.rel, &z.zeilen, hier, &z.titel),
    ]
    .spacing(12);
    let mut vorher = None;
    for (haus, s) in p.belege.iter().take(BELEGE_MAX) {
        if vorher != Some(haus) {
            let titel = match haeuser.len() {
                1 => tr!("Andere Einträge dazu", "Related entries").to_owned(),
                _ => trf!("Haus {haus} nennen", "Naming house {haus}"),
            };
            c = c.push(halbfett(titel, 14));
            vorher = Some(haus);
        }
        c = c.push(foto(&s.eintrag.rel, &s.zeilen, Some(s), &s.titel));
    }
    let mehr = p.belege.len().saturating_sub(BELEGE_MAX);
    if mehr > 0 {
        let wort = if mehr == 1 {
            tr!("weiterer", "more")
        } else {
            tr!("weitere", "more")
        };
        let zahl = if mehr == 1 {
            tr!("ein", "one").into()
        } else {
            zahlwort(mehr).to_lowercase()
        };
        c = c.push(t(trf!("und {zahl} {wort}", "and {zahl} {wort}")).style(stil::text2));
    }
    scrollable(c.push(fragebereich(a, z, false))).into()
}

/// Nummer und Lage der Zeile, die am besten zur Stelle passt.
pub(super) fn zeile_im_foto(
    tab: &ProjektTab,
    rel: &str,
    zeilen: &[i64],
    stelle: Option<&Stelle>,
) -> (Option<i64>, Option<[f64; 2]>) {
    let zeilen = stelle.map_or(zeilen, |s| &s.zeilen);
    let gesucht = stelle.map_or("", |s| s.geschrieben.as_str());
    let Some(seite) = tab.bestand.get(rel) else {
        return (zeilen.first().copied(), None);
    };
    let passend: Vec<_> = (0..seite.zeilen_anzahl())
        .filter_map(|i| {
            let z = seite.zeile(i)?;
            let n = z.get("n")?.as_f64()? as i64;
            zeilen.contains(&n).then_some((n, z))
        })
        .collect();
    let beste = passend
        .iter()
        .find(|(_, z)| {
            !gesucht.is_empty()
                && z.get("text")
                    .and_then(|t| t.as_str())
                    .is_some_and(|t| t.contains(gesucht))
        })
        .or(passend.first());
    match beste {
        Some((n, z)) => {
            let zahl = |k: &str| z.get(k).and_then(|v| v.as_f64());
            let x = zahl("x0").or_else(|| zahl("x")).unwrap_or(0.08);
            (Some(*n), zahl("y").map(|y| [x, y]))
        }
        None => (zeilen.first().copied(), None),
    }
}

fn stellen_liste<'a>(
    tab: &'a ProjektTab,
    a: &'a Aufbereiten,
    z: &'a Zeile,
    hoehe: Length,
) -> Element<'a, Message> {
    let stellen = a.stellen();
    let n = stellen.len();
    let (von, bis) = a.stellen_fenster(n);
    let mut liste = Column::new().push(space().height(von as f32 * STELLE_HOEHE));
    for (nr, s, an) in &stellen[von..bis] {
        let nr = *nr;
        let (zeile, ort) = zeile_im_foto(tab, &s.eintrag.rel, &s.zeilen, Some(s));
        let wo = match zeile {
            Some(n) => trf!("{}, Zeile {n}", "{}, line {n}", seite_name(&s.eintrag.rel)),
            None => seite_name(&s.eintrag.rel).to_owned(),
        };
        let gewaehlt = s.eintrag == z.ort;
        let inhalt = column![
            checkbox(*an)
                .label(format!("{wo} · {}", s.titel))
                .size(17)
                .text_size(13)
                .spacing(9)
                .font(stil::SANS)
                .style(stil::kaestchen)
                .on_toggle(move |an| senden(N::Stelle { nr, an })),
            container(stelle_zeigen(tab, a, &s.eintrag.rel, zeile, ort, false))
                .padding(Padding::ZERO.left(26)),
        ]
        .spacing(7);
        liste = liste.push(column![
            container(inhalt)
                .padding([9, 12])
                .height(STELLE_HOEHE - 1.0)
                .width(Length::Fill)
                .clip(true)
                .style(move |_: &Theme| container::Style {
                    background: gewaehlt.then(|| stil::BLAU_GRUND.into()),
                    ..Default::default()
                }),
            linie(),
        ]);
    }
    liste = liste.push(space().height((n - bis) as f32 * STELLE_HOEHE));
    let rollen = scrollable(liste)
        .on_scroll(|v| {
            senden(N::StellenGescrollt {
                ab: v.absolute_offset().y,
                hoehe: v.bounds().height,
            })
        })
        .width(Length::Fill);
    let weitere = a.weitere_stellen(n);
    let mut c = Column::new().push(container(rollen).height(hoehe));
    if weitere > 0 {
        c = c.push(
            container(
                t(trf!(
                    "{weitere} weitere, nach unten blättern",
                    "{weitere} more, scroll down"
                ))
                .style(stil::text2),
            )
            .padding([9, 12]),
        );
    }
    container(c).padding(1).style(stil::karte).into()
}

/// Die Stelle im Foto; auf einer Seite ohne Foto ihre Zeile aus der Abschrift.
pub(super) fn stelle_zeigen<'a>(
    tab: &ProjektTab,
    a: &'a Aufbereiten,
    rel: &str,
    zeile: Option<i64>,
    lage: Option<[f64; 2]>,
    gross: bool,
) -> Element<'a, Message> {
    let hoehe = if gross { 200.0 } else { 70.0 };
    let Some(s) = tab.bestand.get(rel).filter(|s| bilder::ohne_foto(s)) else {
        return ausschnitt(a.bild(rel, lage, gross), hoehe);
    };
    let text = (0..s.zeilen_anzahl())
        .filter_map(|i| s.zeile(i))
        .find(|z| zeile.is_some() && z.get("n").and_then(|n| n.as_i64()) == zeile)
        .and_then(|z| z.get("text")?.as_str())
        .map(ohne_auszeichnung)
        .unwrap_or_default();
    container(t(text).size(if gross { 16 } else { 14 }))
        .width(Length::Fill)
        .max_height(hoehe)
        .padding([8, 10])
        .clip(true)
        .style(|_: &Theme| container::Style {
            background: Some(stil::GRUND.into()),
            border: stil::rand(stil::LINIE, 1.0, 6.0),
            ..Default::default()
        })
        .into()
}

fn ausschnitt<'a>(bild: Option<&'a Result<Handle, String>>, hoehe: f32) -> Element<'a, Message> {
    let rahmen = |e: Element<'a, Message>| {
        container(e)
            .center_x(Length::Fill)
            .center_y(hoehe)
            .clip(true)
            .style(|_: &Theme| container::Style {
                background: Some(stil::GRUND.into()),
                border: stil::rand(stil::LINIE, 1.0, 6.0),
                ..Default::default()
            })
    };
    match bild {
        // So hoch, wie das Bild bei dieser Breite ist. Nie „Cover“: Das zeichnet über den
        // Rahmen hinaus.
        Some(Ok(h)) => image(h.clone())
            .width(Length::Fill)
            .content_fit(ContentFit::Contain)
            .border_radius(6)
            .into(),
        Some(Err(e)) => hinweis(
            rahmen(
                t(tr!("Foto nicht da", "Photo not available"))
                    .style(stil::gedaempft)
                    .into(),
            ),
            e.as_str(),
        ),
        None => rahmen(space().into()).into(),
    }
}

/// Die Frage mit ihren Antworten, darunter das Feld für etwas Eigenes.
fn fragebereich<'a>(a: &'a Aufbereiten, z: &'a Zeile, viele: bool) -> Element<'a, Message> {
    let Some((_, Some(p))) = a.auswahl() else {
        return space().into();
    };
    let mut c = Column::new().spacing(10);
    let feld_moeglich = !matches!(
        p.art,
        PunktArt::Zaehlung { .. } | PunktArt::Rolle(_) | PunktArt::Nennung { .. }
    );
    let feld = || {
        text_input(tr!("Was ist gemeint?", "What is meant?"), &a.eingabe)
            .size(14)
            .padding([8, 10])
            .style(stil::feld)
            .on_input(|s| senden(N::Eingabe(s)))
            .on_submit(senden(N::EingabeFertig))
    };
    let vor = vorschlag(p).filter(|_| !viele && feld_moeglich);
    let getippt =
        !a.eingabe.trim().is_empty() && vor.as_ref().is_none_or(|v| v.0 != a.eingabe.trim());

    if let Some(ki) = &p.ki {
        // Ohne Feld (wohnt ja oder nein) steht nur der Satz da.
        let was = match &vor {
            Some((wert, _)) if !matches!(p.art, PunktArt::Haus { .. }) => wert.clone(),
            _ => p.text.trim_end_matches('?').to_owned(),
        };
        c = c.push(ki_kasten(&was, &ki.grund));
    } else {
        c = c.push(t(p.text.as_str()).style(stil::text2));
    }
    if let (PunktArt::Haus { moeglich }, Some(b)) = (&p.art, a.haus.bestand.as_deref()) {
        for nr in moeglich {
            c = c.push(haus_bekannt(nr, personen::im_haus(b, nr)));
        }
    }
    let zeigt_feld = feld_moeglich && !viele;
    if zeigt_feld {
        c = c
            .push(t(tr!("Gemeint", "Meant")).style(stil::text2))
            .push(feld());
    }
    let mut knoepfe = Row::new().spacing(6).align_y(Alignment::Center);
    if getippt && zeigt_feld {
        knoepfe = knoepfe.push(knopf_text(
            tr!("Übernehmen", "Take over"),
            true,
            Some(N::EingabeFertig),
        ));
    }
    for k in &p.knoepfe {
        if k.wahl == Wahl::Eigenes {
            continue;
        }
        let ist_vorschlag = vor.as_ref().is_some_and(|v| v.1 == k.wahl);
        if ist_vorschlag && getippt {
            continue;
        }
        let beschriftung = match &vor {
            Some((wert, _)) if ist_vorschlag && k.wahl == Wahl::Ja => {
                trf!("ja, {wert}", "yes, {wert}")
            }
            _ => k.text.clone(),
        };
        knoepfe = knoepfe.push(antwort_knopf(
            z,
            &p.schluessel,
            k,
            &beschriftung,
            ist_vorschlag,
        ));
    }
    if !viele {
        knoepfe = knoepfe.push(
            button(t(tr!("überspringen", "skip")))
                .padding([6, 10])
                .style(stil::flach)
                .on_press(senden(N::Taste(super::Taste::Weiter))),
        );
    }
    c = c.push(knoepfe.wrap().vertical_spacing(6));
    let fuss = if p.ki.is_some() {
        tr!(
            "Die KI schlägt nur vor. Kurzschrift bekommt sie nicht zu sehen.",
            "The AI only suggests. It never gets to see shorthand."
        )
    } else {
        tr!(
            "Die Abschrift bleibt, wie sie ist.",
            "The transcription stays as it is."
        )
    };
    c.push(t(fuss).style(stil::text2)).into()
}

/// Wer laut Hausgeschichte in dem Haus genannt ist.
fn haus_bekannt<'a>(nr: &str, namen: Vec<String>) -> Element<'a, Message> {
    const MAX: usize = 6;
    let mehr = namen.len().saturating_sub(MAX);
    let mut c = column![halbfett(
        trf!(
            "Haus {nr} in der Hausgeschichte",
            "House {nr} in Hausgeschichte"
        ),
        13
    )]
    .spacing(3);
    if namen.is_empty() {
        c = c
            .push(t(tr!("Dort ist niemand genannt.", "Nobody is named there.")).style(stil::text2));
    }
    for n in namen.into_iter().take(MAX) {
        c = c.push(t(n));
    }
    if mehr > 0 {
        c = c.push(t(trf!("und {mehr} weitere", "and {mehr} more")).style(stil::text2));
    }
    container(c)
        .padding([10, 13])
        .width(Length::Fill)
        .style(|_: &Theme| container::Style {
            background: Some(stil::BLAU_GRUND.into()),
            border: stil::rand(stil::BLAU_GRUND, 0.0, 8.0),
            ..Default::default()
        })
        .into()
}

// ---------- Fuß ----------

fn fuss(a: &Aufbereiten) -> Element<'_, Message> {
    let taste = |s: &'static str| -> Element<'_, Message> {
        container(mono(s).size(12))
            .padding([1, 6])
            .style(|_: &Theme| container::Style {
                background: Some(stil::FLAECHE.into()),
                border: stil::rand(stil::RAND, 1.0, 4.0),
                ..Default::default()
            })
            .into()
    };
    let gruppe = |tasten: &[&'static str], was: &'static str| {
        tasten
            .iter()
            .fold(Row::new().spacing(4), |r, s| r.push(taste(s)))
            .push(t(was).size(13).style(stil::text2))
            .align_y(Alignment::Center)
    };
    let stand = if a.gescheitert() {
        t(tr!("Antworten nicht gespeichert", "Answers not saved")).color(stil::FEHLER_TEXT)
    } else if a.ausstehend().is_some() {
        t(tr!("wird gespeichert …", "saving …")).style(stil::text2)
    } else {
        t(tr!("Alle Antworten gespeichert", "All answers saved")).style(stil::text2)
    };
    let mut r = Row::new().spacing(18).align_y(Alignment::Center);
    r = match a.ansicht() {
        Ansicht::Personen => r
            .push(gruppe(&["↑", "↓"], tr!("Person", "Person")))
            .push(gruppe(&["→"], tr!("weiß nicht", "don’t know"))),
        Ansicht::Abkuerzungen => r
            .push(gruppe(&["↑", "↓"], tr!("Abkürzung", "Abbreviation")))
            .push(gruppe(&["→"], tr!("nächste offene", "next open one"))),
        Ansicht::Fehlt => r
            .push(gruppe(&["↑", "↓"], tr!("Frage", "Question")))
            .push(gruppe(&[tr!("j", "y")], tr!("ja", "yes")))
            .push(gruppe(&["n"], tr!("nein", "no")))
            .push(gruppe(&["→"], tr!("überspringen", "skip"))),
    };
    if a.ansicht() != Ansicht::Personen {
        let satz = tr!(
            "Unsicher Gelesenes klärst du in „Prüfen“, hier kommt es nicht vor.",
            "You resolve unclear readings in “Review”; they do not appear here."
        );
        r = r.push(
            container(
                t(satz)
                    .size(13)
                    .style(stil::gedaempft)
                    .wrapping(text::Wrapping::None),
            )
            .clip(true)
            .width(Length::Fill),
        );
    } else {
        r = r.push(space().width(Length::Fill));
    }
    r = r.push(stand.size(13));
    if let Some(s) = a.uebergabe.stand() {
        r = r.push(t(s).size(13).style(stil::text2));
    }
    if a.ansicht() == Ansicht::Personen && !a.haus.zeit.is_empty() {
        let wann = trf!(
            "Hausgeschichte gelesen: {}",
            "Hausgeschichte read: {}",
            a.haus.zeit
        );
        r = r.push(t(wann).size(13).style(stil::text2));
    }
    container(r)
        .padding([0, 18])
        .height(FUSS_HOEHE)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .style(stil::grund_hell)
        .into()
}
