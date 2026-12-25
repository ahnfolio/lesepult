//! Die Seite im Foto ohne Hintergrund ([`seitenflaeche`]).

use image::GrayImage;

use super::maske::papier;
use super::{Px, glaetten};

/// Hintergrund am Rand: dunkler als dieser Anteil des Papiers …
const RAND_DUNKEL: f64 = 0.6;
/// … oder heller als dieser …
const RAND_HELL: f64 = 1.15;
/// … oder (fremde Struktur: Tuch, Holz, Blattkanten) dunkler als dieser Anteil …
const RAND_FREMD: f64 = 0.9;
/// … und zugleich unruhiger: Streuung (MAD) über so viel mal der Streuung in der Mitte.
const RAND_STREUUNG: f64 = 2.0;
/// Zum abgeschnittenen Rand noch so viele Pixel (Saum der Tintenmaske, Max-Filter-Radius + 1).
const RAND_SAUM: u32 = 8;

// ---------- Seitenfläche ----------

/// Spanne der Seite in einem Profil: von beiden Enden her fallen Stellen weg, die nicht
/// `papier` sind, am abgeschnittenen Ende noch [`RAND_SAUM`] Pixel. Ohne Papier: alles.
fn seiten_spanne(papier: &[bool]) -> (u32, u32) {
    let n = papier.len() as u32;
    let Some(a) = papier.iter().position(|&p| p) else {
        return (0, n);
    };
    let b = papier.iter().rposition(|&p| p).unwrap_or(a) as u32 + 1;
    let a = a as u32;
    let a = if a > 0 { a + RAND_SAUM } else { a };
    let b = if b < n {
        b.saturating_sub(RAND_SAUM)
    } else {
        b
    };
    if a < b { (a, b) } else { (0, n) }
}

/// Mittel und Streuung (MAD) aus einem Histogramm.
fn mittel_streuung(hist: &[u32; 256]) -> (f64, f64) {
    let n: u64 = hist.iter().map(|&c| u64::from(c)).sum();
    if n == 0 {
        return (0.0, 0.0);
    }
    let summe: u64 = hist
        .iter()
        .enumerate()
        .map(|(v, &c)| v as u64 * u64::from(c))
        .sum();
    let median = |h: &[u32]| -> usize {
        let mut s = 0u64;
        h.iter()
            .position(|&c| {
                s += u64::from(c);
                2 * s >= n
            })
            .unwrap_or(0)
    };
    let m = median(hist);
    let mut abw = [0u32; 256];
    for (v, &c) in hist.iter().enumerate() {
        abw[v.abs_diff(m)] += c;
    }
    (summe as f64 / n as f64, median(&abw) as f64)
}

/// Papier oder nicht, je Stelle eines Profils aus Histogrammen: geglättete Helligkeit
/// zwischen [`RAND_DUNKEL`] und [`RAND_HELL`] × Papier und nicht zugleich unter
/// [`RAND_FREMD`] × Papier und unruhiger als [`RAND_STREUUNG`] × die Streuung der mittleren
/// 40 % des Profils.
fn papier_profil(hist: &[[u32; 256]], papier: f64) -> Vec<bool> {
    let (mittel, streuung): (Vec<f64>, Vec<f64>) = hist.iter().map(mittel_streuung).unzip();
    let (mittel, streuung) = (glaetten(&mittel, 7), glaetten(&streuung, 7));
    let n = streuung.len();
    let mut mitte: Vec<f64> =
        streuung[n * 3 / 10..(n * 7 / 10).max(n * 3 / 10 + 1).min(n)].to_vec();
    mitte.sort_by(f64::total_cmp);
    let ruhig = mitte.get(mitte.len() / 2).copied().unwrap_or(0.0).max(1.0);
    mittel
        .iter()
        .zip(&streuung)
        .map(|(&b, &s)| {
            b >= papier * RAND_DUNKEL
                && b <= papier * RAND_HELL
                && !(b < papier * RAND_FREMD && s > RAND_STREUUNG * ruhig)
        })
        .collect()
}

