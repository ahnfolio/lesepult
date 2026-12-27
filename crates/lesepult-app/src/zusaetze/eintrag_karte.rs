//! Ein Eintrag im Reiter „Einträge“ (Bild 3 in `docs/superpowers/bilder/eintragsarten`): kurz zum
//! Lesen, ein Klick öffnet die Felder einer Person oder die Angaben zum Eintrag. Leere Felder
//! stehen als „+ Beruf“ darunter.

use std::borrow::Cow;

use gestalt::{halbfett, hinweis, linie, stil, t};
use iced::widget::{Column, Id, Row, button, container, pick_list, row, space, text_input};
use iced::{Alignment, Element, Length, Theme};
use lesepult_kern::eintragsarten::{
    Art, Arten, FEST_EINTRAG, FEST_PERSON, Wo, etwas_von_ki, ist_von_ki, listenzeilen, wert,
};
use serde_json::{Map, Value};

use super::eintraege::{Eintraege, Nachricht as N, Ort, als_text, nachricht, zeilen_text};
use crate::app::Message;
use crate::aufbereiten::anzeige;
use crate::aufbereiten::fragen::datum_lang;
use crate::eintragsarten::ArtenNachricht;
use crate::pruefen::OffeneSeite;

type Objekt = Map<String, Value>;

/// Das Eingabefeld, das nach „+ Beruf“ den Fokus bekommt.
pub(super) fn feld_id(schluessel: &str) -> Id {
    Id::from(format!("eintrag-{schluessel}"))
}

/// Ein Feld mit seinem Wert.
struct Angabe {
    schluessel: String,
    name: String,
    wert: String,
    /// Gehört nicht zur Art, ist aber ausgefüllt.
    fremd: bool,
    /// Von der KI ausgefüllt und noch nicht bestätigt.
    von_ki: bool,
}

/// Die Felder der Art an dieser Stelle, danach alles andere, was ausgefüllt ist.
fn angaben(arten: &Arten, art: &Art, wo: &Wo, o: &Objekt) -> Vec<Angabe> {
    let text = |k: &str| als_text(wert(o, k));
    let mut aus = Vec::new();
    if *wo == Wo::Person {
        for (k, name) in [
            ("vorname", tr!("Vorname", "First name")),
            ("name", tr!("Name", "Last name")),
        ] {
            aus.push(Angabe {
                schluessel: k.into(),
                name: name.into(),
                wert: als_text(o.get(k)),
                fremd: false,
                von_ki: ist_von_ki(o, k),
            });
        }
    }
    aus.extend(art.felder_an(wo).map(|f| Angabe {
        schluessel: f.schluessel.clone(),
        name: anzeige::feld(&f.name).into(),
        wert: text(&f.schluessel),
        fremd: false,
        von_ki: ist_von_ki(o, &f.schluessel),
    }));
    let fest: &[&str] = match wo {
        Wo::Eintrag => &FEST_EINTRAG,
        Wo::Person => &FEST_PERSON,
        Wo::Liste(_) => &[],
    };
    let eigene = o.get("werte").and_then(Value::as_object);
    let eigene = eigene.into_iter().flatten().map(|(k, _)| k.as_str());
    for k in fest.iter().copied().chain(eigene) {
        let wert = text(k);
        if !wert.is_empty() && !aus.iter().any(|a| a.schluessel == k) {
            aus.push(Angabe {
                schluessel: k.into(),
                name: anzeige::feld(arten.feldname(k)).into(),
                wert,
                fremd: true,
                von_ki: ist_von_ki(o, k),
            });
        }
    }
    if *wo == Wo::Eintrag {
        aus.push(Angabe {
            schluessel: "bemerkung".into(),
            name: tr!("Bemerkung", "Remark").into(),
            wert: als_text(o.get("bemerkung")),
            fremd: false,
            von_ki: ist_von_ki(o, "bemerkung"),
        });
    }
    aus
}

