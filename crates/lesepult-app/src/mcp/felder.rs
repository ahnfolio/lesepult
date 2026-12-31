//! Felder und Zeilen im Foto: `felder_erkennen`, `felder_schreiben`, `zeilen_ordnen`. Die Arbeit
//! machen dieselben Funktionen des Kerns wie in der App; Text geht dabei nie verloren, nur
//! `loeschen` nimmt auf ausdrücklichen Wunsch eine Zeile mit Text heraus.

use image::{Rgba, RgbaImage};
use lesepult_kern::bilder;
use lesepult_kern::datei::mit_frist_ergebnis;
use lesepult_kern::felder::{
    feld_anlegen, feld_lage_setzen, feld_loeschen, felder, felder_reihenfolge, zuordnung,
};
use lesepult_kern::layout::{Layout, anwenden, zuordnen_seite};
use lesepult_kern::seite::{Seite, SeitenStand};
use lesepult_kern::zeilen_bearbeiten::{
    Lage, lage, lage_setzen, zeile_einfuegen, zeile_loeschen, zeile_teilen, zeile_verschieben,
    zeilen_zusammenfuehren,
};
use serde_json::{Map, Value};

use super::schreiben::hat_kurzschrift;
use super::seiten::hat_text;
use super::{
    FOTO_SEITE, GEPRUEFT, Geprueft, Inhalt, Quellen, bild_und_text, bruchteil, jpeg, kasten,
    nur_auf_wunsch, oeffnen, seite_schreiben, ueberschreiben,
};
use crate::layout_vorschau;

// ---------- Erkennen ----------

pub fn erkennen(q: &Quellen, a: &Value) -> Inhalt {
    let o = oeffnen(q, a)?;
    let (s, stand) = o.seite(a)?;
    if s.stand_der_seite() == SeitenStand::Geprueft {
        return Err(GEPRUEFT.into());
    }
    super::foto_noetig(&s)?;
    let uebernehmen = a["uebernehmen"].as_bool().unwrap_or(false);
    let auf_wunsch = ueberschreiben(a);
    if uebernehmen && hat_text(&s) && !auf_wunsch {
        return Err(nur_auf_wunsch(
            "Auf der Seite steht schon Text; Felder und Lagen würden neu gesetzt.",
        ));
    }
    let (projekt, seite) = (o.projekt.clone(), s.clone());
    let (l, bild) = mit_frist_ergebnis(o.frist * 4, move || {
        let l = layout_vorschau::erkennen(&projekt, &seite)?;
        let bild = if uebernehmen {
            None
        } else {
            Some(bilder::arbeitskopie_lesen(&projekt, &seite, |pfad| {
                bilder::bild_laden_hoechstens(pfad, FOTO_SEITE)
            })?)
        };
        Ok::<_, String>((l, bild))
    })
    .map_err(|_| "Die Erkennung kam nicht rechtzeitig zum Ende.".to_owned())??;
    if l.bloecke.is_empty() {
        return Err("Im Foto wurde keine Schrift gefunden. Nichts geändert.".into());
    }
    let text = erkannt(&s, &l);
    if let Some(mut bild) = bild {
        einzeichnen(&mut bild, &l);
        return Ok(bild_und_text(
            &jpeg(bild)?,
            format!("Vorschau, nichts geändert.\n{text}Fassung {stand}\n"),
        ));
    }
    seite_schreiben(&o, a, Geprueft::Nie, &mut |s| {
        let vorher = s.clone();
        let (_, paare) = zuordnen_seite(s, &l);
        anwenden(s, &l, &paare);
        Ok((*s != vorher, format!("Übernommen.\n{text}")))
    })
}

fn erkannt(s: &Seite, l: &Layout) -> String {
    let zeilen: usize = l.bloecke.iter().map(|b| b.zeilen.len()).sum();
    let mut aus = format!("{} Felder, {zeilen} Zeilen erkannt", l.bloecke.len());
    if s.zeilen_anzahl() > 0 {
        aus += &format!(", die Seite hat {} Zeilen", s.zeilen_anzahl());
    }
    aus += ".\n";
    for (b, n) in l.bloecke.iter().zip(1..) {
        let k = b.kasten.map(|v| format!("{v:.3}")).join(", ");
        aus += &format!("Feld {n}: [{k}], {} Zeilen\n", b.zeilen.len());
    }
    aus
}

