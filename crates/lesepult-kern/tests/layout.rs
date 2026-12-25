//! Task 25c/25k: Felder und Zeilen aus dem Foto (Blöcke aus Zeilenstücken, Zeilen im Block,
//! Bund, Seitenfläche, Linien, Zuordnung).
//!
//! Die Fotos werden hier **gezeichnet** (Papier 230, Tinte 40, „Schrift“ als Folgen kurzer
//! dunkler Rechtecke, Zeilenhöhe 30 px auf 1800 px); die Seiten sind **erfunden**.

use std::collections::HashSet;

use image::{GrayImage, Luma};
use lesepult_kern::felder::{feld_der_zeile, felder};
use lesepult_kern::layout::{
    Block, Doppelseiten, LageVorschlag, Layout, Linie, Paar, Zuordnung, anwenden, bloecke,
    erkennungsmaske, flecken_entfernen, layout, layout_im_zuschnitt, linien, seitenflaeche,
    seitenmaske, tintenmaske, zeilen_im_block, zuordnen,
};
use lesepult_kern::seite::Seite;
use serde_json::{Map, Value, json};

const PAPIER: u8 = 230;
const TINTE: u8 = 40;
const BREITE: u32 = 1200;
const HOEHE: u32 = 1800;

// ---------- Zeichnen ----------

struct Zufall(u64);

impl Zufall {
    fn zahl(&mut self, bis: u32) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) % u64::from(bis)) as u32
    }
}

fn blatt(w: u32, h: u32) -> GrayImage {
    GrayImage::from_pixel(w, h, Luma([PAPIER]))
}

fn rechteck(b: &mut GrayImage, x0: u32, x1: u32, y0: u32, y1: u32) {
    rechteck_wert(b, x0, x1, y0, y1, TINTE);
}

fn rechteck_wert(b: &mut GrayImage, x0: u32, x1: u32, y0: u32, y1: u32, v: u8) {
    for y in y0..y1.min(b.height()) {
        for x in x0..x1.min(b.width()) {
            b.put_pixel(x, y, Luma([v]));
        }
    }
}

/// Waagerechter Strich (3 px dick) von `x0` bis `x1` (Bruchteile) bei `y`, der über die
/// Breite um `steigt` Pixel nach oben läuft (von Hand gezogen).
fn waagerechter_strich(b: &mut GrayImage, y: f64, x0: f64, x1: f64, steigt: f64) {
    let (w, h) = (f64::from(b.width()), f64::from(b.height()));
    let (a, e) = ((x0 * w) as u32, (x1 * w) as u32);
    for x in a..e {
        let t = f64::from(x - a) / f64::from(e - a);
        let yc = (y * h - steigt * t).round() as u32;
        rechteck(b, x, x + 1, yc - 1, yc + 2);
    }
}

/// Senkrechter Strich (3 px dick) bei `x` von `y0` bis `y1` (Bruchteile).
fn senkrechter_strich(b: &mut GrayImage, x: f64, y0: f64, y1: f64) {
    let (w, h) = (f64::from(b.width()), f64::from(b.height()));
    let xc = (x * w).round() as u32;
    rechteck(b, xc - 1, xc + 2, (y0 * h) as u32, (y1 * h) as u32);
}

fn tinte_in(m: &GrayImage, x0: u32, x1: u32, y0: u32, y1: u32) -> usize {
    (y0..y1)
        .flat_map(|y| (x0..x1).map(move |x| (x, y)))
        .filter(|&(x, y)| m.get_pixel(x, y).0[0] > 0)
        .count()
}

/// Eine Schriftzeile mit Mitte `y` von `x0` bis `x1` (Bruchteile): Buchstaben 8–17 px breit,
/// hoch (30 px) oder klein (14 px), um `y` zentriert, Wortlücken dazwischen.
fn schrift(b: &mut GrayImage, y: f64, x0: f64, x1: f64, z: &mut Zufall) {
    let (w, h) = (f64::from(b.width()), f64::from(b.height()));
    let yc = (y * h).round() as u32;
    let mut x = (x0 * w).round() as u32;
    let ende = (x1 * w).round() as u32;
    let mut n = 0;
    while x + 10 < ende {
        let gw = (8 + z.zahl(10)).min(ende - 10 - x);
        let halb = if z.zahl(2) == 0 { 15 } else { 7 };
        rechteck(b, x, x + gw, yc - halb, yc + halb);
        x += gw + 4 + z.zahl(4);
        n += 1;
        if n % 6 == 0 {
            x += 16;
        }
    }
    rechteck(b, ende - 10, ende, yc - 15, yc + 15);
}

/// Schrift wie Kurrent in einer dichten Liste: Buchstaben aus zwei dünnen Grundstrichen im
/// Mittelband (±12 px, fast die Hälfte des Zeilenabstands) mit Verbindung unten, dazu (je
/// zu zwei Dritteln) Ober- und Unterlängen bis ±24 px – die Zwischenräume sind fast so dicht
/// wie das Mittelband (wie bei echter Schrift, z. B. Dickert VI/SAM_6260, nicht wie volle
/// Rechtecke). `luft`: zusätzlicher Abstand der Buchstaben (Pixel), für lockere Zeilen.
fn kurrent(b: &mut GrayImage, y: f64, x0: f64, x1: f64, luft: u32, z: &mut Zufall) {
    let (w, h) = (f64::from(b.width()), f64::from(b.height()));
    let yc = (y * h).round() as u32;
    let mut x = (x0 * w).round() as u32;
    let ende = (x1 * w).round() as u32;
    while x + 12 < ende {
        rechteck(b, x, x + 3, yc - 12, yc + 12);
        rechteck(b, x + 7, x + 10, yc - 12, yc + 12);
        rechteck(b, x, x + 10, yc + 10, yc + 12);
        if z.zahl(3) != 0 {
            rechteck(b, x + 7, x + 10, yc - 24, yc);
        }
        if z.zahl(3) != 0 {
            rechteck(b, x, x + 3, yc, yc + 24);
        }
        x += 14 + luft + z.zahl(3);
        if z.zahl(5) == 0 {
            x += 16;
        }
    }
}

fn ys_naeherungsweise(ist: &[f64], soll: &[f64], tol: f64) {
    assert_eq!(ist.len(), soll.len(), "{ist:?} gegen {soll:?}");
    for (a, b) in ist.iter().zip(soll) {
        assert!((a - b).abs() <= tol, "{ist:?} gegen {soll:?}");
    }
}

fn ys(b: &Block) -> Vec<f64> {
    b.zeilen.iter().map(|z| z.y).collect()
}

// ---------- Seiten ----------

fn seite(v: &Value) -> Seite {
    Seite::aus_bytes(v.to_string().as_bytes()).unwrap()
}

fn z(s: &Seite, i: usize) -> Map<String, Value> {
    s.zeile(i).unwrap().clone()
}

fn texte(s: &Seite) -> Vec<String> {
    (0..s.zeilen_anzahl())
        .map(|i| {
            z(s, i)
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned()
        })
        .collect()
}

fn vorschlag(y: f64, x0: f64, x1: f64) -> LageVorschlag {
    LageVorschlag {
        y,
        x0,
        x1,
        spalten: Vec::new(),
    }
}

/// Kopf wie DSC04898 (links 3, rechts 3 versetzt) und 4 Zeilen darunter.
fn kopf_layout() -> Layout {
    Layout {
        bloecke: vec![
            Block {
                kasten: [0.10, 0.19, 0.40, 0.27],
                zeilen: vec![
                    vorschlag(0.20, 0.10, 0.40),
                    vorschlag(0.23, 0.10, 0.38),
                    vorschlag(0.26, 0.10, 0.39),
                ],
            },
            Block {
                kasten: [0.60, 0.205, 0.90, 0.285],
                zeilen: vec![
                    vorschlag(0.215, 0.60, 0.90),
                    vorschlag(0.245, 0.60, 0.88),
                    vorschlag(0.275, 0.61, 0.90),
                ],
            },
            Block {
                kasten: [0.10, 0.35, 0.90, 0.46],
                zeilen: vec![
                    vorschlag(0.36, 0.10, 0.90),
                    vorschlag(0.39, 0.10, 0.89),
                    vorschlag(0.42, 0.10, 0.90),
                    vorschlag(0.45, 0.10, 0.70),
                ],
            },
        ],
        doppelseite: false,
        bund: None,
    }
}

/// Seite mit Zeilen `(y, text)` in dieser Reihenfolge.
fn seite_mit(zeilen: &[(Option<f64>, &str)]) -> Seite {
    let zs: Vec<Value> = zeilen
        .iter()
        .enumerate()
        .map(|(i, (y, t))| match y {
            Some(y) => json!({"n": i + 1, "y": y, "text": t}),
            None => json!({"n": i + 1, "text": t}),
        })
        .collect();
    seite(&json!({"bild": "x.jpg", "zeilen": zs}))
}

// ---------- Erkennung ----------

#[test]
fn einspaltig_findet_alle_zeilen() {
    let mut b = blatt(BREITE, HOEHE);
    let mut zf = Zufall(1);
    let soll: Vec<f64> = (0..20).map(|i| 0.12 + f64::from(i) * 0.035).collect();
    for &y in &soll {
        schrift(&mut b, y, 0.08, 0.92, &mut zf);
    }
    let l = layout(&b, Doppelseiten::Auto);
    assert!(!l.doppelseite);
    assert_eq!(l.bund, None);
    assert_eq!(l.bloecke.len(), 1, "{:?}", l.bloecke);
    ys_naeherungsweise(&ys(&l.bloecke[0]), &soll, 0.005);
    for v in &l.bloecke[0].zeilen {
        assert!(
            (v.x0 - 0.08).abs() < 0.01 && (v.x1 - 0.92).abs() < 0.01,
            "{v:?}"
        );
    }
}

fn kopf_bild() -> GrayImage {
    let mut b = blatt(BREITE, HOEHE);
    let mut zf = Zufall(2);
    for y in [0.20, 0.23, 0.26] {
        schrift(&mut b, y, 0.10, 0.40, &mut zf);
    }
    for y in [0.215, 0.245, 0.275] {
        schrift(&mut b, y, 0.60, 0.90, &mut zf);
    }
    for i in 0..10 {
        schrift(&mut b, 0.36 + f64::from(i) * 0.03, 0.10, 0.90, &mut zf);
    }
    b
}

#[test]
fn zwei_bloecke_nebeneinander_versetzt() {
    let b = kopf_bild();
    let l = layout(&b, Doppelseiten::Auto);
    assert!(!l.doppelseite);
    assert_eq!(l.bloecke.len(), 3, "{:?}", l.bloecke);
    let [links, rechts, unten] = [&l.bloecke[0], &l.bloecke[1], &l.bloecke[2]];
    assert!(links.kasten[2] <= 0.45, "{:?}", links.kasten);
    assert!(rechts.kasten[0] >= 0.55, "{:?}", rechts.kasten);
    assert!(unten.kasten[1] > rechts.kasten[3], "{:?}", unten.kasten);
    ys_naeherungsweise(&ys(links), &[0.20, 0.23, 0.26], 0.005);
    ys_naeherungsweise(&ys(rechts), &[0.215, 0.245, 0.275], 0.005);
    assert_eq!(unten.zeilen.len(), 10);
    for v in &rechts.zeilen {
        assert!(v.x0 >= 0.59, "{v:?}");
    }
    // keine Zeile im Kopf reicht über beide Blöcke
    for v in links.zeilen.iter().chain(&rechts.zeilen) {
        assert!(v.x1 - v.x0 < 0.4, "{v:?}");
    }

    // die Bausteine einzeln: dieselben Blöcke aus der Maske
    let m = tintenmaske(&b);
    let k = bloecke(&m, [0.03, 0.0, 0.97, 1.0]);
    assert_eq!(k.len(), 3, "{k:?}");
    assert_eq!(zeilen_im_block(&m, k[1]).len(), 3);
}

#[test]
fn tabelle_mit_spalten() {
    let mut b = blatt(BREITE, HOEHE);
    let mut zf = Zufall(3);
    let soll: Vec<f64> = (0..8).map(|i| 0.30 + f64::from(i) * 0.035).collect();
    for (i, &y) in soll.iter().enumerate() {
        if i == 2 || i == 5 {
            schrift(&mut b, y, 0.10, 0.90, &mut zf);
        } else {
            schrift(&mut b, y, 0.10, 0.30, &mut zf);
            schrift(&mut b, y, 0.42, 0.62, &mut zf);
            schrift(&mut b, y, 0.74, 0.90, &mut zf);
        }
    }
    let l = layout(&b, Doppelseiten::Auto);
    assert_eq!(l.bloecke.len(), 1, "{:?}", l.bloecke);
    ys_naeherungsweise(&ys(&l.bloecke[0]), &soll, 0.005);
    for v in &l.bloecke[0].zeilen {
        assert!(v.x0 <= 0.11 && v.x1 >= 0.89, "Zeile zerrissen: {v:?}");
    }
}

/// Doppelseite: links und rechts je 12 Zeilen, dazwischen frei; mit `schatten` ein weicher
/// dunkler Bund (Mitte 60).
fn doppel_bild(schatten: bool) -> GrayImage {
    let (w, h) = (2400, HOEHE);
    let mut b = blatt(w, h);
    if schatten {
        for x in 0..w {
            let d = ((f64::from(x) / f64::from(w)) - 0.5).abs() / 0.05;
            let v = 230.0 - 170.0 * (1.0 - d).max(0.0);
            for y in 0..h {
                b.put_pixel(x, y, Luma([v.round() as u8]));
            }
        }
    }
    let mut zf = Zufall(4);
    for i in 0..12 {
        let y = 0.15 + f64::from(i) * 0.04;
        schrift(&mut b, y, 0.05, 0.43, &mut zf);
        schrift(&mut b, y, 0.57, 0.95, &mut zf);
    }
    b
}

