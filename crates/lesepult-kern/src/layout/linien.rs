//! Lang gezogene Striche ([`linien`]): waagerechte trennen Einträge, senkrechte geben Spalten.

use image::GrayImage;

use super::{Linie, Px, r4};

/// Ein Strich ist mindestens so lang wie dieser Anteil der Seitenfläche (Breite bzw. Höhe).
const LINIE_LAENGE: f64 = 0.25;
/// Kürzere senkrechte Striche (Spaltenstriche eines Registereintrags, Ruling R65) werden ab
/// diesem Anteil der Höhe der Seitenfläche gesucht; ob sie Spalten geben, entscheidet die
/// Höhe ihres Blocks (`bloecke::spalten_setzen`). Sie bleiben in der Maske.
const SPALTENSTRICH_LAENGE: f64 = 0.04;
/// Ein kurzer Spaltenstrich ist fast durchgehend: mindestens dieser Anteil seiner Länge ist
/// belegt (übereinanderstehende Grundstriche dichter Schrift lassen zwischen den Zeilen Lücken
/// und erreichen das nicht).
const SPALTENSTRICH_DECKUNG: f64 = 0.75;
/// Spaltenstriche sind oft schräg gezogen (Dickert V: Neigung 0,25–0,35), aber fast genau
/// gerade (mittlere Abweichung ≤ 0,6 px); Abstriche der Schrift sind gebogen. Daher: bis zu
/// dieser Neigung …
pub(super) const SPALTENSTRICH_STEIGUNG: f64 = 0.4;
/// … bei höchstens so viel mittlerer Abweichung (Pixel) von der Ausgleichsgeraden.
const SPALTENSTRICH_ABW: f64 = 1.0;
/// Dünn: je Spalte (bzw. Zeile) höchstens so dick (Bruchteil der Bildhöhe bzw. -breite,
/// mindestens 5 px).
pub(super) const LINIE_DICKE: f64 = 1.0 / 250.0;
/// Lücken (Schrift kreuzt, Bleistift setzt aus) bis zu diesem Anteil der Bildbreite bzw.
/// -höhe, mindestens 12 px.
const LINIE_LUECKE: f64 = 0.02;
/// Von Spalte zu Spalte darf die Mitte so viele Pixel springen (dazu 0,08 je Spalte Lücke).
const LINIE_SPRUNG: f32 = 2.0;
/// Mindestens dieser Anteil der Spalten (bzw. Zeilen) zwischen Anfang und Ende trägt den
/// Strich.
const LINIE_DECKUNG: f64 = 0.6;
/// Annähernd gerade: mittlere Abweichung von der Ausgleichsgeraden höchstens dieser Anteil
/// der Bildhöhe (bzw. -breite) …
const LINIE_GERADE: f64 = 0.004;
/// … und höchstens so steil.
const LINIE_STEIGUNG: f64 = 0.1;

/// Ein gefundener Strich in Pixeln: je Spalte (waagerecht) bzw. Zeile (senkrecht) die
/// Stelle und das Stück `[von, bis)` quer dazu.
#[derive(Debug, Clone)]
pub(super) struct Strich {
    pub(super) waagerecht: bool,
    /// Mindestens [`LINIE_LAENGE`] lang: eine [`Linie`]; wird aus der Maske gelöscht.
    pub(super) lang: bool,
    pub(super) stuecke: Vec<(u32, u32, u32)>,
}

impl Strich {
    /// Mitte quer zum Strich an der Stelle `t` (Spalte bzw. Zeile): vom nächsten Stück.
    pub(super) fn quer_bei(&self, t: u32) -> f64 {
        let s = self.stuecke[self.naechstes(t)];
        f64::from(s.1 + s.2) / 2.0
    }

    /// Das Stück quer zum Strich an der Stelle `t` (vom nächsten Stück): `[von, bis)`.
    pub(super) fn quer_bei_kante(&self, t: u32) -> (u32, u32) {
        let i = self.naechstes(t);
        (self.stuecke[i].1, self.stuecke[i].2)
    }

    fn naechstes(&self, t: u32) -> usize {
        let i = self.stuecke.partition_point(|s| s.0 < t);
        [i.checked_sub(1), (i < self.stuecke.len()).then_some(i)]
            .into_iter()
            .flatten()
            .min_by_key(|&j| self.stuecke[j].0.abs_diff(t))
            .expect("ein Strich hat Stücke")
    }

    pub(super) fn anfang(&self) -> u32 {
        self.stuecke[0].0
    }

