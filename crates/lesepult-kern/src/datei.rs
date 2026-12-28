//! Lesen mit Frist: Der Nextcloud-Ordner kann hängen, Dateien sperren oder nichts
//! liefern. Eine hängende Arbeit darf die App nie einfrieren; nach der Frist gibt es
//! einen Fehler, der abgebrochene Thread läuft weiter und wird als „hängt“ gezählt.

use crate::fehler::Fehler;
use crate::format::stand;
use crate::seite::Seite;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

/// Zahl der Arbeiten, die ihre Frist überschritten haben und noch laufen.
static HAENGEND: AtomicUsize = AtomicUsize::new(0);

/// Zahl der Arbeiten, die ihre Frist überschritten haben und noch laufen.
pub fn haengende() -> usize {
    HAENGEND.load(Ordering::SeqCst)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Zustand {
    Laeuft,
    Fertig,
    Abgelaufen,
}

/// Warum eine Arbeit mit Frist kein Ergebnis hat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FristFehler {
    /// Die Frist ist abgelaufen; der Thread läuft weiter und zählt in [`haengende`].
    Abgelaufen,
    /// Die Arbeit ist abgestürzt (Panic), vor oder nach der Frist.
    Abgestuerzt,
}

/// Führt `arbeit` in einem eigenen Thread aus und wartet höchstens `frist`.
///
/// Blockiert den aufrufenden Thread bis zur Frist, gehört also nie in den
/// Oberflächen-Thread. Bei Fristablauf läuft der Thread weiter; er zählt in
/// [`haengende`], bis er endlich fertig wird (oder abstürzt), und sein Ergebnis wird
/// verworfen. Stürzt die Arbeit ab, ist das ein eigener Fehler, kein Fristablauf.
pub fn mit_frist_ergebnis<T: Send + 'static>(
    frist: Duration,
    arbeit: impl FnOnce() -> T + Send + 'static,
) -> Result<T, FristFehler> {
    mit_frist_spaet(frist, arbeit, |_| {})
}

/// Wie [`mit_frist_ergebnis`], verwirft ein spätes Ergebnis aber nicht: Wird die Arbeit erst
/// nach Fristablauf fertig (oder stürzt ab), bekommt es `spaet`, auf dem Thread der Arbeit; sie
/// zählt dann nicht mehr in [`haengende`]. Für langsame Speicherorte, die doch noch liefern.
pub fn mit_frist_spaet<T: Send + 'static>(
    frist: Duration,
    arbeit: impl FnOnce() -> T + Send + 'static,
    spaet: impl FnOnce(Result<T, FristFehler>) + Send + 'static,
) -> Result<T, FristFehler> {
    let (tx, rx) = mpsc::channel();
    let zustand = Arc::new(Mutex::new(Zustand::Laeuft));
    let z = Arc::clone(&zustand);
    std::thread::spawn(move || {
        // Auch ein Absturz wickelt den Zähler genau einmal ab.
        let wert = catch_unwind(AssertUnwindSafe(arbeit));
        let mut g = z.lock().unwrap_or_else(|e| e.into_inner());
        if *g == Zustand::Abgelaufen {
            HAENGEND.fetch_sub(1, Ordering::SeqCst);
            drop(g);
            spaet(wert.map_err(|_| FristFehler::Abgestuerzt));
        } else {
            *g = Zustand::Fertig;
            let _ = tx.send(wert.map_err(|_| FristFehler::Abgestuerzt));
        }
    });
    match rx.recv_timeout(frist) {
        Ok(r) => r,
        Err(mpsc::RecvTimeoutError::Timeout) => {
            let mut g = zustand.lock().unwrap_or_else(|e| e.into_inner());
            if *g == Zustand::Fertig {
                // Knapp fertig geworden: Ergebnis gilt noch.
                return rx.try_recv().unwrap_or(Err(FristFehler::Abgestuerzt));
            }
            *g = Zustand::Abgelaufen;
            HAENGEND.fetch_add(1, Ordering::SeqCst);
            Err(FristFehler::Abgelaufen)
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => Err(FristFehler::Abgestuerzt),
    }
}

/// Dünne Hülle um [`mit_frist_ergebnis`]: `None` bei Fristablauf und bei Absturz.
/// Blockiert den aufrufenden Thread bis zur Frist (nie im Oberflächen-Thread).
pub fn mit_frist<T: Send + 'static>(
    frist: Duration,
    arbeit: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    mit_frist_ergebnis(frist, arbeit).ok()
}

