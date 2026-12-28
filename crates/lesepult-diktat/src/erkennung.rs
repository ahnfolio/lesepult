//! Spracherkennung mit Parakeet TDT v3 (NVIDIA) über sherpa-onnx, lokal auf dem Prozessor.

use std::path::Path;

use sherpa_onnx::{OfflineRecognizer, OfflineRecognizerConfig, OfflineTransducerModelConfig};

use crate::modell;
use crate::wav::RATE;

#[derive(Debug, thiserror::Error)]
pub enum ErkennungsFehler {
    #[error("{}", tr!("Das Sprachmodell fehlt oder ist unvollständig", "The speech model is missing or incomplete"))]
    Fehlt,
    #[error("{}", tr!("Das Sprachmodell lässt sich nicht laden", "The speech model cannot be loaded"))]
    Laden,
    #[error("{}", trf!("Das Sprachmodell liegt in einem Ordner mit Umlaut oder Sonderzeichen: {0}", "The speech model is in a folder with an umlaut or special character: {0}", .0))]
    Pfad(String),
}

/// Wie stark Namen aus der Liste bevorzugt werden. Probiert am 23.12.2026: 1 ändert kaum
/// etwas, 3 trifft die meisten Namen, ohne sie in andere Sätze hineinzulesen.
const NAMEN_GEWICHT: f32 = 3.0;

/// Ein geladenes Sprachmodell (braucht rund 1 GB Arbeitsspeicher).
pub struct Erkenner {
    r: OfflineRecognizer,
}

impl Erkenner {
    /// Lädt das Modell aus seinem Ordner ([`modell::pfad`]).
    pub fn laden(ordner: &Path, threads: usize) -> Result<Self, ErkennungsFehler> {
        // sherpa-onnx beendet bei fehlenden Dateien unter Umständen das ganze Programm.
        if !modell::vollstaendig(ordner) {
            return Err(ErkennungsFehler::Fehlt);
        }
        if !pfad_geht(ordner) {
            return Err(ErkennungsFehler::Pfad(ordner.display().to_string()));
        }
        let datei = |name: &str| {
            let p = ordner.join(name);
            p.to_str().map(str::to_owned).ok_or(ErkennungsFehler::Laden)
        };
        let mut k = OfflineRecognizerConfig::default();
        k.model_config.transducer = OfflineTransducerModelConfig {
            encoder: Some(datei(modell::ENCODER)?),
            decoder: Some(datei(modell::DECODER)?),
            joiner: Some(datei(modell::JOINER)?),
        };
        k.model_config.tokens = Some(datei(modell::TOKENS)?);
        k.model_config.model_type = Some("nemo_transducer".into());
        k.model_config.provider = Some("cpu".into());
        k.model_config.num_threads = i32::try_from(threads.max(1)).unwrap_or(1);
        // für die Namensliste
        k.model_config.modeling_unit = Some("bpe".into());
        k.model_config.bpe_vocab = Some(datei(modell::BPE)?);
        k.decoding_method = Some("modified_beam_search".into());
        k.hotwords_score = NAMEN_GEWICHT;
        OfflineRecognizer::create(&k)
            .map(|r| Self { r })
            .ok_or(ErkennungsFehler::Laden)
    }

    /// Erkennt ein Stück Ton (16 kHz, mono). `namen`: siehe [`crate::namen::namen`].
    /// Stille ergibt leeren Text.
    pub fn erkennen(&self, ton: &[f32], namen: &[String]) -> Erkannt {
        // Für weniger als 0,1 s gibt es nichts zu erkennen.
        if ton.len() < RATE / 10 {
            return Erkannt::default();
        }
        let liste = liste(namen);
        let s = if liste.is_empty() {
            self.r.create_stream()
        } else {
            self.r.create_stream_with_hotwords(&liste)
        };
        s.accept_waveform(RATE as i32, ton);
        self.r.decode(&s);
        s.get_result()
            .map(|e| {
                let zeiten = e.timestamps.unwrap_or_default();
                Erkannt {
                    text: e.text.trim().to_owned(),
                    ..mit_ansagen(&e.tokens, &zeiten, ton)
                }
            })
            .unwrap_or_default()
    }
}

/// Ergebnis für ein Stück.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Erkannt {
    /// Wie das Modell es schreibt.
    pub text: String,
    /// Derselbe Text; ein Satzzeichen, das ausgesprochen wurde, steht als Wort da („Komma“).
    pub angesagt: String,
    /// Satzzeichen: Zeichen und Sekunden Stimme an seiner Stelle, beim letzten danach.
    pub zeichen: Vec<(char, f32)>,
}

/// Ab so viel Stimme (Sekunden) an der Stelle eines Satzzeichens wurde es ausgesprochen.
///
/// Parakeet schreibt für das gesprochene Wort „Komma“ meist „,“, setzt aber auch selbst
/// Kommas. Gemessen am 24.12.2026 mit einer Computerstimme in zwei Geschwindigkeiten:
/// ausgesprochen 0,36–0,54 s, selbst gesetzt höchstens 0,24 s.
const ANGESAGT_AB: f32 = 0.3;

/// Dasselbe für das letzte Zeichen: so viel Stimme kommt danach noch. Mit derselben
/// Computerstimme: ausgesprochen ab 0,15 s, sonst höchstens 0,09 s.
const ANGESAGT_ENDE_AB: f32 = 0.12;

