//! Felder und Zeilen aus dem Foto (Task 25c, Entwurf „Spiegelseite und Textfelder“,
//! Abschnitt „Felder aus dem Foto“): rein in Rust, ohne Kraken, auf dem Bild, das der
//! Aufrufer liefert (keine Datei-Ein-/Ausgabe hier).
//!
//! 1. [`tintenmaske`] wie `zeilenlage.tintenmaske` (Python-gleich, für den Bund und die
//!    Python-App); für die Erkennung die [`erkennungsmaske`] (Licht ausgeglichen, Schwelle je
//!    Seite: blasse Tinte und Bleistift zählen).
//! 2. [`seitenflaeche`]: die Papierfläche (Task 25l: zusammenhängende helle Fläche um die
//!    Bildmitte; Tuch, Holz, Daumen liegen außerhalb, Tinte dort zählt nie),
//!    [`flecken_entfernen`] kleine Flecken, [`linien`] findet lange Striche; zusammen ergibt
//!    das die [`seitenmaske`] (ohne Striche, Finger, Blattkanten).
//! 3. [`bloecke`]: Blöcke von unten her aus Zeilenstücken (Ruling R62), an waagerechten
//!    Linien geteilt, Randnotizen vom Haupttext getrennt → Blöcke in Lesereihenfolge (oben vor
//!    unten, nebeneinander links vor rechts); in `layout` werden Registereinträge mit
//!    Spaltenstrichen in **Zellen** geteilt (Modul `zellen`, Task 25l/25m: jede Zelle mit
//!    Schrift ein Block, links → rechts; schräge, unterbrochene Striche, Einträge ohne Linien,
//!    keine Splitter). Mit Zuschnitt ([`layout_im_zuschnitt`], Ruling R86) ist er die
//!    Seitenfläche.
//! 4. [`zeilen_im_block`]: nach `zeilenlage._profil_zeilen` im Block, dazu dichte Listen und
//!    kurze Zeilen; `x0`/`x1` über die Schrift der Zeile (ohne Flecken weit daneben);
//!    senkrechte Linien im Block geben `spalten` (wo keine Zellen entstehen).
//! 5. [`layout`]: Bund wie `zeilenlage._bund`/`_bundhelligkeit` (auf der Python-gleichen
//!    Maske), dann je Hälfte 3. und 4. auf der [`seitenmaske`].
//!
//! Aufteilung: `maske`, `seitenflaeche`, `linien`, `bloecke`, `zellen`, `zeilen` rechnen nur auf
//! Bildern; `zuordnen` (mit `anwenden`) berührt als einziges die `Seite`.
//! 6. [`zuordnen`]: Zeilen der Seite gegen die erkannten Zeilen (dynamische Programmierung
//!    wie `zeilenlage.zuordnen`, über die Lesereihenfolge).
//! 7. [`anwenden`]: jeder Block wird ein Feld, jede Zeile bekommt `feld`. **Nie Text
//!    verwerfen, nie eine Zeile löschen.**

mod bloecke;
mod linien;
mod maske;
mod seitenflaeche;
mod zeilen;
mod zellen;
mod zuordnen;

use image::GrayImage;

use crate::unsicher::js_fest;
use bloecke::gruppen;
use maske::{bundmaske, mittel, papier, seitenmaske_aus};

pub use bloecke::bloecke;
pub use linien::linien;
pub use maske::{KLEINST_PX, erkennungsmaske, flecken_entfernen, seitenmaske, tintenmaske};
pub use seitenflaeche::seitenflaeche;
pub use zeilen::zeilen_im_block;
pub use zuordnen::{anwenden, zuordnen, zuordnen_seite};

/// Ein Bund braucht bei [`Doppelseiten::Auto`] einen Schatten: mittlere Helligkeit des
/// Bands unter diesem Anteil des Papiers (`zeilenlage.BUND_SCHATTEN`).
pub const BUND_SCHATTEN: f64 = 0.85;

/// Das Tintenprofil lässt den Blattrand aus (`zeilen_aus_foto`).
const RAND_L: f64 = 0.03;
const RAND_R: f64 = 0.97;

