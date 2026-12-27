//! Ansicht „Personen“: links die Fälle, rechts der Vergleich (Bilder 10 und 11 in
//! `docs/superpowers/bilder/aufbereiten`).

use iced::widget::{
    Column, Row, button, checkbox, column, container, mouse_area, pick_list, responsive, row,
    scrollable, space, stack, text, text_input,
};
use iced::{Alignment, Element, Length, Padding, Theme, mouse};

use gestalt::{halbfett, hinweis, linie, pfad, stil, symbol, t};
use lesepult_kern::aufbereiten::vergleich::FallArt;

use super::liste::{
    knopf_text, leer, reiter, seite_name, stelle_zeigen, umfang_name, zeile_im_foto,
};
use super::personen::{
    ARTEN, Feld, Hauskarte, Karte, PersonenNachricht as P, Selbst, Spalte, TREFFER_MAX, Vergleich,
    Wer, Zeichen,
};
use super::regeln::RegelNachricht;
use super::{Aufbereiten, AufbereitenNachricht as N, senden};
use crate::app::Message;
use crate::projekt::ProjektTab;

const KARTE: f32 = 66.0;
/// Mit Schild „Hausgeschichte“ darunter.
const KARTE_HAUS: f32 = 92.0;
const ABSTAND: f32 = 8.0;
const ABSCHNITT: f32 = 36.0;
const MERKMAL_BREITE: f32 = 88.0;
const SPALTE_MIN: f32 = 232.0;
/// So weit über und unter dem Sichtbaren wird schon gezeichnet.
const RAND: f32 = 400.0;
/// Höhe der Liste, solange sie ihre nicht gemeldet hat.
const HOEHE: f32 = 900.0;

const ANDERE_DATEI: sprache::Wort =
    sprache::Wort::neu("Andere Datei wählen …", "Choose another file …");
const ENTFERNEN: sprache::Wort = sprache::Wort::neu("Entfernen", "Remove");

fn person(p: P) -> Message {
    senden(N::Person(p))
}

fn knopf<'a>(beschriftung: &str, primaer: bool, p: Option<P>) -> Element<'a, Message> {
    knopf_text(beschriftung, primaer, p.map(N::Person))
}

fn flach<'a>(beschriftung: &'a str, p: P) -> Element<'a, Message> {
    button(halbfett(beschriftung, 13))
        .padding([6, 12])
        .style(stil::flach)
        .on_press(person(p))
        .into()
}

pub(super) fn ansicht<'a>(tab: &'a ProjektTab, a: &'a Aufbereiten) -> Element<'a, Message> {
    responsive(move |platz| {
        let links = (platz.width * 0.26).clamp(230.0, 340.0);
        // Die englischen Wörter in der Kopfzeile sind länger.
        let schmal = platz.width < if sprache::englisch() { 1080.0 } else { 900.0 };
        let rechts: Element<'_, Message> = match (&a.personen.selbst, a.vergleich()) {
            (Some(s), _) if !s.vergleicht() => selbst(s),
            (_, Some(v)) => vergleich(tab, a, v),
            _ => {
                let nichts = ARTEN.iter().all(|x| a.karten(*x).is_empty());
                let text = if nichts {
                    tr!(
                        "Hier ist niemand zu vergleichen",
                        "There is nobody to compare here"
                    )
                } else {
                    tr!("Wähle links eine Person", "Choose a person on the left")
                };
                leer(text, None, None)
            }
        };
        column![
            kopf(a, schmal),
            row![
                container(liste(a)).width(links).height(Length::Fill),
                container(rechts)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .padding(1)
                    .style(stil::karte),
            ]
            .spacing(18),
        ]
        .spacing(16)
        .padding(18)
        .into()
    })
    .into()
}

