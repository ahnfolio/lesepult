//! Speichern einer Seite mit Konfliktschutz, Sicherung und Sperr-Wiederholung,
//! gleich wie `speichern` in `pruefen.py` (Zweig `projekte-diktat`; Zeilenangaben
//! beziehen sich auf diese Datei).
//!
//! Alles hier blockiert und gehört nicht in den Oberflächen-Thread; der Aufrufer
//! legt es in eine Aufgabe (`task::blockierend`). Einen Fristmantel (`mit_frist`)
//! gibt es hier absichtlich nicht, weil Python auch keinen hat.
//!
//! **Eine Seite aus einem Lesefehler wird nie geschrieben:** [`Seite`] hat nur den
//! Konstruktor `Seite::aus_bytes` (das Feld ist privat), eine nicht lesbare Datei
//! ergibt also gar keine `Seite`. Hat jemand über `doc_mut` die `zeilen`-Liste
//! entfernt, lehnt `speichern` ab, bevor es etwas anfasst.

use crate::format::{formatieren, stand, stand_datei};
use crate::ort::{Projekt, ist_seite, seitendateien};
use crate::seite::Seite;
use serde_json::Value;
use sha1::{Digest, Sha1};
use std::collections::BTreeSet;
use std::io::{ErrorKind, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

/// Fehler beim Speichern. Die Texte sind die von `pruefen.py`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SpeicherFehler {
    /// Die Datei hat sich seit dem Laden geändert (pruefen.py:150, `Konflikt`).
    /// `jetzt` ist der aktuelle `stand` der Datei auf der Platte.
    #[error("{}", tr!("Die Seite wurde inzwischen anderswo geändert (andere App, anderer Rechner oder Werkzeug). Bitte neu laden.", "The page has been changed elsewhere in the meantime (another app, another computer or a tool). Please reload."))]
    Konflikt { jetzt: String },
    /// Ein Nachschlag-Eintrag wurde inzwischen anderswo geändert.
    #[error("{}", tr!("Der Eintrag wurde inzwischen anderswo geändert (andere App oder anderer Rechner). Bitte neu laden.", "The entry has been changed elsewhere in the meantime (another app or another computer). Please reload."))]
    EintragKonflikt { jetzt: String },
    /// Ein neuer Nachschlag-Eintrag hat eine id, die es schon gibt.
    #[error("{}", tr!("Einen Eintrag mit dieser id gibt es schon. Bitte neu laden.", "An entry with this id already exists. Please reload."))]
    EintragExistiert,
    /// Nach 25 Versuchen noch gesperrt (pruefen.py:174).
    #[error("{}", tr!("Die Datei ist gerade gesperrt (eine andere App synchronisiert vermutlich gerade). Die App versucht es gleich noch einmal.", "The file is locked right now (another app is probably synchronizing it). The app will try again in a moment."))]
    Gesperrt,
    /// Kein Abschriftpfad. Der Text ist Pythons Meldung: „Pfad außerhalb“
    /// (`innerhalb`, pruefen.py:45) oder „kein Abschriftpfad“ (pruefen.py:148).
    #[error("{0}")]
    KeinSeitenpfad(String),
    /// Sonstiger Fehler beim Lesen oder Schreiben (in Python ein `OSError`).
    #[error("{0}")]
    Io(String),
}

impl From<std::io::Error> for SpeicherFehler {
    fn from(e: std::io::Error) -> Self {
        SpeicherFehler::Io(e.to_string())
    }
}

/// Win32-Fehlercodes, die CPython unter Windows zu `PermissionError` macht
/// (`winerror_to_errno`: ERROR_ACCESS_DENIED 5 und 19..=36, darunter
/// ERROR_SHARING_VIOLATION 32 und ERROR_LOCK_VIOLATION 33). Rust bildet nur 5 auf
/// `PermissionDenied` ab.
pub fn ist_windows_sperrcode(code: i32) -> bool {
    code == 5 || (19..=36).contains(&code)
}

/// Ist das ein Fehler, bei dem Python (`except PermissionError`, pruefen.py:170)
/// wiederholt? `PermissionDenied`, unter Windows zusätzlich die Codes aus
/// [`ist_windows_sperrcode`]; so hält ein offen haltender Nextcloud-Client oder
/// Virenscanner (32/33) das Speichern nicht sofort auf.
pub fn ist_sperre(e: &std::io::Error) -> bool {
    e.kind() == ErrorKind::PermissionDenied
        || (cfg!(windows) && e.raw_os_error().is_some_and(ist_windows_sperrcode))
}