/// Doppelseiten wie `doppelseiten` in `projekt.json` (`"aus"`, `"an"`, `"auto"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Doppelseiten {
    /// Immer eine Einzelseite.
    Aus,
    /// Immer eine Doppelseite (Bund in der freien Mitte, sonst bei 0,5).
    An,
    /// Doppelseite nur bei freiem Band mit Bundschatten ([`BUND_SCHATTEN`]).
    Auto,
}

impl Doppelseiten {
    /// Aus dem Text in `projekt.json`; Unbekanntes gilt als [`Doppelseiten::Aus`].
    pub fn aus_text(t: &str) -> Doppelseiten {
        match t {
            "an" => Doppelseiten::An,
            "auto" => Doppelseiten::Auto,
            _ => Doppelseiten::Aus,
        }
    }

    /// Text für `projekt.json`.
    pub fn als_text(self) -> &'static str {
        match self {
            Doppelseiten::Aus => "aus",
            Doppelseiten::An => "an",
            Doppelseiten::Auto => "auto",
        }
    }
}

/// Lage einer erkannten Zeile (Bruchteile): Mitte `y`, erste und letzte Tintenspalte.
#[derive(Debug, Clone, PartialEq)]
pub struct LageVorschlag {
    pub y: f64,
    pub x0: f64,
    pub x1: f64,
    /// Anfänge der Teile (Bruchteile der Breite des Fotos), wenn senkrechte [`Linie`]n den
    /// Block in Spalten teilen: der erste ist `x0`; sonst leer.
    pub spalten: Vec<f64>,
}

/// Ein lang gezogener Strich: waagerecht (`lage` = Höhe, `von`/`bis` = waagerechte
/// Ausdehnung) oder senkrecht (`lage` = x, `von`/`bis` = Höhe), Bruchteile des Fotos.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Linie {
    pub waagerecht: bool,
    pub lage: f64,
    pub von: f64,
    pub bis: f64,
}

/// Ein erkannter Block (wird ein Feld): `kasten` `[x0, y0, x1, y1]`, Zeilen oben → unten.
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub kasten: [f64; 4],
    pub zeilen: Vec<LageVorschlag>,
}

/// Ergebnis der Erkennung: Blöcke in Lesereihenfolge (bei einer Doppelseite erst die der
/// linken Hälfte), `bund` als Bruchteil der Breite.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Layout {
    pub bloecke: Vec<Block>,
    pub doppelseite: bool,
    pub bund: Option<f64>,
}

/// Wie die Erkennung zur Seite passt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zuordnung {
    /// Jede Zeile bekommt eine Lage, kein Vorschlag bleibt übrig.
    NurLage,
    /// Jede Zeile bekommt eine Lage; `neu` Vorschläge werden neue leere Zeilen.
    MitNeuenZeilen { neu: usize },
    /// Manche Zeilen bekommen keine Lage (behalten Text und alte Lage).
    Abweichend { texte: usize, erkannt: usize },
}

/// Ein Paar aus [`zuordnen`]: (Zeile der Seite, (Block, Vorschlag)).
pub type Paar = (Option<usize>, Option<(usize, LageVorschlag)>);

fn r4(x: f64) -> f64 {
    js_fest(x, 4)
}

// ---------- Bund ----------

