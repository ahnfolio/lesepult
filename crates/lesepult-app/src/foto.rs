//! Foto-Ansicht: Ansicht (Zoom, Verschieben, Einpassen), Abbildung für die Zusätze,
//! Zeilenmarkierung, Marken der unsicheren Stellen und die Canvas [`FotoGrund`] (Foto)
//! und [`Foto`] (Markierungen, Maus) darüber.
//!
//! Gespiegelt aus `pruefen.html`: `ansicht = {s, tx, ty}` (Zeile 413), `einpassen`
//! (814–821), `zoom` (822–827), Mausrad (847–852), Ziehen/Klick/⇧+Ziehen/Alt+Klick
//! (853–951), Zeilenmarkierung und Marken in `markiere` (781–808), Spaltenlinien `.stopp`
//! (171–173, 735–744).
//!
//! **Ansicht und Abbildung (R4):** [`FotoAnsicht`] ist der Zustand (`s`, `tx`, `ty`) wie
//! `ansicht` in der Web-App. [`Abbildung`] (aus Task 19) wird daraus mit den Größen von
//! Feld und Bild gebaut ([`FotoAnsicht::abbildung`]) und an die Foto-Ebene der Zusätze
//! gegeben; sie hält keinen eigenen Zustand.
//!
//! **Projektregel:** Marken zeigen nur die Nummer der Stelle, nie eine Lesung.

use iced::mouse;
use iced::widget::canvas::{self, Event, Frame, Geometry, LineCap, LineDash, LineJoin, Path};
use iced::widget::canvas::{Stroke, Text};
use iced::widget::image;
use iced::{Color, Point, Rectangle, Renderer, Size, Theme, Vector, keyboard, window};
use lesepult_kern::bilder;
use lesepult_kern::kurzschrift::ist_kurz_u;
use lesepult_kern::ort::Projekt;
use lesepult_kern::seite::Seite;
use lesepult_kern::unsicher::js_fest;
use serde_json::Value;

use crate::app::{Message, Workspace};
use crate::felder_werkzeug::{self, FelderZustand};
use crate::pruefen::{OffeneSeite, zeile_bei};
use crate::rahmen::{self, RahmenEreignis, RahmenZustand};
use crate::zeilenlage;
use crate::zusaetze::Zusatz;
use crate::zusaetze::kontext::Kontext;
use gestalt::stil;

/// Kleinster Maßstab (`Math.max(0.08, …)`, pruefen.html:823).
pub const ZOOM_MIN: f32 = 0.08;
/// Größter Maßstab (`Math.min(8, …)`, pruefen.html:823).
pub const ZOOM_MAX: f32 = 8.0;
/// Mausrad: Faktor `exp(−Δy · 0,0015)` (pruefen.html:851).
pub const RAD_SCHRITT: f32 = 0.0015;
/// Einpassen: Bildbreite 96 % des Feldes (pruefen.html:816).
pub const EINPASSEN_BREITE: f32 = 0.96;
/// Einpassen: Rand links 2 % (pruefen.html:817).
pub const EINPASSEN_RAND: f32 = 0.02;
/// Einpassen: oben die erste Zeile − 0,04 (pruefen.html:818).
pub const EINPASSEN_OBEN: f64 = 0.04;
/// Bis so viele Bildschirmpunkte Weg ist es ein Klick, darüber Ziehen (pruefen.html:894).
pub const KLICK_WEG: f32 = 4.0;
/// Ein Mausrad-Schritt (Zeile) in Bildschirmpunkten, wie ein Schritt im Browser.
pub const RAD_ZEILE: f32 = 100.0;
/// Schriftgröße der Marken in Bildschirmpunkten, unabhängig vom Zoom (`fsM`,
/// pruefen.html:793).
pub const MARKE_SCHRIFT: f32 = 13.0;

/// Grund hinter dem Foto (Entwurf „Prüfen“).
const FOTO_GRUND: Color = stil::rgb(0x2B2F2D);
/// Gewählte Zeile: `#selL` (pruefen.html:60).
const AUSWAHL_FLAECHE: Color = Color::from_rgba(60.0 / 255.0, 120.0 / 255.0, 245.0 / 255.0, 0.16);
const AUSWAHL_RAND: Color = Color::from_rgba(120.0 / 255.0, 170.0 / 255.0, 1.0, 0.9);
/// Gebogene Zeile (pruefen.html:792).
const KURVE: Color = Color::from_rgba(60.0 / 255.0, 120.0 / 255.0, 245.0 / 255.0, 0.34);
/// Kasten der auf der Spiegelseite überfahrenen Zeile (Task 25g).
const SPIEGEL_HOVER: Color = Color::from_rgba(120.0 / 255.0, 170.0 / 255.0, 1.0, 0.22);
/// Hover-Streifen `#hovL` (pruefen.html:61).
const SCHWEBE_STREIFEN: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.10);
/// Spaltenlinien `#blattL .stopp` (pruefen.html:172).
const STOPP_LINIE: Color = Color::from_rgba(120.0 / 255.0, 170.0 / 255.0, 1.0, 0.75);

/// Ansicht des Fotos wie `ansicht` in `pruefen.html`: `feld = bild · s + (tx, ty)`, mit
/// Bild in Bildpunkten der Arbeitskopie und Feld in Bildschirmpunkten.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FotoAnsicht {
    pub s: f32,
    pub tx: f32,
    pub ty: f32,
}

impl Default for FotoAnsicht {
    fn default() -> Self {
        FotoAnsicht {
            s: 1.0,
            tx: 0.0,
            ty: 0.0,
        }
    }
}

/// Rand um die Seitenfläche beim Einpassen (Anteil ihrer Breite bzw. Höhe, je Seite).
pub const KASTEN_RAND: f64 = 0.02;
/// Deckung der Fläche außerhalb der Seite („Unterlage ausblenden“, Task 25j).
pub const UNTERLAGE_DECKUNG: f32 = 0.85;

/// Farbe, mit der die Unterlage überdeckt wird: `GRUND` mit [`UNTERLAGE_DECKUNG`].
pub fn unterlage_farbe() -> Color {
    Color {
        a: UNTERLAGE_DECKUNG,
        ..stil::GRUND
    }
}

/// Die Rechtecke `(x, y, Breite, Höhe)` von `aussen` ohne `innen` (beide `[x0, y0, x1, y1]`,
/// `innen` auf `aussen` begrenzt): oben, unten, links, rechts; leere fallen weg.
pub fn ohne_kasten(aussen: [f32; 4], innen: [f32; 4]) -> Vec<(f32, f32, f32, f32)> {
    let [ax0, ay0, ax1, ay1] = aussen;
    let ix0 = innen[0].clamp(ax0, ax1);
    let iy0 = innen[1].clamp(ay0, ay1);
    let ix1 = innen[2].clamp(ix0, ax1);
    let iy1 = innen[3].clamp(iy0, ay1);
    [
        (ax0, ay0, ax1, iy0),
        (ax0, iy1, ax1, ay1),
        (ax0, iy0, ix0, iy1),
        (ix1, iy0, ax1, iy1),
    ]
    .into_iter()
    .filter(|(x0, y0, x1, y1)| x1 > x0 && y1 > y0)
    .map(|(x0, y0, x1, y1)| (x0, y0, x1 - x0, y1 - y0))
    .collect()
}

/// Maßstab ohne Teilen durch 0: nicht positiv oder nicht endlich → 1.
fn sicher(s: f32) -> f32 {
    if s > 0.0 && s.is_finite() { s } else { 1.0 }
}