/// Fehler beim Lesen einer Datei mit Frist.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Lesefehler {
    /// Die Datei gibt es nicht.
    #[error("{}", trf!("{} fehlt", "{} missing", .0.display()))]
    Fehlt(PathBuf),
    /// Die Frist ist abgelaufen (Pfad und Frist).
    #[error("{}", trf!("Der Speicherort liefert {} nicht (nach {})", "The storage location does not deliver {} (after {})", .0.display(), frist_text(.1)))]
    Frist(PathBuf, Duration),
    /// Das Lesen ist abgestürzt.
    #[error("{}", trf!("Lesen von {} ist abgestürzt", "Reading {} crashed", .0.display()))]
    Abgestuerzt(PathBuf),
    /// Anderer Fehler beim Lesen (Pfad und Meldung).
    #[error("{}", trf!("{} ist nicht lesbar: {}", "{} is not readable: {}", .0.display(), .1))]
    Io(PathBuf, String),
}

/// „20 s“, bei Bruchteilen „0,1 s“.
fn frist_text(d: &Duration) -> String {
    if d.subsec_nanos() == 0 {
        format!("{} s", d.as_secs())
    } else {
        format!("{:.1} s", d.as_secs_f64()).replace('.', tr!(",", "."))
    }
}

/// Liest eine Datei mit Frist. Blockiert den aufrufenden Thread bis zur Frist und darf
/// nie im Oberflächen-Thread laufen.
pub fn lesen(pfad: &Path, frist: Duration) -> Result<Vec<u8>, Lesefehler> {
    lesen_mit(pfad, frist, |p| std::fs::read(p))
}

/// Wie [`lesen`], aber mit eigener Leseart (für Tests mit hängendem Lesen).
pub fn lesen_mit(
    pfad: &Path,
    frist: Duration,
    leser: impl FnOnce(&Path) -> std::io::Result<Vec<u8>> + Send + 'static,
) -> Result<Vec<u8>, Lesefehler> {
    let p = pfad.to_path_buf();
    match mit_frist_ergebnis(frist, move || leser(&p)) {
        Err(FristFehler::Abgelaufen) => Err(Lesefehler::Frist(pfad.to_path_buf(), frist)),
        Err(FristFehler::Abgestuerzt) => Err(Lesefehler::Abgestuerzt(pfad.to_path_buf())),
        Ok(Ok(b)) => Ok(b),
        Ok(Err(e)) if e.kind() == std::io::ErrorKind::NotFound => {
            Err(Lesefehler::Fehlt(pfad.to_path_buf()))
        }
        Ok(Err(e)) => Err(Lesefehler::Io(pfad.to_path_buf(), e.to_string())),
    }
}

/// Fehler beim Lesen einer Seite.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SeitenFehler {
    /// Die Datei kam nicht.
    #[error(transparent)]
    Lesen(#[from] Lesefehler),
    /// Die Datei kam, ist aber keine Seite.
    #[error("{0}")]
    Format(Fehler),
}

/// Liest eine Seite mit Frist (blockiert den aufrufenden Thread bis zur Frist, nie im
/// Oberflächen-Thread aufrufen); zweiter Wert ist ihr `stand` (aus den gelesenen Bytes).
pub fn seite_lesen(pfad: &Path, frist: Duration) -> Result<(Seite, String), SeitenFehler> {
    let bytes = lesen(pfad, frist)?;
    let seite = Seite::aus_bytes(&bytes).map_err(SeitenFehler::Format)?;
    Ok((seite, stand(&bytes)))
}
