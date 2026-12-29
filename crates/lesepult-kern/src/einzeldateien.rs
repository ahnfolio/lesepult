//! Kleine Einträge, jeder in einer eigenen Datei `<wurzel>/eintraege/<id>.json` (Nachschlagewerk,
//! Merkzettel). So stören sich App, KI und ein zweiter Rechner über Nextcloud nicht. Gespeichert
//! wird wie eine Seite, mit `stand`-Prüfung und Sicherung unter `<wurzel>/_sicherung/eintraege/`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;

use crate::datei::{FristFehler, Lesefehler, lesen_mit, mit_frist_ergebnis};
use crate::format::formatieren;
use crate::ort::{ist_konflikt_mit, rechnername};
use crate::speichern::{SpeicherFehler, atomar_schreiben};

/// Gelesene Einträge einer Wurzel.
#[derive(Debug, Clone, PartialEq)]
pub struct Geladen<T> {
    /// Lesbare Einträge, nach Dateiname sortiert (auch gelöschte).
    pub eintraege: Vec<T>,
    /// Dateien, die nicht gelesen werden konnten (der Eintrag fehlt dann). Die
    /// Oberfläche muss sie anzeigen.
    pub fehler: Vec<Lesefehler>,
    /// `stand` jeder gelesenen Datei (id → erste 16 Hex-Zeichen von SHA-1 der Bytes).
    pub staende: BTreeMap<String, String>,
}

impl<T> Default for Geladen<T> {
    fn default() -> Self {
        Geladen {
            eintraege: Vec::new(),
            fehler: Vec::new(),
            staende: BTreeMap::new(),
        }
    }
}

/// Ordner der Einträge einer Wurzel.
pub fn eintragsordner(wurzel: &Path) -> PathBuf {
    wurzel.join("eintraege")
}

/// Liest alle Einträge; `aus_wert` macht aus einer Datei id und Eintrag. Regeln siehe
/// [`crate::nachschlagen::laden`].
pub fn laden_mit<T>(
    wurzel: &Path,
    frist: Duration,
    leser: impl Fn(&Path) -> std::io::Result<Vec<u8>> + Send + Sync + 'static,
    aus_wert: impl Fn(&Value) -> Result<(String, T), String>,
) -> Result<Geladen<T>, Lesefehler> {
    let leser = Arc::new(leser);
    let ordner = eintragsordner(wurzel);
    let o = ordner.clone();
    let namen = match mit_frist_ergebnis(frist, move || -> std::io::Result<Vec<String>> {
        let mut v = Vec::new();
        for e in std::fs::read_dir(&o)? {
            v.push(e?.file_name().to_string_lossy().into_owned());
        }
        Ok(v)
    }) {
        Err(FristFehler::Abgelaufen) => return Err(Lesefehler::Frist(ordner, frist)),
        Err(FristFehler::Abgestuerzt) => return Err(Lesefehler::Abgestuerzt(ordner)),
        Ok(Err(e)) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Geladen::default()),
        Ok(Err(e)) => return Err(Lesefehler::Io(ordner, e.to_string())),
        Ok(Ok(v)) => v,
    };
    let mut namen: Vec<String> = namen
        .into_iter()
        .filter(|n| n.ends_with(".json") && !n.starts_with('~'))
        .collect();
    namen.sort();
    let mut g = Geladen::default();
    for (i, n) in namen.iter().enumerate() {
        let pfad = ordner.join(n);
        if ist_konflikt_mit(n, rechnername(), |o| namen.iter().any(|x| x == o)) {
            g.fehler.push(Lesefehler::Io(
                pfad,
                tr!(
                    "Konfliktkopie, bitte prüfen",
                    "Conflicting copy, please check"
                )
                .into(),
            ));
            continue;
        }
        let l = Arc::clone(&leser);
        let bytes = match lesen_mit(&pfad, frist, move |p| l(p)) {
            Ok(b) => b,
            Err(e @ Lesefehler::Frist(..)) => {
                g.fehler.push(e);
                let rest = namen.len() - i - 1;
                if rest > 0 {
                    g.fehler.push(Lesefehler::Io(
                        ordner.clone(),
                        trf!(
                            "{rest} weitere Dateien nicht gelesen, der Speicherort antwortet nicht",
                            "{rest} more files not read, the storage location is not responding"
                        ),
                    ));
                }
                break;
            }
            Err(e) => {
                g.fehler.push(e);
                continue;
            }
        };
        let eintrag = serde_json::from_slice::<Value>(&bytes)
            .map_err(|e| e.to_string())
            .and_then(|w| aus_wert(&w));
        match eintrag {
            Ok((id, e)) if format!("{id}.json") == *n => {
                g.staende.insert(id, crate::format::stand(&bytes));
                g.eintraege.push(e);
            }
            Ok((id, _)) => g.fehler.push(Lesefehler::Io(
                pfad,
                trf!(
                    "id „{id}“ passt nicht zum Dateinamen",
                    "id “{id}” does not match the file name"
                ),
            )),
            Err(m) => g.fehler.push(Lesefehler::Io(
                pfad,
                trf!("kein Eintrag: {m}", "not an entry: {m}"),
            )),
        }
    }
    Ok(g)
}

/// Gültiger Name für eine id, die zum Datei- oder Ordnernamen wird: nicht leer, nur
/// ASCII-Buchstaben, Ziffern, `-` und `_` (also kein `/`, `\\`, `.`, `:`, kein
/// absoluter Pfad) und kein Windows-Gerätename (`CON`, `PRN`, `AUX`, `NUL`,
/// `COM0`–`COM9`, `LPT0`–`LPT9`, ohne Rücksicht auf Groß-/Kleinschreibung).
pub fn id_gueltig(id: &str) -> bool {
    let zeichen = !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    let kopf = id.split('.').next().unwrap_or("").to_ascii_uppercase();
    let geraet = matches!(kopf.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ["COM", "LPT"].iter().any(|p| {
            kopf.strip_prefix(p)
                .is_some_and(|z| z.len() == 1 && z.as_bytes()[0].is_ascii_digit())
        });
    zeichen && !geraet
}

/// Schreibt `<wurzel>/eintraege/<id>.json`. `erwartet` ist der `stand` beim Laden, `None` ein
/// neuer Eintrag, der nichts Vorhandenes ersetzt. Liefert den neuen `stand`.
pub fn speichern_mit(
    wurzel: &Path,
    id: &str,
    wert: &Value,
    erwartet: Option<&str>,
    zeit: &str,
    umbenennen: &mut dyn FnMut(&Path, &Path) -> std::io::Result<()>,
    warten: &mut dyn FnMut(Duration),
) -> Result<String, SpeicherFehler> {
    if !id_gueltig(id) {
        return Err(SpeicherFehler::KeinSeitenpfad(trf!(
            "ungültige Eintrags-id „{}“",
            "invalid entry id “{}”",
            id
        )));
    }
    let ziel = eintragsordner(wurzel).join(format!("{}.json", id));
    let sicherung = wurzel.join("_sicherung").join("eintraege");
    let text = formatieren(wert);
    atomar_schreiben(
        &ziel,
        &sicherung,
        &text,
        Some(erwartet.unwrap_or("")),
        zeit,
        umbenennen,
        warten,
    )
    .map_err(|e| match e {
        SpeicherFehler::Konflikt { .. } if erwartet.is_none() => SpeicherFehler::EintragExistiert,
        SpeicherFehler::Konflikt { jetzt } => SpeicherFehler::EintragKonflikt { jetzt },
        e => e,
    })
}