impl FotoAnsicht {
    /// `einpassen()` (pruefen.html:814): Bildbreite 96 % des Feldes, Rand 2 %, oben die
    /// erste Zeile − 0,04 (nie über den oberen Rand hinaus). Ohne Bild- oder Feldbreite
    /// die Grundansicht.
    pub fn einpassen(bild: Size, feld: Size, erste_zeile_y: Option<f64>) -> FotoAnsicht {
        if !(bild.width > 0.0 && feld.width > 0.0) {
            return FotoAnsicht::default();
        }
        let s = feld.width * EINPASSEN_BREITE / bild.width;
        let y0 = erste_zeile_y.map_or(0.0, |y| (y - EINPASSEN_OBEN) * f64::from(bild.height));
        FotoAnsicht {
            s,
            tx: feld.width * EINPASSEN_RAND,
            ty: -(y0.max(0.0) as f32) * s,
        }
    }

    /// Wie [`FotoAnsicht::einpassen`], aber auf die Seitenfläche `kasten` (`[x0, y0, x1, y1]`
    /// in Bruchteilen des Fotos, Task 25j): Das Rechteck samt 2 % Rand je Seite füllt die
    /// Breite, oben der Anfang des Rechtecks, bei bekannter erster Zeile diese − 0,04, wenn
    /// sie tiefer liegt. Ohne (brauchbaren) Kasten wie `einpassen`.
    pub fn einpassen_auf(
        bild: Size,
        feld: Size,
        erste_zeile_y: Option<f64>,
        kasten: Option<[f64; 4]>,
    ) -> FotoAnsicht {
        let Some([x0, y0, x1, y1]) =
            kasten.filter(|k| k.iter().all(|v| v.is_finite()) && k[2] > k[0] && k[3] > k[1])
        else {
            return FotoAnsicht::einpassen(bild, feld, erste_zeile_y);
        };
        if !(bild.width > 0.0 && feld.width > 0.0) {
            return FotoAnsicht::default();
        }
        let (rx, ry) = ((x1 - x0) * KASTEN_RAND, (y1 - y0) * KASTEN_RAND);
        let (x0, y0) = ((x0 - rx).max(0.0), (y0 - ry).max(0.0));
        let x1 = (x1 + rx).min(1.0);
        let breite = (x1 - x0) * f64::from(bild.width);
        let s = (f64::from(feld.width) * f64::from(EINPASSEN_BREITE) / breite) as f32;
        let oben = erste_zeile_y.map_or(y0, |y| y0.max(y - EINPASSEN_OBEN));
        FotoAnsicht {
            s,
            tx: feld.width * EINPASSEN_RAND - (x0 * f64::from(bild.width)) as f32 * s,
            ty: -(oben * f64::from(bild.height)) as f32 * s,
        }
    }

    /// `zoom(f, cx, cy)` (pruefen.html:822): Maßstab mal `faktor`, begrenzt auf 0,08–8;
    /// der Feldpunkt `um` zeigt danach denselben Bildpunkt. Ein unsinniger Faktor (nicht
    /// positiv, nicht endlich) ändert nichts.
    pub fn zoomen(&mut self, faktor: f32, um: Point) {
        if !(faktor > 0.0 && faktor.is_finite()) {
            return;
        }
        let alt = sicher(self.s);
        let s2 = (alt * faktor).clamp(ZOOM_MIN, ZOOM_MAX);
        self.tx = um.x - (um.x - self.tx) * (s2 / alt);
        self.ty = um.y - (um.y - self.ty) * (s2 / alt);
        self.s = s2;
    }

    /// Verschiebt um `v` Bildschirmpunkte.
    pub fn verschieben(&mut self, v: Vector) {
        self.tx += v.x;
        self.ty += v.y;
    }

    /// Zoomfaktor für ein Mausrad mit `delta_y` Bildschirmpunkten (positiv wie im
    /// Browser = nach unten): `exp(−Δy · 0,0015)`.
    pub fn rad_faktor(delta_y: f32) -> f32 {
        (-delta_y * RAD_SCHRITT).exp()
    }

    /// Bildpunkt → Feldpunkt.
    pub fn bild_zu_feld(&self, p: Point) -> Point {
        Point::new(p.x * self.s + self.tx, p.y * self.s + self.ty)
    }

    /// Feldpunkt → Bildpunkt (Maßstab ≤ 0 gilt als 1, siehe [`Abbildung::feld_zu_bild`]).
    pub fn feld_zu_bild(&self, p: Point) -> Point {
        let s = sicher(self.s);
        Point::new((p.x - self.tx) / s, (p.y - self.ty) / s)
    }

    /// Die Abbildung für die Foto-Ebene der Zusätze: diese Ansicht mit den Größen von
    /// Feld und Bild.
    pub fn abbildung(&self, feld: Size, bild: Size) -> Abbildung {
        Abbildung {
            s: self.s,
            tx: self.tx,
            ty: self.ty,
            breite: feld.width,
            hoehe: feld.height,
            bild_breite: bild.width,
            bild_hoehe: bild.height,
        }
    }
}

/// Abbildung vom Foto (Bildpunkte) ins Feld der Ansicht (Bildschirmpunkte):
/// `feld = bild · s + (tx, ty)`. Gebaut aus [`FotoAnsicht::abbildung`]; Bruchteile
/// (0–1, wie `kasten` und `y` in der Seite) rechnen über die Bildgröße.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Abbildung {
    /// Maßstab (Feldpunkte je Bildpunkt).
    pub s: f32,
    pub tx: f32,
    pub ty: f32,
    /// Größe des Feldes.
    pub breite: f32,
    pub hoehe: f32,
    /// Größe des Bildes (Arbeitskopie) in Bildpunkten.
    pub bild_breite: f32,
    pub bild_hoehe: f32,
}

impl Abbildung {
    /// Bildpunkt → Feldpunkt.
    pub fn bild_zu_feld(&self, x: f32, y: f32) -> (f32, f32) {
        (x * self.s + self.tx, y * self.s + self.ty)
    }

    /// Feldpunkt → Bildpunkt. Wächter: Ein Maßstab ≤ 0 (oder nicht endlich) gilt als 1,
    /// es wird nie durch 0 geteilt.
    pub fn feld_zu_bild(&self, x: f32, y: f32) -> (f32, f32) {
        let s = sicher(self.s);
        ((x - self.tx) / s, (y - self.ty) / s)
    }

    /// Bild-Bruchteil (0–1) → Feldpunkt.
    pub fn bruch_zu_feld(&self, x: f64, y: f64) -> (f32, f32) {
        self.bild_zu_feld(
            (x * f64::from(self.bild_breite)) as f32,
            (y * f64::from(self.bild_hoehe)) as f32,
        )
    }

    /// Feldpunkt → Bild-Bruchteil (ohne Bildgröße 0).
    pub fn feld_zu_bruch(&self, x: f32, y: f32) -> (f64, f64) {
        let (bx, by) = self.feld_zu_bild(x, y);
        let teil = |v: f32, g: f32| {
            if g > 0.0 {
                f64::from(v) / f64::from(g)
            } else {
                0.0
            }
        };
        (teil(bx, self.bild_breite), teil(by, self.bild_hoehe))
    }
}

/// Markierung der gewählten Zeile im Foto (Bruchteile des Bildes).
#[derive(Debug, Clone, PartialEq)]
pub enum Markierung {
    /// Waagerechtes Band `x0..x1 × y0..y1` (`#selL`).
    Band { x0: f64, x1: f64, y0: f64, y1: f64 },
    /// Gebogene Zeile: Linie durch `punkte`, so breit wie `breite` (Anteil der Höhe).
    Kurve { punkte: Vec<[f64; 2]>, breite: f64 },
}