/// Setzt ausgesprochene Satzzeichen als Wort ein. `zeiten`: Beginn je Token in Sekunden.
fn mit_ansagen(tokens: &[String], zeiten: &[f32], ton: &[f32]) -> Erkannt {
    const FENSTER: usize = RATE * 30 / 1000;
    let pegel: Vec<f32> = ton
        .chunks(FENSTER)
        .map(|c| (c.iter().map(|w| w * w).sum::<f32>() / c.len() as f32).sqrt())
        .collect();
    let schwelle = 0.1 * pegel.iter().copied().fold(0.0, f32::max);
    let stimme = |von: f32, bis: f32| {
        let i = |t: f32| ((t.max(0.0) * RATE as f32) as usize / FENSTER).min(pegel.len());
        let laut = pegel[i(von)..i(bis).max(i(von))]
            .iter()
            .filter(|p| **p > schwelle)
            .count();
        (laut * FENSTER) as f32 / RATE as f32
    };
    let mut e = Erkannt::default();
    for (k, t) in tokens.iter().enumerate() {
        let wort = match t.trim() {
            "," => "Komma",
            // „3.“ ist eine Ordnungszahl
            "." if k > 0
                && (k + 1 == tokens.len()
                    || !tokens[k - 1].ends_with(|c: char| c.is_ascii_digit())) =>
            {
                "Punkt"
            }
            _ => "",
        };
        let bereich = if k + 1 == tokens.len() {
            let ende = ton.len() as f32 / RATE as f32;
            zeiten.get(k).map(|von| (*von, ende, ANGESAGT_ENDE_AB))
        } else {
            k.checked_sub(1)
                .and_then(|v| Some((*zeiten.get(v)?, *zeiten.get(k + 1)?, ANGESAGT_AB)))
        };
        if !wort.is_empty()
            && let Some((von, bis, ab)) = bereich
        {
            let s = stimme(von, bis);
            e.zeichen.extend(t.trim().chars().map(|c| (c, s)));
            if s >= ab {
                e.angesagt.push(' ');
                e.angesagt.push_str(wort);
                continue;
            }
        }
        e.angesagt.push_str(t);
    }
    e.angesagt = e.angesagt.trim().to_owned();
    e
}

/// Unter Windows öffnet sherpa-onnx `bpe.vocab` über den Zeichensatz des Programms und
/// beendet es, wenn das misslingt. Mit Umlauten im Pfad geht das nur, wenn das Programm UTF-8
/// eingestellt hat (`utf8.manifest`, ab Windows 10 Version 1903).
fn pfad_geht(ordner: &Path) -> bool {
    #[cfg(windows)]
    {
        const UTF8: u32 = 65001;
        // SAFETY: Die Funktion hat keine Voraussetzungen.
        let zeichensatz = unsafe { windows_sys::Win32::Globalization::GetACP() };
        zeichensatz == UTF8 || ordner.to_str().is_some_and(str::is_ascii)
    }
    #[cfg(not(windows))]
    {
        ordner.to_str().is_some()
    }
}

/// Namensliste, wie sherpa-onnx sie erwartet (mit `/` getrennt). Ein einziges Wort mit
/// unbekannten Zeichen machte die ganze Liste unwirksam; solche bleiben weg.
fn liste(namen: &[String]) -> String {
    let geht = |c: char| c.is_ascii_alphabetic() || "äöüÄÖÜß -".contains(c);
    namen
        .iter()
        .map(|n| n.trim())
        .filter(|n| !n.is_empty() && n.chars().all(geht))
        .collect::<Vec<_>>()
        .join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn liste_ohne_unbekannte_zeichen() {
        let n = ["Hößl", "a/b", " ", "", "Kaſpar", "x\0y", "neue Zeile"].map(String::from);
        assert_eq!(liste(&n), "Hößl/neue Zeile");
        assert_eq!(liste(&[]), "");
    }

    #[test]
    fn ausgesprochenes_komma_ist_lauter() {
        let tokens = [" Anna", ",", " Maria", ",", " den", " 3", ".", " März", "."];
        let tokens = tokens.map(String::from);
        let zeiten = [0.0, 0.3, 0.9, 1.3, 1.5, 1.8, 2.0, 2.4, 2.8];
        // Stimme, nur zwischen „Maria“ und „den“ eine Pause
        let mut ton = vec![0.2; 3 * RATE];
        ton[RATE..RATE * 3 / 2].fill(0.0);
        ton[RATE * 14 / 5..].fill(0.0);
        let e = mit_ansagen(&tokens, &zeiten, &ton);
        assert_eq!(e.angesagt, "Anna Komma Maria, den 3. März.");
        assert_eq!(e.zeichen.len(), 3, "{:?}", e.zeichen);
        // nach dem letzten Zeichen spricht noch jemand: „Punkt“
        ton[RATE * 14 / 5..].fill(0.2);
        let e = mit_ansagen(&tokens, &zeiten, &ton);
        assert_eq!(e.angesagt, "Anna Komma Maria, den 3. März Punkt");
        // ohne Zeiten bleibt der Text
        let e = mit_ansagen(&tokens, &[], &ton);
        assert_eq!(e.angesagt, "Anna, Maria, den 3. März.");
        assert_eq!(mit_ansagen(&[], &[], &[]), Erkannt::default());
    }

    #[test]
    fn ohne_modell_ein_fehler() {
        let d = tempfile::tempdir().unwrap();
        let r = Erkenner::laden(d.path(), 1);
        assert!(matches!(r, Err(ErkennungsFehler::Fehlt)));
    }
}
