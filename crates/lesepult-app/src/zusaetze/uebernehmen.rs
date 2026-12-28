//! „Übernehmen als“: markierten Text der Spiegelseite in ein Feld eines Eintrags kopieren. Die
//! Abschrift bleibt, wie sie ist.

use gestalt::{halbfett, stil, t};
use iced::widget::{Column, Row, button, column, container, row, scrollable, space, text};
use iced::{Element, Length};
use lesepult_kern::eintragsarten::{Arten, Form, Wo, listenzeilen, wert};
use lesepult_kern::schreibmarke::Auswahl;
use lesepult_kern::seite::Seite;
use serde_json::{Map, Value};

use super::eintraege::{
    Eintraege, Nachricht, Ort, Vorgabe, als_text, eintrag_neu, kleinste_zeile, liste_neu,
    nachricht, person_neu, wert_setzen,
};
use super::kontext::Kontext;
use crate::app::Message;
use crate::aufbereiten::anzeige;
use crate::aufbereiten::fragen::{datum_lang, datum_lesen};
use crate::spiegelseite::SpiegelNachricht;
use crate::spiegelseite::bearbeiten::kopiertext;

/// Vor- und Nachname zusammen: Das letzte Wort ist der Nachname.
pub const GANZER_NAME: &str = "vorname+name";

/// Welcher Teil eines Eintrags den Text bekommt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Teil {
    Eintrag,
    Person(usize),
    PersonNeu,
    /// Liste und Index ihrer Zeile.
    Zeile(String, usize),
    ZeileNeu(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ziel {
    /// `None`: ein neuer Eintrag.
    pub eintrag: Option<usize>,
    pub teil: Teil,
}

/// Ein Feld, das den Text bekommen kann.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zielfeld {
    pub schluessel: String,
    pub name: String,
    /// Was schon darin steht und ersetzt würde.
    pub jetzt: String,
    /// Die Ziffer, die es wählt.
    pub taste: Option<u8>,
}

/// Ein Tastendruck in der offenen Auswahl.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Griff {
    /// Das Feld mit dieser Ziffer.
    Feld(u8),
    NeuePerson,
    NeuerEintrag,
    /// So viele Teile (Personen, Listenzeilen) weiter.
    Teil(isize),
    /// So viele Einträge weiter.
    Eintrag(isize),
}

/// Was sich mit der Markierung machen lässt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Angebot {
    pub text: String,
    /// Indizes der markierten Zeilen.
    pub zeilen: Vec<usize>,
    pub ziel: Ziel,
    pub eintraege: Vec<(Option<usize>, String)>,
    pub teile: Vec<(Teil, String)>,
    pub felder: Vec<Zielfeld>,
}

/// Ohne passenden Teil nimmt das Angebot den wahrscheinlichsten.
const TEIL_OFFEN: Teil = Teil::Person(usize::MAX);

impl Angebot {
    /// Die Nachricht zu einem Tastendruck; `None`, wo er nichts bedeutet.
    pub fn taste(&self, griff: Griff) -> Option<Message> {
        // Im Kreis, damit eine Taste für alle reicht.
        let weiter = |hier: usize, um: isize, n: usize| {
            (hier as isize + um).rem_euclid(n.max(1) as isize) as usize
        };
        let ziel = match griff {
            Griff::Feld(z) => {
                let f = self.felder.iter().find(|f| f.taste == Some(z))?;
                return Some(self.nehmen(&f.schluessel));
            }
            Griff::NeuePerson => Ziel {
                eintrag: self.ziel.eintrag,
                teil: Teil::PersonNeu,
            },
            Griff::NeuerEintrag => Ziel {
                eintrag: None,
                teil: TEIL_OFFEN,
            },
            Griff::Teil(um) => {
                let hier = self.teile.iter().position(|(t, _)| *t == self.ziel.teil)?;
                Ziel {
                    eintrag: self.ziel.eintrag,
                    teil: self.teile[weiter(hier, um, self.teile.len())].0.clone(),
                }
            }
            Griff::Eintrag(um) => {
                let hier = (self.eintraege.iter()).position(|(e, _)| *e == self.ziel.eintrag)?;
                let e = self.eintraege[weiter(hier, um, self.eintraege.len())].0;
                if e == self.ziel.eintrag {
                    return None;
                }
                Ziel {
                    eintrag: e,
                    teil: TEIL_OFFEN,
                }
            }
        };
        Some(waehlen(ziel))
    }