/// So steht eine Angabe in der Kurzfassung.
fn kurz(a: &Angabe) -> String {
    match a.schluessel.as_str() {
        "datum" => datum_lang(&a.wert),
        "beruf" | "stand" | "bezeichnung" => a.wert.clone(),
        "herkunft" => trf!("aus {}", "from {}", a.wert),
        "geboren" => trf!("geb. {}", "b. {}", a.wert),
        _ => format!("{} {}", a.name, a.wert),
    }
}

fn aufzaehlung<'a>(angaben: impl Iterator<Item = &'a Angabe>) -> String {
    let teile: Vec<String> = angaben.filter(|a| !a.wert.is_empty()).map(kurz).collect();
    teile.join(" · ")
}

/// „Gehört zu den Zeilen 1 bis 4“
pub(super) fn zeilen_satz(v: Option<&Value>) -> String {
    let zahlen: Option<Vec<i64>> = v
        .and_then(Value::as_array)
        .and_then(|l| l.iter().map(Value::as_i64).collect());
    match zahlen.as_deref() {
        None | Some([]) => {
            let t = zeilen_text(v);
            if t.is_empty() {
                tr!("Gehört noch zu keiner Zeile", "Not linked to any line yet").into()
            } else {
                trf!("Gehört zu den Zeilen {t}", "Belongs to lines {t}")
            }
        }
        Some([n]) => trf!("Gehört zu Zeile {n}", "Belongs to line {n}"),
        Some(l @ [von, .., bis]) if l.len() > 2 && l.windows(2).all(|p| p[1] == p[0] + 1) => {
            trf!(
                "Gehört zu den Zeilen {von} bis {bis}",
                "Belongs to lines {von} to {bis}"
            )
        }
        Some(_) => {
            let t = zeilen_text(v);
            trf!("Gehört zu den Zeilen {t}", "Belongs to lines {t}")
        }
    }
}

// ---------- Bausteine ----------

fn klein<'a>(zeichen: &'static str, tipp: &'static str, n: N) -> Element<'a, Message> {
    hinweis(
        button(t(zeichen))
            .padding([1, 7])
            .style(stil::flach)
            .on_press(nachricht(n)),
        tipp,
    )
}

fn plus<'a>(name: &str, n: N) -> Element<'a, Message> {
    button(t(format!("+ {name}")).size(12))
        .padding([2, 9])
        .style(stil::chip(false))
        .on_press(nachricht(n))
        .into()
}

/// „KI“ an einer Angabe, die noch niemand bestätigt hat.
fn ki_marke<'a>() -> Element<'a, Message> {
    hinweis(
        container(t("KI").size(11).color(stil::BLAU))
            .padding([1, 6])
            .style(|_: &Theme| container::Style {
                border: stil::rand(stil::BLAU, 1.0, 7.0),
                ..Default::default()
            }),
        tr!(
            "Von der KI ausgefüllt, noch nicht bestätigt",
            "Filled in by the AI, not confirmed yet"
        ),
    )
}

/// Kurzfassung als Knopf über die ganze Breite.
fn lesezeile<'a>(inhalt: impl Into<Element<'a, Message>>, n: N) -> Element<'a, Message> {
    button(inhalt)
        .padding([7, 8])
        .width(Length::Fill)
        .style(stil::flach)
        .on_press(nachricht(n))
        .into()
}

fn geoeffnet<'a>(inhalt: Column<'a, Message>) -> Element<'a, Message> {
    container(inhalt.spacing(7))
        .padding([9, 10])
        .width(Length::Fill)
        .style(|_: &Theme| container::Style {
            background: Some(stil::BLAU_GRUND.into()),
            border: stil::rand(stil::BALKEN, 1.0, 9.0),
            ..Default::default()
        })
        .into()
}

