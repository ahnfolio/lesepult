//! Oberfläche von „Abkürzungen“: links die Liste, rechts was die gewählte heißt und wo sie steht.

use iced::widget::{
    Column, Row, button, column, container, mouse_area, pick_list, responsive, row, scrollable,
    space, text, text_input,
};
use iced::{Alignment, Element, Length, Padding, Theme, mouse};

use gestalt::{halbfett, linie, stil, t};
use lesepult_kern::aufbereiten::abkuerzungen::Festgelegt;
use lesepult_kern::aufbereiten::regelwerk::{KurzArt, mitgeliefert};
use lesepult_kern::eintragsarten::Feldbedeutung;
use lesepult_kern::zusatz::ZusatzId;

use super::abkuerzungen::{
    Eigenes, Filter, KurzNachricht as K, KurzOrt, KurzZeile, Neu, an_der_stelle,
};
use super::liste::{
    STELLE_HOEHE, gelb, ki_kasten, ki_marke, knopf_text, leer, seite_name, stelle_zeigen,
    tabellenkopf, zeile_im_foto,
};
use super::{Aufbereiten, AufbereitenNachricht as N, senden};
use crate::app::Message;
use crate::projekt::ProjektTab;

/// Id der Liste (für `scroll_to`).
pub(super) const LISTE: &str = "aufbereiten-abkuerzungen";
/// Darunter passen Reiter und „+ Abkürzung“ nicht mehr mit den Spalten zusammen.
const SCHMAL: f32 = 620.0;
/// Platz für den Satz unter den Stellen, samt Abstand.
const FUSS: f32 = 64.0;

fn m(n: K) -> Message {
    senden(N::Kurz(n))
}

fn knopf<'a>(text: &str, primaer: bool, n: K) -> Element<'a, Message> {
    knopf_text(text, primaer, Some(N::Kurz(n)))
}

fn oder(teile: &[String]) -> String {
    match teile {
        [] => String::new(),
        [eins] => eins.clone(),
        [vorn @ .., letzt] => trf!("{} oder {letzt}", "{} or {letzt}", vorn.join(", ")),
    }
}

fn art_name(a: KurzArt) -> &'static str {
    match a {
        KurzArt::Vorname => tr!("Vorname", "First name"),
        KurzArt::Beruf => tr!("Beruf", "Occupation"),
        KurzArt::Gebaeude => tr!("Gebäude", "Building"),
        KurzArt::Text => tr!("überall", "everywhere"),
    }
}

/// Bedeutungen zum Anklicken; dass ein Wort keine Abkürzung ist, hat einen eigenen Knopf.
fn zur_wahl(z: &KurzZeile) -> impl Iterator<Item = &String> {
    z.moeglich.iter().filter(|w| **w != z.kurz)
}

fn hat_zusatz(z: &KurzZeile) -> bool {
    z.festgelegt == Festgelegt::Projekt && z.abweichend() > 0
        || z.festgelegt == Festgelegt::Offen && z.ki.is_none() && ki_stellen(z) > 0
}

fn ki_stellen(z: &KurzZeile) -> usize {
    z.stellen.iter().filter(|s| s.ki.is_some()).count()
}

/// Ungefähre Höhe einer Zeile, um die gewählte ins Bild zu rollen.
pub(super) fn zeilen_hoehe(z: &KurzZeile) -> f32 {
    let knoepfe = if z.festgelegt == Festgelegt::Offen {
        38.0
    } else {
        0.0
    };
    41.0 + knoepfe + if hat_zusatz(z) { 21.0 } else { 0.0 }
}