    fn nehmen(&self, feld: &str) -> Message {
        nachricht(Nachricht::Uebernehmen {
            ziel: self.ziel.clone(),
            feld: feld.to_owned(),
            text: self.text.clone(),
            zeilen: self.zeilen.clone(),
        })
    }
}

fn waehlen(ziel: Ziel) -> Message {
    Message::Spiegel(SpiegelNachricht::UebernehmenAls(Some(ziel)))
}

/// Warum sich eine Markierung nicht übernehmen lässt.
pub const KURZSCHRIFT: sprache::Wort = sprache::Wort::neu(
    "In der Markierung ist eine Stelle, die erst ein Mensch lesen muss",
    "The selection contains a passage that a person has to read first",
);

/// Der markierte Text, wie er in ein Feld kommt: ohne Unterstreichung, in einer Zeile, am
/// Zeilenende getrennte Wörter wieder ganz.
pub fn feldtext(markiert: &str) -> Result<String, &'static str> {
    if markiert.contains("⟨?⟩") || markiert.contains('∿') {
        return Err(KURZSCHRIFT.t());
    }
    let mut aus = String::new();
    for zeile in markiert.replace('_', "").lines() {
        let zeile = zeile.split_whitespace().collect::<Vec<_>>().join(" ");
        let klein = zeile.chars().next().is_some_and(char::is_lowercase);
        if klein && aus.ends_with(['-', '=', '⸗']) {
            aus.pop();
        } else if !aus.is_empty() && !zeile.is_empty() {
            aus.push(' ');
        }
        aus.push_str(&zeile);
    }
    let rand = |c: char| c.is_whitespace() || matches!(c, ',' | ';' | ':');
    Ok(aus.trim_matches(rand).to_owned())
}

fn eintrag(s: &Seite, e: usize) -> Option<&Map<String, Value>> {
    s.doc().get("eintraege")?.as_array()?.get(e)?.as_object()
}

