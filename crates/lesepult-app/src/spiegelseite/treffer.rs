//! Treffer der Spiegelseite: Punkt → Schreibmarke und Schreibmarke → Punkt, ohne Fenster.
//!
//! Jede Zeile steht um ihren Drehpunkt (`drehpunkt`, `y`) gedreht (beides aus dem Satz, in
//! `(−π/2, π/2]` gefaltet: eine von rechts nach links gezogene Grundlinie stellt die
//! Zeile nicht auf den Kopf). Jeder Teil beginnt auf ihr bei `x0` des Teils und ist
//! waagerecht so gestaucht, dass sein Absatz genau bis `x1` des Teils reicht. Ein Punkt
//! wird zurückgedreht und -skaliert ([`TeilLage::nach_absatz`]) und trifft dann im Absatz
//! (`hit_test`); die Schreibmarke steht bei `grapheme_position` und wird vorwärts
//! gerechnet ([`TeilLage::nach_feld`]).
//!
//! Klick ([`klick`], Entwurf „Leere Seite – wo klicke ich hin?“):
//! * auf eine Zeile (Band von ½ Zeilenabstand um ihre Mitte): die Stelle darin; auf eine
//!   Schreiblinie (Zeile ohne Text) ihr Anfang;
//! * in freie Fläche eines Feldes: die nächste Zeile des Feldes, wenn sie näher als ½
//!   Zeilenabstand liegt; sonst eine **schwebende Marke** an dieser Stelle (die Zeile
//!   legt Task 25h mit dem ersten Zeichen an; die Seite bleibt unverändert);
//! * außerhalb aller Felder: die nächstgelegene Zeile (zuerst die, in deren Band der
//!   Punkt liegt).

use std::f32::consts::{FRAC_PI_2, PI};

use iced::advanced::text::Paragraph as _;
use iced::{Point, Rectangle, Vector};
use lesepult_kern::satz::{GROESSE_ZU_ABSTAND, SKALA_MAX};
use lesepult_kern::schreibmarke::Marke;
use lesepult_kern::zeilen_bearbeiten::Lage;

use super::{BEZUG, Bau, TeilBau, ZeilenBau, zeilenhoehe};
use crate::foto::Abbildung;

/// Ergebnis eines Klicks.
#[derive(Debug, Clone, PartialEq)]
pub enum Klick {
    /// Die Schreibmarke steht in einer Zeile; `stelle`: der Klick traf die unsichere
    /// Stelle mit diesem Index in `unsicher`.
    Marke { marke: Marke, stelle: Option<usize> },
    /// Schwebende Marke in freier Fläche eines Feldes.
    Schwebend(Schwebend),
}

/// Eine schwebende Marke: wo die neue Zeile liegen soll und wo sie in `zeilen` einzufügen
/// wäre.
#[derive(Debug, Clone, PartialEq)]
pub struct Schwebend {
    /// Index des Feldes.
    pub feld: usize,
    /// Gewünschte Lage: `y` und `x0` beim Klick, `x1` am rechten Rand des Feldes.
    pub lage: Lage,
    /// Die Marke der neuen Zeile: Index, an dem sie eingefügt würde, Stelle 0.
    pub marke: Marke,
}

/// Treffer in einer Zeile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Treffer {
    pub marke: Marke,
    pub stelle: Option<usize>,
}

/// Winkel in `(−π/2, π/2]` gefaltet.
pub fn falten(w: f64) -> f32 {
    let mut w = w as f32;
    if !w.is_finite() {
        return 0.0;
    }
    while w > FRAC_PI_2 {
        w -= PI;
    }
    while w <= -FRAC_PI_2 {
        w += PI;
    }
    w
}

