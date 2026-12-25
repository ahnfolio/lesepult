//! Zeilen im Block: Nachbau von `zeilenlage._profil_zeilen` ([`zeilen_im_block`]).

use image::GrayImage;

use super::maske::KLEINST_PX;
use super::{LageVorschlag, Px, glaetten, r4, tinte, zeile_px};

/// Zeilenabstand (Bruchteil der Höhe), mit dem die Gipfelsuche beginnt.
const ABSTAND_START: f64 = 0.025;

/// Die Schwelle der Gipfel (1,3 × 60-%-Quantil wie `_gipfel`) höchstens so viel mal das
/// Maximum des Streifens: In dichten Listen ist fast jede Zeile des Profils voll, das
/// Quantil liegt dann so hoch wie die Gipfel selbst.
const GIPFEL_HOECHSTENS: f64 = 0.5;
/// Zwei Zeilen, näher als so viele Zeilenabstände, sind eine (gestaffelte Gipfel).
const ZUSAMMEN: f64 = 0.5;
/// Lücken suchen: zwischen zwei Zeilen, die mindestens so viele örtliche Zeilenabstände
/// auseinander liegen, …
const LUECKE: f64 = 1.6;
/// … zählt ein Gipfel eines Streifens, der so viele örtliche Abstände von beiden entfernt
/// liegt, …
const LUECKE_RAND: f64 = 0.75;
/// … mindestens so hoch ist wie dieser Anteil des höchsten Gipfels seines Streifens (kurze
/// oder blasse Zeile) …
const LUECKE_HOEHE: f64 = 0.25;
/// … und sich deutlich abhebt: um mindestens diesen Anteil seiner Höhe über dem höheren der
/// beiden Täler (je ein Zeilenabstand links und rechts) – Unterlängen und Punkte über einer
/// Zeile tun das nicht.
const LUECKE_DEUTLICH: f64 = 0.5;

/// Gipfel eines Profils: geglättet, lokale Maxima über der Schwelle mit Mindestabstand,
/// wie `zeilenlage._gipfel`, aber mit der Schwelle höchstens [`GIPFEL_HOECHSTENS`] × Maximum
/// (mit `locker`: [`LUECKE_HOEHE`] × Maximum). Ergebnis: (Stelle, Höhe im Verhältnis zum
/// Maximum, Abhebung über dem höheren Tal je einen Abstand links und rechts im Verhältnis zur
/// eigenen Höhe).
fn gipfel(prof: &[f64], abstand_px: f64, locker: bool) -> Vec<(usize, f64, f64)> {
    let n = prof.len();
    if n < 3 {
        return Vec::new();
    }
    let glatt = glaetten(prof, ((abstand_px * 0.18) as usize).max(2));
    let mut sortiert = glatt.clone();
    sortiert.sort_by(f64::total_cmp);
    let hoechst = sortiert[n - 1];
    let schwelle = if locker {
        hoechst * LUECKE_HOEHE
    } else {
        (sortiert[n * 6 / 10] * 1.3).min(hoechst * GIPFEL_HOECHSTENS)
    }
    .max(3.0);
    let mut kand: Vec<usize> = (1..n - 1)
        .filter(|&i| glatt[i] >= schwelle && glatt[i] >= glatt[i - 1] && glatt[i] >= glatt[i + 1])
        .collect();
    kand.sort_by(|&a, &b| glatt[b].total_cmp(&glatt[a]));
    let mut gew: Vec<usize> = Vec::new();
    for i in kand {
        if gew
            .iter()
            .all(|&g| (i as f64 - g as f64).abs() >= abstand_px * 0.55)
        {
            gew.push(i);
        }
    }
    gew.sort_unstable();
    let r = abstand_px.round() as usize;
    gew.into_iter()
        .map(|i| {
            let tal = |a: usize, b: usize| glatt[a..b].iter().copied().fold(f64::MAX, f64::min);
            let (links, rechts) = (tal(i.saturating_sub(r), i + 1), tal(i, (i + r + 1).min(n)));
            (i, glatt[i] / hoechst, 1.0 - links.max(rechts) / glatt[i])
        })
        .collect()
}

