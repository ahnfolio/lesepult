//! Das Diktat im Hintergrund: Ein Faden hält das Sprachmodell, nimmt auf, schneidet an
//! Pausen und erkennt Stück für Stück, in der Reihenfolge des Gesprochenen.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use crate::aufnahme::Aufnahme;
use crate::erkennung::Erkenner;
use crate::modell;
use crate::schnitt::Schnitt;
use crate::wav::RATE;

/// Was ein Lauf meldet. Er endet mit genau einem [`Meldung::Aus`].
#[derive(Debug, Clone, PartialEq)]
pub enum Meldung {
    /// Das Sprachmodell ist nicht da (danach kommt `Aus`).
    ModellFehlt,
    /// Ist gerade eine Stimme zu hören? Nur bei einem Wechsel.
    Stimme(bool),
    /// Seit einigen Sekunden kommt gar kein Ton (kein Recht auf das Mikrofon?).
    Stumm,
    /// Erkannter Text eines Stücks, nie leer.
    Text(String),
    /// Das Mikrofon ist aus und alles Gesprochene erkannt; mit Grund, wenn es ein Fehler war.
    Aus(Option<String>),
}

type Namen = Box<dyn FnOnce() -> Vec<String> + Send>;
type Melden = Box<dyn Fn(Meldung) + Send>;

struct Lauf {
    namen: Namen,
    melden: Melden,
    laeuft: Arc<AtomicBool>,
}

pub struct Dienst {
    auftraege: Sender<Lauf>,
    laeuft: Arc<AtomicBool>,
}

impl Dienst {
    /// Startet den Faden; Modell und Mikrofon kommen erst mit [`Dienst::an`]. Er endet mit
    /// dem `Dienst`.
    pub fn starten(ablage: PathBuf) -> std::io::Result<Self> {
        let (auftraege, neue) = channel();
        std::thread::Builder::new()
            .name("lesepult-diktat".into())
            .spawn(move || arbeiten(&ablage, &neue))?;
        Ok(Self {
            auftraege,
            laeuft: Arc::default(),
        })
    }

    /// Mikrofon an. `namen` läuft im Faden des Dienstes (darf Dateien lesen), `melden` bekommt
    /// alles zu diesem Lauf und wird nach [`Meldung::Aus`] fallen gelassen.
    pub fn an(
        &mut self,
        namen: impl FnOnce() -> Vec<String> + Send + 'static,
        melden: impl Fn(Meldung) + Send + 'static,
    ) {
        self.aus();
        self.laeuft = Arc::new(AtomicBool::new(true));
        let lauf = Lauf {
            namen: Box::new(namen),
            melden: Box::new(melden),
            laeuft: self.laeuft.clone(),
        };
        // Abstürze fängt der Faden ab; er lebt so lange wie `self`.
        let _ = self.auftraege.send(lauf);
    }

    /// Mikrofon aus, ab sofort: Danach Gesprochenes wird nicht mehr aufgenommen.
    pub fn aus(&self) {
        self.laeuft.store(false, Ordering::Relaxed);
    }
}

impl Drop for Dienst {
    fn drop(&mut self) {
        self.aus();
    }
}

fn arbeiten(ablage: &Path, neue: &Receiver<Lauf>) {
    let mut erkenner: Option<Erkenner> = None;
    while let Ok(Lauf {
        namen,
        melden,
        laeuft,
    }) = neue.recv()
    {
        let ergebnis = catch_unwind(AssertUnwindSafe(|| {
            ein_lauf(ablage, namen, &laeuft, &mut erkenner, &melden)
        }));
        melden(Meldung::Aus(match ergebnis {
            Ok(r) => r.err(),
            Err(_) => Some(
                tr!(
                    "Die Spracherkennung ist abgestürzt.",
                    "Speech recognition crashed."
                )
                .into(),
            ),
        }));
    }
}

fn ein_lauf(
    ablage: &Path,
    namen: Namen,
    laeuft: &Arc<AtomicBool>,
    erkenner: &mut Option<Erkenner>,
    melden: &dyn Fn(Meldung),
) -> Result<(), String> {
    let ordner = modell::pfad(ablage);
    if !modell::vollstaendig(&ordner) {
        melden(Meldung::ModellFehlt);
        return Ok(());
    }
    // Erst aufnehmen, dann laden: So geht nichts verloren, was sofort gesprochen wird.
    let mut aufnahme = Aufnahme::starten(laeuft.clone()).map_err(|e| e.to_string())?;
    let e = match erkenner {
        Some(e) => e,
        None => {
            // Die Hälfte der logischen Kerne sind meist die echten.
            let kerne = std::thread::available_parallelism().map_or(2, usize::from);
            erkenner.insert(Erkenner::laden(&ordner, kerne / 2).map_err(|e| e.to_string())?)
        }
    };
    let namen = namen();
    zuhoeren(
        || {
            std::thread::sleep(Duration::from_millis(60));
            let ende = !laeuft.load(Ordering::Relaxed);
            let (ton, fehler) = aufnahme.abholen(ende);
            (ton, ende, fehler.map(|e| e.to_string()))
        },
        |stueck| e.erkennen(stueck, &namen).angesagt,
        melden,
    )
}