fn personen(e: &Map<String, Value>) -> &[Value] {
    e.get("personen")
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn zeilennummer(s: &Seite, i: usize) -> Option<&Value> {
    s.zeile(i)?.get("n").filter(|n| n.is_number())
}

fn gehoert(e: &Value, n: &Value) -> bool {
    e.get("zeilen")
        .and_then(Value::as_array)
        .is_some_and(|z| z.iter().any(|v| v.as_f64() == n.as_f64()))
}

fn personenname(p: &Value, rolle: &str) -> String {
    let name: Vec<&str> = ["vorname", "name"]
        .iter()
        .filter_map(|k| p.get(*k)?.as_str())
        .filter(|w| !w.is_empty())
        .collect();
    match (name.is_empty(), rolle) {
        (true, "") => tr!("Person ohne Namen", "Person without name").into(),
        (true, r) => r.to_owned(),
        (false, "") => name.join(" "),
        (false, r) => format!("{} ({r})", name.join(" ")),
    }
}

impl Eintraege {
    /// Was mit der Markierung `auswahl` geht; `text` ist schon ein [`feldtext`]. Ein `gewuenscht`es
    /// Ziel gilt, wenn es das gibt, sonst das wahrscheinlichste: der zuletzt geöffnete Teil des
    /// Eintrags der Zeile, ohne Eintrag ein neuer.
    pub fn angebot(
        &self,
        arten: &Arten,
        (rel, s): (&str, &Seite),
        (auswahl, text): (&Auswahl, String),
        gewuenscht: Option<&Ziel>,
    ) -> Angebot {
        let von = auswahl.anker.zeile.min(auswahl.marke.zeile);
        let bis = auswahl.anker.zeile.max(auswahl.marke.zeile);
        let zeilen: Vec<usize> = (von..=bis).collect();
        let nummern: Vec<&Value> = zeilen.iter().filter_map(|&i| zeilennummer(s, i)).collect();
        let alle = s.doc().get("eintraege").and_then(Value::as_array);
        let alle = alle.map_or(&[][..], Vec::as_slice);
        let hier: Vec<usize> = (0..alle.len())
            .filter(|&i| nummern.iter().any(|n| gehoert(&alle[i], n)))
            .collect();
        // Fließtext läuft weiter: auch der Eintrag davor steht zur Wahl.
        let n = nummern.first().and_then(|n| n.as_f64());
        let davor = (0..alle.len())
            .rev()
            .find(|&i| n.is_some_and(|n| kleinste_zeile(&alle[i]) < n))
            .filter(|i| !hier.contains(i));

        let titel = |i: usize| {
            let art = als_text(alle[i].get("art"));
            let nr = als_text(alle[i].get("nr"));
            trf!("{} Nr. {nr}", "{} No. {nr}", anzeige::art(arten.name(&art)))
        };
        let mut eintraege: Vec<(Option<usize>, String)> = Vec::new();
        eintraege.extend(davor.map(|i| {
            let titel = titel(i);
            (Some(i), trf!("{titel} (davor)", "{titel} (before)"))
        }));
        eintraege.extend(hier.iter().map(|&i| (Some(i), titel(i))));
        eintraege.push((None, tr!("Neuer Eintrag", "New entry").into()));

        let offen = (self.offen.as_ref())
            .filter(|(r, ..)| r == rel)
            .map(|(_, e, p)| (*e, *p));
        let e = gewuenscht
            .map(|z| z.eintrag)
            .filter(|e| eintraege.iter().any(|(x, _)| x == e))
            .unwrap_or_else(|| {
                offen
                    .map(|(e, _)| e)
                    .filter(|e| hier.contains(e))
                    .or(hier.last().copied())
            });

        let vorgabe = Vorgabe::fuer(arten, s, von);
        let leer = Map::new();
        let o = e.and_then(|e| eintrag(s, e)).unwrap_or(&leer);
        let art = match e {
            Some(_) => arten.zum_ausfuellen(o.get("art").and_then(Value::as_str).unwrap_or("")),
            None => arten.zum_ausfuellen(&vorgabe.art),
        };
        let rollenname = |r: &str| anzeige::rolle(art.rolle(r).map_or(r, |x| &x.name)).to_owned();
        let mut teile = vec![(
            Teil::Eintrag,
            tr!("Zum Eintrag", "About the entry").to_owned(),
        )];
        match (e, &vorgabe.rolle) {
            (None, Some(r)) => teile.push((Teil::Person(0), rollenname(r))),
            _ => teile.extend(personen(o).iter().enumerate().map(|(i, p)| {
                let rolle = rollenname(&als_text(p.get("rolle")));
                (Teil::Person(i), personenname(p, &rolle))
            })),
        }
        let letzte = teile.last().map(|(t, _)| t.clone());
        teile.push((Teil::PersonNeu, tr!("Neue Person", "New person").to_owned()));
        for l in art.listen.iter().filter(|l| !l.ausgeblendet) {
            for (i, _) in listenzeilen(o, &l.schluessel).enumerate() {
                let teil = Teil::Zeile(l.schluessel.clone(), i);
                teile.push((teil, format!("{} {}", anzeige::feld(&l.name), i + 1)));
            }
            let name = anzeige::feld(&l.name);
            teile.push((
                Teil::ZeileNeu(l.schluessel.clone()),
                trf!("{name}: neue Zeile", "{name}: new line"),
            ));
        }
        let gibt_es = |t: &Teil| teile.iter().any(|(x, _)| x == t);
        let zuletzt = offen
            .filter(|(x, _)| Some(*x) == e)
            .map(|(_, p)| p.map_or(Teil::Eintrag, Teil::Person));
        let teil = gewuenscht
            .filter(|z| z.eintrag == e)
            .map(|z| z.teil.clone())
            .filter(gibt_es)
            .or(zuletzt.filter(gibt_es))
            .or(letzte)
            .unwrap_or(Teil::Eintrag);

        let (wo, ziel_objekt) = match &teil {
            Teil::Eintrag => (Wo::Eintrag, Some(o)),
            Teil::Person(p) => (Wo::Person, personen(o).get(*p).and_then(Value::as_object)),
            Teil::PersonNeu => (Wo::Person, None),
            Teil::Zeile(l, i) => (Wo::Liste(l.clone()), listenzeilen(o, l).nth(*i)),
            Teil::ZeileNeu(l) => (Wo::Liste(l.clone()), None),
        };
        let jetzt = |k: &str| {
            let v = ziel_objekt.and_then(|o| match k {
                "vorname" | "name" | "bemerkung" => o.get(k),
                _ => wert(o, k),
            });
            als_text(v)
        };
        let feld = |k: &str, name: &str| Zielfeld {
            schluessel: k.into(),
            name: name.into(),
            jetzt: jetzt(k),
            taste: None,
        };
        let mut felder = Vec::new();
        if wo == Wo::Person {
            if text.contains(' ') {
                felder.push(Zielfeld {
                    schluessel: GANZER_NAME.into(),
                    name: tr!("Vor- und Nachname", "First and last name").into(),
                    jetzt: format!("{} {}", jetzt("vorname"), jetzt("name"))
                        .trim()
                        .into(),
                    taste: Some(0),
                });
            }
            felder.push(feld("vorname", tr!("Vorname", "First name")));
            felder.push(feld("name", tr!("Name", "Last name")));
        }
        felder.extend(
            art.felder_an(&wo)
                .map(|f| feld(&f.schluessel, anzeige::feld(&f.name))),
        );
        if wo == Wo::Eintrag {
            felder.push(feld("bemerkung", tr!("Bemerkung", "Remark")));
        }
        // „Vor- und Nachname“ hat die 0, damit die anderen Ziffern immer dieselben sind.
        let ohne = felder.iter_mut().filter(|f| f.taste.is_none());
        for (f, z) in ohne.zip(1..=9) {
            f.taste = Some(z);
        }
        Angebot {
            text,
            zeilen,
            ziel: Ziel { eintrag: e, teil },
            eintraege,
            teile,
            felder,
        }
    }

    /// Das Angebot zur Markierung der offenen Seite.
    pub(super) fn angebot_fuer(
        &self,
        k: &Kontext<'_>,
        gewuenscht: Option<&Ziel>,
    ) -> Option<Angebot> {
        let o = k.seite?;
        let auswahl = &o.schreibmarke.as_ref()?.auswahl;
        let text = feldtext(&kopiertext(o)?).ok()?;
        Some(self.angebot(
            &k.projekt.arten,
            (&o.rel, &o.seite),
            (auswahl, text),
            gewuenscht,
        ))
    }

    /// Die Auswahl des Ziels im Kontextmenü.
    pub(super) fn uebernehmen_ansicht<'a>(
        &self,
        k: &Kontext<'a>,
        gewuenscht: Option<&Ziel>,
    ) -> Option<Element<'a, Message>> {
        let mut a = self.angebot_fuer(k, gewuenscht)?;
        let felder_liste = std::mem::take(&mut a.felder);
        let chip = |name: String, taste: &'static str, an: bool, ziel: Ziel| {
            let mut r = Row::new().spacing(6).push(t(name).size(12));
            if !taste.is_empty() {
                r = r.push(tastentext(taste));
            }
            button(r)
                .padding([3, 9])
                .style(stil::chip(an))
                .on_press(waehlen(ziel))
        };
        let mut c = Column::new().spacing(8).padding([4, 6]);
        c = c.push(column![
            halbfett(trf!("„{}“", "“{}”", kurz(&a.text)), 14),
            t(tr!("übernehmen als …", "use as …"))
                .size(12)
                .style(stil::gedaempft),
        ]);
        let mehrere = a.eintraege.len() > 1;
        if mehrere {
            c = c.push(tastenzeile(tr!(
                "Tasten: Zahl für das Feld, ← → Person, ↑ ↓ Eintrag",
                "Keys: number for the field, ← → person, ↑ ↓ entry"
            )));
        } else {
            c = c.push(tastenzeile(tr!(
                "Tasten: Zahl für das Feld, ← → Person",
                "Keys: number for the field, ← → person"
            )));
        }
        if a.eintraege.len() > 1 {
            let mut r = Row::new().spacing(5);
            for (e, name) in a.eintraege.clone() {
                let an = e == a.ziel.eintrag;
                let teil = if an { a.ziel.teil.clone() } else { TEIL_OFFEN };
                let taste = if e.is_none() { "E" } else { "" };
                r = r.push(chip(name, taste, an, Ziel { eintrag: e, teil }));
            }
            c = c.push(r.wrap().vertical_spacing(5));
        }
        let mut r = Row::new().spacing(5);
        for (teil, name) in a.teile.clone() {
            let an = teil == a.ziel.teil;
            let eintrag = a.ziel.eintrag;
            let taste = if teil == Teil::PersonNeu { "P" } else { "" };
            r = r.push(chip(name, taste, an, Ziel { eintrag, teil }));
        }
        c = c.push(r.wrap().vertical_spacing(5)).push(gestalt::linie());
        let mut felder = Column::new();
        for f in felder_liste {
            let jetzt = match f.schluessel.as_str() {
                "datum" => datum_lang(&f.jetzt),
                _ => f.jetzt,
            };
            felder = felder.push(
                button(row![
                    container(tastentext(f.taste.map_or("", |z| ZIFFERN[usize::from(z)])))
                        .width(20),
                    t(f.name).size(13),
                    space::horizontal(),
                    t(kurz(&jetzt)).size(12).style(stil::gedaempft),
                ])
                .padding([5, 8])
                .width(Length::Fill)
                .style(stil::flach)
                .on_press(a.nehmen(&f.schluessel)),
            );
        }
        Some(scrollable(c.push(felder)).into())
    }
}