/// Spanne der Seite aus Spalten- und Zeilenprofilen (Task 25c/25k; für den Bund weiter allein).
pub(super) fn seitenflaeche_px(bild: &GrayImage, papier: f64) -> Px {
    let (w, h) = bild.dimensions();
    let (wu, hu) = (w as usize, h as usize);
    let roh = bild.as_raw();
    // Spalten: über die mittleren 70 % der Höhe
    let (za, zb) = (
        (f64::from(h) * 0.15) as usize,
        ((f64::from(h) * 0.85) as usize).max(1).min(hu),
    );
    let mut spalten = vec![[0u32; 256]; wu];
    for y in za..zb {
        for (s, &v) in spalten.iter_mut().zip(&roh[y * wu..(y + 1) * wu]) {
            s[v as usize] += 1;
        }
    }
    let (x0, x1) = seiten_spanne(&papier_profil(&spalten, papier));
    // Zeilen: über die Seite zwischen x0 und x1
    let zeilen: Vec<[u32; 256]> = (0..hu)
        .map(|y| {
            let mut s = [0u32; 256];
            for &v in &roh[y * wu + x0 as usize..y * wu + x1 as usize] {
                s[v as usize] += 1;
            }
            s
        })
        .collect();
    let (y0, y1) = seiten_spanne(&papier_profil(&zeilen, papier));
    Px { x0, y0, x1, y1 }
}

// ---------- Papierfläche (Task 25l) ----------

/// Kachelgröße der Papierfläche: dieser Bruchteil der längeren Bildseite (mindestens 6 px).
const PAPIER_KACHEL: f64 = 1.0 / 150.0;
/// Je Kachel das Papierlicht: dieses Quantil der Helligkeit (Tinte fällt heraus) …
const PAPIER_QUANTIL: f64 = 0.9;
/// … und die Unruhe: Abstand zu diesem Quantil (Gewebe, Maserung; Schrift auch).
const UNRUHE_QUANTIL: f64 = 0.5;
/// Keime: Kacheln der Bildmitte (30–70 %) mit Papierlicht so nah am Papier.
const KEIM_NAEHE: f64 = 0.1;
/// Wachsen: von Kachel zu Nachbar wird das Papierlicht um höchstens diesen Anteil des Papiers
/// dunkler (Randabschattung und Bundschatten verlaufen sanft, Unterlage setzt ab) …
const STUFE: f64 = 0.13;
/// … und um höchstens diesen heller (ein Daumen auf dem Papier ist oft heller als es).
const STUFE_HELL: f64 = 0.1;
/// Eine nicht erreichte helle Fläche, die an mindestens diesem Anteil einer Fotoseite
/// anliegt, ist Papier in anderem Licht (kein Finger: der setzt schmal am Rand an).
const SEITE_ANLIEGEN: f64 = 0.5;
/// Tinte in einer Kachel: ihr 5-%-Quantil …
const TINTE_QUANTIL: f64 = 0.05;
/// … liegt mindestens so weit (Anteil des Papiers) unter ihrem Papierlicht.
const TINTE_TIEFE: f64 = 0.15;
/// Eine helle Fläche abseits des Fotorands mit mindestens so vielen Kacheln mit Tinte trägt
/// Schrift (Papier).
const HELL_SCHRIFT: usize = 4;
/// Unruhig (Gewebe): Unruhe über diesem Anteil des Papiers bei Papierlicht unter …
const UNRUHIG: f64 = 0.09;
/// … diesem Anteil (eine Kachel mit Schrift auf hellem Papier ist nicht „unruhig“).
const UNRUHIG_DUNKEL: f64 = 0.9;
/// Schrift in nicht erreichten Kacheln: zwischen Papier darüber und darunter (oder links und
/// rechts) mit höchstens so vielen Kacheln Abstand ist es Papier.
const ZWISCHEN: usize = 8;
/// … wenn sie Schrift trägt (unruhig oder dunkler als [`RAND_DUNKEL`]) oder ihr Licht um
/// höchstens diesen Anteil vom Papier daneben abweicht.
const ZWISCHEN_STUFE: f64 = 0.2;

