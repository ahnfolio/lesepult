//! Tintenmasken: Max-Filter, [`tintenmaske`] wie `zeilenlage.tintenmaske`, Papiermaske,
//! Zusammenhangskomponenten, [`flecken_entfernen`] und die [`seitenmaske`].

use image::GrayImage;

use super::linien::{LINIE_DICKE, Strich, striche, striche_entfernen};
use super::seitenflaeche::{Papierflaeche, papierflaeche, seitenflaeche_px};
use super::{Px, Vereinigung};

/// Kleinste Zusammenhangskomponente (Pixel), die als Schrift zählt; kleinere sind Flecken.
pub const KLEINST_PX: u32 = 20;

// ---------- Maske ----------

/// Gleitendes Maximum über `2·r + 1` Werte, am Rand wiederholt (van Herk/Gil-Werman).
fn max_fenster(src: &[u8], r: usize, aus: &mut Vec<u8>) {
    let n = src.len();
    aus.clear();
    if n == 0 {
        return;
    }
    let k = 2 * r + 1;
    let erst = src[0];
    let letzt = src[n - 1];
    let pad: Vec<u8> = std::iter::repeat_n(erst, r)
        .chain(src.iter().copied())
        .chain(std::iter::repeat_n(letzt, r + k))
        .collect();
    let m = pad.len();
    let mut vor = vec![0u8; m];
    let mut nach = vec![0u8; m];
    for i in 0..m {
        vor[i] = if i % k == 0 {
            pad[i]
        } else {
            vor[i - 1].max(pad[i])
        };
    }
    for i in (0..m).rev() {
        nach[i] = if i % k == k - 1 || i == m - 1 {
            pad[i]
        } else {
            nach[i + 1].max(pad[i])
        };
    }
    aus.extend((0..n).map(|x| nach[x].max(vor[x + k - 1])));
}

/// Max-Filter 15 × 15 (Rand wiederholt, wie `ImageFilter.MaxFilter(15)`).
pub(super) fn max15(bild: &GrayImage) -> GrayImage {
    let (w, h) = (bild.width() as usize, bild.height() as usize);
    let roh = bild.as_raw();
    let mut waag = vec![0u8; w * h];
    let mut puffer = Vec::new();
    for y in 0..h {
        max_fenster(&roh[y * w..(y + 1) * w], 7, &mut puffer);
        waag[y * w..(y + 1) * w].copy_from_slice(&puffer);
    }
    let mut aus = vec![0u8; w * h];
    let mut spalte = vec![0u8; h];
    for x in 0..w {
        for y in 0..h {
            spalte[y] = waag[y * w + x];
        }
        max_fenster(&spalte, 7, &mut puffer);
        for y in 0..h {
            aus[y * w + x] = puffer[y];
        }
    }
    GrayImage::from_raw(w as u32, h as u32, aus).expect("Größe stimmt")
}

fn maske_aus(bild: &GrayImage, max: &GrayImage, hell: impl Fn(u8) -> bool) -> GrayImage {
    let roh: Vec<u8> = bild
        .as_raw()
        .iter()
        .zip(max.as_raw())
        .map(|(&v, &m)| {
            let papier = (f64::from(m) * 0.72) as i32;
            if papier - i32::from(v) > 0 && hell(m) {
                255
            } else {
                0
            }
        })
        .collect();
    GrayImage::from_raw(bild.width(), bild.height(), roh).expect("Größe stimmt")
}

/// 0/255-Maske der Schrift: deutlich dunkler als das Papier gleich daneben, d. h.
/// `max15(v)·0,72 − v > 0` (Max-Filter 15 px), wie `zeilenlage.tintenmaske`.
pub fn tintenmaske(bild: &GrayImage) -> GrayImage {
    maske_aus(bild, &max15(bild), |_| true)
}

// ---------- Erkennungsmaske (Task 25k) ----------