#[test]
fn doppelseite_mit_bund() {
    let b = doppel_bild(true);
    let l = layout(&b, Doppelseiten::Auto);
    assert!(l.doppelseite);
    let bund = l.bund.expect("Bund");
    assert!((bund - 0.5).abs() < 0.03, "{bund}");
    let mitte = |k: [f64; 4]| (k[0] + k[2]) / 2.0;
    let seiten: Vec<bool> = l.bloecke.iter().map(|b| mitte(b.kasten) > bund).collect();
    assert!(seiten.contains(&false) && seiten.contains(&true));
    assert!(
        seiten.windows(2).all(|w| !w[0] || w[1]),
        "links vor rechts: {seiten:?}"
    );
    let zeilen: usize = l.bloecke.iter().map(|b| b.zeilen.len()).sum();
    assert_eq!(zeilen, 24);
    for b in &l.bloecke {
        for v in &b.zeilen {
            assert!(v.x1 < bund || v.x0 > bund, "{v:?}");
        }
    }
    // „aus“: keine Doppelseite
    assert!(!layout(&b, Doppelseiten::Aus).doppelseite);

    // Lücke ohne Bundschatten: bei „auto“ eine Einzelseite, bei „an“ erzwungen
    let ohne = doppel_bild(false);
    let l = layout(&ohne, Doppelseiten::Auto);
    assert!(!l.doppelseite);
    assert_eq!(l.bund, None);
    assert!(layout(&ohne, Doppelseiten::An).doppelseite);
}

/// R62: Kopf links (3 Zeilen, Abstand 0,05) neben einer langen rechten Spalte (Abstand 0,03),
/// die oben beginnt; „8.)“ der rechten Spalte ragt in die Spalten des Kopfs hinein, die
/// Lücke daneben ist nur ≈ 40 px breit.
fn l_form_bild() -> GrayImage {
    let mut b = blatt(BREITE, HOEHE);
    let mut zf = Zufall(5);
    for k in 0..26 {
        let y = 0.10 + f64::from(k) * 0.03;
        schrift(&mut b, y, 0.51, 0.92, &mut zf);
    }
    schrift(&mut b, 0.22, 0.465, 0.505, &mut zf); // „8.)“ vor der Zeile 0,22
    for y in [0.556, 0.606, 0.656] {
        schrift(&mut b, y, 0.10, 0.477, &mut zf);
    }
    b
}

#[test]
fn l_form_kopf_neben_langer_spalte() {
    let l = layout(&l_form_bild(), Doppelseiten::Auto);
    let kopf = l
        .bloecke
        .iter()
        .position(|b| b.kasten[2] < 0.49)
        .expect("Block des Kopfs");
    ys_naeherungsweise(&ys(&l.bloecke[kopf]), &[0.556, 0.606, 0.656], 0.005);
    for v in &l.bloecke[kopf].zeilen {
        assert!(v.x0 < 0.11 && v.x1 < 0.48, "{v:?}");
    }
    // die rechte Spalte: eigene Zeilen auf Kopfhöhe, nicht mit dem Kopf verschmolzen
    let rechts: Vec<(usize, LageVorschlag)> = l
        .bloecke
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != kopf)
        .flat_map(|(i, b)| b.zeilen.iter().map(move |v| (i, v.clone())))
        .collect();
    assert_eq!(rechts.len(), 26, "{:?}", l.bloecke);
    for (_, v) in &rechts {
        assert!(v.x0 >= 0.46 && v.x1 > 0.9, "{v:?}");
    }
    // Lesereihenfolge: die Spalte, die neben dem Kopf steht, kommt nach dem Kopf
    let neben = rechts
        .iter()
        .find(|(_, v)| (v.y - 0.55).abs() < 0.005)
        .expect("Zeile 0,55")
        .0;
    assert!(kopf < neben, "Kopf {kopf}, Spalte {neben}");
}

#[test]
fn dunkle_seitenraender_werden_abgeschnitten() {
    let mut b = blatt(BREITE, HOEHE);
    for y in 0..HOEHE {
        for x in (0..60).chain(1140..BREITE) {
            b.put_pixel(x, y, Luma([60]));
        }
    }
    let mut zf = Zufall(6);
    let soll: Vec<f64> = (0..12).map(|i| 0.2 + f64::from(i) * 0.035).collect();
    for &y in &soll {
        schrift(&mut b, y, 0.10, 0.90, &mut zf);
    }
    let f = seitenflaeche(&b);
    assert!(
        f[0] > 0.05 && f[0] < 0.08 && f[2] > 0.92 && f[2] < 0.95,
        "{f:?}"
    );
    assert!(f[1] == 0.0 && f[3] == 1.0, "{f:?}");
    // ohne Rand: ganze Seite
    assert_eq!(seitenflaeche(&blatt(BREITE, HOEHE)), [0.0, 0.0, 1.0, 1.0]);
    let m = seitenmaske(&b);
    for y in 0..HOEHE {
        for x in (0..80).chain(1120..BREITE) {
            assert_eq!(m.get_pixel(x, y).0[0], 0, "Tinte am Rand bei {x}/{y}");
        }
    }
    let l = layout(&b, Doppelseiten::Auto);
    assert_eq!(l.bloecke.len(), 1, "{:?}", l.bloecke);
    ys_naeherungsweise(&ys(&l.bloecke[0]), &soll, 0.005);
    for v in &l.bloecke[0].zeilen {
        assert!(
            (v.x0 - 0.10).abs() < 0.01 && (v.x1 - 0.90).abs() < 0.01,
            "{v:?}"
        );
    }
}

#[test]
fn speckfeld_stoert_nicht() {
    let mut b = kopf_bild();
    let mut zf = Zufall(7);
    for _ in 0..4000 {
        let (x, y) = (zf.zahl(BREITE - 3), zf.zahl(HOEHE - 3));
        rechteck(&mut b, x, x + 1 + zf.zahl(2), y, y + 1 + zf.zahl(2));
    }
    // flecken_entfernen: kleine Zusammenhangskomponenten fallen weg, Schrift bleibt
    let roh = tintenmaske(&b);
    let sauber = flecken_entfernen(&roh, 20);
    let oben = |m: &GrayImage| {
        (0..(0.15 * f64::from(HOEHE)) as u32)
            .flat_map(|y| (0..BREITE).map(move |x| (x, y)))
            .filter(|&(x, y)| m.get_pixel(x, y).0[0] > 0)
            .count()
    };
    assert!(oben(&roh) > 1000);
    assert_eq!(oben(&sauber), 0);
    assert_eq!(oben(&seitenmaske(&b)), 0);
    let in_schrift = |m: &GrayImage| m.get_pixel(120, (0.20 * f64::from(HOEHE)) as u32).0[0];
    assert_eq!(in_schrift(&sauber), in_schrift(&roh));

    let l = layout(&b, Doppelseiten::Auto);
    assert_eq!(l.bloecke.len(), 3, "{:?}", l.bloecke);
    ys_naeherungsweise(&ys(&l.bloecke[0]), &[0.20, 0.23, 0.26], 0.005);
    ys_naeherungsweise(&ys(&l.bloecke[1]), &[0.215, 0.245, 0.275], 0.005);
    assert_eq!(l.bloecke[2].zeilen.len(), 10);
}

#[test]
fn doppelseiten_aus_text() {
    assert_eq!(Doppelseiten::aus_text("an"), Doppelseiten::An);
    assert_eq!(Doppelseiten::aus_text("auto"), Doppelseiten::Auto);
    assert_eq!(Doppelseiten::aus_text("aus"), Doppelseiten::Aus);
    assert_eq!(Doppelseiten::aus_text("??"), Doppelseiten::Aus);
}

#[test]
fn leeres_blatt() {
    let b = blatt(BREITE, HOEHE);
    let m = tintenmaske(&b);
    assert!(m.pixels().all(|p| p.0[0] == 0));
    assert!(bloecke(&m, [0.0, 0.0, 1.0, 1.0]).is_empty());
    assert!(zeilen_im_block(&m, [0.0, 0.0, 1.0, 1.0]).is_empty());
    let l = layout(&b, Doppelseiten::Auto);
    assert!(l.bloecke.is_empty());
    assert!(!l.doppelseite);
    // auch ein winziges Bild stürzt nicht ab
    assert!(layout(&blatt(3, 2), Doppelseiten::An).bloecke.is_empty());

    // nichts erkannt: die Seite bleibt, wie sie ist
    let mut s = seite_mit(&[(Some(0.2), "Anna Muster"), (None, "Johann Bauer")]);
    let vorher = s.zu_bytes();
    let (art, paare) = zuordnen(&s, &l);
    assert_eq!(
        art,
        Zuordnung::Abweichend {
            texte: 2,
            erkannt: 0
        }
    );
    anwenden(&mut s, &l, &paare);
    assert_eq!(s.zu_bytes(), vorher);
}

// ---------- Zuordnen ----------

#[test]
fn zuordnen_gleiche_zahl_nur_lage() {
    let l = kopf_layout();
    // Zeilen in Lesereihenfolge, `y` etwas daneben geschätzt
    let ys = [0.21, 0.24, 0.27, 0.22, 0.25, 0.28, 0.37, 0.40, 0.43, 0.46];
    let zs: Vec<(Option<f64>, &str)> = ys.iter().map(|&y| (Some(y), "Anna Muster")).collect();
    let s = seite_mit(&zs);
    let (art, paare) = zuordnen(&s, &l);
    assert_eq!(art, Zuordnung::NurLage);
    let soll: Vec<(Option<usize>, Option<usize>)> = vec![
        (Some(0), Some(0)),
        (Some(1), Some(0)),
        (Some(2), Some(0)),
        (Some(3), Some(1)),
        (Some(4), Some(1)),
        (Some(5), Some(1)),
        (Some(6), Some(2)),
        (Some(7), Some(2)),
        (Some(8), Some(2)),
        (Some(9), Some(2)),
    ];
    let ist: Vec<(Option<usize>, Option<usize>)> = paare
        .iter()
        .map(|(i, v)| (*i, v.as_ref().map(|(b, _)| *b)))
        .collect();
    assert_eq!(ist, soll);
    assert_eq!(paare[4].1.as_ref().unwrap().1, l.bloecke[1].zeilen[1]);

    // ohne `y`: nach Reihenfolge und Textlänge
    let ohne: Vec<(Option<f64>, &str)> = (0..10).map(|_| (None, "Anna Muster")).collect();
    let (art, paare) = zuordnen(&seite_mit(&ohne), &l);
    assert_eq!(art, Zuordnung::NurLage);
    assert!(paare.iter().all(|(i, v)| i.is_some() && v.is_some()));
}

#[test]
fn zuordnen_mehr_erkannt_neue_zeilen() {
    let l = kopf_layout();
    // die Zeilen 0,23 (links) und 0,39 (unten) fehlen in der Abschrift
    let s = seite_mit(&[
        (Some(0.20), "Anna Muster"),
        (Some(0.26), "Hausnummer 12"),
        (Some(0.215), "Leumund"),
        (Some(0.245), "gut"),
        (Some(0.275), "Vermögen"),
        (Some(0.36), "Johann Bauer, Häcker"),
        (Some(0.42), "Anna Muster, Witwe"),
        (Some(0.45), "Summe"),
    ]);
    let (art, paare) = zuordnen(&s, &l);
    assert_eq!(art, Zuordnung::MitNeuenZeilen { neu: 2 });
    let neu: Vec<f64> = paare
        .iter()
        .filter(|(i, _)| i.is_none())
        .map(|(_, v)| v.as_ref().unwrap().1.y)
        .collect();
    assert_eq!(neu, vec![0.23, 0.39]);
    // jede Zeile genau einmal, in ihrer Reihenfolge
    let zeilen: Vec<usize> = paare.iter().filter_map(|(i, _)| *i).collect();
    assert_eq!(zeilen, (0..8).collect::<Vec<_>>());
    assert!(paare.iter().all(|(_, v)| v.is_some()));
}

#[test]
fn zuordnen_weniger_erkannt_ohne_lage() {
    let mut l = kopf_layout();
    l.bloecke[2].zeilen.truncate(2); // 0,42 und 0,45 nicht erkannt
    let ys = [
        0.20, 0.23, 0.26, 0.215, 0.245, 0.275, 0.36, 0.39, 0.42, 0.45,
    ];
    let zs: Vec<(Option<f64>, &str)> = ys.iter().map(|&y| (Some(y), "Anna Muster")).collect();
    let s = seite_mit(&zs);
    let (art, paare) = zuordnen(&s, &l);
    assert_eq!(
        art,
        Zuordnung::Abweichend {
            texte: 10,
            erkannt: 8
        }
    );
    let ohne: Vec<usize> = paare
        .iter()
        .filter(|(_, v)| v.is_none())
        .filter_map(|(i, _)| *i)
        .collect();
    assert_eq!(ohne, vec![8, 9]);
    assert_eq!(paare.iter().filter(|(i, _)| i.is_some()).count(), 10);
}

// ---------- Anwenden ----------

