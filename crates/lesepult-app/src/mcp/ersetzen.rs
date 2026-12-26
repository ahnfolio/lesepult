//! `ersetzen`: ein Wort in den Abschriften ersetzen, wie „überall übernehmen“ in der App. Immer
//! erst eine Vorschau; ersetzt wird nur, was sie gezeigt hat.

use std::fmt::Write as _;

use lesepult_kern::format::stand;
use lesepult_kern::kurzschrift::text_verdeckt;
use lesepult_kern::sammeln::seite_aendern;
use lesepult_kern::seite::{Seite, SeitenStand};
use lesepult_kern::unsicher::neue_lose_auszeichnung;
use serde_json::Value;

use super::schreiben::hat_kurzschrift;
use super::{Inhalt, Offen, Quellen, als_text, angabe, nur_auf_wunsch, oeffnen, ueberschreiben};
use crate::fundstellen::{ersetzen_ausser_kurz, wort_treffer};
use crate::speicherdienst::Uhr;

const FUNDE_HOECHSTENS: usize = 500;

#[derive(Default)]
struct Funde {
    /// Seite, wie sie gelesen wurde, und die Indizes ihrer Zeilen.
    seiten: Vec<(String, Seite, Vec<usize>)>,
    geprueft: Vec<String>,
    kurzschrift: Vec<String>,
}

fn text_von(s: &Seite, i: usize) -> &str {
    s.zeile(i)
        .and_then(|z| z.get("text")?.as_str())
        .unwrap_or_default()
}

fn nummer(s: &Seite, i: usize) -> i64 {
    s.zeile(i)
        .and_then(|z| z.get("n")?.as_i64())
        .unwrap_or_default()
}

fn suchen(seiten: Vec<(String, Seite)>, alt: &str) -> Funde {
    let mut f = Funde::default();
    for (rel, s) in seiten {
        let mut zeilen = Vec::new();
        for i in 0..s.zeilen_anzahl() {
            let Some(z) = s.zeile(i) else { continue };
            if hat_kurzschrift(z) {
                // Nur, was ohnehin sichtbar ist: Eine Lesung der Maschine verrät auch das nicht.
                if !wort_treffer(&text_verdeckt(z), alt).is_empty() {
                    f.kurzschrift
                        .push(format!("{rel}, Zeile {}", nummer(&s, i)));
                }
            } else if !wort_treffer(text_von(&s, i), alt).is_empty() {
                zeilen.push(i);
            }
        }
        if zeilen.is_empty() {
        } else if s.stand_der_seite() == SeitenStand::Geprueft {
            f.geprueft.push(rel);
        } else {
            f.seiten.push((rel, s, zeilen));
        }
    }
    f
}

fn wort(a: &Value, name: &str) -> Result<String, String> {
    let t = angabe(a, name)?;
    if t.chars().any(char::is_control) || t.contains(['⟨', '⟩', '∿']) || t.trim() != t {
        return Err(format!(
            "„{name}“ ist ein Wort oder ein Stück einer Zeile, ohne Kurzschrift und ohne Leerzeichen am Rand."
        ));
    }
    Ok(t.to_owned())
}

/// Nur die genannten Seiten; ohne „seiten“ alle.
fn auswaehlen(o: &mut Offen, a: &Value) -> Result<(), String> {
    let Some(l) = a.get("seiten").filter(|l| !l.is_null()) else {
        return Ok(());
    };
    let nur: Vec<&str> = l
        .as_array()
        .and_then(|l| l.iter().map(Value::as_str).collect())
        .ok_or("„seiten“ ist eine Liste von Seiten.")?;
    if let Some(s) = nur.iter().find(|s| !o.seiten.iter().any(|(r, _)| r == *s)) {
        return Err(format!("Keine Seite „{s}“ in diesem Projekt."));
    }
    o.seiten.retain(|(r, _)| nur.contains(&r.as_str()));
    Ok(())
}

/// Ersetzt in den Zeilen und prüft, dass die Auszeichnung heil bleibt.
fn auf_seite(s: &mut Seite, zeilen: &[usize], alt: &str, neu: &str) -> Result<u32, String> {
    let mut zahl = 0;
    for &i in zeilen {
        let (n, vorher) = (nummer(s, i), text_von(s, i).to_owned());
        zahl += ersetzen_ausser_kurz(s, i, n, alt, neu);
        if let Some(los) = neue_lose_auszeichnung(&vorher, text_von(s, i)) {
            return Err(format!(
                "Zeile {n}: Danach wäre die Auszeichnung unvollständig („{los}“ ohne Gegenstück)."
            ));
        }
    }
    Ok(zahl)
}