fn eingabe<'a>(
    platzhalter: &str,
    wert: &str,
    n: impl Fn(String) -> N + 'a,
) -> text_input::TextInput<'a, Message> {
    text_input(platzhalter, wert)
        .size(14)
        .padding([5, 8])
        .style(stil::feld)
        .on_input(move |x| nachricht(n(x)))
}

/// Auswahlliste mit einem festen Wort je Wahl.
#[derive(Debug, Clone)]
struct Wahl(String, Message);

/// Gleich ist, was gleich heißt.
impl PartialEq for Wahl {
    fn eq(&self, w: &Wahl) -> bool {
        self.0 == w.0
    }
}

impl std::fmt::Display for Wahl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

fn auswahl<'a>(alle: Vec<Wahl>, jetzt: String, groesse: u32) -> Element<'a, Message> {
    // Auch was nicht (mehr) zur Wahl steht, wird gezeigt; auslösen lässt es sich nicht.
    let gewaehlt = (!jetzt.is_empty()).then_some(Wahl(jetzt, Message::MeldungSchliessen));
    pick_list(alle, gewaehlt, |w| w.1)
        .placeholder(tr!("wählen …", "choose …"))
        .text_size(groesse)
        .font(stil::SANS_HALBFETT)
        .padding([4, 8])
        .style(stil::auswahl)
        .into()
}

impl Eintraege {
    /// Felder zum Ausfüllen und die leeren als „+ Beruf“.
    fn felder<'a>(&self, e: usize, ort: &Ort, alle: Vec<Angabe>) -> Column<'a, Message> {
        let mut c = Column::new().spacing(7);
        let mut leer = Row::new().spacing(5);
        let (mut gibt_leere, mut fremd) = (false, false);
        for a in alle {
            let n = {
                let (ort, k) = (ort.clone(), a.schluessel.clone());
                move |x| N::Wert(e, ort.clone(), k.clone(), x)
            };
            let immer = matches!(a.schluessel.as_str(), "vorname" | "name");
            if a.wert.is_empty() && !immer && !self.felder_an.contains(&a.schluessel) {
                gibt_leere = true;
                leer = leer.push(plus(&a.name, N::Zeigen(e, ort.clone(), a.schluessel)));
                continue;
            }
            if a.fremd && !fremd {
                fremd = true;
                c = c.push(
                    t(tr!("Weitere Angaben", "Further details"))
                        .size(12)
                        .style(stil::gedaempft),
                );
            }
            let platzhalter = if a.schluessel == "datum" {
                tr!("JJJJ-MM-TT", "YYYY-MM-DD")
            } else {
                ""
            };
            c = c.push(
                row![
                    t(a.name).size(13).style(stil::text2).width(86),
                    eingabe(platzhalter, &a.wert, n).id(feld_id(&a.schluessel)),
                ]
                .push(a.von_ki.then(ki_marke))
                .spacing(8)
                .align_y(Alignment::Center),
            );
        }
        if gibt_leere {
            c = c.push(leer.wrap().vertical_spacing(5));
        }
        c
    }