const FELD: Rgba<u8> = Rgba([20, 90, 200, 255]);
const ZEILE: Rgba<u8> = Rgba([215, 110, 0, 255]);

/// Zeichnet die Felder als Rahmen mit Nummer und unter jede Zeile einen Strich.
fn einzeichnen(bild: &mut RgbaImage, l: &Layout) {
    let (b, h) = (f64::from(bild.width()), f64::from(bild.height()));
    let dick = (b.max(h) / 600.0).ceil() as i64;
    let px = |x: f64, y: f64| ((x * b) as i64, (y * h) as i64);
    for (block, n) in l.bloecke.iter().zip(1..) {
        for z in &block.zeilen {
            let (x0, y) = px(z.x0, z.y);
            let (x1, _) = px(z.x1, z.y);
            flaeche(bild, x0, y, x1, y + dick, ZEILE);
        }
        let [kx0, ky0, kx1, ky1] = block.kasten;
        let ((x0, y0), (x1, y1)) = (px(kx0, ky0), px(kx1, ky1));
        flaeche(bild, x0, y0, x1, y0 + dick, FELD);
        flaeche(bild, x0, y1 - dick, x1, y1, FELD);
        flaeche(bild, x0, y0, x0 + dick, y1, FELD);
        flaeche(bild, x1 - dick, y0, x1, y1, FELD);
        zahl(bild, x0, y0, dick * 2, n);
    }
}

fn flaeche(bild: &mut RgbaImage, x0: i64, y0: i64, x1: i64, y1: i64, farbe: Rgba<u8>) {
    let (b, h) = (i64::from(bild.width()), i64::from(bild.height()));
    for y in y0.clamp(0, h)..y1.clamp(0, h) {
        for x in x0.clamp(0, b)..x1.clamp(0, b) {
            bild.put_pixel(x as u32, y as u32, farbe);
        }
    }
}

/// Ziffern 0 bis 9, je 5 Zeilen zu 3 Punkten.
const ZIFFERN: [[u8; 5]; 10] = [
    [7, 5, 5, 5, 7],
    [2, 6, 2, 2, 7],
    [7, 1, 7, 4, 7],
    [7, 1, 7, 1, 7],
    [5, 5, 7, 1, 1],
    [7, 4, 7, 1, 7],
    [7, 4, 7, 5, 7],
    [7, 1, 1, 1, 1],
    [7, 5, 7, 5, 7],
    [7, 5, 7, 1, 7],
];

/// Weiße Nummer auf blauem Grund, links oben im Feld; `p` ist die Größe eines Punktes.
fn zahl(bild: &mut RgbaImage, x: i64, y: i64, p: i64, n: usize) {
    let ziffern: Vec<usize> = n
        .to_string()
        .bytes()
        .map(|z| usize::from(z - b'0'))
        .collect();
    flaeche(
        bild,
        x,
        y,
        x + (4 * ziffern.len() as i64 + 1) * p,
        y + 7 * p,
        FELD,
    );
    for (z, i) in ziffern.iter().zip(0..) {
        for (zeile, r) in ZIFFERN[*z].iter().zip(0..) {
            for s in (0..3).filter(|s| zeile & (4 >> s) != 0) {
                let (px, py) = (x + (1 + 4 * i + s) * p, y + (1 + r) * p);
                flaeche(bild, px, py, px + p, py + p, Rgba([255; 4]));
            }
        }
    }
}

// ---------- Felder ----------

struct FeldAngabe {
    /// Vorhandenes Feld, ab 0.
    alt: Option<usize>,
    kasten: Option<[f64; 4]>,
}

fn nummer(v: &Value, name: &str) -> Result<usize, String> {
    v.as_u64()
        .filter(|n| *n > 0)
        .map(|n| n as usize - 1)
        .ok_or_else(|| format!("„{name}“ ist eine Nummer ab 1."))
}