/// Höhe der Grundlinie bei `x` (lineare Einschaltung, `glHoehe`, pruefen.html:775).
pub(crate) fn gl_hoehe(gl: &[[f64; 2]], x: f64) -> f64 {
    if x <= gl[0][0] {
        return gl[0][1];
    }
    for w in gl.windows(2) {
        let (a, b) = (w[0], w[1]);
        if x <= b[0] {
            return a[1] + (b[1] - a[1]) * (x - a[0]) / (b[0] - a[0]).max(1e-6);
        }
    }
    gl[gl.len() - 1][1]
}

/// Waagerechter Bereich einer Zeile: ganze Breite, bei `seite_teil` die Hälfte bis bzw.
/// ab dem `bund` (Standard 0,5; pruefen.html:788-789).
pub(crate) fn zeilen_bereich(seite: &Seite, seite_teil: Option<&str>) -> (f64, f64) {
    match seite_teil {
        None => (0.0, 1.0),
        Some(teil) => {
            let bund = seite
                .doc()
                .get("bund")
                .and_then(Value::as_f64)
                .unwrap_or(0.5);
            if teil == "rechts" {
                (bund, 1.0)
            } else {
                (0.0, bund)
            }
        }
    }
}

/// Waagerechter Bereich der Zeile `i` (Task 25a): `x0`/`x1` (die Lage der Zeile), sonst
/// [`zeilen_bereich`] (Hälfte bei `seite_teil`, sonst die ganze Breite); fehlt nur einer
/// der beiden Ränder, gilt dafür der Bereich.
pub fn zeilen_x(seite: &Seite, i: usize) -> (f64, f64) {
    let Some(z) = seite.zeile(i) else {
        return (0.0, 1.0);
    };
    let (a, b) = zeilen_bereich(seite, z.get("seite_teil").and_then(Value::as_str));
    (
        z.get("x0").and_then(Value::as_f64).unwrap_or(a),
        z.get("x1").and_then(Value::as_f64).unwrap_or(b),
    )
}

/// Markierung der Zeile `i` (`markiere`, pruefen.html:786-792): mit `grundlinie` eine
/// Kurve, um Abstand · 0,32 angehoben und Abstand · 0,85 breit; sonst ein Band
/// `y ± Abstand/2`. Waagerecht nur über `x0`…`x1` der Zeile (Task 25a), ohne diese bei
/// `seite_teil` nur bis bzw. ab dem `bund`. Ohne `y` und ohne Grundlinie keine Markierung.
pub fn zeilen_markierung(seite: &Seite, i: usize, abstand: f64) -> Option<Markierung> {
    let z = seite.ansicht(i)?;
    let (x0, x1) = zeilen_x(seite, i);
    if let Some(gl) = z.grundlinie.filter(|g| g.len() >= 2) {
        let mut punkte: Vec<[f64; 2]> = Vec::new();
        if gl[0][0] < x0 {
            punkte.push([x0, gl_hoehe(&gl, x0)]);
        }
        punkte.extend(gl.iter().copied().filter(|p| p[0] >= x0 && p[0] <= x1));
        if gl[gl.len() - 1][0] > x1 {
            punkte.push([x1, gl_hoehe(&gl, x1)]);
        }
        for p in &mut punkte {
            p[1] -= abstand * 0.32;
        }
        return Some(Markierung::Kurve {
            punkte,
            breite: abstand * 0.85,
        });
    }
    let y = z.y?;
    Some(Markierung::Band {
        x0,
        x1,
        y0: y - abstand / 2.0,
        y1: y + abstand / 2.0,
    })
}

/// Marke einer unsicheren Stelle im Foto (Bruchteile des Bildes).
#[derive(Debug, Clone, PartialEq)]
pub struct Marke {
    /// Index der Stelle in `unsicher`.
    pub k: usize,
    /// Text der Marke: nur die Nummer `k + 1`, nie eine Lesung.
    pub nummer: String,
    /// Ankerpunkt: Nummer darüber, bei Marken ohne Kasten der Pfeil unter der Zeile.
    pub ort: [f64; 2],
    /// Kasten der Stelle (⇧+Ziehen), falls gesetzt.
    pub kasten: Option<[f64; 4]>,
    /// Fläche der Marke `[x0, y0, x1, y1]` (Kasten bzw. das Feld um die Stelle).
    pub bereich: [f64; 4],
}

/// Marken der unsicheren Stellen in Zeile `i` (`markiere`, pruefen.html:794-797):
/// Kurzschrift-Stellen nicht (die zeigt der Zusatz Bildausschnitte). Mit Kasten steht die
/// Marke an seiner Ecke + 0,005; sonst bei `x − 0,01`, oben `y − Abstand · 0,45`, Feld
/// 0,09 breit und Abstand · 0,9 hoch. Stellen ohne `x` und ohne Kasten haben keine Marke.
pub fn marken(seite: &Seite, i: usize, abstand: f64) -> Vec<Marke> {
    let Some(z) = seite.zeile(i) else {
        return Vec::new();
    };
    let y = z.get("y").and_then(Value::as_f64);
    let liste = z.get("unsicher").and_then(Value::as_array);
    let mut aus = Vec::new();
    let kurz = lesepult_kern::kurzschrift::kurz_eintraege(z);
    for (k, u) in liste.into_iter().flatten().enumerate() {
        let Some(u) = u.as_object() else { continue };
        if ist_kurz_u(u) || kurz.get(k).copied().unwrap_or(false) {
            continue;
        }
        let kasten = u.get("kasten").and_then(Value::as_array).and_then(|a| {
            let w: Vec<f64> = a.iter().filter_map(Value::as_f64).collect();
            (w.len() == 4).then(|| [w[0], w[1], w[2], w[3]])
        });
        let nummer = (k + 1).to_string();
        if let Some(kasten) = kasten {
            aus.push(Marke {
                k,
                nummer,
                ort: [kasten[0] + 0.005, kasten[1]],
                kasten: Some(kasten),
                bereich: kasten,
            });
            continue;
        }
        let (Some(x), Some(y)) = (u.get("x").and_then(Value::as_f64), y) else {
            continue;
        };
        let oben = y - abstand * 0.45;
        aus.push(Marke {
            k,
            nummer,
            ort: [x - 0.01, oben],
            kasten: None,
            bereich: [x - 0.01, oben, x + 0.08, oben + abstand * 0.9],
        });
    }
    aus
}

/// Zustand des Foto-Canvas (Ziehen, Rahmen, Hover, gehaltene Tasten).
#[derive(Debug, Default)]
pub struct FotoZustand {
    tasten: keyboard::Modifiers,
    ziehen: Option<Ziehen>,
    /// ⇧+Ziehen: Anfang und aktueller Punkt in Bild-Bruchteilen.
    rahmen: Option<([f64; 2], [f64; 2])>,
    /// ⇧ + Nachfahren: alle Punkte des Zugs mit ⇧ (Bild-Bruchteile).
    spur: Vec<[f64; 2]>,
    /// Zug an einem Anfasser eines Zusatz-Rahmens ([`Zusatz::foto_anpassen`]).
    anpassen: Option<AnpassenZug>,
    hover: Option<usize>,
    /// Werkzeug „Lage“: der gezogene Zeilenkasten ([`crate::rahmen`]) und seine Zeile.
    lage_zug: RahmenZustand,
    lage_zeile: Option<usize>,
    /// Werkzeug „Lage“, Alt+Ziehen: Anfang im Feld, Anfang und aktueller Punkt (Bruchteile).
    lage_neu: Option<(Point, [f64; 2], [f64; 2])>,
    /// Werkzeug „Lage“, Cmd/Strg über einem Kasten: Zeile und x der Trennlinie.
    teil_vorschau: Option<(usize, f64)>,
    /// Werkzeug „Felder“ (Task 25d, siehe [`crate::felder_werkzeug`]).
    felder: FelderZustand,
}

