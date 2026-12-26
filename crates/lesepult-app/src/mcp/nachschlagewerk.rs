//! `nachschlagewerk_suchen` und `nachschlagewerk_schreiben`: Ausdrücke und Abkürzungen des
//! Projekts und seiner Schreiber. Zeichen und Wortbilder der Kurzschrift bleiben außen vor;
//! vorhandene Einträge ändert nur ein Mensch.

use lesepult_kern::auszeichnung::schlicht;
use lesepult_kern::nachschlagen::{
    Ebene, Nachschlag, Schreiber, aus_auswahl, laden, nachschlagen, schreiber_laden, speichern,
    wurzel,
};
use serde_json::{Value, json};

use super::aufbereiten::satz;
use super::schreiben::hat_kurzschrift;
use super::{Inhalt, Offen, Quellen, als_text, oeffnen};
use crate::fundstellen::wort_treffer;
use crate::speicherdienst::Uhr;

const ARTEN: [&str; 2] = ["ausdruck", "abkuerzung"];
const TREFFER: usize = 50;

struct Werk {
    ebenen: Vec<(Ebene, Vec<Nachschlag>)>,
    schreiber: Vec<Schreiber>,
    fehler: Vec<String>,
}

fn werk(o: &Offen) -> Result<Werk, String> {
    let daten = &o.projekt.daten;
    let schreiber = schreiber_laden(daten, o.frist).map_err(|e| e.to_string())?;
    let ebenen = std::iter::once(Ebene::Projekt)
        .chain(schreiber.iter().map(|s| Ebene::Schreiber(s.id.clone())));
    let mut w = Werk {
        ebenen: Vec::new(),
        schreiber: schreiber.clone(),
        fehler: Vec::new(),
    };
    for e in ebenen {
        let Some(ordner) = wurzel(&e, daten, None) else {
            continue;
        };
        let g = laden(&ordner, o.frist).map_err(|e| e.to_string())?;
        w.fehler.extend(g.fehler.iter().map(|f| f.to_string()));
        // Kurzschrift liest nur ein Mensch: keine Zeichen und Wortbilder.
        let l = g.eintraege.into_iter();
        let l = l.filter(|n| !n.geloescht && !["zeichen", "wortbild"].contains(&n.art.as_str()));
        w.ebenen.push((e, l.collect()));
    }
    Ok(w)
}

impl Werk {
    fn wo(&self, e: &Ebene) -> String {
        match e {
            Ebene::Schreiber(id) => {
                let s = self.schreiber.iter().find(|s| s.id == *id);
                format!("Schreiber {}", s.map_or(id, |s| &s.name))
            }
            _ => "Projekt".into(),
        }
    }

    fn zeile(&self, e: &Ebene, n: &Nachschlag) -> String {
        let mut aus = format!("{} ({}): {}", n.stichwort, self.wo(e), n.bedeutung);
        if !n.schreibweisen.is_empty() {
            aus += &format!("; auch: {}", n.schreibweisen.join(", "));
        }
        if !n.notiz.is_empty() {
            aus += &format!("; {}", n.notiz);
        }
        aus + "\n"
    }
}

pub fn suchen(q: &Quellen, a: &Value) -> Inhalt {
    let wort = satz(&a["wort"], "wort", 100)?;
    let w = werk(&oeffnen(q, a)?)?;
    let mut treffer = nachschlagen(&w.ebenen, wort);
    if treffer.is_empty() {
        let teil = schlicht(wort);
        treffer = w
            .ebenen
            .iter()
            .flat_map(|(e, l)| l.iter().map(move |n| (e, n)))
            .filter(|(_, n)| {
                !teil.is_empty()
                    && std::iter::once(&n.stichwort)
                        .chain(&n.schreibweisen)
                        .any(|s| schlicht(s).contains(&teil))
            })
            .collect();
    }
    let mut aus = if treffer.is_empty() {
        format!("„{wort}“ steht nicht im Nachschlagewerk.\n")
    } else {
        String::new()
    };
    for (e, n) in treffer.iter().take(TREFFER) {
        aus += &w.zeile(e, n);
    }
    if treffer.len() > TREFFER {
        aus += "Es gibt mehr Treffer; bitte genauer suchen.\n";
    }
    if !w.schreiber.is_empty() {
        let namen: Vec<&str> = w.schreiber.iter().map(|s| s.name.as_str()).collect();
        aus += &format!("Schreiber im Projekt: {}\n", namen.join(", "));
    }
    if !w.fehler.is_empty() {
        aus += &format!("Nicht gelesen: {}\n", w.fehler.join("; "));
    }
    Ok(als_text(aus))
}

