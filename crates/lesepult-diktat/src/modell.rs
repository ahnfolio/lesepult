//! Das Sprachmodell: Ablage, Laden aus dem Netz (nur auf Wunsch), Prüfen, Auspacken.
//!
//! Parakeet TDT 0.6B v3 von NVIDIA (Lizenz CC BY 4.0), auf 8 bit verkleinert und
//! veröffentlicht vom Projekt sherpa-onnx.

use std::fmt::Write as _;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use sha2::{Digest, Sha256};

/// Größe des Downloads in MB, gerundet.
pub const MB: u32 = 490;

const ORDNER: &str = "parakeet-tdt-0.6b-v3-int8";
const QUELLE: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/\
                      sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2";
const SHA256: &str = "a2bc508667e1016024d4a335627c1f3d866a0b9e70a2279fed299b18e756e3d1";

pub(crate) const ENCODER: &str = "encoder.int8.onnx";
pub(crate) const DECODER: &str = "decoder.int8.onnx";
pub(crate) const JOINER: &str = "joiner.int8.onnx";
pub(crate) const TOKENS: &str = "tokens.txt";
pub(crate) const BPE: &str = "bpe.vocab";
const DATEIEN: [&str; 5] = [ENCODER, DECODER, JOINER, TOKENS, BPE];

#[derive(Debug, thiserror::Error)]
pub enum ModellFehler {
    #[error("Laden nicht möglich, curl startet nicht: {0}")]
    Curl(io::Error),
    #[error("Laden abgebrochen. Ein neuer Versuch macht an derselben Stelle weiter.")]
    Abgebrochen,
    #[error("Laden nicht möglich ({0}). Ein neuer Versuch macht an derselben Stelle weiter.")]
    Netz(String),
    #[error("Die geladene Datei ist beschädigt und wurde gelöscht. Bitte noch einmal versuchen.")]
    Beschaedigt,
    #[error("Das Sprachmodell lässt sich nicht ablegen: {0}")]
    Datei(#[from] io::Error),
}

/// `…/Lesepult/modelle` in den lokalen Benutzerdaten (nicht im synchronisierten Profil).
pub fn ablage() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join("Lesepult").join("modelle"))
}

/// Ordner des Modells in der Ablage.
pub fn pfad(ablage: &Path) -> PathBuf {
    ablage.join(ORDNER)
}

/// Sind alle Dateien des Modells da?
pub fn vollstaendig(ordner: &Path) -> bool {
    DATEIEN.iter().all(|d| ordner.join(d).is_file())
}

/// Wie weit [`laden`] ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fortschritt {
    /// So viele MB sind geladen (von [`MB`]).
    Laden(u32),
    /// Geladen; wird geprüft und ausgepackt.
    Auspacken,
}

/// Lädt das Modell in die Ablage, prüft es und packt es aus. Ist es schon da, geschieht
/// nichts. `abbrechen` beendet das Laden; ein neuer Versuch macht dort weiter.
pub fn laden(
    ablage: &Path,
    abbrechen: &AtomicBool,
    mut melden: impl FnMut(Fortschritt),
) -> Result<PathBuf, ModellFehler> {
    let ziel = pfad(ablage);
    if vollstaendig(&ziel) {
        return Ok(ziel);
    }
    std::fs::create_dir_all(ablage)?;
    let archiv = ablage.join(format!("{ORDNER}.tar.bz2.teil"));
    // Vielleicht fehlte beim letzten Mal nur noch das Auspacken.
    if !passt(&archiv, SHA256)? {
        holen(&archiv, abbrechen, &mut melden)?;
        melden(Fortschritt::Auspacken);
        if !passt(&archiv, SHA256)? {
            std::fs::remove_file(&archiv)?;
            return Err(ModellFehler::Beschaedigt);
        }
    } else {
        melden(Fortschritt::Auspacken);
    }
    auspacken(&archiv, &ziel)?;
    std::fs::remove_file(&archiv)?;
    Ok(ziel)
}