/// Zahl der Umbenenn-Versuche (pruefen.py:167, `range(25)`).
const VERSUCHE: u32 = 25;

/// Benennt `von` in `nach` um und wiederholt das bei einer Sperre ([`ist_sperre`]) bis zu 25
/// Mal, mit Pausen von 0,2 s + n·0,05 s (zusammen etwa 20 s). Der eine Weg für alles, was
/// die App über eine Zwischendatei schreibt: Seiten, Einträge, Notablage, Einstellungen,
/// Arbeitskopien, Export. Bleibt es gesperrt, kommt der letzte Fehler zurück; jeder andere
/// Fehler sofort. Umbenennen und Warten sind für Tests austauschbar.
pub(crate) fn umbenennen_wiederholt(
    von: &Path,
    nach: &Path,
    umbenennen: &mut dyn FnMut(&Path, &Path) -> std::io::Result<()>,
    warten: &mut dyn FnMut(Duration),
) -> std::io::Result<()> {
    let mut versuch = 0;
    loop {
        match umbenennen(von, nach) {
            Err(e) if ist_sperre(&e) && versuch < VERSUCHE - 1 => {
                warten(Duration::from_secs_f64(0.2 + f64::from(versuch) * 0.05));
                versuch += 1;
            }
            ergebnis => return ergebnis,
        }
    }
}

/// Eine Sperre ([`ist_sperre`]) als Fehler mit verständlichem Text, alles andere unverändert.
pub(crate) fn sperre_benennen(e: std::io::Error) -> std::io::Error {
    if ist_sperre(&e) {
        std::io::Error::new(
            ErrorKind::PermissionDenied,
            tr!(
                "Die Datei ist gerade gesperrt (eine andere App benutzt sie vermutlich gerade)",
                "The file is locked right now (another app is probably using it)"
            ),
        )
    } else {
        e
    }
}

/// Pfad ohne `.`/`..` und mit aufgelösten Verknüpfungen, auch wenn er (teilweise)
/// nicht existiert (wie `Path.resolve()`, nicht streng): der längste vorhandene
/// Vorfahr wird aufgelöst, der Rest angehängt. Unter Windows ohne `\\?\` davor (`dunce`).
fn aufloesen(p: &Path) -> PathBuf {
    let mut norm = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                norm.pop();
            }
            a => norm.push(a.as_os_str()),
        }
    }
    let mut rest = Vec::new();
    let mut kopf = norm.clone();
    loop {
        if let Ok(k) = dunce::canonicalize(&kopf) {
            let mut aus = k;
            aus.extend(rest.iter().rev());
            return aus;
        }
        match (kopf.file_name().map(ToOwned::to_owned), kopf.parent()) {
            (Some(n), Some(pa)) => {
                rest.push(n);
                kopf = pa.to_path_buf();
            }
            _ => return norm,
        }
    }
}

/// `innerhalb` (pruefen.py:40): `rel` unter `basis` auflösen. Die Basis wird selbst
/// aufgelöst, damit ein verknüpfter Datenordner geht. `None` bei Pfaden außerhalb.
fn innerhalb(basis: &Path, rel: &str) -> Option<(PathBuf, PathBuf)> {
    let basis = aufloesen(basis);
    let p = aufloesen(&basis.join(rel));
    (p != basis && p.starts_with(&basis)).then_some((basis, p))
}

/// Ziel einer Seite prüfen wie pruefen.py:146-148: erst `innerhalb`, dann `ist_seite`.
/// Liefert (aufgelöste Datenbasis, Zieldatei).
pub(crate) fn ziel_pruefen(p: &Projekt, rel: &str) -> Result<(PathBuf, PathBuf), SpeicherFehler> {
    let (basis, ziel) = innerhalb(&p.daten, rel).ok_or_else(|| {
        SpeicherFehler::KeinSeitenpfad(tr!("Pfad außerhalb", "Path outside").into())
    })?;
    if !ist_seite(p, rel) {
        return Err(SpeicherFehler::KeinSeitenpfad(
            tr!("kein Abschriftpfad", "not a transcription path").into(),
        ));
    }
    Ok((basis, ziel))
}