// ---------- Stufen an der Blattkante (Task 25m) ----------

/// Die Blattkante wird nur in diesem äußeren Anteil jeder Fotoseite gesucht.
const KANTE_BAND: f64 = 0.25;
/// Das Profil quer zur Kante: Median über die mittlere Hälfte der anderen Richtung.
const KANTE_MITTE: (f64, f64) = (0.25, 0.75);
/// Fenster (Kacheln) beiderseits der Stufe: erst scharf, dann für unscharfe Kanten breiter.
const KANTE_FENSTER: [usize; 2] = [2, 4];
/// Eine Stufe zur dunkleren Unterlage (Tuch, Holz): innen um mindestens so viel (Anteil des
/// Papiers) heller als außen …
const KANTE_STUFE: f64 = 0.05;
/// … und außen bis zum Fotorand im Mittel höchstens so hell.
const KANTE_AUSSEN: f64 = 0.92;
/// … und außen höchstens dieser Anteil der Stellen so hell wie Papier (über
/// [`KANTE_DURCHWEG`], bei hellem Grund unter [`KANTE_DURCHWEG_HELL`]): kein Papier zwischen
/// Kante und Fotorand (ein dunkles Band in der Seite, etwa ein Balken, ist keine Kante; ein
/// heller Streifen Buchschnitt außen schon).
const KANTE_PAPIER_AUSSEN: f64 = 0.25;
const KANTE_DURCHWEG: f64 = 0.95;
const KANTE_DURCHWEG_HELL: f64 = 1.05;
/// Eine Stufe zu hellerem Grund (überbelichtet): außen um so viel heller …
const KANTE_STUFE_HELL: f64 = 0.08;
/// … und außen im Mittel mindestens so hell wie [`RAND_HELL`] × Papier.
const KANTE_AUSSEN_HELL: f64 = RAND_HELL;

/// Median einer Liste (leer: 1).
fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(1.0)
}

/// Stelle der Blattkante in einem Profil, das am Fotorand beginnt (`prof[0]`): die erste
/// Kachel der Seite, oder 0 (keine Kante). Im äußeren [`KANTE_BAND`] die größte Stufe zwischen
/// den Mitteln zweier Fenster ([`KANTE_FENSTER`], erst 2, dann 4 Kacheln): ins Papier um
/// mindestens [`KANTE_STUFE`] heller bei Unterlage bis [`KANTE_AUSSEN`] außen, oder um
/// [`KANTE_STUFE_HELL`] dunkler bei hellem Grund ab [`KANTE_AUSSEN_HELL`]; die weiter innen.
fn kante(prof: &[f64]) -> usize {
    let grenze = (prof.len() as f64 * KANTE_BAND) as usize;
    let mittel = |a: usize, b: usize| prof[a..b].iter().sum::<f64>() / (b - a).max(1) as f64;
    let suche = |hell: bool| -> usize {
        for f in KANTE_FENSTER {
            let beste = (f..grenze.min(prof.len().saturating_sub(f)))
                .map(|j| {
                    let s = mittel(j, j + f) - mittel(j - f, j);
                    (j, if hell { -s } else { s })
                })
                .max_by(|p, q| p.1.total_cmp(&q.1));
            if let Some((j, s)) = beste {
                let aussen = mittel(0, j);
                let anteil = |f: &dyn Fn(f64) -> bool| {
                    prof[..j].iter().filter(|&&v| f(v)).count() as f64 / j.max(1) as f64
                };
                let passt = if hell {
                    s >= KANTE_STUFE_HELL
                        && aussen >= KANTE_AUSSEN_HELL
                        && anteil(&|v| v < KANTE_DURCHWEG_HELL) <= KANTE_PAPIER_AUSSEN
                } else {
                    s >= KANTE_STUFE
                        && aussen <= KANTE_AUSSEN
                        && anteil(&|v| v > KANTE_DURCHWEG) <= KANTE_PAPIER_AUSSEN
                };
                if passt {
                    return j;
                }
            }
        }
        0
    };
    suche(false).max(suche(true))
}