fn kopf(a: &Aufbereiten, schmal: bool) -> Element<'_, Message> {
    let tipp = tr!(
        "Projektdatei des Programms Hausgeschichte. Sie wird hier nur gelesen, nie geändert.",
        "Project file of the Hausgeschichte program. It is only read here, never changed."
    );
    let datei: Element<'_, Message> = match a.haus.name() {
        Some(name) => pick_list([ANDERE_DATEI.t(), ENTFERNEN.t()], None::<&str>, |w| {
            senden(if w == ENTFERNEN.t() {
                N::HausEntfernen
            } else {
                N::HausWaehlen
            })
        })
        .placeholder(name)
        .text_size(13)
        .padding([6, 12])
        .style(stil::auswahl)
        .into(),
        None => knopf_text(
            tr!("Datei wählen …", "Choose file …"),
            false,
            Some(N::HausWaehlen),
        ),
    };
    let mut r = Row::new()
        .spacing(12)
        .align_y(Alignment::Center)
        .push(reiter(a));
    if !schmal {
        r = r.push(t(umfang_name(&a.umfang)).style(stil::text2));
    }
    r = r.push(space().width(Length::Fill));
    if !schmal {
        r = r.push(t(tr!("Hausgeschichte", "Hausgeschichte")).style(stil::text2));
    }
    r.push(hinweis(datei, tipp))
        .push(
            button(
                row![
                    symbol(pfad::PLUS, 14.0, stil::TINTE),
                    halbfett(tr!("Selbst zusammenführen", "Merge manually"), 13)
                        .wrapping(text::Wrapping::None),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([6, 12])
            .style(stil::knopf)
            .on_press(person(P::SelbstBeginnen)),
        )
        .into()
}

// ---------- Links ----------

fn abschnitt_titel(a: FallArt) -> &'static str {
    match a {
        FallArt::Vergleichen => tr!("Zu vergleichen", "To compare"),
        FallArt::Erledigt => tr!("Erledigt", "Done"),
        FallArt::Verschieden => tr!(
            "Gleicher Name, verschiedene Personen",
            "Same name, different persons"
        ),
    }
}

/// Ein Abschnitt der Liste: jede Karte mit ihrer Höhe und ob sie gezeichnet wird.
type Abschnitt<'a> = (FallArt, Vec<(&'a Karte, f32, bool)>);

/// Die nicht leeren Abschnitte. Lange Listen zeichnen nur, was zu sehen ist.
pub(super) fn abschnitte(a: &Aufbereiten) -> Vec<Abschnitt<'_>> {
    let hoehe = if a.personen.liste_hoehe > 0.0 {
        a.personen.liste_hoehe
    } else {
        HOEHE
    };
    let hoch = |k: &Karte| if k.haus { KARTE_HAUS } else { KARTE } + ABSTAND;
    let mut alle: Vec<Abschnitt> = ARTEN
        .iter()
        .map(|x| {
            let karten = a.karten(*x).into_iter();
            (*x, karten.map(|k| (k, hoch(k), false)).collect::<Vec<_>>())
        })
        .filter(|(_, k)| !k.is_empty())
        .collect();
    let ganz: f32 = alle
        .iter()
        .map(|(_, k)| ABSCHNITT + k.iter().map(|k| k.1).sum::<f32>())
        .sum();
    // Die Liste kann seit dem Rollen kürzer geworden sein.
    let ab = a.personen.liste_ab.min((ganz - hoehe).max(0.0));
    let mut y = 0.0;
    for (_, karten) in &mut alle {
        y += ABSCHNITT;
        for (_, h, zu_sehen) in karten {
            *zu_sehen = y + *h >= ab - RAND && y <= ab + hoehe + RAND;
            y += *h;
        }
    }
    alle
}