/// Kantenlänge der Kacheln für das Papierlicht: dieser Bruchteil der längeren Bildseite …
const LICHT_KACHEL: f64 = 1.0 / 56.0;
/// … und je Kachel dieses Quantil der Helligkeit (Papier, Tinte fällt heraus).
const LICHT_QUANTIL: usize = 90;
/// Schwelle: so viele robuste Streuungen (1,4826 × MAD) unter dem Median des ausgeglichenen
/// Bilds …
const ERKENNUNG_STREUUNG: f64 = 4.0;
/// … mindestens so weit darunter (Rauschen glatten Papiers, Zwischenwerte des Lichts) …
const ERKENNUNG_MIN: f64 = 0.06;
/// … und höchstens so weit (sehr unruhiges Papier: dann zählt nur deutliche Schrift).
const ERKENNUNG_MAX: f64 = 0.25;
/// Großflächig Dunkles (Licht unter diesem Anteil des Papiers) ist nie Schrift (wie
/// `_papiermaske`).
const DUNKEL_FLAECHE: f64 = 0.55;

/// Papierlicht je Pixel: je Kachel das [`LICHT_QUANTIL`]-%-Quantil, zwischen den
/// Kachelmitten bilinear (Lichtverlauf, Randabschattung).
fn papierlicht(bild: &GrayImage) -> Vec<f32> {
    let (w, h) = bild.dimensions();
    let k = ((f64::from(w.max(h)) * LICHT_KACHEL).round() as u32).max(8);
    let (gx, gy) = (w.div_ceil(k) as usize, h.div_ceil(k) as usize);
    let roh = bild.as_raw();
    let mut kachel = vec![0f32; gx * gy];
    for j in 0..gy {
        for i in 0..gx {
            let mut hist = [0u32; 256];
            let (x0, y0) = (i as u32 * k, j as u32 * k);
            let (x1, y1) = ((x0 + k).min(w), (y0 + k).min(h));
            for y in y0..y1 {
                for &v in &roh[(y * w + x0) as usize..(y * w + x1) as usize] {
                    hist[v as usize] += 1;
                }
            }
            let n: u32 = hist.iter().sum();
            let ziel = (n as usize * LICHT_QUANTIL).div_ceil(100) as u32;
            let mut summe = 0;
            kachel[j * gx + i] = hist
                .iter()
                .position(|&c| {
                    summe += c;
                    summe >= ziel.max(1)
                })
                .unwrap_or(255) as f32;
        }
    }
    let mitte = |p: u32| (f64::from(p) + 0.5) / f64::from(k) - 0.5;
    let stelle = |p: u32, n: usize| {
        let t = mitte(p).clamp(0.0, (n - 1) as f64);
        let a = (t.floor() as usize).min(n - 1);
        (a, (a + 1).min(n - 1), (t - a as f64) as f32)
    };
    let spalten: Vec<(usize, usize, f32)> = (0..w).map(|x| stelle(x, gx)).collect();
    let mut aus = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        let (j0, j1, ty) = stelle(y, gy);
        for &(i0, i1, tx) in &spalten {
            let oben = kachel[j0 * gx + i0] * (1.0 - tx) + kachel[j0 * gx + i1] * tx;
            let unten = kachel[j1 * gx + i0] * (1.0 - tx) + kachel[j1 * gx + i1] * tx;
            aus.push(oben * (1.0 - ty) + unten * ty);
        }
    }
    aus
}

/// Die Maske für die Erkennung (nicht für die Ansicht; [`tintenmaske`] bleibt Python-gleich):
///
/// 1. Licht ausgleichen: das Bild durch das großflächig geglättete Papier teilen ([`papierlicht`]: 90-%-Quantil je Kachel von 1/56 der längeren Bildseite,
///    bilinear) – Lichtverlauf und Randabschattung fallen heraus.
/// 2. Schwelle je Seite aus der Verteilung des ausgeglichenen Bilds in der
///    [`seitenflaeche`](super::seitenflaeche): Median − 4 robuste Streuungen (1,4826 × MAD),
///    mindestens 0,06 und höchstens 0,25 darunter. Anders als Otsu (das bei schwarzer Tinte
///    zwischen Tinte und Papier trennt) zählen so auch blasse Tinte und Bleistift.
/// 3. Wie `_papiermaske`: wo das Papierlicht unter 0,55 × Papier liegt (Tisch, tiefer
///    Bundschatten), ist nie Tinte.
///
/// 0/255, gleiche Größe wie das Foto.
pub fn erkennungsmaske(bild: &GrayImage) -> GrayImage {
    let (w, h) = bild.dimensions();
    if w == 0 || h == 0 {
        return bild.clone();
    }
    let p = papier(bild);
    erkennungsmaske_in(bild, p)
}