#[test]
fn anwenden_verwirft_keinen_text() {
    let mut l = kopf_layout();
    l.bloecke[2].zeilen.truncate(2);
    let mut s = seite(&json!({
        "bild": "x.jpg",
        "unbekannt": {"bleibt": true},
        "felder": [{"id": "f-alt00000", "kasten": [0, 0, 1, 1], "farbe": "rot"}],
        "zeilen": [
            {"n": 1, "id": "z-1", "y": 0.20, "feld": "f-alt00000", "text": "Anna Muster"},
            {"n": 2, "y": 0.26, "text": "Hausnummer 12", "notiz": "Ecke beschädigt"},
            {"n": 3, "text": "Leumund"},
            {"n": 4, "y": 0.245, "text": "gut", "unsicher": [{"von": 0, "bis": 3}]},
            {"n": 5, "y": 0.36, "text": "Johann Bauer, Häcker"},
            {"n": 6, "y": 0.39, "text": "Anna Muster, Witwe"},
            {"n": 7, "y": 0.42, "text": "Summe", "eigen": 7},
            {"n": 8, "y": 0.45, "text": "Schluss"}
        ],
        "eintraege": [{"id": "e-1", "zeilen": [5, 6]}, {"id": "e-2", "zeilen": [8]}]
    }));
    let vorher = texte(&s);
    let (art, paare) = zuordnen(&s, &l);
    assert!(matches!(art, Zuordnung::Abweichend { .. }), "{art:?}");
    anwenden(&mut s, &l, &paare);

    let nachher = texte(&s);
    assert!(s.zeilen_anzahl() >= vorher.len());
    for t in &vorher {
        assert_eq!(
            nachher.iter().filter(|n| *n == t).count(),
            1,
            "{t}: {nachher:?}"
        );
    }
    assert!(nachher.iter().all(|t| t.is_empty() || vorher.contains(t)));
    // Wortfelder bleiben an ihrem Text
    let bei = |t: &str| (0..s.zeilen_anzahl()).find(|&i| texte(&s)[i] == t).unwrap();
    assert_eq!(z(&s, bei("Anna Muster"))["id"], json!("z-1"));
    assert_eq!(
        z(&s, bei("Hausnummer 12"))["notiz"],
        json!("Ecke beschädigt")
    );
    assert_eq!(z(&s, bei("Summe"))["eigen"], json!(7));
    assert_eq!(z(&s, bei("gut"))["unsicher"], json!([{"von": 0, "bis": 3}]));
    // Verweise folgen dem Text
    let e = s.eintraege();
    let n_von = |t: &str| z(&s, bei(t))["n"].as_i64().unwrap();
    assert_eq!(
        e[0].zeilen,
        vec![n_von("Johann Bauer, Häcker"), n_von("Anna Muster, Witwe")]
    );
    assert_eq!(e[1].zeilen, vec![n_von("Schluss")]);
    // ohne Vorschlag: alte Lage, Feld des Nachbarn
    for t in ["Summe", "Schluss"] {
        let i = bei(t);
        assert_eq!(feld_der_zeile(&s, i), 2, "{t}");
    }
    assert_eq!(z(&s, bei("Summe"))["y"], json!(0.42));
    assert_eq!(z(&s, bei("Schluss"))["y"], json!(0.45));
    // unbekannte Seitenfelder bleiben, `felder` an seiner Stelle
    assert_eq!(s.doc()["unbekannt"], json!({"bleibt": true}));
    // R64: das alte Feld (von keinem neuen Block zur Hälfte überdeckt) bleibt mit „farbe“
    let alt: Vec<&Value> = s.doc()["felder"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["farbe"] == json!("rot"))
        .collect();
    assert_eq!(alt.len(), 1, "{:?}", s.doc()["felder"]);
    assert_eq!(alt[0]["id"], json!("f-alt00000"));
    let schluessel: Vec<&str> = s.doc().keys().map(String::as_str).collect();
    assert_eq!(
        schluessel,
        vec!["bild", "unbekannt", "felder", "zeilen", "eintraege"]
    );
}

#[test]
fn anwenden_setzt_felder() {
    let l = kopf_layout();
    let mut s = seite_mit(&[
        (Some(0.21), "Anna Muster"),
        (Some(0.24), "Hausnummer 12"),
        (Some(0.27), "ledig"),
        (Some(0.22), "Leumund"),
        (Some(0.25), "gut"),
        (Some(0.28), "Vermögen"),
        (Some(0.37), "Johann Bauer, Häcker"),
        (Some(0.40), "Anna Muster, Witwe"),
        (Some(0.43), "Summe"),
    ]);
    let (art, paare) = zuordnen(&s, &l);
    assert_eq!(art, Zuordnung::MitNeuenZeilen { neu: 1 });
    anwenden(&mut s, &l, &paare);

    let f = felder(&s);
    assert_eq!(f.len(), 3);
    let ids: Vec<String> = f.iter().map(|f| f.id.clone().expect("id")).collect();
    assert!(ids.iter().all(|id| id.starts_with("f-")));
    assert_eq!(ids.iter().collect::<HashSet<_>>().len(), 3);
    for (feld, block) in f.iter().zip(&l.bloecke) {
        assert_eq!(feld.kasten, block.kasten);
    }
    assert_eq!(s.zeilen_anzahl(), 10);
    let mut vorher = (0, -1.0);
    for i in 0..s.zeilen_anzahl() {
        let zi = z(&s, i);
        assert_eq!(zi["n"], json!(i + 1));
        let fi = ids
            .iter()
            .position(|id| zi["feld"].as_str() == Some(id))
            .expect("gültiges feld");
        let y = zi["y"].as_f64().unwrap();
        assert!(
            fi > vorher.0 || (fi == vorher.0 && y > vorher.1),
            "Lesereihenfolge bei {i}"
        );
        vorher = (fi, y);
    }
    // Lage aus der Erkennung
    let ys: Vec<f64> = (0..10).map(|i| z(&s, i)["y"].as_f64().unwrap()).collect();
    assert_eq!(
        ys,
        vec![
            0.20, 0.23, 0.26, 0.215, 0.245, 0.275, 0.36, 0.39, 0.42, 0.45
        ]
    );
    assert_eq!(z(&s, 4)["x0"], json!(0.6));
    assert_eq!(z(&s, 4)["x1"], json!(0.88));
    // die neue Zeile ist leer
    assert_eq!(texte(&s)[9], "");
    assert_eq!(
        texte(&s)[..9],
        [
            "Anna Muster",
            "Hausnummer 12",
            "ledig",
            "Leumund",
            "gut",
            "Vermögen",
            "Johann Bauer, Häcker",
            "Anna Muster, Witwe",
            "Summe"
        ]
    );
}

#[test]
fn anwenden_doppelseite_setzt_seite_teil() {
    let l = Layout {
        bloecke: vec![
            Block {
                kasten: [0.05, 0.1, 0.45, 0.2],
                zeilen: vec![vorschlag(0.12, 0.05, 0.45), vorschlag(0.16, 0.05, 0.44)],
            },
            Block {
                kasten: [0.55, 0.1, 0.95, 0.2],
                zeilen: vec![vorschlag(0.12, 0.55, 0.95), vorschlag(0.16, 0.55, 0.94)],
            },
        ],
        doppelseite: true,
        bund: Some(0.5),
    };
    let mut s = seite_mit(&[
        (Some(0.12), "Anna Muster"),
        (Some(0.16), "ledig"),
        (Some(0.12), "Johann Bauer"),
        (Some(0.16), "Häcker"),
    ]);
    let (_, paare) = zuordnen(&s, &l);
    anwenden(&mut s, &l, &paare);
    let teile: Vec<Value> = (0..4).map(|i| z(&s, i)["seite_teil"].clone()).collect();
    assert_eq!(
        teile,
        vec![
            json!("links"),
            json!("links"),
            json!("rechts"),
            json!("rechts")
        ]
    );
}

// ---------- Task 25k: Anwenden ----------

/// R64: unbekannte Schlüssel eines alten Feldes gehen auf den neuen Block über, der mindestens
/// die Hälfte seiner Fläche überdeckt; sonst bleibt das alte Feld (mit seinen Zeilen ohne
/// Vorschlag, die es selbst nennen).
#[test]
fn anwenden_behaelt_unbekannte_feldschluessel() {
    let l = kopf_layout();
    let mut s = seite(&json!({
        "bild": "x.jpg",
        "felder": [
            // fast deckungsgleich mit Block 0
            {"id": "f-kopf0000", "kasten": [0.11, 0.19, 0.40, 0.27], "farbe": "rot", "notiz": "Kopf"},
            // ohne Gegenstück, nennt eine Zeile ohne Vorschlag
            {"id": "f-rand0000", "kasten": [0.92, 0.80, 0.99, 0.95], "farbe": "blau"},
            // ohne Gegenstück, ohne Zeilen
            {"id": "f-leer0000", "kasten": [0.0, 0.90, 0.05, 0.99], "art": "Stempel"}
        ],
        "zeilen": [
            {"n": 1, "y": 0.20, "feld": "f-kopf0000", "text": "Anna Muster"},
            {"n": 2, "y": 0.23, "feld": "f-kopf0000", "text": "Hausnummer 12"},
            {"n": 3, "y": 0.26, "feld": "f-kopf0000", "text": "ledig"},
            {"n": 4, "y": 0.215, "text": "Leumund"},
            {"n": 5, "y": 0.245, "text": "gut"},
            {"n": 6, "y": 0.275, "text": "Vermögen"},
            {"n": 7, "y": 0.36, "text": "Johann Bauer"},
            {"n": 8, "y": 0.39, "text": "Häcker"},
            {"n": 9, "y": 0.42, "text": "Witwe"},
            {"n": 10, "y": 0.45, "text": "Summe"},
            {"n": 11, "y": 0.88, "feld": "f-rand0000", "text": "Randvermerk"}
        ]
    }));
    let vorher = texte(&s);
    let (_, paare) = zuordnen(&s, &l);
    anwenden(&mut s, &l, &paare);
    let liste = s.doc()["felder"].as_array().unwrap().clone();
    // Block 0 übernimmt farbe und notiz, behält seine neue id und seinen Kasten
    assert_eq!(liste[0]["farbe"], json!("rot"), "{liste:?}");
    assert_eq!(liste[0]["notiz"], json!("Kopf"));
    assert_eq!(liste[0]["kasten"], json!(l.bloecke[0].kasten));
    assert!(liste[1].get("farbe").is_none());
    // die beiden anderen alten Felder bleiben, wie sie waren (nie still verworfen)
    for (id, k, v) in [
        ("f-rand0000", "farbe", "blau"),
        ("f-leer0000", "art", "Stempel"),
    ] {
        let f = liste
            .iter()
            .find(|f| f["id"] == json!(id))
            .unwrap_or_else(|| panic!("{id} fehlt: {liste:?}"));
        assert_eq!(f[k], json!(v));
    }
    // der Randvermerk (ohne Vorschlag) bleibt in seinem Feld
    let i = (0..s.zeilen_anzahl())
        .find(|&i| texte(&s)[i] == "Randvermerk")
        .unwrap();
    assert_eq!(z(&s, i)["feld"], json!("f-rand0000"));
    let f = felder(&s);
    assert_eq!(f[feld_der_zeile(&s, i)].id.as_deref(), Some("f-rand0000"));
    // kein Text verloren
    for t in &vorher {
        assert_eq!(texte(&s).iter().filter(|n| *n == t).count(), 1, "{t}");
    }
}

/// Mitnehmen 7: Doppelseite, Zeile ohne Vorschlag mit altem `seite_teil` – ihr `feld` (vom
/// Nachbarn) gewinnt vor dem alten `seite_teil`.
#[test]
fn anwenden_doppelseite_feld_vor_altem_seite_teil() {
    let l = Layout {
        bloecke: vec![
            Block {
                kasten: [0.05, 0.1, 0.45, 0.2],
                zeilen: vec![vorschlag(0.12, 0.05, 0.45), vorschlag(0.16, 0.05, 0.44)],
            },
            Block {
                kasten: [0.55, 0.1, 0.95, 0.2],
                zeilen: vec![vorschlag(0.12, 0.55, 0.95)],
            },
        ],
        doppelseite: true,
        bund: Some(0.5),
    };
    let mut s = seite(&json!({"bild": "x.jpg", "zeilen": [
        {"n": 1, "y": 0.12, "seite_teil": "links", "text": "Anna Muster"},
        {"n": 2, "y": 0.16, "seite_teil": "links", "text": "ledig"},
        {"n": 3, "y": 0.55, "seite_teil": "rechts", "text": "Nachtrag"},
        {"n": 4, "y": 0.12, "seite_teil": "rechts", "text": "Johann Bauer"}
    ]}));
    // „Nachtrag“ liegt weit weg: kein Vorschlag, Feld der vorigen Zeile (links)
    let paare: Vec<Paar> = vec![
        (Some(0), Some((0, l.bloecke[0].zeilen[0].clone()))),
        (Some(1), Some((0, l.bloecke[0].zeilen[1].clone()))),
        (Some(2), None),
        (Some(3), Some((1, l.bloecke[1].zeilen[0].clone()))),
    ];
    anwenden(&mut s, &l, &paare);
    let i = (0..4).find(|&i| texte(&s)[i] == "Nachtrag").unwrap();
    assert_eq!(z(&s, i)["seite_teil"], json!("rechts"), "alter Wert bleibt");
    assert_eq!(feld_der_zeile(&s, i), 0, "feld gewinnt vor seite_teil");
    let j = (0..4).find(|&i| texte(&s)[i] == "Johann Bauer").unwrap();
    assert_eq!(feld_der_zeile(&s, j), 1);
}