/// Ordner der Sicherung zu einer Zieldatei (pruefen.py:153: `SICHERUNG / ziel.parent
/// relativ zu DATEN`).
fn sicherungsordner(p: &Projekt, basis: &Path, ziel: &Path) -> PathBuf {
    let rel = ziel
        .parent()
        .and_then(|d| d.strip_prefix(basis).ok())
        .unwrap_or(Path::new(""));
    p.sicherung().join(rel)
}

/// Speichert `seite` nach `rel`. Blockiert bei gesperrter Datei bis zu 25 Versuche
/// mit Pausen von 0,2 s + n·0,05 s (24 Pausen, zusammen etwa 20 s).
///
/// Ablauf wie `_speichern` (pruefen.py:143): Pfad prüfen, bei `erwartet = Some(..)` den
/// `stand` der Datei vergleichen (fehlende Datei hat `""`), vorhandene Datei nach
/// `_sicherung/<Ordner>/<Name>.<zeit>.json` kopieren, in `~lesepult-<zufall>.tmp` im
/// Zielordner schreiben, umbenennen, neuen `stand` zurückgeben. `zeit` ist
/// `JJJJMMTT-HHMMSS`. Bewusste Abweichung von Python (pruefen.py:180): der
/// zurückgegebene `stand` wird aus den geschriebenen Bytes berechnet, die Datei wird
/// nicht neu gelesen. Hält Nextcloud die frische Datei kurz gesperrt, würde ein
/// geglücktes Speichern sonst als Fehler gemeldet; und schriebe jemand Fremdes genau
/// jetzt, würde dessen `stand` die nächste Konfliktprüfung stummschalten. Ist eine
/// Sicherung gleichen Namens schon da (zwei Speichervorgänge in einer Sekunde), wird
/// sie nicht überschrieben, sondern es folgt `.2.json`, `.3.json` … (Abweichung von
/// `copy2`, damit die erste Fassung erhalten bleibt). Die Sperre `ort.SPERRE` von
/// Python braucht es hier nicht: ein `Projekt` ist ein unveränderlicher Wert.
pub fn speichern(
    p: &Projekt,
    rel: &str,
    seite: &Seite,
    erwartet: Option<&str>,
    zeit: &str,
) -> Result<String, SpeicherFehler> {
    speichern_mit(
        p,
        rel,
        seite,
        erwartet,
        zeit,
        &mut |von, nach| std::fs::rename(von, nach),
        &mut |d| std::thread::sleep(d),
    )
}

static ZAEHLER: AtomicU64 = AtomicU64::new(0);