    pub(super) fn ende(&self) -> u32 {
        self.stuecke[self.stuecke.len() - 1].0 + 1
    }

    fn linie(&self, w: u32, h: u32) -> Linie {
        let (laengs, quer) = if self.waagerecht { (w, h) } else { (h, w) };
        let mitte = self
            .stuecke
            .iter()
            .map(|s| f64::from(s.1 + s.2) / 2.0)
            .sum::<f64>()
            / self.stuecke.len() as f64;
        Linie {
            waagerecht: self.waagerecht,
            lage: r4(mitte / f64::from(quer)),
            von: r4(f64::from(self.anfang()) / f64::from(laengs)),
            bis: r4(f64::from(self.ende()) / f64::from(laengs)),
        }
    }
}

/// Eine wachsende Kette dünner Stücke.
struct Kette {
    stuecke: Vec<(u32, u32, u32)>,
    mitte: f32,
}

/// Waagerechte Striche in `m` (Spalten `x0..x1`, Zeilen `y0..y1` von `b`); `quer_max` =
/// Bildhöhe (für Dicke und Geradheit), `laengs_max` = Bildbreite (für die Lücke).
fn waagerechte(m: &GrayImage, b: Px, anteil: f64, schraeg: bool) -> Vec<Vec<(u32, u32, u32)>> {
    let (w, h) = m.dimensions();
    let roh = m.as_raw();
    let dicke = ((f64::from(h) * LINIE_DICKE).round() as u32).max(5);
    let luecke = ((f64::from(w) * LINIE_LUECKE).round() as u32).max(12);
    let laenge = (f64::from(b.x1 - b.x0) * anteil).ceil() as u32;
    let mut offen: Vec<Kette> = Vec::new();
    let mut fertig: Vec<Vec<(u32, u32, u32)>> = Vec::new();
    let mut laeufe: Vec<(u32, u32)> = Vec::new();
    let abschliessen = |k: Kette, fertig: &mut Vec<Vec<(u32, u32, u32)>>| {
        let (a, e) = (k.stuecke[0].0, k.stuecke[k.stuecke.len() - 1].0 + 1);
        if e - a >= laenge
            && k.stuecke.len() as f64 >= LINIE_DECKUNG * f64::from(e - a)
            && (linie_gerade(&k.stuecke, h) || (schraeg && spaltenstrich_gerade(&k.stuecke)))
        {
            fertig.push(k.stuecke);
        }
    };
    for x in b.x0..b.x1 {
        // dünne Läufe dieser Spalte
        laeufe.clear();
        let mut y = b.y0;
        while y < b.y1 {
            if roh[(y * w + x) as usize] == 0 {
                y += 1;
                continue;
            }
            let a = y;
            while y < b.y1 && roh[(y * w + x) as usize] > 0 {
                y += 1;
            }
            if y - a <= dicke {
                laeufe.push((a, y));
            }
        }
        // jede Kette nimmt höchstens einen Lauf: den nächsten zu ihrer Mitte
        let mut genommen = vec![false; laeufe.len()];
        for k in offen.iter_mut() {
            let letzt = k.stuecke[k.stuecke.len() - 1].0;
            let erlaubt = LINIE_SPRUNG + 0.08 * (x - letzt - 1) as f32;
            let bester = laeufe
                .iter()
                .enumerate()
                .filter(|(i, _)| !genommen[*i])
                .map(|(i, &(a, e))| (i, ((a + e) as f32 / 2.0 - k.mitte).abs()))
                .filter(|&(_, d)| d <= erlaubt)
                .min_by(|p, q| p.1.total_cmp(&q.1));
            if let Some((i, _)) = bester {
                genommen[i] = true;
                let (a, e) = laeufe[i];
                k.stuecke.push((x, a, e));
                k.mitte = 0.7 * k.mitte + 0.3 * (a + e) as f32 / 2.0;
            }
        }
        for (i, &(a, e)) in laeufe.iter().enumerate() {
            if !genommen[i] {
                offen.push(Kette {
                    stuecke: vec![(x, a, e)],
                    mitte: (a + e) as f32 / 2.0,
                });
            }
        }
        // abgerissene Ketten abschließen
        let mut i = 0;
        while i < offen.len() {
            if x - offen[i].stuecke[offen[i].stuecke.len() - 1].0 > luecke {
                abschliessen(offen.swap_remove(i), &mut fertig);
            } else {
                i += 1;
            }
        }
    }
    for k in offen {
        abschliessen(k, &mut fertig);
    }
    fertig.sort_by_key(|s| (s[0].1, s[0].0));
    stuecke_verbinden(fertig, 3 * luecke, 2 * dicke, |st| {
        linie_gerade(st, h) || (schraeg && spaltenstrich_gerade(st))
    })
}