/// Zug an einem Anfasser eines Zusatz-Rahmens: Zusatz (Index), Griff, Druckpunkt
/// (Bruchteile und Bildschirmpunkte), weitester Weg (Klick-Schwelle [`KLICK_WEG`]).
#[derive(Debug, Clone, Copy)]
struct AnpassenZug {
    zusatz: usize,
    griff: rahmen::Griff,
    start: [f64; 2],
    start_px: Point,
    weg: f32,
}

/// Ist der Zug mit ⇧ ein nachgefahrener Umriss (freie Form) statt eines Rechtecks? Ja, wenn
/// er mehr als 4 Punkte hat und nahe am Anfang endet (Abstand Anfang–Ende kleiner als die
/// halbe Diagonale des umschließenden Rechtecks); ein Rechteck zieht man dagegen von
/// Ecke zu Ecke.
pub fn ist_umriss(punkte: &[[f64; 2]]) -> bool {
    if punkte.len() <= 4 {
        return false;
    }
    let (a, e) = (punkte[0], punkte[punkte.len() - 1]);
    let min = |i: usize| punkte.iter().map(|p| p[i]).fold(f64::INFINITY, f64::min);
    let max = |i: usize| {
        punkte
            .iter()
            .map(|p| p[i])
            .fold(f64::NEG_INFINITY, f64::max)
    };
    let diagonale = (max(0) - min(0)).hypot(max(1) - min(1));
    diagonale > 0.0 && (e[0] - a[0]).hypot(e[1] - a[1]) < diagonale / 2.0
}

#[derive(Debug, Clone, Copy)]
struct Ziehen {
    start: Point,
    /// Bis hierher ist die Verschiebung schon gemeldet.
    gemeldet: Point,
    weg: f32,
}

/// Das Foto der offenen Seite als Canvas: Bild, Spaltenlinien, Zeilenmarkierung,
/// Hover-Streifen, Marken, danach die Foto-Ebenen der Zusätze.
///
/// Ereignisse → `FotoZoom` (Mausrad), `FotoVerschieben` (Ziehen, waagerechtes Rad),
/// `FotoKlick` (Klick, Bruchteile), `FotoSpalte` (Alt+Klick), `FotoRahmen` (⇧+Ziehen),
/// `FotoFeld` (neue Größe des Feldes).
pub struct Foto<'a> {
    pub offen: &'a OffeneSeite,
    pub zusaetze: &'a [Box<dyn Zusatz>],
    pub kontext: Kontext<'a>,
    /// Skalierungsfaktor des Fensters (Pixel-Deltas des Mausrads, [`rad_delta`]).
    pub skalierung: f32,
    /// Werkzeug „Lage“ an (Task 25a, siehe [`crate::zeilenlage`]).
    pub lage: bool,
    /// Werkzeug „Felder“ an (Task 25d, siehe [`crate::felder_werkzeug`]).
    pub felder: bool,
}

impl<'a> Foto<'a> {
    pub fn neu(
        offen: &'a OffeneSeite,
        zusaetze: &'a [Box<dyn Zusatz>],
        projekt: &'a Projekt,
        workspace: Workspace,
    ) -> Foto<'a> {
        Foto {
            offen,
            zusaetze,
            kontext: Kontext {
                projekt,
                seite: Some(offen),
                workspace,
            },
            skalierung: 1.0,
            lage: false,
            felder: false,
        }
    }

    /// Mit Werkzeug „Felder“ (an/aus).
    pub fn mit_felder(mut self, felder: bool) -> Foto<'a> {
        self.felder = felder;
        self
    }

    /// Wirkt das Werkzeug „Lage“? Nicht, solange eine Vorschau der Erkennung steht (die
    /// Seite soll sich dann nur über „Übernehmen“ ändern).
    fn lage_an(&self) -> bool {
        self.lage && self.offen.felder_vorschau.is_none()
    }

    /// Wirkt das Werkzeug „Felder“? (wie [`Foto::lage_an`])
    fn felder_an(&self) -> bool {
        self.felder && self.offen.felder_vorschau.is_none()
    }

    /// Mit Werkzeug „Lage“ (an/aus).
    pub fn mit_lage(mut self, lage: bool) -> Foto<'a> {
        self.lage = lage;
        self
    }

    /// Halbe Anfassergröße je Achse in Bruchteilen (für [`crate::rahmen::griff_bei`]).
    fn toleranz(&self) -> [f64; 2] {
        let Some(g) = self.bildgroesse() else {
            return [0.0, 0.0];
        };
        let s = f64::from(sicher(self.offen.ansicht.s));
        let halb = f64::from(rahmen::ANFASSER) / 2.0 + 1.0;
        [
            halb / (s * f64::from(g.width)),
            halb / (s * f64::from(g.height)),
        ]
    }

    /// Werkzeug „Lage“: Maustaste gedrückt bei `b` (Bruchteile), Feldpunkt `p`. `None`:
    /// kein Ziel des Werkzeugs, das Foto wird wie sonst verschoben.
    fn lage_druck(
        &self,
        z: &mut FotoZustand,
        p: Point,
        b: [f64; 2],
    ) -> Option<canvas::Action<Message>> {
        let seite = &self.offen.seite;
        if z.tasten.alt() {
            z.lage_neu = Some((p, b, b));
            return Some(canvas::Action::request_redraw().and_capture());
        }
        if z.tasten.command() {
            let i = zeilenlage::kasten_bei(seite, b)?;
            return Some(
                canvas::Action::publish(Message::LageTeilen { zeile: i, x: b[0] }).and_capture(),
            );
        }
        let tol = self.toleranz();
        if let Some(i) = self.offen.auswahl
            && let Some(k) = zeilenlage::zeilenkasten(seite, i)
            && z.lage_zug.greifen_bei(k, b, tol, p, KLICK_WEG)
        {
            z.lage_zeile = Some(i);
            return Some(canvas::Action::request_redraw().and_capture());
        }
        let i = zeilenlage::kasten_bei(seite, b)?;
        let k = zeilenlage::zeilenkasten(seite, i)?;
        z.lage_zug.greifen_bei(k, b, tol, p, KLICK_WEG);
        z.lage_zeile = Some(i);
        Some(canvas::Action::publish(Message::ZeileWaehlen(Some(i))).and_capture())
    }

    /// Mit dem Skalierungsfaktor des Fensters.
    pub fn skaliert(mut self, skalierung: f32) -> Foto<'a> {
        self.skalierung = skalierung;
        self
    }

    fn bildgroesse(&self) -> Option<Size> {
        self.offen
            .bild
            .as_ref()
            .map(|(_, w, h)| Size::new(*w as f32, *h as f32))
    }

    /// Feldpunkt → Bild-Bruchteil (ohne Bild `None`).
    fn bruch(&self, p: Point) -> Option<[f64; 2]> {
        let g = self.bildgroesse()?;
        let b = self.offen.ansicht.feld_zu_bild(p);
        Some([
            f64::from(b.x) / f64::from(g.width),
            f64::from(b.y) / f64::from(g.height),
        ])
    }
}

