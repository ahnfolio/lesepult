//! Neue Seiten zu Fotos (`fotos_ohne_seite`, `seite_anlegen`) und Angaben zur Seite
//! (`seite_einrichten`). Angelegt wird wie mit „Neue Fotos einlesen“ in der App.

use std::collections::BTreeSet;
use std::sync::atomic::AtomicBool;

use lesepult_kern::anlegen::{Fotoliste, einlesen_auswahl, fotos_finden, ohne_seite};
use lesepult_kern::datei::{mit_frist_ergebnis, seite_lesen};
use lesepult_kern::felder::{drehung, felder, foto_drehen, zuschnitt, zuschnitt_setzen};
use lesepult_kern::seite::Seite;
use serde_json::{Value, json};

use super::aufbereiten::satz;
use super::{
    Inhalt, Offen, Quellen, als_text, kasten, nur_auf_wunsch, oeffnen, seite_schreiben,
    ueberschreiben,
};

/// So viele Fotos nimmt ein Aufruf: Jedes wird geholt, verkleinert und erkannt.
pub const FOTOS_HOECHSTENS: usize = 10;
const FOTOS_NENNEN: usize = 200;
const SPALTEN_HOECHSTENS: usize = 40;

fn fotos(o: &Offen) -> Result<Fotoliste, String> {
    let ordner = o.projekt.fotos.clone().ok_or(
        "Lesepult kennt den Fotoordner dieses Projekts auf diesem Rechner nicht. Ein Mensch kann ihn in der App wählen.",
    )?;
    mit_frist_ergebnis(o.frist * 2, move || {
        if !ordner.is_dir() {
            return Err(format!("Fotoordner nicht gefunden: {}", ordner.display()));
        }
        fotos_finden(&ordner)
    })
    .map_err(|_| "Der Speicherort der Fotos antwortet nicht.".to_owned())?
}

fn einige(titel: &str, l: &[String]) -> String {
    if l.is_empty() {
        return String::new();
    }
    let mut aus = format!("{titel}\n");
    for x in l.iter().take(FOTOS_NENNEN) {
        aus += &format!("  {x}\n");
    }
    if l.len() > FOTOS_NENNEN {
        aus += &format!("  … und {} weitere\n", l.len() - FOTOS_NENNEN);
    }
    aus
}

pub fn fotos_ohne_seite(q: &Quellen, a: &Value) -> Inhalt {
    let o = oeffnen(q, a)?;
    let liste = fotos(&o)?;
    let (offen, gruende) = ohne_seite(&o.projekt, &liste, o.frist)?;
    let mut aus = match offen.len() {
        0 => "Jedes Foto hat schon eine Seite, oder es kann keine werden.\n".to_owned(),
        _ => einige(&format!("{} ohne Seite:", offen.len()), &offen),
    };
    aus += &einige("Daraus wird keine Seite:", &gruende);
    aus += &einige("Format, das Lesepult nicht lesen kann:", &liste.fremd);
    aus += &einige("Nicht gelesen:", &liste.fehler);
    Ok(als_text(aus))
}