pub(super) fn ansicht<'a>(tab: &'a ProjektTab, a: &'a Aufbereiten) -> Element<'a, Message> {
    responsive(move |platz| {
        let rechts = (platz.width * 0.33).clamp(300.0, 400.0);
        row![
            container(responsive(move |p| links(a, p.width < SCHMAL)))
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
}

// ---------- Links ----------

fn links(a: &Aufbereiten, schmal: bool) -> Element<'_, Message> {
    let neu = knopf(tr!("+ Abkürzung", "+ Abbreviation"), false, K::Neu);
    let mut filter = Row::new().spacing(6).align_y(Alignment::Center);
    for f in Filter::ALLE {
        let name = match f {
            Filter::Alle => tr!("Alle", "All"),
            Filter::Offen => tr!("Offen", "Open"),
            Filter::VonDir => tr!("Von dir", "By you"),
            Filter::Mitgeliefert => tr!("Mitgeliefert", "Built in"),
        };
        filter = filter.push(
            button(
                t(format!("{name} {}", a.kurz.anzahl(f)))
                    .size(13)
                    .wrapping(text::Wrapping::None),
            )
            .padding([4, 11])
            .style(stil::filter(a.kurz.filter == f))
            .on_press(m(K::Filter(f))),
        );
    }
    let mut kopf = Column::new().spacing(12);
    if schmal {
        kopf = kopf.push(row![filter.wrap(), space().width(Length::Fill), neu]);
    } else {
        kopf = kopf.push(
            row![
                filter,
                space().width(Length::Fill),
                t(tr!(
                    "gilt für das ganze Projekt",
                    "applies to the whole project"
                ))
                .size(13)
                .style(stil::gedaempft),
                neu
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        );
    }

    let zeilen: Vec<&KurzZeile> = a.kurz.gezeigt().collect();
    if zeilen.is_empty() {
        let inhalt = match a.kurz.filter {
            Filter::Alle => leer(
                tr!(
                    "Hier gibt es noch keine Abkürzungen",
                    "There are no abbreviations here yet"
                ),
                Some(
                    tr!(
                        "Sie erscheinen von selbst, sobald in der Abschrift eine steht.",
                        "They appear by themselves as soon as the transcription contains one."
                    )
                    .into(),
                ),
                None,
            ),
            Filter::Offen => leer(tr!("Alles festgelegt", "Everything settled"), None, None),
            _ => leer(tr!("Keine", "None"), None, None),
        };
        return column![kopf, inhalt].spacing(16).into();
    }
    let kopfwort = |s| halbfett(s, 13).color(stil::TEXT2);
    let titel = tabellenkopf(spalten(
        kopfwort(tr!("Abkürzung", "Abbreviation")).into(),
        kopfwort(tr!("heißt", "means")).into(),
        kopfwort(tr!("gilt bei", "applies to")).into(),
        kopfwort(tr!("Stellen", "Places")).into(),
        (!schmal).then(|| kopfwort(tr!("festgelegt", "set")).into()),
    ));
    let liste = zeilen.into_iter().fold(Column::new(), |c, z| {
        c.push(linie()).push(zeile(a, z, schmal))
    });
    let karte = container(column![
        titel,
        scrollable(liste)
            .id(LISTE)
            .on_scroll(|v| {
                m(K::Gescrollt {
                    ab: v.absolute_offset().y,
                    hoehe: v.bounds().height,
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
    kurz: Element<'a, Message>,
    heisst: Element<'a, Message>,
    bei: Element<'a, Message>,
    stellen: Element<'a, Message>,
    festgelegt: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    let mut r = row![
        container(kurz).width(92),
        container(heisst).width(Length::Fill),
        container(bei).width(78),
        container(stellen).align_right(56),
    ]
    .spacing(14);
    if let Some(f) = festgelegt {
        r = r.push(container(f).width(88));
    }
    r.into()
}

fn zeile<'a>(a: &'a Aufbereiten, z: &'a KurzZeile, schmal: bool) -> Element<'a, Message> {
    let gewaehlt = a.kurz.auswahl() == Some(z);
    let offen = z.festgelegt == Festgelegt::Offen;
    let mut heisst = Column::new().spacing(6);
    heisst = heisst.push(match (&z.ki, z.festgelegt) {
        (Some(ki), _) => row![gelb(format!("{}?", ki.wert)), ki_marke()]
            .spacing(8)
            .align_y(Alignment::Center)
            .wrap()
            .into(),
        (None, Festgelegt::Offen) if zur_wahl(z).next().is_none() => {
            gelb(tr!("unbekannt", "unknown").into())
        }
        (None, Festgelegt::Offen) => gelb(format!(
            "{}?",
            oder(&zur_wahl(z).cloned().collect::<Vec<_>>())
        )),
        (None, Festgelegt::Einzeln) => t(tr!(
            "an jeder Stelle einzeln festgelegt",
            "set separately in each place"
        ))
        .style(stil::text2)
        .into(),
        _ if z.keine_abkuerzung() => t(tr!("keine Abkürzung", "not an abbreviation"))
            .style(stil::text2)
            .into(),
        _ => t(z.bedeutung().unwrap_or_default()).into(),
    });
    if hat_zusatz(z) {
        let was = if offen {
            stellen_wort(
                tr!("KI schlägt an", "AI suggests something for"),
                ki_stellen(z),
                tr!("etwas vor", ""),
            )
        } else {
            abweichung(z)
        };
        heisst = heisst.push(t(was).size(13).style(stil::gedaempft));
    }
    if offen {
        heisst = heisst.push(bedeutungen(z).wrap().vertical_spacing(6));
    }
    let klein = |s: String| t(s).size(13).style(stil::gedaempft);
    let von = match z.festgelegt {
        Festgelegt::Offen => tr!("offen", "open"),
        Festgelegt::Mitgeliefert => tr!("mitgeliefert", "built in"),
        Festgelegt::Projekt | Festgelegt::Einzeln => tr!("von dir", "by you"),
    };
    let inhalt = container(spalten(
        halbfett(z.kurz.as_str(), 14).into(),
        heisst.into(),
        klein(art_name(z.art).into()).into(),
        t(z.anzahl().to_string()).into(),
        (!schmal).then(|| klein(von.into()).into()),
    ))
    .padding([10, 14])
    .width(Length::Fill)
    .style(move |_: &Theme| container::Style {
        background: gewaehlt.then(|| stil::BLAU_GRUND.into()),
        ..Default::default()
    });
    mouse_area(inhalt)
        .on_press(m(K::Waehlen(z.schluessel())))
        .interaction(mouse::Interaction::Pointer)
        .into()
}

fn stellen_wort(vor: &str, n: usize, nach: &str) -> String {
    let wort = if n == 1 {
        tr!("Stelle", "place")
    } else {
        tr!("Stellen", "places")
    };
    format!("{vor} {n} {wort} {nach}").trim().to_owned()
}

/// „1 Stelle anders: Johannes“
fn abweichung(z: &KurzZeile) -> String {
    let mut werte: Vec<&str> = z.stellen.iter().filter_map(|s| s.hier.as_deref()).collect();
    let n = werte.len();
    werte.sort_unstable();
    werte.dedup();
    let wort = if n == 1 {
        tr!("Stelle", "place")
    } else {
        tr!("Stellen", "places")
    };
    if werte.len() > 3 {
        trf!("{n} {wort} anders", "{n} {wort} different")
    } else {
        trf!(
            "{n} {wort} anders: {}",
            "{n} {wort} different: {}",
            werte.join(", ")
        )
    }
}

/// Knöpfe, mit denen die Bedeutung für alle Stellen festgelegt wird.
fn bedeutungen<'a>(z: &KurzZeile) -> Row<'a, Message> {
    let mut r = Row::new().spacing(6);
    if let Some(ki) = &z.ki {
        r = r.push(knopf(
            tr!("ja", "yes"),
            false,
            K::Festlegen(z.schluessel(), ki.wert.clone()),
        ));
        if z.ki_ueberall {
            r = r.push(knopf(tr!("nein", "no"), false, K::KiNein(z.schluessel())));
        }
    }
    for w in zur_wahl(z) {
        let an = z.bedeutung() == Some(w);
        r = r.push(
            button(halbfett(w.clone(), 13).wrapping(text::Wrapping::None))
                .padding([6, 12])
                .style(stil::knopf_an(an))
                .on_press(m(K::Festlegen(z.schluessel(), w.clone()))),
        );
    }
    let anderes = if zur_wahl(z).next().is_none() && z.ki.is_none() {
        tr!("eintragen …", "enter …")
    } else {
        tr!("anderes …", "something else …")
    };
    r = r.push(knopf(
        anderes,
        false,
        K::Eigenes(z.schluessel(), Eigenes::Alle),
    ));
    if mitgeliefert(z.art, &z.kurz).is_empty() {
        let an = z.keine_abkuerzung();
        r = r.push(
            button(
                halbfett(tr!("keine Abkürzung", "not an abbreviation"), 13)
                    .wrapping(text::Wrapping::None),
            )
            .padding([6, 12])
            .style(stil::knopf_an(an))
            .on_press(m(K::Festlegen(z.schluessel(), z.kurz.clone()))),
        );
    }
    r
}

// ---------- Rechts ----------

fn feld<'a>(platzhalter: &str, wert: &str, n: fn(String) -> K, fertig: K) -> Element<'a, Message> {
    text_input(platzhalter, wert)
        .size(14)
        .padding([8, 10])
        .style(stil::feld)
        .on_input(move |s| m(n(s)))
        .on_submit(m(fertig))
        .into()
}

fn rechts_ansicht<'a>(tab: &'a ProjektTab, a: &'a Aufbereiten) -> Element<'a, Message> {
    if let Some(n) = &a.kurz.neu {
        let arten = a.ablage.as_ref().map(|x| &x.arten);
        let gebaeude = arten.is_some_and(|x| x.kennt(Feldbedeutung::Gebaeude));
        return neu_ansicht(n, mit_eintraegen(tab), gebaeude);
    }
    let Some(z) = a.kurz.auswahl() else {
        return container(
            t(tr!(
                "Wähle links eine Abkürzung.",
                "Choose an abbreviation on the left."
            ))
            .style(stil::text2),
        )
        .center(Length::Fill)
        .into();
    };
    let titel = match z.bedeutung() {
        Some(_) if z.keine_abkuerzung() => trf!(
            "„{}“ ist keine Abkürzung",
            "“{}” is not an abbreviation",
            z.kurz
        ),
        Some(b) => trf!("„{}“ heißt {b}", "“{}” means {b}", z.kurz),
        None => trf!("Was heißt „{}“?", "What does “{}” mean?", z.kurz),
    };
    let mut kopf = Row::new()
        .spacing(10)
        .align_y(Alignment::Center)
        .push(halbfett(titel, 16).width(Length::Fill));
    if z.festgelegt == Festgelegt::Projekt {
        kopf = kopf.push(knopf(tr!("Löschen", "Delete"), false, K::Loeschen));
    }
    let mut c = Column::new().spacing(12).push(kopf);
    if let Some(ki) = &z.ki {
        c = c.push(ki_kasten(&ki.wert, &ki.grund, ki.gilt));
    }
    c = c.push(bedeutungen(z).wrap().vertical_spacing(6));
    if let Some(e) = &a.kurz.eigenes {
        c = c.push(eigenes_feld(a, z, e));
    }
    let (n, anders) = (z.anzahl(), z.abweichend());
    let gilt = match (n, z.bedeutung()) {
        (0, _) => tr!(
            "Steht noch nirgends. Gilt, sobald sie vorkommt.",
            "Not found anywhere yet. Applies as soon as it occurs."
        )
        .to_owned(),
        (_, None) => trf!(
            "{} und für alles, was später dazukommt.",
            "{} and to everything added later.",
            if n == 1 {
                tr!("Gilt für diese Stelle", "Applies to this place").to_owned()
            } else {
                trf!("Gilt für alle {n} Stellen", "Applies to all {n} places")
            }
        ),
        _ if anders > 0 => trf!(
            "Gilt an {} von {n} Stellen und für alles, was später dazukommt.",
            "Applies to {} of {n} places and to everything added later.",
            n - anders
        ),
        _ => trf!(
            "{} und für alles, was später dazukommt.",
            "{} and to everything added later.",
            stellen_wort(tr!("Gilt an", "Applies to"), n, "")
        ),
    };
    c = c.push(t(gilt).size(13).style(stil::text2));
    let punkt = if z.kurz.ends_with('.') { "" } else { "." };
    let fuss = if z.bedeutung().is_some() {
        tr!("Ändert sich die Bedeutung, bleiben Stellen, die du einzeln festgelegt hast. Die Abschrift bleibt immer, wie sie ist.", "If the meaning changes, places you have set separately stay. The transcription always stays as it is.").to_owned()
    } else {
        trf!(
            "Die Abschrift bleibt, wie sie ist: Dort steht weiter „{}“{punkt}",
            "The transcription stays as it is: it still says “{}”{punkt}",
            z.kurz
        )
    };
    let fuss = move || t(fuss.clone()).size(13).style(stil::gedaempft);
    if n == 0 {
        return c.push(fuss()).into();
    }
    // Die Liste ist so hoch wie ihr Inhalt, höchstens so hoch, dass der Satz darunter passt.
    c.push(halbfett(tr!("Wo es steht", "Where it appears"), 14))
        .push(responsive(move |platz| {
            let hoehe = (n as f32 * STELLE_HOEHE + 2.0).min(platz.height - FUSS);
            column![
                container(stellen_liste(tab, a, z)).height(hoehe.max(STELLE_HOEHE)),
                fuss()
            ]
            .spacing(12)
            .into()
        }))
        .into()
}

fn wo(tab: &ProjektTab, o: &KurzOrt) -> (String, Option<i64>, Option<[f64; 2]>) {
    let s = &o.stelle;
    let (zeile, lage) = zeile_im_foto(tab, &s.eintrag.rel, &s.zeilen, Some(s));
    let seite = seite_name(&s.eintrag.rel);
    let wo = match zeile {
        Some(n) => trf!("{seite}, Zeile {n}", "{seite}, line {n}"),
        None => seite.to_owned(),
    };
    (wo, zeile, lage)
}

fn eigenes_feld<'a>(a: &'a Aufbereiten, z: &'a KurzZeile, e: &Eigenes) -> Element<'a, Message> {
    let (frage, primaer) = match e {
        Eigenes::Alle => (
            tr!("An allen Stellen heißt es:", "In all places it means:").to_owned(),
            tr!("Übernehmen", "Take over"),
        ),
        Eigenes::Stelle(ort) => {
            let titel = z.stellen.iter().find(|s| s.person == *ort).map(|s| {
                trf!(
                    "Nur hier, {} · {} („{}“):",
                    "Only here, {} · {} (“{}”):",
                    seite_name(&s.stelle.eintrag.rel),
                    s.stelle.titel,
                    s.stelle.geschrieben
                )
            });
            (
                titel.unwrap_or_default(),
                tr!("Nur hier übernehmen", "Take over only here"),
            )
        }
    };
    let bereit = !a.kurz.eingabe.trim().is_empty();
    column![
        t(frage).size(13).style(stil::text2),
        feld(
            tr!("Was ist gemeint?", "What is meant?"),
            &a.kurz.eingabe,
            K::Eingabe,
            K::EingabeFertig
        ),
        knopf_text(primaer, true, bereit.then_some(N::Kurz(K::EingabeFertig))),
    ]
    .spacing(7)
    .into()
}

/// Was an einer Stelle gilt.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Wie {
    Oben,
    Hier(String),
    Ki(String),
    Eigenes,
    /// Nur hier festgelegt.
    Jetzt(String),
}

impl std::fmt::Display for Wie {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Wie::Oben => f.write_str(tr!("wie oben", "as above")),
            Wie::Hier(w) => f.write_str(w),
            Wie::Ki(w) => f.write_str(&trf!("{w} (KI schlägt vor)", "{w} (AI suggests)")),
            Wie::Eigenes => f.write_str(tr!("anderes …", "something else …")),
            Wie::Jetzt(w) => f.write_str(&trf!("hier: {w}", "here: {w}")),
        }
    }
}

fn wahl<'a>(a: &Aufbereiten, z: &KurzZeile, o: &KurzOrt) -> Element<'a, Message> {
    let mut wahlen = vec![Wie::Oben];
    wahlen.extend(o.hier.clone().map(Wie::Jetzt));
    if let Some(ki) = &o.ki {
        wahlen.push(Wie::Ki(ki.wert.clone()));
    }
    if let Some(ablage) = &a.ablage {
        for w in &z.moeglich {
            let voll = an_der_stelle(z, o, w, ablage);
            let schon = |w: &String| *w == voll;
            if !o.ki.iter().map(|k| &k.wert).chain(&o.hier).any(schon) {
                wahlen.push(Wie::Hier(voll));
            }
        }
    }
    wahlen.push(Wie::Eigenes);
    let jetzt = o.hier.clone().map_or(Wie::Oben, Wie::Jetzt);
    let (ort, s) = (o.person.clone(), z.schluessel());
    pick_list(wahlen, Some(jetzt), move |w| {
        m(match w {
            Wie::Oben => K::Stelle(ort.clone(), None),
            Wie::Hier(w) | Wie::Ki(w) | Wie::Jetzt(w) => K::Stelle(ort.clone(), Some(w)),
            Wie::Eigenes => K::Eigenes(s.clone(), Eigenes::Stelle(ort.clone())),
        })
    })
    .text_size(13)
    .padding([3, 9])
    .style(stil::auswahl)
    .into()
}

fn stellen_liste<'a>(
    tab: &'a ProjektTab,
    a: &'a Aufbereiten,
    z: &'a KurzZeile,
) -> Element<'a, Message> {
    let n = z.anzahl();
    let (von, bis) = a.stellen_fenster(n);
    let eintraege = z.stellen.len();
    let mut liste = Column::new().push(space().height(von as f32 * STELLE_HOEHE));
    for o in &z.stellen[von.min(eintraege)..bis.min(eintraege)] {
        let (wo, zeile, lage) = wo(tab, o);
        let rel = &o.stelle.eintrag.rel;
        let anders = o.hier.is_some();
        let inhalt = column![
            row![
                mouse_area(
                    t(format!("{wo} · {}", o.stelle.titel))
                        .size(13)
                        .wrapping(text::Wrapping::None)
                )
                .on_press(senden(N::SeiteOeffnen(o.stelle.eintrag.clone())))
                .interaction(mouse::Interaction::Pointer),
                space().width(Length::Fill),
                wahl(a, z, o),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
            stelle_zeigen(tab, a, rel, zeile, lage, false),
        ]
        .spacing(7);
        liste = liste.push(column![
            container(inhalt)
                .padding([7, 10])
                .height(STELLE_HOEHE - 1.0)
                .width(Length::Fill)
                .clip(true)
                .style(move |_: &Theme| container::Style {
                    background: anders.then(|| stil::MARKIERT.into()),
                    ..Default::default()
                }),
            linie(),
        ]);
    }
    for o in &z.zeilen[von.max(eintraege) - eintraege..bis.max(eintraege) - eintraege] {
        let (_, lage) = zeile_im_foto(tab, &o.rel, &[o.zeile], None);
        let wo = trf!("{}, Zeile {}", "{}, line {}", seite_name(&o.rel), o.zeile);
        let inhalt = column![
            mouse_area(
                container(
                    t(format!("{wo} · {}", o.text))
                        .size(13)
                        .wrapping(text::Wrapping::None)
                )
                .height(24)
                .align_y(Alignment::Center)
                .clip(true)
                .width(Length::Fill)
            )
            .on_press(senden(N::ZeileOeffnen(o.rel.clone(), o.zeile)))
            .interaction(mouse::Interaction::Pointer),
            stelle_zeigen(tab, a, &o.rel, Some(o.zeile), lage, false),
        ]
        .spacing(7);
        liste = liste.push(column![
            container(inhalt)
                .padding([7, 10])
                .height(STELLE_HOEHE - 1.0)
                .width(Length::Fill)
                .clip(true),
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
    let mut c = Column::new().push(container(rollen).height(Length::Fill));
    let weitere = a.weitere_stellen(n);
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
    container(c)
        .padding(1)
        .height(Length::Fill)
        .style(stil::karte)
        .into()
}

fn mit_eintraegen(tab: &ProjektTab) -> bool {
    let zusaetze = tab.projekt.zusaetze_ein();
    zusaetze.ein.contains(&ZusatzId::Eintraege)
}

/// `eintraege`: Im Projekt gibt es welche. `gebaeude`: Die Eintragsarten kennen ein Feld dafür.
fn neu_ansicht(n: &Neu, eintraege: bool, gebaeude: bool) -> Element<'_, Message> {
    let mut arten = Row::new().spacing(6);
    let gibt_es = |a: &KurzArt| gebaeude || *a != KurzArt::Gebaeude;
    for art in KurzArt::ALLE.into_iter().rev().filter(gibt_es) {
        arten = arten.push(
            button(halbfett(art_name(art), 13))
                .padding([6, 12])
                .style(stil::knopf_an(n.art == art))
                .on_press(m(K::NeuArt(art))),
        );
    }
    let kurz = n.kurz.trim();
    let hinweis = match (n.stellen, n.mit_punkt, kurz) {
        (_, _, "") => tr!(
            "Schreib sie so, wie sie in der Abschrift steht, mit Punkt.",
            "Write it as it appears in the transcription, with the full stop."
        )
        .to_owned(),
        (0, 0, _) => trf!(
            "„{kurz}“ steht noch nirgends. Es gilt, sobald sie vorkommt.",
            "“{kurz}” is not found anywhere yet. It applies as soon as it occurs."
        ),
        (0, p, _) => {
            stellen_wort(
                &trf!(
                    "Meinst du „{kurz}.“? Das steht an",
                    "Do you mean “{kurz}.”? That appears in"
                ),
                p,
                "",
            ) + "."
        }
        (s, _, _) => stellen_wort(&trf!("„{kurz}“ steht an", "“{kurz}” appears in"), s, "") + ".",
    };
    let mut c = column![
        halbfett(tr!("Neue Abkürzung", "New abbreviation"), 16),
        t(tr!("Abkürzung", "Abbreviation"))
            .size(13)
            .style(stil::text2),
        feld(tr!("Häck.", "Häck."), &n.kurz, K::NeuKurz, K::NeuFertig),
        t(tr!("heißt", "means")).size(13).style(stil::text2),
        feld(
            tr!("Häcker", "Häcker"),
            &n.heisst,
            K::NeuHeisst,
            K::NeuFertig
        ),
    ]
    .spacing(8);
    if eintraege {
        c = c
            .push(t(tr!("gilt bei", "applies to")).size(13).style(stil::text2))
            .push(arten.wrap().vertical_spacing(6));
    }
    c = c.push(t(hinweis).size(13).style(stil::text2));
    let vorgabe = mitgeliefert(n.art, kurz);
    if !vorgabe.is_empty() {
        let satz = trf!(
            "Mitgeliefert ist: {}.",
            "Built in: {}.",
            vorgabe.join(tr!(" oder ", " or "))
        );
        c = c.push(t(satz).size(13).style(stil::text2));
    }
    let bereit = !kurz.is_empty() && !n.heisst.trim().is_empty();
    c.push(space().height(4))
        .push(
            row![
                knopf_text(
                    tr!("Festlegen", "Set"),
                    true,
                    bereit.then_some(N::Kurz(K::NeuFertig))
                ),
                knopf(tr!("Abbrechen", "Cancel"), false, K::NeuAbbrechen),
            ]
            .spacing(8),
        )
        .into()
}