/// Mitnehmen 8: Ausweichpfade – die ersten Zeilen ohne Vorschlag bekommen das Feld der
/// nächsten Zeile mit Vorschlag; kaputte `paare` (doppelte Zeilen, Block außerhalb) verlieren
/// keinen Text.
#[test]
fn anwenden_ausweichpfade() {
    let l = kopf_layout();
    let mut s = seite_mit(&[
        (Some(0.05), "Überschrift"),
        (None, "ohne Lage"),
        (Some(0.215), "Leumund"),
        (Some(0.36), "Johann Bauer"),
    ]);
    let paare: Vec<Paar> = vec![
        (Some(0), None),
        (Some(1), None),
        (Some(2), Some((1, l.bloecke[1].zeilen[0].clone()))),
        (Some(3), Some((2, l.bloecke[2].zeilen[0].clone()))),
    ];
    anwenden(&mut s, &l, &paare);
    for t in ["Überschrift", "ohne Lage"] {
        let i = (0..s.zeilen_anzahl()).find(|&i| texte(&s)[i] == t).unwrap();
        assert_eq!(feld_der_zeile(&s, i), 1, "{t}: Feld der nächsten Zeile");
    }

    // kaputte Paare: Zeile 1 doppelt, Block 7 gibt es nicht, Zeile 3 fehlt ganz
    let mut s = seite_mit(&[
        (Some(0.20), "Anna Muster"),
        (Some(0.23), "Hausnummer 12"),
        (Some(0.26), "ledig"),
        (Some(0.36), "Johann Bauer"),
    ]);
    let vorher = texte(&s);
    let paare: Vec<Paar> = vec![
        (Some(0), Some((0, l.bloecke[0].zeilen[0].clone()))),
        (Some(1), Some((0, l.bloecke[0].zeilen[1].clone()))),
        (Some(1), Some((0, l.bloecke[0].zeilen[2].clone()))),
        (Some(2), Some((7, l.bloecke[0].zeilen[2].clone()))),
        (None, Some((9, l.bloecke[0].zeilen[2].clone()))),
    ];
    anwenden(&mut s, &l, &paare);
    let nachher = texte(&s);
    for t in &vorher {
        assert_eq!(
            nachher.iter().filter(|n| *n == t).count(),
            1,
            "{t}: {nachher:?}"
        );
    }
    let n_felder = felder(&s).len();
    for i in 0..s.zeilen_anzahl() {
        assert!(feld_der_zeile(&s, i) < n_felder);
        assert_eq!(z(&s, i)["n"], json!(i + 1));
    }
}

/// `spalten` aus senkrechten Linien: nur für Zeilen mit Tab-Teilen und neue Zeilen.
#[test]
fn anwenden_setzt_spalten() {
    let mit = |y: f64| LageVorschlag {
        y,
        x0: 0.10,
        x1: 0.90,
        spalten: vec![0.10, 0.42, 0.74],
    };
    let l = Layout {
        bloecke: vec![Block {
            kasten: [0.10, 0.20, 0.90, 0.40],
            zeilen: vec![mit(0.22), mit(0.26), mit(0.30), mit(0.34)],
        }],
        doppelseite: false,
        bund: None,
    };
    let mut s = seite(&json!({"bild": "x.jpg", "zeilen": [
        {"n": 1, "y": 0.22, "text": "Anna\tledig\t12"},
        {"n": 2, "y": 0.26, "text": "ohne Tabulator"},
        {"n": 3, "y": 0.30, "text": "Johann\tHäcker"}
    ]}));
    let (art, paare) = zuordnen(&s, &l);
    assert_eq!(art, Zuordnung::MitNeuenZeilen { neu: 1 });
    anwenden(&mut s, &l, &paare);
    assert_eq!(z(&s, 0)["spalten"], json!([0.10, 0.42, 0.74]));
    assert!(z(&s, 1).get("spalten").is_none(), "{:?}", z(&s, 1));
    assert_eq!(
        z(&s, 2)["spalten"],
        json!([0.10, 0.42]),
        "so viele wie Tab-Teile"
    );
    assert_eq!(texte(&s)[3], "");
    assert_eq!(z(&s, 3)["spalten"], json!([0.10, 0.42, 0.74]), "neue Zeile");
}

// ---------- Task 25k: Erkennung ----------

/// Seite aus einer Zeichnung (Tinte = 40 in `vorlage`) mit Papier `papier`, Tinte `tinte`
/// und Licht, das nach rechts unten auf `1 − abfall` sinkt.
fn mit_licht(vorlage: &GrayImage, papier: f64, tinte: f64, abfall: f64) -> GrayImage {
    let (w, h) = vorlage.dimensions();
    GrayImage::from_fn(w, h, |x, y| {
        let licht =
            1.0 - abfall * (f64::from(x) / f64::from(w) + f64::from(y) / f64::from(h)) / 2.0;
        let v = if vorlage.get_pixel(x, y).0[0] < 128 {
            tinte
        } else {
            papier
        };
        Luma([(v * licht).round() as u8])
    })
}

#[test]
fn blasse_tinte_wird_erkannt() {
    let mut vorlage = blatt(BREITE, HOEHE);
    let mut zf = Zufall(11);
    let soll: Vec<f64> = (0..12).map(|i| 0.2 + f64::from(i) * 0.035).collect();
    for &y in &soll {
        schrift(&mut vorlage, y, 0.10, 0.90, &mut zf);
    }
    let b = mit_licht(&vorlage, 230.0, 190.0, 0.3);
    // die Python-gleiche Tintenmaske sieht diese Schrift nicht …
    let alt = tintenmaske(&b);
    assert!(tinte_in(&alt, 0, BREITE, 0, HOEHE) < 500);
    // … die Erkennungsmaske schon, und das leere Papier bleibt leer
    let m = erkennungsmaske(&b);
    let schrift_px = vorlage.pixels().filter(|p| p.0[0] < 128).count();
    let erkannt = (0..HOEHE)
        .flat_map(|y| (0..BREITE).map(move |x| (x, y)))
        .filter(|&(x, y)| vorlage.get_pixel(x, y).0[0] < 128 && m.get_pixel(x, y).0[0] > 0)
        .count();
    assert!(erkannt * 10 >= schrift_px * 9, "{erkannt} von {schrift_px}");
    assert_eq!(tinte_in(&m, 0, BREITE, 0, 300), 0, "Papier oben");
    assert_eq!(
        tinte_in(&m, 0, BREITE, 1100, HOEHE),
        0,
        "Papier unten (dunkler)"
    );
    let l = layout(&b, Doppelseiten::Auto);
    assert_eq!(l.bloecke.len(), 1, "{:?}", l.bloecke);
    ys_naeherungsweise(&ys(&l.bloecke[0]), &soll, 0.005);
    for v in &l.bloecke[0].zeilen {
        assert!(
            (v.x0 - 0.10).abs() < 0.01 && (v.x1 - 0.90).abs() < 0.01,
            "{v:?}"
        );
    }
}

/// 9 Zeilen, je 3 ein Eintrag; 4 waagerechte Striche (leicht schräg) trennen sie, der letzte
/// berührt die Unterkanten der Buchstaben.
fn register_bild() -> (GrayImage, Vec<f64>, Vec<f64>) {
    let mut b = blatt(BREITE, HOEHE);
    let mut zf = Zufall(12);
    let zeilen: Vec<f64> = (0..9).map(|i| 0.20 + f64::from(i) * 0.035).collect();
    for &y in &zeilen {
        schrift(&mut b, y, 0.10, 0.90, &mut zf);
    }
    let striche = vec![
        zeilen[0] - 0.0175,
        zeilen[2] + 0.0175,
        zeilen[5] + 0.0175,
        zeilen[8] + 15.0 / f64::from(HOEHE),
    ];
    for &y in &striche {
        waagerechter_strich(&mut b, y, 0.06, 0.94, 6.0);
    }
    (b, zeilen, striche)
}

#[test]
fn waagerechte_linie_trennt_eintraege() {
    let (b, zeilen, striche) = register_bild();
    let m = erkennungsmaske(&b);
    let ls: Vec<Linie> = linien(&m, seitenflaeche(&b));
    let waag: Vec<&Linie> = ls.iter().filter(|l| l.waagerecht).collect();
    assert_eq!(waag.len(), 4, "{ls:?}");
    assert_eq!(ls.len(), 4, "keine senkrechten: {ls:?}");
    for (l, &y) in waag.iter().zip(&striche) {
        assert!(
            (l.lage - (y - 3.0 / f64::from(HOEHE))).abs() < 0.004,
            "{l:?} gegen {y}"
        );
        assert!(
            (l.von - 0.06).abs() < 0.01 && (l.bis - 0.94).abs() < 0.01,
            "{l:?}"
        );
    }
    let l = layout(&b, Doppelseiten::Auto);
    assert_eq!(l.bloecke.len(), 3, "{:?}", l.bloecke);
    for (k, block) in l.bloecke.iter().enumerate() {
        ys_naeherungsweise(&ys(block), &zeilen[3 * k..3 * k + 3], 0.005);
        for v in &block.zeilen {
            assert!(
                (v.x0 - 0.10).abs() < 0.01 && (v.x1 - 0.90).abs() < 0.01,
                "Schrift am Strich verloren? {v:?}"
            );
        }
    }
    // die Schrift, die den letzten Strich berührt, bleibt in der Maske; der Strich nicht
    let s = seitenmaske(&b);
    let y8 = (zeilen[8] * f64::from(HOEHE)) as u32;
    assert!(tinte_in(&s, 120, 1080, y8 - 15, y8 + 10) > 3000);
    let ys = (striche[0] * f64::from(HOEHE)) as u32;
    assert!(
        tinte_in(&s, 80, 1120, ys - 8, ys + 3) < 200,
        "Strich in der Maske"
    );
}

#[test]
fn senkrechte_linien_geben_spalten() {
    let mut b = blatt(BREITE, HOEHE);
    let mut zf = Zufall(13);
    let soll: Vec<f64> = (0..10).map(|i| 0.25 + f64::from(i) * 0.035).collect();
    for &y in &soll {
        schrift(&mut b, y, 0.10, 0.30, &mut zf);
        schrift(&mut b, y, 0.42, 0.62, &mut zf);
        schrift(&mut b, y, 0.74, 0.90, &mut zf);
    }
    senkrechter_strich(&mut b, 0.36, 0.22, 0.60);
    senkrechter_strich(&mut b, 0.68, 0.22, 0.60);
    let ls = linien(&erkennungsmaske(&b), seitenflaeche(&b));
    assert_eq!(ls.len(), 2, "{ls:?}");
    for (l, x) in ls.iter().zip([0.36, 0.68]) {
        assert!(!l.waagerecht);
        assert!((l.lage - x).abs() < 0.004, "{l:?}");
        assert!(
            (l.von - 0.22).abs() < 0.01 && (l.bis - 0.60).abs() < 0.01,
            "{l:?}"
        );
    }
    let l = layout(&b, Doppelseiten::Auto);
    assert_eq!(l.bloecke.len(), 1, "{:?}", l.bloecke);
    ys_naeherungsweise(&ys(&l.bloecke[0]), &soll, 0.005);
    for v in &l.bloecke[0].zeilen {
        assert_eq!(v.spalten.len(), 3, "{v:?}");
        for (s, soll) in v.spalten.iter().zip([0.10, 0.42, 0.74]) {
            assert!((s - soll).abs() < 0.01, "{v:?}");
        }
    }
}

/// Unterlage: gewebtes Tuch (Mittel ≈ 0,78 × Papier, starke Streuung) unten im Foto.
fn tuch(b: &mut GrayImage, y0: f64) {
    let (w, h) = b.dimensions();
    let mut zf = Zufall(14);
    for y in (y0 * f64::from(h)) as u32..h {
        for x in 0..w {
            let faden = ((x / 3) + (y / 3)) % 2 == 0;
            let v = if faden { 215 } else { 140 } + zf.zahl(20) - 10;
            b.put_pixel(x, y, Luma([v as u8]));
        }
    }
}

#[test]
fn gemusterte_unterlage_kein_block() {
    let mut b = blatt(BREITE, HOEHE);
    let mut zf = Zufall(15);
    let soll: Vec<f64> = (0..17).map(|i| 0.15 + f64::from(i) * 0.035).collect();
    for &y in &soll {
        schrift(&mut b, y, 0.10, 0.90, &mut zf);
    }
    tuch(&mut b, 0.88);
    let f = seitenflaeche(&b);
    assert!(f[3] <= 0.885 && f[3] > 0.80, "{f:?}");
    let l = layout(&b, Doppelseiten::Auto);
    assert_eq!(l.bloecke.len(), 1, "{:?}", l.bloecke);
    assert!(l.bloecke[0].kasten[3] < 0.88, "{:?}", l.bloecke[0].kasten);
    ys_naeherungsweise(&ys(&l.bloecke[0]), &soll, 0.005);
}

/// Ein Finger am linken Rand: heller Fleck (Haut) mit dunklem Saum, der aus dem Bild ragt.
fn finger(b: &mut GrayImage, yc: f64) {
    let (w, h) = (f64::from(b.width()), f64::from(b.height()));
    let (ax, ay, cy) = (0.13 * w, 0.05 * h, yc * h);
    for y in 0..b.height() {
        for x in 0..b.width() {
            let d = ((f64::from(x) / ax).powi(2) + ((f64::from(y) - cy) / ay).powi(2)).sqrt();
            if d < 1.0 {
                let v = if d > 0.93 { 110.0 } else { 205.0 - 40.0 * d };
                b.put_pixel(x, y, Luma([v as u8]));
            }
        }
    }
}