/// Breitestes fast tintenfreies Band in 35–65 % der Breite (≤ 2 % der höchsten Spalte,
/// mindestens 1,5 % der Breite) → (von, bis) als Bruchteile, wie `zeilenlage._bund`.
fn bund(maske: &GrayImage) -> Option<(f64, f64)> {
    let (w, h) = maske.dimensions();
    let mut summen = vec![0u64; w as usize];
    for zeile in maske.as_raw().chunks_exact(w as usize) {
        for (s, &v) in summen.iter_mut().zip(zeile) {
            *s += u64::from(v);
        }
    }
    let spalten: Vec<f64> = summen
        .iter()
        .map(|&s| (s as f64 / f64::from(h)).round())
        .collect();
    let hoechst = spalten.iter().copied().fold(0.0, f64::max);
    let hoechst = if hoechst > 0.0 { hoechst } else { 1.0 };
    let (a, b) = ((f64::from(w) * 0.35) as u32, (f64::from(w) * 0.65) as u32);
    let mut beste: Option<(u32, u32)> = None;
    let mut start: Option<u32> = None;
    for x in a..=b {
        let leer = x < b && spalten[x as usize] <= hoechst * 0.02;
        match (leer, start) {
            (true, None) => start = Some(x),
            (false, Some(s)) => {
                if f64::from(x - s) >= f64::from(w) * 0.015
                    && beste.is_none_or(|(p, q)| x - s > q - p)
                {
                    beste = Some((s, x));
                }
                start = None;
            }
            _ => {}
        }
    }
    beste.map(|(p, q)| (f64::from(p) / f64::from(w), f64::from(q) / f64::from(w)))
}

/// Mittlere Helligkeit des Bands (mittlere 70 % der Höhe) im Verhältnis zum Papier, wie
/// `zeilenlage._bundhelligkeit`.
fn bundhelligkeit(bild: &GrayImage, band: (f64, f64), papier: f64) -> f64 {
    let (w, h) = bild.dimensions();
    let a = ((band.0 * f64::from(w)) as u32).min(w.saturating_sub(1));
    let b = ((band.1 * f64::from(w)) as u32).max(a + 1).min(w);
    let (y0, y1) = ((f64::from(h) * 0.15) as u32, (f64::from(h) * 0.85) as u32);
    let p = if papier > 0.0 { papier } else { 1.0 };
    mittel(bild, a, y0, b, y1.max(y0 + 1).min(h)).round() / p
}

// ---------- Gemeinsame Helfer ----------

/// Rechteck in Pixeln, Enden ausschließlich.
#[derive(Debug, Clone, Copy)]
struct Px {
    x0: u32,
    y0: u32,
    x1: u32,
    y1: u32,
}

impl Px {
    fn aus(maske: &GrayImage, k: [f64; 4]) -> Px {
        let (w, h) = (f64::from(maske.width()), f64::from(maske.height()));
        let x0 = (k[0].clamp(0.0, 1.0) * w).floor() as u32;
        let y0 = (k[1].clamp(0.0, 1.0) * h).floor() as u32;
        let x1 = (k[2].clamp(0.0, 1.0) * w).ceil() as u32;
        let y1 = (k[3].clamp(0.0, 1.0) * h).ceil() as u32;
        Px {
            x0,
            y0,
            x1: x1.max(x0),
            y1: y1.max(y0),
        }
    }

    fn bruchteile(self, maske: &GrayImage) -> [f64; 4] {
        let (w, h) = (f64::from(maske.width()), f64::from(maske.height()));
        [
            r4(f64::from(self.x0) / w),
            r4(f64::from(self.y0) / h),
            r4(f64::from(self.x1) / w),
            r4(f64::from(self.y1) / h),
        ]
    }

    fn leer(self) -> bool {
        self.x1 <= self.x0 || self.y1 <= self.y0
    }
}

fn tinte(maske: &GrayImage, x: u32, y: u32) -> bool {
    maske.as_raw()[y as usize * maske.width() as usize + x as usize] > 0
}

/// Die Maskenzeile `y` von `x0` bis `x1` (ausschließlich).
fn zeile_px(maske: &GrayImage, y: u32, x0: u32, x1: u32) -> &[u8] {
    let w = maske.width() as usize;
    &maske.as_raw()[y as usize * w + x0 as usize..y as usize * w + x1 as usize]
}

/// Gleitendes Mittel über `2·r + 1` Werte (am Rand über die vorhandenen).
fn glaetten(v: &[f64], r: usize) -> Vec<f64> {
    let n = v.len();
    let mut pre = vec![0.0; n + 1];
    for (i, x) in v.iter().enumerate() {
        pre[i + 1] = pre[i] + x;
    }
    (0..n)
        .map(|i| {
            let (a, b) = (i.saturating_sub(r), (i + r + 1).min(n));
            (pre[b] - pre[a]) / (b - a) as f64
        })
        .collect()
}

