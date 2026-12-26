//! Ansicht „Einträge“: links die Tabelle, rechts die Stellen der gewählten Frage mit ihren
//! Ausschnitten aus dem Foto. Lange Listen zeichnen nur, was zu sehen ist.

use iced::widget::image::Handle;
use iced::widget::{
    Column, Row, button, checkbox, column, container, image, mouse_area, responsive, row,
    scrollable, space, text, text_input,
};
use iced::{Alignment, ContentFit, Element, Length, Padding, Theme, mouse};

use gestalt::{halbfett, hinweis, linie, mono, pfad, stil, symbol, t};

use super::fragen::{Knopf, PunktArt, Stand, Stelle, Wahl, Zeile};
use super::{
    Ansicht, Aufbereiten, AufbereitenNachricht as N, Umfang, personen, personen_ansicht, senden,
    vorschlag,
};
use crate::app::Message;
use crate::projekt::ProjektTab;
use lesepult_kern::aufbereiten::vergleich::FallArt;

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
    let (links, rechts) = (rest * 0.36, rest * 0.64);
    let geschrieben: f32 = z.geschrieben.iter().map(|g| zeilen_bei(g, links)).sum();
    let gemeint: f32 = z
        .gemeint
        .iter()
        .map(|s| {
            let alles: String = s.iter().map(|s| s.text.as_str()).collect();
            zeilen_bei(&alles, rechts)
        })
        .sum();
    let unten = if z.punkte.is_empty() {
        if stand_text(z.stand).is_some() {
            22.0
        } else {
            0.0
        }
    } else {
        36.0 * z.punkte.len() as f32
    };
    (gemeint * 22.0 + unten).max(geschrieben * 20.0).max(40.0) + 25.0
}

fn stand_text(s: Stand) -> Option<&'static str> {
    match s {
        Stand::WieGeschrieben => None,
        Stand::SelbstAusgefuellt => Some("selbst ausgefüllt"),
        Stand::Beantwortet => Some("beantwortet"),
    }
}