pub fn anlegen(q: &Quellen, a: &Value) -> Inhalt {
    let nur: Option<BTreeSet<String>> = a["fotos"]
        .as_array()
        .and_then(|l| l.iter().map(|f| f.as_str().map(str::to_owned)).collect());
    let nur = nur
        .filter(|l| (1..=FOTOS_HOECHSTENS).contains(&l.len()))
        .ok_or_else(|| {
            format!("„fotos“ nennt 1 bis {FOTOS_HOECHSTENS} Fotos aus fotos_ohne_seite.")
        })?;
    let o = oeffnen(q, a)?;
    let liste = fotos(&o)?;
    if let Some(f) = nur.iter().find(|f| !liste.fotos.contains(f)) {
        return Err(format!(
            "Kein Foto „{f}“ im Fotoordner. Nichts angelegt; fotos_ohne_seite nennt die richtigen."
        ));
    }
    let b = einlesen_auswahl(
        &o.projekt,
        &liste,
        Some(&nur),
        o.frist,
        &AtomicBool::new(false),
        &mut |_, _| {},
    );
    let mut aus = String::new();
    for rel in &b.seiten {
        // Frisch gelesen: Die Fassung ist die der Datei.
        match seite_lesen(&o.projekt.daten.join(rel), o.frist) {
            Ok((s, stand)) => {
                aus += &format!(
                    "Angelegt: {rel}, {} Zeilen erkannt, Fassung {stand}\n",
                    s.zeilen_anzahl()
                );
            }
            Err(_) => aus += &format!("Angelegt: {rel}\n"),
        }
    }
    if b.vorhanden > 0 {
        aus += &format!("Schon vorhanden, unverändert: {}\n", b.vorhanden);
    }
    // `fremd` und die Fehler der Liste betreffen andere Fotos.
    let fehler: Vec<String> = b
        .fehler
        .into_iter()
        .filter(|f| !liste.fehler.contains(f))
        .collect();
    aus += &einige("Nicht angelegt:", &fehler);
    if b.seiten.is_empty() && !fehler.is_empty() {
        return Err(aus);
    }
    Ok(als_text(aus))
}

/// Angaben der Seite für `seite_lesen`.
pub fn angaben(s: &Seite) -> String {
    let d = s.doc();
    let mut aus = String::new();
    if let Some(t) = d
        .get("seitentyp")
        .and_then(Value::as_str)
        .filter(|t| !t.is_empty())
    {
        aus += &format!("Seitentyp: {t}\n");
    }
    if drehung(s) != 0 {
        aus += &format!("Drehung: {}\n", drehung(s));
    }
    if let Some(t) = d
        .get("tabstopps")
        .and_then(Value::as_array)
        .filter(|l| !l.is_empty())
    {
        aus += &format!("Spaltenanfänge: {}\n", Value::Array(t.clone()));
    }
    let zahlen = |k: [f64; 4]| k.map(|v| format!("{v:.3}")).join(", ");
    if let Some(z) = zuschnitt(s) {
        aus += &format!("Zuschnitt: [{}]\n", zahlen(z));
    }
    let l = felder(s);
    if d.contains_key("felder") || l.len() > 1 {
        for (f, n) in l.iter().zip(1..) {
            aus += &format!("Feld {n}: [{}]\n", zahlen(f.kasten));
        }
    }
    let fragen = d.get("fragen").and_then(Value::as_array);
    for f in fragen.into_iter().flatten().filter_map(Value::as_str) {
        aus += &format!("Frage an den Menschen: {f}\n");
    }
    aus
}

/// Steht auf der Seite schon etwas geschrieben?
pub fn hat_text(s: &Seite) -> bool {
    (0..s.zeilen_anzahl()).any(|i| {
        s.zeile(i)
            .and_then(|z| z.get("text")?.as_str())
            .is_some_and(|t| !t.trim().is_empty())
    })
}

struct Einrichtung {
    texte: Vec<(&'static str, &'static str, String)>,
    spalten: Option<Vec<f64>>,
    drehung: Option<u16>,
    zuschnitt: Option<[f64; 4]>,
    frage: Option<String>,
}

fn einrichtung(a: &Value) -> Result<Einrichtung, String> {
    let da = |k: &str| a.get(k).filter(|v| !v.is_null());
    let mut texte = Vec::new();
    for (name, schluessel, hoechstens) in
        [("kopf", "seite_kopf", 300), ("seitentyp", "seitentyp", 60)]
    {
        if let Some(v) = da(name) {
            texte.push((name, schluessel, satz(v, name, hoechstens)?.to_owned()));
        }
    }
    let spalten = da("spalten")
        .map(|v| {
            serde_json::from_value::<Vec<f64>>(v.clone())
                .ok()
                .filter(|l| {
                    (1..=SPALTEN_HOECHSTENS).contains(&l.len())
                        && l.iter().all(|x| (0.0..=1.0).contains(x))
                        && l.windows(2).all(|p| p[0] < p[1])
                })
                .ok_or("„spalten“ sind Zahlen von 0 bis 1, von links nach rechts.")
        })
        .transpose()?;
    let drehung = da("drehung")
        .map(|v| {
            v.as_u64()
                .filter(|d| [0, 90, 180, 270].contains(d))
                .map(|d| d as u16)
                .ok_or("„drehung“ ist 0, 90, 180 oder 270.")
        })
        .transpose()?;
    let e = Einrichtung {
        texte,
        spalten,
        drehung,
        zuschnitt: da("zuschnitt")
            .map(|v| kasten(v, "zuschnitt"))
            .transpose()?,
        frage: da("frage")
            .map(|v| satz(v, "frage", 500).map(str::to_owned))
            .transpose()?,
    };
    if e.texte.is_empty()
        && e.spalten.is_none()
        && e.drehung.is_none()
        && e.zuschnitt.is_none()
        && e.frage.is_none()
    {
        return Err("Es steht nichts zum Eintragen da.".into());
    }
    Ok(e)
}

