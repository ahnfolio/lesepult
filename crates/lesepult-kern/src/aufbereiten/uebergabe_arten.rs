//! Was die Übergabedatei von eigenen Eintragsarten sagt (`lesepult-aufbereitung/2`): die
//! Beschreibung der Arten, die eigenen Werte und die Zeilen der Listen.

use super::PersonOrt;
use super::abkuerzungen::gebaeude;
use super::fassung::Aufbereitet;
use super::gemeint::Gemeint;
use super::geschrieben::Angabe;
use super::kennungen::Zuordnung;
use super::regelwerk::Regelwerk;
use super::uebergabe::{Pruefen, ist_datum, text};
use crate::eintragsarten::{
    Arten, Feld, Feldbedeutung, Form, Rollenbedeutung, ist_fest, mitgeliefert,
};
use regex::Regex;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::sync::LazyLock;

/// Steht im Eintrag etwas, das Format 1 nicht sagen kann?
pub(super) fn braucht_neues_format(arten: &Arten, e: &Aufbereitet) -> bool {
    let g = &e.geschrieben;
    let besitzer = |rolle: &str| {
        let rolle = arten.art(&g.art).and_then(|a| a.rolle(rolle));
        rolle.is_some_and(|r| r.bedeutet == Some(Rollenbedeutung::Besitzer))
    };
    !mitgeliefert(&g.art) && arten.art(&g.art).is_some()
        || !g.werte.is_empty()
        || !g.listen.is_empty()
        || g.personen
            .iter()
            .any(|p| p.folge.is_some() || !p.werte.is_empty() || besitzer(&p.ort.rolle))
}

/// Die verwendeten Arten mit ihren eigenen Feldern.
pub(super) fn beschreibung(arten: &Arten, eintraege: &[&Aufbereitet]) -> Vec<Value> {
    let benutzt: BTreeSet<&str> = (eintraege.iter())
        .map(|e| e.geschrieben.art.as_str())
        .collect();
    let eine = |k: &str| {
        let art = arten.art(k);
        let felder = art.map_or(&[][..], |a| &a.felder).iter();
        let listen = art.map_or(&[][..], |a| &a.listen).iter();
        json!({
            "art": k,
            "name": arten.name(k),
            "felder": felder
                .filter(|f| !ist_fest(&f.schluessel))
                .map(|f| json!({
                    "feld": f.schluessel, "name": f.name, "wo": f.wo,
                    "form": f.form, "bedeutet": f.bedeutet,
                }))
                .collect::<Vec<_>>(),
            "listen": listen
                .map(|l| json!({"liste": l.schluessel, "name": l.name}))
                .collect::<Vec<_>>(),
        })
    };
    benutzt.into_iter().map(eine).collect()
}

/// Liest einen Geldbetrag: „1.400 fl. 30 kr.“ sind 1400 fl. und 30 kr. Bleibt etwas übrig, das
/// nicht dazugehört, `None`; geraten wird nicht.
pub fn betrag(t: &str) -> Option<Vec<(String, String)>> {
    static TEIL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^\s*(\d{1,3}(?:\.\d{3})+|\d+)(?:,(\d+))?\s*([\p{L}]+\.?)?\s*,?").unwrap()
    });
    let mut aus: Vec<(String, String)> = Vec::new();
    let mut rest = t.trim();
    while !rest.is_empty() {
        let m = TEIL.captures(rest)?;
        let mut zahl = m[1].replace('.', "");
        if let Some(n) = m.get(2) {
            zahl = format!("{zahl}.{}", n.as_str());
        }
        let einheit = m.get(3).map_or("", |e| e.as_str());
        // Zwei Zahlen ohne Wort dazwischen: „400 30“ kann alles heißen.
        if einheit.is_empty() && (!aus.is_empty() || m[0].len() < rest.len()) {
            return None;
        }
        aus.push((zahl, einheit.to_owned()));
        rest = &rest[m[0].len()..];
    }
    (!aus.is_empty()).then_some(aus)
}