pub(super) fn umfang_name(u: &Umfang) -> String {
    match u {
        Umfang::Alles => "Ganzes Projekt".into(),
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
            "Die Antworten sind nicht geladen.",
            Some(e.clone()),
            Some(("Erneut versuchen", N::NochmalLaden)),
        )
    } else if a.wartet() {
        leer("Einträge werden gelesen …", None, None)
    } else if a.ansicht() == Ansicht::Personen {
        personen_ansicht::ansicht(tab, a)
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

/// „Einträge n offen | Personen n offen“
pub(super) fn reiter(a: &Aufbereiten) -> Element<'_, Message> {
    let pille = |ansicht: Ansicht, name: &'static str, offen: usize| {
        let an = a.ansicht() == ansicht;
        let farbe = if an { stil::BLAU_DUNKEL } else { stil::TINTE };
        button(
            row![
                halbfett(name, 14).color(farbe),
                t(format!("{offen} offen"))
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
        pille(Ansicht::Eintraege, "Einträge", a.zahlen().0),
        pille(
            Ansicht::Personen,
            "Personen",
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
    let zahl = if a.alle_zeigen {
        let wort = if alle == 1 { "Eintrag" } else { "Einträge" };
        format!("{wo}, {alle} {wort}")
    } else {
        let wort = if alle == 1 { "Eintrag" } else { "Einträgen" };
        format!("{wo}, {offen} von {alle} {wort}")
    };
    let kopf = row![
        reiter(a),
        t(zahl).style(stil::text2).width(Length::Fill),
        checkbox(!a.alle_zeigen)
            .label("nur offene zeigen")
            .size(17)
            .text_size(14)
            .font(stil::SANS_HALBFETT)
            .style(stil::kaestchen)
            .on_toggle(|an| senden(N::NurOffene(an))),
    ]
    .spacing(16)
    .align_y(Alignment::Center);

    let zeilen = a.zeilen();
    if zeilen.is_empty() {
        let inhalt = if alle == 0 {
            leer(
                "Hier gibt es noch keine Einträge",
                Some("Einträge entstehen in „Prüfen“ und „Abschreiben“.".into()),
                None,
            )
        } else {
            leer(
                "Alles geklärt",
                None,
                Some(("Alle Einträge zeigen", N::NurOffene(false))),
            )
        };
        return column![kopf, inhalt].spacing(16).into();
    }

    let titel = container(spalten(
        halbfett("Eintrag", 13).color(stil::TEXT2).into(),
        halbfett("geschrieben", 13).color(stil::TEXT2).into(),
        halbfett("gemeint", 13).color(stil::TEXT2).into(),
    ))
    .padding([11, 14])
    .style(|_: &Theme| container::Style {
        background: Some(stil::LEISTE.into()),
        border: iced::Border {
            radius: iced::border::top(10.0),
            ..Default::default()
        },
        ..Default::default()
    });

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

fn spalten<'a>(
    a: Element<'a, Message>,
    b: Element<'a, Message>,
    c: Element<'a, Message>,
) -> Element<'a, Message> {
    row![
        container(a).width(EINTRAG_BREITE),
        container(b).width(Length::FillPortion(36)),
        container(c).width(Length::FillPortion(64)),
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
    let mut gemeint = Column::new().spacing(4);
    for s in &z.gemeint {
        let teile = s.iter().map(|s| -> Element<'a, Message> {
            let x = halbfett(s.text.as_str(), 14);
            if s.offen {
                container(x.color(stil::BERNSTEIN))
                    .padding([1, 6])
                    .style(|_: &Theme| container::Style {
                        background: Some(stil::BERNSTEIN_GRUND.into()),
                        border: stil::rand(stil::BERNSTEIN_GRUND, 0.0, 4.0),
                        ..Default::default()
                    })
                    .into()
            } else {
                container(x).padding([1, 0]).into()
            }
        });
        gemeint = gemeint.push(Row::with_children(teile).spacing(4).wrap());
    }
    for p in &z.punkte {
        let mut r = Row::new()
            .spacing(8)
            .align_y(Alignment::Center)
            .push(t(p.text.as_str()).style(stil::text2));
        if p.ki.is_some() {
            r = r.push(ki_marke());
        }
        let mut knoepfe = Row::new().spacing(6);
        if p.art == PunktArt::Lesung {
            knoepfe = knoepfe.push(knopf_text(
                "In Prüfen öffnen",
                false,
                Some(N::SeiteOeffnen(z.ort.clone())),
            ));
        }
        for k in &p.knoepfe {
            knoepfe = knoepfe.push(antwort_knopf(z, &p.schluessel, k, &k.text, false));
        }
        r = r.push(knoepfe);
        gemeint = gemeint.push(container(r.wrap().vertical_spacing(4)).padding([2, 0]));
    }
    if let Some(s) = stand_text(z.stand).filter(|_| z.punkte.is_empty()) {
        gemeint = gemeint.push(
            row![
                symbol(pfad::HAKEN, 13.0, stil::GRUEN),
                halbfett(s, 13).color(stil::GRUEN),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        );
    }
    let inhalt = container(spalten(eintrag.into(), geschrieben.into(), gemeint.into()))
        .padding([12, 14])
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: gewaehlt.then(|| stil::BLAU_GRUND.into()),
            ..Default::default()
        });
    let punkt = z
        .punkte
        .iter()
        .find(|p| p.offen)
        .or(z.punkte.first())
        .map(|p| p.schluessel.clone());
    mouse_area(inhalt)
        .on_press(senden(N::Waehlen {
            ort: z.ort.clone(),
            punkt,
        }))
        .interaction(mouse::Interaction::Pointer)
        .into()
}

fn ki_marke<'a>() -> Element<'a, Message> {
    container(halbfett("KI schlägt vor", 13).color(stil::VIOLETT))
        .padding([3, 8])
        .style(|_: &Theme| container::Style {
            background: Some(stil::VIOLETT_GRUND.into()),
            border: stil::rand(stil::VIOLETT_GRUND, 0.0, 11.0),
            ..Default::default()
        })
        .into()
}

fn ki_kasten<'a>(was: &str, grund: &'a str) -> Element<'a, Message> {
    container(
        column![
            halbfett(format!("KI schlägt vor: {was}"), 15).color(stil::VIOLETT),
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
        return container(t("Wähle links einen Eintrag.").style(stil::text2))
            .center(Length::Fill)
            .into();
    };
    let oeffnen = knopf_text("Seite öffnen", false, Some(N::SeiteOeffnen(z.ort.clone())));
    let stellen = a.stellen();
    if let (Some(p), true) = (punkt, stellen.len() > 1) {
        // Passen alle Stellen, steht die Frage gleich darunter, sonst unten am Rand.
        let n = stellen.len();
        return responsive(move |platz| {
            let kopf = row![
                halbfett(p.text.as_str(), 15).width(Length::Fill),
                knopf_text("Seite öffnen", false, Some(N::SeiteOeffnen(z.ort.clone()))),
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

    let (n, y) = zeile_im_foto(tab, &z.ort.rel, &z.zeilen, stellen.first().map(|s| s.1));
    let titel = stellen
        .first()
        .map(|s| s.1.geschrieben.as_str())
        .filter(|s| !s.is_empty())
        .or(z.geschrieben.first().map(String::as_str))
        .unwrap_or("Eintrag");
    let wo = match n {
        Some(n) => format!("{}, Zeile {n}", seite_name(&z.ort.rel)),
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
    let bild = ausschnitt(a.bild(&z.ort.rel, y, true), 200.0);
    let mut c = column![kopf, bild].spacing(14);
    if punkt.is_some() {
        c = c.push(fragebereich(a, z, false));
    }
    scrollable(c).into()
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
            Some(n) => format!("{}, Zeile {n}", seite_name(&s.eintrag.rel)),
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
            container(ausschnitt(a.bild(&s.eintrag.rel, ort, false), 70.0))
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
            container(t(format!("{weitere} weitere, nach unten blättern")).style(stil::text2))
                .padding([9, 12]),
        );
    }
    container(c).padding(1).style(stil::karte).into()
}

pub(super) fn ausschnitt<'a>(
    bild: Option<&'a Result<Handle, String>>,
    hoehe: f32,
) -> Element<'a, Message> {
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
            rahmen(t("Foto nicht da").style(stil::gedaempft).into()),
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
        PunktArt::Zaehlung { .. }
            | PunktArt::Rolle(_)
            | PunktArt::Nennung { .. }
            | PunktArt::Lesung
    );
    let feld = || {
        text_input("Was ist gemeint?", &a.eingabe)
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
        c = c.push(
            t(match (&p.art, viele) {
                (PunktArt::Vorname { kurz }, true) => {
                    format!("Was heißt „{kurz}“ an den angehakten Stellen?")
                }
                (PunktArt::Vorname { kurz }, false) => format!("Was heißt „{kurz}“ hier?"),
                _ => p.text.clone(),
            })
            .style(stil::text2),
        );
    }
    if let (PunktArt::Haus { moeglich }, Some(b)) = (&p.art, a.haus.bestand.as_deref()) {
        for nr in moeglich {
            c = c.push(haus_bekannt(nr, personen::im_haus(b, nr)));
        }
    }
    if p.art == PunktArt::Lesung {
        return c
            .push(knopf_text(
                "In Prüfen öffnen",
                true,
                Some(N::SeiteOeffnen(z.ort.clone())),
            ))
            .into();
    }
    let zeigt_feld = feld_moeglich && (!viele || a.eigenes);
    if zeigt_feld && !viele {
        c = c.push(t("Gemeint").style(stil::text2)).push(feld());
    }
    let mut knoepfe = Row::new().spacing(6).align_y(Alignment::Center);
    if getippt && zeigt_feld && !viele {
        knoepfe = knoepfe.push(knopf_text("Übernehmen", true, Some(N::EingabeFertig)));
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
            Some((wert, _)) if ist_vorschlag && k.wahl == Wahl::Ja => format!("ja, {wert}"),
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
    if viele && feld_moeglich {
        let k = Knopf {
            text: "anderes …".into(),
            wahl: Wahl::Eigenes,
        };
        knoepfe = knoepfe.push(antwort_knopf(z, &p.schluessel, &k, &k.text, false));
    }
    if !viele {
        knoepfe = knoepfe.push(
            button(t("überspringen"))
                .padding([6, 10])
                .style(stil::flach)
                .on_press(senden(N::Taste(super::Taste::Weiter))),
        );
    }
    c = c.push(knoepfe.wrap().vertical_spacing(6));
    if viele && zeigt_feld {
        c = c.push(
            row![
                feld().width(Length::Fill),
                knopf_text("Übernehmen", true, getippt.then_some(N::EingabeFertig)),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
    }
    let fuss = if p.ki.is_some() {
        "Die KI schlägt nur vor. Kurzschrift bekommt sie nicht zu sehen."
    } else {
        "Die Abschrift bleibt, wie sie ist."
    };
    c.push(t(fuss).style(stil::text2)).into()
}

/// Wer laut Hausgeschichte in dem Haus genannt ist.
fn haus_bekannt<'a>(nr: &str, namen: Vec<String>) -> Element<'a, Message> {
    const MAX: usize = 6;
    let mehr = namen.len().saturating_sub(MAX);
    let mut c = column![halbfett(format!("Haus {nr} in der Hausgeschichte"), 13)].spacing(3);
    if namen.is_empty() {
        c = c.push(t("Dort ist niemand genannt.").style(stil::text2));
    }
    for n in namen.into_iter().take(MAX) {
        c = c.push(t(n));
    }
    if mehr > 0 {
        c = c.push(t(format!("und {mehr} weitere")).style(stil::text2));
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
        t("Antworten nicht gespeichert").color(stil::FEHLER_TEXT)
    } else if a.ausstehend().is_some() {
        t("wird gespeichert …").style(stil::text2)
    } else {
        t("Alle Antworten gespeichert").style(stil::text2)
    };
    let mut r = Row::new().spacing(18).align_y(Alignment::Center);
    r = if a.ansicht() == Ansicht::Personen {
        r.push(gruppe(&["↑", "↓"], "Person"))
            .push(gruppe(&["→"], "weiß nicht"))
    } else {
        r.push(gruppe(&["↑", "↓"], "Frage"))
            .push(gruppe(&["j"], "ja"))
            .push(gruppe(&["n"], "nein"))
            .push(gruppe(&["→"], "überspringen"))
    };
    r = r.push(space().width(Length::Fill)).push(stand.size(13));
    if let Some(s) = a.uebergabe.stand() {
        r = r.push(t(s).size(13).style(stil::text2));
    }
    if a.ansicht() == Ansicht::Personen && !a.haus.zeit.is_empty() {
        let wann = format!("Hausgeschichte gelesen: {}", a.haus.zeit);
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