/// Rechteck der Seite aus den Stufen an der Blattkante (Pixel): je Fotoseite [`kante`] im
/// Profil des Papierlichts `licht` (je Kachel, Raster `gx` × `gy`, Kanten `k`) im Verhältnis
/// zum Papier `p`. Wo das Papier ohne Stufe in die Unterlage übergeht, findet die Flutung der
/// Papierfläche die Kante nicht (helles Holz, grünes Tuch: im Grauwert 0,75–0,88 des
/// Papiers); als Stufe über zwei bis vier Kacheln ist sie deutlich.
fn stufen_rechteck(licht: &[f64], raster: (usize, usize), k: u32, p: f64, w: u32, h: u32) -> Px {
    let (gx, gy) = raster;
    let mitte = |n: usize| {
        let (a, b) = (
            (n as f64 * KANTE_MITTE.0) as usize,
            (n as f64 * KANTE_MITTE.1) as usize,
        );
        (a, b.max(a + 1).min(n))
    };
    let (ia, ib) = mitte(gx);
    let (ja, jb) = mitte(gy);
    let zeilen: Vec<f64> = (0..gy)
        .map(|j| median((ia..ib).map(|i| licht[j * gx + i] / p).collect()))
        .collect();
    let spalten: Vec<f64> = (0..gx)
        .map(|i| median((ja..jb).map(|j| licht[j * gx + i] / p).collect()))
        .collect();
    let rueck = |v: &[f64]| v.iter().rev().copied().collect::<Vec<f64>>();
    let px = |t: usize, n: u32| (t as u32 * k).min(n);
    Px {
        x0: px(kante(&spalten), w),
        y0: px(kante(&zeilen), h),
        x1: w.saturating_sub(px(kante(&rueck(&spalten)), w)),
        y1: h.saturating_sub(px(kante(&rueck(&zeilen)), h)),
    }
}

/// Die Papierfläche: Kacheln, die zur Seite gehören (zusammenhängend, hell und gleichmäßig
/// um die Bildmitte), und ihr Rechteck.
pub(super) struct Papierflaeche {
    /// Rechteck der Seite (Pixel): Profil-Spanne geschnitten mit den Papierkacheln.
    pub(super) rechteck: Px,
    /// Die Profil-Spanne allein ([`seitenflaeche_px`]): Maß für die Länge der Linien.
    pub(super) profil: Px,
    k: u32,
    gx: usize,
    gy: usize,
    /// je Kachel: Papier?
    zellen: Vec<bool>,
}

impl Papierflaeche {
    /// Genau das Rechteck `r` ist Seite (ein Zuschnitt der Nutzer, Ruling R86).
    pub(super) fn im(bild: &GrayImage, r: Px) -> Papierflaeche {
        let (w, h) = bild.dimensions();
        let k = ((f64::from(w.max(h)) * PAPIER_KACHEL).round() as u32).max(6);
        let (gx, gy) = (w.div_ceil(k) as usize, h.div_ceil(k) as usize);
        Papierflaeche {
            rechteck: r,
            profil: r,
            k,
            gx,
            gy,
            zellen: vec![true; gx * gy],
        }
    }

    /// Gehört das Pixel zur Seite (Papierkachel im Rechteck)?
    pub(super) fn papier(&self, x: u32, y: u32) -> bool {
        let r = self.rechteck;
        let (i, j) = ((x / self.k) as usize, (y / self.k) as usize);
        x >= r.x0
            && x < r.x1
            && y >= r.y0
            && y < r.y1
            && self.zellen[j.min(self.gy - 1) * self.gx + i.min(self.gx - 1)]
    }

    /// Kantenlänge einer Kachel (Pixel).
    pub(super) fn kachel(&self) -> u32 {
        self.k
    }