#[test]
fn finger_am_rand_kein_block() {
    let mut b = blatt(BREITE, HOEHE);
    let mut zf = Zufall(16);
    let soll: Vec<f64> = (0..14).map(|i| 0.20 + f64::from(i) * 0.035).collect();
    for &y in &soll {
        schrift(&mut b, y, 0.18, 0.90, &mut zf);
    }
    finger(&mut b, 0.45);
    let l = layout(&b, Doppelseiten::Auto);
    assert_eq!(l.bloecke.len(), 1, "{:?}", l.bloecke);
    assert!(l.bloecke[0].kasten[0] > 0.17, "{:?}", l.bloecke[0].kasten);
    ys_naeherungsweise(&ys(&l.bloecke[0]), &soll, 0.005);
}

/// Wie 25j: Tinte außerhalb der Seitenfläche zählt nie, und die Seitenfläche schneidet keine
/// Schrift ab (dunkler Tisch links, Tuch unten, Schrift nah am Rand).
#[test]
fn nie_tinte_ausserhalb_der_seitenflaeche() {
    let mut b = blatt(BREITE, HOEHE);
    rechteck_wert(&mut b, 0, 60, 0, HOEHE, 50);
    let mut zf = Zufall(17);
    let soll: Vec<f64> = (0..23).map(|i| 0.08 + f64::from(i) * 0.034).collect();
    for &y in &soll {
        schrift(&mut b, y, 0.075, 0.97, &mut zf);
    }
    tuch(&mut b, 0.88);
    let f = seitenflaeche(&b);
    assert!(f[0] <= 0.075 && f[1] <= 0.08 - 0.009, "{f:?}");
    assert!(f[2] >= 0.97 && f[3] >= soll[22] + 0.009, "{f:?}");
    assert!(f[3] <= 0.885, "Tuch gehört nicht zur Seite: {f:?}");
    let m = seitenmaske(&b);
    let (x0, y0) = (
        (f[0] * f64::from(BREITE)) as u32,
        (f[1] * f64::from(HOEHE)) as u32,
    );
    let (x1, y1) = (
        (f[2] * f64::from(BREITE)).ceil() as u32,
        (f[3] * f64::from(HOEHE)).ceil() as u32,
    );
    let gesamt = tinte_in(&m, 0, BREITE, 0, HOEHE);
    assert_eq!(
        tinte_in(&m, x0, x1, y0, y1),
        gesamt,
        "Tinte außerhalb von {f:?}"
    );
    let l = layout(&b, Doppelseiten::Auto);
    let alle: Vec<f64> = l.bloecke.iter().flat_map(ys).collect();
    assert_eq!(alle.len(), 23, "{:?}", l.bloecke);
}

/// Mitnehmen 3: Randabschattung (Papier am Rand ≈ 0,8 × Mitte) bleibt Seite; ein heller Rand
/// über 1,15 × Papier wird abgeschnitten.
#[test]
fn schwellen_der_seitenflaeche() {
    let mut vorlage = blatt(BREITE, HOEHE);
    let mut zf = Zufall(18);
    for i in 0..24 {
        schrift(
            &mut vorlage,
            0.04 + f64::from(i) * 0.038,
            0.03,
            0.97,
            &mut zf,
        );
    }
    let (w, h) = (f64::from(BREITE), f64::from(HOEHE));
    let vignette = GrayImage::from_fn(BREITE, HOEHE, |x, y| {
        let dx = (f64::from(x) / w - 0.5).abs() * 2.0;
        let dy = (f64::from(y) / h - 0.5).abs() * 2.0;
        let licht = 1.0 - 0.2 * dx.max(dy).powi(2);
        let v = if vorlage.get_pixel(x, y).0[0] < 128 {
            40.0
        } else {
            230.0
        };
        Luma([(v * licht).round() as u8])
    });
    assert_eq!(seitenflaeche(&vignette), [0.0, 0.0, 1.0, 1.0]);
    let l = layout(&vignette, Doppelseiten::Auto);
    assert_eq!(l.bloecke.iter().map(|b| b.zeilen.len()).sum::<usize>(), 24);

    let mut hell = GrayImage::from_pixel(BREITE, HOEHE, Luma([190]));
    rechteck_wert(&mut hell, 1100, BREITE, 0, HOEHE, 235); // 1,24 × Papier
    let f = seitenflaeche(&hell);
    assert!(f[2] < 0.92 && f[2] > 0.90, "{f:?}");
    let mut knapp = GrayImage::from_pixel(BREITE, HOEHE, Luma([200]));
    rechteck_wert(&mut knapp, 1100, BREITE, 0, HOEHE, 225); // 1,125 × Papier: bleibt
    assert_eq!(seitenflaeche(&knapp)[2], 1.0);
}

/// Mitnehmen 1: drei Spalten mit gleichen Grundlinien, ohne durchgehende Zeile → ein Block
/// (Tabelle über fluchtende Grundlinien), jede Zeile über alle drei Spalten.
#[test]
fn tabelle_ohne_durchgehende_zeilen() {
    let mut b = blatt(BREITE, HOEHE);
    let mut zf = Zufall(19);
    let soll: Vec<f64> = (0..8).map(|i| 0.30 + f64::from(i) * 0.035).collect();
    for &y in &soll {
        schrift(&mut b, y, 0.10, 0.30, &mut zf);
        schrift(&mut b, y, 0.42, 0.62, &mut zf);
        schrift(&mut b, y, 0.74, 0.90, &mut zf);
    }
    let l = layout(&b, Doppelseiten::Auto);
    assert_eq!(l.bloecke.len(), 1, "{:?}", l.bloecke);
    ys_naeherungsweise(&ys(&l.bloecke[0]), &soll, 0.005);
    for v in &l.bloecke[0].zeilen {
        assert!(v.x0 <= 0.11 && v.x1 >= 0.89, "Zeile zerrissen: {v:?}");
    }
}

#[test]
fn dichte_liste_alle_zeilen() {
    let mut b = blatt(BREITE, HOEHE);
    let mut zf = Zufall(20);
    // üblicher Abstand 0,035 (63 px), hier 0,8 × davon: 50 px; das Mittelband füllt fast die
    // Hälfte, Ober- und Unterlängen reichen bis 2 px an die Nachbarzeilen heran
    let soll: Vec<f64> = (0..12).map(|i| 0.30 + f64::from(i) * 0.028).collect();
    // jede dritte Zeile locker geschrieben (halb so dicht): ihre Gipfel sind niedriger
    for (i, &y) in soll.iter().enumerate() {
        let luft = if i % 3 == 1 { 14 } else { 0 };
        kurrent(&mut b, y, 0.10, 0.90, luft, &mut zf);
    }
    let l = layout(&b, Doppelseiten::Auto);
    assert_eq!(l.bloecke.len(), 1, "{:?}", l.bloecke);
    ys_naeherungsweise(&ys(&l.bloecke[0]), &soll, 0.005);
}

#[test]
fn kurze_zeile_eigene_zeile() {
    let mut b = blatt(BREITE, HOEHE);
    let mut zf = Zufall(21);
    let soll: Vec<f64> = (0..9).map(|i| 0.30 + f64::from(i) * 0.035).collect();
    for (i, &y) in soll.iter().enumerate() {
        let ende = if i == 4 { 0.17 } else { 0.90 };
        schrift(&mut b, y, 0.10, ende, &mut zf);
    }
    let l = layout(&b, Doppelseiten::Auto);
    let alle: Vec<LageVorschlag> = l.bloecke.iter().flat_map(|b| b.zeilen.clone()).collect();
    let ys: Vec<f64> = alle.iter().map(|v| v.y).collect();
    ys_naeherungsweise(&ys, &soll, 0.005);
    assert!(alle[4].x1 < 0.2, "{:?}", alle[4]);
}

/// Mitnehmen 9: eine Zeile, deren Gipfel in den vier Streifen gestaffelt liegen (−16, 0, 5,
/// 8 px, wie bei DSC04898 „Leumund u. Vermögen“: 0,7058/0,7086), ergibt keine zweite,
/// leere Scheinzeile.
#[test]
fn doppelte_gipfel_keine_scheinzeile() {
    let mut b = blatt(BREITE, HOEHE);
    let mut zf = Zufall(22);
    let soll: Vec<f64> = (0..6).map(|i| 0.30 + f64::from(i) * 0.028).collect();
    for (i, &y) in soll.iter().enumerate() {
        if i == 2 {
            for (s, dy) in [-16.0, 0.0, 5.0, 8.0].into_iter().enumerate() {
                let x0 = 0.10 + s as f64 * 0.2;
                schrift(&mut b, y + dy / f64::from(HOEHE), x0, x0 + 0.2, &mut zf);
            }
        } else {
            schrift(&mut b, y, 0.10, 0.90, &mut zf);
        }
    }
    let m = tintenmaske(&b);
    let zeilen = zeilen_im_block(&m, [0.10, 0.28, 0.90, 0.46]);
    assert_eq!(zeilen.len(), 6, "{zeilen:?}");
}

// ---------- Fix-Runde 1: Ruling R65 (Spaltenstriche je Block) ----------

/// Register: 3 Einträge zu je 2 Zeilen zwischen 4 waagerechten Linien; in jedem Eintrag zwei
/// senkrechte Spaltenstriche von Linie zu Linie (0,1 der Höhe – kürzer als 25 % der Seite),
/// je Eintrag an etwas anderer Stelle. Seit Task 25l (Zellen als Felder) gibt das je Eintrag
/// drei Zellen statt eines Blocks mit drei `spalten`.
#[test]
fn spaltenstriche_je_registereintrag() {
    let mut b = blatt(BREITE, HOEHE);
    let mut zf = Zufall(30);
    let linien_y = [0.20, 0.30, 0.40, 0.50];
    for &y in &linien_y {
        waagerechter_strich(&mut b, y, 0.06, 0.94, 0.0);
    }
    let mut soll = Vec::new();
    for e in 0..3 {
        let (oben, unten) = (linien_y[e], linien_y[e + 1]);
        let d = 0.02 * e as f64;
        senkrechter_strich(&mut b, 0.34 + d, oben + 0.002, unten - 0.002);
        senkrechter_strich(&mut b, 0.62 + d, oben + 0.002, unten - 0.002);
        let mut zeilen = Vec::new();
        for y in [oben + 0.03, oben + 0.065] {
            schrift(&mut b, y, 0.10, 0.30, &mut zf);
            schrift(&mut b, y, 0.38 + d, 0.58 + d, &mut zf);
            schrift(&mut b, y, 0.66 + d, 0.90, &mut zf);
            zeilen.push(y);
        }
        soll.push((zeilen, [0.10, 0.38 + d, 0.66 + d]));
    }
    // die kurzen Striche sind keine `Linie` (nur die vier waagerechten)
    assert_eq!(linien(&erkennungsmaske(&b), seitenflaeche(&b)).len(), 4);
    // Task 25l: die Einträge sind von Linien begrenzt und haben Spaltenstriche → jede Zelle ist
    // ein Feld (3 Einträge × 3 Zellen), in Lesereihenfolge; `spalten` bleibt leer
    let l = layout(&b, Doppelseiten::Auto);
    assert_eq!(l.bloecke.len(), 9, "{:?}", l.bloecke);
    for (k, block) in l.bloecke.iter().enumerate() {
        let (zeilen, anfaenge) = &soll[k / 3];
        ys_naeherungsweise(&ys(block), zeilen, 0.005);
        assert!(
            (block.kasten[0] - anfaenge[k % 3]).abs() < 0.01,
            "Zelle {k}: {:?} gegen {anfaenge:?}",
            block.kasten
        );
        for v in &block.zeilen {
            assert!(v.spalten.is_empty(), "{v:?}");
        }
    }
}

/// Doppelstrich: zwischen zwei eng benachbarten Strichen steht keine Tinte – kein leerer
/// Teil, `spalten` streng steigend, so viele Teile wie Spalten mit Text.
#[test]
fn doppelstrich_gibt_keine_leere_spalte() {
    let mut b = blatt(BREITE, HOEHE);
    let mut zf = Zufall(31);
    let soll: Vec<f64> = (0..10).map(|i| 0.25 + f64::from(i) * 0.035).collect();
    for &y in &soll {
        schrift(&mut b, y, 0.10, 0.30, &mut zf);
        schrift(&mut b, y, 0.42, 0.62, &mut zf);
        schrift(&mut b, y, 0.74, 0.90, &mut zf);
    }
    senkrechter_strich(&mut b, 0.36, 0.22, 0.60);
    senkrechter_strich(&mut b, 0.366, 0.22, 0.60);
    senkrechter_strich(&mut b, 0.68, 0.22, 0.60);
    let l = layout(&b, Doppelseiten::Auto);
    assert_eq!(l.bloecke.len(), 1, "{:?}", l.bloecke);
    for v in &l.bloecke[0].zeilen {
        assert_eq!(v.spalten.len(), 3, "{v:?}");
        assert!(v.spalten.windows(2).all(|p| p[0] < p[1]), "{v:?}");
        for (s, soll) in v.spalten.iter().zip([0.10, 0.42, 0.74]) {
            assert!((s - soll).abs() < 0.01, "{v:?}");
        }
    }
}

