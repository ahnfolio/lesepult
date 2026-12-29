//! Zeichnen der Spiegelseite: erst eine Liste dessen, was gezeichnet wird ([`Strich`],
//! ohne Fenster prüfbar), dann das Malen in einen Canvas-`Frame` ([`malen`]).
//!
//! * [`grundliste`]: Felder (blass umrandet, nur bei eigenen `felder`), Zeilen ohne Lage
//!   (Bernstein unterlegt), Schreiblinien leerer Zeilen (gepunktet von `x0` bis `x1`, mit
//!   kleiner Zeilennummer am Rand), je Teil Hintergründe der Stellen, die Zeichen
//!   ([`Strich::Teil`]), Unterstreichung, Streichung, Ränder und Kästchen `∿`.
//! * [`auswahlliste`]: Markierung (`HELLBLAU`) und die überfahrene Zeile, unter dem Text.
//! * [`markenliste`]: die Schreibmarke (1,5 Punkte, `TINTE`), auch schwebend.
//!
//! Alles steht in Feldpunkten; gedrehte Zeilen geben gedrehte Vierecke.

use std::ops::Range;

use iced::advanced::graphics::text::cosmic_text;
use iced::advanced::text::Paragraph as _;
use iced::alignment::Vertical;
use iced::widget::canvas::{Frame, LineDash, Path, Stroke, Text};
use iced::{Color, Point, Rectangle, Renderer, Size, Vector};
use lesepult_kern::schreibmarke::Auswahl;

use super::treffer::{Schwebend, TeilLage, ZeilenLage, marke_strecke, teil_lage, zeilen_lage};
use super::{BEZUG, Bau, TeilBau, farbe, zeilenhoehe};
use crate::foto::Abbildung;
use gestalt::stil;

/// Tooltip einer Zeile ohne Lage.
pub const OHNE_LAGE: sprache::Wort =
    sprache::Wort::neu("ohne Lage im Foto", "no position in the photo");

/// Ein Element der Zeichnung (Feldpunkte).
#[derive(Debug, Clone, PartialEq)]
pub enum Strich {
    /// Gefülltes Viereck.
    Flaeche { ecken: [Point; 4], farbe: Color },
    /// Umrandetes Viereck.
    Umriss {
        ecken: [Point; 4],
        farbe: Color,
        breite: f32,
    },
    Linie {
        von: Point,
        bis: Point,
        farbe: Color,
        breite: f32,
        gepunktet: bool,
    },
    /// Kleine Schrift (Zeilennummer): rechtsbündig bis `ort`, senkrecht mittig.
    Schrift {
        text: String,
        ort: Point,
        groesse: f32,
        farbe: Color,
    },
    /// Die Zeichen des Teils `teil` der Zeile `zeile` (Index in [`Bau::zeilen`]).
    Teil { zeile: usize, teil: usize },
}

/// Viereck aus einem Rechteck im Absatz (Bezugspunkte), in Feldpunkte gebracht.
fn viereck(tl: &TeilLage, r: Rectangle) -> [Point; 4] {
    [
        tl.nach_feld(Point::new(r.x, r.y)),
        tl.nach_feld(Point::new(r.x + r.width, r.y)),
        tl.nach_feld(Point::new(r.x + r.width, r.y + r.height)),
        tl.nach_feld(Point::new(r.x, r.y + r.height)),
    ]
}

/// Viereck längs einer Zeile von `u0` bis `u1`, quer `±halb`.
fn band(zl: &ZeilenLage, u0: f32, u1: f32, halb: f32) -> [Point; 4] {
    [
        zl.feld(u0, -halb),
        zl.feld(u1, -halb),
        zl.feld(u1, halb),
        zl.feld(u0, halb),
    ]
}

/// Senkrechter Versatz eines Laufs (hoch-/tiefgestellt) in Bezugspunkten.
pub fn versatz(hoch: i8) -> f32 {
    match hoch {
        1 => -BEZUG * 0.38,
        -1 => BEZUG * 0.22,
        _ => 0.0,
    }
}

