//! Das Sprachmodell: Ablage, Laden aus dem Netz (nur auf Wunsch), Prüfen, Auspacken.
//!
//! Parakeet TDT 0.6B v3 von NVIDIA (Lizenz CC BY 4.0), auf 8 bit verkleinert und
//! veröffentlicht vom Projekt sherpa-onnx. Geladen wird eine unveränderte Kopie des Archivs aus
//! dem eigenen Repository: Am 25.12.2026 wurde es bei sherpa-onnx unter derselben Adresse
//! ausgetauscht, und keine Fassung von Lesepult konnte das Modell mehr laden (Issue 24).

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use lesepult_kern::netz::{self, NetzFehler, passt};

/// Größe des Downloads in MB, gerundet.
pub const MB: u32 = 490;

const ORDNER: &str = "parakeet-tdt-0.6b-v3-int8-2";
/// Bis 0.7.0 geladen: dasselbe Modell, die Gewichte stecken in `encoder.int8.onnx`.
const ORDNER_BIS_0_7_0: &str = "parakeet-tdt-0.6b-v3-int8";
/// Der Name des Releases beginnt nicht mit `v`, die Suche nach neuen Fassungen übergeht es.
/// Ein neues Modell bekommt ein neues Release; dieses bleibt für ältere Fassungen stehen.
const QUELLE: &str = "https://github.com/ahnfolio/lesepult/releases/download/sprachmodell-1/\
                      sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2";
const SHA256: &str = "45894326b0394a80b928be7f80dad937e94275acd0ebbd8de356c95f4d539f9d";

pub(crate) const ENCODER: &str = "encoder.int8.onnx";
pub(crate) const DECODER: &str = "decoder.int8.onnx";
pub(crate) const JOINER: &str = "joiner.int8.onnx";
pub(crate) const TOKENS: &str = "tokens.txt";
pub(crate) const BPE: &str = "bpe.vocab";
/// sherpa-onnx findet sie selbst, neben [`ENCODER`].
const GEWICHTE: &str = "encoder.int8.weights";
const DATEIEN: [&str; 6] = [ENCODER, GEWICHTE, DECODER, JOINER, TOKENS, BPE];
const DATEIEN_BIS_0_7_0: [&str; 5] = [ENCODER, DECODER, JOINER, TOKENS, BPE];

#[derive(Debug, thiserror::Error)]
pub enum ModellFehler {
    #[error("{}", trf!("Laden nicht möglich, curl startet nicht: {0}", "Download not possible, curl does not start: {0}", .0))]
    Curl(io::Error),
    #[error("{}", tr!("Laden abgebrochen. Ein neuer Versuch macht an derselben Stelle weiter.", "Download interrupted. Trying again continues where it stopped."))]
    Abgebrochen,
    #[error("{}", trf!("Laden nicht möglich ({0}). Ein neuer Versuch macht an derselben Stelle weiter.", "Download not possible ({0}). Trying again continues where it stopped.", .0))]
    Netz(String),
    #[error("{}", tr!("Die geladene Datei ist beschädigt und wurde gelöscht. Bitte noch einmal versuchen.", "The downloaded file was damaged and has been deleted. Please try again."))]
    Beschaedigt,
    #[error("{}", trf!("Das Sprachmodell lässt sich nicht ablegen: {0}", "The speech model cannot be stored: {0}", .0))]
    Datei(#[from] io::Error),
}

/// `…/Lesepult/modelle` in den lokalen Benutzerdaten (nicht im synchronisierten Profil).
pub fn ablage() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join("Lesepult").join("modelle"))
}

/// Ordner des Modells in der Ablage. Ein vorhandenes von früher bleibt in Gebrauch.
pub fn pfad(ablage: &Path) -> PathBuf {
    let frueher = ablage.join(ORDNER_BIS_0_7_0);
    if vollstaendig(&frueher) {
        frueher
    } else {
        ablage.join(ORDNER)
    }
}

/// Sind alle Dateien des Modells da?
pub fn vollstaendig(ordner: &Path) -> bool {
    let dateien: &[&str] = if ordner.ends_with(ORDNER_BIS_0_7_0) {
        &DATEIEN_BIS_0_7_0
    } else {
        &DATEIEN
    };
    dateien.iter().all(|d| ordner.join(d).is_file())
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
    // Ein abgebrochenes Laden von früher lässt sich nicht fortsetzen und belegt nur Platz.
    let _ = std::fs::remove_file(ablage.join(format!("{ORDNER_BIS_0_7_0}.tar.bz2.teil")));
    Ok(ziel)
}

fn holen(
    archiv: &Path,
    abbrechen: &AtomicBool,
    melden: &mut dyn FnMut(Fortschritt),
) -> Result<(), ModellFehler> {
    let mut zuletzt = None;
    netz::holen(QUELLE, archiv, abbrechen, &mut |bytes| {
        let mb = (bytes / 1_000_000) as u32;
        if zuletzt != Some(mb) {
            zuletzt = Some(mb);
            melden(Fortschritt::Laden(mb));
        }
    })
    .map_err(|e| match e {
        NetzFehler::Curl(e) => ModellFehler::Curl(e),
        NetzFehler::Abgebrochen => ModellFehler::Abgebrochen,
        NetzFehler::Netz(grund) => ModellFehler::Netz(grund),
        NetzFehler::Datei(e) => ModellFehler::Datei(e),
    })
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
    if !DATEIEN.iter().all(|d| neu.join(d).is_file()) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            tr!(
                "im Archiv fehlen Dateien",
                "files are missing in the archive"
            ),
        ));
    }
    std::fs::rename(neu, ziel)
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

        archiv(&a, &DATEIEN_BIS_0_7_0);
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
    fn vorhandenes_modell_von_frueher_gilt() {
        let d = tempfile::tempdir().unwrap();
        let frueher = d.path().join(ORDNER_BIS_0_7_0);
        std::fs::create_dir(&frueher).unwrap();
        for n in &DATEIEN_BIS_0_7_0[..4] {
            std::fs::write(frueher.join(n), n).unwrap();
        }
        assert_eq!(pfad(d.path()), d.path().join(ORDNER));

        std::fs::write(frueher.join(BPE), BPE).unwrap();
        assert_eq!(pfad(d.path()), frueher);
        assert!(vollstaendig(&frueher));
        assert_eq!(
            laden(d.path(), &AtomicBool::new(false), |_| ()).unwrap(),
            frueher
        );
    }
}
