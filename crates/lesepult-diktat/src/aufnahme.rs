//! Aufnahme vom Mikrofon. Der Ton bleibt im Arbeitsspeicher und wird nie abgelegt.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use sherpa_onnx::LinearResampler;

use crate::wav::RATE;

#[derive(Debug, thiserror::Error)]
pub enum AufnahmeFehler {
    #[error("{}", tr!("Kein Mikrofon gefunden", "No microphone found"))]
    KeinMikrofon,
    #[error("{}", trf!("Das Mikrofon lässt sich nicht öffnen: {0}", "The microphone cannot be opened: {0}", .0))]
    Oeffnen(String),
    #[error("{}", trf!("Die Aufnahme ist abgebrochen: {0}", "The recording was interrupted: {0}", .0))]
    Abgebrochen(String),
    #[error("{}", trf!("Das Tonformat des Mikrofons ({0}) wird nicht unterstützt", "The microphone’s audio format ({0}) is not supported", .0))]
    Format(String),
}

#[derive(Default)]
struct Puffer {
    /// mono, in der Abtastrate des Mikrofons
    ton: Vec<f32>,
    fehler: Option<String>,
}

type Geteilt = Arc<Mutex<Puffer>>;

/// Eine laufende Aufnahme; mit ihr endet sie.
pub struct Aufnahme {
    strom: Option<cpal::Stream>,
    puffer: Geteilt,
    /// `None`: Das Mikrofon liefert schon 16 kHz.
    umrechner: Option<LinearResampler>,
}

impl Aufnahme {
    /// Beginnt mit dem Standardmikrofon. Sobald `laeuft` falsch ist, wird nichts mehr
    /// aufgenommen.
    pub fn starten(laeuft: Arc<AtomicBool>) -> Result<Self, AufnahmeFehler> {
        let oeffnen = |e: cpal::Error| AufnahmeFehler::Oeffnen(e.to_string());
        let geraet = cpal::default_host()
            .default_input_device()
            .ok_or(AufnahmeFehler::KeinMikrofon)?;
        let k = geraet.default_input_config().map_err(oeffnen)?;
        let umrechner = umrechner(k.sample_rate())?;
        let puffer = Geteilt::default();
        let strom = match k.sample_format() {
            SampleFormat::F32 => strom::<f32>(&geraet, &k, &puffer, laeuft),
            SampleFormat::I16 => strom::<i16>(&geraet, &k, &puffer, laeuft),
            SampleFormat::I32 => strom::<i32>(&geraet, &k, &puffer, laeuft),
            SampleFormat::U16 => strom::<u16>(&geraet, &k, &puffer, laeuft),
            SampleFormat::U8 => strom::<u8>(&geraet, &k, &puffer, laeuft),
            f => return Err(AufnahmeFehler::Format(f.to_string())),
        }
        .map_err(oeffnen)?;
        strom.play().map_err(oeffnen)?;
        Ok(Self {
            strom: Some(strom),
            puffer,
            umrechner,
        })
    }

    /// Der Ton seit dem letzten Abholen (16 kHz, mono), auch wenn die Aufnahme inzwischen
    /// abgebrochen ist. `ende`: Das Mikrofon geht aus, danach kommt nichts mehr.
    pub fn abholen(&mut self, ende: bool) -> (Vec<f32>, Option<AufnahmeFehler>) {
        if ende {
            self.strom = None;
        }
        let (ton, fehler) = {
            let mut p = self.puffer.lock().unwrap_or_else(PoisonError::into_inner);
            (std::mem::take(&mut p.ton), p.fehler.take())
        };
        let ton = match &self.umrechner {
            Some(u) if ende || !ton.is_empty() => u.resample(&ton, ende),
            _ => ton,
        };
        (ton, fehler.map(AufnahmeFehler::Abgebrochen))
    }
}