pub(super) struct Eigenes<'a> {
    pub arten: &'a Arten,
    pub regeln: &'a Regelwerk,
    pub z: &'a Zuordnung,
}

impl Eigenes<'_> {
    fn feld(&self, art: &str, schluessel: &str) -> Option<&Feld> {
        self.arten.art(art)?.feld(schluessel)
    }

    /// Eigene Werte an einer Stelle; was daran zu prüfen ist, kommt in `pruefen`.
    fn werte(
        &self,
        e: &Aufbereitet,
        werte: &[(String, Angabe)],
        woran: &str,
        pruefen: &mut Pruefen,
    ) -> Vec<Value> {
        let g = &e.geschrieben;
        let ein = |(k, a): &(String, Angabe)| {
            let feld = self.feld(&g.art, k);
            let form = feld.map_or(Form::Text, |f| f.form);
            let hier = format!("{k}@{woran}");
            let stelle = g.gebaeude.iter().position(|(o, _)| o.rolle == hier);
            let gemeint: Option<Gemeint> = match stelle {
                Some(i) => e.gebaeude.get(i).cloned(),
                // Ein zweites Feld mit dieser Bedeutung.
                None if feld.is_some_and(|f| f.bedeutet == Some(Feldbedeutung::Gebaeude)) => {
                    Some(gebaeude(a, self.regeln))
                }
                None => None,
            };
            match &gemeint {
                Some(g) => pruefen.gemeint(k, g),
                None => pruefen.angabe(k, a),
            }
            let wert = gemeint.and_then(|g| g.wert);
            let mut v = json!({
                "feld": k,
                "wert": text(wert.as_deref().unwrap_or(&a.text)),
                "geschrieben": text(&a.text),
            });
            match form {
                Form::Betrag => {
                    let teile = betrag(&a.text).map(|b| {
                        b.into_iter()
                            .map(|(zahl, einheit)| json!({"zahl": zahl, "einheit": einheit}))
                            .collect::<Vec<_>>()
                    });
                    v["betrag"] = json!(teile);
                }
                Form::Datum => v["datum"] = json!(ist_datum(&a.text).then_some(&a.text)),
                Form::Text | Form::Zahl => {}
            }
            v
        };
        werte.iter().map(ein).collect()
    }

    /// Ergänzt den Eintrag um seine eigenen Angaben.
    pub fn eintrag(&self, e: &Aufbereitet, v: &mut Value, pruefen: &mut Pruefen) {
        let g = &e.geschrieben;
        v["werte"] = json!(self.werte(e, &g.werte, "", pruefen));
        let zeile = |l: &super::geschrieben::Listenzeile| {
            let mut pruefen = Pruefen::default();
            let werte = self.werte(e, &l.werte, &l.id, &mut pruefen);
            let ort = (g.ort.clone(), l.id.clone());
            json!({
                "liste": l.liste,
                "kennung": self.z.listenzeilen.get(&ort),
                "werte": werte,
                "pruefen": pruefen.0,
            })
        };
        v["listen"] = json!(g.listen.iter().map(zeile).collect::<Vec<_>>());
    }

    /// Ergänzt die Person um ihre eigenen Angaben.
    pub fn person(&self, e: &Aufbereitet, ort: &PersonOrt, v: &mut Value, pruefen: &mut Pruefen) {
        let Some(p) = e.personen.iter().find(|p| p.ort == *ort) else {
            return;
        };
        let p = &p.geschrieben;
        v["rolle_name"] = text(&p.rolle_name);
        v["folge"] = json!(p.folge);
        v["werte"] = json!(self.werte(e, &p.werte, &p.ort.platz.to_string(), pruefen));
        if p.rolle == "Besitzer" {
            v["rolle_art"] = "besitzer".into();
        }
    }
}