/// Ränder eines Laufs im Absatz (je Zeile des Absatzes eines; hier immer eines).
fn lauf_rechtecke(tb: &TeilBau, i: usize) -> Vec<Rectangle> {
    let dy = versatz(tb.laeufe[i].stil.hoch);
    tb.absatz
        .span_bounds(i)
        .into_iter()
        .map(|r| {
            let g = tb.laeufe[i].groesse();
            // Höhe der Schrift um die Grundlinie statt der ganzen Zeilenhöhe.
            Rectangle::new(
                Point::new(r.x, tb.grundlinie - g * 0.82 + dy),
                Size::new(r.width, g * 1.04),
            )
        })
        .collect()
}

fn teil_striche(aus: &mut Vec<Strich>, z: usize, t: usize, tb: &TeilBau, tl: &TeilLage) {
    // Hintergründe (Stellen, Überschriebenes) unter den Zeichen.
    for (i, l) in tb.laeufe.iter().enumerate() {
        if let Some(g) = l.stil.grund {
            for r in lauf_rechtecke(tb, i) {
                aus.push(Strich::Flaeche {
                    ecken: viereck(tl, r),
                    farbe: g,
                });
            }
        }
    }
    aus.push(Strich::Teil { zeile: z, teil: t });
    let dicke = (tl.k * BEZUG / 18.0).max(1.0);
    for (i, l) in tb.laeufe.iter().enumerate() {
        let g = l.groesse();
        let dy = versatz(l.stil.hoch);
        for r in tb.absatz.span_bounds(i) {
            let linie = |y: f32| {
                (
                    tl.nach_feld(Point::new(r.x, y)),
                    tl.nach_feld(Point::new(r.x + r.width, y)),
                )
            };
            if l.stil.unterstrichen {
                let (von, bis) = linie(tb.grundlinie + g * 0.12 + dy);
                aus.push(Strich::Linie {
                    von,
                    bis,
                    farbe: farbe(l),
                    breite: dicke,
                    gepunktet: false,
                });
            }
            if l.stil.gestrichen {
                let (von, bis) = linie(tb.grundlinie - g * 0.3 + dy);
                aus.push(Strich::Linie {
                    von,
                    bis,
                    farbe: farbe(l),
                    breite: dicke,
                    gepunktet: false,
                });
            }
        }
        let rand = if l.kaestchen() {
            Some(l.stil.farbe.unwrap_or(stil::VIOLETT))
        } else {
            l.stil.rand
        };
        if let Some(rand) = rand {
            for r in lauf_rechtecke(tb, i) {
                aus.push(Strich::Umriss {
                    ecken: viereck(tl, r),
                    farbe: rand,
                    breite: 1.0,
                });
            }
        }
    }
}

/// Welche Zeilen [`grundliste_von`] zeichnet (Index der Zeile in der Anzeige).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Zeilen {
    Alle,
    /// Alles außer dieser Zeile (die offene Zeile zeichnet sich ungemerkt darüber).
    Ohne(usize),
    /// Nur diese Zeile (ohne Felder).
    Nur(usize),
}

/// Was immer gezeichnet wird (Grund und Text), siehe Moduldoku.
pub fn grundliste(bau: &Bau, a: &Abbildung) -> Vec<Strich> {
    grundliste_von(bau, a, Zeilen::Alle)
}