/// Mitte quer zum Strich an der Stelle `t` (vom nächsten Stück).
fn mitte_bei(st: &[(u32, u32, u32)], t: u32) -> f64 {
    let s = st
        .iter()
        .min_by_key(|s| s.0.abs_diff(t))
        .expect("ein Strich hat Stücke");
    f64::from(s.1 + s.2) / 2.0
}

/// Verbindet Striche, die einander fortsetzen (die Verfolgung springt bei schwachem oder
/// gekreuztem Strich gern auf ein zweites Stück): Enden höchstens `luecke` auseinander (oder
/// überlappend) und an der Nahtstelle höchstens `versatz` Pixel quer versetzt.
fn stuecke_verbinden(
    mut st: Vec<Vec<(u32, u32, u32)>>,
    luecke: u32,
    versatz: u32,
    gerade: impl Fn(&[(u32, u32, u32)]) -> bool,
) -> Vec<Vec<(u32, u32, u32)>> {
    // ohne Prüfung zusammengesetzte Ketten (Grundstriche übereinander, schräge Abstriche)
    // wären keine Striche: das Ergebnis muss wieder belegt und gerade sein
    let verbunden = |p: &[(u32, u32, u32)], q: &[(u32, u32, u32)]| {
        let ende = p[p.len() - 1].0;
        let mut neu = p.to_vec();
        neu.extend(q.iter().copied().filter(|s| s.0 > ende));
        let spanne = f64::from(neu[neu.len() - 1].0 + 1 - neu[0].0);
        (neu.len() as f64 >= LINIE_DECKUNG * spanne && gerade(&neu)).then_some(neu)
    };
    loop {
        let mut neu = None;
        'suche: for i in 0..st.len() {
            for j in 0..st.len() {
                let (p, q) = (&st[i], &st[j]);
                let (pa, pe, qa, qe) = (p[0].0, p[p.len() - 1].0, q[0].0, q[q.len() - 1].0);
                if i == j || qa < pa || qa > pe + luecke || qe <= pe {
                    continue;
                }
                let naht = pe.min(qa).max(pa) / 2 + pe.max(qa) / 2;
                if (mitte_bei(p, naht) - mitte_bei(q, naht)).abs() <= f64::from(versatz)
                    && let Some(n) = verbunden(p, q)
                {
                    neu = Some((i, j, n));
                    break 'suche;
                }
            }
        }
        let Some((i, j, n)) = neu else {
            return st;
        };
        st.swap_remove(i.max(j));
        st.swap_remove(i.min(j));
        st.push(n);
        st.sort_by_key(|s| (s[0].1, s[0].0));
    }
}

/// Ausgleichsgerade durch die Mitten: (Steigung, mittlere Abweichung in Pixeln).
fn ausgleich(st: &[(u32, u32, u32)]) -> (f64, f64) {
    let n = st.len() as f64;
    let (sx, sy) = st.iter().fold((0.0, 0.0), |(a, b), s| {
        (a + f64::from(s.0), b + f64::from(s.1 + s.2) / 2.0)
    });
    let (mx, my) = (sx / n, sy / n);
    let (mut sxx, mut sxy) = (0.0, 0.0);
    for s in st {
        let (dx, dy) = (f64::from(s.0) - mx, f64::from(s.1 + s.2) / 2.0 - my);
        sxx += dx * dx;
        sxy += dx * dy;
    }
    let steigung = if sxx > 0.0 { sxy / sxx } else { 0.0 };
    let abw = st
        .iter()
        .map(|s| {
            let soll = my + steigung * (f64::from(s.0) - mx);
            (f64::from(s.1 + s.2) / 2.0 - soll).abs()
        })
        .sum::<f64>()
        / n;
    (steigung, abw)
}

/// Eine [`Linie`]: Steigung ≤ [`LINIE_STEIGUNG`], Abweichung ≤ [`LINIE_GERADE`] × `quer`.
fn linie_gerade(st: &[(u32, u32, u32)], quer: u32) -> bool {
    let (steigung, abw) = ausgleich(st);
    steigung.abs() <= LINIE_STEIGUNG && abw <= LINIE_GERADE * f64::from(quer)
}