pub fn schreiben(q: &Quellen, a: &Value) -> Inhalt {
    let liste = a["felder"]
        .as_array()
        .filter(|l| !l.is_empty())
        .ok_or("Die Angabe „felder“ fehlt.")?;
    let mut neu = Vec::new();
    for (v, n) in liste.iter().zip(1..) {
        let da = |k: &str| v.get(k).filter(|v| !v.is_null());
        let nicht = |e: String| format!("{n}. Feld: {e} Nichts geschrieben.");
        let f = FeldAngabe {
            alt: da("feld")
                .map(|v| nummer(v, "feld"))
                .transpose()
                .map_err(nicht)?,
            kasten: da("kasten")
                .map(|v| kasten(v, "kasten"))
                .transpose()
                .map_err(nicht)?,
        };
        if f.alt.is_none() && f.kasten.is_none() {
            return Err(nicht("Ein neues Feld braucht „kasten“.".into()));
        }
        neu.push(f);
    }
    let loeschen: Vec<usize> = a["loeschen"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|v| nummer(v, "loeschen"))
        .collect::<Result<_, _>>()?;
    let ueberschreiben = ueberschreiben(a);
    seite_schreiben(&oeffnen(q, a)?, a, Geprueft::Nie, &mut |s| {
        festlegen(s, &neu, &loeschen, ueberschreiben)
    })
}

fn festlegen(
    s: &mut Seite,
    neu: &[FeldAngabe],
    loeschen: &[usize],
    ueberschreiben: bool,
) -> Result<(bool, String), String> {
    let vorher = s.clone();
    let anzahl = felder(s).len();
    let mut weg = loeschen.to_vec();
    let genannt: Vec<usize> = neu.iter().filter_map(|f| f.alt).collect();
    let mit_text = hat_text(s);
    // Ohne eigene Felder gilt die ganze Seite als eines. Steht darin nichts, darf es wortlos weg.
    if !s.doc().contains_key("felder") && genannt.is_empty() && weg.is_empty() && !mit_text {
        weg = (0..anzahl).collect();
    }
    let mut alle: Vec<usize> = genannt.iter().chain(&weg).copied().collect();
    alle.sort_unstable();
    if alle != (0..anzahl).collect::<Vec<_>>() {
        return Err(format!(
            "Die Seite hat {anzahl} Felder. Jedes davon gehört genau einmal in „felder“ oder in „loeschen“. Nichts geschrieben."
        ));
    }
    let geordnet = genannt.windows(2).all(|p| p[0] < p[1]);
    let verschoben = neu.iter().any(|f| f.alt.is_some() && f.kasten.is_some());
    if mit_text && !ueberschreiben && (!weg.is_empty() || !geordnet || verschoben) {
        return Err(nur_auf_wunsch(
            "Auf der Seite steht schon Text; vorhandene Felder bleiben, wie sie sind.",
        ));
    }
    // Neue Felder kommen erst ans Ende, dann gilt die Reihenfolge der Liste.
    let mut platz = Vec::new();
    for f in neu {
        platz.push(match (f.alt, f.kasten) {
            (Some(i), k) => {
                if let Some(k) = k {
                    feld_lage_setzen(s, i, k);
                }
                i
            }
            (None, Some(k)) => {
                let letztes = felder(s).len().checked_sub(1);
                feld_anlegen(s, k, letztes)
            }
            (None, None) => continue,
        });
    }
    // Was wegfällt, steht hinter dem Feld, in das seine Zeilen gehen: dem davor, sonst dem ersten.
    let mut reihe = platz.clone();
    for w in &weg {
        let nach = (0..*w)
            .rev()
            .find_map(|v| platz.iter().position(|p| *p == v))
            .map(|i| platz[i]);
        let stelle = nach
            .and_then(|n| reihe.iter().position(|p| *p == n))
            .unwrap_or(0);
        reihe.insert(stelle + 1, *w);
    }
    felder_reihenfolge(s, &reihe);
    for w in &weg {
        let i = reihe.iter().position(|p| p == w).unwrap_or_default();
        feld_loeschen(s, i, Some(i - 1)).map_err(|e| format!("{e} Nichts geschrieben."))?;
        reihe.remove(i);
    }
    let mut aus = String::new();
    let zuordnung = zuordnung(s);
    for (f, i) in felder(s).iter().zip(0..) {
        let k = f.kasten.map(|v| format!("{v:.3}")).join(", ");
        let zeilen = zuordnung.iter().filter(|z| **z == i).count();
        aus += &format!("Feld {}: [{k}], {zeilen} Zeilen\n", i + 1);
    }
    Ok((*s != vorher, aus))
}

// ---------- Zeilen ----------

enum Tun {
    Einfuegen,
    Teilen(String),
    Verbinden,
    Verschieben(usize),
    Lage,
    Loeschen,
}