pub fn schreiben(q: &Quellen, a: &Value) -> Inhalt {
    let da = |k: &str| a.get(k).filter(|v| !v.is_null());
    let stichwort = satz(&a["stichwort"], "stichwort", 100)?;
    let bedeutung = satz(&a["bedeutung"], "bedeutung", 500)?;
    let art = a["art"].as_str().filter(|x| ARTEN.contains(x));
    let art = art.ok_or_else(|| format!("„art“ ist eine von: {}.", ARTEN.join(", ")))?;
    let notiz = da("notiz").map(|v| satz(v, "notiz", 1000)).transpose()?;
    let schreibweisen: Vec<String> = da("schreibweisen")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|v| satz(v, "schreibweisen", 100).map(str::to_owned))
        .collect::<Result<_, _>>()?;
    let o = oeffnen(q, a)?;
    let (s, _) = o.seite(a)?;
    let zeile = a["zeile"].as_i64().ok_or("Die Angabe „zeile“ fehlt.")?;
    let z = s.index_von_n(zeile).and_then(|i| s.zeile(i));
    let z = z.ok_or_else(|| format!("Zeile {zeile} gibt es nicht; nichts geschrieben."))?;
    if hat_kurzschrift(z) {
        return Err(
            "In der Zeile steht Kurzschrift; so ein Beleg kommt nur von einem Menschen.".into(),
        );
    }
    let text = z.get("text").and_then(Value::as_str).unwrap_or_default();
    if wort_treffer(&schlicht(text), &schlicht(stichwort)).is_empty() {
        return Err(format!(
            "„{stichwort}“ steht nicht in Zeile {zeile}; nichts geschrieben."
        ));
    }
    let w = werk(&o)?;
    let ebene = match da("schreiber") {
        None => Ebene::Projekt,
        Some(n) => w
            .schreiber
            .iter()
            .find(|s| Some(s.name.as_str()) == n.as_str())
            .map(|s| Ebene::Schreiber(s.id.clone()))
            .ok_or("Diesen Schreiber gibt es im Projekt nicht; nichts geschrieben.")?,
    };
    for wort in std::iter::once(stichwort).chain(schreibweisen.iter().map(String::as_str)) {
        if let Some((e, n)) = nachschlagen(&w.ebenen, wort)
            .into_iter()
            .find(|(e, _)| **e == ebene)
        {
            return Err(format!(
                "Gibt es schon, ändern kann es nur ein Mensch: {}",
                w.zeile(e, n)
            ));
        }
    }
    let uhr = Uhr::default();
    let beleg = json!({"seite": a["seite"], "zeile": zeile});
    let n = Nachschlag {
        art: art.into(),
        bedeutung: bedeutung.into(),
        notiz: notiz.unwrap_or_default().into(),
        schreibweisen,
        geaendert: uhr.heute(),
        von: "KI".into(),
        ..aus_auswahl(stichwort, Some(beleg), &ebene)
    };
    let ordner = wurzel(&ebene, &o.projekt.daten, None)
        .ok_or("Das Nachschlagewerk hat keinen gültigen Ordner.")?;
    speichern(&ordner, &n, None, &uhr.stempel()).map_err(|e| format!("Nicht geschrieben: {e}"))?;
    Ok(als_text(format!("Eingetragen: {}", w.zeile(&ebene, &n))))
}
