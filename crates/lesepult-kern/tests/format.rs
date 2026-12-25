//! Prüft, dass Seiten bytegleich wie `pruefen.formatieren` der Python-App entstehen.

use lesepult_kern::format::{formatieren, json_kurz, stand, stand_datei, zahl_wie_python};
use serde_json::Value;
use std::path::{Path, PathBuf};

fn daten() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/daten/format")
}

#[test]
fn goldene_dateien_wie_python() {
    let mut anzahl = 0;
    for eintrag in std::fs::read_dir(daten().join("eingabe")).unwrap() {
        let pfad = eintrag.unwrap().path();
        let name = pfad.file_name().unwrap().to_owned();
        let wert: Value = serde_json::from_str(&std::fs::read_to_string(&pfad).unwrap()).unwrap();
        let erwartet = std::fs::read_to_string(daten().join("erwartet").join(&name)).unwrap();
        assert_eq!(formatieren(&wert), erwartet, "{name:?}");
        anzahl += 1;
    }
    assert!(anzahl >= 5);
}

fn zahl(text: &str) -> String {
    let w: Value = serde_json::from_str(text).unwrap();
    zahl_wie_python(w.as_number().unwrap())
}

#[test]
fn zahlen_wie_python_repr() {
    for (ein, aus) in [
        ("0.13", "0.13"),
        ("1.0", "1.0"),
        ("0.0001", "0.0001"),
        ("1e-05", "1e-05"),
        ("1e16", "1e+16"),
        ("123456789012345680.0", "1.2345678901234568e+17"),
        ("-0.0", "-0.0"),
        ("3", "3"),
        ("-7", "-7"),
        ("0.5e-3", "0.0005"),
        ("1e15", "1000000000000000.0"),
        ("9999999999999998.0", "9999999999999998.0"),
        ("12345678.5", "12345678.5"),
        ("1.5e-7", "1.5e-07"),
        ("1e100", "1e+100"),
        ("18446744073709551615", "18446744073709551615"),
    ] {
        assert_eq!(zahl(ein), aus, "{ein}");
    }
}

#[test]
fn json_kurz_wie_python() {
    let w: Value = serde_json::from_str(r#"{"a":[1,2.5,"ö"],"b":{}}"#).unwrap();
    assert_eq!(json_kurz(&w), r#"{"a": [1, 2.5, "ö"], "b": {}}"#);
}

#[test]
fn stand_wie_python() {
    assert_eq!(stand(b"{}\n"), "5f36b2ea290645ee");
}

#[test]
fn stand_fehlende_datei_leer() {
    let t = tempfile::tempdir().unwrap();
    assert_eq!(stand_datei(&t.path().join("fehlt.json")).unwrap(), "");
    let p = t.path().join("da.json");
    std::fs::write(&p, b"{}\n").unwrap();
    assert_eq!(stand_datei(&p).unwrap(), "5f36b2ea290645ee");
}

/// Kleiner Zufallserzeuger (xorshift), damit keine zusätzliche Abhängigkeit nötig ist.
struct Zufall(u64);
impl Zufall {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn bis(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

fn zufallswert(z: &mut Zufall, tiefe: u32) -> Value {
    let art = z.bis(if tiefe == 0 { 5 } else { 7 });
    match art {
        0 => Value::Null,
        1 => Value::Bool(z.bis(2) == 0),
        2 => Value::from(z.next() as i64 >> z.bis(60)),
        3 => {
            let m = (z.next() as i64 >> z.bis(50)) as f64;
            let e = [1.0, 1e-3, 1e-7, 1e-12, 1e5, 1e12, 1e20][z.bis(7) as usize];
            serde_json::Number::from_f64(m * e).map_or(Value::Null, Value::Number)
        }
        4 => {
            let zeichen = [
                'a', 'z', 'ä', 'ö', 'ß', '⟨', '?', '"', '\\', '\t', '\n', '\u{1f}', ' ', '😀',
            ];
            let n = z.bis(40);
            Value::String((0..n).map(|_| zeichen[z.bis(14) as usize]).collect())
        }
        5 => Value::Array((0..z.bis(12)).map(|_| zufallswert(z, tiefe - 1)).collect()),
        _ => {
            let mut m = serde_json::Map::new();
            for i in 0..z.bis(10) {
                m.insert(format!("k{}ä{}", i, z.bis(100)), zufallswert(z, tiefe - 1));
            }
            Value::Object(m)
        }
    }
}

#[test]
#[ignore = "braucht python3; mit --ignored ausführen"]
fn python_vergleich_zufall() {
    use std::process::Command;
    if Command::new("python3").arg("--version").output().is_err() {
        eprintln!("python3 fehlt, Test übersprungen");
        return;
    }
    let t = tempfile::tempdir().unwrap();
    let wurzel = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    if !wurzel.join("pruefen.py").is_file() {
        eprintln!("Python-App fehlt (öffentliches Repository), Test übersprungen");
        return;
    }
    let einst = t.path().join("einstellungen.json");
    std::fs::write(&einst, "{}").unwrap();
    let mut z = Zufall(0x9E37_79B9_7F4A_7C15);
    let mut pfade = Vec::new();
    let mut werte = Vec::new();
    for i in 0..100 {
        let w = zufallswert(&mut z, 4);
        let p = t.path().join(format!("z{i:03}.json"));
        // Eingabe in kompakter Form, wie sie ein anderes Werkzeug schreiben könnte.
        std::fs::write(&p, serde_json::to_string(&w).unwrap()).unwrap();
        pfade.push(p);
        werte.push(w);
    }
    let aus = Command::new("python3")
        .current_dir(&wurzel)
        .env("LESEPULT_EINSTELLUNGEN", &einst)
        // `pruefen.py` sucht beim Start unter dem Heimordner nach der Nextcloud: nie die echte.
        .env("HOME", t.path())
        .env("USERPROFILE", t.path())
        .arg("pruefen.py")
        .arg("--formatieren")
        .args(&pfade)
        .output()
        .unwrap();
    assert!(
        aus.status.success(),
        "{}",
        String::from_utf8_lossy(&aus.stderr)
    );
    let mut mehrzeilig = 0;
    for (p, w) in pfade.iter().zip(&werte) {
        let erwartet = std::fs::read_to_string(p).unwrap();
        // Eingabe wurde nur von Rust gelesen, Python hat sie überschrieben: neu einlesen
        // und gegenprüfen, dass beide Seiten denselben Wert meinen.
        let neu: Value = serde_json::from_str(&erwartet).unwrap();
        assert_eq!(&neu, w);
        assert_eq!(formatieren(w), erwartet, "{p:?}");
        mehrzeilig += erwartet.lines().count().min(2) - 1;
    }
    assert!(mehrzeilig > 10, "zu wenige mehrzeilige Fälle: {mehrzeilig}");
}

/// Die Grenze von 110 Zeichen: Einzeilenform mit genau 110 Zeichen bleibt
/// einzeilig, mit 111 wird umbrochen (erwartete Ausgaben von `pruefen.formatieren`).
#[test]
fn breite_110_grenze() {
    let ein = |n: usize| formatieren(&serde_json::json!({ "k": "x".repeat(n) }));
    assert_eq!(ein(101), format!("{{\"k\": \"{}\"}}\n", "x".repeat(101)));
    assert_eq!(
        ein(102),
        format!("{{\n  \"k\": \"{}\"\n}}\n", "x".repeat(102))
    );
}