pub fn einrichten(q: &Quellen, a: &Value) -> Inhalt {
    let e = einrichtung(a)?;
    let ueberschreiben = ueberschreiben(a);
    seite_schreiben(&oeffnen(q, a)?, a, &mut |s| {
        einrichten_auf(s, &e, ueberschreiben)
    })
}

fn einrichten_auf(
    s: &mut Seite,
    e: &Einrichtung,
    ueberschreiben: bool,
) -> Result<(bool, String), String> {
    let (mut gesetzt, mut belegt) = (Vec::new(), Vec::new());
    // Zuerst drehen: Spalten und Zuschnitt der Angabe gelten für das gedrehte Foto.
    if let Some(soll) = e.drehung {
        let ist = drehung(s);
        if ist != soll {
            if hat_text(s) && !ueberschreiben {
                return Err(nur_auf_wunsch(
                    "Auf der Seite steht schon Text; Drehen verschiebt alle Lagen.",
                ));
            }
            foto_drehen(s, (soll + 360 - ist) % 360);
            gesetzt.push("drehung");
        }
    }
    for (name, k, wert) in &e.texte {
        let alt = s.text_feld(k).unwrap_or_default();
        if alt == wert {
        } else if alt.trim().is_empty() || ueberschreiben {
            s.doc_mut().insert((*k).into(), json!(wert));
            gesetzt.push(name);
        } else {
            belegt.push(*name);
        }
    }
    if let Some(l) = &e.spalten {
        let alt = s.doc().get("tabstopps").and_then(Value::as_array);
        if alt == json!(l).as_array() {
        } else if alt.is_none_or(Vec::is_empty) || ueberschreiben {
            s.doc_mut().insert("tabstopps".into(), json!(l));
            gesetzt.push("spalten");
        } else {
            belegt.push("spalten");
        }
    }
    if let Some(z) = e.zuschnitt {
        match zuschnitt(s) {
            Some(alt) if alt == z => {}
            Some(_) if !ueberschreiben => belegt.push("zuschnitt"),
            _ => {
                zuschnitt_setzen(s, Some(z));
                gesetzt.push("zuschnitt");
            }
        }
    }
    if let Some(f) = &e.frage {
        let l = s.doc_mut().entry("fragen").or_insert_with(|| json!([]));
        if l.is_null() {
            *l = json!([]);
        }
        let l = l
            .as_array_mut()
            .ok_or("Die Fragen der Seite sind keine Liste. Nichts geschrieben.")?;
        if !l.iter().any(|x| x.as_str() == Some(f)) {
            l.push(json!(f));
            gesetzt.push("frage");
        }
    }
    let mut aus = if gesetzt.is_empty() {
        "Nichts geändert.\n".to_owned()
    } else {
        format!("Gesetzt: {}\n", gesetzt.join(", "))
    };
    if !belegt.is_empty() {
        aus += &format!("Schon ausgefüllt: {} (nicht geändert)\n", belegt.join(", "));
    }
    if gesetzt.contains(&"drehung") && s.zeilen_anzahl() > 0 {
        aus += "Gedreht: Zeilen jetzt mit felder_erkennen neu erkennen.\n";
    }
    Ok((!gesetzt.is_empty(), aus))
}