/// Mausrad wie `deltaX`/`deltaY` im Browser (positiv = nach rechts/unten, in
/// CSS-Punkten): Zeilen mal [`RAD_ZEILE`]; Pixel kommen vom System in Gerätepixeln und
/// werden durch den Skalierungsfaktor geteilt (Retina wie die Web-App). Ein unsinniger
/// Faktor (nicht positiv, nicht endlich) gilt als 1.
pub fn rad_delta(delta: mouse::ScrollDelta, skalierung: f32) -> (f32, f32) {
    match delta {
        mouse::ScrollDelta::Lines { x, y } => (-x * RAD_ZEILE, -y * RAD_ZEILE),
        mouse::ScrollDelta::Pixels { x, y } => {
            let f = sicher(skalierung);
            (-x / f, -y / f)
        }
    }
}

/// Rahmen aus zwei Punkten: geordnet, auf 0–1 geklemmt, 4 Stellen
/// (pruefen.html:918).
pub(crate) fn rahmen_aus(a: [f64; 2], b: [f64; 2]) -> [f64; 4] {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[0].max(b[0]),
        a[1].max(b[1]),
    ]
    .map(|v| js_fest(v.clamp(0.0, 1.0), 4))
}

/// Untere Ebene der Foto-Ansicht: Grund und Foto. Eigenes Canvas unter [`Foto`], weil
/// iced_wgpu in einer Ebene Bilder nach den Flächen zeichnet; im selben Canvas läge das
/// Foto über Zeilenmarkierung, Marken und Spaltenlinien.
pub struct FotoGrund<'a>(pub &'a OffeneSeite);

impl canvas::Program<Message> for FotoGrund<'_> {
    type State = ();

    fn draw(
        &self,
        _z: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), FOTO_GRUND);
        let o = self.0;
        if let Some((handle, w, h)) = &o.bild {
            let a = o
                .ansicht
                .abbildung(bounds.size(), Size::new(*w as f32, *h as f32));
            let s = o.ansicht.s;
            let bild = match (&o.kontrast_bild, o.kontrast) {
                (Some(k), true) => k.clone(),
                _ => handle.clone(),
            };
            frame.draw_image(
                Rectangle::new(
                    Point::new(a.tx, a.ty),
                    Size::new(*w as f32 * s, *h as f32 * s),
                ),
                canvas::Image::new(bild).filter_method(image::FilterMethod::Linear),
            );
        }
        vec![frame.into_geometry()]
    }
}

/// Mittlere Ebene der Foto-Ansicht (Task 25j): überdeckt im Foto alles außerhalb der
/// Seitenfläche (Tisch, Tuch, Nachbarseiten) blass; darüber liegen die Markierungen. Das
/// Foto selbst bleibt ganz, nur die Darstellung ändert sich.
pub struct FotoUnterlage<'a>(pub &'a OffeneSeite);

impl canvas::Program<Message> for FotoUnterlage<'_> {
    type State = ();

    fn draw(
        &self,
        _z: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let o = self.0;
        let (Some(k), Some((_, w, h))) = (o.flaeche_sichtbar(), &o.bild) else {
            return Vec::new();
        };
        let a = o
            .ansicht
            .abbildung(bounds.size(), Size::new(*w as f32, *h as f32));
        let (x0, y0) = a.bruch_zu_feld(k[0], k[1]);
        let (x1, y1) = a.bruch_zu_feld(k[2], k[3]);
        let (bx0, by0) = a.bruch_zu_feld(0.0, 0.0);
        let (bx1, by1) = a.bruch_zu_feld(1.0, 1.0);
        let mut frame = Frame::new(renderer, bounds.size());
        for (x, y, br, ho) in ohne_kasten([bx0, by0, bx1, by1], [x0, y0, x1, y1]) {
            frame.fill_rectangle(Point::new(x, y), Size::new(br, ho), unterlage_farbe());
        }
        vec![frame.into_geometry()]
    }
}