struct Schritt {
    tun: Tun,
    zeile: usize,
    y: Option<f64>,
    x0: Option<f64>,
    x1: Option<f64>,
}

fn schritt(v: &Value) -> Result<Schritt, String> {
    let zahl = |k: &str| {
        v[k].as_u64()
            .map(|n| n as usize)
            .ok_or_else(|| format!("Die Angabe „{k}“ fehlt."))
    };
    let tun = match v["tun"].as_str().unwrap_or_default() {
        "einfuegen" => Tun::Einfuegen,
        "teilen" => Tun::Teilen(
            v["ab"]
                .as_str()
                .filter(|t| !t.trim().is_empty())
                .ok_or("Die Angabe „ab“ fehlt.")?
                .to_owned(),
        ),
        "verbinden" => Tun::Verbinden,
        "verschieben" => Tun::Verschieben(zahl("hinter")?),
        "lage" => Tun::Lage,
        "loeschen" => Tun::Loeschen,
        _ => {
            return Err(
                "„tun“ ist einfuegen, teilen, verbinden, verschieben, lage oder loeschen.".into(),
            );
        }
    };
    let s = Schritt {
        zeile: zahl("zeile")?,
        y: bruchteil(v, "y")?,
        x0: bruchteil(v, "x0")?,
        x1: bruchteil(v, "x1")?,
        tun,
    };
    if let (Some(a), Some(b)) = (s.x0, s.x1)
        && a >= b
    {
        return Err("„x0“ liegt links von „x1“.".into());
    }
    if matches!(s.tun, Tun::Lage) && s.y.or(s.x0).or(s.x1).is_none() {
        return Err("Für „lage“ fehlt „y“, „x0“ oder „x1“.".into());
    }
    Ok(s)
}

pub fn zeilen_ordnen(q: &Quellen, a: &Value) -> Inhalt {
    let schritte = a["schritte"]
        .as_array()
        .filter(|l| !l.is_empty())
        .ok_or("Die Angabe „schritte“ fehlt.")?
        .iter()
        .zip(1..)
        .map(|(v, n)| schritt(v).map_err(|e| format!("{n}. Schritt: {e} Nichts geschrieben.")))
        .collect::<Result<Vec<_>, _>>()?;
    let ueberschreiben = ueberschreiben(a);
    seite_schreiben(&oeffnen(q, a)?, a, Geprueft::Nie, &mut |s| {
        ordnen(s, &schritte, ueberschreiben)
    })
}

/// Eine Zeile ohne Text und Notiz.
fn leer(z: &Map<String, Value>) -> bool {
    ["text", "notiz"].iter().all(|k| {
        z.get(*k)
            .and_then(Value::as_str)
            .is_none_or(|t| t.trim().is_empty())
    })
}

fn ordnen(
    s: &mut Seite,
    schritte: &[Schritt],
    ueberschreiben: bool,
) -> Result<(bool, String), String> {
    let vorher = s.clone();
    // Je Zeile ihre alte Nummer; `None` ist neu.
    let mut herkunft: Vec<Option<i64>> = (0..s.zeilen_anzahl())
        .map(|i| s.zeile(i).and_then(|z| z.get("n")?.as_i64()))
        .collect();
    for (x, n) in schritte.iter().zip(1..) {
        ein_schritt(s, x, ueberschreiben, &mut herkunft)
            .map_err(|e| format!("{n}. Schritt: {}", nichts_geschrieben(e)))?;
    }
    let mut aus = Vec::new();
    for (alt, neu) in herkunft.iter().zip(1..) {
        match alt {
            None => aus.push(format!("{neu} ist neu")),
            Some(a) if *a != neu => aus.push(format!("{a} ist jetzt {neu}")),
            _ => {}
        }
    }
    let mut text = format!("Die Seite hat {} Zeilen.\n", s.zeilen_anzahl());
    if !aus.is_empty() {
        text += &format!("Nummern: {}\n", aus.join(", "));
    }
    Ok((*s != vorher, text))
}

fn nichts_geschrieben(e: String) -> String {
    if e.ends_with("Nichts geschrieben.") {
        e
    } else {
        format!("{e} Nichts geschrieben.")
    }
}