fn liste(a: &Aufbereiten) -> Element<'_, Message> {
    let gewaehlt = a
        .personen
        .gewaehlt
        .as_ref()
        .filter(|_| a.personen.selbst.is_none());
    let mut c = Column::new();
    for (art, karten) in abschnitte(a) {
        let titel = row![
            halbfett(abschnitt_titel(art), 13).width(Length::Fill),
            t(karten.len().to_string()).style(stil::text2),
        ];
        c = c.push(container(titel).padding([8, 0]).height(ABSCHNITT));
        let mut leer = 0.0;
        for (k, h, zu_sehen) in karten {
            if zu_sehen {
                c = c
                    .push(space().height(std::mem::take(&mut leer)))
                    .push(karte(k, gewaehlt == Some(&k.schluessel)));
            } else {
                leer += h;
            }
        }
        c = c.push(space().height(leer));
    }
    scrollable(container(c).padding(Padding::ZERO.right(16)))
        .on_scroll(|v| {
            person(P::ListeGescrollt {
                ab: v.absolute_offset().y,
                hoehe: v.bounds().height,
            })
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn schild<'a>(beschriftung: impl Into<String>, haus: bool) -> Element<'a, Message> {
    let farbe = if haus { stil::HELLBLAU } else { stil::LEISTE };
    container(text(beschriftung.into()).size(12).font(stil::SANS))
        .padding([1, 8])
        .style(move |_: &Theme| container::Style {
            background: Some(farbe.into()),
            border: stil::rand(farbe, 0.0, 9.0),
            ..Default::default()
        })
        .into()
}

fn karte(k: &Karte, aktiv: bool) -> Element<'_, Message> {
    let eine_zeile = |x: text::Text<'static>| x.wrapping(text::Wrapping::None);
    let mut c = column![
        eine_zeile(halbfett(k.titel.clone(), 14)),
        eine_zeile(t(k.unter.clone()).size(13)).style(stil::text2),
    ]
    .spacing(4);
    if k.haus {
        c = c.push(schild(tr!("Hausgeschichte", "Hausgeschichte"), true));
    }
    let inhalt = container(c)
        .padding([10, 12])
        .width(Length::Fill)
        .height(if k.haus { KARTE_HAUS } else { KARTE })
        .clip(true)
        .style(stil::auswahl_karte(aktiv));
    let knopf = mouse_area(inhalt)
        .on_press(person(P::Waehlen(k.schluessel.clone())))
        .interaction(mouse::Interaction::Pointer);
    // Lange Texte schneidet die Karte ab; ganz stehen sie im Hinweis.
    let ganz: Element<'_, Message> = if k.titel.chars().count() + k.unter.chars().count() > 60 {
        hinweis(knopf, format!("{}: {}", k.titel, k.unter))
    } else {
        knopf.into()
    };
    container(ganz)
        .padding(Padding::ZERO.bottom(ABSTAND))
        .into()
}

// ---------- Rechts ----------

fn vergleich<'a>(
    tab: &'a ProjektTab,
    a: &'a Aufbereiten,
    v: &'a Vergleich,
) -> Element<'a, Message> {
    responsive(move |platz| {
        let breite = platz.width - 36.0;
        let inhalt = if v.nebeneinander {
            nebeneinander(tab, a, v, breite)
        } else {
            anhaken(tab, a, v, breite)
        };
        scrollable(container(inhalt).padding(18)).into()
    })
    .into()
}

/// „SAM_9001, Zeile 4“ und der Ausschnitt dazu.
fn stelle<'a>(
    tab: &'a ProjektTab,
    a: &'a Aufbereiten,
    s: &'a Spalte,
) -> Option<(String, Element<'a, Message>)> {
    let st = s.stelle.as_ref()?;
    let rel = &st.eintrag.rel;
    let (zeile, lage) = zeile_im_foto(tab, rel, &st.zeilen, Some(st));
    let wo = match zeile {
        Some(n) => trf!("{}, Zeile {n}", "{}, line {n}", seite_name(rel)),
        None => seite_name(rel).to_owned(),
    };
    let bild = mouse_area(stelle_zeigen(tab, a, rel, zeile, lage, false))
        .on_press(senden(N::SeiteOeffnen(st.eintrag.clone())))
        .interaction(mouse::Interaction::Pointer);
    Some((wo, hinweis(bild, tr!("Seite öffnen", "Open page"))))
}