/// Vereinigungsmenge (Union-Find); die Wurzel einer Menge ist ihr kleinstes Glied.
struct Vereinigung(Vec<usize>);

impl Vereinigung {
    fn neu(n: usize) -> Self {
        Vereinigung((0..n).collect())
    }
    /// Ein neues Glied für sich (Nummer = bisherige Größe).
    fn dazu(&mut self) -> usize {
        let n = self.0.len();
        self.0.push(n);
        n
    }
    fn finde(&mut self, mut a: usize) -> usize {
        while self.0[a] != a {
            self.0[a] = self.0[self.0[a]];
            a = self.0[a];
        }
        a
    }
    fn verbinde(&mut self, a: usize, b: usize) {
        let (ra, rb) = (self.finde(a), self.finde(b));
        if ra != rb {
            self.0[ra.max(rb)] = ra.min(rb);
        }
    }
    /// Gruppen als Listen, in der Reihenfolge ihres kleinsten Glieds.
    fn gruppen(&mut self) -> Vec<Vec<usize>> {
        let mut nummer: Vec<Option<usize>> = vec![None; self.0.len()];
        let mut aus: Vec<Vec<usize>> = Vec::new();
        for i in 0..self.0.len() {
            let r = self.finde(i);
            let k = *nummer[r].get_or_insert_with(|| {
                aus.push(Vec::new());
                aus.len() - 1
            });
            aus[k].push(i);
        }
        aus
    }
}

// ---------- Layout ----------

/// Blöcke und Zeilen eines Fotos. Bund wie `zeilenlage._bund` (bei `Aus` nie gesucht;
/// bei `Auto` nur mit Bundschatten unter [`BUND_SCHATTEN`]); mit Bund (oder `An`) je
/// Hälfte [`bloecke`] und [`zeilen_im_block`], erst links, dann rechts – eine Doppelseite
/// nur, wenn beide Hälften mindestens 3 Zeilen haben (bei `An` immer). Sonst eine Seite
/// von 3 % bis 97 % der Breite. Der Bund wird auf der Python-gleichen [`tintenmaske`]
/// gesucht, Blöcke und Zeilen auf der [`seitenmaske`] (aus der [`erkennungsmaske`]); die
/// waagerechten [`linien`] teilen Blöcke, die senkrechten geben `spalten`. Ein Block, den oben
/// und unten waagerechte Linien begrenzen und in dem senkrechte Striche (Ruling R65:
/// mindestens 60 % der Höhe zwischen den Linien) stehen, wird in **Zellen** geteilt: jede Zelle
/// mit Tinte ist ein eigener Block (im Eintrag links → rechts), ihre Zeilen werden in ihr
/// gesucht, `spalten` bleibt dort leer (Task 25l). Die Zeilen eines
/// Blocks werden nur in seiner eigenen Tinte gesucht (ein Nachbarblock, der in seinen Kasten
/// ragt, zählt nicht). Blöcke ohne erkannte Zeile fallen weg. Alle Angaben in Bruchteilen
/// des ganzen Fotos.
pub fn layout(bild: &GrayImage, doppelseiten: Doppelseiten) -> Layout {
    layout_innen(bild, doppelseiten, None)
}