/// [`grundliste`] für die Zeilen `welche` (Task 25h: beim Tippen wird nur die offene
/// Zeile neu gezeichnet, der Rest bleibt gemerkt).
pub fn grundliste_von(bau: &Bau, a: &Abbildung, welche: Zeilen) -> Vec<Strich> {
    let mut aus = Vec::new();
    if bau.felder_sichtbar && !matches!(welche, Zeilen::Nur(_)) {
        let blass = Color {
            a: 0.8,
            ..stil::RAND
        };
        for f in &bau.felder {
            let [x0, y0, x1, y1] = f.kasten;
            let p = |x, y| {
                let (fx, fy) = a.bruch_zu_feld(x, y);
                Point::new(fx, fy)
            };
            aus.push(Strich::Umriss {
                ecken: [p(x0, y0), p(x1, y0), p(x1, y1), p(x0, y1)],
                farbe: blass,
                breite: 1.0,
            });
        }
    }
    for (z, zb) in bau.zeilen.iter().enumerate() {
        let i = zb.satz.zeile;
        match welche {
            Zeilen::Ohne(j) if i == j => continue,
            Zeilen::Nur(j) if i != j => continue,
            _ => {}
        }
        let zl = zeilen_lage(zb, a);
        let (u0, u1) = (zl.u_von(zb.satz.x0), zl.u_von(zb.satz.x1));
        if zb.satz.ohne_lage && !bau.ohne_foto {
            aus.push(Strich::Flaeche {
                ecken: band(&zl, u0, u1, zl.abstand * 0.45),
                farbe: stil::BERNSTEIN_GRUND,
            });
        }
        if zb.leer {
            let v = zl.k * BEZUG * 0.3;
            aus.push(Strich::Linie {
                von: zl.feld(u0, v),
                bis: zl.feld(u1, v),
                farbe: Color {
                    a: 0.75,
                    ..stil::GEDAEMPFT
                },
                breite: 1.0,
                gepunktet: true,
            });
            let groesse = (zl.k * BEZUG * 0.45).clamp(8.0, 13.0);
            aus.push(Strich::Schrift {
                text: zb.nummer.clone(),
                ort: zl.feld(u0 - groesse * 0.6, 0.0),
                groesse,
                farbe: stil::GEDAEMPFT,
            });
            continue;
        }
        for (t, tb) in zb.teile.iter().enumerate() {
            let tl = teil_lage(&zl, tb);
            teil_striche(&mut aus, z, t, tb, &tl);
        }
    }
    aus
}

/// Abstand der Modellstelle `pos` vom Anfang des Teils (Bezugspunkte).
fn x_von(tb: &TeilBau, pos: usize) -> f32 {
    let g = tb.zeichen.iter().filter(|z| z.bis <= pos).count();
    if g == 0 {
        0.0
    } else {
        tb.absatz.grapheme_position(0, g).map_or(tb.breite, |p| p.x)
    }
}

/// Wo ein Merkzettel hängt: ein Punkt hinter der Zeile, das Wort gepunktet unterstrichen.
pub fn zettelliste(
    bau: &Bau,
    a: &Abbildung,
    zettel: &[(usize, Option<Range<usize>>)],
) -> Vec<Strich> {
    let mut aus = Vec::new();
    for (nr, (i, wort)) in zettel.iter().enumerate() {
        let Some(zb) = bau.zeilen.iter().find(|z| z.satz.zeile == *i) else {
            continue;
        };
        let zl = zeilen_lage(zb, a);
        if !zettel[..nr].iter().any(|(j, _)| j == i) {
            let (u, r) = (zl.u_von(zb.satz.x1) + 9.0, 4.0);
            aus.push(Strich::Flaeche {
                ecken: [
                    zl.feld(u - r, 0.0),
                    zl.feld(u, -r),
                    zl.feld(u + r, 0.0),
                    zl.feld(u, r),
                ],
                farbe: stil::BLAU,
            });
        }
        let Some(w) = wort else { continue };
        for tb in &zb.teile {
            let (p0, p1) = (w.start.max(tb.teil.von), w.end.min(tb.teil.bis));
            if p0 >= p1 {
                continue;
            }
            let tl = teil_lage(&zl, tb);
            let y = tb.grundlinie + BEZUG * 0.2;
            aus.push(Strich::Linie {
                von: tl.nach_feld(Point::new(x_von(tb, p0), y)),
                bis: tl.nach_feld(Point::new(x_von(tb, p1), y)),
                farbe: stil::BLAU,
                breite: 1.5,
                gepunktet: true,
            });
        }
    }
    aus
}