fn blau<'a>(inhalt: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(inhalt)
        .padding([10, 13])
        .width(Length::Fill)
        .style(|_: &Theme| container::Style {
            background: Some(stil::BLAU_GRUND.into()),
            border: stil::rand(stil::BLAU_GRUND, 0.0, 8.0),
            ..Default::default()
        })
        .into()
}

fn spalten_kopf<'a>(
    tab: &'a ProjektTab,
    a: &'a Aufbereiten,
    nr: usize,
    s: &'a Spalte,
) -> Element<'a, Message> {
    let haus = matches!(s.wer, Wer::Haus(_));
    let bild = stelle(tab, a, s);
    let (wo, unten) = match bild {
        Some((wo, bild)) => (wo, bild),
        None => {
            let quellen = if s.quellen.is_empty() {
                column![t(tr!("Keine Quelle genannt", "No source named")).style(stil::text2)]
            } else {
                Column::with_children(s.quellen.iter().map(|q| t(q.as_str()).into())).spacing(3)
            };
            let wo = match s.vorschlag.as_ref().filter(|_| s.an) {
                Some(r) => trf!(
                    "nach der Regel „{}“",
                    "by the rule “{}”",
                    super::anzeige::regel(r)
                ),
                None => tr!("aus der Projektdatei", "from the project file").into(),
            };
            (wo, blau(quellen))
        }
    };
    let haken = checkbox(s.an)
        .label(s.titel.as_str())
        .size(18)
        .text_size(14)
        .spacing(10)
        .font(stil::SANS_HALBFETT)
        .style(stil::kaestchen)
        .on_toggle(move |an| person(P::Haken { nr, an }));
    let schildchen = if haus {
        tr!("Hausgeschichte", "Hausgeschichte")
    } else {
        tr!("Abschrift", "Transcription")
    };
    let vorschlag = s.vorschlag.as_ref().filter(|_| s.an);
    let tipp = if vorschlag.is_some() {
        tr!(
            "Vorab angehakt, weil sie zu den Einträgen passt. Es gilt erst mit deiner Antwort.",
            "Ticked in advance because it fits the entries. It only counts once you answer."
        )
    } else if haus {
        tr!(
            "Angehakt: Es ist diese Person der Hausgeschichte. Ohne Haken: Sie ist es nicht.",
            "Ticked: it is this person in Hausgeschichte. Not ticked: it is not."
        )
    } else {
        tr!(
            "Ohne Haken gilt sie als andere Person.",
            "Without a tick this counts as a different person."
        )
    };
    column![
        hinweis(haken, tipp),
        container(
            column![
                t(s.unter.as_str()).size(13).style(stil::text2),
                t(wo).size(13).style(stil::text2),
                row![
                    schild(schildchen, haus),
                    vorschlag.map(|_| schild(tr!("Vorschlag", "Suggestion"), false)),
                ]
                .spacing(6),
            ]
            .spacing(4),
        )
        .padding(Padding::ZERO.left(28)),
        unten,
    ]
    .spacing(8)
    .into()
}

fn feld(f: &Feld) -> Element<'_, Message> {
    let wert = t(f.wert.as_str());
    let zeile: Element<'_, Message> = match f.zeichen {
        Zeichen::Passt => row![symbol(pfad::HAKEN, 14.0, stil::GRUEN), wert]
            .spacing(8)
            .align_y(Alignment::Center)
            .into(),
        Zeichen::Warnung => row![symbol(pfad::WARN, 14.0, stil::BERNSTEIN), wert]
            .spacing(8)
            .align_y(Alignment::Center)
            .into(),
        Zeichen::Ohne => wert.into(),
    };
    let mut c = Column::new().spacing(3).push(zeile);
    if !f.dazu.is_empty() {
        c = c.push(t(f.dazu.as_str()).size(13).style(stil::text2));
    }
    c.into()
}