/// [`erkennungsmaske`] mit dem Papier `p`; die Schwelle aus der Verteilung in der
/// Profil-Spanne der Seite (wie in Task 25k, nicht in der Papierfläche).
fn erkennungsmaske_in(bild: &GrayImage, p: f64) -> GrayImage {
    let (w, h) = bild.dimensions();
    let f = seitenflaeche_px(bild, p);
    let wert: Vec<f32> = bild.as_raw().iter().map(|&v| f32::from(v)).collect();
    let licht = papierlicht(bild);
    let dunkel = (p * DUNKEL_FLAECHE) as f32;
    // Verteilung des ausgeglichenen Bilds (0 … 1,5 in Schritten von 0,001) in der Seite
    const STUFEN: usize = 1500;
    let mut hist = vec![0u32; STUFEN + 1];
    let stufe = |v: f32| ((v * 1000.0).max(0.0) as usize).min(STUFEN);
    for y in f.y0..f.y1 {
        for x in f.x0..f.x1 {
            let i = (y * w + x) as usize;
            if licht[i] > dunkel {
                hist[stufe(wert[i] / licht[i])] += 1;
            }
        }
    }
    let quantil = |hist: &[u32], q: f64| -> f64 {
        let n: u64 = hist.iter().map(|&c| u64::from(c)).sum();
        let ziel = ((n as f64 * q).ceil() as u64).max(1);
        let mut summe = 0u64;
        hist.iter()
            .position(|&c| {
                summe += u64::from(c);
                summe >= ziel
            })
            .unwrap_or(0) as f64
            / 1000.0
    };
    let m = quantil(&hist, 0.5);
    let mut abw = vec![0u32; STUFEN + 1];
    for (s, &c) in hist.iter().enumerate() {
        abw[stufe((s as f64 / 1000.0 - m).abs() as f32)] += c;
    }
    let streuung = 1.4826 * quantil(&abw, 0.5);
    let schwelle = (m - (ERKENNUNG_STREUUNG * streuung).clamp(ERKENNUNG_MIN, ERKENNUNG_MAX)) as f32;
    let roh: Vec<u8> = wert
        .iter()
        .zip(&licht)
        .map(|(&v, &l)| {
            if l > dunkel && v < schwelle * l {
                255
            } else {
                0
            }
        })
        .collect();
    GrayImage::from_raw(w, h, roh).expect("Größe stimmt")
}

/// Papierhelligkeit: Median der Bildmitte (30–70 %), auf 60 × 60 gemittelt.
pub(super) fn papier(bild: &GrayImage) -> f64 {
    let (w, h) = bild.dimensions();
    let (x0, y0) = ((f64::from(w) * 0.3) as u32, (f64::from(h) * 0.3) as u32);
    let (x1, y1) = ((f64::from(w) * 0.7) as u32, (f64::from(h) * 0.7) as u32);
    if x1 <= x0 || y1 <= y0 {
        return 255.0;
    }
    let grenze = |a: u32, b: u32, i: u32, n: u32| a + (b - a) * i / n;
    let mut werte = Vec::with_capacity(3600);
    for j in 0..60 {
        let (ya, yb) = (grenze(y0, y1, j, 60), grenze(y0, y1, j + 1, 60));
        let yb = yb.max(ya + 1).min(h);
        for i in 0..60 {
            let (xa, xb) = (grenze(x0, x1, i, 60), grenze(x0, x1, i + 1, 60));
            let xb = xb.max(xa + 1).min(w);
            werte.push(mittel(bild, xa, ya, xb, yb).round());
        }
    }
    werte.sort_by(f64::total_cmp);
    werte[werte.len() / 2]
}

