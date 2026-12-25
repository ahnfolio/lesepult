//! Rahmen: allgemeines Bauteil für ein Rechteck im Foto mit acht Anfassern an Ecken und
//! Kanten und Ziehen der Innenfläche (Spec „Anpassen“).
//!
//! Das Bauteil kennt nur ein Rechteck `[x0, y0, x1, y1]` in Bild-Bruchteilen; was das
//! Rechteck bedeutet (eine Zeile, ein Bildausschnitt in Task 31), entscheidet der
//! Aufrufer. Während des Ziehens ändert sich nur der Zustand hier ([`RahmenZustand`]);
//! erst beim Loslassen kommt **ein** Ereignis [`RahmenEreignis::RahmenGeaendert`] – so
//! wird ein Ziehen über viele Mausereignisse ein Rückgängig-Schritt über den zentralen
//! Weg. Esc ([`RahmenZustand::abbrechen`]) verwirft das Ziehen. Mit Bildschirmpunkten
//! ([`RahmenZustand::greifen_bei`], [`RahmenZustand::ziehen_bei`]) gilt ein Weg bis zur
//! übergebenen Klick-Schwelle als Klick: kein Ereignis, das Rechteck bleibt.
//!
//! Dazu [`umriss_fertig`]: eine freie Form (⇧ + Nachfahren) ausdünnen und einrahmen.

use iced::mouse;
use iced::widget::canvas::{Frame, Path, Stroke};
use iced::{Color, Point, Size};
use lesepult_kern::unsicher::js_fest;

/// Kantenlänge eines Anfassers in Bildschirmpunkten.
pub const ANFASSER: f32 = 8.0;
/// Kleinste Breite und Höhe eines Rahmens (Bruchteile).
pub const MIN_GROESSE: f64 = 0.002;

/// Was gegriffen ist: ein Anfasser oder die Innenfläche.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Griff {
    Innen,
    Oben,
    Unten,
    Links,
    Rechts,
    ObenLinks,
    ObenRechts,
    UntenLinks,
    UntenRechts,
}

impl Griff {
    /// Welche Kanten der Griff bewegt: (links, oben, rechts, unten).
    fn kanten(self) -> (bool, bool, bool, bool) {
        match self {
            Griff::Innen => (true, true, true, true),
            Griff::Oben => (false, true, false, false),
            Griff::Unten => (false, false, false, true),
            Griff::Links => (true, false, false, false),
            Griff::Rechts => (false, false, true, false),
            Griff::ObenLinks => (true, true, false, false),
            Griff::ObenRechts => (false, true, true, false),
            Griff::UntenLinks => (true, false, false, true),
            Griff::UntenRechts => (false, false, true, true),
        }
    }

    /// Mauszeiger über dem Griff.
    pub fn mauszeiger(self) -> mouse::Interaction {
        match self {
            Griff::Innen => mouse::Interaction::Move,
            Griff::Oben | Griff::Unten => mouse::Interaction::ResizingVertically,
            Griff::Links | Griff::Rechts => mouse::Interaction::ResizingHorizontally,
            Griff::ObenLinks | Griff::UntenRechts => mouse::Interaction::ResizingDiagonallyDown,
            Griff::ObenRechts | Griff::UntenLinks => mouse::Interaction::ResizingDiagonallyUp,
        }
    }
}

/// Ereignis des Rahmens.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RahmenEreignis {
    /// Das Rechteck nach dem Ziehen (geordnet, auf [0, 1] begrenzt, 4 Stellen).
    RahmenGeaendert([f64; 4]),
}