    fn person<'a>(
        &self,
        arten: &Arten,
        art: &Art,
        e: usize,
        p: usize,
        personen: &[Value],
        offen: bool,
    ) -> Option<Element<'a, Message>> {
        let o = personen.get(p)?.as_object()?;
        let alle = angaben(arten, art, &Wo::Person, o);
        let rolle = als_text(o.get("rolle"));
        let rollenname = art
            .rolle(&rolle)
            .map_or(rolle.as_str(), |r| r.name.as_str());
        let rollenname = anzeige::rolle(rollenname);
        let davor = p.checked_sub(1).and_then(|v| personen.get(v));
        let folge = als_text(o.get("folge"));
        let folge = if davor.is_some() { folge.as_str() } else { "" };
        if !offen {
            let name: Vec<&str> = (alle.iter())
                .filter(|a| matches!(a.schluessel.as_str(), "vorname" | "name"))
                .map(|a| a.wert.as_str())
                .filter(|w| !w.is_empty())
                .collect();
            let name = if name.is_empty() {
                t(tr!("ohne Namen", "no name"))
                    .size(14)
                    .style(stil::gedaempft)
            } else {
                halbfett(name.join(" "), 14)
            };
            let mehr = aufzaehlung(alle.iter().skip(2));
            let name = Row::new()
                .spacing(6)
                .align_y(Alignment::Center)
                .push(name)
                .push(o.contains_key("von_ki").then(ki_marke));
            let mut rechts = Column::new().spacing(1).push(name);
            if !mehr.is_empty() {
                rechts = rechts.push(t(mehr).size(13).style(stil::gedaempft));
            }
            let links = match folge {
                "danach" => trf!("danach {rollenname}", "then {rollenname}"),
                "gemeinsam" => trf!("mit {rollenname}", "with {rollenname}"),
                _ => rollenname.to_owned(),
            };
            let zeile = row![
                t(links).size(13).style(stil::gedaempft).width(82),
                rechts.width(Length::Fill)
            ]
            .spacing(8);
            return Some(lesezeile(zeile, N::Oeffnen(e, Some(p))));
        }

        // Rolle: die der Art, die jetzige und „Andere …“ zum Eintippen.
        let setzen = |k: &str| N::Wert(e, Ort::Person(p), "rolle".into(), k.into());
        let mut wahlen: Vec<Wahl> = (art.rollen.iter())
            .filter(|r| !r.ausgeblendet)
            .map(|r| {
                Wahl(
                    anzeige::rolle(&r.name).into(),
                    nachricht(setzen(&r.schluessel)),
                )
            })
            .collect();
        let rollenfeld: Element<'a, Message> = if wahlen.is_empty() || self.rolle_frei {
            eingabe(tr!("Rolle", "Role"), &rolle, move |x| {
                N::Wert(e, Ort::Person(p), "rolle".into(), x)
            })
            .id(feld_id("rolle"))
            .width(160)
            .into()
        } else {
            wahlen.push(Wahl(
                tr!("Andere …", "Other …").into(),
                nachricht(N::RolleFrei(e, p)),
            ));
            auswahl(wahlen, rollenname.to_owned(), 14)
        };
        let mut kopf = Row::new()
            .spacing(2)
            .align_y(Alignment::Center)
            .push(rollenfeld)
            .push(space::horizontal());
        if davor.is_some() {
            kopf = kopf.push(klein(
                "↑",
                tr!("Eine Stelle nach vorn", "Move up"),
                N::PersonHoch(e, p),
            ));
        }
        kopf = kopf
            .push(klein(
                "×",
                tr!("Person entfernen", "Remove person"),
                N::PersonWeg(e, p),
            ))
            .push(klein("✓", tr!("Fertig", "Done"), N::Oeffnen(e, Some(p))));
        let mut c = Column::new().push(kopf);
        // Nur wo es etwas bedeuten kann: zwei in derselben Rolle, etwa zwei Besitzer.
        let gleiche = davor
            .and_then(|d| d.get("rolle"))
            .is_some_and(|r| !rolle.is_empty() && *r == rolle);
        if gleiche || !folge.is_empty() {
            let f = |k: &str| nachricht(N::Wert(e, Ort::Person(p), "folge".into(), k.into()));
            let worte = [
                ("", tr!("eigenständig", "independent")),
                ("gemeinsam", tr!("gemeinsam", "jointly")),
                ("danach", tr!("danach", "afterwards")),
            ];
            let jetzt = worte.iter().find(|w| w.0 == folge).map_or(folge, |w| w.1);
            let wahlen = worte.iter().map(|(k, w)| Wahl((*w).into(), f(k))).collect();
            c = c.push(
                row![
                    t(tr!("Zur Person davor", "To the person before"))
                        .size(13)
                        .style(stil::text2),
                    auswahl(wahlen, jetzt.to_owned(), 13),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            );
        }
        Some(geoeffnet(c.push(self.felder(e, &Ort::Person(p), alle))))
    }

    /// Zeilen einer Liste, etwa Gebäude; drei Felder nebeneinander.
    fn liste<'a>(
        &self,
        arten: &Arten,
        art: &Art,
        e: usize,
        o: &Objekt,
        schluessel: &str,
        name: &str,
    ) -> Element<'a, Message> {
        let wo = Wo::Liste(schluessel.into());
        let mut c = Column::new().spacing(6).push(halbfett(name.to_owned(), 13));
        for (i, z) in listenzeilen(o, schluessel).enumerate() {
            let ort = Ort::Zeile(schluessel.into(), i);
            let alle = angaben(arten, art, &wo, z);
            // Drei Spalten mit einer Überschrift; bei mehr Feldern steht sie an jedem.
            let titel = i == 0 || alle.len() > 3;
            let mut felder = Column::new().spacing(4);
            for drei in alle.chunks(3) {
                let mut r = Row::new().spacing(6);
                for a in drei {
                    let (ort, k) = (ort.clone(), a.schluessel.clone());
                    r = r.push(
                        Column::new()
                            .spacing(2)
                            .width(Length::Fill)
                            .push(titel.then(|| t(a.name.clone()).size(12).style(stil::gedaempft)))
                            .push(eingabe("", &a.wert, move |x| {
                                N::Wert(e, ort.clone(), k.clone(), x)
                            })),
                    );
                }
                felder = felder.push(r);
            }
            c = c.push(
                row![
                    felder.width(Length::Fill),
                    klein(
                        "×",
                        tr!("Entfernen", "Remove"),
                        N::ListeWeg(e, schluessel.into(), i)
                    ),
                ]
                .align_y(Alignment::End),
            );
        }
        c.push(plus(name, N::ListeNeu(e, schluessel.into()))).into()
    }

    pub(super) fn karte<'a>(
        &'a self,
        arten: &'a Arten,
        o: &'a OffeneSeite,
        i: usize,
    ) -> Option<Element<'a, Message>> {
        let e = (o.seite.doc().get("eintraege")?.as_array()?.get(i)?).as_object()?;
        let schluessel = als_text(e.get("art"));
        let art: Cow<'_, Art> = arten.zum_ausfuellen(&schluessel);
        let offen = match &self.offen {
            Some((rel, j, was)) if *rel == o.rel && *j == i => Some(*was),
            _ => None,
        };

        // Kopf: Art und Löschen
        let mut wahlen: Vec<Wahl> = arten
            .sichtbare()
            .map(|a| {
                Wahl(
                    anzeige::art(&a.name).into(),
                    nachricht(N::Art(i, a.schluessel.clone())),
                )
            })
            .collect();
        wahlen.push(Wahl(
            tr!("Arten bearbeiten …", "Edit types …").into(),
            Message::Eintragsarten(ArtenNachricht::Oeffnen),
        ));
        let kopf = row![
            auswahl(wahlen, anzeige::art(arten.name(&schluessel)).to_owned(), 16),
            space::horizontal(),
            t(trf!("Nr. {}", "No. {}", als_text(e.get("nr"))))
                .size(12)
                .style(stil::gedaempft),
            button(t(tr!("Löschen", "Delete")).size(12))
                .padding([3, 8])
                .style(stil::flach)
                .on_press(nachricht(N::Loeschen(i))),
        ]
        .align_y(Alignment::Center);
        let mut c = Column::new().spacing(6).push(kopf);
        if (self.frage.as_ref()).is_some_and(|(rel, f)| *rel == o.rel && *f == i) {
            let nr = als_text(e.get("nr"));
            c = c.push(
                container(
                    row![
                        t(trf!("Eintrag {nr} löschen?", "Delete entry {nr}?"))
                            .size(13)
                            .width(Length::Fill),
                        button(t(tr!("Abbrechen", "Cancel")).size(12))
                            .padding([3, 8])
                            .style(stil::knopf)
                            .on_press(nachricht(N::Loeschen(i))),
                        button(t(tr!("Ja, löschen", "Yes, delete")).size(12))
                            .padding([3, 8])
                            .style(stil::knopf_primaer)
                            .on_press(nachricht(N::LoeschenBestaetigt(i))),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .padding([6, 8])
                .width(Length::Fill)
                .style(stil::hinweis_band),
            );
        }

        if etwas_von_ki(e) {
            c = c.push(
                container(
                    row![
                        t(tr!(
                            "Von der KI ausgefüllt. Stimmt alles?",
                            "Filled in by the AI. Is it all correct?"
                        ))
                        .size(13)
                        .width(Length::Fill),
                        button(t(tr!("Bestätigen", "Confirm")).size(12))
                            .padding([3, 8])
                            .style(stil::knopf)
                            .on_press(nachricht(N::Bestaetigen(i))),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .padding([6, 8])
                .width(Length::Fill)
                .style(stil::hinweis_band),
            );
        }

        // Angaben zum Eintrag
        let alle = angaben(arten, &art, &Wo::Eintrag, e);
        if offen == Some(None) {
            let zeilen = self.zeilen_eingabe(&o.rel, i, e.get("zeilen"));
            let feld = row![
                t(tr!("Zeilen", "Lines")).size(13).style(stil::text2),
                gestalt::info(super::eintraege::ZEILEN_TIPP.t()),
                space().width(12),
                eingabe("3, 4", &zeilen, move |x| {
                    N::Wert(i, Ort::Eintrag, "zeilen".into(), x)
                }),
            ]
            .spacing(4)
            .align_y(Alignment::Center);
            let fertig = row![
                halbfett(tr!("Zum Eintrag", "About the entry"), 13),
                space::horizontal(),
                klein("✓", tr!("Fertig", "Done"), N::Oeffnen(i, None)),
            ]
            .align_y(Alignment::Center);
            c = c.push(geoeffnet(
                Column::new()
                    .push(fertig)
                    .push(self.felder(i, &Ort::Eintrag, alle))
                    .push(feld),
            ));
        } else {
            let satz = aufzaehlung(alle.iter());
            let mut angaben = Column::new().spacing(3);
            angaben = if satz.is_empty() {
                angaben.push(
                    t(tr!("Datum, Haus … eintragen", "Add date, house …"))
                        .size(14)
                        .style(stil::gedaempft),
                )
            } else {
                angaben.push(t(satz).size(14))
            };
            angaben = angaben.push(
                t(zeilen_satz(e.get("zeilen")))
                    .size(12)
                    .style(stil::gedaempft),
            );
            c = c.push(lesezeile(angaben, N::Oeffnen(i, None)));
        }
        c = c.push(linie());

        // Personen
        let personen = e
            .get("personen")
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice);
        for p in 0..personen.len() {
            let hier = offen == Some(Some(p));
            c = c.push(self.person(arten, &art, i, p, personen, hier));
        }
        c = c.push(plus(tr!("Person", "Person"), N::PersonNeu(i)));

        // Listen der Art, danach andere, in denen etwas steht.
        let mut listen: Vec<(&str, &str)> = (art.listen.iter())
            .filter(|l| !l.ausgeblendet)
            .map(|l| (l.schluessel.as_str(), anzeige::feld(&l.name)))
            .collect();
        for (k, _) in (e.get("listen").and_then(Value::as_object).into_iter()).flatten() {
            if !listen.iter().any(|l| l.0 == k) && listenzeilen(e, k).next().is_some() {
                listen.push((k, anzeige::feld(arten.feldname(k))));
            }
        }
        for (k, name) in listen {
            c = c.push(linie()).push(self.liste(arten, &art, i, e, k, name));
        }
        Some(
            container(c)
                .padding([8, 10])
                .width(Length::Fill)
                .style(stil::karte)
                .into(),
        )
    }
}
