//! Schneidet die laufende Aufnahme an Sprechpausen in Stücke für die Erkennung.

use crate::wav::RATE;

/// Der Pegel wird je 30 ms gemessen.
const FENSTER: usize = RATE * 30 / 1000;

const fn fenster(ms: usize) -> usize {
    ms / 30
}

/// So lange Stille beendet ein Stück.
const PAUSE: usize = fenster(600);
/// Stille, die vor und nach der Sprache im Stück bleibt.
const RAND: usize = fenster(300);
/// Weniger Stimme ist ein Geräusch, kein Wort.
const MINDESTENS: usize = fenster(150);
/// Längere Stücke werden an der leisesten Stelle der zweiten Hälfte geteilt.
const HOECHSTENS: usize = fenster(25_000);
/// Stimme ist lauter als das 2,5-Fache des Ruhepegels, mindestens aber so laut.
const FAKTOR: f32 = 2.5;
const LEISESTE: f32 = 0.004;
/// Lauter ist auch ein unruhiger Raum nicht; schützt den Beginn mitten im Wort.
const RUHE_HOECHSTENS: f32 = 0.02;

#[derive(Debug)]
pub struct Schnitt {
    ton: Vec<f32>,
    /// je vollem Fenster von `ton`: Pegel, Stimme?
    pegel: Vec<(f32, bool)>,
    ruhe: f32,
}

impl Default for Schnitt {
    fn default() -> Self {
        Self {
            ton: Vec::new(),
            pegel: Vec::new(),
            ruhe: LEISESTE / FAKTOR,
        }
    }
}

impl Schnitt {
    /// Nimmt weiteren Ton auf (16 kHz, mono) und gibt die fertigen Stücke zurück.
    pub fn weiter(&mut self, ton: &[f32]) -> Vec<Vec<f32>> {
        self.ton.extend_from_slice(ton);
        let mut fertig = Vec::new();
        while (self.pegel.len() + 1) * FENSTER <= self.ton.len() {
            let von = self.pegel.len() * FENSTER;
            let f = &self.ton[von..von + FENSTER];
            let p = (f.iter().map(|w| w * w).sum::<f32>() / FENSTER as f32).sqrt();
            // Der Ruhepegel folgt leiseren Stellen sofort, lauteren langsam (7 % je Sekunde).
            self.ruhe = p.min(self.ruhe * 1.002).clamp(1e-5, RUHE_HOECHSTENS);
            let stimme = p > (self.ruhe * FAKTOR).max(LEISESTE);
            self.pegel.push((p, stimme));
            fertig.extend(self.schneiden());
        }
        fertig
    }

    /// War in den letzten Augenblicken eine Stimme zu hören?
    pub fn spricht(&self) -> bool {
        self.pegel.iter().rev().take(RAND).any(|(_, s)| *s)
    }

    /// Ende der Aufnahme: das angefangene Stück.
    pub fn rest(&mut self) -> Option<Vec<f32>> {
        let n = self.pegel.len();
        let stueck = self.genug_stimme().then(|| self.ton.clone());
        self.verwerfen(n);
        self.ton.clear();
        stueck
    }

    fn genug_stimme(&self) -> bool {
        self.pegel.iter().filter(|(_, s)| *s).count() >= MINDESTENS
    }

    fn schneiden(&mut self) -> Option<Vec<f32>> {
        let n = self.pegel.len();
        let Some(letzte) = self.pegel.iter().rposition(|(_, s)| *s) else {
            // nur Stille: den Vorlauf behalten
            self.verwerfen(n.saturating_sub(RAND));
            return None;
        };
        if n - 1 - letzte >= PAUSE {
            let stueck = self
                .genug_stimme()
                .then(|| self.ton[..(letzte + 1 + RAND) * FENSTER].to_vec());
            self.verwerfen(n - RAND);
            return stueck;
        }
        if n >= HOECHSTENS {
            let leiseste = (n / 2..n - 1)
                .min_by(|a, b| self.pegel[*a].0.total_cmp(&self.pegel[*b].0))
                .unwrap_or(n - 1);
            let bis = leiseste + 1;
            let stueck = self.ton[..bis * FENSTER].to_vec();
            self.verwerfen(bis);
            return Some(stueck);
        }
        None
    }

    fn verwerfen(&mut self, n: usize) {
        self.ton.drain(..n * FENSTER);
        self.pegel.drain(..n);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `laut` als Ton von 200 Hz, dazu leises Rauschen.
    fn ton(teile: &[(f32, f32)]) -> Vec<f32> {
        let mut z = 1_u32;
        teile
            .iter()
            .flat_map(|&(s, laut)| (0..(s * RATE as f32) as usize).map(move |i| (i, laut)))
            .map(|(i, laut)| {
                z = z.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let rauschen = (z >> 16) as f32 / 65_536.0 - 0.5;
                laut * (i as f32 * 200.0 * std::f32::consts::TAU / RATE as f32).sin()
                    + 0.002 * rauschen
            })
            .collect()
    }

    /// Wie vom Mikrofon: in kleinen, ungeraden Portionen.
    fn stuecke(ton: &[f32]) -> Vec<f32> {
        let mut s = Schnitt::default();
        let mut aus: Vec<Vec<f32>> = ton.chunks(777).flat_map(|c| s.weiter(c)).collect();
        aus.extend(s.rest());
        aus.iter().map(|a| a.len() as f32 / RATE as f32).collect()
    }

    #[test]
    fn pause_trennt() {
        let s = stuecke(&ton(&[
            (1.0, 0.0),
            (1.5, 0.1),
            (1.0, 0.0),
            (0.8, 0.1),
            (0.9, 0.0),
        ]));
        assert_eq!(s.len(), 2, "{s:?}");
        assert!(
            (s[0] - 2.1).abs() < 0.1 && (s[1] - 1.4).abs() < 0.1,
            "{s:?}"
        );
    }

    #[test]
    fn kurze_pause_trennt_nicht() {
        assert_eq!(
            stuecke(&ton(&[(1.0, 0.1), (0.4, 0.0), (1.0, 0.1)])).len(),
            1
        );
    }

    #[test]
    fn stille_und_knacken_ergeben_nichts() {
        assert!(stuecke(&ton(&[(5.0, 0.0)])).is_empty());
        assert!(stuecke(&ton(&[(1.0, 0.0), (0.06, 0.3), (1.5, 0.0)])).is_empty());
        assert!(stuecke(&[]).is_empty());
    }

    /// Beginn mitten im Wort, leises Mikrofon.
    #[test]
    fn sofort_gesprochen() {
        assert_eq!(
            stuecke(&ton(&[(1.0, 0.1), (1.0, 0.0), (1.0, 0.02)])).len(),
            2
        );
    }

    #[test]
    fn lange_rede_verliert_nichts() {
        let t = ton(&[(17.0, 0.1), (0.2, 0.0), (22.8, 0.1)]);
        let s = stuecke(&t);
        assert_eq!(s.len(), 2, "{s:?}");
        assert!((s[0] - 17.1).abs() < 0.2, "an der leisen Stelle: {s:?}");
        assert!((s.iter().sum::<f32>() - 40.0).abs() < 0.001, "{s:?}");
    }
}