fn gegenueber<'a>(
    tab: &'a ProjektTab,
    a: &'a Aufbereiten,
    v: &'a Vergleich,
    platz: f32,
) -> Element<'a, Message> {
    let n = v.spalten.len().max(1) as f32;
    let breite = ((platz - MERKMAL_BREITE - n - 2.0) / n).max(SPALTE_MIN);
    let strich = || container(space().width(1).height(Length::Fill)).style(stil::trenner);
    let reihe = |was: &'a str, zellen: Vec<Element<'a, Message>>| {
        let mut r = Row::new().height(Length::Shrink).push(
            container(t(was).style(stil::text2))
                .padding([11, 13])
                .width(MERKMAL_BREITE),
        );
        for z in zellen {
            // Platz für den senkrechten Strich.
            r = r
                .push(space().width(1))
                .push(container(z).padding([11, 13]).width(breite));
        }
        r
    };
    let koepfe = v.spalten.iter().enumerate();
    let mut c = Column::new().push(
        container(reihe(
            "",
            koepfe.map(|(i, s)| spalten_kopf(tab, a, i, s)).collect(),
        ))
        .style(stil::grund_hell),
    );
    for (i, was) in v.felder.iter().enumerate() {
        let zellen = v.spalten.iter().map(|s| feld(&s.felder[i])).collect();
        c = c
            .push(container(linie()).width(MERKMAL_BREITE + n * (breite + 1.0)))
            .push(reihe(super::anzeige::feld(was), zellen));
    }
    // Die senkrechten Striche als eigene Lage: In einer Zeile ohne feste Höhe hätten sie keine.
    let mut striche = Row::new().push(space().width(MERKMAL_BREITE));
    for _ in &v.spalten {
        striche = striche.push(strich()).push(space().width(breite));
    }
    let karte = container(stack![c, striche.height(Length::Fill)])
        .padding(1)
        .style(stil::karte);
    scrollable(karte)
        .direction(scrollable::Direction::Horizontal(
            scrollable::Scrollbar::new().width(8).scroller_width(8),
        ))
        .into()
}

fn namenswahl<'a>(a: &'a Aufbereiten, v: &'a Vergleich) -> Element<'a, Message> {
    let namen = v.namen();
    let gilt = a.personen.name.clone().or_else(|| v.vorschlag());
    let mut knoepfe = Row::new().spacing(8).align_y(Alignment::Center);
    for (n, anzahl) in &namen {
        let an = !a.personen.name_feld && gilt.as_ref() == Some(*n);
        let mut inhalt = Row::new()
            .spacing(8)
            .push(halbfett(format!("{} {}", n.0, n.1), 13));
        if *anzahl > 0 {
            inhalt = inhalt.push(t(format!("{anzahl}×")).size(13));
        }
        knoepfe = knoepfe.push(
            button(inhalt)
                .padding([6, 12])
                .style(stil::knopf_an(an))
                .on_press(person(P::Name(n.0.clone(), n.1.clone()))),
        );
    }
    // Ein eigener Name, der bei niemandem steht.
    let eigener = gilt
        .as_ref()
        .filter(|g| !a.personen.name_feld && !namen.iter().any(|(n, _)| n == g));
    if let Some(g) = eigener {
        knoepfe = knoepfe.push(
            button(halbfett(format!("{} {}", g.0, g.1), 13))
                .padding([6, 12])
                .style(stil::knopf_an(true))
                .on_press(person(P::NameAnders)),
        );
    }
    knoepfe = knoepfe.push(
        button(halbfett(tr!("anderer …", "other …"), 13))
            .padding([6, 12])
            .style(stil::knopf_an(a.personen.name_feld))
            .on_press(person(P::NameAnders)),
    );
    let mut links = column![
        t(tr!(
            "Gemeinsamer Name zum Suchen",
            "Shared name for searching"
        ))
        .size(13)
        .style(stil::text2),
        knoepfe.wrap().vertical_spacing(6),
    ]
    .spacing(8);
    if let (true, Some((vor, nach))) = (a.personen.name_feld, &a.personen.name) {
        let feld = |was: &'a str, wert: &'a str| {
            text_input(was, wert)
                .size(14)
                .padding([7, 10])
                .style(stil::feld)
        };
        links = links.push(
            row![
                feld(tr!("Vorname", "First name"), vor)
                    .on_input(move |x| person(P::NameEingabe(x, nach.clone()))),
                feld(tr!("Familienname", "Family name"), nach)
                    .on_input(move |x| person(P::NameEingabe(vor.clone(), x))),
            ]
            .spacing(6),
        );
    }
    let rechts = column![
        t(tr!("Geschrieben als", "Written as"))
            .size(13)
            .style(stil::text2),
        t(v.geschrieben().join(", ")),
        t(tr!(
            "bleibt so und geht zur Hausgeschichte mit",
            "stays as is and goes along to Hausgeschichte"
        ))
        .size(13)
        .style(stil::text2),
    ]
    .spacing(8);
    row![
        links.width(Length::FillPortion(5)),
        rechts.width(Length::FillPortion(4)),
    ]
    .spacing(20)
    .into()
}