/// Wie [`layout`], aber **nur innerhalb des Zuschnitts** `zuschnitt` (`[x0, y0, x1, y1]`,
/// Bruchteile des ganzen Fotos; Ruling R86, Seitenfeld `zuschnitt`): Der Zuschnitt ist die
/// Seitenfläche (keine eigene Suche nach Papier, die Nutzer haben die Seite gewählt); Tinte
/// außerhalb zählt nie – kein Block, keine Zeile, kein Strich außerhalb. Gerechnet wird auf dem
/// ganzen Foto (Zeilenabstände und Schwellen bleiben im Maßstab der Seite), alle Angaben in
/// Bruchteilen des ganzen Fotos. Ecken werden geordnet und auf das Foto begrenzt; ein leerer
/// Zuschnitt gibt kein Ergebnis.
pub fn layout_im_zuschnitt(
    bild: &GrayImage,
    zuschnitt: [f64; 4],
    doppelseiten: Doppelseiten,
) -> Layout {
    let (w, h) = bild.dimensions();
    if w == 0 || h == 0 || zuschnitt.iter().any(|v| !v.is_finite()) {
        return Layout::default();
    }
    let z = [
        zuschnitt[0].min(zuschnitt[2]),
        zuschnitt[1].min(zuschnitt[3]),
        zuschnitt[0].max(zuschnitt[2]),
        zuschnitt[1].max(zuschnitt[3]),
    ];
    let px = Px::aus(bild, z);
    if px.leer() {
        return Layout::default();
    }
    layout_innen(bild, doppelseiten, Some(px))
}

/// Zeilen aus dem Foto in einem von Hand gezogenen Rahmen (`kasten`, Bruchteile; Werkzeug
/// „Rahmen ziehen“, Ruling R87): [`zeilen_im_block`] auf der [`seitenmaske`] nur im Rahmen
/// (Tinte außerhalb zählt nicht), oben → unten, in Bruchteilen des ganzen Fotos.
pub fn zeilen_im_rahmen(bild: &GrayImage, kasten: [f64; 4]) -> Vec<LageVorschlag> {
    let (w, h) = bild.dimensions();
    if w == 0 || h == 0 || kasten.iter().any(|v| !v.is_finite()) {
        return Vec::new();
    }
    let k = [
        kasten[0].min(kasten[2]),
        kasten[1].min(kasten[3]),
        kasten[0].max(kasten[2]),
        kasten[1].max(kasten[3]),
    ];
    let px = Px::aus(bild, k);
    if px.leer() {
        return Vec::new();
    }
    let sm = seitenmaske_aus(bild, papier(bild), Some(px));
    zeilen_im_block(&sm.maske, k)
}

/// [`layout`]; mit `zuschnitt` ist genau dieses Rechteck die Seite.
fn layout_innen(bild: &GrayImage, doppelseiten: Doppelseiten, zuschnitt: Option<Px>) -> Layout {
    let (w, h) = bild.dimensions();
    if w == 0 || h == 0 {
        return Layout::default();
    }
    let papier = papier(bild);
    let sm = seitenmaske_aus(bild, papier, zuschnitt);
    let maske = &sm.maske;
    let mut band = match doppelseiten {
        Doppelseiten::Aus => None,
        _ => bund(&bundmaske(bild, papier)),
    };
    if let Some(b) = band
        && doppelseiten == Doppelseiten::Auto
        && bundhelligkeit(bild, b, papier) >= BUND_SCHATTEN
    {
        band = None;
    }
    let bereich = |x0: f64, x1: f64| -> Vec<Block> {
        let rand = [x0, 0.0, x1, 1.0];
        let g = gruppen(maske, rand, &sm.striche);
        zellen::felder(
            &g,
            &sm.mit_strichen,
            Px::aus(maske, rand),
            sm.rechteck,
            sm.zuschnitt,
            &sm.striche,
        )
        .into_iter()
        .map(|(k, zeilen)| Block {
            kasten: k.bruchteile(maske),
            zeilen,
        })
        .collect()
    };
    if band.is_some() || doppelseiten == Doppelseiten::An {
        let (gl, gr) = band.unwrap_or((0.5, 0.5));
        let mut links = bereich(RAND_L, gl);
        let rechts = bereich(gr, RAND_R);
        let zahl = |b: &[Block]| b.iter().map(|b| b.zeilen.len()).sum::<usize>();
        if doppelseiten == Doppelseiten::An || (zahl(&links) >= 3 && zahl(&rechts) >= 3) {
            links.extend(rechts);
            return Layout {
                bloecke: links,
                doppelseite: true,
                bund: Some(r4((gl + gr) / 2.0)),
            };
        }
    }
    Layout {
        bloecke: bereich(RAND_L, RAND_R),
        doppelseite: false,
        bund: None,
    }
}