/// Griff am Punkt `p` (Bruchteile); `toleranz` ist die halbe Anfassergröße je Achse in
/// Bruchteilen. Ecken vor Kanten vor Innenfläche; außerhalb `None`.
pub fn griff_bei(k: [f64; 4], p: [f64; 2], toleranz: [f64; 2]) -> Option<Griff> {
    let [x0, y0, x1, y1] = k;
    let [tx, ty] = toleranz;
    let nah = |a: f64, b: f64, t: f64| (a - b).abs() <= t;
    let in_x = p[0] >= x0 - tx && p[0] <= x1 + tx;
    let in_y = p[1] >= y0 - ty && p[1] <= y1 + ty;
    if !(in_x && in_y) {
        return None;
    }
    let (l, r) = (nah(p[0], x0, tx), nah(p[0], x1, tx));
    let (o, u) = (nah(p[1], y0, ty), nah(p[1], y1, ty));
    Some(match (l, r, o, u) {
        (true, _, true, _) => Griff::ObenLinks,
        (_, true, true, _) => Griff::ObenRechts,
        (true, _, _, true) => Griff::UntenLinks,
        (_, true, _, true) => Griff::UntenRechts,
        (true, ..) => Griff::Links,
        (_, true, ..) => Griff::Rechts,
        (_, _, true, _) => Griff::Oben,
        (_, _, _, true) => Griff::Unten,
        _ => Griff::Innen,
    })
}

/// Rechteck geordnet, auf [0, 1] begrenzt, mindestens [`MIN_GROESSE`], 4 Stellen.
pub fn ordnen(k: [f64; 4]) -> [f64; 4] {
    let r = |v: f64| js_fest(v.clamp(0.0, 1.0), 4);
    let (mut x0, mut x1) = (r(k[0].min(k[2])), r(k[0].max(k[2])));
    let (mut y0, mut y1) = (r(k[1].min(k[3])), r(k[1].max(k[3])));
    if x1 - x0 < MIN_GROESSE {
        x1 = r(x0 + MIN_GROESSE);
        x0 = r(x1 - MIN_GROESSE);
    }
    if y1 - y0 < MIN_GROESSE {
        y1 = r(y0 + MIN_GROESSE);
        y0 = r(y1 - MIN_GROESSE);
    }
    [x0, y0, x1, y1]
}

/// Das Rechteck `k`, am Griff um `d` (Bruchteile) gezogen. Die Innenfläche verschiebt
/// ohne die Größe zu ändern und bleibt im Bild. Nur bewegte Kanten werden begrenzt und
/// gerundet; unbewegte bleiben genau wie in `k`. Eine Kante lässt sich nicht über die
/// gegenüberliegende ziehen (sie hält [`MIN_GROESSE`] Abstand).
pub fn gezogen(k: [f64; 4], griff: Griff, d: [f64; 2]) -> [f64; 4] {
    gezogen_min(k, griff, d, MIN_GROESSE)
}

/// Wie [`gezogen`] mit der Mindestgröße `min` (etwa 0,004 für Bildausschnitte).
pub fn gezogen_min(k: [f64; 4], griff: Griff, d: [f64; 2], min: f64) -> [f64; 4] {
    let r = |v: f64| js_fest(v.clamp(0.0, 1.0), 4);
    let d = if griff == Griff::Innen {
        [d[0].clamp(-k[0], 1.0 - k[2]), d[1].clamp(-k[1], 1.0 - k[3])]
    } else {
        d
    };
    let (l, o, re, u) = griff.kanten();
    let bewegt = [
        l && d[0] != 0.0,
        o && d[1] != 0.0,
        re && d[0] != 0.0,
        u && d[1] != 0.0,
    ];
    let mut n = k;
    for (j, dd) in [(0, d[0]), (1, d[1]), (2, d[0]), (3, d[1])] {
        if bewegt[j] {
            n[j] = r(k[j] + dd);
        }
    }
    for (a, b) in [(0, 2), (1, 3)] {
        if bewegt[a] && !bewegt[b] && n[b] - n[a] < min {
            n[a] = r(n[b] - min);
        } else if bewegt[b] && !bewegt[a] && n[b] - n[a] < min {
            n[b] = r(n[a] + min);
        }
    }
    n
}

#[derive(Debug, Clone, Copy)]
struct Zug {
    griff: Griff,
    start: [f64; 2],
    vorher: [f64; 4],
    jetzt: [f64; 4],
    /// Druckpunkt in Bildschirmpunkten und der weiteste Weg davon (Klick-Schwelle).
    start_px: Option<Point>,
    weg: f32,
    /// Bis zu diesem Weg (Bildschirmpunkte) ist es ein Klick.
    klick_weg: f32,
}