fn anhaken<'a>(
    tab: &'a ProjektTab,
    a: &'a Aufbereiten,
    v: &'a Vergleich,
    breite: f32,
) -> Element<'a, Message> {
    let kopf = row![
        halbfett(v.frage.as_str(), 17).width(Length::Fill),
        t(tr!(
            "Angehakt wird, was zusammengehört",
            "Tick what belongs together"
        ))
        .size(13)
        .style(stil::text2),
        hinweis(
            button(halbfett(tr!("Regeln …", "Rules …"), 13))
                .padding([2, 10])
                .style(stil::knopf)
                .on_press(person(P::Regeln(RegelNachricht::Oeffnen))),
            tr!(
                "Festlegen, wer vorab angehakt ist",
                "Set who is ticked in advance"
            ),
        ),
    ]
    .spacing(12)
    .align_y(Alignment::Center);
    let mehrere = v.spalten.len() > 1;
    let abschrift = v
        .spalten
        .iter()
        .filter(|s| matches!(s.wer, Wer::Nennungen(_)))
        .count();
    let verschieden = if abschrift > 1 {
        tr!("Alles verschiedene Personen", "All different persons")
    } else {
        tr!("Keine davon", "None of them")
    };
    let selbst = a.personen.selbst.is_some();
    let weiter = if selbst {
        tr!("Abbrechen", "Cancel")
    } else if v.art == FallArt::Erledigt {
        tr!("Weiter", "Next")
    } else {
        tr!("Weiß nicht", "Don’t know")
    };
    let knoepfe = row![
        knopf(
            tr!(
                "Angehakte sind dieselbe Person",
                "Ticked ones are the same person"
            ),
            true,
            v.genug().then_some(P::Dieselbe),
        ),
        knopf(verschieden, false, mehrere.then_some(P::AlleVerschieden)),
        flach(weiter, P::WeissNicht),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let dort = a.haus.bestand.is_some();
    let satz = if dort {
        tr!(
            "Die Projektdatei der Hausgeschichte wird hier nur gelesen. Deine Zuordnung geht bei der Übergabe mit, und die Hausgeschichte zeigt sie dir vor dem Einlesen noch einmal. Die Abschrift bleibt, wie sie ist.",
            "The Hausgeschichte project file is only read here. Your assignment goes along with the handover, and Hausgeschichte shows it to you once more before importing it. The transcription stays as it is."
        )
    } else {
        tr!(
            "Die Abschrift bleibt, wie sie ist.",
            "The transcription stays as it is."
        )
    };
    column![
        kopf,
        gegenueber(tab, a, v, breite),
        namenswahl(a, v),
        knoepfe.wrap().vertical_spacing(6),
        t(satz).size(13).style(stil::text2),
    ]
    .spacing(16)
    .into()
}

