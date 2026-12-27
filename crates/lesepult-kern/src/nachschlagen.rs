//! Nachschlagewerk: Stichwörter, Schreibweisen und Bedeutungen auf drei Ebenen.
//!
//! - **Alle Projekte** (zum Beispiel lateinische Begriffe, gemeinsam in Nextcloud):
//!   Ordner der Einstellung `nachschlagewerk`, Standard
//!   `<Nextcloud>/Ahnenforschung/Nachschlagewerk` ([`standard_wurzel_alle`]).
//! - **Dieses Projekt:** `<daten>/_nachschlagen/`.
//! - **Ein Schreiber:** `<daten>/_nachschlagen/schreiber/<schreiber-id>/`, weil jeder
//!   anders schreibt.
//!
//! Zwei Rechner bearbeiten gleichzeitig über Nextcloud. Darum liegt **jeder Eintrag in
//! einer eigenen Datei** `<wurzel>/eintraege/<id>.json`, und **Löschen ist nur eine
//! Markierung** (`"geloescht": true`); die Datei bleibt, damit der andere Rechner
//! nichts wiederbelebt. Gespeichert wird wie eine Seite (Format von
//! [`formatieren`](crate::format::formatieren), `stand`-Prüfung, Sicherung,
//! Zwischendatei, Sperr-Wiederholung), der Kern dafür ist
//! `speichern::atomar_schreiben`. Die Sicherung liegt innerhalb derselben Wurzel:
//! `<wurzel>/_sicherung/eintraege/<id>.<zeit>.json`.
//!
//! **Kurzschrift liest nur ein Mensch:** [`wortbilder_als_nachschlag`] listet nur
//! Lesungen, die jemand getippt hat (`⟨Lesung⟩` mit Rahmen); ein ungelesenes `⟨?⟩`
//! wird nie ein Eintrag, und nichts hier schlägt Lesungen vor.
//!
//! Alles hier blockiert und gehört nicht in den Oberflächen-Thread.

use crate::auszeichnung::{ohne_auszeichnung, schlicht};
use crate::datei::{FristFehler, Lesefehler, lesen, lesen_mit, mit_frist_ergebnis};
use crate::einstellungen::AppEinstellungen;
use crate::format::formatieren;
use crate::ids::neue_id;
use crate::kurzschrift::kurz_stellen;
use crate::ort::{
    OrdnerPruefung, expanduser, ist_konflikt_mit, nextcloud_unterordner_mit, rechnername,
};
use crate::seite::Seite;
use crate::speichern::{SpeicherFehler, atomar_schreiben};
use crate::unsicher::rahmen_index;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use sha1::{Digest, Sha1};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use unicode_normalization::UnicodeNormalization;

/// Ebene des Nachschlagewerks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ebene {
    /// Für alle Projekte (Nextcloud).
    Alle,
    /// Für dieses Projekt.
    Projekt,
    /// Für einen Schreiber (seine id).
    Schreiber(String),
}

/// Ein Eintrag im Nachschlagewerk (eine Datei `eintraege/<id>.json`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Nachschlag {
    /// `"n-"` und 8 Hex-Zeichen.
    pub id: String,
    pub stichwort: String,
    /// Andere Schreibweisen, die denselben Eintrag finden.
    pub schreibweisen: Vec<String>,
    /// `"ausdruck"`, `"abkuerzung"`, `"zeichen"`, `"wortbild"` oder frei.
    pub art: String,
    pub bedeutung: String,
    pub notiz: String,
    /// Fundstellen-Kennzeichen, zum Beispiel `{"seite": "VI/SAM_9001.json", "zeile": 3}`.
    pub belege: Vec<Value>,
    /// `{"kennzeichen": …}` oder `{"datei": "bilder/n-….png"}`.
    pub bild: Option<Value>,
    /// Löschmarkierung; die Datei bleibt.
    pub geloescht: bool,
    /// Datum der letzten Änderung (frei, meist `JJJJ-MM-TT`).
    pub geaendert: String,
    /// Wer zuletzt geändert hat.
    pub von: String,
    /// Unbekannte Felder, in Dateireihenfolge, bleiben unverändert erhalten.
    pub rest: Map<String, Value>,
}

/// Bekannte Felder in der Reihenfolge der Datei; alles andere ist `rest`.
const BEKANNT: [&str; 11] = [
    "id",
    "stichwort",
    "schreibweisen",
    "art",
    "bedeutung",
    "notiz",
    "belege",
    "bild",
    "geloescht",
    "geaendert",
    "von",
];

fn text(m: &Map<String, Value>, k: &str) -> String {
    m.get(k).and_then(Value::as_str).unwrap_or("").to_owned()
}

