//! Laden aus dem Netz mit `curl` (gehört zu Windows 10/11 und macOS) und Prüfsummen.
//!
//! Gebraucht vom Sprachmodell des Diktats und von der Aktualisierung; beides nur auf Wunsch
//! bzw. abschaltbar.

use std::fmt::Write as _;
use std::io::{self, Read};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use sha2::{Digest, Sha256};

#[derive(Debug, thiserror::Error)]
pub enum NetzFehler {
    #[error("{}", curl_fehlt(.0))]
    Curl(io::Error),
    #[error("abgebrochen")]
    Abgebrochen,
    /// Letzte Zeile der Meldung von curl.
    #[error("{0}")]
    Netz(String),
    #[error(transparent)]
    Datei(#[from] io::Error),
}

/// Zu Linux gehört curl nicht immer.
fn curl_fehlt(e: &io::Error) -> String {
    if e.kind() == io::ErrorKind::NotFound {
        tr!("das Hilfsprogramm „curl“ fehlt; unter Ubuntu, Debian und Linux Mint: sudo apt install curl", "the helper program “curl” is missing; on Ubuntu, Debian and Linux Mint: sudo apt install curl")
            .into()
    } else {
        trf!("curl startet nicht: {e}", "curl does not start: {e}")
    }
}

fn curl() -> Command {
    let mut curl = Command::new("curl");
    curl.args(["--fail", "--location", "--silent", "--show-error"])
        .args(["--proto", "=https"])
        .stdin(Stdio::null())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        curl.creation_flags(CREATE_NO_WINDOW);
    }
    curl
}

fn grund(stderr: &str) -> NetzFehler {
    NetzFehler::Netz(stderr.lines().last().unwrap_or("curl").trim().to_owned())
}

/// Lädt `url` nach `ziel` und meldet die Bytes auf der Platte. Liegt dort schon ein Anfang,
/// geht es an dieser Stelle weiter; nach einem Fehler bleibt er liegen.
pub fn holen(
    url: &str,
    ziel: &Path,
    abbrechen: &AtomicBool,
    melden: &mut dyn FnMut(u64),
) -> Result<(), NetzFehler> {
    let mut kind = curl()
        .args(["--retry", "3", "--continue-at", "-", "--output"])
        .arg(ziel)
        .arg(url)
        .stdout(Stdio::null())
        .spawn()
        .map_err(NetzFehler::Curl)?;
    let mut zuletzt = None;
    let ende = loop {
        if abbrechen.load(Ordering::Relaxed) {
            let _ = kind.kill();
            let _ = kind.wait();
            return Err(NetzFehler::Abgebrochen);
        }
        if let Some(e) = kind.try_wait()? {
            break e;
        }
        let bytes = std::fs::metadata(ziel).map_or(0, |m| m.len());
        if zuletzt != Some(bytes) {
            zuletzt = Some(bytes);
            melden(bytes);
        }
        std::thread::sleep(Duration::from_millis(250));
    };
    if ende.success() {
        return Ok(());
    }
    let mut meldung = String::new();
    if let Some(mut e) = kind.stderr.take() {
        let _ = e.read_to_string(&mut meldung);
    }
    Err(grund(&meldung))
}

/// Holt einen kurzen Text (höchstens 2 MB und 15 Sekunden).
pub fn text(url: &str) -> Result<String, NetzFehler> {
    let aus = curl()
        .args(["--max-time", "15", "--max-filesize", "2000000"])
        .arg(url)
        .output()
        .map_err(NetzFehler::Curl)?;
    if !aus.status.success() {
        return Err(grund(&String::from_utf8_lossy(&aus.stderr)));
    }
    Ok(String::from_utf8_lossy(&aus.stdout).into_owned())
}

/// Gibt es die Datei, und hat sie diese SHA-256-Prüfsumme (klein, hexadezimal)?
pub fn passt(pfad: &Path, sha256: &str) -> io::Result<bool> {
    if !pfad.is_file() {
        return Ok(false);
    }
    let mut f = std::fs::File::open(pfad)?;
    let mut h = Sha256::new();
    let mut puffer = vec![0; 1 << 20];
    loop {
        match f.read(&mut puffer)? {
            0 => break,
            n => h.update(&puffer[..n]),
        }
    }
    let ist = h.finalize().iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    });
    Ok(ist == sha256)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pruefsumme() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("abc");
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert!(!passt(&p, abc).unwrap(), "fehlt");
        std::fs::write(&p, "abc").unwrap();
        assert!(passt(&p, abc).unwrap());
        assert!(!passt(&p, &abc.replace('b', "c")).unwrap());
    }

    #[test]
    fn ohne_curl_steht_da_was_fehlt() {
        let e = |art| NetzFehler::Curl(io::Error::from(art)).to_string();
        assert!(e(io::ErrorKind::NotFound).contains("apt install curl"));
        assert!(e(io::ErrorKind::PermissionDenied).contains("startet nicht"));
    }

    /// Nur https, auch nach einer Weiterleitung.
    #[test]
    fn nur_https() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("x");
        std::fs::write(&p, "abc").unwrap();
        assert!(text(&format!("file://{}", p.display())).is_err());
        let ziel = d.path().join("y");
        assert!(
            holen(
                &format!("file://{}", p.display()),
                &ziel,
                &AtomicBool::new(false),
                &mut |_| ()
            )
            .is_err()
        );
        assert!(!ziel.exists());
    }
}