/// Zufallsteil für Zwischendateien (Python: `mkstemp`): Hash aus Zeit, Prozess, Zähler.
fn zufall() -> String {
    let t = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let mut h = Sha1::new();
    h.update(t.to_le_bytes());
    h.update(std::process::id().to_le_bytes());
    h.update(ZAEHLER.fetch_add(1, Ordering::Relaxed).to_le_bytes());
    h.finalize()
        .iter()
        .take(5)
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Wie [`speichern`], aber mit austauschbarem Umbenennen und Warten (für Tests).
/// Nur Sperrfehler ([`ist_sperre`]) beim Umbenennen werden wiederholt (pruefen.py:170); jeder
/// andere Fehler bricht sofort ab. Die Zwischendatei wird immer entfernt (pruefen.py:179).
pub fn speichern_mit(
    p: &Projekt,
    rel: &str,
    seite: &Seite,
    erwartet: Option<&str>,
    zeit: &str,
    umbenennen: &mut dyn FnMut(&Path, &Path) -> std::io::Result<()>,
    warten: &mut dyn FnMut(Duration),
) -> Result<String, SpeicherFehler> {
    let (basis, ziel) = ziel_pruefen(p, rel)?;
    if !seite.doc().get("zeilen").is_some_and(Value::is_array) {
        return Err(SpeicherFehler::Io(
            tr!(
                "Seite hat keine Liste `zeilen`",
                "Page has no list `zeilen`"
            )
            .into(),
        ));
    }
    let sdir = sicherungsordner(p, &basis, &ziel);
    let text = formatieren(&Value::Object(seite.doc().clone()));
    atomar_schreiben(&ziel, &sdir, &text, erwartet, zeit, umbenennen, warten)
}

/// Gemeinsamer Kern des Speicherns (Seiten und Nachschlag-Einträge); der Aufrufer
/// prüft vorher den Pfad nach seiner eigenen Regel.
///
/// Bei `erwartet = Some(..)` wird der `stand` der Zieldatei verglichen (fehlende Datei
/// hat `""`), zuerst und noch einmal vor jedem Umbenennen (R111); weicht er ab, bleibt die
/// fremde Datei, wie sie ist. Eine vorhandene Zieldatei wird nach `sicherung/<Name>.<zeit>.json`
/// kopiert (nie überschrieben, sondern `.2.json` …), der neue Text in
/// `~lesepult-<zufall>.tmp` im Zielordner geschrieben und umbenannt; nur Sperrfehler
/// ([`ist_sperre`]) werden bis zu 25 Mal wiederholt. Die Zwischendatei wird immer
/// entfernt. Liefert den `stand` der geschriebenen Bytes.
pub(crate) fn atomar_schreiben(
    ziel: &Path,
    sicherung: &Path,
    text: &str,
    erwartet: Option<&str>,
    zeit: &str,
    umbenennen: &mut dyn FnMut(&Path, &Path) -> std::io::Result<()>,
    warten: &mut dyn FnMut(Duration),
) -> Result<String, SpeicherFehler> {
    if let Some(erwartet) = erwartet {
        let jetzt = stand_datei(ziel)?;
        if jetzt != erwartet {
            return Err(SpeicherFehler::Konflikt { jetzt });
        }
    }
    if ziel.exists() {
        std::fs::create_dir_all(sicherung)?;
        let stem = ziel.file_stem().unwrap_or_default().to_string_lossy();
        sicherung_kopieren(ziel, sicherung, &stem, zeit)?;
    }
    let ordner = ziel.parent().expect("Zieldatei hat einen Ordner");
    std::fs::create_dir_all(ordner)?;
    let (tmp, mut datei) = loop {
        let tmp = ordner.join(format!("~lesepult-{}.tmp", zufall()));
        match std::fs::File::options()
            .write(true)
            .create_new(true)
            .open(&tmp)
        {
            Ok(f) => break (tmp, f),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.into()),
        }
    };
    let ergebnis = (|| {
        datei.write_all(text.as_bytes())?;
        drop(datei);
        // Ruling R111: Das Warten dauert bis zu 20 s. Legt der Nextcloud-Client inzwischen die
        // Fassung des anderen Rechners hin, wird sie nicht ersetzt: vor jedem Versuch neu
        // vergleichen. Lässt sich die Datei gerade nicht lesen, ist das eine Sperre wie beim
        // Umbenennen.
        let mut fremd = None;
        let ergebnis = umbenennen_wiederholt(
            &tmp,
            ziel,
            &mut |von, nach| {
                if let Some(erwartet) = erwartet {
                    let jetzt = stand_datei(nach)?;
                    if jetzt != erwartet {
                        fremd = Some(jetzt);
                        return Err(std::io::Error::other(tr!(
                            "inzwischen geändert",
                            "changed in the meantime"
                        )));
                    }
                }
                umbenennen(von, nach)
            },
            warten,
        );
        match (ergebnis, fremd) {
            (_, Some(jetzt)) => Err(SpeicherFehler::Konflikt { jetzt }),
            (Err(e), None) if ist_sperre(&e) => Err(SpeicherFehler::Gesperrt),
            (ergebnis, None) => Ok(ergebnis?),
        }
    })();
    if tmp.exists() {
        let _ = std::fs::remove_file(&tmp);
    }
    ergebnis?;
    Ok(stand(text.as_bytes()))
}