/// Lädt mit curl (gehört zu Windows 10/11 und macOS).
fn holen(
    archiv: &Path,
    abbrechen: &AtomicBool,
    melden: &mut dyn FnMut(Fortschritt),
) -> Result<(), ModellFehler> {
    let mut curl = Command::new("curl");
    curl.args(["--fail", "--location", "--retry", "3"])
        .args(["--silent", "--show-error"])
        .args(["--proto", "=https", "--continue-at", "-", "--output"])
        .arg(archiv)
        .arg(QUELLE)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        curl.creation_flags(CREATE_NO_WINDOW);
    }
    let mut kind = curl.spawn().map_err(ModellFehler::Curl)?;
    let mut zuletzt = None;
    let ende = loop {
        if abbrechen.load(Ordering::Relaxed) {
            let _ = kind.kill();
            let _ = kind.wait();
            return Err(ModellFehler::Abgebrochen);
        }
        if let Some(e) = kind.try_wait()? {
            break e;
        }
        let mb = std::fs::metadata(archiv).map_or(0, |m| (m.len() / 1_000_000) as u32);
        if zuletzt != Some(mb) {
            zuletzt = Some(mb);
            melden(Fortschritt::Laden(mb));
        }
        std::thread::sleep(Duration::from_millis(250));
    };
    if ende.success() {
        return Ok(());
    }
    let mut grund = String::new();
    if let Some(mut e) = kind.stderr.take() {
        let _ = e.read_to_string(&mut grund);
    }
    let grund = grund.lines().last().unwrap_or("curl").trim().to_owned();
    Err(ModellFehler::Netz(grund))
}

/// Holt die Dateien des Modells aus dem Archiv. Der Ordner erscheint erst, wenn alle da sind.
fn auspacken(archiv: &Path, ziel: &Path) -> io::Result<()> {
    let neu = ziel.with_extension("neu");
    for alt in [&neu, ziel] {
        if alt.exists() {
            std::fs::remove_dir_all(alt)?;
        }
    }
    std::fs::create_dir_all(&neu)?;
    let datei = io::BufReader::new(std::fs::File::open(archiv)?);
    let mut tar = tar::Archive::new(bzip2::read::BzDecoder::new(datei));
    for eintrag in tar.entries()? {
        let mut e = eintrag?;
        // Nur bekannte Namen, ohne den Pfad im Archiv.
        let name = e.path()?.file_name().map(|n| n.to_owned());
        if let Some(d) = DATEIEN.iter().find(|d| name.as_deref() == Some(d.as_ref())) {
            io::copy(&mut e, &mut std::fs::File::create(neu.join(d))?)?;
        }
    }
    if !vollstaendig(&neu) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "im Archiv fehlen Dateien",
        ));
    }
    std::fs::rename(neu, ziel)
}

/// Gibt es die Datei, und hat sie diese SHA-256-Prüfsumme?
fn passt(pfad: &Path, sha256: &str) -> io::Result<bool> {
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

    fn archiv(pfad: &Path, dateien: &[&str]) {
        let bz = bzip2::write::BzEncoder::new(
            std::fs::File::create(pfad).unwrap(),
            bzip2::Compression::fast(),
        );
        let mut t = tar::Builder::new(bz);
        for d in dateien {
            let mut k = tar::Header::new_gnu();
            k.set_size(d.len() as u64);
            k.set_mode(0o644);
            t.append_data(&mut k, format!("modell/{d}"), d.as_bytes())
                .unwrap();
        }
        t.into_inner().unwrap().finish().unwrap();
    }

    #[test]
    fn auspacken_ganz_oder_gar_nicht() {
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("a.tar.bz2");
        let ziel = pfad(d.path());

        archiv(&a, &DATEIEN[..4]);
        assert!(auspacken(&a, &ziel).is_err());
        assert!(!ziel.exists());

        let mut alle = DATEIEN.to_vec();
        alle.push("test_wavs/de.wav");
        archiv(&a, &alle);
        auspacken(&a, &ziel).unwrap();
        assert!(vollstaendig(&ziel));
        assert_eq!(std::fs::read_dir(&ziel).unwrap().count(), DATEIEN.len());
        assert_eq!(std::fs::read_to_string(ziel.join(TOKENS)).unwrap(), TOKENS);
        // vorhanden: `laden` braucht kein Netz
        assert_eq!(
            laden(d.path(), &AtomicBool::new(false), |_| ()).unwrap(),
            ziel
        );
    }

    #[test]
    fn pruefsumme() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("abc");
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert!(!passt(&p, abc).unwrap(), "fehlt");
        std::fs::write(&p, "abc").unwrap();
        assert!(passt(&p, abc).unwrap());
        assert!(!passt(&p, SHA256).unwrap());
    }
}