/// Markierung (über die Teile der markierten Zeilen) und die überfahrene Zeile.
pub fn auswahlliste(
    bau: &Bau,
    a: &Abbildung,
    auswahl: Option<Auswahl>,
    hover: Option<usize>,
) -> Vec<Strich> {
    let mut aus = Vec::new();
    if let Some(zb) = hover.and_then(|i| bau.zeilen.iter().find(|z| z.satz.zeile == i)) {
        let zl = zeilen_lage(zb, a);
        aus.push(Strich::Flaeche {
            ecken: band(
                &zl,
                zl.u_von(zb.satz.x0),
                zl.u_von(zb.satz.x1),
                zl.abstand * 0.45,
            ),
            farbe: Color {
                a: 0.45,
                ..stil::SCHWEBE
            },
        });
    }
    let Some(a_) = auswahl else {
        return aus;
    };
    let (von, bis) = (a_.anker.min(a_.marke), a_.anker.max(a_.marke));
    if von == bis {
        return aus;
    }
    for zb in &bau.zeilen {
        let i = zb.satz.zeile;
        if i < von.zeile || i > bis.zeile {
            continue;
        }
        let zl = zeilen_lage(zb, a);
        for tb in &zb.teile {
            let p0 = if i == von.zeile { von.pos } else { 0 }.max(tb.teil.von);
            let p1 = if i == bis.zeile { bis.pos } else { usize::MAX }.min(tb.teil.bis);
            if p0 >= p1 {
                continue;
            }
            let (x0, x1) = (x_von(tb, p0), x_von(tb, p1));
            if x1 <= x0 {
                continue;
            }
            let tl = teil_lage(&zl, tb);
            let mitte = zeilenhoehe() / 2.0;
            aus.push(Strich::Flaeche {
                ecken: viereck(
                    &tl,
                    Rectangle::new(
                        Point::new(x0, mitte - BEZUG * 0.6),
                        Size::new(x1 - x0, BEZUG * 1.2),
                    ),
                ),
                farbe: stil::HELLBLAU,
            });
        }
    }
    aus
}

/// Die Schreibmarke (an der Marke der Auswahl), schwebend an ihrer Stelle im Feld.
pub fn markenliste(
    bau: &Bau,
    a: &Abbildung,
    auswahl: Option<Auswahl>,
    schwebend: Option<&Schwebend>,
) -> Vec<Strich> {
    let linie = |von, bis| Strich::Linie {
        von,
        bis,
        farbe: stil::TINTE,
        breite: 1.5,
        gepunktet: false,
    };
    if let Some(s) = schwebend {
        let groesse =
            bau.felder.get(s.feld).map_or(0.02, |f| f.groesse) as f32 * a.bild_hoehe * a.s;
        let (x, y) = a.bruch_zu_feld(s.lage.x0.unwrap_or(0.0), s.lage.y);
        return vec![linie(
            Point::new(x, y - groesse / 2.0),
            Point::new(x, y + groesse / 2.0),
        )];
    }
    auswahl
        .and_then(|au| marke_strecke(bau, a, au.marke))
        .map(|(o, u)| vec![linie(o, u)])
        .unwrap_or_default()
}

/// Tooltip beim Punkt `q`: über einer Zeile ohne Lage „ohne Lage im Foto“.
pub fn tooltip_bei(bau: &Bau, a: &Abbildung, q: Point) -> Option<&'static str> {
    let i = super::treffer::zeile_bei(bau, a, q)?;
    bau.zeilen
        .iter()
        .find(|z| z.satz.zeile == i)
        .filter(|z| z.satz.ohne_lage && !bau.ohne_foto)
        .map(|_| OHNE_LAGE.t())
}

/// Zeichnet einen Tooltip neben dem Zeiger (wie `stil::tooltip`), innerhalb von `feld`.
pub fn tooltip(f: &mut Frame<Renderer>, p: Point, text: &str, feld: Size) {
    let groesse = 12.0;
    let breite = text.chars().count() as f32 * groesse * 0.55 + 16.0;
    let hoehe = groesse + 12.0;
    let x = (p.x + 12.0).min(feld.width - breite - 2.0).max(2.0);
    let y = (p.y + 16.0).min(feld.height - hoehe - 2.0).max(2.0);
    let r = Path::rounded_rectangle(Point::new(x, y), Size::new(breite, hoehe), 4.0.into());
    f.fill(&r, stil::TINTE);
    f.fill_text(Text {
        content: text.to_owned(),
        position: Point::new(x + 8.0, y + hoehe / 2.0),
        color: stil::FLAECHE,
        size: groesse.into(),
        font: stil::SANS,
        align_y: Vertical::Center,
        ..Text::default()
    });
}

