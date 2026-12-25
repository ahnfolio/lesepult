//! Probe der Erkennung „Felder und Zeilen aus dem Foto“ an einer Arbeitskopie (nur lesen):
//!
//! ```text
//! cargo run -p lesepult-kern --example layout_probe -- <bild.jpg> [aus|an|auto]
//! ```
//!
//! Gibt Blöcke und Zeilen und die Seitenfläche als JSON aus (Bruchteile von Breite und Höhe).
//! Schreibt nichts.

use lesepult_kern::layout::{Doppelseiten, layout, seitenflaeche};
use serde_json::json;

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(pfad) = args.next() else {
        eprintln!("Aufruf: layout_probe <bild> [aus|an|auto]");
        std::process::exit(2);
    };
    let doppelseiten = Doppelseiten::aus_text(&args.next().unwrap_or_else(|| "auto".into()));
    let bild = match image::open(&pfad) {
        Ok(b) => b.to_luma8(),
        Err(e) => {
            eprintln!("Bild {pfad}: {e}");
            std::process::exit(1);
        }
    };
    let start = std::time::Instant::now();
    let l = layout(&bild, doppelseiten);
    let ms = start.elapsed().as_millis();
    let bloecke: Vec<_> = l
        .bloecke
        .iter()
        .map(|b| {
            json!({
                "kasten": b.kasten,
                "zeilen": b.zeilen.iter().map(|z| json!([z.y, z.x0, z.x1, z.spalten])).collect::<Vec<_>>(),
            })
        })
        .collect();
    let aus = json!({
        "breite": bild.width(),
        "hoehe": bild.height(),
        "doppelseite": l.doppelseite,
        "bund": l.bund,
        "seitenflaeche": seitenflaeche(&bild),
        "millisekunden": ms,
        "bloecke": bloecke,
    });
    println!("{}", serde_json::to_string_pretty(&aus).expect("JSON"));
}
