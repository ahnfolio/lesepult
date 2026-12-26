//! Oberfläche von „Abkürzungen“: links die Liste, rechts was die gewählte heißt und wo sie steht.

use iced::widget::{
    Column, Row, button, column, container, mouse_area, pick_list, responsive, row, scrollable,
    space, text, text_input,
};
use iced::{Alignment, Element, Length, Padding, Theme, mouse};

use gestalt::{halbfett, linie, stil, t};
use lesepult_kern::aufbereiten::abkuerzungen::Festgelegt;
use lesepult_kern::aufbereiten::regelwerk::{KurzArt, mitgeliefert};

use super::abkuerzungen::{
    Eigenes, Filter, KurzNachricht as K, KurzOrt, KurzZeile, Neu, an_der_stelle,
};
use super::liste::{
    STELLE_HOEHE, ausschnitt, gelb, ki_kasten, ki_marke, knopf_text, leer, reiter, seite_name,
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
        [vorn @ .., letzt] => format!("{} oder {letzt}", vorn.join(", ")),
    }
}

fn art_name(a: KurzArt) -> &'static str {
    match a {
        KurzArt::Vorname => "Vorname",
        KurzArt::Beruf => "Beruf",
    }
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
    let neu = knopf("+ Abkürzung", false, K::Neu);
    let mut filter = Row::new().spacing(6).align_y(Alignment::Center);
    for f in Filter::ALLE {
        let name = match f {
            Filter::Alle => "Alle",
            Filter::Offen => "Offen",
            Filter::VonDir => "Von dir",
            Filter::Mitgeliefert => "Mitgeliefert",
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
        kopf = kopf.push(reiter(a)).push(neu).push(filter.wrap());
    } else {
        kopf = kopf
            .push(row![reiter(a), space().width(Length::Fill), neu].align_y(Alignment::Center))
            .push(
                row![
                    filter,
                    space().width(Length::Fill),
                    t("gilt für das ganze Projekt")
                        .size(13)
                        .style(stil::gedaempft)
                ]
                .align_y(Alignment::Center),
            );
    }

    let zeilen: Vec<&KurzZeile> = a.kurz.gezeigt().collect();
    if zeilen.is_empty() {
        let inhalt = match a.kurz.filter {
            Filter::Alle => leer(
                "Hier gibt es noch keine Abkürzungen",
                Some("Sie erscheinen von selbst, sobald in einem Eintrag eine steht.".into()),
                None,
            ),
            Filter::Offen => leer("Alles festgelegt", None, None),
            _ => leer("Keine", None, None),
        };
        return column![kopf, inhalt].spacing(16).into();
    }
    let kopfwort = |s| halbfett(s, 13).color(stil::TEXT2);
    let titel = tabellenkopf(spalten(
        kopfwort("Abkürzung").into(),
        kopfwort("heißt").into(),
        kopfwort("steht bei").into(),
        kopfwort("Stellen").into(),
        (!schmal).then(|| kopfwort("festgelegt").into()),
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
        container(bei).width(70),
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
        (None, Festgelegt::Offen) if z.moeglich.is_empty() => gelb("unbekannt".into()),
        (None, Festgelegt::Offen) => gelb(format!("{}?", oder(&z.moeglich))),
        (None, Festgelegt::Einzeln) => t("an jeder Stelle einzeln festgelegt")
            .style(stil::text2)
            .into(),
        _ => t(z.bedeutung().unwrap_or_default()).into(),
    });
    if hat_zusatz(z) {
        let was = if offen {
            stellen_wort("KI schlägt an", ki_stellen(z), "etwas vor")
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
        Festgelegt::Offen => "offen",
        Festgelegt::Mitgeliefert => "mitgeliefert",
        Festgelegt::Projekt | Festgelegt::Einzeln => "von dir",
    };
    let inhalt = container(spalten(
        halbfett(z.kurz.as_str(), 14).into(),
        heisst.into(),
        klein(art_name(z.art).into()).into(),
        t(z.stellen.len().to_string()).into(),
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
    let wort = if n == 1 { "Stelle" } else { "Stellen" };
    format!("{vor} {n} {wort} {nach}").trim().to_owned()
}

/// „1 Stelle anders: Johannes“
fn abweichung(z: &KurzZeile) -> String {
    let mut werte: Vec<&str> = z.stellen.iter().filter_map(|s| s.hier.as_deref()).collect();
    let n = werte.len();
    werte.sort_unstable();
    werte.dedup();
    let wort = if n == 1 { "Stelle" } else { "Stellen" };
    if werte.len() > 3 {
        format!("{n} {wort} anders")
    } else {
        format!("{n} {wort} anders: {}", werte.join(", "))
    }
}

/// Knöpfe, mit denen die Bedeutung für alle Stellen festgelegt wird.
fn bedeutungen<'a>(z: &KurzZeile) -> Row<'a, Message> {
    let mut r = Row::new().spacing(6);
    if let Some(ki) = &z.ki {
        r = r.push(knopf(
            "ja",
            false,
            K::Festlegen(z.schluessel(), ki.wert.clone()),
        ));
    }
    for w in &z.moeglich {
        let an = z.bedeutung() == Some(w);
        r = r.push(
            button(halbfett(w.clone(), 13).wrapping(text::Wrapping::None))
                .padding([6, 12])
                .style(stil::knopf_an(an))
                .on_press(m(K::Festlegen(z.schluessel(), w.clone()))),
        );
    }
    let anderes = if z.moeglich.is_empty() && z.ki.is_none() {
        "eintragen …"
    } else {
        "anderes …"
    };
    r.push(knopf(
        anderes,
        false,
        K::Eigenes(z.schluessel(), Eigenes::Alle),
    ))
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
        return neu_ansicht(n);
    }
    let Some(z) = a.kurz.auswahl() else {
        return container(t("Wähle links eine Abkürzung.").style(stil::text2))
            .center(Length::Fill)
            .into();
    };
    let titel = match z.bedeutung() {
        Some(b) => format!("„{}“ heißt {b}", z.kurz),
        None => format!("Was heißt „{}“?", z.kurz),
    };
    let mut kopf = Row::new()
        .spacing(10)
        .align_y(Alignment::Center)
        .push(halbfett(titel, 16).width(Length::Fill));
    if z.festgelegt == Festgelegt::Projekt {
        kopf = kopf.push(knopf("Löschen", false, K::Loeschen));
    }
    let mut c = Column::new().spacing(12).push(kopf);
    if let Some(ki) = &z.ki {
        c = c.push(ki_kasten(&ki.wert, &ki.grund));
    }
    c = c.push(bedeutungen(z).wrap().vertical_spacing(6));
    if let Some(e) = &a.kurz.eigenes {
        c = c.push(eigenes_feld(a, z, e));
    }
    let (n, anders) = (z.stellen.len(), z.abweichend());
    let gilt = match (n, z.bedeutung()) {
        (0, _) => "Steht noch nirgends. Gilt, sobald sie vorkommt.".to_owned(),
        (_, None) => format!(
            "{} und für alles, was später dazukommt.",
            if n == 1 {
                "Gilt für diese Stelle".to_owned()
            } else {
                format!("Gilt für alle {n} Stellen")
            }
        ),
        _ if anders > 0 => format!(
            "Gilt an {} von {n} Stellen und für alles, was später dazukommt.",
            n - anders
        ),
        _ => format!(
            "{} und für alles, was später dazukommt.",
            stellen_wort("Gilt an", n, "")
        ),
    };
    c = c.push(t(gilt).size(13).style(stil::text2));
    let punkt = if z.kurz.ends_with('.') { "" } else { "." };
    let fuss = if z.bedeutung().is_some() {
        "Ändert sich die Bedeutung, bleiben Stellen, die du einzeln festgelegt hast. Die Abschrift bleibt immer, wie sie ist.".to_owned()
    } else {
        format!(
            "Die Abschrift bleibt, wie sie ist: Dort steht weiter „{}“{punkt}",
            z.kurz
        )
    };
    let fuss = move || t(fuss.clone()).size(13).style(stil::gedaempft);
    if n == 0 {
        return c.push(fuss()).into();
    }
    // Die Liste ist so hoch wie ihr Inhalt, höchstens so hoch, dass der Satz darunter passt.
    c.push(halbfett("Wo es steht", 14))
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

fn wo(tab: &ProjektTab, o: &KurzOrt) -> (String, Option<[f64; 2]>) {
    let s = &o.stelle;
    let (zeile, lage) = zeile_im_foto(tab, &s.eintrag.rel, &s.zeilen, Some(s));
    let seite = seite_name(&s.eintrag.rel);
    let wo = match zeile {
        Some(n) => format!("{seite}, Zeile {n}"),
        None => seite.to_owned(),
    };
    (wo, lage)
}

fn eigenes_feld<'a>(a: &'a Aufbereiten, z: &'a KurzZeile, e: &Eigenes) -> Element<'a, Message> {
    let (frage, primaer) = match e {
        Eigenes::Alle => ("An allen Stellen heißt es:".to_owned(), "Übernehmen"),
        Eigenes::Stelle(ort) => {
            let titel = z.stellen.iter().find(|s| s.person == *ort).map(|s| {
                format!(
                    "Nur hier, {} · {} („{}“):",
                    seite_name(&s.stelle.eintrag.rel),
                    s.stelle.titel,
                    s.stelle.geschrieben
                )
            });
            (titel.unwrap_or_default(), "Nur hier übernehmen")
        }
    };
    let bereit = !a.kurz.eingabe.trim().is_empty();
    column![
        t(frage).size(13).style(stil::text2),
        feld(
            "Was ist gemeint?",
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
            Wie::Oben => f.write_str("wie oben"),
            Wie::Hier(w) => f.write_str(w),
            Wie::Ki(w) => write!(f, "{w} (KI schlägt vor)"),
            Wie::Eigenes => f.write_str("anderes …"),
            Wie::Jetzt(w) => write!(f, "hier: {w}"),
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
    let n = z.stellen.len();
    let (von, bis) = a.stellen_fenster(n);
    let mut liste = Column::new().push(space().height(von as f32 * STELLE_HOEHE));
    for o in &z.stellen[von..bis] {
        let (wo, lage) = wo(tab, o);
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
            ausschnitt(a.bild(rel, lage, false), 70.0),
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
            container(t(format!("{weitere} weitere, nach unten blättern")).style(stil::text2))
                .padding([9, 12]),
        );
    }
    container(c)
        .padding(1)
        .height(Length::Fill)
        .style(stil::karte)
        .into()
}

fn neu_ansicht(n: &Neu) -> Element<'_, Message> {
    let mut arten = Row::new().spacing(6);
    for art in KurzArt::ALLE {
        arten = arten.push(
            button(halbfett(art_name(art), 13))
                .padding([6, 12])
                .style(stil::knopf_an(n.art == art))
                .on_press(m(K::NeuArt(art))),
        );
    }
    let kurz = n.kurz.trim();
    let hinweis = match (n.stellen, n.mit_punkt, kurz) {
        (_, _, "") => "Schreib sie so, wie sie in der Abschrift steht, mit Punkt.".to_owned(),
        (0, 0, _) => format!("„{kurz}“ steht noch nirgends. Es gilt, sobald sie vorkommt."),
        (0, p, _) => stellen_wort(&format!("Meinst du „{kurz}.“? Das steht an"), p, "") + ".",
        (s, _, _) => stellen_wort(&format!("„{kurz}“ steht an"), s, "") + ".",
    };
    let mut c = column![
        halbfett("Neue Abkürzung", 16),
        t("Abkürzung").size(13).style(stil::text2),
        feld("Häck.", &n.kurz, K::NeuKurz, K::NeuFertig),
        t("heißt").size(13).style(stil::text2),
        feld("Häcker", &n.heisst, K::NeuHeisst, K::NeuFertig),
        t("steht bei").size(13).style(stil::text2),
        arten,
        t(hinweis).size(13).style(stil::text2),
    ]
    .spacing(8);
    let vorgabe = mitgeliefert(n.art, kurz);
    if !vorgabe.is_empty() {
        let satz = format!("Mitgeliefert ist: {}.", vorgabe.join(" oder "));
        c = c.push(t(satz).size(13).style(stil::text2));
    }
    let bereit = !kurz.is_empty() && !n.heisst.trim().is_empty();
    c.push(space().height(4))
        .push(
            row![
                knopf_text("Festlegen", true, bereit.then_some(N::Kurz(K::NeuFertig))),
                knopf("Abbrechen", false, K::NeuAbbrechen),
            ]
            .spacing(8),
        )
        .into()
}