/// Zeichnet die Zeichen eines Teils als Umrisse der Schrift, mit der Zeile gedreht und
/// waagerecht gestaucht (Frame-Transformation), aus demselben Absatz, an dem der Treffer
/// misst.
fn teil_malen(f: &mut Frame<Renderer>, tb: &TeilBau, tl: &TeilLage) {
    let buffer = tb.absatz.buffer();
    let mut cache = cosmic_text::SwashCache::new();
    let mut fs = iced::advanced::graphics::text::font_system()
        .write()
        .expect("Schriften");
    f.with_save(|f| {
        let start = tl.nach_feld(Point::new(0.0, 0.0));
        f.translate(Vector::new(start.x, start.y));
        f.rotate(tl.winkel());
        f.scale_nonuniform(Vector::new(tl.sx, tl.k));
        for run in buffer.layout_runs() {
            for g in run.glyphs {
                let Some(l) = tb.laeufe.get(g.metadata) else {
                    continue;
                };
                let farbe = farbe(l);
                let pg = g.physical((0.0, 0.0), 1.0);
                let Some(befehle) = cache.get_outline_commands(fs.raw(), pg.cache_key) else {
                    continue;
                };
                let ox = g.x + g.x_offset;
                let oy = run.line_y + g.y_offset + versatz(l.stil.hoch);
                let p = |x: f32, y: f32| Point::new(x + ox, -y + oy);
                let pfad = Path::new(|b| {
                    for c in befehle {
                        match c {
                            cosmic_text::Command::MoveTo(a) => b.move_to(p(a.x, a.y)),
                            cosmic_text::Command::LineTo(a) => b.line_to(p(a.x, a.y)),
                            cosmic_text::Command::CurveTo(c1, c2, a) => {
                                b.bezier_curve_to(p(c1.x, c1.y), p(c2.x, c2.y), p(a.x, a.y));
                            }
                            cosmic_text::Command::QuadTo(c1, a) => {
                                b.quadratic_curve_to(p(c1.x, c1.y), p(a.x, a.y));
                            }
                            cosmic_text::Command::Close => b.close(),
                        }
                    }
                });
                f.fill(&pfad, farbe);
            }
        }
    });
}

/// Malt die Liste in den Frame.
pub fn malen(f: &mut Frame<Renderer>, bau: &Bau, a: &Abbildung, liste: &[Strich]) {
    let viereck_pfad = |e: &[Point; 4]| {
        Path::new(|b| {
            b.move_to(e[0]);
            b.line_to(e[1]);
            b.line_to(e[2]);
            b.line_to(e[3]);
            b.close();
        })
    };
    for s in liste {
        match s {
            Strich::Flaeche { ecken, farbe } => f.fill(&viereck_pfad(ecken), *farbe),
            Strich::Umriss {
                ecken,
                farbe,
                breite,
            } => f.stroke(
                &viereck_pfad(ecken),
                Stroke::default().with_color(*farbe).with_width(*breite),
            ),
            Strich::Linie {
                von,
                bis,
                farbe,
                breite,
                gepunktet,
            } => {
                let mut st = Stroke::default().with_color(*farbe).with_width(*breite);
                if *gepunktet {
                    st.line_dash = LineDash {
                        segments: &[1.5, 3.0],
                        offset: 0,
                    };
                }
                f.stroke(&Path::line(*von, *bis), st);
            }
            Strich::Schrift {
                text,
                ort,
                groesse,
                farbe,
            } => f.fill_text(Text {
                content: text.clone(),
                position: *ort,
                color: *farbe,
                size: (*groesse).into(),
                font: stil::SANS,
                align_x: iced::advanced::text::Alignment::Right,
                align_y: Vertical::Center,
                ..Text::default()
            }),
            Strich::Teil { zeile, teil } => {
                if let Some(zb) = bau.zeilen.get(*zeile)
                    && let Some(tb) = zb.teile.get(*teil)
                {
                    let zl = zeilen_lage(zb, a);
                    teil_malen(f, tb, &teil_lage(&zl, tb));
                }
            }
        }
    }
}