impl canvas::Program<Message> for Foto<'_> {
    type State = FotoZustand;

    fn update(
        &self,
        z: &mut FotoZustand,
        ereignis: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        let im_feld = |p: Point| Point::new(p.x - bounds.x, p.y - bounds.y);
        match ereignis {
            Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => {
                z.tasten = *m;
                if !m.command() && z.teil_vorschau.take().is_some() {
                    return Some(canvas::Action::request_redraw());
                }
                None
            }
            // Esc bricht das Ziehen des Werkzeugs „Lage“ ab (und geht nicht an die App).
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Escape),
                ..
            }) if z.lage_zug.aktiv()
                || z.lage_neu.is_some()
                || z.felder.aktiv()
                || z.anpassen.is_some() =>
            {
                // Ein Zug am Rahmen eines Zusatzes geht zurück an den Anfang.
                if let Some(a) = z.anpassen.take()
                    && let Some(m) = self
                        .zusaetze
                        .get(a.zusatz)
                        .and_then(|zs| zs.foto_ziehen(a.griff, [0.0, 0.0]))
                {
                    return Some(canvas::Action::publish(m).and_capture());
                }
                z.lage_zug.abbrechen();
                z.lage_zeile = None;
                z.lage_neu = None;
                z.felder.abbrechen();
                Some(canvas::Action::request_redraw().and_capture())
            }
            Event::Window(window::Event::RedrawRequested(_)) => (self.offen.feld
                != Some(bounds.size()))
            .then(|| canvas::Action::publish(Message::FotoFeld(bounds.size()))),
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                let p = cursor.position_in(bounds)?;
                let (dx, dy) = rad_delta(*delta, self.skalierung);
                let n = if dx.abs() > dy.abs() {
                    Message::FotoVerschieben(Vector::new(-dx, 0.0))
                } else {
                    Message::FotoZoom {
                        faktor: FotoAnsicht::rad_faktor(dy),
                        um: p,
                    }
                };
                Some(canvas::Action::publish(n).and_capture())
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let p = cursor.position_in(bounds)?;
                if z.tasten.shift() {
                    let b = self.bruch(p)?;
                    z.rahmen = Some((b, b));
                    z.spur = vec![b];
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                // Anfasser eines Rahmens, den ein Zusatz gerade anpassen lässt.
                if let Some(b) = self.bruch(p) {
                    let tol = self.toleranz();
                    let gegriffen = self.zusaetze.iter().enumerate().find_map(|(i, zs)| {
                        let k = zs.foto_anpassen(&self.kontext)?;
                        Some((i, rahmen::griff_bei(k, b, tol)?))
                    });
                    if let Some((zusatz, griff)) = gegriffen {
                        z.anpassen = Some(AnpassenZug {
                            zusatz,
                            griff,
                            start: b,
                            start_px: p,
                            weg: 0.0,
                        });
                        return Some(canvas::Action::request_redraw().and_capture());
                    }
                }
                if self.lage_an()
                    && let Some(b) = self.bruch(p)
                    && let Some(a) = self.lage_druck(z, p, b)
                {
                    return Some(a);
                }
                if self.felder_an()
                    && let Some(b) = self.bruch(p)
                    && let Some(a) = felder_werkzeug::druck(
                        self.offen,
                        &mut z.felder,
                        z.tasten.alt(),
                        p,
                        b,
                        self.toleranz(),
                    )
                {
                    return Some(a);
                }
                z.ziehen = Some(Ziehen {
                    start: p,
                    gemeldet: p,
                    weg: 0.0,
                });
                Some(canvas::Action::capture())
            }
            // Werkzeug „Felder“: Rechtsklick öffnet das Kontextmenü des Feldes.
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) if self.felder_an() => {
                let p = cursor.position_in(bounds)?;
                let b = self.bruch(p)?;
                felder_werkzeug::rechtsklick(self.offen, p, b)
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                let p = im_feld(*position);
                if let Some(a) = &mut z.anpassen {
                    let b = self.bruch(p)?;
                    a.weg = a
                        .weg
                        .max((p.x - a.start_px.x).abs() + (p.y - a.start_px.y).abs());
                    if a.weg <= KLICK_WEG {
                        return None;
                    }
                    let weg = [b[0] - a.start[0], b[1] - a.start[1]];
                    let m = self.zusaetze.get(a.zusatz)?.foto_ziehen(a.griff, weg)?;
                    return Some(canvas::Action::publish(m));
                }
                if z.felder.aktiv() {
                    let b = self.bruch(p)?;
                    return felder_werkzeug::bewegen(&mut z.felder, p, b);
                }
                if z.lage_zug.aktiv() {
                    let b = self.bruch(p)?;
                    z.lage_zug.ziehen_bei(b, p);
                    return Some(canvas::Action::request_redraw());
                }
                if let Some((start, a, _)) = z.lage_neu {
                    let b = self.bruch(p)?;
                    z.lage_neu = Some((start, a, b));
                    return Some(canvas::Action::request_redraw());
                }
                if self.lage_an() && z.tasten.command() {
                    let vorschau = cursor.position_in(bounds).and_then(|q| {
                        let b = self.bruch(q)?;
                        Some((zeilenlage::kasten_bei(&self.offen.seite, b)?, b[0]))
                    });
                    if vorschau != z.teil_vorschau {
                        z.teil_vorschau = vorschau;
                        return Some(canvas::Action::request_redraw());
                    }
                }
                if let Some((a, _)) = z.rahmen {
                    let b = self.bruch(p)?;
                    z.rahmen = Some((a, b));
                    z.spur.push(b);
                    return Some(canvas::Action::request_redraw());
                }
                if let Some(zg) = &mut z.ziehen {
                    let d = p - zg.start;
                    zg.weg = zg.weg.max(d.x.abs() + d.y.abs());
                    if zg.weg > KLICK_WEG {
                        let schritt = p - zg.gemeldet;
                        zg.gemeldet = p;
                        return Some(canvas::Action::publish(Message::FotoVerschieben(schritt)));
                    }
                    return None;
                }
                let hover = cursor.position_in(bounds).and_then(|p| {
                    let [_, y] = self.bruch(p)?;
                    zeile_bei(&self.offen.seite, y, self.offen.abstand())
                });
                if hover != z.hover {
                    z.hover = hover;
                    return Some(canvas::Action::request_redraw());
                }
                None
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if let Some(a) = z.anpassen.take() {
                    if a.weg <= KLICK_WEG {
                        return Some(canvas::Action::request_redraw());
                    }
                    return Some(
                        match self
                            .zusaetze
                            .get(a.zusatz)
                            .and_then(|zs| zs.foto_ziehen_ende())
                        {
                            Some(m) => canvas::Action::publish(m),
                            None => canvas::Action::request_redraw(),
                        },
                    );
                }
                if z.felder.aktiv() {
                    let p = cursor.position().map(im_feld);
                    let b = p.and_then(|p| self.bruch(p));
                    return felder_werkzeug::loslassen(&mut z.felder, p, b);
                }
                if z.lage_zug.aktiv() {
                    let zeile = z.lage_zeile.take();
                    return Some(match (z.lage_zug.loslassen(), zeile) {
                        (Some(RahmenEreignis::RahmenGeaendert(kasten)), Some(zeile)) => {
                            canvas::Action::publish(Message::LageGeaendert { zeile, kasten })
                        }
                        _ => canvas::Action::request_redraw(),
                    });
                }
                if let Some((start, a, b)) = z.lage_neu.take() {
                    let p = cursor.position().map(im_feld).unwrap_or(start);
                    let d = p - start;
                    if d.x.abs() + d.y.abs() <= KLICK_WEG {
                        // Alt+Klick ohne Ziehen: Spaltenanfang wie sonst.
                        return Some(canvas::Action::publish(Message::FotoSpalte(a[0])));
                    }
                    let ende = self.bruch(p).unwrap_or(b);
                    return Some(canvas::Action::publish(Message::LageNeu(rahmen_aus(
                        a, ende,
                    ))));
                }
                if let Some((a, b)) = z.rahmen.take() {
                    let ende = cursor
                        .position()
                        .and_then(|p| self.bruch(im_feld(p)))
                        .unwrap_or(b);
                    let mut spur = std::mem::take(&mut z.spur);
                    if spur.last() != Some(&ende) {
                        spur.push(ende);
                    }
                    // ⇧ + Nachfahren: freie Form; sonst ⇧+Ziehen: Rechteck.
                    if ist_umriss(&spur) {
                        return Some(canvas::Action::publish(Message::FotoUmriss(spur)));
                    }
                    return Some(canvas::Action::publish(Message::FotoRahmen(rahmen_aus(
                        a, ende,
                    ))));
                }
                let zg = z.ziehen.take()?;
                let feld_klick = z.felder.klick_nehmen();
                if zg.weg > KLICK_WEG {
                    z.felder.loeschen_nehmen();
                    return Some(canvas::Action::request_redraw());
                }
                // Task 25o: „Löschen“ – der Klick trifft Zeile oder Feld.
                if z.felder.loeschen_nehmen() {
                    let p = cursor.position().map(im_feld).unwrap_or(zg.start);
                    return Some(canvas::Action::publish(Message::Feld(
                        felder_werkzeug::FeldNachricht::LoeschenBei(self.bruch(p)?),
                    )));
                }
                // Werkzeug „Felder“: ein Klick wählt das Feld darunter (bzw. keins).
                if let Some(f) = feld_klick {
                    return Some(canvas::Action::publish(Message::Feld(
                        felder_werkzeug::FeldNachricht::Waehlen(f),
                    )));
                }
                let p = cursor.position().map(im_feld).unwrap_or(zg.start);
                let [x, y] = self.bruch(p)?;
                let n = if z.tasten.alt() {
                    Message::FotoSpalte(x)
                } else {
                    Message::FotoKlick([x, y])
                };
                Some(canvas::Action::publish(n))
            }
            Event::Mouse(mouse::Event::CursorLeft) => {
                z.hover.take().map(|_| canvas::Action::request_redraw())
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        z: &FotoZustand,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let Some(groesse) = self.bildgroesse() else {
            return vec![frame.into_geometry()];
        };
        let o = self.offen;
        let a = o.ansicht.abbildung(bounds.size(), groesse);
        let s = o.ansicht.s;
        let abstand = o.abstand();
        let pt = |x: f64, y: f64| {
            let (fx, fy) = a.bruch_zu_feld(x, y);
            Point::new(fx, fy)
        };
        let hoehe = |anteil: f64| (anteil * f64::from(groesse.height)) as f32 * s;

        if o.marken {
            spaltenlinien(&mut frame, &o.seite, &pt);
        }
        // Hover-Streifen über die ganze Breite (nicht für die gewählte Zeile).
        if let Some(i) = z.hover.filter(|i| Some(*i) != o.auswahl)
            && let Some(y) = o.seite.ansicht(i).and_then(|z| z.y)
        {
            let oben = pt(0.0, y - abstand / 2.0);
            frame.fill_rectangle(
                oben,
                Size::new(groesse.width * s, hoehe(abstand)),
                SCHWEBE_STREIFEN,
            );
        }
        // Task 25g: die auf der Spiegelseite überfahrene Zeile, ihr Kasten hervorgehoben.
        if let Some(i) = o.spiegel_hover
            && let Some(k) = zeilenlage::zeilenkasten(&o.seite, i)
        {
            let (lo, ru) = (pt(k[0], k[1]), pt(k[2], k[3]));
            let r = Path::rectangle(lo, Size::new(ru.x - lo.x, ru.y - lo.y));
            frame.fill(&r, SPIEGEL_HOVER);
            frame.stroke(
                &r,
                Stroke::default().with_color(AUSWAHL_RAND).with_width(1.5),
            );
        }
        if o.marken
            && let Some(i) = o.auswahl
        {
            match zeilen_markierung(&o.seite, i, abstand) {
                Some(Markierung::Band { x0, x1, y0, y1 }) => {
                    let (lo, ru) = (pt(x0, y0), pt(x1, y1));
                    let groesse = Size::new(ru.x - lo.x, ru.y - lo.y);
                    frame.fill_rectangle(lo, groesse, AUSWAHL_FLAECHE);
                    let rand = (4.0 * s).max(1.0);
                    frame.fill_rectangle(lo, Size::new(rand, groesse.height), AUSWAHL_RAND);
                    frame.fill_rectangle(
                        Point::new(ru.x - rand, lo.y),
                        Size::new(rand, groesse.height),
                        AUSWAHL_RAND,
                    );
                }
                Some(Markierung::Kurve { punkte, breite }) => {
                    let linie = Path::new(|b| {
                        for (j, p) in punkte.iter().enumerate() {
                            if j == 0 {
                                b.move_to(pt(p[0], p[1]));
                            } else {
                                b.line_to(pt(p[0], p[1]));
                            }
                        }
                    });
                    frame.stroke(
                        &linie,
                        Stroke::default()
                            .with_color(KURVE)
                            .with_width(hoehe(breite))
                            .with_line_cap(LineCap::Round)
                            .with_line_join(LineJoin::Round),
                    );
                }
                None => {}
            }
            for m in marken(&o.seite, i, abstand) {
                marke_zeichnen(&mut frame, &m, o.stelle == Some(m.k), &pt);
            }
        }
        if o.marken {
            for zusatz in self.zusaetze {
                zusatz.foto_ebene(&self.kontext, &mut frame, &a);
            }
        }
        if self.lage_an() {
            lage_zeichnen(&mut frame, o, z, &pt);
        }
        if self.felder_an() {
            felder_werkzeug::zeichnen(&mut frame, o, &z.felder, &pt);
        }
        crate::layout_vorschau::zeichnen(&mut frame, o, &pt);
        // ⇧ + Nachfahren: die Spur als Linie.
        if z.rahmen.is_some() && ist_umriss(&z.spur) {
            let spur = Path::new(|b| {
                b.move_to(pt(z.spur[0][0], z.spur[0][1]));
                for q in &z.spur[1..] {
                    b.line_to(pt(q[0], q[1]));
                }
            });
            frame.stroke(
                &spur,
                Stroke::default()
                    .with_color(stil::BERNSTEIN_PUNKT)
                    .with_width(2.0),
            );
        }
        // ⇧+Ziehen: neuer Rahmen gestrichelt (`.kasten.neu`).
        else if let Some((p, q)) = z.rahmen {
            let k = rahmen_aus(p, q);
            let (lo, ru) = (pt(k[0], k[1]), pt(k[2], k[3]));
            frame.stroke(
                &Path::rectangle(lo, Size::new(ru.x - lo.x, ru.y - lo.y)),
                Stroke {
                    line_dash: LineDash {
                        segments: &[5.0, 3.0],
                        offset: 0,
                    },
                    ..Stroke::default()
                        .with_color(stil::BERNSTEIN_PUNKT)
                        .with_width(2.0)
                },
            );
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        z: &FotoZustand,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if z.rahmen.is_some() {
            return mouse::Interaction::Crosshair;
        }
        if let Some(a) = &z.anpassen {
            return a.griff.mauszeiger();
        }
        if !z.tasten.shift()
            && let Some(b) = cursor.position_in(bounds).and_then(|p| self.bruch(p))
            && let Some(g) = self.zusaetze.iter().find_map(|zs| {
                rahmen::griff_bei(zs.foto_anpassen(&self.kontext)?, b, self.toleranz())
            })
        {
            return g.mauszeiger();
        }
        if z.ziehen.is_some_and(|zg| zg.weg > KLICK_WEG) {
            return mouse::Interaction::Grabbing;
        }
        if let Some(g) = z.lage_zug.griff() {
            return g.mauszeiger();
        }
        if z.lage_neu.is_some() || z.felder.zieht_neu() {
            return mouse::Interaction::Crosshair;
        }
        if let Some(g) = z.felder.griff() {
            return g.mauszeiger();
        }
        if !cursor.is_over(bounds) {
            return mouse::Interaction::default();
        }
        if self.felder_an()
            && let Some(b) = cursor.position_in(bounds).and_then(|p| self.bruch(p))
            && let Some(m) =
                felder_werkzeug::mauszeiger(self.offen, z.tasten.alt(), b, self.toleranz())
        {
            return m;
        }
        if self.lage_an()
            && let Some(b) = cursor.position_in(bounds).and_then(|p| self.bruch(p))
        {
            if z.tasten.alt() {
                return mouse::Interaction::Crosshair;
            }
            let seite = &self.offen.seite;
            if z.tasten.command() && zeilenlage::kasten_bei(seite, b).is_some() {
                return mouse::Interaction::Text;
            }
            if let Some(g) = self
                .offen
                .auswahl
                .and_then(|i| zeilenlage::zeilenkasten(seite, i))
                .and_then(|k| rahmen::griff_bei(k, b, self.toleranz()))
            {
                return g.mauszeiger();
            }
            if zeilenlage::kasten_bei(seite, b).is_some() {
                return mouse::Interaction::Pointer;
            }
        }
        if z.tasten.shift() {
            mouse::Interaction::Crosshair
        } else {
            mouse::Interaction::Grab
        }
    }
}