fn strom<T>(
    geraet: &cpal::Device,
    k: &cpal::SupportedStreamConfig,
    puffer: &Geteilt,
    laeuft: Arc<AtomicBool>,
) -> Result<cpal::Stream, cpal::Error>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let kanaele = usize::from(k.channels()).max(1);
    let (ton, fehler) = (puffer.clone(), puffer.clone());
    geraet.build_input_stream(
        k.config(),
        move |daten: &[T], _: &cpal::InputCallbackInfo| {
            if !laeuft.load(Ordering::Relaxed) {
                return;
            }
            let mut p = ton.lock().unwrap_or_else(PoisonError::into_inner);
            p.ton.extend(mono(daten, kanaele));
        },
        move |e: cpal::Error| {
            use cpal::ErrorKind::{DeviceChanged, RealtimeDenied, Xrun};
            // Diese unterbrechen die Aufnahme nicht.
            if !matches!(e.kind(), DeviceChanged | RealtimeDenied | Xrun) {
                let mut p = fehler.lock().unwrap_or_else(PoisonError::into_inner);
                p.fehler = Some(e.to_string());
            }
        },
        None,
    )
}

/// Mittelt die Kanäle.
fn mono<T>(daten: &[T], kanaele: usize) -> impl Iterator<Item = f32>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    daten.chunks_exact(kanaele).map(move |k| {
        let summe: f32 = k.iter().map(|&w| f32::from_sample_(w)).sum();
        summe / kanaele as f32
    })
}

/// Umrechner auf 16 kHz.
fn umrechner(rate: u32) -> Result<Option<LinearResampler>, AufnahmeFehler> {
    if rate as usize == RATE {
        return Ok(None);
    }
    i32::try_from(rate)
        .ok()
        .and_then(|r| LinearResampler::create(r, RATE as i32))
        .map(Some)
        .ok_or_else(|| AufnahmeFehler::Format(format!("{rate} Hz")))
}

/// Lauteste Stelle (Effektivwert über 30 ms): Kam überhaupt Sprache an?
pub fn pegel(ton: &[f32]) -> f32 {
    ton.chunks(RATE * 30 / 1000)
        .map(|c| (c.iter().map(|w| w * w).sum::<f32>() / c.len() as f32).sqrt())
        .fold(0.0, f32::max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kanaele_gemittelt() {
        let m: Vec<f32> = mono(&[0.5_f32, 0.1, -0.2, 0.2], 2).collect();
        assert!((m[0] - 0.3).abs() < 1e-6 && m[1].abs() < 1e-6 && m.len() == 2);
        let m: Vec<f32> = mono(&[i16::MIN, 0], 1).collect();
        assert_eq!(m, [-1.0, 0.0]);
    }

    /// Ein Ton von 440 Hz bleibt einer von 440 Hz und gleich laut.
    #[test]
    fn umrechnen_auf_16_khz() {
        for rate in [44_100_u32, 48_000, 16_000] {
            let w = std::f32::consts::TAU * 440.0 / rate as f32;
            let ton: Vec<f32> = (0..rate).map(|i| 0.5 * (i as f32 * w).sin()).collect();
            // in Portionen wie vom Mikrofon
            let neu: Vec<f32> = match umrechner(rate).unwrap() {
                Some(u) => {
                    let mut neu: Vec<f32> =
                        ton.chunks(480).flat_map(|c| u.resample(c, false)).collect();
                    neu.extend(u.resample(&[], true));
                    neu
                }
                None => ton,
            };
            assert!(neu.len().abs_diff(RATE) < 20, "{rate}: {}", neu.len());
            let nulldurchgaenge = neu.windows(2).filter(|p| p[0] < 0.0 && p[1] >= 0.0).count();
            assert!(
                nulldurchgaenge.abs_diff(440) < 3,
                "{rate}: {nulldurchgaenge}"
            );
            assert!(
                (pegel(&neu) - 0.354).abs() < 0.02,
                "{rate}: {}",
                pegel(&neu)
            );
        }
        assert_eq!(pegel(&[]), 0.0);
    }
}