fn nebeneinander<'a>(
    tab: &'a ProjektTab,
    a: &'a Aufbereiten,
    v: &'a Vergleich,
    breite: f32,
) -> Element<'a, Message> {
    let mut c = Column::new()
        .spacing(16)
        .push(halbfett(v.frage.as_str(), 17));
    if !v.hinweis.is_empty() {
        let mut saetze = Row::new().spacing(4);
        if v.art == FallArt::Verschieden {
            saetze = saetze.push(t(tr!(
                "Die App hält sie auseinander:",
                "The app keeps them apart:"
            )));
        }
        for (i, s) in v.hinweis.iter().enumerate() {
            saetze = saetze.push(if i == 0 && v.art == FallArt::Verschieden {
                halbfett(s.as_str(), 14)
            } else {
                t(s.as_str())
            });
        }
        c = c.push(blau(saetze.wrap()));
    }
    // Zu zweit nebeneinander, bei schmalem Platz untereinander.
    let je = if breite < 560.0 { 1 } else { 2 };
    let reihen = v.spalten.chunks(je).enumerate().map(|(r, teil)| {
        let mut reihe = Row::new().spacing(16);
        for (i, s) in teil.iter().enumerate() {
            reihe = reihe.push(personenkarte(tab, a, v, r * je + i, s));
        }
        for _ in teil.len()..je {
            reihe = reihe.push(space().width(Length::Fill));
        }
        reihe.into()
    });
    let karten = Column::with_children(reihen).spacing(16);
    let n = v.spalten.len();
    let mut knoepfe = Row::new().spacing(8).align_y(Alignment::Center);
    if v.art == FallArt::Verschieden {
        let wort = super::fragen::zahlwort(n).to_lowercase();
        knoepfe = knoepfe.push(knopf(
            &trf!("Stimmt, {wort} Personen", "Correct, {wort} persons"),
            true,
            Some(P::AlleVerschieden),
        ));
    }
    let knoepfe = knoepfe
        .push(knopf(
            tr!("Doch dieselbe Person", "Same person after all"),
            false,
            Some(P::DochDieselbe),
        ))
        .push(flach(
            tr!(
                "Einträge anders verteilen",
                "Distribute entries differently"
            ),
            P::AndersVerteilen,
        ));
    let satz = match (v.art, n) {
        (FallArt::Verschieden, 2) => {
            tr!(
                "Mit „Stimmt“ schlägt auch die Hausgeschichte die beiden nicht zum Zusammenführen vor.",
                "With “Correct”, Hausgeschichte will not suggest merging the two either."
            )
        }
        (FallArt::Verschieden, _) => {
            tr!(
                "Mit „Stimmt“ schlägt auch die Hausgeschichte sie nicht zum Zusammenführen vor.",
                "With “Correct”, Hausgeschichte will not suggest merging them either."
            )
        }
        _ => tr!(
            "Bestätigt: Sie gelten als verschiedene Personen.",
            "Confirmed: they count as different persons."
        ),
    };
    c.push(karten)
        .push(knoepfe.wrap().vertical_spacing(6))
        .push(t(satz).size(13).style(stil::text2))
        .into()
}

fn personenkarte<'a>(
    tab: &'a ProjektTab,
    a: &'a Aufbereiten,
    v: &'a Vergleich,
    nr: usize,
    s: &'a Spalte,
) -> Element<'a, Message> {
    let mut c = column![
        column![
            t(trf!("Person {}", "Person {}", nr + 1))
                .size(13)
                .style(stil::text2),
            halbfett(s.person.as_str(), 15),
            t([s.titel.as_str(), s.unter.as_str()].join(", "))
                .size(13)
                .style(stil::text2),
        ]
        .spacing(4),
    ]
    .spacing(12);
    if let Some((_, bild)) = stelle(tab, a, s) {
        c = c.push(bild);
    }
    let mut werte = Column::new();
    for was in ["Beruf", "Haus", "Ehefrau", "Ehemann", "Familie"] {
        let Some(i) = v.felder.iter().position(|f| *f == was) else {
            continue;
        };
        werte = werte.push(linie()).push(
            container(row![
                t(super::anzeige::feld(was)).style(stil::text2).width(100),
                t(s.felder[i].wert.as_str()).width(Length::Fill),
            ])
            .padding([9, 0]),
        );
    }
    c = c.push(werte);
    for h in &s.haus {
        c = c.push(hausblock(nr, h, v.felder.contains(&"Ehemann")));
    }
    container(c)
        .padding(16)
        .width(Length::Fill)
        .style(stil::karte)
        .into()
}

