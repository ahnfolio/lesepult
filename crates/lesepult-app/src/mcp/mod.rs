//! `lesepult --mcp`: ein MCP-Server über Standardein- und -ausgabe. Damit kann ein KI-Programm,
//! das MCP spricht, die Projekte lesen (Seiten auflisten, Abschrift holen, suchen,
//! Foto ansehen) und eine Seite **entziffern**: Zeilen eintragen.
//!
//! * Geschrieben wird nur mit `zeilen_schreiben` nach den Regeln in [`schreiben`]. Fehlt die Arbeitskopie eines Fotos, entsteht sie wie in
//!   der App im Arbeitsordner auf diesem Rechner.
//! * Kurzschrift liest nur ein Mensch: Lesungen der Maschine erscheinen als `⟨?⟩` oder `∿`.
//! * Protokoll: JSON-RPC, eine Nachricht je Zeile, mit `initialize` (bis Fassung 2025-11-25).

mod schreiben;

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use lesepult_kern::bilder;
use lesepult_kern::datei::{mit_frist_ergebnis, seite_lesen};
use lesepult_kern::einstellungen::{self, programmordner_suchen};
use lesepult_kern::kurzschrift::text_verdeckt;
use lesepult_kern::ort::{self, Projekt};
use lesepult_kern::sammeln::{seite_aendern, suche_ohne_kurzschrift};
use lesepult_kern::seite::Seite;
use lesepult_kern::uebersicht::seite_kurz;
use serde_json::{Value, json};

use crate::app::{OeffnenFehler, kanonisch, projekt_pruefen};
use crate::speicherdienst::Uhr;

/// Fassungen des Protokolls, die der Server spricht, neueste zuerst.
const FASSUNGEN: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

const HINWEIS: &str = "Lesepult: zeilengetreue Abschriften handschriftlicher Vorlagen. \
Eine Seite entziffern: seite_lesen (Zeilen mit Lage), foto_ansehen (erst ganz, dann Ausschnitte von wenigen Zeilen), \
zeilen_schreiben. Buchstabengetreu abschreiben, alte Schreibweisen und Umbrüche lassen, nichts ergänzen oder glätten; \
was nicht sicher zu lesen ist, als [?Wort] oder [?] schreiben. \
Auszeichnung: [?Wort] ist eine unsichere Lesung, Tabulator trennt Spalten. ⟨?⟩ und ∿ stehen für \
Kurzschrift, die ein Mensch noch lesen muss: keine Lesung dafür vorschlagen, auch nicht aus dem Foto. \
Aussagen über den Text immer mit Projekt, Seite und Zeile belegen.";

/// Höchstens so viele Treffer nennt eine Suche.
const TREFFER_HOECHSTENS: usize = 200;

/// Wo der Server Projekte findet.
#[derive(Debug, Clone)]
pub struct Quellen {
    /// Einstellungsdatei der App (zuletzt geöffnete Projekte, Python-App).
    pub einstellungen: Option<PathBuf>,
    pub heim: Option<PathBuf>,
    pub arbeit_wurzel: PathBuf,
}

/// Beantwortet Zeilen von `ein`, bis es endet.
pub fn dienen(q: &Quellen, ein: impl BufRead, mut aus: impl Write) -> std::io::Result<()> {
    for zeile in ein.split(b'\n') {
        let zeile = zeile?;
        if zeile.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        if let Some(a) = antwort(q, &zeile) {
            // serde_json schreibt Zeilenumbrüche als \n: Die Nachricht bleibt eine Zeile.
            writeln!(aus, "{a}")?;
            aus.flush()?;
        }
    }
    Ok(())
}