/// Ein Spaltenstrich: Steigung ≤ [`SPALTENSTRICH_STEIGUNG`], Abweichung ≤
/// [`SPALTENSTRICH_ABW`] px.
fn spaltenstrich_gerade(st: &[(u32, u32, u32)]) -> bool {
    let (steigung, abw) = ausgleich(st);
    steigung.abs() <= SPALTENSTRICH_STEIGUNG && abw <= SPALTENSTRICH_ABW
}

fn gespiegelt(m: &GrayImage) -> GrayImage {
    let (w, h) = m.dimensions();
    let roh = m.as_raw();
    let mut aus = vec![0u8; roh.len()];
    for y in 0..h as usize {
        for x in 0..w as usize {
            aus[x * h as usize + y] = roh[y * w as usize + x];
        }
    }
    GrayImage::from_raw(h, w, aus).expect("Größe stimmt")
}

/// Alle Striche in der Fläche `f` (Pixel): erst die waagerechten, dann die senkrechten,
/// je von oben bzw. links.
pub(super) fn striche(m: &GrayImage, f: Px) -> Vec<Strich> {
    if f.leer() {
        return Vec::new();
    }
    let breite = m.width();
    let lang = |st: &[(u32, u32, u32)], von: u32, bis: u32| {
        f64::from(st[st.len() - 1].0 + 1 - st[0].0) >= LINIE_LAENGE * f64::from(bis - von)
            && linie_gerade(st, breite)
    };
    let mut aus: Vec<Strich> = waagerechte(m, f, LINIE_LAENGE, false)
        .into_iter()
        .map(|stuecke| Strich {
            waagerecht: true,
            lang: true,
            stuecke,
        })
        .collect();
    let quer = Px {
        x0: f.y0,
        y0: f.x0,
        x1: f.y1,
        y1: f.x1,
    };
    let deckung =
        |st: &[(u32, u32, u32)]| st.len() as f64 / f64::from(st[st.len() - 1].0 + 1 - st[0].0);
    aus.extend(
        waagerechte(&gespiegelt(m), quer, SPALTENSTRICH_LAENGE, true)
            .into_iter()
            .filter(|st| {
                lang(st, f.y0, f.y1)
                    || (deckung(st) >= SPALTENSTRICH_DECKUNG && spaltenstrich_gerade(st))
            })
            .map(|stuecke| Strich {
                waagerecht: false,
                lang: lang(&stuecke, f.y0, f.y1),
                stuecke,
            }),
    );
    aus
}

/// Löscht die Pixel der langen Striche (und 1 px daneben) aus der Maske; Schrift, die einen
/// Strich berührt, bleibt. Kurze senkrechte Striche (Spaltenstriche) bleiben in der Maske.
pub(super) fn striche_entfernen(m: &mut GrayImage, striche: &[Strich]) {
    let (w, h) = m.dimensions();
    let roh: &mut [u8] = m;
    for s in striche.iter().filter(|s| s.lang) {
        for &(t, a, e) in &s.stuecke {
            for q in a.saturating_sub(1)..(e + 1).min(if s.waagerecht { h } else { w }) {
                let (x, y) = if s.waagerecht { (t, q) } else { (q, t) };
                roh[(y * w + x) as usize] = 0;
            }
        }
    }
}

/// Lang gezogene Striche in der Maske innerhalb der Seitenfläche `flaeche` (Bruchteile):
/// mindestens 25 % so lang wie die Fläche breit (waagerecht) bzw. hoch (senkrecht), dünn
/// (je Spalte bzw. Zeile höchstens 1/250 der Bildgröße, mindestens 5 px), annähernd gerade
/// (mittlere Abweichung von der Ausgleichsgeraden ≤ 0,4 % der Bildgröße, Steigung ≤ 0,1);
/// Lücken bis 2 % (Schrift kreuzt, Bleistift setzt aus), mindestens 60 % der Länge belegt.
/// Erst die waagerechten (von oben), dann die senkrechten (von links). Nur lange Striche:
/// kürzere senkrechte Spaltenstriche (ab 4 % der Höhe, Ruling R65) sucht [`layout`](super::layout)
/// intern und nimmt sie je Block für `spalten`, sie sind keine `Linie`.
pub fn linien(maske: &GrayImage, flaeche: [f64; 4]) -> Vec<Linie> {
    let (w, h) = maske.dimensions();
    if w == 0 || h == 0 {
        return Vec::new();
    }
    striche(maske, Px::aus(maske, flaeche))
        .iter()
        .filter(|s| s.lang)
        .map(|s| s.linie(w, h))
        .collect()
}