/// Ein Gipfel: Höhe (Bruchteil des Bilds), Streifen, Höhe im Verhältnis zum Streifen,
/// Abhebung (siehe [`gipfel`]).
type Punkt = (f64, usize, f64, f64);

fn mitte(hau: &[Punkt]) -> f64 {
    let mut v: Vec<f64> = hau.iter().map(|q| q.0).collect();
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

/// Zeilen aus den Gipfeln aller Streifen: Haufen (Fenster 0,4 × Abstand, je Streifen ein
/// Gipfel) mit mindestens 2 Streifen sind Zeilen (Median); Haufen, deren Mitten näher als
/// [`ZUSAMMEN`] × Abstand liegen, sind eine (keine leere Scheinzeile).
fn zeilen_aus_gipfeln(mut punkte: Vec<Punkt>, abstand: f64) -> Vec<f64> {
    punkte.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut haufen: Vec<Vec<Punkt>> = Vec::new();
    for p in punkte {
        match haufen.last_mut() {
            Some(hau) if p.0 - hau[0].0 < abstand * 0.4 && hau.iter().all(|q| q.1 != p.1) => {
                hau.push(p);
            }
            _ => haufen.push(vec![p]),
        }
    }
    let mut zeilen: Vec<Vec<Punkt>> = Vec::new();
    for hau in haufen.into_iter().filter(|hau| hau.len() >= 2) {
        match zeilen.last_mut() {
            Some(z) if mitte(&hau) - mitte(z) < ZUSAMMEN * abstand => z.extend(hau),
            _ => zeilen.push(hau),
        }
    }
    zeilen.iter().map(|z| mitte(z)).collect()
}

/// Örtlicher Zeilenabstand an der Lücke `i` (zwischen `ys[i]` und `ys[i + 1]`): Median der
/// bis zu vier Nachbarabstände, ohne die Lücke selbst; sonst `abstand`.
fn oertlich(ys: &[f64], i: usize, abstand: f64) -> f64 {
    let d: Vec<f64> = (i.saturating_sub(2)..(i + 3).min(ys.len().saturating_sub(1)))
        .filter(|&j| j != i)
        .map(|j| ys[j + 1] - ys[j])
        .collect();
    let mut d: Vec<f64> = d.into_iter().filter(|&x| x < LUECKE * abstand).collect();
    if d.is_empty() {
        return abstand;
    }
    d.sort_by(f64::total_cmp);
    d[d.len() / 2]
}

/// Füllt Lücken: Zwischen zwei Zeilen (und zwischen Blockrand und erster bzw. letzter Zeile),
/// die mindestens [`LUECKE`] örtliche Abstände auseinander liegen, wird der höchste Gipfel
/// eines Streifens, der [`LUECKE_RAND`] Abstände von beiden entfernt liegt, mindestens
/// [`LUECKE_HOEHE`] seines Maximums hoch ist und sich um [`LUECKE_DEUTLICH`] abhebt, eine
/// Zeile (kurze Zeile, blasse Zeile in einer dichten Liste); so lange, bis keine Lücke mehr
/// passt.
fn luecken_fuellen(punkte: &[Punkt], ys: &mut Vec<f64>, abstand: f64, oben: f64, unten: f64) {
    loop {
        let mut rand = Vec::with_capacity(ys.len() + 2);
        rand.push(oben);
        rand.extend(ys.iter().copied());
        rand.push(unten);
        let mut neu = None;
        for i in 0..rand.len() - 1 {
            let a = oertlich(
                ys,
                i.saturating_sub(1).min(ys.len().saturating_sub(1)),
                abstand,
            );
            let (lo, hi) = (rand[i] + LUECKE_RAND * a, rand[i + 1] - LUECKE_RAND * a);
            if rand[i + 1] - rand[i] < LUECKE * a || lo >= hi {
                continue;
            }
            let bester = punkte
                .iter()
                .filter(|p| p.0 > lo && p.0 < hi && p.3 >= LUECKE_DEUTLICH)
                .max_by(|p, q| p.2.total_cmp(&q.2));
            if let Some(p) = bester {
                neu = Some(p.0);
                break;
            }
        }
        match neu {
            Some(y) => {
                ys.push(y);
                ys.sort_by(f64::total_cmp);
            }
            None => return,
        }
    }
}

/// Zeilenmitten (Bruchteile der Höhe) im Block und der Zeilenabstand, nach
/// `zeilenlage._profil_zeilen`: 4 senkrechte Streifen über die Breite des Blocks, Profil
/// über die Höhe des Blocks und 0,025 der Bildhöhe darüber und darunter (für eine ganze
/// Seite wie in Python; Tinte außerhalb des Blocks zählt nicht), Gipfel ([`gipfel`]) zu
/// Zeilen ([`zeilen_aus_gipfeln`]), Abstand aus dem Median der Gipfelabstände (höchstens 3
/// Runden).
pub(super) fn profil_zeilen(maske: &GrayImage, k: [f64; 4]) -> (Vec<f64>, f64) {
    let (w, h) = maske.dimensions();
    let px = Px::aus(maske, k);
    if px.leer() {
        return (Vec::new(), ABSTAND_START);
    }
    let hf = f64::from(h);
    // Profil über den Block und einen Start-Zeilenabstand darüber und darunter (für die
    // ganze Seite wie in Python): Über die ganze Bildhöhe fiele die 60-%-Schwelle von
    // `_gipfel` bei kleinen Blöcken auf 3, und jede Unter- und Oberlänge würde eine Zeile.
    let rand = (ABSTAND_START * hf).round() as u32;
    let (r0, r1) = (px.y0.saturating_sub(rand), (px.y1 + rand).min(h));
    let breite = (k[2] - k[0]) / 4.0;
    let profile: Vec<Vec<f64>> = (0..4)
        .map(|s| {
            let a = (((k[0] + f64::from(s) * breite) * f64::from(w)) as u32).min(w - 1);
            let b = (((k[0] + f64::from(s + 1) * breite) * f64::from(w)) as u32)
                .max(a + 1)
                .min(w);
            let mut prof = vec![0.0; (r1 - r0) as usize];
            for y in px.y0..px.y1 {
                let n = zeile_px(maske, y, a, b).iter().filter(|&&v| v > 0).count();
                prof[(y - r0) as usize] = (n as f64 * 255.0 / f64::from(b - a)).round();
            }
            prof
        })
        .collect();
    let punkte = |abstand: f64, locker: bool| -> Vec<Punkt> {
        profile
            .iter()
            .enumerate()
            .flat_map(|(s, prof)| {
                gipfel(prof, abstand * hf, locker)
                    .into_iter()
                    .map(move |(y, hoehe, deutlich)| {
                        ((y as u32 + r0) as f64 / hf, s, hoehe, deutlich)
                    })
            })
            .collect()
    };
    let mut abstand = ABSTAND_START;
    let mut ys: Vec<f64> = Vec::new();
    for _ in 0..3 {
        ys = zeilen_aus_gipfeln(punkte(abstand, false), abstand);
        if ys.len() < 3 {
            break;
        }
        let mut diffs: Vec<f64> = ys.windows(2).map(|p| p[1] - p[0]).collect();
        diffs.sort_by(f64::total_cmp);
        let neu = diffs[diffs.len() / 2];
        if (neu - abstand).abs() < abstand * 0.05 {
            break;
        }
        abstand = neu;
    }
    if !ys.is_empty() {
        let (oben, unten) = (f64::from(px.y0) / hf, f64::from(px.y1) / hf);
        let a0 = oertlich(&ys, 0, abstand);
        let a1 = oertlich(&ys, ys.len().saturating_sub(2), abstand);
        luecken_fuellen(
            &punkte(abstand, true),
            &mut ys,
            abstand,
            oben - LUECKE_RAND * a0,
            unten + LUECKE_RAND * a1,
        );
    }
    (ys.into_iter().map(|y| y + 0.5 / hf).collect(), abstand)
}

/// Zeilenlänge: Tinte im Band einer Zeile, die durch eine Lücke von mehr als so vielen
/// Zeilenabständen vom Rest getrennt ist, ist ein Ausreißer, wenn sie im Band weniger als
/// [`KLEINST_PX`](super::KLEINST_PX) Pixel hat (Fleck oder Spitze eines Zugs der Nachbarzeile).
const AUSREISSER_LUECKE: f64 = 3.0;

/// Erste und letzte Tintenspalte der Zeile im Band `a..b` (Pixelzeilen) des Blocks `px`:
/// Spalten mit Tinte, an Lücken über [`AUSREISSER_LUECKE`] × Abstand in Gruppen geteilt; nur
/// Gruppen mit weniger als [`KLEINST_PX`] Pixeln zählen nicht (Ruling R71: die Erkennung
/// verwirft nie Schrift – ein „ oder ein Punkt vor der Zeile bleibt in ihrer Spanne).
fn spanne(maske: &GrayImage, px: Px, a: u32, b: u32, abstand_px: f64) -> Option<(u32, u32)> {
    // (von, bis, Pixel)
    let mut gruppen: Vec<(u32, u32, u32)> = Vec::new();
    for x in px.x0..px.x1 {
        let n = (a..b).filter(|&y| tinte(maske, x, y)).count() as u32;
        if n == 0 {
            continue;
        }
        match gruppen.last_mut() {
            Some(g) if f64::from(x - g.1) <= AUSREISSER_LUECKE * abstand_px => {
                g.1 = x + 1;
                g.2 += n;
            }
            _ => gruppen.push((x, x + 1, n)),
        }
    }
    let haupt = gruppen.iter().map(|g| g.2).max()?;
    let zaehlt = |g: &&(u32, u32, u32)| g.2 == haupt || g.2 >= KLEINST_PX;
    let erste = gruppen.iter().find(zaehlt)?.0;
    let letzte = gruppen.iter().rev().find(zaehlt)?.1;
    Some((erste, letzte))
}

/// Zeilen im Block `kasten` (Bruchteile), oben → unten: Mitten wie
/// `zeilenlage._profil_zeilen`, `x0`/`x1` = erste/letzte Tintenspalte **der Zeile** im Band
/// `y ± 0,4 × Abstand` innerhalb des Blocks – ohne Ausreißer ([`spanne`]): Flecken unter
/// [`KLEINST_PX`] Pixeln, die mehr als 3 Zeilenabstände von der Schrift entfernt liegen,
/// verlängern die Zeile nicht (Task 25l, DSC04610; R71). Auf 4 Stellen.
pub fn zeilen_im_block(maske: &GrayImage, kasten: [f64; 4]) -> Vec<LageVorschlag> {
    let (ys, abstand) = profil_zeilen(maske, kasten);
    let px = Px::aus(maske, kasten);
    let hf = f64::from(maske.height());
    let wf = f64::from(maske.width());
    ys.into_iter()
        .map(|y| {
            let a = (((y - 0.4 * abstand) * hf).floor().max(0.0) as u32).max(px.y0);
            let b = (((y + 0.4 * abstand) * hf).ceil().max(0.0) as u32).min(px.y1);
            let (x0, x1) = match spanne(maske, px, a, b, abstand * hf) {
                Some((e, l)) => (f64::from(e) / wf, f64::from(l) / wf),
                None => (kasten[0], kasten[2]),
            };
            LageVorschlag {
                y: r4(y),
                x0: r4(x0),
                x1: r4(x1),
                spalten: Vec::new(),
            }
        })
        .collect()
}