/// Legt eine zusätzliche Kopie von `seite` unter
/// `_sicherung/<Ordner>/<Name>.<zeit>.<zusatz>.json` ab (zum Beispiel vor einem
/// Import). Geschrieben wird die übergebene Seite, nicht die Datei auf der Platte.
/// Eine vorhandene Datei wird nie überschrieben: bei gleichem Namen folgt `.2.json`, `.3.json` …
/// Unter Windows unzulässige Zeichen im `zusatz` (`/ \ : * ? " < > |`, Steuerzeichen, Punkt oder
/// Leerzeichen am Ende) werden zu `_`. Python hat keine
/// Entsprechung. Ein ungültiger Pfad ergibt `InvalidInput`.
pub fn als_kopie_sichern(
    p: &Projekt,
    rel: &str,
    seite: &Seite,
    zusatz: &str,
    zeit: &str,
) -> std::io::Result<PathBuf> {
    let (basis, ziel) = ziel_pruefen(p, rel)
        .map_err(|e| std::io::Error::new(ErrorKind::InvalidInput, e.to_string()))?;
    let sdir = sicherungsordner(p, &basis, &ziel);
    std::fs::create_dir_all(&sdir)?;
    let mut zeichen: Vec<char> = zusatz
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect();
    // Windows verbietet Punkt und Leerzeichen am Ende eines Namensteils.
    for c in zeichen.iter_mut().rev() {
        if *c == '.' || *c == ' ' {
            *c = '_';
        } else {
            break;
        }
    }
    let zusatz: String = zeichen.into_iter().collect();
    let stem = ziel.file_stem().unwrap_or_default().to_string_lossy();
    // Nie überschreiben: ein `zusatz` wie "2" träfe sonst eine Sicherung von `speichern`.
    let (mut f, pfad) = sicherung_anlegen(&sdir, &format!("{stem}.{zeit}.{zusatz}"))?;
    f.write_all(&seite.zu_bytes())?;
    Ok(pfad)
}

/// Liegengebliebene Zwischendateien (`~lesepult-*.tmp`, auch `~dickert-*.tmp`) in den
/// Ordnern der Seiten löschen, wenn sie älter als 10 Minuten sind (pruefen.py:183).
/// Liefert die Zahl der gelöschten Dateien. Fehler pro Datei werden übergangen; ein
/// fehlender Datenordner oder eine nicht lesbare Seitenliste ergibt 0.
pub fn zwischendateien_aufraeumen(p: &Projekt, jetzt: SystemTime) -> usize {
    if !p.daten.is_dir() {
        return 0;
    }
    let Ok(seiten) = seitendateien(p) else {
        return 0;
    };
    let Some(grenze) = jetzt.checked_sub(Duration::from_secs(600)) else {
        return 0;
    };
    let ordner: BTreeSet<PathBuf> = seiten
        .iter()
        .filter_map(|(_, f)| f.parent().map(Path::to_path_buf))
        .collect();
    let mut weg = 0;
    for o in ordner {
        let Ok(es) = std::fs::read_dir(&o) else {
            continue;
        };
        for e in es.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            let passt =
                n.ends_with(".tmp") && (n.starts_with("~lesepult-") || n.starts_with("~dickert-"));
            if !passt {
                continue;
            }
            let alt = e
                .metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|m| m < grenze);
            if alt && std::fs::remove_file(e.path()).is_ok() {
                weg += 1;
            }
        }
    }
    weg
}

/// Legt `<name>.json` neu an (bei Treffer `<name>.2.json`, `<name>.3.json` …) und
/// überschreibt nie eine vorhandene Datei (`create_new`).
fn sicherung_anlegen(sdir: &Path, name: &str) -> std::io::Result<(std::fs::File, PathBuf)> {
    let mut n = 1u32;
    loop {
        let datei = if n == 1 {
            format!("{name}.json")
        } else {
            format!("{name}.{n}.json")
        };
        let pfad = sdir.join(datei);
        match std::fs::File::options()
            .write(true)
            .create_new(true)
            .open(&pfad)
        {
            Ok(f) => return Ok((f, pfad)),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => n += 1,
            Err(e) => return Err(e),
        }
    }
}

/// Kopiert `ziel` nach `<stem>.<zeit>.json` (bei Treffer `.2.json`, `.3.json` …, nie
/// überschreiben) und übernimmt die Änderungszeit wie `copy2`.
fn sicherung_kopieren(
    ziel: &Path,
    sdir: &Path,
    stem: &str,
    zeit: &str,
) -> std::io::Result<PathBuf> {
    let mut quelle = std::fs::File::open(ziel)?;
    let (mut f, pfad) = sicherung_anlegen(sdir, &format!("{stem}.{zeit}"))?;
    std::io::copy(&mut quelle, &mut f)?;
    if let Ok(m) = quelle.metadata().and_then(|m| m.modified()) {
        let _ = f.set_modified(m);
    }
    Ok(pfad)
}