/// Antwort auf eine Nachricht; `None` für Mitteilungen ohne `id`.
pub fn antwort(q: &Quellen, zeile: &[u8]) -> Option<Value> {
    let fehler = |id: Value, code: i32, text: &str| {
        Some(json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": text}}))
    };
    let Ok(m) = serde_json::from_slice::<Value>(zeile) else {
        return fehler(Value::Null, -32700, "Kein gültiges JSON");
    };
    if !m.is_object() {
        return fehler(Value::Null, -32600, "Keine gültige Anfrage");
    }
    let id = m.get("id").filter(|i| !i.is_null())?.clone();
    // Ohne `method` ist es eine Antwort; der Server fragt aber nie.
    let methode = m.get("method")?.as_str().unwrap_or_default();
    let p = &m["params"];
    let ergebnis = match methode {
        "initialize" => {
            let fassung = p["protocolVersion"]
                .as_str()
                .filter(|f| FASSUNGEN.contains(f))
                .unwrap_or(FASSUNGEN[0]);
            json!({
                "protocolVersion": fassung,
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "lesepult", "title": "Lesepult", "version": env!("CARGO_PKG_VERSION")},
                "instructions": HINWEIS,
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({"tools": werkzeuge()}),
        "tools/call" => {
            let ohne = json!({});
            let a = p.get("arguments").unwrap_or(&ohne);
            let r = match p["name"].as_str().unwrap_or_default() {
                "projekte_auflisten" => projekte_auflisten(q),
                "seiten_auflisten" => seiten_auflisten(q, a),
                "seite_lesen" => seite_zeigen(q, a),
                "suchen" => suchen(q, a),
                "foto_ansehen" => foto_ansehen(q, a),
                "zeilen_schreiben" => zeilen_schreiben(q, a),
                _ => return fehler(id, -32602, "Unbekanntes Werkzeug"),
            };
            match r {
                Ok(inhalt) => json!({"content": inhalt, "isError": false}),
                Err(e) => json!({"content": [{"type": "text", "text": e}], "isError": true}),
            }
        }
        _ => return fehler(id, -32601, "Unbekannte Methode"),
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": ergebnis}))
}

fn werkzeuge() -> Value {
    let projekt =
        json!({"type": "string", "description": "Name des Projekts aus projekte_auflisten"});
    let seite = json!({"type": "string", "description": "Seite, wie seiten_auflisten sie nennt, z. B. „Heft/S01.json“"});
    let w = |name: &str, titel: &str, text: &str, felder: Value, noetig: Value| {
        let schreibt = name == "zeilen_schreiben";
        json!({
            "name": name,
            "title": titel,
            "description": text,
            "inputSchema": {"type": "object", "properties": felder, "required": noetig, "additionalProperties": false},
            "annotations": {"readOnlyHint": !schreibt, "destructiveHint": schreibt, "openWorldHint": false},
        })
    };
    json!([
        w(
            "projekte_auflisten",
            "Projekte auflisten",
            "Nennt die Projekte, die Lesepult auf diesem Rechner kennt.",
            json!({}),
            json!([])
        ),
        w(
            "seiten_auflisten",
            "Seiten auflisten",
            "Nennt alle Seiten eines Projekts mit Kopf, Stand (offen, bearbeitung, geprueft), Zeilenzahl und Zahl der unsicheren Stellen.",
            json!({"projekt": projekt}),
            json!(["projekt"])
        ),
        w(
            "seite_lesen",
            "Seite lesen",
            "Gibt die Abschrift einer Seite: je Zeile Nummer, Lage im Foto (Bruchteile: y von oben, x von links) und Text; dazu die Fassung für zeilen_schreiben.",
            json!({"projekt": projekt, "seite": seite}),
            json!(["projekt", "seite"])
        ),
        w(
            "suchen",
            "Suchen",
            "Sucht einen Text in allen Abschriften eines Projekts, ohne Groß- und Kleinschreibung und ohne Auszeichnung. Alte Schreibweisen einzeln probieren.",
            json!({
                "projekt": projekt,
                "text": {"type": "string", "description": "Gesuchter Text"},
                "hoechstens": {"type": "integer", "minimum": 1, "maximum": TREFFER_HOECHSTENS, "description": "Höchstens so viele Treffer (sonst 50)"},
            }),
            json!(["projekt", "text"])
        ),
        w(
            "foto_ansehen",
            "Foto ansehen",
            "Zeigt das Foto einer Seite oder einen vergrößerten Ausschnitt.",
            json!({
                "projekt": projekt,
                "seite": seite,
                "ausschnitt": {
                    "type": "array", "items": {"type": "number", "minimum": 0, "maximum": 1}, "minItems": 4, "maxItems": 4,
                    "description": "[links, oben, rechts, unten] als Bruchteile von Breite und Höhe; ohne Angabe die ganze Seite",
                },
            }),
            json!(["projekt", "seite"])
        ),
        w(
            "zeilen_schreiben",
            "Zeilen eintragen",
            "Trägt entzifferten Text in leere Zeilen einer Seite ein. Zeilen mit Text bleiben, außer der Mensch verlangt im Gespräch ausdrücklich, sie zu ersetzen. Ist eine Angabe falsch, wird nichts geschrieben. Hat die Seite noch keine Zeilen, werden sie angelegt.",
            json!({
                "projekt": projekt,
                "seite": seite,
                "zeilen": {
                    "type": "array", "minItems": 1,
                    "items": {
                        "type": "object", "required": ["n", "text"], "additionalProperties": false,
                        "properties": {
                            "n": {"type": "integer", "description": "Nummer der Zeile; auf einer Seite ohne Zeilen 1, 2, 3 …"},
                            "text": {"type": "string", "description": "Eine Zeile, buchstabengetreu. [?Wort] unsicher, [?] unlesbar, Tabulator zwischen Spalten, ⟨?⟩ für jede Kurzschrift"},
                            "y": {"type": "number", "minimum": 0, "maximum": 1, "description": "Nur für neue Zeilen: Mitte der Zeile, Bruchteil der Höhe"},
                        },
                    },
                },
                "ueberschreiben": {"type": "boolean", "description": "Vorhandenen Text ersetzen; nur auf ausdrücklichen Wunsch des Menschen"},
                "fassung": {"type": "string", "description": "Fassung aus seite_lesen oder aus der letzten Antwort von zeilen_schreiben"},
            }),
            json!(["projekt", "seite", "fassung", "zeilen"])
        ),
    ])
}

type Inhalt = Result<Value, String>;

fn als_text(t: String) -> Value {
    json!([{"type": "text", "text": t}])
}

fn angabe<'a>(a: &'a Value, name: &str) -> Result<&'a str, String> {
    a[name]
        .as_str()
        .filter(|t| !t.trim().is_empty())
        .ok_or_else(|| format!("Die Angabe „{name}“ fehlt."))
}

/// Ein bekanntes Projekt: Name, Ordner und die Projekte der Python-App (für Fotos).
struct Bekannt {
    name: String,
    daten: PathBuf,
}

struct Liste {
    bekannt: Vec<Bekannt>,
    python: Vec<Projekt>,
    fotos: std::collections::BTreeMap<String, PathBuf>,
    frist: Duration,
}

/// Zuletzt geöffnete Projekte und die der Python-App, jeder Ordner einmal; gleiche Namen
/// bekommen den Ordner darüber dazu.
fn liste(q: &Quellen) -> Result<Liste, String> {
    let e = match &q.einstellungen {
        Some(d) => einstellungen::laden(d).map_err(|e| e.to_string())?,
        None => Default::default(),
    };
    let frist = Duration::from_secs(e.frist_s.max(1));
    let (heim, ordner) = (q.heim.clone(), e.programmordner);
    // Antwortet die Nextcloud-Suche nicht, gelten die zuletzt geöffneten Projekte.
    let python = mit_frist_ergebnis(frist * 2, move || {
        let heim = heim?;
        let ordner = ordner.or_else(|| programmordner_suchen(&heim))?;
        let mut projekte = ort::python_projekte(&ordner, &heim);
        for p in &mut projekte {
            p.daten = kanonisch(&p.daten);
        }
        Some(projekte)
    })
    .ok()
    .flatten()
    .unwrap_or_default();
    let mut bekannt: Vec<Bekannt> = Vec::new();
    for daten in python.iter().map(|p| &p.daten).chain(&e.zuletzt) {
        if bekannt.iter().any(|b| b.daten == *daten) {
            continue;
        }
        let ordner = |p: Option<&Path>| {
            p.and_then(Path::file_name)
                .map_or_else(|| "Projekt".into(), |n| n.to_string_lossy().into_owned())
        };
        let mut name = python
            .iter()
            .find(|p| p.daten == *daten)
            .map_or_else(|| ordner(Some(daten)), |p| p.name.clone());
        if bekannt.iter().any(|b| b.name == name) {
            name = format!("{name} ({})", ordner(daten.parent()));
        }
        let (basis, mut nr) = (name.clone(), 2);
        while bekannt.iter().any(|b| b.name == name) {
            name = format!("{basis} {nr}");
            nr += 1;
        }
        bekannt.push(Bekannt {
            name,
            daten: daten.clone(),
        });
    }
    Ok(Liste {
        bekannt,
        python,
        fotos: e.fotos,
        frist,
    })
}

struct Offen {
    projekt: Projekt,
    seiten: Vec<(String, PathBuf)>,
    frist: Duration,
}

fn oeffnen(q: &Quellen, a: &Value) -> Result<Offen, String> {
    let name = angabe(a, "projekt")?;
    let l = liste(q)?;
    let Some(b) = l.bekannt.iter().find(|b| b.name == name) else {
        let namen: Vec<&str> = l.bekannt.iter().map(|b| b.name.as_str()).collect();
        return Err(format!(
            "Kein Projekt „{name}“. Bekannt: {}",
            namen.join(", ")
        ));
    };
    let g = projekt_pruefen(
        b.daten.clone(),
        l.python,
        l.fotos,
        q.arbeit_wurzel.clone(),
        None,
        l.frist,
    )
    .map_err(|e| match e {
        OeffnenFehler::Frist => "Der Speicherort des Projekts antwortet nicht.".to_owned(),
        OeffnenFehler::Fehlt => format!("Den Ordner „{}“ gibt es nicht mehr.", b.daten.display()),
        OeffnenFehler::Ungueltig(t) => t,
    })?;
    let (projekt, seiten, _) = *g;
    Ok(Offen {
        projekt,
        seiten,
        frist: l.frist,
    })
}

impl Offen {
    /// Die Seite aus der Angabe „seite“; nur Seiten des Projekts, nie ein anderer Pfad.
    /// Dazu ihr Stand.
    fn seite(&self, a: &Value) -> Result<(Seite, String), String> {
        let rel = angabe(a, "seite")?;
        let (_, pfad) = self
            .seiten
            .iter()
            .find(|(r, _)| r == rel)
            .ok_or_else(|| format!("Keine Seite „{rel}“ in diesem Projekt."))?;
        seite_lesen(pfad, self.frist).map_err(|e| format!("„{rel}“ ist nicht lesbar: {e}"))
    }

    /// Alle lesbaren Seiten und die Namen der übrigen. Antwortet der Speicherort einmal nicht,
    /// wird er nicht für jede weitere Seite gefragt.
    fn alle(&self) -> (Vec<(String, Seite)>, Vec<String>) {
        let (mut gut, mut schlecht) = (Vec::new(), Vec::new());
        let beginn = std::time::Instant::now();
        for (rel, pfad) in &self.seiten {
            if beginn.elapsed() > self.frist * 2 {
                schlecht.push(rel.clone());
                continue;
            }
            match seite_lesen(pfad, self.frist) {
                Ok((s, _)) => gut.push((rel.clone(), s)),
                Err(_) => schlecht.push(rel.clone()),
            }
        }
        (gut, schlecht)
    }
}

/// Nicht gelesene Seiten nennen: Sonst hielte man die Auskunft für vollständig.
fn unvollstaendig(aus: &mut String, schlecht: &[String]) {
    if !schlecht.is_empty() {
        *aus += &format!("\nNicht gelesen: {}\n", schlecht.join(", "));
    }
}

fn projekte_auflisten(q: &Quellen) -> Inhalt {
    let l = liste(q)?;
    if l.bekannt.is_empty() {
        return Err("Lesepult kennt noch kein Projekt. Bitte eines in der App öffnen.".into());
    }
    Ok(als_text(
        l.bekannt
            .iter()
            .map(|b| format!("{}\n", b.name))
            .collect::<String>(),
    ))
}

fn seiten_auflisten(q: &Quellen, a: &Value) -> Inhalt {
    let o = oeffnen(q, a)?;
    let (seiten, schlecht) = o.alle();
    let mut aus = format!(
        "{}: {} Seiten\nSeite\tKopf\tStand\tZeilen\tunsicher\tKurzschrift offen\n",
        o.projekt.titel,
        o.seiten.len()
    );
    for (rel, s) in &seiten {
        let k = seite_kurz(rel, s);
        aus += &format!(
            "{}\t{}\t{}\t{}\t{}\t{}\n",
            k.pfad,
            k.kopf,
            k.stand.status(),
            k.zeilen,
            k.unsicher,
            k.kurz
        );
    }
    unvollstaendig(&mut aus, &schlecht);
    Ok(als_text(aus))
}

fn seite_zeigen(q: &Quellen, a: &Value) -> Inhalt {
    let (s, stand) = oeffnen(q, a)?.seite(a)?;
    let k = seite_kurz("", &s);
    let mut aus = format!(
        "Foto {}, Stand {}, Fassung {stand}\n",
        k.bild,
        k.stand.status()
    );
    if !k.kopf.is_empty() {
        aus += &format!("{}\n", k.kopf);
    }
    aus.push('\n');
    for i in 0..s.zeilen_anzahl() {
        let Some(z) = s.zeile(i) else { continue };
        let zahl = |k: &str| z.get(k).and_then(Value::as_f64);
        aus += &zahl("n").unwrap_or_default().to_string();
        if let Some(y) = zahl("y") {
            aus += &format!(" (y {y:.3}");
            if let (Some(x0), Some(x1)) = (zahl("x0"), zahl("x1")) {
                aus += &format!(", x {x0:.2}–{x1:.2}");
            }
            aus.push(')');
        }
        let text = text_verdeckt(z);
        let text = if text.trim().is_empty() {
            "(leer)"
        } else {
            &text
        };
        aus += &format!(": {text}\n");
    }
    if s.zeilen_anzahl() == 0 {
        aus += "Die Seite hat noch keine Zeilen.\n";
    }
    Ok(als_text(aus))
}

fn zeilen_schreiben(q: &Quellen, a: &Value) -> Inhalt {
    let neu = schreiben::angaben(&a["zeilen"])?;
    let ueberschreiben = a["ueberschreiben"].as_bool().unwrap_or(false);
    let fassung = angabe(a, "fassung")?;
    let o = oeffnen(q, a)?;
    // Nur Seiten, die seiten_auflisten nennt.
    let (gelesen, stand) = o.seite(a)?;
    if fassung != stand {
        return Err(GEAENDERT.into());
    }
    let uhr = Uhr::default();
    let mut ergebnis = Err(GEAENDERT.to_owned());
    let (_, neue) = seite_aendern(
        &o.projekt,
        angabe(a, "seite")?,
        o.frist,
        &uhr.stempel(),
        &mut |s| {
            // Zwischen Prüfen und Schreiben geändert: Die Nummern könnten andere Zeilen meinen.
            if *s != gelesen {
                return 0;
            }
            ergebnis = schreiben::eintragen(s, &neu, ueberschreiben);
            let zahl = ergebnis.as_ref().map_or(0, |b| b.eingetragen.len());
            if zahl > 0 {
                s.als_bearbeitet(&uhr.heute());
            }
            zahl as u32
        },
    )
    .map_err(|e| format!("Nicht geschrieben: {e}"))?;
    Ok(als_text(format!("{}Fassung {neue}\n", ergebnis?.text())))
}

const GEAENDERT: &str =
    "Die Seite wurde inzwischen geändert. Bitte mit seite_lesen neu lesen; nichts geschrieben.";

fn suchen(q: &Quellen, a: &Value) -> Inhalt {
    let text = angabe(a, "text")?;
    let grenze = a["hoechstens"]
        .as_u64()
        .map_or(50, |n| n.clamp(1, TREFFER_HOECHSTENS as u64) as usize);
    let (seiten, schlecht) = oeffnen(q, a)?.alle();
    let mut treffer = suche_ohne_kurzschrift(&seiten, text, grenze + 1);
    let mehr = treffer.len() > grenze;
    treffer.truncate(grenze);
    let mut aus = match treffer.len() {
        0 => format!("Kein Treffer für „{text}“.\n"),
        n if mehr => format!("Die ersten {n} Treffer, es gibt mehr:\n"),
        1 => "1 Treffer:\n".into(),
        n => format!("{n} Treffer:\n"),
    };
    for t in &treffer {
        aus += &format!("{}, Zeile {}: {}\n", t.pfad, t.n, t.text);
    }
    unvollstaendig(&mut aus, &schlecht);
    Ok(als_text(aus))
}

fn foto_ansehen(q: &Quellen, a: &Value) -> Inhalt {
    let ausschnitt = match a.get("ausschnitt").filter(|v| !v.is_null()) {
        None => [0.0, 0.0, 1.0, 1.0],
        Some(v) => serde_json::from_value::<[f64; 4]>(v.clone())
            .ok()
            .filter(|[x0, y0, x1, y1]| {
                0.0 <= *x0 && x0 < x1 && *x1 <= 1.0 && 0.0 <= *y0 && y0 < y1 && *y1 <= 1.0
            })
            .ok_or("„ausschnitt“ braucht vier Zahlen von 0 bis 1: links, oben, rechts, unten.")?,
    };
    let o = oeffnen(q, a)?;
    let (s, _) = o.seite(a)?;
    let (projekt, frist) = (o.projekt, o.frist);
    let jpeg = mit_frist_ergebnis(frist * 2, move || {
        bilder::arbeitskopie_ergaenzen(&projekt, &s)?;
        let bild = bilder::arbeitskopie_zeigen(&projekt, &s, frist / 2, |pfad, _| {
            bilder::bild_laden_hoechstens(pfad, FOTO_SEITE)
        })?;
        let (b, h) = (f64::from(bild.width()), f64::from(bild.height()));
        let [x0, y0, x1, y1] = ausschnitt;
        let teil = image::imageops::crop_imm(
            &bild,
            (x0 * b) as u32,
            (y0 * h) as u32,
            (((x1 - x0) * b).round() as u32).max(1),
            (((y1 - y0) * h).round() as u32).max(1),
        )
        .to_image();
        // Kleine Ausschnitte vergrößern, höchstens dreifach.
        let mal = (f64::from(AUSSCHNITT_SEITE) / f64::from(teil.width().max(teil.height())))
            .clamp(1.0, 3.0);
        let teil = image::imageops::resize(
            &teil,
            (f64::from(teil.width()) * mal).round() as u32,
            (f64::from(teil.height()) * mal).round() as u32,
            image::imageops::FilterType::CatmullRom,
        );
        let mut jpeg = Vec::new();
        image::DynamicImage::ImageRgba8(teil)
            .into_rgb8()
            .write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(
                &mut jpeg, 85,
            ))
            .map_err(|e| e.to_string())?;
        Ok::<_, String>(jpeg)
    })
    .map_err(|_| "Das Foto kam nicht rechtzeitig, der Speicherort antwortet nicht.".to_owned())??;
    Ok(json!([{"type": "image", "data": base64(&jpeg), "mimeType": "image/jpeg"}]))
}

/// Längste Seite des ganzen Fotos (Bildpunkte), wie die Arbeitskopie.
const FOTO_SEITE: u32 = 1800;
/// Bis zu dieser Länge wird ein Ausschnitt vergrößert.
const AUSSCHNITT_SEITE: u32 = 1200;

fn base64(b: &[u8]) -> String {
    const Z: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut aus = String::with_capacity(b.len().div_ceil(3) * 4);
    for s in b.chunks(3) {
        let n = u32::from(s[0]) << 16
            | u32::from(s.get(1).copied().unwrap_or(0)) << 8
            | u32::from(s.get(2).copied().unwrap_or(0));
        for i in 0..4 {
            if i <= s.len() {
                aus.push(char::from(Z[(n >> (18 - 6 * i)) as usize & 63]));
            } else {
                aus.push('=');
            }
        }
    }
    aus
}

#[cfg(test)]
mod tests {
    use super::base64;

    #[test]
    fn base64_wie_ueblich() {
        for (a, b) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(base64(a.as_bytes()), b);
        }
    }
}