/// Lage einer Zeile auf dem Bildschirm: Mitte, Drehung, Zeilenabstand.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ZeilenLage {
    /// Drehpunkt der Zeile (Feldpunkt).
    pub mitte: Point,
    pub cos: f32,
    pub sin: f32,
    /// Bildschirmpunkte je Bezugspunkt (Schriftgröße des Feldes / [`BEZUG`]).
    pub k: f32,
    /// Höhe des Fotos auf dem Bildschirm.
    pub h: f32,
    /// Breite des Fotos auf dem Bildschirm.
    pub w: f32,
    /// Zeilenabstand des Feldes auf dem Bildschirm.
    pub abstand: f32,
    /// Drehpunkt der Zeile (Bruchteil der Fotobreite, `ZeilenSatz::drehpunkt`).
    pub x_mitte: f64,
}

impl ZeilenLage {
    /// Feldpunkt → (längs, quer) zur Zeile, von ihrer Mitte aus.
    pub fn lokal(&self, p: Point) -> (f32, f32) {
        let d = p - self.mitte;
        (
            d.x * self.cos + d.y * self.sin,
            -d.x * self.sin + d.y * self.cos,
        )
    }

    /// (längs, quer) → Feldpunkt.
    pub fn feld(&self, u: f32, v: f32) -> Point {
        Point::new(
            self.mitte.x + u * self.cos - v * self.sin,
            self.mitte.y + u * self.sin + v * self.cos,
        )
    }

    /// Längs-Lage eines Bruchteils `x` auf der Zeile.
    pub fn u_von(&self, x: f64) -> f32 {
        (x - self.x_mitte) as f32 * self.w
    }
}

/// Lage der Zeile `zb`.
pub fn zeilen_lage(zb: &ZeilenBau, a: &Abbildung) -> ZeilenLage {
    let zs = &zb.satz;
    let h = a.bild_hoehe * a.s;
    let x_mitte = zs.drehpunkt;
    let (fx, fy) = a.bruch_zu_feld(x_mitte, zs.y);
    let (sin, cos) = falten(zs.winkel).sin_cos();
    ZeilenLage {
        mitte: Point::new(fx, fy),
        cos,
        sin,
        k: zs.groesse as f32 * h / BEZUG,
        h,
        w: a.bild_breite * a.s,
        abstand: (zs.groesse / GROESSE_ZU_ABSTAND) as f32 * h,
        x_mitte,
    }
}

/// Lage eines Teils: Absatzpunkte (Bezugspunkte, oben links 0) ↔ Feldpunkte.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TeilLage {
    pub zeile: ZeilenLage,
    /// Senkrechter Maßstab dieses Teils (R104: seine eigene Schriftgröße).
    pub k: f32,
    /// Senkrechter Versatz, damit ein kleinerer Teil auf derselben Grundlinie steht.
    pub v0: f32,
    /// Anfang des Teils längs der Zeile.
    pub u0: f32,
    /// Waagerechter Maßstab (Bildschirmpunkte je Bezugspunkt, mit Stauchung).
    pub sx: f32,
}

impl TeilLage {
    /// Absatzpunkt → Feldpunkt.
    pub fn nach_feld(&self, p: Point) -> Point {
        let z = &self.zeile;
        z.feld(
            self.u0 + p.x * self.sx,
            self.v0 + (p.y - zeilenhoehe() / 2.0) * self.k,
        )
    }

    /// Feldpunkt → Absatzpunkt.
    pub fn nach_absatz(&self, q: Point) -> Point {
        let z = &self.zeile;
        let (u, v) = z.lokal(q);
        let sx = if self.sx.abs() > f32::EPSILON {
            self.sx
        } else {
            1.0
        };
        let k = if self.k.abs() > f32::EPSILON {
            self.k
        } else {
            1.0
        };
        Point::new((u - self.u0) / sx, (v - self.v0) / k + zeilenhoehe() / 2.0)
    }

    /// Ende des Teils längs der Zeile.
    pub fn u1(&self, breite: f32) -> f32 {
        self.u0 + breite * self.sx
    }

    /// Drehwinkel.
    pub fn winkel(&self) -> f32 {
        self.zeile.sin.atan2(self.zeile.cos)
    }
}