/// Mittlere Helligkeit des Rechtecks `[x0, x1) × [y0, y1)`.
pub(super) fn mittel(bild: &GrayImage, x0: u32, y0: u32, x1: u32, y1: u32) -> f64 {
    let (w, roh) = (bild.width() as usize, bild.as_raw());
    let mut summe = 0u64;
    for y in y0 as usize..y1 as usize {
        summe += roh[y * w + x0 as usize..y * w + x1 as usize]
            .iter()
            .map(|&v| u64::from(v))
            .sum::<u64>();
    }
    let n = u64::from(x1 - x0) * u64::from(y1 - y0);
    if n == 0 { 0.0 } else { summe as f64 / n as f64 }
}

/// Tintenmaske ohne großflächig Dunkles (Tisch, Bundschatten), wie `_papiermaske`.
pub(super) fn papiermaske(bild: &GrayImage, max: &GrayImage, papier: f64) -> GrayImage {
    maske_aus(bild, max, |m| f64::from(m) > papier * 0.55)
}

/// Eine Zusammenhangskomponente der Maske (8 Nachbarn); Enden ausschließlich.
#[derive(Debug, Clone, Copy)]
pub(super) struct Komp {
    pub(super) n: u32,
    /// Index des ersten Pixels (Zeile für Zeile)
    pub(super) start: usize,
    pub(super) x0: u32,
    pub(super) y0: u32,
    pub(super) x1: u32,
    pub(super) y1: u32,
}

/// Zusammenhangskomponenten der Tinte im Rechteck `b`: je Pixel die Nummer (1, 2, …; 0 =
/// keine Tinte oder außerhalb) und die Komponenten (Nummer − 1).
pub(super) fn komponenten(maske: &GrayImage, b: Px) -> (Vec<u32>, Vec<Komp>) {
    let w = maske.width() as usize;
    let roh = maske.as_raw();
    let mut lab = vec![0u32; roh.len()];
    let mut eltern = Vereinigung::neu(1);
    for y in b.y0..b.y1 {
        for x in b.x0..b.x1 {
            let i = y as usize * w + x as usize;
            if roh[i] == 0 {
                continue;
            }
            let (links, oben, rechts) = (x > b.x0, y > b.y0, x + 1 < b.x1);
            let nachbarn = [
                links.then(|| i - 1),
                (links && oben).then(|| i - w - 1),
                oben.then(|| i - w),
                (rechts && oben).then(|| i - w + 1),
            ];
            let mut l = 0usize;
            for j in nachbarn.into_iter().flatten() {
                if lab[j] == 0 {
                    continue;
                }
                if l == 0 {
                    l = eltern.finde(lab[j] as usize);
                } else {
                    eltern.verbinde(l, lab[j] as usize);
                    l = eltern.finde(l);
                }
            }
            if l == 0 {
                l = eltern.dazu();
            }
            lab[i] = l as u32;
        }
    }
    let mut nummer = vec![0u32; eltern.0.len()];
    let mut komps: Vec<Komp> = Vec::new();
    for y in b.y0..b.y1 {
        for x in b.x0..b.x1 {
            let i = y as usize * w + x as usize;
            if lab[i] == 0 {
                continue;
            }
            let r = eltern.finde(lab[i] as usize);
            if nummer[r] == 0 {
                komps.push(Komp {
                    n: 0,
                    start: i,
                    x0: x,
                    y0: y,
                    x1: x + 1,
                    y1: y + 1,
                });
                nummer[r] = komps.len() as u32;
            }
            lab[i] = nummer[r];
            let k = &mut komps[nummer[r] as usize - 1];
            k.n += 1;
            k.x0 = k.x0.min(x);
            k.x1 = k.x1.max(x + 1);
            k.y1 = k.y1.max(y + 1);
        }
    }
    (lab, komps)
}

fn ganz(maske: &GrayImage) -> Px {
    Px {
        x0: 0,
        y0: 0,
        x1: maske.width(),
        y1: maske.height(),
    }
}

/// Die Maske ohne Flecken: Zusammenhangskomponenten (8 Nachbarn) mit weniger als `min_px`
/// Pixeln fallen weg, alles andere bleibt, wie es ist.
pub fn flecken_entfernen(maske: &GrayImage, min_px: u32) -> GrayImage {
    komponenten_filtern(maske, |k| k.n >= min_px)
}

