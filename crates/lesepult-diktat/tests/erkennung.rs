//! Namensliste, WAV und (nur auf Wunsch, mit echtem Modell) die Erkennung.

use std::sync::atomic::AtomicBool;

use lesepult_diktat::erkennung::Erkenner;
use lesepult_diktat::{modell, namen, wav};
use lesepult_kern::seite::Seite;
use serde_json::json;

const PROBE: &[u8] = include_bytes!("daten/probe-de.wav");

fn seite(zeilen: &[&str]) -> Seite {
    let z: Vec<_> = zeilen.iter().map(|t| json!({"text": t})).collect();
    Seite::aus_bytes(json!({"zeilen": z}).to_string().as_bytes()).unwrap()
}

#[test]
fn namen_aus_wortliste_und_seite() {
    let s = seite(&[
        "heute kam Kaspar Hößl aus Retzbach",
        "Gg. [?Müller] ⟨Kind⟩ [?] ⟨?⟩ Kaspar, in Zellingen.",
    ]);
    assert_eq!(
        namen::namen(&s, "Amersbach\nein Endres\n"),
        [
            "Amersbach",
            "Endres",
            "Müller",
            "Kind",
            "Kaspar",
            "Zellingen",
            "Hößl",
            "Retzbach"
        ]
    );
}

#[test]
fn namen_begrenzt() {
    let viele: String = ('A'..='Z')
        .flat_map(|a| ('a'..='z').map(move |b| format!("{a}{b}{b} ")))
        .collect();
    assert_eq!(namen::namen(&seite(&[&viele]), "").len(), namen::HOECHSTENS);
}

#[test]
fn wav_lesen() {
    let ton = wav::lesen(PROBE).unwrap();
    assert_eq!(ton.len(), 67_988);
    assert!(ton.iter().any(|w| w.abs() > 0.05));
    assert!(ton.iter().all(|w| w.abs() <= 1.0));
    assert!(wav::lesen(b"RIFF").is_err());
    assert!(wav::lesen(&PROBE[..30]).is_err());
    let mut stereo = PROBE.to_vec();
    stereo[22] = 2;
    assert!(wav::lesen(&stereo).is_err());
}

/// Mit dem echten Modell: `LESEPULT_MODELLE=… cargo test -p lesepult-diktat --release --
/// --ignored` (ohne die Variable: die Ablage der App). Fehlt das Modell dort, wird es geladen.
#[test]
#[ignore = "braucht das Sprachmodell (490 MB)"]
fn erkennt_die_probe() {
    let ablage = std::env::var_os("LESEPULT_MODELLE")
        .map(Into::into)
        .or_else(modell::ablage)
        .unwrap();
    let ordner = modell::laden(&ablage, &AtomicBool::new(false), |_| ()).unwrap();
    let e = Erkenner::laden(&ordner, 2).unwrap();
    let ton = wav::lesen(PROBE).unwrap();
    for namen in [vec![], vec!["Zellingen".to_owned()]] {
        let t = e.erkennen(&ton, &namen);
        assert!(!t.angesagt.contains("Komma"), "{t:?}");
        let t = t.angesagt;
        assert!(t.contains("schönes Wetter"), "{t}");
        assert!(t.contains("Zellingen"), "{t}");
    }
    // Stille und Rauschen ergeben keinen Text.
    assert_eq!(e.erkennen(&vec![0.0; 3 * wav::RATE], &[]).text, "");
    let mut z = 1_u32;
    let rauschen: Vec<f32> = (0..3 * wav::RATE)
        .map(|_| {
            z = z.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (z >> 16) as f32 / 65_536.0 * 0.01 - 0.005
        })
        .collect();
    assert_eq!(e.erkennen(&rauschen, &["Zellingen".to_owned()]).text, "");
    assert_eq!(e.erkennen(&[], &[]).text, "");
}