/// Lage des Teils `tb` der Zeile mit der Lage `zl` (R73): Hat der Satz die Skala 1,0
/// gewählt, steht der Teil in natürlicher Breite. Sonst reicht er von `x0` bis `x1` des
/// Teils, gemessen an seinem wirklichen Absatz (Hochgestelltes, Fett, Mono), höchstens
/// 140 % breit. Nach unten klemmt die App nicht noch einmal (R92: passt eine Zeile bei 0,7
/// nicht, hat der Kern schon ihre Schrift verkleinert; ein zweites Klemmen ließe sie über
/// ihren Platz hinauslaufen). Treffer und Zeichnen nutzen dieselbe Lage.
pub fn teil_lage(zl: &ZeilenLage, tb: &TeilBau) -> TeilLage {
    let t = &tb.teil;
    // R104: jeder Teil hat seine Schriftgröße
    let k = t.groesse as f32 * zl.h / BEZUG;
    let breite_feld = (t.x1 - t.x0) as f32 * zl.w;
    let faktor = if t.skala == 1.0 {
        1.0
    } else if tb.breite > 0.0 && breite_feld > 0.0 && k > 0.0 {
        (breite_feld / (tb.breite * k)).min(SKALA_MAX as f32)
    } else {
        t.skala as f32
    };
    TeilLage {
        zeile: *zl,
        k,
        v0: (tb.grundlinie - zeilenhoehe() / 2.0) * (zl.k - k),
        u0: zl.u_von(t.x0),
        sx: faktor * k,
    }
}

/// Modellzeichen vor dem Byte `b` des Absatzes eines Teils.
fn pos_von_byte(tb: &TeilBau, b: usize) -> usize {
    match tb.zeichen.iter().find(|z| z.byte >= b) {
        Some(z) => z.von,
        None => tb.teil.bis,
    }
}

/// Anzahl der gezeigten Zeichen vor der Marke `pos` (eine atomare Stelle zählt erst,
/// wenn die Marke dahinter steht).
fn gezeigt_vor(tb: &TeilBau, pos: usize) -> usize {
    tb.zeichen.iter().filter(|z| z.bis <= pos).count()
}

/// Längs-Bereich einer Zeile (von `x0` bis zum Ende von `x1` bzw. des letzten Teils).
fn laengs(zb: &ZeilenBau, zl: &ZeilenLage) -> (f32, f32) {
    let ende = zb
        .teile
        .iter()
        .map(|t| teil_lage(zl, t).u1(t.breite))
        .fold(zl.u_von(zb.satz.x1), f32::max);
    (zl.u_von(zb.satz.x0), ende)
}

/// Abstand außerhalb eines Bereichs (0 darin).
fn ausserhalb(u: f32, (a, b): (f32, f32)) -> f32 {
    if u < a {
        a - u
    } else if u > b {
        u - b
    } else {
        0.0
    }
}

/// Treffer in der Zeile `zb` beim Punkt `q`, auf die Zeile projiziert (quer egal).
pub fn in_zeile(zb: &ZeilenBau, a: &Abbildung, q: Point) -> Treffer {
    let zeile = zb.satz.zeile;
    if zb.leer || zb.teile.is_empty() {
        return Treffer {
            marke: Marke { zeile, pos: 0 },
            stelle: None,
        };
    }
    let zl = zeilen_lage(zb, a);
    let (u, _) = zl.lokal(q);
    // Der Teil, in dem der Punkt liegt, sonst der nächste.
    let tb = zb
        .teile
        .iter()
        .min_by(|x, y| {
            let dx = ausserhalb(u, bereich(&zl, x));
            let dy = ausserhalb(u, bereich(&zl, y));
            dx.total_cmp(&dy)
        })
        .expect("mindestens ein Teil");
    let tl = teil_lage(&zl, tb);
    let p = tl.nach_absatz(q);
    let lh = zeilenhoehe();
    let p = Point::new(p.x.max(0.0), p.y.clamp(0.0, lh - 0.01));
    let pos = match tb.absatz.hit_test(p) {
        Some(h) => pos_von_byte(tb, h.cursor()),
        None => tb.teil.von,
    }
    .clamp(tb.teil.von, tb.teil.bis);
    let stelle = tb
        .absatz
        .hit_span(p)
        .and_then(|i| tb.laeufe.get(i))
        .and_then(|l| l.stelle);
    Treffer {
        marke: Marke { zeile, pos },
        stelle,
    }
}