fn ein_schritt(
    s: &mut Seite,
    x: &Schritt,
    ueberschreiben: bool,
    herkunft: &mut Vec<Option<i64>>,
) -> Result<(), String> {
    let index = |s: &Seite, n: usize| {
        s.index_von_n(n as i64)
            .ok_or_else(|| format!("Zeile {n} gibt es nicht."))
    };
    if let Tun::Einfuegen = x.tun {
        let nach = match x.zeile {
            0 => None,
            n => Some(index(s, n)?),
        };
        let i = zeile_einfuegen(s, nach, None);
        // Die neue Zeile gehört ins Feld der Zeile davor (ganz oben: danach).
        let nachbar = if i > 0 { i - 1 } else { i + 1 };
        let feld = s.zeile(nachbar).and_then(|z| z.get("feld")).cloned();
        if let (Some(f), Some(z)) = (feld, s.zeile_mut(i)) {
            z.insert("feld".into(), f);
        }
        if x.y.or(x.x0).or(x.x1).is_some() {
            lage_aendern(s, i, x);
        }
        herkunft.insert(i, None);
        return Ok(());
    }
    let i = index(s, x.zeile)?;
    let z = |s: &Seite, i: usize| s.zeile(i).cloned().unwrap_or_default();
    let diese = z(s, i);
    let ohne_lage = !diese.contains_key("y");
    let folgende = z(s, i + 1);
    let verbinden = matches!(x.tun, Tun::Verbinden);
    let kurz = hat_kurzschrift(&diese) || verbinden && hat_kurzschrift(&folgende);
    if kurz && matches!(x.tun, Tun::Teilen(_) | Tun::Verbinden | Tun::Loeschen) {
        return Err(format!(
            "In Zeile {} steht Kurzschrift; teilen, verbinden oder löschen kann sie nur ein Mensch.",
            x.zeile
        ));
    }
    let frei =
        leer(&diese) && (!verbinden || leer(&folgende)) || matches!(x.tun, Tun::Lage) && ohne_lage;
    if !frei && !ueberschreiben {
        return Err(nur_auf_wunsch(&format!("Zeile {} hat Text.", x.zeile)));
    }
    match &x.tun {
        Tun::Einfuegen => {}
        Tun::Teilen(ab) => {
            let text = diese
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let mut treffer = text.match_indices(ab.as_str());
            let (Some((pos, _)), None) = (treffer.next(), treffer.next()) else {
                return Err(format!(
                    "„{ab}“ kommt in Zeile {} nicht genau einmal vor.",
                    x.zeile
                ));
            };
            let j = zeile_teilen(s, i, pos, x.x0);
            // Der Kern teilt nie in einer Auszeichnung; dann begänne die Zeile anders als verlangt.
            let anfang = s.zeile(j).and_then(|z| z.get("text")?.as_str());
            if pos == 0 || !anfang.is_some_and(|t| t.starts_with(ab.trim_start())) {
                return Err(format!("Vor „{ab}“ lässt sich die Zeile nicht teilen."));
            }
            herkunft.insert(j, None);
        }
        Tun::Verbinden => {
            zeilen_zusammenfuehren(s, i).map_err(|e| e.to_string())?;
            herkunft.remove(i + 1);
        }
        Tun::Verschieben(hinter) => {
            let ziel = match hinter {
                0 => 0,
                n => {
                    let h = index(s, *n)?;
                    if h < i { h + 1 } else { h }
                }
            };
            let felder = zuordnung(s);
            if felder[i] != felder[ziel] {
                return Err(
                    "In ein anderes Feld lässt sich eine Zeile so nicht verschieben.".into(),
                );
            }
            let mut jetzt = i;
            while jetzt != ziel {
                let Some(j) = zeile_verschieben(s, jetzt, ziel < jetzt) else {
                    break;
                };
                herkunft.swap(jetzt, j);
                jetzt = j;
            }
        }
        Tun::Lage => lage_aendern(s, i, x),
        Tun::Loeschen => {
            zeile_loeschen(s, i);
            herkunft.remove(i);
        }
    }
    Ok(())
}

fn lage_aendern(s: &mut Seite, i: usize, x: &Schritt) {
    let alt = lage(s, i);
    let neu = Lage {
        y: x.y.unwrap_or(alt.y),
        x0: x.x0.or(alt.x0),
        x1: x.x1.or(alt.x1),
    };
    lage_setzen(s, i, neu);
}