/// Kurrent mit langen Abstrichen (schräg, Neigung 0,25, 90 px durch die Nachbarzeile, wie
/// echte Abstriche leicht gebogen: 3 px) und senkrechten Grundstrichen – in einem Block aus 6
/// Zeilen und in einem aus 2 Zeilen (dort wären 90 px über 60 % der Blockhöhe): keine
/// `spalten`, und keine Tinte wird als Strich gelöscht.
#[test]
fn kurrent_abstriche_keine_spalten() {
    let mut b = blatt(BREITE, HOEHE);
    let mut zf = Zufall(32);
    let mut soll: Vec<f64> = (0..6).map(|i| 0.20 + f64::from(i) * 0.035).collect();
    soll.extend([0.70, 0.735]);
    for &y in &soll {
        kurrent(&mut b, y, 0.10, 0.90, 0, &mut zf);
        let yc = (y * f64::from(HOEHE)) as u32;
        let mut x = 140;
        while x < 1050 {
            for t in 0..90u32 {
                let bogen = (3.0 * (std::f64::consts::PI * f64::from(t) / 90.0).sin()).round();
                let xx = x + t / 4 + bogen as u32;
                rechteck(&mut b, xx, xx + 3, yc + t, yc + t + 1);
            }
            x += 60 + zf.zahl(20);
        }
    }
    let l = layout(&b, Doppelseiten::Auto);
    let alle: Vec<&LageVorschlag> = l.bloecke.iter().flat_map(|b| &b.zeilen).collect();
    assert_eq!(alle.len(), 8, "{:?}", l.bloecke);
    assert!(alle.iter().all(|v| v.spalten.is_empty()), "{alle:?}");
    let roh = flecken_entfernen(&erkennungsmaske(&b), 20);
    let m = seitenmaske(&b);
    assert_eq!(
        tinte_in(&m, 0, BREITE, 0, HOEHE),
        tinte_in(&roh, 0, BREITE, 0, HOEHE)
    );
}

// ---------- Task 25l: Papierfläche ----------

/// Holz (Mittel ≈ 0,76 × Papier, senkrechte Maserung mit dunklen Strichen wie in Dickert
/// VI/SAM_6275) überall, wo `holz(x, y)` gilt; die Blattkante davor ist ein dunkler Saum.
fn holz(b: &mut GrayImage, ist_holz: impl Fn(f64, f64) -> bool) {
    let (w, h) = b.dimensions();
    let mut zf = Zufall(40);
    let mut striche: Vec<(u32, u32)> = Vec::new();
    for _ in 0..900 {
        striche.push((zf.zahl(w), zf.zahl(h)));
    }
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = (f64::from(x) / f64::from(w), f64::from(y) / f64::from(h));
            if ist_holz(fx, fy) {
                let maser = (f64::from(x) / 9.0 + 2.0 * (f64::from(y) / 140.0).sin()).sin();
                let v = 175.0 + 12.0 * maser + f64::from(zf.zahl(9)) - 4.0;
                b.put_pixel(x, y, Luma([v as u8]));
            } else if ist_holz(fx, fy - 3.0 / f64::from(h)) || ist_holz(fx, fy + 3.0 / f64::from(h))
            {
                b.put_pixel(x, y, Luma([120]));
            }
        }
    }
    for (x, y) in striche {
        let (fx, fy) = (f64::from(x) / f64::from(w), f64::from(y) / f64::from(h));
        if ist_holz(fx, fy) && ist_holz(fx, fy + 30.0 / f64::from(h)) {
            rechteck_wert(b, x, x + 2, y, y + 18 + zf.zahl(14), 95);
        }
    }
}

/// Wie Dickert VI/SAM_6275: Holz oben (Blattkante schräg, 0,03 links bis 0,08 rechts) und
/// unten (0,93 bis 0,95) → die Seitenfläche ohne das Holz, keine Tinte und kein Block dort.
#[test]
fn holzunterlage_ausserhalb() {
    let mut b = blatt(BREITE, HOEHE);
    let mut zf = Zufall(41);
    let soll: Vec<f64> = (0..22).map(|i| 0.13 + f64::from(i) * 0.035).collect();
    for &y in &soll {
        schrift(&mut b, y, 0.10, 0.90, &mut zf);
    }
    let oben = |x: f64| 0.03 + 0.05 * x;
    let unten = |x: f64| 0.93 + 0.02 * x;
    let ist_holz = move |x: f64, y: f64| y < oben(x) || y > unten(x);
    holz(&mut b, ist_holz);
    let f = seitenflaeche(&b);
    assert!(f[1] >= 0.025 && f[1] <= 0.085, "{f:?}");
    assert!(f[3] <= 0.955 && f[3] >= soll[21] + 0.01, "{f:?}");
    let m = seitenmaske(&b);
    let im_holz = (0..HOEHE)
        .flat_map(|y| (0..BREITE).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let (fx, fy) = (
                f64::from(x) / f64::from(BREITE),
                f64::from(y) / f64::from(HOEHE),
            );
            ist_holz(fx, fy) && m.get_pixel(x, y).0[0] > 0
        })
        .count();
    assert_eq!(im_holz, 0, "Tinte im Holz");
    let l = layout(&b, Doppelseiten::Auto);
    assert_eq!(l.bloecke.len(), 1, "{:?}", l.bloecke);
    ys_naeherungsweise(&ys(&l.bloecke[0]), &soll, 0.005);
}

/// Ein Daumen am rechten Rand über dem Papier, wie in Dickert VI/SAM_6275: rund, heller als
/// das Papier daneben (≈ 1,3 ×), mit Schattensaum und Nagel → kein Block, keine Tinte im Daumen.
#[test]
fn daumen_am_rand_kein_feld() {
    let mut b = blatt(BREITE, HOEHE);
    let mut zf = Zufall(42);
    let soll: Vec<f64> = (0..20).map(|i| 0.15 + f64::from(i) * 0.035).collect();
    for &y in &soll {
        schrift(&mut b, y, 0.10, 0.84, &mut zf);
    }
    let (w, h) = (f64::from(BREITE), f64::from(HOEHE));
    // Licht zum rechten Rand hin bis 0,85 (der Daumen ist dort 1,3 × so hell wie das Papier)
    let mut b = GrayImage::from_fn(BREITE, HOEHE, |x, y| {
        let licht = 1.0 - 0.15 * ((f64::from(x) / w - 0.6) / 0.4).max(0.0);
        Luma([(f64::from(b.get_pixel(x, y).0[0]) * licht).round() as u8])
    });
    let im_daumen = |x: u32, y: u32| {
        let (dx, dy) = (
            (f64::from(x) - 1.02 * w) / (0.11 * w),
            (f64::from(y) - 0.6 * h) / (0.08 * h),
        );
        (dx * dx + dy * dy).sqrt()
    };
    for y in 0..HOEHE {
        for x in 0..BREITE {
            let d = im_daumen(x, y);
            if d < 1.0 {
                let v = if d > 0.93 { 100.0 } else { 255.0 - 10.0 * d };
                b.put_pixel(x, y, Luma([v as u8]));
                // Nagel: Umriss innen, berührt den Rand nicht
                let (nx, ny) = (
                    (f64::from(x) - 0.955 * w) / (0.028 * w),
                    (f64::from(y) - 0.6 * h) / (0.022 * h),
                );
                let n = (nx * nx + ny * ny).sqrt();
                if (0.85..1.0).contains(&n) {
                    b.put_pixel(x, y, Luma([150]));
                }
            }
        }
    }
    let m = seitenmaske(&b);
    let im = (0..HOEHE)
        .flat_map(|y| (0..BREITE).map(move |x| (x, y)))
        .filter(|&(x, y)| im_daumen(x, y) < 0.9 && m.get_pixel(x, y).0[0] > 0)
        .count();
    assert_eq!(im, 0, "Tinte im Daumen");
    let l = layout(&b, Doppelseiten::Auto);
    assert_eq!(l.bloecke.len(), 1, "{:?}", l.bloecke);
    assert!(l.bloecke[0].kasten[2] < 0.86, "{:?}", l.bloecke[0].kasten);
    ys_naeherungsweise(&ys(&l.bloecke[0]), &soll, 0.005);
}

/// Randabschattung bis 0,72 × Papier in den Ecken (0,86 an den Kanten), Schrift bis an den
/// Rand (3,5 % – die Erkennung beginnt bei 3 %): alles bleibt Seite, keine Zeile fehlt, keine wird gekürzt (25c schnitt hier bei 0,85).
#[test]
fn vignette_bleibt_papier() {
    let mut vorlage = blatt(BREITE, HOEHE);
    let mut zf = Zufall(43);
    let soll: Vec<f64> = (0..25).map(|i| 0.035 + f64::from(i) * 0.038).collect();
    for &y in &soll {
        schrift(&mut vorlage, y, 0.035, 0.965, &mut zf);
    }
    let (w, h) = (f64::from(BREITE), f64::from(HOEHE));
    let b = GrayImage::from_fn(BREITE, HOEHE, |x, y| {
        let dx = (f64::from(x) / w - 0.5) * 2.0;
        let dy = (f64::from(y) / h - 0.5) * 2.0;
        let licht = 1.0 - 0.14 * (dx * dx + dy * dy);
        let v = if vorlage.get_pixel(x, y).0[0] < 128 {
            40.0
        } else {
            230.0
        };
        Luma([(v * licht).round() as u8])
    });
    assert_eq!(seitenflaeche(&b), [0.0, 0.0, 1.0, 1.0]);
    let l = layout(&b, Doppelseiten::Auto);
    let alle: Vec<&LageVorschlag> = l.bloecke.iter().flat_map(|b| &b.zeilen).collect();
    assert_eq!(alle.len(), 25, "{:?}", l.bloecke);
    let gekuerzt: Vec<&&LageVorschlag> = alle
        .iter()
        .filter(|v| !(v.x0 < 0.045 && v.x1 > 0.955))
        .collect();
    assert!(gekuerzt.is_empty(), "Zeilen gekürzt: {gekuerzt:?}");
}

// ---------- Task 25l: Zellen, Zeilen über ihre Schrift, Randnotizen ----------

/// Schräger Strich (3 px dick) von (`x_oben`, `y0`) nach (`x_unten`, `y1`), Bruchteile.
fn schraeger_strich(b: &mut GrayImage, x_oben: f64, x_unten: f64, y0: f64, y1: f64) {
    let (w, h) = (f64::from(b.width()), f64::from(b.height()));
    let (a, e) = ((y0 * h) as u32, (y1 * h) as u32);
    for y in a..e {
        let t = f64::from(y - a) / f64::from(e - a);
        let xc = ((x_oben + (x_unten - x_oben) * t) * w).round() as u32;
        rechteck(b, xc - 1, xc + 2, y, y + 1);
    }
}

/// Register wie Dickert V/SAM_6158: zwei Einträge zwischen drei waagerechten Linien, in jedem
/// drei senkrechte Striche (im zweiten schräg gezogen) → vier Zellen je Eintrag. `leer`:
/// (Eintrag, Zelle) ohne Schrift; `gaensefuss`: (Eintrag, Zelle) nur mit „ (Wiederholungszeichen).
/// Ergebnis: Bild und je Eintrag die Zeilen und die Spannen der Schrift je Zelle.
fn register_mit_zellen(
    leer: &[(usize, usize)],
    gaensefuss: &[(usize, usize)],
) -> (GrayImage, Vec<Vec<f64>>, [(f64, f64); 4]) {
    let mut b = blatt(BREITE, HOEHE);
    let mut zf = Zufall(44);
    let linien_y = [0.20, 0.32, 0.44];
    for &y in &linien_y {
        waagerechter_strich(&mut b, y, 0.06, 0.94, 0.0);
    }
    let spannen = [(0.08, 0.24), (0.35, 0.47), (0.57, 0.69), (0.79, 0.92)];
    let mut zeilen = Vec::new();
    for e in 0..2 {
        let (oben, unten) = (linien_y[e], linien_y[e + 1]);
        for x in [0.30, 0.52, 0.74] {
            let schief = if e == 1 { 0.022 } else { 0.0 };
            schraeger_strich(&mut b, x + schief, x - schief, oben + 0.002, unten - 0.002);
        }
        let ys = vec![oben + 0.035, oben + 0.075];
        for (c, &(x0, x1)) in spannen.iter().enumerate() {
            if leer.contains(&(e, c)) {
                continue;
            }
            if gaensefuss.contains(&(e, c)) {
                let (xm, ym) = (((x0 + x1) / 2.0 * 1200.0) as u32, (ys[0] * 1800.0) as u32);
                rechteck(&mut b, xm - 4, xm - 1, ym - 6, ym + 6);
                rechteck(&mut b, xm + 3, xm + 6, ym - 6, ym + 6);
                continue;
            }
            for &y in &ys {
                schrift(&mut b, y, x0, x1, &mut zf);
            }
        }
        zeilen.push(ys);
    }
    (b, zeilen, spannen)
}

/// Nutzer 13.12.2026 (Markierung V/SAM_6158): jede Zelle zwischen zwei senkrechten Strichen
/// eines Eintrags ist ein eigenes Feld – 2 Einträge × 4 Zellen → 8 Blöcke, im Eintrag links
/// → rechts, Einträge oben → unten; die Zeilen jeder Zelle liegen in der Zelle.
#[test]
fn register_zellen_sind_felder() {
    let (b, zeilen, spannen) = register_mit_zellen(&[], &[]);
    let l = layout(&b, Doppelseiten::Auto);
    assert_eq!(l.bloecke.len(), 8, "{:?}", l.bloecke);
    for (k, block) in l.bloecke.iter().enumerate() {
        let (e, (x0, x1)) = (k / 4, spannen[k % 4]);
        assert!(
            (block.kasten[0] - x0).abs() < 0.015 && (block.kasten[2] - x1).abs() < 0.015,
            "Block {k}: {:?} gegen {x0}–{x1}",
            block.kasten
        );
        ys_naeherungsweise(&ys(block), &zeilen[e], 0.005);
        for v in &block.zeilen {
            assert!(v.spalten.is_empty(), "{v:?}");
            assert!(
                (v.x0 - x0).abs() < 0.015 && (v.x1 - x1).abs() < 0.015,
                "{v:?}"
            );
        }
    }
}