/// Werkzeug „Lage“: alle Zeilenkästen blass, der gewählte (bzw. gezogene) mit Anfassern,
/// ein neuer Kasten (Alt+Ziehen) gestrichelt, mit Cmd/Strg die Trennlinie zur Vorschau.
fn lage_zeichnen(
    frame: &mut Frame,
    o: &OffeneSeite,
    z: &FotoZustand,
    pt: &impl Fn(f64, f64) -> Point,
) {
    let blass = Color {
        a: 0.45,
        ..stil::HELLBLAU
    };
    let gezogen = z.lage_zug.kasten().zip(z.lage_zeile);
    // Task 25o: auch die Felder sind zu sehen, dünn (anfassen: Taste f)
    for f in lesepult_kern::felder::felder(&o.seite) {
        felder_werkzeug::umriss(frame, f.kasten, pt, felder_werkzeug::ZEILE_DUENN, 1.5);
    }
    // Task 25d: Mit mehreren Feldern trägt jeder Kasten die Nummer des Feldes seiner Zeile.
    let feld_von = (lesepult_kern::felder::felder(&o.seite).len() > 1)
        .then(|| felder_werkzeug::feld_je_zeile(&o.seite));
    for (i, k) in zeilenlage::zeilenkaesten(&o.seite) {
        // links vor dem Kasten, damit die Schrift im Foto frei bleibt
        if let Some(f) = feld_von.as_ref().and_then(|v| v.get(i)) {
            let farbe = Color {
                a: 0.8,
                ..stil::BLAU
            };
            let ecke = pt(k[0], k[1]);
            let ecke = Point::new(ecke.x - felder_werkzeug::nummer_breite(f + 1) - 2.0, ecke.y);
            felder_werkzeug::nummer_zeichnen(frame, ecke, f + 1, farbe);
        }
        if gezogen.is_some_and(|(_, j)| j == i) {
            continue;
        }
        if Some(i) == o.auswahl && gezogen.is_none() {
            rahmen::zeichnen(frame, k, pt, stil::BERNSTEIN_PUNKT, true);
        } else {
            rahmen::zeichnen(frame, k, pt, blass, false);
        }
    }
    if let Some((k, _)) = gezogen {
        rahmen::zeichnen(frame, k, pt, stil::BERNSTEIN_PUNKT, true);
    }
    if let Some((_, a, b)) = z.lage_neu {
        let k = rahmen_aus(a, b);
        let (lo, ru) = (pt(k[0], k[1]), pt(k[2], k[3]));
        frame.stroke(
            &Path::rectangle(lo, Size::new(ru.x - lo.x, ru.y - lo.y)),
            Stroke {
                line_dash: LineDash {
                    segments: &[5.0, 3.0],
                    offset: 0,
                },
                ..Stroke::default()
                    .with_color(stil::BERNSTEIN_PUNKT)
                    .with_width(2.0)
            },
        );
    }
    if let Some((i, x)) = z.teil_vorschau
        && let Some(k) = zeilenlage::zeilenkasten(&o.seite, i)
    {
        frame.stroke(
            &Path::line(pt(x, k[1]), pt(x, k[3])),
            Stroke::default().with_color(stil::ROT).with_width(2.0),
        );
    }
}