fn bereich(zl: &ZeilenLage, tb: &TeilBau) -> (f32, f32) {
    let tl = teil_lage(zl, tb);
    (tl.u0, tl.u1(tb.breite))
}

/// Die Zeile, in deren Band (½ Zeilenabstand um die Mitte, längs von `x0` bis zum Ende,
/// etwas Rand) der Punkt liegt; bei mehreren die nächste. Steht dort keine, die nächste mit
/// einem leeren Teil an dieser Stelle, dessen Spalte weit links vom Text steht (R107/R108).
fn zeile_im_band<'b>(bau: &'b Bau, a: &Abbildung, q: Point) -> Option<&'b ZeilenBau> {
    let naechste = |laengs_drin: &dyn Fn(&ZeilenBau, &ZeilenLage, f32) -> bool| {
        bau.zeilen
            .iter()
            .filter_map(|zb| {
                let zl = zeilen_lage(zb, a);
                let (u, v) = zl.lokal(q);
                (v.abs() <= zl.abstand / 2.0 && laengs_drin(zb, &zl, u)).then_some((v.abs(), zb))
            })
            .min_by(|x, y| x.0.total_cmp(&y.0))
            .map(|(_, zb)| zb)
    };
    naechste(&|zb, zl, u| ausserhalb(u, laengs(zb, zl)) <= zl.abstand / 2.0).or_else(|| {
        naechste(&|zb, zl, u| {
            zb.teile
                .iter()
                .any(|t| (u - zl.u_von(t.teil.x0)).abs() <= zl.abstand / 2.0)
        })
    })
}

/// Die Schreibmarke beim Punkt `q`, wenn er auf einer Zeile liegt (Band von ½
/// Zeilenabstand um ihre Mitte).
pub fn marke_bei(bau: &Bau, a: &Abbildung, q: Point) -> Option<Treffer> {
    zeile_im_band(bau, a, q).map(|zb| in_zeile(zb, a, q))
}

/// Die Zeile unter dem Punkt (für das Hervorheben im Foto).
pub fn zeile_bei(bau: &Bau, a: &Abbildung, q: Point) -> Option<usize> {
    zeile_im_band(bau, a, q).map(|zb| zb.satz.zeile)
}

/// Die nächstgelegene Zeile: zuerst eine, in deren Band (quer) der Punkt liegt, die
/// längs nächste; sonst die quer nächste.
fn naechste_zeile<'b>(
    zeilen: impl Iterator<Item = &'b ZeilenBau>,
    a: &Abbildung,
    q: Point,
) -> Option<&'b ZeilenBau> {
    zeilen
        .map(|zb| {
            let zl = zeilen_lage(zb, a);
            let (u, v) = zl.lokal(q);
            let im_band = v.abs() <= zl.abstand / 2.0;
            let laengs = ausserhalb(u, laengs(zb, &zl));
            (!im_band, if im_band { laengs } else { v.abs() }, zb)
        })
        .min_by(|x, y| x.0.cmp(&y.0).then(x.1.total_cmp(&y.1)))
        .map(|(_, _, zb)| zb)
}

/// Die Marke in der nächstgelegenen Zeile (für das Ziehen; nie schwebend).
pub fn naechste_marke(bau: &Bau, a: &Abbildung, q: Point) -> Option<Marke> {
    naechste_zeile(bau.zeilen.iter(), a, q).map(|zb| in_zeile(zb, a, q).marke)
}