fn hausblock(nr: usize, h: &Hauskarte, frau: bool) -> Element<'_, Message> {
    let mut c = column![
        schild(tr!("Hausgeschichte", "Hausgeschichte"), true),
        halbfett(h.titel.as_str(), 14)
    ]
    .spacing(5);
    for z in &h.zeilen {
        c = c.push(t(z.as_str()));
    }
    let id = h.id;
    let nein = |text: &str| knopf(text, false, Some(P::Haus { nr, id, ja: false }));
    let unten = if h.zugeordnet {
        row![
            symbol(pfad::HAKEN, 14.0, stil::GRUEN),
            halbfett(tr!("zugeordnet", "assigned"), 13).color(stil::GRUEN),
            space().width(Length::Fill),
            nein(tr!("doch nicht", "not after all")),
        ]
    } else {
        let frage = if frau {
            tr!("Ist das diese Frau?", "Is it this woman?")
        } else {
            tr!("Ist das dieser Mann?", "Is it this man?")
        };
        row![
            t(frage).width(Length::Fill),
            knopf(tr!("ja", "yes"), false, Some(P::Haus { nr, id, ja: true })),
            nein(tr!("nein", "no")),
        ]
    };
    blau(c.push(unten.spacing(6).align_y(Alignment::Center)))
}

fn selbst(s: &Selbst) -> Element<'_, Message> {
    let suche = text_input(tr!("Name suchen", "Search name"), &s.suche)
        .size(14)
        .padding([8, 10])
        .style(stil::feld)
        .on_input(|x| person(P::Suchen(x)));
    let mut l = Column::new();
    for x in &s.treffer {
        let wer = x.wer.clone();
        l = l.push(linie()).push(
            container(
                row![
                    checkbox(x.an)
                        .label(x.titel.as_str())
                        .size(18)
                        .text_size(14)
                        .spacing(10)
                        .font(stil::SANS_HALBFETT)
                        .style(stil::kaestchen)
                        .on_toggle(move |an| person(P::SelbstHaken {
                            wer: wer.clone(),
                            an
                        })),
                    t(x.unter.as_str()).size(13).style(stil::text2),
                ]
                .spacing(14)
                .align_y(Alignment::Center),
            )
            .padding([9, 2]),
        );
    }
    let gefunden = s.treffer.iter().filter(|x| !x.an).count();
    if gefunden == 0 && !s.suche.trim().is_empty() {
        l = l.push(
            container(t(tr!("Niemand heißt so.", "Nobody has this name.")).style(stil::text2))
                .padding([10, 2]),
        );
    } else if gefunden >= TREFFER_MAX {
        l = l.push(
            container(
                t(tr!(
                    "Es gibt mehr. Such genauer.",
                    "There are more. Search more precisely."
                ))
                .style(stil::text2),
            )
            .padding([10, 2]),
        );
    }
    let genug = s.anzahl() > 1;
    column![
        halbfett(
            tr!(
                "Welche Personen gehören zusammen?",
                "Which persons belong together?"
            ),
            17
        ),
        t(tr!(
            "Such die Namen und hake mindestens zwei an.",
            "Search for the names and tick at least two."
        ))
        .style(stil::text2),
        suche,
        scrollable(l).width(Length::Fill).height(Length::Fill),
        row![
            knopf(
                tr!("Vergleichen", "Compare"),
                true,
                genug.then_some(P::SelbstVergleichen)
            ),
            flach(tr!("Abbrechen", "Cancel"), P::WeissNicht),
        ]
        .spacing(8),
    ]
    .spacing(14)
    .padding(18)
    .into()
}