/// Wert eines bekannten Feldes, wie ihn [`Nachschlag`] aus dem Rohwert `roh` liest
/// (falscher Typ → Standardwert, in Listen nur passende Elemente). Weicht das vom
/// Rohwert ab, bleibt der Rohwert in `rest` stehen und wird unverändert
/// zurückgeschrieben, solange das Feld nicht geändert wurde.
fn typisiert(schluessel: &str, roh: &Value) -> Value {
    match schluessel {
        "schreibweisen" => Value::Array(
            roh.as_array()
                .map(|l| l.iter().filter(|e| e.is_string()).cloned().collect())
                .unwrap_or_default(),
        ),
        "belege" => Value::Array(roh.as_array().cloned().unwrap_or_default()),
        "bild" => roh.clone(),
        "geloescht" => Value::Bool(roh.as_bool().unwrap_or(false)),
        _ => Value::String(roh.as_str().unwrap_or("").to_owned()),
    }
}

impl Nachschlag {
    /// Wert eines bekannten Feldes aus den Feldern des Eintrags.
    fn feld(&self, k: &str) -> Value {
        match k {
            "id" => json!(self.id),
            "stichwort" => json!(self.stichwort),
            "schreibweisen" => json!(self.schreibweisen),
            "art" => json!(self.art),
            "bedeutung" => json!(self.bedeutung),
            "notiz" => json!(self.notiz),
            "belege" => Value::Array(self.belege.clone()),
            "bild" => self.bild.clone().unwrap_or(Value::Null),
            "geloescht" => json!(self.geloescht),
            "geaendert" => json!(self.geaendert),
            _ => json!(self.von),
        }
    }

    /// Als JSON-Objekt: bekannte Felder in fester Reihenfolge, danach `rest`.
    /// `bild` fehlt, wenn es keins gibt. Ein Feld mit falschem Typ aus der Datei
    /// (Rohwert in `rest`) wird unverändert zurückgeschrieben, solange es nicht
    /// geändert wurde.
    pub fn zu_wert(&self) -> Value {
        let mut m = Map::new();
        for k in BEKANNT {
            let wert = self.feld(k);
            match self.rest.get(k) {
                Some(roh) if typisiert(k, roh) == wert => {
                    m.insert(k.into(), roh.clone());
                }
                _ if k == "bild" && wert.is_null() => {}
                _ => {
                    m.insert(k.into(), wert);
                }
            }
        }
        for (k, v) in &self.rest {
            if !BEKANNT.contains(&k.as_str()) {
                m.insert(k.clone(), v.clone());
            }
        }
        Value::Object(m)
    }