const ZIFFERN: [&str; 10] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];

/// Eine Taste neben ihrem Ziel.
fn tastentext<'a>(taste: &'static str) -> Element<'a, Message> {
    text(taste)
        .size(12)
        .font(stil::MONO)
        .style(stil::gedaempft)
        .into()
}

fn tastenzeile<'a>(s: &'static str) -> Element<'a, Message> {
    t(s).size(12).style(stil::gedaempft).into()
}

/// Höchstens 28 Zeichen.
fn kurz(text: &str) -> String {
    if text.chars().count() <= 28 {
        return text.to_owned();
    }
    format!("{}…", text.chars().take(27).collect::<String>().trim_end())
}

/// Trägt den Text ein und liefert den Eintrag und, wenn es eine Person ist, deren Index.
pub(super) fn eintragen(
    s: &mut Seite,
    arten: &Arten,
    ziel: Ziel,
    feld: &str,
    text: &str,
    zeilen: &[usize],
) -> Option<(usize, Option<usize>)> {
    let e = match ziel.eintrag {
        Some(e) => e,
        None => {
            let zi = *zeilen.first()?;
            let v = Vorgabe::fuer(arten, s, zi);
            eintrag_neu(s, zi, v)?
        }
    };
    let ort = match ziel.teil {
        Teil::Eintrag => Ort::Eintrag,
        Teil::Person(p) => Ort::Person(p),
        Teil::PersonNeu => Ort::Person(person_neu(s, e, arten, None)?),
        Teil::Zeile(l, i) => Ort::Zeile(l, i),
        Teil::ZeileNeu(l) => {
            let i = liste_neu(s, e, &l)?;
            Ort::Zeile(l, i)
        }
    };
    let art = als_text(eintrag(s, e)?.get("art"));
    let ist_datum =
        (arten.zum_ausfuellen(&art).feld(feld)).map_or(feld == "datum", |f| f.form == Form::Datum);
    let ok = match feld {
        GANZER_NAME => {
            let (vor, nach) = text.rsplit_once(' ').unwrap_or(("", text));
            wert_setzen(s, e, &ort, "vorname", vor.into())
                && wert_setzen(s, e, &ort, "name", nach.into())
        }
        // Was sich nicht als Datum lesen lässt, steht da wie in der Quelle.
        _ if ist_datum => {
            let datum = datum_lesen(text).unwrap_or_else(|| text.to_owned());
            wert_setzen(s, e, &ort, feld, datum)
        }
        _ => wert_setzen(s, e, &ort, feld, text.to_owned()),
    };
    if !ok {
        return None;
    }
    // Der Eintrag gehört damit auch zu diesen Zeilen.
    let nummern: Vec<Value> = (zeilen.iter())
        .filter_map(|&i| zeilennummer(s, i).cloned())
        .collect();
    let x = s.doc_mut().get_mut("eintraege")?.get_mut(e)?;
    let fehlt: Vec<Value> = nummern.into_iter().filter(|n| !gehoert(x, n)).collect();
    if !fehlt.is_empty() {
        let x = x.as_object_mut()?;
        let l = x.entry("zeilen").or_insert_with(|| Value::Array(vec![]));
        if let Some(l) = l.as_array_mut() {
            l.extend(fehlt);
            if l.iter().all(Value::is_number) {
                l.sort_by(|a, b| f64::total_cmp(&zahl(a), &zahl(b)));
            }
        }
    }
    let person = match ort {
        Ort::Person(p) => Some(p),
        _ => None,
    };
    Some((e, person))
}

fn zahl(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
