//! Task 25k: Probe an echten Fotos (nur Kennzahlen). Läuft nur auf Wunsch:
//!
//! ```text
//! LESEPULT_PROBE=<ordner mit Kopien> cargo test -p lesepult-kern --release --test layout_echt -- --ignored --nocapture
//! ```
//!
//! Liest jedes `*.jpg`/`*.png` im Ordner (auch in Unterordnern), druckt je Foto Seitenfläche,
//! Linien, Blöcke und Zeilen je Block und prüft: kein Absturz; beim Übernehmen in eine
//! erfundene Seite (so viele Textzeilen, wie erkannt wurden, eine mehr und eine weniger) geht
//! kein Text verloren; kein Feld liegt außerhalb der Seitenfläche (Task 25m, Ruling R86: sie
//! gilt als Zuschnitt), und `layout_im_zuschnitt` mit der Seitenfläche erkennt ebenso nichts
//! außerhalb. Es wird nichts geschrieben; keine Fotos im Repository.

use std::path::{Path, PathBuf};

use lesepult_kern::layout::{
    Doppelseiten, anwenden, erkennungsmaske, layout, layout_im_zuschnitt, linien, seitenflaeche,
    zuordnen,
};
use lesepult_kern::seite::Seite;
use serde_json::{Value, json};

fn fotos(ordner: &Path, aus: &mut Vec<PathBuf>) {
    let Ok(eintraege) = std::fs::read_dir(ordner) else {
        return;
    };
    let mut liste: Vec<PathBuf> = eintraege.filter_map(|e| e.ok().map(|e| e.path())).collect();
    liste.sort();
    for p in liste {
        if p.is_dir() {
            fotos(&p, aus);
        } else if p
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "jpg" | "jpeg" | "png"))
        {
            aus.push(p);
        }
    }
}

fn texte(s: &Seite) -> Vec<String> {
    (0..s.zeilen_anzahl())
        .map(|i| {
            s.zeile(i)
                .and_then(|z| z.get("text"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned()
        })
        .collect()
}

#[test]
#[ignore = "braucht Fotos: LESEPULT_PROBE=<ordner>"]
fn echte_fotos_kennzahlen() {
    let Some(ordner) = std::env::var_os("LESEPULT_PROBE") else {
        eprintln!("LESEPULT_PROBE nicht gesetzt – nichts zu tun");
        return;
    };
    let mut liste = Vec::new();
    fotos(Path::new(&ordner), &mut liste);
    assert!(!liste.is_empty(), "keine Fotos in {ordner:?}");
    for pfad in liste {
        let bild = image::open(&pfad).expect("Foto lesbar").to_luma8();
        let start = std::time::Instant::now();
        let l = layout(&bild, Doppelseiten::Auto);
        let ms = start.elapsed().as_millis();
        let f = seitenflaeche(&bild);
        let ls = linien(&erkennungsmaske(&bild), f);
        let zeilen: Vec<usize> = l.bloecke.iter().map(|b| b.zeilen.len()).collect();
        let spalten = l
            .bloecke
            .iter()
            .flat_map(|b| &b.zeilen)
            .filter(|z| !z.spalten.is_empty())
            .count();
        println!(
            "{} seite={f:?} linien={}w/{}s bloecke={} zeilen={zeilen:?} mit_spalten={spalten} doppel={} ms={ms}",
            pfad.file_name().unwrap_or_default().to_string_lossy(),
            ls.iter().filter(|l| l.waagerecht).count(),
            ls.iter().filter(|l| !l.waagerecht).count(),
            l.bloecke.len(),
            l.doppelseite,
        );
        // Task 25m: nichts außerhalb der Seitenfläche (bzw. des Zuschnitts)
        let innen = |k: [f64; 4]| {
            k[0] >= f[0] - 0.002
                && k[1] >= f[1] - 0.002
                && k[2] <= f[2] + 0.002
                && k[3] <= f[3] + 0.002
        };
        for b in &l.bloecke {
            assert!(
                innen(b.kasten),
                "{pfad:?}: Feld {:?} außerhalb von {f:?}",
                b.kasten
            );
        }
        let z = layout_im_zuschnitt(&bild, f, Doppelseiten::Auto);
        for b in &z.bloecke {
            assert!(
                innen(b.kasten),
                "{pfad:?}: Zuschnitt, Feld {:?} außerhalb",
                b.kasten
            );
        }
        println!(
            "  zuschnitt: bloecke={} zeilen={}",
            z.bloecke.len(),
            z.bloecke.iter().map(|b| b.zeilen.len()).sum::<usize>()
        );
        // Nie Text verlieren: erfundene Seiten mit weniger, gleich vielen und mehr Zeilen
        let n: usize = zeilen.iter().sum();
        for anzahl in [n.saturating_sub(1), n, n + 1] {
            let zs: Vec<Value> = (0..anzahl)
                .map(|i| json!({"n": i + 1, "text": format!("Zeile {}", i + 1)}))
                .collect();
            let mut s = Seite::aus_bytes(
                json!({"bild": "x.jpg", "zeilen": zs})
                    .to_string()
                    .as_bytes(),
            )
            .expect("Seite");
            let vorher = texte(&s);
            let (_, paare) = zuordnen(&s, &l);
            anwenden(&mut s, &l, &paare);
            let nachher = texte(&s);
            for t in &vorher {
                assert_eq!(
                    nachher.iter().filter(|n| *n == t).count(),
                    1,
                    "{pfad:?}: {t} verloren oder doppelt"
                );
            }
        }
    }
}
