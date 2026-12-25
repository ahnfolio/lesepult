//! WAV-Dateien lesen (16 kHz, mono, 16 bit), für Messung und Tests.

/// Abtastrate, mit der die Erkennung arbeitet.
pub const RATE: usize = 16_000;

/// Abtastwerte (−1 … 1) aus einer WAV-Datei.
pub fn lesen(b: &[u8]) -> Result<Vec<f32>, &'static str> {
    const FORMAT: &str = "Ton muss 16 kHz, mono, 16 bit sein";
    if b.len() < 12 || &b[..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        return Err("keine WAV-Datei");
    }
    let mut rest = &b[12..];
    let mut passt = false;
    while rest.len() >= 8 {
        let laenge = u32::from_le_bytes([rest[4], rest[5], rest[6], rest[7]]) as usize;
        let inhalt = &rest[8..rest.len().min(laenge.saturating_add(8))];
        match &rest[..4] {
            b"fmt " => {
                if inhalt.len() < 16 {
                    return Err(FORMAT);
                }
                let u16_bei = |i| u16::from_le_bytes([inhalt[i], inhalt[i + 1]]);
                let rate = u32::from_le_bytes([inhalt[4], inhalt[5], inhalt[6], inhalt[7]]);
                passt = (u16_bei(0), u16_bei(2), rate as usize, u16_bei(14)) == (1, 1, RATE, 16);
            }
            b"data" => {
                if !passt {
                    return Err(FORMAT);
                }
                return Ok(inhalt
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|p| f32::from(i16::from_le_bytes(*p)) / 32768.0)
                    .collect());
            }
            _ => {}
        }
        // Abschnitte beginnen auf geraden Stellen.
        let weiter = laenge.saturating_add(8 + laenge % 2).min(rest.len());
        rest = &rest[weiter..];
    }
    Err("WAV-Datei ohne Ton")
}
