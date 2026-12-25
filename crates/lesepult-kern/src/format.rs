//! Seiten-JSON bytegleich wie `pruefen.formatieren` der Python-App schreiben,
//! dazu `stand`, die Versionskennung gegen fremde Änderungen.

use serde_json::{Number, Value};
use sha1::{Digest, Sha1};
use std::path::Path;

/// Zeilenbreite, bis zu der Listen und Objekte in einer Zeile bleiben.
const BREITE: usize = 110;

/// Zahl wie Python (`json.dumps`): Ganzzahlen unverändert, Gleitkommazahlen wie `repr(float)`.
///
/// Kürzeste Darstellung, die zurückführt; Exponentform genau dann, wenn der
/// Dezimalexponent kleiner als -4 oder mindestens 16 ist (`1e-05`, `1e+16`),
/// sonst Festkomma mit mindestens einer Nachkommastelle (`1.0`).
pub fn zahl_wie_python(z: &Number) -> String {
    if !z.is_f64() {
        return z.to_string();
    }
    let f = z.as_f64().unwrap_or(0.0);
    // `{:e}` liefert die kürzeste rückführbare Ziffernfolge, z. B. `-1.2345e-7`.
    let e = format!("{:e}", f.abs());
    let (mantisse, exp) = e.split_once('e').unwrap_or((&e, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let ziffern: String = mantisse.chars().filter(|c| *c != '.').collect();
    let vorzeichen = if f.is_sign_negative() { "-" } else { "" };
    let n = ziffern.len() as i32;
    let text = if !(-4..16).contains(&exp) {
        let rest = &ziffern[1..];
        let kopf = if rest.is_empty() {
            ziffern[..1].to_string()
        } else {
            format!("{}.{}", &ziffern[..1], rest)
        };
        let zeichen = if exp < 0 { '-' } else { '+' };
        format!("{kopf}e{zeichen}{:02}", exp.abs())
    } else if exp < 0 {
        format!("0.{}{}", "0".repeat((-exp - 1) as usize), ziffern)
    } else if n <= exp + 1 {
        format!("{}{}.0", ziffern, "0".repeat((exp + 1 - n) as usize))
    } else {
        format!(
            "{}.{}",
            &ziffern[..=exp as usize],
            &ziffern[exp as usize + 1..]
        )
    };
    format!("{vorzeichen}{text}")
}

fn zeichenkette(s: &str) -> String {
    // serde_json und Python (`ensure_ascii=False`) maskieren gleich: `"`, `\`,
    // `\b \f \n \r \t`, übrige Steuerzeichen als `\u00xx` in Kleinbuchstaben.
    serde_json::to_string(s).unwrap_or_default()
}

/// Wie `json.dumps(obj, ensure_ascii=False)`: eine Zeile, Trennzeichen `", "` und `": "`.
pub fn json_kurz(wert: &Value) -> String {
    let mut aus = String::new();
    kurz_in(wert, &mut aus);
    aus
}

fn kurz_in(wert: &Value, aus: &mut String) {
    match wert {
        Value::Null => aus.push_str("null"),
        Value::Bool(b) => aus.push_str(if *b { "true" } else { "false" }),
        Value::Number(z) => aus.push_str(&zahl_wie_python(z)),
        Value::String(s) => aus.push_str(&zeichenkette(s)),
        Value::Array(liste) => {
            aus.push('[');
            for (i, v) in liste.iter().enumerate() {
                if i > 0 {
                    aus.push_str(", ");
                }
                kurz_in(v, aus);
            }
            aus.push(']');
        }
        Value::Object(map) => {
            aus.push('{');
            for (i, (k, v)) in map.iter().enumerate() {
                if i > 0 {
                    aus.push_str(", ");
                }
                aus.push_str(&zeichenkette(k));
                aus.push_str(": ");
                kurz_in(v, aus);
            }
            aus.push('}');
        }
    }
}

/// Nachbau von `pruefen.formatieren(obj, einzug=0, breite=110)` samt Schluss-`\n`.
pub fn formatieren(wert: &Value) -> String {
    let mut t = format_ein(wert, 0);
    t.push('\n');
    t
}

fn format_ein(wert: &Value, einzug: usize) -> String {
    let kurz = json_kurz(wert);
    let leer = !matches!(wert, Value::Array(_) | Value::Object(_));
    // Länge in Zeichen (wie Python `len`), nicht in Bytes.
    if leer || kurz.chars().count() + einzug <= BREITE {
        return kurz;
    }
    let pad = " ".repeat(einzug + 2);
    let (auf, zu, innen): (char, char, Vec<String>) = match wert {
        Value::Array(liste) => (
            '[',
            ']',
            liste
                .iter()
                .map(|v| format!("{pad}{}", format_ein(v, einzug + 2)))
                .collect(),
        ),
        Value::Object(map) => (
            '{',
            '}',
            map.iter()
                .map(|(k, v)| format!("{pad}{}: {}", zeichenkette(k), format_ein(v, einzug + 2)))
                .collect(),
        ),
        _ => unreachable!(),
    };
    format!("{auf}\n{}\n{}{zu}", innen.join(",\n"), " ".repeat(einzug))
}

/// Versionskennung des Dateiinhalts: erste 16 Hex-Zeichen von SHA-1.
pub fn stand(bytes: &[u8]) -> String {
    let summe = Sha1::digest(bytes);
    summe.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// `stand` einer Datei; `""`, wenn sie fehlt.
pub fn stand_datei(p: &Path) -> std::io::Result<String> {
    match std::fs::read(p) {
        Ok(b) => Ok(stand(&b)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e),
    }
}