/// Eine Zelle ohne Tinte ist kein Feld; ein „ allein in einer Zelle ist Tinte und ein Feld.
#[test]
fn leere_zelle_kein_feld() {
    let (b, zeilen, spannen) = register_mit_zellen(&[(0, 2)], &[(0, 3)]);
    let l = layout(&b, Doppelseiten::Auto);
    assert_eq!(l.bloecke.len(), 7, "{:?}", l.bloecke);
    let mitte = |k: &Block| (k.kasten[0] + k.kasten[2]) / 2.0;
    // Eintrag 1: Zellen 0, 1 und das „ in Zelle 3
    for (k, c) in [(0usize, 0usize), (1, 1), (2, 3)] {
        let (x0, x1) = spannen[c];
        assert!(
            mitte(&l.bloecke[k]) > x0 - 0.01 && mitte(&l.bloecke[k]) < x1 + 0.01,
            "Block {k} nicht in Zelle {c}: {:?}",
            l.bloecke[k].kasten
        );
    }
    let fuss = &l.bloecke[2];
    assert!(fuss.kasten[2] - fuss.kasten[0] < 0.03, "{:?}", fuss.kasten);
    assert_eq!(fuss.zeilen.len(), 1, "{fuss:?}");
    assert!((fuss.zeilen[0].y - zeilen[0][0]).abs() < 0.01, "{fuss:?}");
    for block in &l.bloecke[3..] {
        ys_naeherungsweise(&ys(block), &zeilen[1], 0.005);
    }
}

/// DSC04610: Zeilen laufen über ihre Schrift, nicht über die Blockbreite – ein Fleck unter
/// `KLEINST_PX` im Band weit hinter einer kurzen Zeile (Lücke > 3 Zeilenabstände) verlängert
/// sie nicht.
#[test]
fn zeile_nur_ueber_ihre_schrift() {
    let mut b = blatt(BREITE, HOEHE);
    let mut zf = Zufall(45);
    let soll: Vec<f64> = (0..9).map(|i| 0.30 + f64::from(i) * 0.035).collect();
    for (i, &y) in soll.iter().enumerate() {
        let ende = if i == 4 { 0.30 } else { 0.90 };
        schrift(&mut b, y, 0.10, ende, &mut zf);
    }
    // Fleck weit rechts: ein Häkchen (2 × 12 px), das nur mit 6 Zeilen (12 px, unter
    // KLEINST_PX) in das Band der kurzen Zeile reicht (R71: nur so kleine Flecken sind
    // Ausreißer; ein größerer Fleck gehört zur Zeile)
    let (xf, yf) = ((0.80 * 1200.0) as u32, (soll[4] * 1800.0) as u32);
    rechteck(&mut b, xf, xf + 2, yf + 19, yf + 31);
    let l = layout(&b, Doppelseiten::Auto);
    let alle: Vec<LageVorschlag> = l.bloecke.iter().flat_map(|b| b.zeilen.clone()).collect();
    ys_naeherungsweise(&alle.iter().map(|v| v.y).collect::<Vec<_>>(), &soll, 0.005);
    assert!((alle[4].x1 - 0.30).abs() <= 0.01, "{:?}", alle[4]);
    for (i, v) in alle.iter().enumerate().filter(|(i, _)| *i != 4) {
        assert!(
            (v.x0 - 0.10).abs() < 0.01 && (v.x1 - 0.90).abs() < 0.01,
            "{i}: {v:?}"
        );
    }
}

/// DSC04610: Randnotizen links neben dem Haupttext, eine senkrechte Lücke von ≈ 2,9
/// Zeilenabständen dazwischen, die Zeilen fluchten → eigene Blöcke (keine Tabelle).
#[test]
fn randnotiz_eigenes_feld() {
    let mut b = blatt(BREITE, HOEHE);
    let mut zf = Zufall(46);
    let soll: Vec<f64> = (0..20).map(|i| 0.15 + f64::from(i) * 0.035).collect();
    for &y in &soll {
        schrift(&mut b, y, 0.45, 0.92, &mut zf);
    }
    for i in [2, 3, 4, 12, 13] {
        schrift(&mut b, soll[i], 0.08, 0.30, &mut zf);
    }
    let l = layout(&b, Doppelseiten::Auto);
    assert_eq!(l.bloecke.len(), 3, "{:?}", l.bloecke);
    let haupt = l
        .bloecke
        .iter()
        .find(|b| b.kasten[0] > 0.4)
        .expect("Haupttext");
    ys_naeherungsweise(&ys(haupt), &soll, 0.005);
    let mut notizen: Vec<&Block> = l.bloecke.iter().filter(|b| b.kasten[2] < 0.32).collect();
    notizen.sort_by(|p, q| p.kasten[1].total_cmp(&q.kasten[1]));
    assert_eq!(notizen.len(), 2, "{:?}", l.bloecke);
    ys_naeherungsweise(&ys(notizen[0]), &soll[2..5], 0.005);
    ys_naeherungsweise(&ys(notizen[1]), &soll[12..14], 0.005);
}

// ---------- Task 25l Fix-Runde 1: Ruling R71 (die Erkennung verwirft nie Schrift) ----------

/// Ein „ (zwei kurze Striche, je 3 × 7 px) 4 Zeilenabstände vor der Schrift einer Zeile (im
/// selben Block, die Nachbarzeilen beginnen früher) liegt in deren `x0..x1` (R71: nur Flecken
/// unter `KLEINST_PX` sind Ausreißer).
#[test]
fn gaensefuss_vor_der_zeile_bleibt_in_ihr() {
    let mut b = blatt(BREITE, HOEHE);
    let mut zf = Zufall(47);
    let soll: Vec<f64> = (0..9).map(|i| 0.30 + f64::from(i) * 0.035).collect();
    // Tabelle ohne Striche: in Zeile 4 steht in der ersten Spalte nur ein „
    for (i, &y) in soll.iter().enumerate() {
        let anfang = if i == 4 { 0.40 } else { 0.10 };
        schrift(&mut b, y, anfang, 0.90, &mut zf);
    }
    // „ 4 A (≈ 252 px) vor der Schrift der Zeile 4
    let (xg, yg) = (480 - 252, (soll[4] * 1800.0) as u32);
    rechteck(&mut b, xg, xg + 3, yg - 10, yg - 3);
    rechteck(&mut b, xg + 7, xg + 10, yg - 10, yg - 3);
    let l = layout(&b, Doppelseiten::Auto);
    let alle: Vec<LageVorschlag> = l.bloecke.iter().flat_map(|b| b.zeilen.clone()).collect();
    let z = alle
        .iter()
        .find(|v| (v.y - soll[4]).abs() < 0.005)
        .expect("Zeile 4");
    assert!(
        z.x0 <= f64::from(xg) / 1200.0 + 0.002,
        "„ nicht in der Zeile: {z:?}"
    );
    assert!((z.x1 - 0.90).abs() < 0.01, "{z:?}");
}

/// Ein flacher Zug (Gedankenstrich, 3 px hoch) auf Papier gleich an der Grenze zum Hintergrund
/// ist Schrift, keine Blattkante (R71).
#[test]
fn strich_an_der_grenze_bleibt() {
    let mut b = blatt(BREITE, HOEHE);
    rechteck_wert(&mut b, 0, BREITE, 0, 60, 60);
    let mut zf = Zufall(48);
    for i in 0..12 {
        schrift(&mut b, 0.2 + f64::from(i) * 0.035, 0.10, 0.90, &mut zf);
    }
    rechteck(&mut b, 300, 360, 70, 73);
    let m = seitenmaske(&b);
    assert!(
        tinte_in(&m, 300, 360, 68, 75) > 100,
        "Strich an der Grenze fehlt"
    );
}

// ---------- Task 25m: Zellen an echten Registern, Zuschnitt ----------

/// Spannen der Schrift je Zelle in den Registern unten (Bruchteile der Breite).
const SPANNEN: [(f64, f64); 4] = [(0.08, 0.24), (0.35, 0.47), (0.57, 0.69), (0.79, 0.92)];
/// Mitten der drei Zellstriche zwischen den Spannen.
const STRICHE_X: [f64; 3] = [0.30, 0.52, 0.74];

/// Strich (3 px dick) durch die Mitte `x` (Bruchteil) von `y0` bis `y1`, um `grad` geneigt,
/// mit einer Lücke von `luecke` Pixeln in der Mitte (0: durchgehend).
fn strich_geneigt(b: &mut GrayImage, x: f64, y0: f64, y1: f64, grad: f64, luecke: u32) {
    let (w, h) = (f64::from(b.width()), f64::from(b.height()));
    let (a, e) = ((y0 * h) as u32, (y1 * h) as u32);
    let ym = f64::from(a + e) / 2.0;
    let m = grad.to_radians().tan();
    for y in a..e {
        if luecke > 0
            && f64::from(y) >= ym - f64::from(luecke) / 2.0
            && f64::from(y) < ym + f64::from(luecke) / 2.0
        {
            continue;
        }
        let xc = (x * w + m * (f64::from(y) - ym)).round() as u32;
        rechteck(b, xc - 1, xc + 2, y, y + 1);
    }
}

/// Zwei Einträge mit je zwei Schriftzeilen in den vier Spannen und drei Zellstrichen; mit
/// `linien` zwischen waagerechten Linien (0,20 / 0,32 / 0,44), sonst ohne. Ergebnis: Bild und
/// je Eintrag die Zeilen.
fn register_25m(
    linien: bool,
    grad: f64,
    luecke: u32,
    mit: impl Fn(&mut GrayImage, usize),
) -> (GrayImage, Vec<Vec<f64>>) {
    let mut b = blatt(BREITE, HOEHE);
    let mut zf = Zufall(50);
    let oben = [0.20, 0.32];
    let mut zeilen = Vec::new();
    for (e, &o) in oben.iter().enumerate() {
        let u = o + 0.12;
        if linien {
            waagerechter_strich(&mut b, o, 0.06, 0.94, 0.0);
            waagerechter_strich(&mut b, u, 0.06, 0.94, 0.0);
        }
        let ys = vec![o + 0.035, o + 0.075];
        for &(x0, x1) in &SPANNEN {
            for &y in &ys {
                schrift(&mut b, y, x0, x1, &mut zf);
            }
        }
        // Striche über beide Schriftzeilen (ohne Linien etwas kürzer als der Eintrag)
        let (s0, s1) = if linien {
            (o + 0.002, u - 0.002)
        } else {
            (o + 0.012, u - 0.012)
        };
        for &x in &STRICHE_X {
            strich_geneigt(&mut b, x, s0, s1, grad, luecke);
        }
        mit(&mut b, e);
        zeilen.push(ys);
    }
    (b, zeilen)
}

/// Prüft: 2 Einträge × 4 Zellen, je Zelle ein Block über ihre Schrift mit beiden Zeilen.
fn vier_zellen_je_eintrag(l: &Layout, zeilen: &[Vec<f64>]) {
    assert_eq!(l.bloecke.len(), 8, "{:?}", l.bloecke);
    for (k, block) in l.bloecke.iter().enumerate() {
        let (e, (x0, x1)) = (k / 4, SPANNEN[k % 4]);
        assert!(
            (block.kasten[0] - x0).abs() < 0.015 && (block.kasten[2] - x1).abs() < 0.015,
            "Block {k}: {:?} gegen {x0}–{x1}",
            block.kasten
        );
        ys_naeherungsweise(&ys(block), &zeilen[e], 0.005);
    }
}

/// Zellstriche um 8° geneigt: die Zellgrenze folgt dem Strich als Gerade → 4 Zellen je Eintrag,
/// keine Schrift abgeschnitten.
#[test]
fn schraege_striche_teilen_zellen() {
    let (b, zeilen) = register_25m(true, 8.0, 0, |_, _| {});
    vier_zellen_je_eintrag(&layout(&b, Doppelseiten::Auto), &zeilen);
    let (b, zeilen) = register_25m(true, -8.0, 0, |_, _| {});
    vier_zellen_je_eintrag(&layout(&b, Doppelseiten::Auto), &zeilen);
}

/// Zellstriche mit einer Lücke von ½ Zeilenabstand (abgesetzt) teilen trotzdem.
#[test]
fn unterbrochene_striche_teilen() {
    // Zeilenabstand 0,04 × 1800 = 72 px → Lücke 36 px
    let (b, zeilen) = register_25m(true, 5.0, 36, |_, _| {});
    vier_zellen_je_eintrag(&layout(&b, Doppelseiten::Auto), &zeilen);
}

/// Task 25n (Nutzer 19.12.2026: „überempfindlich“): Ohne waagerechte Linien gibt es keine
/// Zellen – senkrechte Züge im Fließtext (Ober- und Unterlängen, zufällig übereinander) teilen
/// nichts; die Schrift bleibt in Blöcken von unten her, keine Zeile fehlt. Zellen gibt es nur
/// in Registertabellen mit Linien (siehe `schraege_striche_teilen_zellen`).
#[test]
fn fliesstext_ohne_linien_keine_zellen() {
    let (b, zeilen) = register_25m(false, 6.0, 0, |_, _| {});
    assert!(
        linien(&erkennungsmaske(&b), seitenflaeche(&b))
            .iter()
            .all(|l| !l.waagerecht),
        "keine waagerechten Linien"
    );
    let l = layout(&b, Doppelseiten::Auto);
    // je Eintrag höchstens ein Block je Spanne nebeneinander wäre eine Zelle: hier keine Zelle,
    // die nur eine Spanne deckt
    let zellen = l
        .bloecke
        .iter()
        .filter(|b| {
            SPANNEN.iter().any(|&(x0, x1)| {
                (b.kasten[0] - x0).abs() < 0.015 && (b.kasten[2] - x1).abs() < 0.015
            })
        })
        .count();
    assert_eq!(zellen, 0, "Zellen ohne Linien: {:?}", l.bloecke);
    assert!(l.bloecke.len() <= 2, "{:?}", l.bloecke);
    let mut alle: Vec<f64> = l.bloecke.iter().flat_map(ys).collect();
    alle.sort_by(f64::total_cmp);
    alle.dedup_by(|a, b| (*a - *b).abs() < 0.005);
    let soll: Vec<f64> = zeilen.concat();
    ys_naeherungsweise(&alle, &soll, 0.005);
}