/// Die Maske nur mit den Zusammenhangskomponenten (8 Nachbarn), für die `behalten` gilt.
pub(super) fn komponenten_filtern(
    maske: &GrayImage,
    behalten: impl Fn(&Komp) -> bool,
) -> GrayImage {
    let (lab, komps) = komponenten(maske, ganz(maske));
    let bleibt: Vec<bool> = komps.iter().map(behalten).collect();
    nur_komponenten(maske, &lab, &bleibt)
}

/// Die Maske nur mit den Komponenten (Nummern aus `lab`), für die `bleibt` gilt.
fn nur_komponenten(maske: &GrayImage, lab: &[u32], bleibt: &[bool]) -> GrayImage {
    let roh: Vec<u8> = maske
        .as_raw()
        .iter()
        .zip(lab)
        .map(|(&v, &l)| {
            if l > 0 && bleibt[l as usize - 1] {
                v
            } else {
                0
            }
        })
        .collect();
    GrayImage::from_raw(maske.width(), maske.height(), roh).expect("Größe stimmt")
}

/// Nur die Tinte in `f` bleibt.
fn nur_in(m: &mut GrayImage, f: Px) {
    let w = m.width();
    for (i, v) in m.iter_mut().enumerate() {
        let (x, y) = (i as u32 % w, i as u32 / w);
        if x < f.x0 || x >= f.x1 || y < f.y0 || y >= f.y1 {
            *v = 0;
        }
    }
}

/// Die Maske für die Bundsuche wie in Task 25c: [`tintenmaske`] ohne großflächig Dunkles, in
/// der Seitenfläche, ohne Flecken und lange Striche (`_bund` arbeitet in Python auf der
/// Python-gleichen Maske).
pub(super) fn bundmaske(bild: &GrayImage, papier: f64) -> GrayImage {
    let mut m = papiermaske(bild, &max15(bild), papier);
    nur_in(&mut m, seitenflaeche_px(bild, papier));
    lange_striche_entfernen(&flecken_entfernen(&m, KLEINST_PX))
}

/// Eine Blattkante ohne Teil auf Hintergrundkacheln muss mindestens so lang sein (Anteil der
/// Bildhöhe, ≈ 3 Zeilenhöhen).
const KANTE_LANG: f64 = 0.1;
/// Eine Blattkante berührt den Hintergrund: eine Hintergrundkachel liegt höchstens so viele
/// Kachelbreiten entfernt (die echte Kante kann eine halbe Kachel tief in einer Papierkachel
/// liegen, deren 90-%-Quantil noch Papier ist).
const KANTE_BERUEHRT: f64 = 0.5;

/// Die Maske für Blöcke und Zeilen und die Striche, die aus ihr gelöscht wurden.
pub(super) struct Seitenmaske {
    pub(super) maske: GrayImage,
    pub(super) striche: Vec<Strich>,
    /// Die Maske vor dem Entfernen des Fremden: mit den kurzen senkrechten Strichen auch dort,
    /// wo sie (über 10 % hoch, gerade) als „langer Zug“ fielen – für die Zellstriche.
    pub(super) mit_strichen: GrayImage,
    /// Das Rechteck der Seite (Papierfläche).
    pub(super) rechteck: Px,
    /// Das Rechteck ist der Zuschnitt der Nutzer (Ruling R86), nicht die erkannte
    /// Papierfläche: Schrift darf an seinem Rand kleben (R88, strenge Regeln für die Kante).
    pub(super) zuschnitt: bool,
}

/// Die [`Seitenmaske`]; mit `zuschnitt` ist genau dieses Rechteck die Seite (Zuschnitt der
/// Nutzer, Ruling R86), sonst die erkannte Papierfläche.
pub(super) fn seitenmaske_aus(bild: &GrayImage, papier: f64, zuschnitt: Option<Px>) -> Seitenmaske {
    let pf = match zuschnitt {
        Some(r) => Papierflaeche::im(bild, r),
        None => papierflaeche(bild, papier),
    };
    let f = pf.rechteck;
    let mut m = erkennungsmaske_in(bild, papier);
    nur_auf_papier(&mut m, &pf);
    let mut m = flecken_entfernen(&m, KLEINST_PX);
    // Linien wie in Task 25k über die Profil-Spanne (ihre Länge ist ein Anteil davon; in
    // einem kleineren Rechteck würden Schriftzüge zu „Linien“)
    let striche = striche(&m, pf.profil);
    striche_entfernen(&mut m, &striche);
    Seitenmaske {
        maske: fremdes_entfernen(&m, f, zuschnitt.is_some()),
        striche,
        mit_strichen: m,
        rechteck: f,
        zuschnitt: zuschnitt.is_some(),
    }
}