    /// Liegt innerhalb von `r` Pixeln (waagerecht oder senkrecht) eine Hintergrundkachel (der
    /// Fotorand zählt nicht)?
    pub(super) fn hintergrund_nah(&self, x: u32, y: u32, r: u32) -> bool {
        let (w, h) = (self.gx as u32 * self.k, self.gy as u32 * self.k);
        let kachel = |x: u32, y: u32| {
            !self.zellen[((y / self.k) as usize).min(self.gy - 1) * self.gx
                + ((x / self.k) as usize).min(self.gx - 1)]
        };
        [
            (x.saturating_sub(r), y),
            ((x + r).min(w - 1), y),
            (x, y.saturating_sub(r)),
            (x, (y + r).min(h - 1)),
        ]
        .into_iter()
        .any(|(a, b)| kachel(a, b))
    }

    /// Liegt das Pixel in einer Kachel an der Grenze zum Hintergrund (eine der 8 Nachbar-
    /// kacheln ist kein Papier; der Fotorand zählt nicht)?
    pub(super) fn an_grenze(&self, x: u32, y: u32) -> bool {
        let (i, j) = (
            ((x / self.k) as usize).min(self.gx - 1),
            ((y / self.k) as usize).min(self.gy - 1),
        );
        (j.saturating_sub(1)..(j + 2).min(self.gy)).any(|jj| {
            (i.saturating_sub(1)..(i + 2).min(self.gx)).any(|ii| !self.zellen[jj * self.gx + ii])
        })
    }
}

/// Nicht erreichte Flächen (4 Nachbarn), die den Fotorand nicht berühren, kommen zur Seite.
fn eingeschlossene(drin: &mut [bool], gx: usize, gy: usize) {
    let mut aussen = vec![false; gx * gy];
    let mut stapel: Vec<usize> = (0..gx * gy)
        .filter(|&z| {
            let (i, j) = (z % gx, z / gx);
            !drin[z] && (i == 0 || j == 0 || i + 1 == gx || j + 1 == gy)
        })
        .collect();
    for &z in &stapel {
        aussen[z] = true;
    }
    while let Some(z) = stapel.pop() {
        for n in nachbarn4(z, gx, gy).into_iter().flatten() {
            if !drin[n] && !aussen[n] {
                aussen[n] = true;
                stapel.push(n);
            }
        }
    }
    for (d, a) in drin.iter_mut().zip(aussen) {
        *d = *d || !a;
    }
}

/// Nicht erreichte helle Flächen (4 Nachbarn, Kacheln über [`RAND_DUNKEL`] × Papier) neben
/// der Seite, die im Mittel mindestens so hell sind wie das Papier der Bildmitte, kommen zur Seite, wenn sie an mindestens
/// [`SEITE_ANLIEGEN`] einer Fotoseite anliegen (anders beleuchtetes Papier) oder abseits des
/// Fotorands Schrift tragen (mindestens [`HELL_SCHRIFT`] Kacheln mit Tinte: aufgebogene, hell
/// glänzende Ecken und Risse). Ein Daumen setzt schmal am Fotorand an; Unterlage ist dunkler.
fn helle_flaechen(
    drin: &mut [bool],
    licht: &[f64],
    schrift: &[bool],
    p: f64,
    gx: usize,
    gy: usize,
) {
    let mut gesehen: Vec<bool> = drin
        .iter()
        .zip(licht)
        .map(|(&d, &l)| d || l < RAND_DUNKEL * p)
        .collect();
    for start in 0..gx * gy {
        if gesehen[start] {
            continue;
        }
        gesehen[start] = true;
        let mut flaeche = vec![start];
        let mut k = 0;
        // Licht der Fläche, Zahl der Papierkacheln daneben, Kacheln an den vier Seiten
        let (mut innen, mut na) = (0.0, 0usize);
        let mut seiten = [0usize; 4];
        while k < flaeche.len() {
            let z = flaeche[k];
            k += 1;
            let (i, j) = (z % gx, z / gx);
            innen += licht[z];
            for (s, an) in [i == 0, i + 1 == gx, j == 0, j + 1 == gy]
                .into_iter()
                .enumerate()
            {
                seiten[s] += usize::from(an);
            }
            for n in nachbarn4(z, gx, gy).into_iter().flatten() {
                if drin[n] {
                    na += 1;
                } else if !gesehen[n] {
                    gesehen[n] = true;
                    flaeche.push(n);
                }
            }
        }
        let lang = [gy, gy, gx, gx];
        let anliegend = seiten
            .iter()
            .zip(lang)
            .any(|(&s, l)| s as f64 >= SEITE_ANLIEGEN * l as f64);
        // Schrift zählt nur abseits des Fotorands (aufgebogene Ecke, Riss); am Rand setzt ein
        // Daumen an, sein Nagel ist keine Schrift
        let am_fotorand = seiten.iter().any(|&s| s > 0);
        let mit_schrift =
            !am_fotorand && flaeche.iter().filter(|&&z| schrift[z]).count() >= HELL_SCHRIFT;
        if na > 0 && (anliegend || mit_schrift) && innen / flaeche.len() as f64 >= p {
            for z in flaeche {
                drin[z] = true;
            }
        }
    }
}