/// Keine Splitter: ein kurzer Strichrest (3 × 60 px) allein in einer sonst leeren Zelle ist
/// kein eigenes Feld – er kommt zur Nachbarzelle desselben Eintrags; ein Doppelstrich gibt
/// keine leere Zelle.
#[test]
fn keine_splitter() {
    // im ersten Eintrag ist die zweite Spanne leer bis auf den Strichrest, und neben dem
    // ersten Strich steht ein zweiter (Doppelstrich)
    let (b, zeilen) = register_25m(true, 0.0, 0, |b, e| {
        if e == 0 {
            let (x0, x1) = SPANNEN[1];
            rechteck_wert(
                b,
                (x0 * 1200.0) as u32 - 10,
                (x1 * 1200.0) as u32 + 10,
                370,
                570,
                PAPIER,
            );
            let xr = (0.41 * 1200.0) as u32;
            rechteck(b, xr, xr + 3, 420, 480);
            strich_geneigt(b, 0.30 + 8.0 / 1200.0, 0.2015, 0.3185, 0.0, 0);
        }
    });
    let l = layout(&b, Doppelseiten::Auto);
    assert_eq!(l.bloecke.len(), 7, "{:?}", l.bloecke);
    // der Rest liegt in einem Block des ersten Eintrags (keinem eigenen)
    let xr = 0.41;
    let mit_rest: Vec<&Block> = l
        .bloecke
        .iter()
        .filter(|b| b.kasten[0] <= xr && b.kasten[2] >= xr + 0.002 && b.kasten[1] < 0.3)
        .collect();
    assert_eq!(mit_rest.len(), 1, "{:?}", l.bloecke);
    assert!(
        mit_rest[0].kasten[2] - mit_rest[0].kasten[0] > 0.1,
        "{:?}",
        mit_rest[0]
    );
    for block in &l.bloecke[3..] {
        ys_naeherungsweise(&ys(block), &zeilen[1], 0.005);
    }
}

/// Ruling R86: Mit Zuschnitt wird nur darin erkannt – Schrift und Tintenflächen außerhalb
/// geben keinen Block und keine Zeile; alle Angaben in Bruchteilen des ganzen Fotos.
#[test]
fn layout_im_zuschnitt_nichts_ausserhalb() {
    let mut b = blatt(BREITE, HOEHE);
    let mut zf = Zufall(51);
    let soll: Vec<f64> = (0..10).map(|i| 0.32 + f64::from(i) * 0.035).collect();
    for &y in &soll {
        schrift(&mut b, y, 0.20, 0.80, &mut zf);
    }
    // außerhalb: Schrift oben und unten, eine Tintenfläche links, Text rechts
    for y in [0.08, 0.12, 0.85, 0.9] {
        schrift(&mut b, y, 0.10, 0.90, &mut zf);
    }
    rechteck(&mut b, 20, 110, 600, 900);
    for y in [0.4, 0.45, 0.5] {
        schrift(&mut b, y, 0.88, 0.98, &mut zf);
    }
    let z = [0.15, 0.27, 0.85, 0.7];
    let l = layout_im_zuschnitt(&b, z, Doppelseiten::Auto);
    assert!(!l.bloecke.is_empty());
    for block in &l.bloecke {
        let k = block.kasten;
        assert!(
            k[0] >= z[0] - 0.001
                && k[1] >= z[1] - 0.001
                && k[2] <= z[2] + 0.001
                && k[3] <= z[3] + 0.001,
            "Block außerhalb: {k:?}"
        );
        for v in &block.zeilen {
            assert!(
                v.y > z[1] && v.y < z[3] && v.x0 >= z[0] - 0.001 && v.x1 <= z[2] + 0.001,
                "{v:?}"
            );
        }
    }
    let alle: Vec<f64> = l.bloecke.iter().flat_map(ys).collect();
    ys_naeherungsweise(&alle, &soll, 0.005);
    for v in l.bloecke.iter().flat_map(|b| &b.zeilen) {
        assert!(
            (v.x0 - 0.20).abs() < 0.01 && (v.x1 - 0.80).abs() < 0.01,
            "{v:?}"
        );
    }
    // ohne Zuschnitt (ganze Seitenfläche) zählt die Schrift oben und unten mit
    let ganz: usize = layout(&b, Doppelseiten::Auto)
        .bloecke
        .iter()
        .map(|b| b.zeilen.len())
        .sum();
    assert!(ganz > soll.len(), "{ganz}");
    // leerer Zuschnitt: nichts
    assert!(
        layout_im_zuschnitt(&b, [0.5, 0.5, 0.5, 0.9], Doppelseiten::Auto)
            .bloecke
            .is_empty()
    );
}

/// Fix-Runde 1, Ruling R88 (R71: die Erkennung verwirft nie Schrift): Ein flacher Block am
/// Rand eines engen Zuschnitts fällt nur weg, wenn er keine Schrift trägt – eine Schriftzeile,
/// die oben am Zuschnitt klebt (ihre Oberlängen sind abgeschnitten), bleibt ein Feld; ein
/// reiner Kantenstreifen (dünner Zug am unteren Rand) bleibt keins.
#[test]
fn zuschnittrand_schrift_bleibt_kante_nicht() {
    let mut b = blatt(BREITE, HOEHE);
    let mut zf = Zufall(52);
    // Kopfzeile, deren Oberkante der Zuschnitt abschneidet, mit Abstand zum Text darunter
    let kopf = 0.22;
    schrift(&mut b, kopf, 0.20, 0.60, &mut zf);
    let soll: Vec<f64> = (0..8).map(|i| 0.33 + f64::from(i) * 0.035).collect();
    for &y in &soll {
        schrift(&mut b, y, 0.15, 0.85, &mut zf);
    }
    // Kantenstreifen: dünner Zug (4 px) am unteren Rand des Zuschnitts
    let unten = 0.70;
    let yk = (unten * 1800.0) as u32 - 5;
    rechteck(&mut b, 300, 450, yk, yk + 4);
    let z = [0.10, kopf - 5.0 / 1800.0, 0.90, unten];
    let l = layout_im_zuschnitt(&b, z, Doppelseiten::Auto);
    let alle: Vec<f64> = l.bloecke.iter().flat_map(ys).collect();
    assert!(
        alle.iter().any(|&y| (y - kopf).abs() < 0.01),
        "Kopfzeile am Zuschnittrand verloren: {:?}",
        l.bloecke
    );
    for block in &l.bloecke {
        assert!(
            !(block.kasten[1] > unten - 0.01 && block.kasten[3] <= unten + 0.001),
            "Kantenstreifen ist ein Feld: {:?}",
            block.kasten
        );
    }
    ys_naeherungsweise(
        &alle
            .iter()
            .copied()
            .filter(|&y| y > 0.3)
            .collect::<Vec<_>>(),
        &soll,
        0.005,
    );
}

/// Schluss-Review B 346: Eine Zeile ohne Vorschlag geht zu dem Block, der ihr altes Feld
/// deckt, nicht zum Nachbarn (hier dem Block der Zeile davor).
#[test]
fn zeile_ohne_vorschlag_folgt_ihrem_feld() {
    let mut s = Seite::aus_bytes(
        json!({"felder": [
            {"id": "f-aaaaaaaa", "kasten": [0.1, 0.1, 0.9, 0.3]},
            {"id": "f-bbbbbbbb", "kasten": [0.1, 0.4, 0.9, 0.6]}],
          "zeilen": [
            {"n": 1, "y": 0.2, "text": "eins", "feld": "f-aaaaaaaa"},
            {"n": 2, "y": 0.5, "text": "zwei", "feld": "f-bbbbbbbb"}]})
        .to_string()
        .as_bytes(),
    )
    .unwrap();
    let vorschlag = |y: f64| LageVorschlag {
        y,
        x0: 0.1,
        x1: 0.9,
        spalten: Vec::new(),
    };
    let l = Layout {
        bloecke: vec![
            Block {
                kasten: [0.1, 0.1, 0.9, 0.3],
                zeilen: vec![vorschlag(0.2)],
            },
            Block {
                kasten: [0.1, 0.4, 0.9, 0.6],
                zeilen: vec![],
            },
        ],
        doppelseite: false,
        bund: None,
    };
    let paare = vec![(Some(0), Some((0, vorschlag(0.2)))), (Some(1), None)];
    anwenden(&mut s, &l, &paare);
    assert_eq!(feld_der_zeile(&s, 0), 0);
    assert_eq!(
        feld_der_zeile(&s, 1),
        1,
        "zwei bleibt im Block ihres alten Feldes"
    );
}

/// Task 25n (Nutzer 19.12.2026, VI/SAM_6259, 6275, 6277): Der Umriss eines Daumens, den die
/// erkannte Seitenfläche am Rand abschneidet (dick, klein, liegt an), ist kein Feld; eine
/// Schriftzeile, die unten an der Kante der Seitenfläche liegt, bleibt ein Feld (R71), ebenso
/// der Text.
#[test]
fn daumen_an_seitenflaeche_kein_feld() {
    let mut b = blatt(BREITE, HOEHE);
    let mut zf = Zufall(60);
    let soll: Vec<f64> = (0..12).map(|i| 0.15 + f64::from(i) * 0.035).collect();
    for &y in &soll {
        schrift(&mut b, y, 0.10, 0.80, &mut zf);
    }
    // dunkler Tisch rechts ab 0,9: dort endet die Seitenfläche
    rechteck_wert(&mut b, 1080, BREITE, 0, HOEHE, 60);
    // Nagelumriss: dicker Ring (11 px), 90 px breit und knapp 100 px hoch, über die Kante
    // der Seite (wie VI/SAM_6259: 85 × 57 px bei 1350 × 1800)
    let (cx, cy) = (1060.0_f64, 1150.0_f64);
    for y in 1090..1210u32 {
        for x in 980..1080u32 {
            let d = (((f64::from(x) - cx) / 60.0).powi(2) + ((f64::from(y) - cy) / 38.0).powi(2))
                .sqrt();
            if (1.0..1.25).contains(&d) {
                b.put_pixel(x, y, Luma([TINTE]));
            }
        }
    }
    // eine Schriftzeile an der Unterkante des Fotos (der Seitenfläche)
    let unten = 1.0 - 14.0 / f64::from(HOEHE);
    schrift(&mut b, unten, 0.20, 0.70, &mut zf);
    let l = layout(&b, Doppelseiten::Auto);
    for block in &l.bloecke {
        assert!(
            block.kasten[2] < 0.85,
            "Feld auf dem Daumen: {:?}",
            block.kasten
        );
    }
    let alle: Vec<f64> = l.bloecke.iter().flat_map(ys).collect();
    assert!(
        alle.iter().any(|&y| (y - unten).abs() < 0.01),
        "Schriftzeile an der Kante verloren: {:?}",
        l.bloecke
    );
    ys_naeherungsweise(
        &alle
            .iter()
            .copied()
            .filter(|&y| y < 0.9)
            .collect::<Vec<_>>(),
        &soll,
        0.005,
    );
}

/// Task 25n (Ruling R88 bleibt am Zuschnitt der Nutzer, Schluss-Review B M3): Ein großer
/// Schriftzug (Schnörkel, 160 px hoch, mit einem Wort verbunden), der am Rand des Zuschnitts
/// klebt, bleibt Schrift und Teil eines Felds – auch höher als 6 % des Fotos.
#[test]
fn zuschnittrand_schrift_bleibt() {
    let mut b = blatt(BREITE, HOEHE);
    let mut zf = Zufall(61);
    let soll: Vec<f64> = (0..8).map(|i| 0.33 + f64::from(i) * 0.035).collect();
    for &y in &soll {
        schrift(&mut b, y, 0.20, 0.85, &mut zf);
    }
    // Schnörkel am linken Zuschnittrand (x = 0,15): Zickzack 30 px breit, 160 px hoch, unten
    // mit dem ersten Wort der ersten Zeile verbunden
    let x0 = (0.15 * 1200.0) as u32;
    let y_wort = (soll[0] * 1800.0) as u32;
    for y in (y_wort - 150)..(y_wort + 10) {
        let t = (y % 40) as i64;
        let dx = if t < 20 { t } else { 40 - t } as u32;
        rechteck(&mut b, x0 + dx, x0 + dx + 4, y, y + 1);
    }
    rechteck(
        &mut b,
        x0,
        (0.20 * 1200.0) as u32 + 2,
        y_wort + 6,
        y_wort + 10,
    );
    let z = [0.15, 0.20, 0.90, 0.70];
    let l = layout_im_zuschnitt(&b, z, Doppelseiten::Auto);
    assert!(
        l.bloecke
            .iter()
            .any(|blk| blk.kasten[0] < 0.16 && blk.kasten[1] < soll[0] - 0.05),
        "Schnörkel am Zuschnittrand verloren: {:?}",
        l.bloecke
    );
    let alle: Vec<f64> = l.bloecke.iter().flat_map(ys).collect();
    for &y in &soll {
        assert!(
            alle.iter().any(|&v| (v - y).abs() < 0.006),
            "Zeile {y} fehlt: {alle:?}"
        );
    }
}