pub fn ersetzen(q: &Quellen, a: &Value) -> Inhalt {
    let (alt, neu) = (wort(a, "alt")?, wort(a, "neu")?);
    if alt == neu {
        return Err("„alt“ und „neu“ sind gleich.".into());
    }
    let mut o = oeffnen(q, a)?;
    auswaehlen(&mut o, a)?;
    let (seiten, schlecht) = o.alle();
    let f = suchen(seiten, &alt);
    let zeilen: usize = f.seiten.iter().map(|(_, _, z)| z.len()).sum();
    let mut hinweise = String::new();
    for (titel, l) in [
        ("Geprüft, bleibt unverändert", &f.geprueft),
        ("Mit Kurzschrift, bleibt unverändert", &f.kurzschrift),
        ("Nicht gelesen", &schlecht),
    ] {
        if !l.is_empty() {
            let _ = writeln!(hinweise, "{titel}: {}", l.join("; "));
        }
    }
    if zeilen == 0 {
        return Ok(als_text(format!(
            "„{alt}“ steht als ganzes Wort in keiner Zeile, die geändert werden darf.\n{hinweise}"
        )));
    }
    if zeilen > FUNDE_HOECHSTENS {
        return Err(format!(
            "„{alt}“ steht in {zeilen} Zeilen; höchstens {FUNDE_HOECHSTENS} auf einmal. Bitte „seiten“ angeben."
        ));
    }
    // Erst alles auf Kopien: Geht es an einer Stelle nicht, wird nirgends geschrieben.
    let mut vorschau = format!("„{alt}“ → „{neu}“ in {zeilen} Zeilen:\n");
    let mut inhalt = format!("{alt}\0{neu}\0");
    let mut kopien = Vec::new();
    for (rel, s, zeilen) in &f.seiten {
        let mut kopie = s.clone();
        auf_seite(&mut kopie, zeilen, &alt, &neu)
            .map_err(|e| format!("{rel}, {e} Nichts geschrieben."))?;
        for &i in zeilen {
            let _ = writeln!(
                vorschau,
                "{rel}, Zeile {}: {}\n   → {}",
                nummer(s, i),
                text_von(s, i),
                text_von(&kopie, i)
            );
        }
        let _ = write!(inhalt, "{rel}\0{}\0", stand(&s.zu_bytes()));
        kopien.push(kopie);
    }
    let fassung = stand(inhalt.as_bytes());
    let Some(verlangt) = a["fassung"].as_str().filter(|f| !f.is_empty()) else {
        return Ok(als_text(format!(
            "Vorschau, nichts geändert.\n{vorschau}{hinweise}Fassung {fassung}\n"
        )));
    };
    if !ueberschreiben(a) {
        return Err(nur_auf_wunsch("Ersetzen ändert vorhandenen Text."));
    }
    if verlangt != fassung {
        return Err(
            "Die Fundstellen haben sich seit der Vorschau geändert. Bitte ohne „fassung“ neu ansehen; nichts geschrieben."
                .into(),
        );
    }
    let uhr = Uhr::default();
    let (mut gut, mut nicht) = (Vec::new(), Vec::new());
    for ((rel, gelesen, _), mut kopie) in f.seiten.into_iter().zip(kopien) {
        kopie.als_bearbeitet(&uhr.heute());
        let r = seite_aendern(&o.projekt, &rel, o.frist, &uhr.stempel(), &mut |s| {
            if *s != gelesen {
                return 0;
            }
            *s = kopie.clone();
            1
        });
        match r {
            Ok((1, _)) => gut.push(rel),
            Ok(_) => nicht.push(format!("{rel}: inzwischen geändert")),
            Err(e) => nicht.push(format!("{rel}: {e}")),
        }
    }
    let mut aus = format!("Ersetzt auf {} Seiten: {}\n", gut.len(), gut.join(", "));
    if !nicht.is_empty() {
        let _ = writeln!(aus, "Nicht geschrieben: {}", nicht.join("; "));
    }
    Ok(als_text(aus + &hinweise))
}