/// Die vier Nachbarn der Kachel `z` im Raster `gx` × `gy`.
fn nachbarn4(z: usize, gx: usize, gy: usize) -> [Option<usize>; 4] {
    let (i, j) = (z % gx, z / gx);
    [
        (i > 0).then(|| z - 1),
        (i + 1 < gx).then(|| z + 1),
        (j > 0).then(|| z - gx),
        (j + 1 < gy).then(|| z + gx),
    ]
}

/// Quantil `q` aus einem Histogramm mit `n` Werten.
fn quantil(hist: &[u32; 256], n: u32, q: f64) -> f64 {
    let ziel = ((f64::from(n) * q).ceil() as u32).max(1);
    let mut s = 0;
    hist.iter()
        .position(|&c| {
            s += c;
            s >= ziel
        })
        .unwrap_or(255) as f64
}

/// Die Papierfläche (Task 25l): Papier als zusammenhängende helle, gleichmäßige Fläche um die
/// Bildmitte statt nur abgeschnittener Randbänder.
///
/// 1. Kacheln von 1/150 der längeren Bildseite; je Kachel das Papierlicht (90-%-Quantil,
///    Schrift fällt heraus) und die Unruhe (90- minus 50-%-Quantil).
/// 2. Keime: Kacheln der Bildmitte mit Papierlicht ±10 % vom Papier (Median der Mitte).
/// 3. Wachsen zu den vier Nachbarn, solange das Papierlicht über 0,6 × Papier liegt, von
///    Kachel zu Kachel um höchstens 13 % dunkler und 10 % heller wird (Randabschattung,
///    Bundschatten, Lichtverlauf sind sanft; Holz, Tuch, Finger setzen ab) und die Kachel
///    nicht unruhig und dunkel ist (Gewebe: Unruhe > 0,09 bei Papierlicht < 0,9). Zu helles
///    schneidet die Profil-Spanne ab (über 1,15 × im Mittel), nicht das Wachsen: Licht, das
///    zum Rand hin heller wird, bleibt Papier.
/// 4. Nicht erreichte Flächen, die den Fotorand nicht berühren, sind Papier (Schrift mitten
///    auf der Seite).
/// 5. Nicht erreichte Kacheln mit Papier darüber und darunter (oder links und rechts) im
///    Abstand von höchstens 8 Kacheln sind Papier, wenn sie Schrift tragen (unruhig oder ganz
///    dunkel wie ein dicker Strich) oder ihr Licht höchstens 20 % von dem des Papiers daneben
///    abweicht (so bleibt auch Schrift an der Fotokante; ein Finger nicht).
/// 6. Helle Flächen daneben ([`helle_flaechen`]): an der Hälfte einer Fotoseite anliegend
///    (anders beleuchtetes Papier) oder abseits des Fotorands mit Schrift (aufgebogene, glänzende
///    Ecke) sind Papier; ein Daumen, der schmal am Fotorand ansetzt, nicht.
/// 7. Rechteck = Profil-Spanne ([`seitenflaeche_px`]) geschnitten mit dem Rechteck der
///    Papierkacheln und dem Rechteck aus den Stufen an der Blattkante ([`stufen_rechteck`],
///    Task 25m: helles Holz und grünes Tuch gehen ohne Stufe von Kachel zu Kachel in die Seite
///    über, als Stufe über 2–4 Kacheln aber deutlich). Ohne Keim (kein Papier in der Mitte):
///    nur die Profil-Spanne.
///
/// Unterlage, die auch ohne Stufe an die Blattkante anschließt, bleibt Seite: lieber zu viel
/// Seite als abgeschnittene Schrift.
pub(super) fn papierflaeche(bild: &GrayImage, papier: f64) -> Papierflaeche {
    let (w, h) = bild.dimensions();
    let profil = seitenflaeche_px(bild, papier);
    let k = ((f64::from(w.max(h)) * PAPIER_KACHEL).round() as u32).max(6);
    let (gx, gy) = (w.div_ceil(k) as usize, h.div_ceil(k) as usize);
    let roh = bild.as_raw();
    let mut licht = vec![0f64; gx * gy];
    let mut unruhe = vec![0f64; gx * gy];
    let mut tiefe = vec![0f64; gx * gy];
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
            let n = (x1 - x0) * (y1 - y0);
            let hell = quantil(&hist, n, PAPIER_QUANTIL);
            licht[j * gx + i] = hell;
            unruhe[j * gx + i] = hell - quantil(&hist, n, UNRUHE_QUANTIL);
            tiefe[j * gx + i] = hell - quantil(&hist, n, TINTE_QUANTIL);
        }
    }
    let alles = |zellen: Vec<bool>| Papierflaeche {
        rechteck: profil,
        profil,
        k,
        gx,
        gy,
        zellen,
    };
    // Papier in Kachel-Licht: Median der Kacheln der Mitte
    let mitte = |i: usize, n: usize| i * 10 >= n * 3 && i * 10 < n * 7;
    let mut m: Vec<f64> = (0..gy)
        .filter(|&j| mitte(j, gy))
        .flat_map(|j| (0..gx).filter(|&i| mitte(i, gx)).map(move |i| j * gx + i))
        .map(|i| licht[i])
        .collect();
    if m.is_empty() {
        return alles(vec![true; gx * gy]);
    }
    m.sort_by(f64::total_cmp);
    let p = m[m.len() / 2].max(1.0);
    let geht = |i: usize| {
        let v = licht[i];
        v >= RAND_DUNKEL * p && !(unruhe[i] > UNRUHIG * p && v < UNRUHIG_DUNKEL * p)
    };
    let mut drin = vec![false; gx * gy];
    let mut stapel: Vec<usize> = Vec::new();
    for j in (0..gy).filter(|&j| mitte(j, gy)) {
        for i in (0..gx).filter(|&i| mitte(i, gx)) {
            let z = j * gx + i;
            if geht(z) && (licht[z] - p).abs() <= KEIM_NAEHE * p {
                drin[z] = true;
                stapel.push(z);
            }
        }
    }
    if stapel.is_empty() {
        return alles(vec![true; gx * gy]);
    }
    while let Some(z) = stapel.pop() {
        for n in nachbarn4(z, gx, gy).into_iter().flatten() {
            let d = licht[n] - licht[z];
            if !drin[n] && geht(n) && d <= STUFE_HELL * p && -d <= STUFE * p {
                drin[n] = true;
                stapel.push(n);
            }
        }
    }
    // 4. eingeschlossen (Schrift mitten auf der Seite), dann zwischen Papier (senkrecht oder
    //    waagerecht), wenn die Kachel Schrift trägt oder im Licht zum Papier daneben passt
    //    (ein Finger zwischen Papier bleibt draußen)
    let schrift: Vec<bool> = tiefe.iter().map(|&t| t > TINTE_TIEFE * p).collect();
    eingeschlossene(&mut drin, gx, gy);
    let erreicht = drin.clone();
    let passt = |z: usize, n: usize| {
        unruhe[z] > UNRUHIG * p
            || licht[z] < RAND_DUNKEL * p
            || (licht[z] - licht[n]).abs() <= ZWISCHEN_STUFE * p
    };
    let zwischen = |z: usize| {
        let (i, j) = (z % gx, z / gx);
        let erste = |schritte: &mut dyn Iterator<Item = usize>| {
            schritte.take(ZWISCHEN).find(|&n| erreicht[n])
        };
        let oben = erste(&mut (1..=j).map(|d| z - d * gx));
        let unten = erste(&mut (1..gy - j).map(|d| z + d * gx));
        let links = erste(&mut (1..=i).map(|d| z - d));
        let rechts = erste(&mut (1..gx - i).map(|d| z + d));
        let beide = |a: Option<usize>, b: Option<usize>| match (a, b) {
            (Some(a), Some(b)) => passt(z, a) || passt(z, b),
            _ => false,
        };
        beide(oben, unten) || beide(links, rechts)
    };
    for (z, d) in drin.iter_mut().enumerate() {
        *d = *d || zwischen(z);
    }
    helle_flaechen(&mut drin, &licht, &schrift, p, gx, gy);
    // Rechteck der Papierkacheln, geschnitten mit der Profil-Spanne
    let (mut a, mut b) = ((gx, gy), (0usize, 0usize));
    for j in 0..gy {
        for i in 0..gx {
            if drin[j * gx + i] {
                a = (a.0.min(i), a.1.min(j));
                b = (b.0.max(i + 1), b.1.max(j + 1));
            }
        }
    }
    let px = |t: usize, n: u32| (t as u32 * k).min(n);
    let s = stufen_rechteck(&licht, (gx, gy), k, p, w, h);
    let r = Px {
        x0: profil.x0.max(px(a.0, w)).max(s.x0),
        y0: profil.y0.max(px(a.1, h)).max(s.y0),
        x1: profil.x1.min(px(b.0, w)).min(s.x1),
        y1: profil.y1.min(px(b.1, h)).min(s.y1),
    };
    if r.leer() {
        return alles(vec![true; gx * gy]);
    }
    Papierflaeche {
        rechteck: r,
        profil,
        k,
        gx,
        gy,
        zellen: drin,
    }
}