/// So lange völlige Stille gilt als „kein Ton“.
const STUMM_NACH: usize = 4 * RATE;

/// Holt Ton (`(Ton, Ende?, Fehler)`), bis er endet, und meldet die erkannten Stücke. Auch nach
/// einem Fehler wird noch erkannt, was schon gesprochen ist.
fn zuhoeren(
    mut holen: impl FnMut() -> (Vec<f32>, bool, Option<String>),
    erkennen: impl Fn(&[f32]) -> String,
    melden: &dyn Fn(Meldung),
) -> Result<(), String> {
    let erkannt = |stueck: Vec<f32>| {
        let text = erkennen(&stueck);
        if !text.is_empty() {
            melden(Meldung::Text(text));
        }
    };
    let mut schnitt = Schnitt::default();
    // Abtastwerte, solange noch gar nichts zu hören war
    let mut stumm = Some(0);
    let mut stimme = false;
    loop {
        let (ton, ende, fehler) = holen();
        if let Some(n) = stumm {
            if ton.iter().any(|w| w.abs() > 1e-5) {
                stumm = None;
            } else {
                stumm = Some(n + ton.len());
                if n + ton.len() >= STUMM_NACH {
                    stumm = None;
                    melden(Meldung::Stumm);
                }
            }
        }
        let stuecke = schnitt.weiter(&ton);
        if schnitt.spricht() != stimme {
            stimme = !stimme;
            melden(Meldung::Stimme(stimme));
        }
        stuecke.into_iter().for_each(&erkannt);
        if ende || fehler.is_some() {
            schnitt.rest().into_iter().for_each(&erkannt);
            return fehler.map_or(Ok(()), Err);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn laufen(portionen: Vec<(Vec<f32>, bool, Option<String>)>) -> (Vec<Meldung>, Option<String>) {
        let aus = RefCell::new(Vec::new());
        let mut p = portionen.into_iter();
        let r = zuhoeren(
            || p.next().unwrap(),
            |s| format!("{:.0}", s.len() as f32 / RATE as f32),
            &|m| {
                if !matches!(m, Meldung::Stimme(_)) {
                    aus.borrow_mut().push(m);
                }
            },
        );
        (aus.into_inner(), r.err())
    }

    fn laut(s: usize) -> Vec<f32> {
        (0..s * RATE)
            .map(|i| if i % 80 < 40 { 0.1 } else { -0.1 })
            .collect()
    }

    #[test]
    fn stuecke_der_reihe_nach_und_rest_nach_fehler() {
        let still = vec![0.0; RATE];
        let (m, fehler) = laufen(vec![
            (laut(3), false, None),
            (still, false, None),
            (laut(5), false, Some("abgezogen".into())),
        ]);
        assert_eq!(m, [Meldung::Text("3".into()), Meldung::Text("5".into())]);
        assert_eq!(fehler.as_deref(), Some("abgezogen"));
    }

    #[test]
    fn stumm_nur_einmal() {
        let still = vec![0.0; 5 * RATE];
        let (m, fehler) = laufen(vec![
            (still.clone(), false, None),
            (still.clone(), false, None),
            (still, true, None),
        ]);
        assert_eq!((m, fehler), (vec![Meldung::Stumm], None));
    }

    #[test]
    fn ohne_modell_kein_mikrofon() {
        let d = tempfile::tempdir().unwrap();
        let (s, e) = channel();
        let mut dienst = Dienst::starten(d.path().into()).unwrap();
        for _ in 0..2 {
            let s = s.clone();
            dienst.an(Vec::new, move |m| {
                let _ = s.send(m);
            });
            assert_eq!(e.recv().unwrap(), Meldung::ModellFehlt);
            assert_eq!(e.recv().unwrap(), Meldung::Aus(None));
        }
        drop((dienst, s));
        assert!(e.recv().is_err(), "der Faden endet");
    }
}