/// Spaltenanfänge (`tabstopps` zwischen 0 und 1) als gestrichelte senkrechte Linien.
fn spaltenlinien(frame: &mut Frame, seite: &Seite, pt: &impl Fn(f64, f64) -> Point) {
    let stopps = seite
        .doc()
        .get("tabstopps")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_f64)
        .filter(|x| *x > 0.0 && *x < 1.0);
    for x in stopps {
        frame.stroke(
            &Path::line(pt(x, 0.0), pt(x, 1.0)),
            Stroke {
                line_dash: LineDash {
                    segments: &[4.0, 3.0],
                    offset: 0,
                },
                ..Stroke::default().with_color(STOPP_LINIE).with_width(1.0)
            },
        );
    }
}

/// Eine Marke: Kasten (falls gesetzt), Nummer über dem Anker, ohne Kasten ein Pfeil unter
/// der Zeile (`.marke`, pruefen.html:63-67). Aktiv `BERNSTEIN_PUNKT` mit weißer Schrift,
/// sonst `BERNSTEIN_GRUND` mit `BERNSTEIN`. Größen in Bildschirmpunkten (fest beim Zoomen).
fn marke_zeichnen(frame: &mut Frame, m: &Marke, aktiv: bool, pt: &impl Fn(f64, f64) -> Point) {
    let em = MARKE_SCHRIFT;
    let (grund, schrift) = if aktiv {
        (stil::BERNSTEIN_PUNKT, Color::WHITE)
    } else {
        (stil::BERNSTEIN_GRUND, stil::BERNSTEIN)
    };
    if let Some(k) = m.kasten {
        let (lo, ru) = (pt(k[0], k[1]), pt(k[2], k[3]));
        let r = Path::rectangle(lo, Size::new(ru.x - lo.x, ru.y - lo.y));
        frame.fill(
            &r,
            Color {
                a: 0.08,
                ..stil::BERNSTEIN_PUNKT
            },
        );
        frame.stroke(
            &r,
            Stroke::default()
                .with_color(stil::BERNSTEIN_PUNKT)
                .with_width(2.0),
        );
    } else {
        // Pfeil unter der Zeile, Spitze nach oben.
        let unten = pt(m.bereich[0], m.bereich[3]);
        let basis = unten.y + 0.35 * em;
        let pfeil = Path::new(|b| {
            b.move_to(Point::new(unten.x - 0.4 * em, basis));
            b.line_to(Point::new(unten.x + 0.4 * em, basis));
            b.line_to(Point::new(unten.x, basis - 0.65 * em));
            b.close();
        });
        frame.fill(&pfeil, grund);
    }
    let anker = pt(m.ort[0], m.ort[1]);
    let breite = (m.nummer.chars().count() as f32 * 0.62 + 0.7) * em;
    let oben_links = Point::new(anker.x - 0.6 * em, anker.y - 1.45 * em);
    let schild = Path::rounded_rectangle(oben_links, Size::new(breite, 1.25 * em), 3.0.into());
    frame.fill(&schild, grund);
    if !aktiv {
        frame.stroke(
            &schild,
            Stroke::default()
                .with_color(stil::BERNSTEIN_PUNKT)
                .with_width(1.0),
        );
    }
    frame.fill_text(Text {
        content: m.nummer.clone(),
        position: Point::new(oben_links.x + 0.35 * em, oben_links.y + 0.1 * em),
        color: schrift,
        size: em.into(),
        font: stil::SANS_HALBFETT,
        ..Text::default()
    });
}

/// Höhe des Nummernschilds über der Marke als Bruchteil der Bildhöhe (für die
/// Trefferprüfung eines Klicks auf die Nummer).
pub fn schild_hoehe(ansicht: &FotoAnsicht, bild_hoehe: f32) -> f64 {
    if bild_hoehe <= 0.0 {
        return 0.0;
    }
    f64::from(1.45 * MARKE_SCHRIFT / (sicher(ansicht.s) * bild_hoehe))
}

/// Zeilenabstand der Seite (Median wie `abstand` in `aufbauen`, pruefen.html:716-717).
pub fn abstand(seite: &Seite) -> f64 {
    bilder::zeilenabstand(seite)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ab() -> Abbildung {
        Abbildung {
            s: 0.25,
            tx: 30.0,
            ty: -12.0,
            breite: 800.0,
            hoehe: 600.0,
            bild_breite: 1600.0,
            bild_hoehe: 2400.0,
        }
    }

    #[test]
    fn hin_und_zurueck() {
        let a = ab();
        assert_eq!(a.bild_zu_feld(400.0, 800.0), (130.0, 188.0));
        let (x, y) = a.feld_zu_bild(130.0, 188.0);
        assert!((x - 400.0).abs() < 1e-3 && (y - 800.0).abs() < 1e-3);
        // Feld → Bild → Feld
        let (bx, by) = a.feld_zu_bild(17.0, 900.0);
        let (fx, fy) = a.bild_zu_feld(bx, by);
        assert!((fx - 17.0).abs() < 1e-3 && (fy - 900.0).abs() < 1e-3);
    }

    #[test]
    fn rahmen_geordnet_und_geklemmt() {
        assert_eq!(
            rahmen_aus([0.7, 0.123456], [-0.2, 0.1]),
            [0.0, 0.1, 0.7, 0.1235]
        );
    }

    #[test]
    fn grundlinie_eingeschaltet() {
        let gl = [[0.0, 0.0], [1.0, 1.0]];
        assert_eq!(gl_hoehe(&gl, 0.25), 0.25);
        assert_eq!(gl_hoehe(&gl, -1.0), 0.0);
        assert_eq!(gl_hoehe(&gl, 2.0), 1.0);
    }
}