/// Die Seite im Foto ohne Hintergrund (Tisch, Einband, Blattkanten, Tuch, Holz, Finger):
/// das Rechteck der Papierfläche (Task 25l: zusammenhängende helle, gleichmäßige Fläche um die
/// Bildmitte; Tinte außerhalb von ihr zählt in der [`seitenmaske`](super::seitenmaske) nie),
/// geschnitten mit der Spanne aus den Profilen (Task 25c/25k): Von außen her fallen Spalten (bzw. Zeilen) weg, deren geglättete mittlere Helligkeit unter 0,6 ×
/// Papier oder über 1,15 × Papier liegt (Papier = Median der Bildmitte; Spalten über die
/// mittleren 70 % der Höhe, Zeilen über die verbliebene Breite) – oder die eine fremde
/// Struktur haben: dunkler als 0,9 × Papier und zugleich mehr als doppelt so unruhig (MAD der
/// Helligkeit, geglättet) wie die Spalten bzw. Zeilen der Mitte, die durch die Schrift
/// laufen. An jeder abgeschnittenen Kante noch 8 px (dort zeichnet die Tintenmaske den Rand
/// nach). `[x0, y0, x1, y1]` in Bruchteilen des ganzen Fotos; ohne Hintergrund am Rand
/// `[0, 0, 1, 1]`.
///
/// Nicht 0,85 × Papier (R62): Am Seitenrand liegt echtes Papier durch Randabschattung der
/// Fotos oft bei 0,78–0,88 der Bildmitte (Leumundsbuch); bei 0,85 fiele dort Schrift weg.
pub fn seitenflaeche(bild: &GrayImage) -> [f64; 4] {
    if bild.width() == 0 || bild.height() == 0 {
        return [0.0, 0.0, 1.0, 1.0];
    }
    papierflaeche(bild, papier(bild)).rechteck.bruchteile(bild)
}