impl Zug {
    /// Noch ein Klick (Weg höchstens `klick_weg`)?
    fn klick(&self) -> bool {
        self.start_px.is_some() && self.weg <= self.klick_weg
    }
}

/// Zustand eines Rahmens während des Ziehens (im Zustand eines Canvas).
#[derive(Debug, Default, Clone, Copy)]
pub struct RahmenZustand {
    zug: Option<Zug>,
}

impl RahmenZustand {
    /// Greift das Rechteck `k` bei `p`, wenn dort ein Griff ist (`true`). Ohne
    /// Bildschirmpunkte gilt keine Klick-Schwelle (siehe [`RahmenZustand::greifen_bei`]).
    pub fn greifen(&mut self, k: [f64; 4], p: [f64; 2], toleranz: [f64; 2]) -> bool {
        self.greifen_mit(k, p, toleranz, None, 0.0)
    }

    /// Wie [`RahmenZustand::greifen`], dazu der Druckpunkt `px` in Bildschirmpunkten: Bis
    /// der Weg `klick_weg` (Bildschirmpunkte, beim Foto `KLICK_WEG`) übersteigt,
    /// bleibt das Rechteck, und Loslassen meldet nichts (ein Klick mit leichtem Zittern
    /// schreibt keine Daten).
    pub fn greifen_bei(
        &mut self,
        k: [f64; 4],
        p: [f64; 2],
        toleranz: [f64; 2],
        px: Point,
        klick_weg: f32,
    ) -> bool {
        self.greifen_mit(k, p, toleranz, Some(px), klick_weg)
    }

    fn greifen_mit(
        &mut self,
        k: [f64; 4],
        p: [f64; 2],
        toleranz: [f64; 2],
        start_px: Option<Point>,
        klick_weg: f32,
    ) -> bool {
        match griff_bei(k, p, toleranz) {
            Some(griff) => {
                self.zug = Some(Zug {
                    griff,
                    start: p,
                    vorher: k,
                    jetzt: k,
                    start_px,
                    weg: 0.0,
                    klick_weg,
                });
                true
            }
            None => false,
        }
    }

    /// Zieht zum Punkt `p`; das Rechteck jetzt (ohne Zug `None`).
    pub fn ziehen(&mut self, p: [f64; 2]) -> Option<[f64; 4]> {
        let z = self.zug.as_mut()?;
        z.jetzt = if z.klick() {
            z.vorher
        } else {
            gezogen(z.vorher, z.griff, [p[0] - z.start[0], p[1] - z.start[1]])
        };
        Some(z.jetzt)
    }

    /// Wie [`RahmenZustand::ziehen`], dazu der Punkt `px` in Bildschirmpunkten für die
    /// Klick-Schwelle.
    pub fn ziehen_bei(&mut self, p: [f64; 2], px: Point) -> Option<[f64; 4]> {
        if let Some(z) = self.zug.as_mut()
            && let Some(s) = z.start_px
        {
            z.weg = z.weg.max((px.x - s.x).abs() + (px.y - s.y).abs());
        }
        self.ziehen(p)
    }

    /// Loslassen: [`RahmenEreignis::RahmenGeaendert`], wenn sich das Rechteck geändert hat
    /// (und der Weg mehr als ein Klick war).
    pub fn loslassen(&mut self) -> Option<RahmenEreignis> {
        let z = self.zug.take()?;
        (!z.klick() && z.jetzt != z.vorher).then_some(RahmenEreignis::RahmenGeaendert(z.jetzt))
    }

    /// Esc: Ziehen verwerfen. `true`, wenn gezogen wurde.
    pub fn abbrechen(&mut self) -> bool {
        self.zug.take().is_some()
    }

    pub fn aktiv(&self) -> bool {
        self.zug.is_some()
    }

    /// Das Rechteck während des Ziehens.
    pub fn kasten(&self) -> Option<[f64; 4]> {
        self.zug.map(|z| z.jetzt)
    }