/// Nur die Tinte auf der Papierfläche bleibt (Tinte außerhalb zählt nie): im Rechteck der
/// Seite jede Komponente, die mindestens zur Hälfte auf Papierkacheln liegt – ganz, damit ein
/// Wort, das über die Grenze reicht, nicht abgeschnitten wird. Ein flacher Zug (höchstens so
/// dick wie eine Linie, mindestens dreimal so lang), der zur Hälfte in Kacheln an der Grenze
/// zum Hintergrund liegt und zudem über Hintergrundkacheln läuft (oder sie auf
/// [`KANTE_BERUEHRT`] Kachelbreiten berührt) oder länger als
/// [`KANTE_LANG`] der Bildhöhe ist, ist die Blattkante, keine Schrift (ein Gedankenstrich, ein
/// „=“ auf Papier am Rand bleibt, R71).
fn nur_auf_papier(m: &mut GrayImage, pf: &Papierflaeche) {
    nur_in(m, pf.rechteck);
    let (w, h) = m.dimensions();
    let dicke = ((f64::from(h) * LINIE_DICKE).round() as u32).max(5);
    let (lab, komps) = komponenten(m, pf.rechteck);
    let (mut drauf, mut grenze) = (vec![0u32; komps.len()], vec![0u32; komps.len()]);
    let nah = (KANTE_BERUEHRT * f64::from(pf.kachel())).round() as u32;
    let mut beruehrt = vec![false; komps.len()];
    for (i, &l) in lab.iter().enumerate() {
        if l > 0 {
            let (x, y) = (i as u32 % w, i as u32 / w);
            let k = l as usize - 1;
            drauf[k] += u32::from(pf.papier(x, y));
            grenze[k] += u32::from(pf.an_grenze(x, y));
            beruehrt[k] |= pf.hintergrund_nah(x, y, nah);
        }
    }
    let bleibt: Vec<bool> = komps
        .iter()
        .enumerate()
        .map(|(nr, k)| {
            let (kw, kh) = (k.x1 - k.x0, k.y1 - k.y0);
            let (d, g) = (drauf[nr], grenze[nr]);
            // nur, was bis an den Hintergrund reicht (über Hintergrundkacheln läuft oder sie
            // berührt) oder mehrere Zeilenhöhen lang ist – ein Gedankenstrich am Rand bleibt (R71)
            let kante = kh <= dicke
                && kw >= 3 * kh
                && 2 * g >= k.n
                && (d < k.n || beruehrt[nr] || f64::from(kw) >= KANTE_LANG * f64::from(h));
            2 * d >= k.n && !kante
        })
        .collect();
    *m = nur_komponenten(m, &lab, &bleibt);
}

/// Am Rand der Seitenfläche: so nah (Pixel) an ihrer Kante.
const AM_RAND: u32 = 2;
/// Was am Rand der Seitenfläche anliegt und höher als dieser Anteil der Bildhöhe …
const RAND_HOCH: f64 = 0.06;
/// … oder breiter als dieser Anteil der Bildbreite ist, ist keine Schrift (Finger, Tuch,
/// Blattkante, Einband).
const RAND_BREIT: f64 = 0.15;
/// Eine große Fläche mit mehr Tinte als diesem Anteil ihres Rechtecks ist keine Schrift.
const FLAECHE_DICHT: f64 = 0.35;