    /// Liest einen Eintrag; ohne `id` (oder kein Objekt) ist es kein Eintrag.
    /// Bekannte Felder mit falschem Typ gehen nicht verloren: ihr Rohwert steht in `rest`.
    pub fn aus_wert(w: &Value) -> Result<Nachschlag, String> {
        let m = w
            .as_object()
            .ok_or(tr!("kein JSON-Objekt", "not a JSON object"))?;
        let id = text(m, "id");
        if id.is_empty() {
            return Err(tr!("ohne id", "without id").into());
        }
        Ok(Nachschlag {
            id,
            stichwort: text(m, "stichwort"),
            schreibweisen: m
                .get("schreibweisen")
                .and_then(Value::as_array)
                .map(|l| {
                    l.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default(),
            art: text(m, "art"),
            bedeutung: text(m, "bedeutung"),
            notiz: text(m, "notiz"),
            belege: m
                .get("belege")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default(),
            bild: m.get("bild").filter(|b| !b.is_null()).cloned(),
            geloescht: m.get("geloescht").and_then(Value::as_bool).unwrap_or(false),
            geaendert: text(m, "geaendert"),
            von: text(m, "von"),
            rest: m
                .iter()
                // `"bild": null` zählt auch als Abweichung, sonst fiele das Feld beim Speichern weg.
                .filter(|(k, v)| {
                    !BEKANNT.contains(&k.as_str()) || typisiert(k, v) != **v || v.is_null()
                })
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
        })
    }
}

/// Ordner der Einträge einer Wurzel.
fn eintragsordner(wurzel: &Path) -> PathBuf {
    wurzel.join("eintraege")
}

/// Wurzel einer Ebene. `alle` ist der Ordner für alle Projekte (siehe
/// [`standard_wurzel_alle`]); ohne ihn gibt es die Ebene `Alle` nicht. Eine
/// Schreiber-id von der Platte, die kein gültiger Name ist (`../x`, absolut, `CON` …,
/// siehe [`id_gueltig`]), ergibt `None`, nie einen Pfad außerhalb von `daten`.
pub fn wurzel(ebene: &Ebene, daten: &Path, alle: Option<&Path>) -> Option<PathBuf> {
    match ebene {
        Ebene::Alle => alle.map(Path::to_path_buf),
        Ebene::Projekt => Some(daten.join("_nachschlagen")),
        Ebene::Schreiber(id) => {
            id_gueltig(id).then(|| daten.join("_nachschlagen").join("schreiber").join(id))
        }
    }
}

/// Wurzel für `Ebene::Alle`: die Einstellung `nachschlagewerk` (mit `~` für den
/// Heimordner), sonst `<Nextcloud>/Ahnenforschung/Nachschlagewerk` unter `heim`, aber
/// nur, wenn es den Ordner gibt (`Ok(None)` sonst). Antwortet die Nextcloud nicht
/// innerhalb `frist` (Standard der App 20 s), ist das ein Fehler und nicht „kein
/// Ordner“. Blockiert bis dahin.
pub fn standard_wurzel_alle(
    einstellungen: &AppEinstellungen,
    heim: &Path,
    frist: Duration,
) -> Result<Option<PathBuf>, Lesefehler> {
    standard_wurzel_alle_mit(einstellungen, heim, frist, Arc::new(|p: &Path| p.is_dir()))
}

/// Wie [`standard_wurzel_alle`], mit eigener Ordnerprüfung (für Tests).
pub fn standard_wurzel_alle_mit(
    einstellungen: &AppEinstellungen,
    heim: &Path,
    frist: Duration,
    ist_ordner: OrdnerPruefung,
) -> Result<Option<PathBuf>, Lesefehler> {
    if let Some(p) = &einstellungen.nachschlagewerk {
        return Ok(Some(expanduser(&p.to_string_lossy(), heim)));
    }
    nextcloud_unterordner_mit(
        heim,
        &["Ahnenforschung", "Nachschlagewerk"],
        frist,
        ist_ordner,
    )
    .map_err(|_| Lesefehler::Frist(heim.to_path_buf(), frist))
}

/// Ergebnis von [`laden`].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Geladen {
    /// Lesbare Einträge, nach Dateiname sortiert (auch gelöschte).
    pub eintraege: Vec<Nachschlag>,
    /// Dateien, die nicht gelesen werden konnten (der Eintrag fehlt dann). Die
    /// Oberfläche muss sie anzeigen.
    pub fehler: Vec<Lesefehler>,
    /// `stand` jeder gelesenen Datei (id → erste 16 Hex-Zeichen von SHA-1 der Bytes):
    /// die Erwartung des nächsten [`speichern`] dieses Eintrags.
    pub staende: std::collections::BTreeMap<String, String>,
}

/// Lädt alle Einträge einer Wurzel. Eine kaputte, unlesbare oder fremd benannte Datei
/// (auch eine Nextcloud-Konfliktkopie) lässt nur ihren Eintrag fehlen und steht in
/// `fehler`; Zwischendateien (`~…`) und Dateien ohne `.json` werden still übergangen.
/// `Err` nur, wenn der Ordner selbst nicht gelesen werden konnte; eine fehlende Wurzel
/// ist kein Fehler (noch nichts angelegt). `frist` gilt für den Ordner und für jede
/// Datei. Läuft die Frist einer Datei ab, wird nicht weiter gelesen: die übrigen
/// Dateien stehen als ein Fehler in `fehler`.
pub fn laden(wurzel: &Path, frist: Duration) -> Result<Geladen, Lesefehler> {
    laden_mit(wurzel, frist, |p| std::fs::read(p))
}

/// Wie [`laden`], aber mit eigener Leseart für die Dateien (für Tests mit hängendem
/// Lesen, wie [`crate::datei::lesen_mit`]).
pub fn laden_mit(
    wurzel: &Path,
    frist: Duration,
    leser: impl Fn(&Path) -> std::io::Result<Vec<u8>> + Send + Sync + 'static,
) -> Result<Geladen, Lesefehler> {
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
            .and_then(|w| Nachschlag::aus_wert(&w));
        match eintrag {
            Ok(e) if format!("{}.json", e.id) == *n => {
                g.staende.insert(e.id.clone(), crate::format::stand(&bytes));
                g.eintraege.push(e);
            }
            Ok(e) => g.fehler.push(Lesefehler::Io(
                pfad,
                trf!(
                    "id „{}“ passt nicht zum Dateinamen",
                    "id “{}” does not match the file name",
                    e.id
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

/// Speichert einen Eintrag nach `<wurzel>/eintraege/<id>.json` und liefert den neuen
/// `stand`. `erwartet` ist der `stand`, mit dem der Eintrag geladen wurde; `None`
/// heißt „neuer Eintrag“: die Datei darf noch nicht da sein (anders als bei Seiten gibt
/// es hier kein Speichern ohne Prüfung, damit nie ein fremder Eintrag überschrieben
/// wird; gibt es die Datei doch, ist es [`SpeicherFehler::EintragExistiert`]). Hat sich
/// die Datei geändert, ist es [`SpeicherFehler::EintragKonflikt`] mit dem `stand` auf der Platte.
/// Die vorige Fassung geht nach `<wurzel>/_sicherung/eintraege/<id>.<zeit>.json`.
/// `zeit` ist `JJJJMMTT-HHMMSS`.
pub fn speichern(
    wurzel: &Path,
    n: &Nachschlag,
    erwartet: Option<&str>,
    zeit: &str,
) -> Result<String, SpeicherFehler> {
    speichern_mit(
        wurzel,
        n,
        erwartet,
        zeit,
        &mut |von, nach| std::fs::rename(von, nach),
        &mut |d| std::thread::sleep(d),
    )
}

/// Wie [`speichern`], mit austauschbarem Umbenennen und Warten (für Tests).
pub fn speichern_mit(
    wurzel: &Path,
    n: &Nachschlag,
    erwartet: Option<&str>,
    zeit: &str,
    umbenennen: &mut dyn FnMut(&Path, &Path) -> std::io::Result<()>,
    warten: &mut dyn FnMut(Duration),
) -> Result<String, SpeicherFehler> {
    if !id_gueltig(&n.id) {
        return Err(SpeicherFehler::KeinSeitenpfad(trf!(
            "ungültige Eintrags-id „{}“",
            "invalid entry id “{}”",
            n.id
        )));
    }
    let ziel = eintragsordner(wurzel).join(format!("{}.json", n.id));
    let sicherung = wurzel.join("_sicherung").join("eintraege");
    let text = formatieren(&n.zu_wert());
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

/// Ein Schreiber mit den Seiten, die er geschrieben hat.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(default)]
pub struct Schreiber {
    pub id: String,
    pub name: String,
    pub seiten: Vec<Seitenbereich>,
}

/// Seitenbereich eines Schreibers: Ordner und Dateinamen von … bis (ohne `.json`,
/// beide Enden eingeschlossen; fehlende Grenze = offen).
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(default)]
pub struct Seitenbereich {
    pub ordner: Option<String>,
    pub von: Option<String>,
    pub bis: Option<String>,
}

/// Liest `<daten>/_nachschlagen/schreiber.json`; fehlt die Datei, gibt es keine Schreiber.
pub fn schreiber_laden(daten: &Path, frist: Duration) -> Result<Vec<Schreiber>, Lesefehler> {
    let pfad = daten.join("_nachschlagen").join("schreiber.json");
    match lesen(&pfad, frist) {
        Err(Lesefehler::Fehlt(_)) => Ok(Vec::new()),
        Err(e) => Err(e),
        Ok(b) => serde_json::from_slice(&b)
            .map_err(|e| Lesefehler::Io(pfad, trf!("kein JSON: {e}", "not JSON: {e}"))),
    }
}

/// Pfad von `schreiber.json`.
fn schreiber_datei(daten: &Path) -> PathBuf {
    daten.join("_nachschlagen").join("schreiber.json")
}

/// Liest `schreiber.json` roh (zum Ändern mit [`schreiber_zuordnen`]): die Liste, wie sie in
/// der Datei steht, und ihr `stand` (`""` ohne Datei; dann ist die Liste leer).
pub fn schreiber_roh_laden(daten: &Path, frist: Duration) -> Result<(Value, String), Lesefehler> {
    let pfad = schreiber_datei(daten);
    match lesen(&pfad, frist) {
        Err(Lesefehler::Fehlt(_)) => Ok((Value::Array(Vec::new()), String::new())),
        Err(e) => Err(e),
        Ok(b) => {
            let w: Value = serde_json::from_slice(&b).map_err(|e| {
                Lesefehler::Io(pfad.clone(), trf!("kein JSON: {e}", "not JSON: {e}"))
            })?;
            if !w.is_array() {
                return Err(Lesefehler::Io(
                    pfad,
                    tr!("keine Liste", "not a list").into(),
                ));
            }
            Ok((w, crate::format::stand(&b)))
        }
    }
}

/// Die Schreiber aus der rohen Liste ([`schreiber_roh_laden`]).
pub fn schreiber_aus_roh(roh: &Value) -> Result<Vec<Schreiber>, String> {
    serde_json::from_value(roh.clone()).map_err(|e| e.to_string())
}

/// Ordnet die Seiten `rels` (`<Ordner>/<Name>.json`) dem Schreiber `id` zu: je Ordner ein
/// Bereich von der ersten bis zur letzten Seite (nach Dateinamen wie in
/// [`schreiber_der_seite`]). Gibt es den Schreiber nicht, entsteht er mit `name`. Ein
/// anderer Schreiber verliert nur Bereiche, die genau eine dieser Seiten sind (so lässt
/// sich eine einzelne Seite umhängen); alles andere in der Liste, auch unbekannte Felder,
/// bleibt. `false`, wenn die id ungültig ist ([`id_gueltig`]) oder nichts zu tun war.
pub fn schreiber_zuordnen(roh: &mut Value, rels: &[String], id: &str, name: &str) -> bool {
    if !id_gueltig(id) || rels.is_empty() {
        return false;
    }
    if !roh.is_array() {
        *roh = Value::Array(Vec::new());
    }
    let Some(liste) = roh.as_array_mut() else {
        return false;
    };
    // Je Ordner: erste und letzte Seite.
    let mut bereiche: Vec<(String, String, String)> = Vec::new();
    for rel in rels {
        let rel = rel.replace('\\', "/");
        let (ordner, datei) = rel.rsplit_once('/').unwrap_or(("", &rel));
        let name = datei.strip_suffix(".json").unwrap_or(datei).to_owned();
        match bereiche.iter_mut().find(|(o, ..)| o == ordner) {
            Some((_, von, bis)) => {
                if vergleich(&name, von).is_lt() {
                    *von = name.clone();
                }
                if vergleich(&name, bis).is_gt() {
                    *bis = name;
                }
            }
            None => bereiche.push((ordner.to_owned(), name.clone(), name)),
        }
    }
    let einzeln = |b: &Value| -> bool {
        let o = b.get("ordner").and_then(Value::as_str).unwrap_or("");
        let von = b.get("von").and_then(Value::as_str);
        von.is_some()
            && von == b.get("bis").and_then(Value::as_str)
            && bereiche
                .iter()
                .any(|(bo, bv, bb)| bo == o && bv == bb && Some(bv.as_str()) == von)
    };
    let mut geaendert = false;
    for sch in liste.iter_mut() {
        if sch.get("id").and_then(Value::as_str) == Some(id) {
            continue;
        }
        if let Some(seiten) = sch.get_mut("seiten").and_then(Value::as_array_mut) {
            let vorher = seiten.len();
            seiten.retain(|b| !einzeln(b));
            geaendert |= seiten.len() != vorher;
        }
    }
    let pos = match liste
        .iter()
        .position(|sch| sch.get("id").and_then(Value::as_str) == Some(id))
    {
        Some(i) => i,
        None => {
            liste.push(json!({"id": id, "name": name, "seiten": []}));
            geaendert = true;
            liste.len() - 1
        }
    };
    let sch = &mut liste[pos];
    let Some(o) = sch.as_object_mut() else {
        return geaendert;
    };
    if !o.get("seiten").is_some_and(Value::is_array) {
        o.insert("seiten".into(), Value::Array(Vec::new()));
    }
    if let Some(seiten) = o.get_mut("seiten").and_then(Value::as_array_mut) {
        for (ordner, von, bis) in bereiche {
            let neu = json!({"ordner": ordner, "von": von, "bis": bis});
            if !seiten.contains(&neu) {
                seiten.push(neu);
                geaendert = true;
            }
        }
    }
    geaendert
}

/// Neue Schreiber-id aus einem Namen: Kleinbuchstaben, Ziffern und `-` („Anna Muster“ →
/// `anna-muster`, Umlaute umschrieben); nicht in `vergeben`, sonst mit `-2`, `-3` … Ohne
/// brauchbares Zeichen `schreiber`.
pub fn schreiber_id(name: &str, vergeben: &[String]) -> String {
    let mut basis = String::new();
    for c in name.trim().to_lowercase().chars() {
        match c {
            'ä' => basis.push_str("ae"),
            'ö' => basis.push_str("oe"),
            'ü' => basis.push_str("ue"),
            'ß' => basis.push_str("ss"),
            c if c.is_ascii_alphanumeric() => basis.push(c),
            _ if !basis.is_empty() && !basis.ends_with('-') => basis.push('-'),
            _ => {}
        }
    }
    let basis = basis.trim_end_matches('-');
    let basis = if id_gueltig(basis) {
        basis
    } else {
        "schreiber"
    };
    let mut id = basis.to_owned();
    let mut n = 2;
    while vergeben.contains(&id) {
        id = format!("{basis}-{n}");
        n += 1;
    }
    id
}

/// Schreibt `schreiber.json` (Format, `stand`-Prüfung, Sicherung nach
/// `<daten>/_nachschlagen/_sicherung/`, Zwischendatei wie eine Seite). `erwartet` ist der
/// `stand` beim Laden (`""`: es gab noch keine Datei); hat sich die Datei geändert, ist es
/// [`SpeicherFehler::Konflikt`]. Liefert den neuen `stand`.
pub fn schreiber_speichern(
    daten: &Path,
    roh: &Value,
    erwartet: &str,
    zeit: &str,
) -> Result<String, SpeicherFehler> {
    let ziel = schreiber_datei(daten);
    let sicherung = daten.join("_nachschlagen").join("_sicherung");
    atomar_schreiben(
        &ziel,
        &sicherung,
        &formatieren(roh),
        Some(erwartet),
        zeit,
        &mut |von, nach| std::fs::rename(von, nach),
        &mut |d| std::thread::sleep(d),
    )
}

/// Zerlegt `SAM_9003` in Text und Endzahl.
fn name_zahl(s: &str) -> (&str, Option<u64>) {
    let ziffern = s.chars().rev().take_while(char::is_ascii_digit).count();
    let (kopf, zahl) = s.split_at(s.len() - ziffern);
    (kopf, zahl.parse().ok())
}

/// Ordnet Dateinamen: gleicher Text davor, dann nach Zahl; sonst nach Zeichenfolge.
fn vergleich(a: &str, b: &str) -> std::cmp::Ordering {
    match (name_zahl(a), name_zahl(b)) {
        ((ka, Some(za)), (kb, Some(zb))) if ka == kb => za.cmp(&zb),
        _ => a.cmp(b),
    }
}

fn im_bereich(b: &Seitenbereich, ordner: &str, name: &str) -> bool {
    if b.ordner.as_deref().is_some_and(|o| o != ordner) {
        return false;
    }
    let ab = b.von.as_deref().is_none_or(|v| vergleich(name, v).is_ge());
    let bis = b.bis.as_deref().is_none_or(|v| vergleich(name, v).is_le());
    ab && bis
}

/// Ids der Schreiber einer Seite. Hat die Seite ein Feld `schreiber` (Liste von ids),
/// gilt es und geht vor; sonst alle Schreiber, in deren Seitenbereich `rel`
/// (`<Ordner>/<Name>.json`) fällt.
pub fn schreiber_der_seite(liste: &[Schreiber], rel: &str, s: &Seite) -> Vec<String> {
    if let Some(feld) = s.doc().get("schreiber").and_then(Value::as_array) {
        return feld
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect();
    }
    let rel = rel.replace('\\', "/");
    let (ordner, datei) = rel.rsplit_once('/').unwrap_or(("", &rel));
    let name = datei.strip_suffix(".json").unwrap_or(datei);
    liste
        .iter()
        .filter(|sch| sch.seiten.iter().any(|b| im_bereich(b, ordner, name)))
        .map(|sch| sch.id.clone())
        .collect()
}

/// Vergleichsform: ohne Auszeichnung, klein, Unicode-NFC.
fn schluessel(s: &str) -> String {
    schlicht(s).nfc().collect()
}

/// Rang der Ebene in der Ergebnisliste: Schreiber, Projekt, Alle.
fn rang(e: &Ebene) -> u8 {
    match e {
        Ebene::Schreiber(_) => 0,
        Ebene::Projekt => 1,
        Ebene::Alle => 2,
    }
}

/// Schlägt `wort` nach. Verglichen wird ohne Auszeichnung (`[?dto]` = `dto`), ohne
/// Groß-/Kleinschreibung und in Unicode-NFC, gegen `stichwort` und `schreibweisen`.
/// Die Treffer kommen nach Ebenen geordnet (Schreiber, Projekt, Alle; innerhalb
/// einer Ebene in Listenreihenfolge); gelöschte Einträge nie.
pub fn nachschlagen<'a>(
    ebenen: &'a [(Ebene, Vec<Nachschlag>)],
    wort: &str,
) -> Vec<(&'a Ebene, &'a Nachschlag)> {
    let w = schluessel(wort);
    if w.is_empty() {
        return Vec::new();
    }
    let mut treffer: Vec<(&Ebene, &Nachschlag)> = ebenen
        .iter()
        .flat_map(|(e, l)| l.iter().map(move |n| (e, n)))
        .filter(|(_, n)| {
            !n.geloescht
                && std::iter::once(&n.stichwort)
                    .chain(&n.schreibweisen)
                    .any(|s| schluessel(s) == w)
        })
        .collect();
    treffer.sort_by_key(|(e, _)| rang(e));
    treffer
}

/// Neuer Eintrag aus einer Auswahl: Stichwort ohne Auszeichnung, ein Beleg (wenn ein
/// Kennzeichen da ist), `von` ist bei Ebene Schreiber dessen id. Gespeichert wird
/// noch nichts; `geaendert` setzt der Aufrufer.
pub fn aus_auswahl(text: &str, kennzeichen: Option<Value>, ebene: &Ebene) -> Nachschlag {
    Nachschlag {
        id: neue_id("n-"),
        stichwort: ohne_auszeichnung(text),
        belege: kennzeichen.into_iter().collect(),
        von: match ebene {
            Ebene::Schreiber(id) => id.clone(),
            _ => String::new(),
        },
        ..Nachschlag::default()
    }
}

/// Feste id aus einem Namensraum und einem Schlüssel, damit der Adapter bei jedem
/// Aufruf dieselben ids liefert.
fn feste_id(raum: &str, schluessel: &str) -> String {
    let h = Sha1::digest(format!("{raum}\u{0}{schluessel}").as_bytes());
    let hex: String = h.iter().take(4).map(|b| format!("{b:02x}")).collect();
    format!("n-{hex}")
}

fn erstes_text(o: &Map<String, Value>, namen: &[&str]) -> String {
    namen
        .iter()
        .filter_map(|k| o.get(*k).and_then(Value::as_str))
        .find(|s| !s.is_empty())
        .unwrap_or("")
        .to_owned()
}

/// `glossar.json` (Liste von `{"id", "zeichen" oder "name", "bedeutung" oder
/// "beschreibung", …}`) als Einträge der Projekt-Ebene mit `art: "zeichen"`. Nur
/// lesen: das Glossar wird nie verändert, die ids sind aus der Glossar-id abgeleitet
/// und bleiben bei jedem Aufruf gleich (ohne Glossar-id aus Stelle in der Liste
/// und Zeichen, damit sie sich unterscheiden). Die Glossar-id steht als Feld `glossar` im Rest.
pub fn glossar_als_nachschlag(glossar: &Value) -> Vec<Nachschlag> {
    glossar
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(i, g)| Some((i, g.as_object()?)))
        .filter_map(|(i, g)| {
            let gid = erstes_text(g, &["id"]);
            let stichwort = erstes_text(g, &["zeichen", "name", "id"]);
            if gid.is_empty() && stichwort.is_empty() {
                return None;
            }
            let mut rest = Map::new();
            rest.insert("glossar".into(), json!(gid));
            Some(Nachschlag {
                // Ohne Glossar-id gilt Stelle in der Liste und Zeichen.
                id: if gid.is_empty() {
                    feste_id("glossar", &format!("{i}:{stichwort}"))
                } else {
                    feste_id("glossar", &gid)
                },
                stichwort,
                art: "zeichen".into(),
                bedeutung: erstes_text(g, &["bedeutung", "beschreibung"]),
                rest,
                ..Nachschlag::default()
            })
        })
        .collect()
}

/// Hat ein Mensch diese Lesung bestätigt? `aufgeloest`-Beleg mit `von: "Prüfer"` und
/// genau dieser Lesung (auch mit `⟨⟩` geschrieben).
pub(crate) fn aufgeloest_von_pruefer(z: &Map<String, Value>, lesung: &str) -> bool {
    z.get("aufgeloest")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
        .any(|b| {
            b.get("von").and_then(Value::as_str) == Some("Prüfer")
                && b.get("lesung").and_then(Value::as_str).map(|t| {
                    t.trim()
                        .trim_start_matches('⟨')
                        .trim_end_matches('⟩')
                        .trim()
                }) == Some(lesung)
        })
}

/// Von Menschen gelesene Kurzschrift-Wortbilder als Einträge mit `art: "wortbild"`,
/// ein Eintrag je Lesung mit einem Beleg je Vorkommen (`{"seite", "zeile", "nr"}`;
/// `nr` zählt die Kurzschriftstellen der Zeile).
///
/// Projektregel: Software liest Kurzschrift nie und schlägt keine Lesungen vor. Ein
/// `⟨Lesung⟩` mit Rahmen gilt darum nur dann als gelesen, wenn ein menschliches Signal
/// vorliegt: der Rahmen hat `quelle: "pruefer"`, oder `aufgeloest` hat einen Beleg mit
/// `von: "Prüfer"` und genau dieser Lesung. Ein Rahmen mit `quelle: "auto"` genügt
/// nicht (es kann eine ältere Lesung eines Agenten sein). Der Rahmen wird wie in
/// `unsicher::rahmen_index` zugeordnet (gleiche `nr` und gleiche `stelle`). Ein
/// ungelesenes `⟨?⟩`, eine unsichere Stelle `[?⟨…⟩]` oder ein Wortbild ohne Rahmen
/// wird nie ein Eintrag. Gemeint sind Einträge der Schreiber-Ebene; welcher Schreiber,
/// ergibt [`schreiber_der_seite`] aus `belege[..]["seite"]` (`von` bleibt leer). Nur lesen.
pub fn wortbilder_als_nachschlag(bestand: &[(String, Seite)]) -> Vec<Nachschlag> {
    wortbilder_als_nachschlag_von(bestand.iter().map(|(r, s)| (r.as_str(), s)))
}

/// Wie [`wortbilder_als_nachschlag`], ohne die Seiten zu kopieren (die App reicht ihren
/// Suchbestand als Verweise herein).
pub fn wortbilder_als_nachschlag_von<'a>(
    bestand: impl IntoIterator<Item = (&'a str, &'a Seite)>,
) -> Vec<Nachschlag> {
    let mut aus: Vec<Nachschlag> = Vec::new();
    for (rel, seite) in bestand {
        for i in 0..seite.zeilen_anzahl() {
            let Some(z) = seite.zeile(i) else { continue };
            let stellen = kurz_stellen(z);
            let n = z.get("n").and_then(Value::as_i64).unwrap_or(0);
            for st in &stellen {
                let Some(lesung) = menschliche_lesung(z, &stellen, st) else {
                    continue;
                };
                let beleg = json!({"seite": rel, "zeile": n, "nr": st.nr});
                match aus.iter_mut().find(|e| e.stichwort == lesung) {
                    Some(e) => e.belege.push(beleg),
                    None => aus.push(Nachschlag {
                        id: feste_id("wortbild", &lesung),
                        stichwort: lesung,
                        art: "wortbild".into(),
                        bild: Some(json!({"kennzeichen": beleg.clone()})),
                        belege: vec![beleg],
                        ..Nachschlag::default()
                    }),
                }
            }
        }
    }
    aus
}

/// Die Lesung eines Menschen für die Kurzschrift-Stelle `st` der Zeile `z` (`stellen` =
/// [`kurz_stellen`] der Zeile), nach derselben Regel wie [`wortbilder_als_nachschlag`]:
/// nur ein `⟨Lesung⟩` mit Rahmen und menschlichem Signal (Rahmen `quelle: "pruefer"` oder
/// `aufgeloest`-Beleg `von: "Prüfer"` mit genau dieser Lesung). Eine unsichere Stelle
/// `[?…]`, ein `⟨?⟩` oder eine Lesung ohne menschliches Signal ergibt `None`: was die
/// Maschine dort geschrieben hat, wird nie als Lesung gezeigt oder gesucht.
pub fn menschliche_lesung(
    z: &Map<String, Value>,
    stellen: &[crate::kurzschrift::KurzStelle],
    st: &crate::kurzschrift::KurzStelle,
) -> Option<String> {
    let lesung = st
        .stelle
        .strip_prefix('⟨')
        .and_then(|t| t.strip_suffix('⟩'))
        .map(str::trim)
        .filter(|t| !t.is_empty() && *t != "?")?;
    // R94: steckt in der Lesung eine Kurzschrift-Stelle der Maschine (`⟨Pate [?…]⟩`),
    // ist sie keine reine Lesung eines Menschen.
    if crate::kurzschrift::klammern(z)
        .iter()
        .any(|k| k.kurz && st.start <= k.start && k.ende <= st.ende)
    {
        return None;
    }
    let ri = rahmen_index(z, st, stellen)?;
    let pruefer = z["kurzschrift_rahmen"][ri]
        .get("quelle")
        .and_then(Value::as_str)
        == Some("pruefer");
    (pruefer || aufgeloest_von_pruefer(z, lesung)).then(|| lesung.to_owned())
}

/// Pfad der Bilddatei eines Eintrags (`bild.datei`, relativ zur Wurzel seiner Ebene).
/// `Ok(None)`, wenn der Eintrag keine Bilddatei hat (auch bei `{"kennzeichen": …}`).
/// `Err`, wenn der Name aus der Wurzel hinausführt oder kein schlichter relativer Pfad
/// ist (absolut, Laufwerk, `..`, `\\`, leer): solche Dateien werden nie geöffnet oder
/// gelesen; der Text ist für die Anzeige.
pub fn bild_pfad(wurzel: &Path, n: &Nachschlag) -> Result<Option<PathBuf>, String> {
    let Some(datei) = n.bild.as_ref().and_then(|b| b.get("datei")) else {
        return Ok(None);
    };
    let name = datei.as_str().unwrap_or("");
    let teile: Vec<&str> = name.split('/').collect();
    let gut = !name.is_empty()
        && !name.contains('\\')
        && !name.contains(':')
        && !name.contains('\0')
        && teile
            .iter()
            .all(|t| !t.is_empty() && *t != "." && *t != "..");
    if !gut {
        return Err(trf!(
            "Bilddatei „{name}“ liegt nicht im Nachschlagewerk und wird nicht geöffnet",
            "Image file “{name}” is not in the reference and is not opened"
        ));
    }
    let mut p = wurzel.to_path_buf();
    for t in teile {
        p.push(t);
    }
    Ok(Some(p))
}