    /// Der gegriffene Griff.
    pub fn griff(&self) -> Option<Griff> {
        self.zug.map(|z| z.griff)
    }
}

/// Mindestabstand zweier Punkte eines Umrisses (Bruchteile der Bildbreite), wie
/// `umrissFertig` (pruefen.html:1081-1088).
pub const UMRISS_ABSTAND: f64 = 0.0025;
/// Kleinste Breite und Höhe eines Rahmens aus ⇧+Ziehen oder ⇧+Nachfahren (Bruchteile,
/// pruefen.html:740, 752).
pub const FORM_MIN: f64 = 0.004;

/// Eine freie Form (⇧ + Nachfahren) fertig machen, wie `umrissFertig`
/// (pruefen.html:1081-1088): Punkte ausdünnen (Abstand zum zuletzt behaltenen mehr als
/// [`UMRISS_ABSTAND`], senkrecht mit `seitenverhaeltnis` = Bildhöhe / Bildbreite
/// gewichtet), auf [0, 1] begrenzen und auf 4 Stellen runden; dazu das umschließende
/// Rechteck. `None` wie in der Web-App bei höchstens 4 Punkten oder einem Rechteck
/// schmaler oder niedriger als [`FORM_MIN`].
pub fn umriss_fertig(
    punkte: &[[f64; 2]],
    seitenverhaeltnis: f64,
) -> Option<([f64; 4], Vec<[f64; 2]>)> {
    if punkte.len() <= 4 {
        return None;
    }
    let mut aus: Vec<[f64; 2]> = Vec::new();
    for q in punkte {
        let weit = aus.last().is_none_or(|l| {
            (q[0] - l[0]).hypot((q[1] - l[1]) * seitenverhaeltnis) > UMRISS_ABSTAND
        });
        if weit {
            aus.push(*q);
        }
    }
    let r = |v: f64| js_fest(v.clamp(0.0, 1.0), 4);
    let umriss: Vec<[f64; 2]> = aus.iter().map(|p| [r(p[0]), r(p[1])]).collect();
    let min = |i: usize| umriss.iter().map(|p| p[i]).fold(f64::INFINITY, f64::min);
    let max = |i: usize| {
        umriss
            .iter()
            .map(|p| p[i])
            .fold(f64::NEG_INFINITY, f64::max)
    };
    let kasten = [min(0), min(1), max(0), max(1)];
    (kasten[2] - kasten[0] > FORM_MIN && kasten[3] - kasten[1] > FORM_MIN)
        .then_some((kasten, umriss))
}

/// Zeichnet den Rahmen: Linie in `farbe`, mit `anfasser` die acht Anfasser (weiß gefüllt).
/// `pt` rechnet Bruchteile in Feldpunkte.
pub fn zeichnen(
    frame: &mut Frame,
    k: [f64; 4],
    pt: &impl Fn(f64, f64) -> Point,
    farbe: Color,
    anfasser: bool,
) {
    let (lo, ru) = (pt(k[0], k[1]), pt(k[2], k[3]));
    frame.stroke(
        &Path::rectangle(lo, Size::new(ru.x - lo.x, ru.y - lo.y)),
        Stroke::default().with_color(farbe).with_width(1.5),
    );
    if !anfasser {
        return;
    }
    let (mx, my) = ((lo.x + ru.x) / 2.0, (lo.y + ru.y) / 2.0);
    for (x, y) in [
        (lo.x, lo.y),
        (mx, lo.y),
        (ru.x, lo.y),
        (lo.x, my),
        (ru.x, my),
        (lo.x, ru.y),
        (mx, ru.y),
        (ru.x, ru.y),
    ] {
        let q = Path::rectangle(
            Point::new(x - ANFASSER / 2.0, y - ANFASSER / 2.0),
            Size::new(ANFASSER, ANFASSER),
        );
        frame.fill(&q, Color::WHITE);
        frame.stroke(&q, Stroke::default().with_color(farbe).with_width(1.5));
    }
}