/// Ohne, was keine Schrift ist (Komponenten der Maske): lange gerade Züge (über 10 % der
/// Bildhöhe und 8-mal so hoch wie breit, über 40 % der Breite und 12-mal so breit wie hoch);
/// am Rand der Seitenfläche `f` anliegend und höher als 6 % bzw. breiter als 15 % (Finger,
/// Tuch, Blattkante); über 25 % hoch und schmaler als 15 % (Blattkanten, Bundfalte); über
/// 25 % hoch oder 50 % breit und am Rand anliegend oder dichter als 35 % (Einband, Fläche). Ein Absatz, dessen Zeilen über Ober- und Unterlängen
/// zusammenhängen, bleibt (er liegt nicht am Rand und ist nicht dicht); Striche, die Schrift
/// berühren, sind vorher Pixel für Pixel gelöscht ([`striche_entfernen`]). Ist `f` der
/// Zuschnitt der Nutzer (`zuschnitt`), gilt die Regel „am Rand anliegend und höher als 6 %
/// bzw. breiter als 15 %“ nur für dichte Flächen: Schrift darf am Zuschnitt kleben (Ruling
/// R88/R71, Schluss-Review B M3).
fn fremdes_entfernen(maske: &GrayImage, f: Px, zuschnitt: bool) -> GrayImage {
    let (w, h) = (f64::from(maske.width()), f64::from(maske.height()));
    komponenten_filtern(maske, |k| {
        let (kw, kh) = (f64::from(k.x1 - k.x0), f64::from(k.y1 - k.y0));
        let am_rand = k.x0 <= f.x0 + AM_RAND
            || k.y0 <= f.y0 + AM_RAND
            || k.x1 + AM_RAND >= f.x1
            || k.y1 + AM_RAND >= f.y1;
        let dicht = f64::from(k.n) > FLAECHE_DICHT * kw * kh;
        let gross = kh > 0.25 * h || kw > 0.5 * w;
        !((kh > 0.1 * h && kh > 8.0 * kw)
            || (kw > 0.4 * w && kw > 12.0 * kh)
            || (kh > 0.25 * h && kw < RAND_BREIT * w)
            || (am_rand && (!zuschnitt || dicht) && (kh > RAND_HOCH * h || kw > RAND_BREIT * w))
            || (gross && (am_rand || dicht)))
    })
}

/// Lange gerade Striche und große Flächen (Blattkante, Einband, Linien, Stoff, Finger) sind
/// keine Schrift: Komponenten über 10 % der Bildhöhe und 8-mal so hoch wie breit, über 40 %
/// der Bildbreite und 12-mal so breit wie hoch, oder überhaupt über 25 % der Höhe bzw. 50 %
/// der Breite (so groß wird kein geschriebener Zug) fallen weg.
fn lange_striche_entfernen(maske: &GrayImage) -> GrayImage {
    let (w, h) = (f64::from(maske.width()), f64::from(maske.height()));
    komponenten_filtern(maske, |k| {
        let (kw, kh) = (f64::from(k.x1 - k.x0), f64::from(k.y1 - k.y0));
        !((kh > 0.1 * h && kh > 8.0 * kw)
            || (kw > 0.4 * w && kw > 12.0 * kh)
            || kh > 0.25 * h
            || kw > 0.5 * w)
    })
}

/// Die Maske, mit der [`layout`](super::layout) arbeitet: [`erkennungsmaske`] nur in der
/// [`seitenflaeche`](super::seitenflaeche), ohne Flecken unter [`KLEINST_PX`], ohne die
/// Pixel der [`linien`](super::linien) und ohne, was keine Schrift ist (Finger, Tuch,
/// Blattkante, Einband am Rand; große dichte Flächen). Gleiche Größe wie das Foto.
pub fn seitenmaske(bild: &GrayImage) -> GrayImage {
    if bild.width() == 0 || bild.height() == 0 {
        return bild.clone();
    }
    seitenmaske_aus(bild, papier(bild), None).maske
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn max_fenster_wie_naiv() {
        let mut z = 7u32;
        let src: Vec<u8> = (0..53)
            .map(|_| {
                z = z.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                (z >> 16) as u8
            })
            .collect();
        for n in [1, 2, 7, 15, 16, 53] {
            let mut aus = Vec::new();
            max_fenster(&src[..n], 7, &mut aus);
            let naiv: Vec<u8> = (0..n as i64)
                .map(|x| {
                    (x - 7..=x + 7)
                        .map(|j| src[j.clamp(0, n as i64 - 1) as usize])
                        .max()
                        .unwrap()
                })
                .collect();
            assert_eq!(aus, naiv, "n = {n}");
        }
    }
}