/// Was ein Klick beim Punkt `q` trifft (siehe Moduldoku).
pub fn klick(bau: &Bau, a: &Abbildung, q: Point) -> Option<Klick> {
    let marke = |t: Treffer| Klick::Marke {
        marke: t.marke,
        stelle: t.stelle,
    };
    if let Some(t) = marke_bei(bau, a, q) {
        return Some(marke(t));
    }
    let (bx, by) = a.feld_zu_bruch(q.x, q.y);
    let feld = bau.felder.iter().position(|f| {
        let [x0, y0, x1, y1] = f.kasten;
        bx >= x0 && bx <= x1 && by >= y0 && by <= y1
    });
    let Some(f) = feld else {
        return naechste_zeile(bau.zeilen.iter(), a, q).map(|zb| marke(in_zeile(zb, a, q)));
    };
    let im_feld = || bau.zeilen.iter().filter(move |z| z.satz.feld == f);
    if let Some(zb) = naechste_zeile(im_feld(), a, q) {
        let zl = zeilen_lage(zb, a);
        let (_, v) = zl.lokal(q);
        if v.abs() < zl.abstand / 2.0 {
            return Some(marke(in_zeile(zb, a, q)));
        }
    }
    // Schwebend: vor der ersten Zeile des Feldes darunter, sonst nach der letzten (bzw.
    // nach den Zeilen der Felder davor).
    let zeile = im_feld()
        .find(|z| z.satz.y > by)
        .map(|z| z.satz.zeile)
        .or_else(|| im_feld().map(|z| z.satz.zeile + 1).max())
        .unwrap_or_else(|| {
            bau.zeilen
                .iter()
                .filter(|z| z.satz.feld < f)
                .map(|z| z.satz.zeile + 1)
                .max()
                .unwrap_or(0)
        });
    Some(Klick::Schwebend(Schwebend {
        feld: f,
        lage: Lage {
            y: by,
            x0: Some(bx),
            x1: Some(bau.felder[f].kasten[2]),
        },
        marke: Marke { zeile, pos: 0 },
    }))
}

/// Die Schreibmarke `m` als Strecke (oben, unten) in Feldpunkten, mit der Zeile gedreht.
pub fn marke_strecke(bau: &Bau, a: &Abbildung, m: Marke) -> Option<(Point, Point)> {
    let zb = bau.zeilen.iter().find(|z| z.satz.zeile == m.zeile)?;
    let zl = zeilen_lage(zb, a);
    let (tl, x) = match zb
        .teile
        .iter()
        .find(|t| t.teil.von <= m.pos && m.pos <= t.teil.bis)
        .or_else(|| zb.teile.iter().rev().find(|t| t.teil.von <= m.pos))
        .or(zb.teile.first())
    {
        Some(tb) => {
            let g = gezeigt_vor(tb, m.pos);
            let x = if g == 0 {
                0.0
            } else {
                tb.absatz.grapheme_position(0, g).map_or(tb.breite, |p| p.x)
            };
            (teil_lage(&zl, tb), x)
        }
        None => (
            TeilLage {
                zeile: zl,
                k: zl.k,
                v0: 0.0,
                u0: zl.u_von(zb.satz.x0),
                sx: zl.k,
            },
            0.0,
        ),
    };
    let mitte = zeilenhoehe() / 2.0;
    Some((
        tl.nach_feld(Point::new(x, mitte - BEZUG / 2.0)),
        tl.nach_feld(Point::new(x, mitte + BEZUG / 2.0)),
    ))
}

/// Die Schreibmarke `m` als Rechteck (Feldpunkte; bei gedrehter Zeile das umschließende
/// Rechteck der gedrehten Marke, mindestens 1,5 Punkte breit).
pub fn punkt_von(bau: &Bau, a: &Abbildung, m: Marke) -> Option<Rectangle> {
    let (o, u) = marke_strecke(bau, a, m)?;
    let x0 = o.x.min(u.x) - 0.75;
    let x1 = o.x.max(u.x) + 0.75;
    Some(Rectangle::new(
        Point::new(x0, o.y.min(u.y)),
        iced::Size::new(x1 - x0, (u.y - o.y).abs()),
    ))
}

/// Versatz längs der Zeile in Feldpunkten (für Tests und Zeichnen).
pub fn laengs_vektor(zl: &ZeilenLage, d: f32) -> Vector {
    Vector::new(d * zl.cos, d * zl.sin)
}
