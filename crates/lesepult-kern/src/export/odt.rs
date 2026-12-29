//! Export als OpenDocument-Text (`.odt`) mit Textfeldern (Task 25i).
//!
//! Je Fotoseite eine Seite im Seitenverhältnis des Fotos (Rand 0), darauf seitenverankerte
//! Textrahmen an der Lage der Felder ([`OdtJe::Block`]: ein Rahmen je Feld, die Zeilen als
//! Absätze) oder der Zeilen ([`OdtJe::Zeile`]: ein Rahmen je Zeile, gedreht nach der
//! Grundlinie). Die Teile einer Zeile (zwischen Tabulatoren) stehen an Tabstopps und sind
//! über `style:text-scale` gestaucht oder gedehnt, wie es der Satz der Spiegelseite
//! ([`crate::satz`]) berechnet.
//!
//! Regeln wie beim Wordexport: Auszeichnung als Zeichenformat, unsichere Stellen und Lesarten
//! nach [`ExportOptionen`]. Lesarten stehen mit hochgestellter Nummer im Text; ihr Text
//! fortlaufend und klein im freien Band unter dem letzten Rahmen der Seite, oder – passt er
//! dort nicht – im Anhang „Lesarten“ nach den Fotoseiten (R96; `text:note` in Textrahmen
//! lädt LibreOffice nicht). Ein Teil, den der Satz verkleinert hat (R104),
//! hat seine eigene Schriftgröße. Ein Feld, dessen Zeilen nicht in seinen Rahmen passen, bekommt
//! eine kleinere Schrift (nie unter 6 pt); reicht das nicht, steht jede Zeile in einem
//! eigenen Rahmen an ihrer Lage. Nichts wird abgeschnitten. **Kurzschrift liest nur ein
//! Mensch:** eine unsichere Stelle, die Kurzschrift ist (Lesung der Maschine), steht nur als
//! Platzhalter `⟨?⟩` bzw. `…` im Dokument, samt ihren Lesarten nie. Kennungen von Feldern und
//! Zeilen stehen unsichtbar im Dokument (`draw:name` = `<rel>#<id>`, `xml:id` am Absatz), damit
//! ein Rückweg später möglich bleibt; die Datei zurückzulesen ist nicht vorgesehen.
//!
//! Längen stehen in cm mit drei Nachkommastellen. Die Schriftgröße ist `groesse × Seitenhöhe`
//! in pt, auf 0,5 pt gerundet, mindestens 6 pt. Gedrehte Rahmen tragen `draw:transform`
//! (`rotate(<rad>) translate(<x> <y>)`, ODF dreht gegen den Uhrzeigersinn, daher das
//! Vorzeichen des Winkels des Satzes umgekehrt) und kein `svg:x`/`svg:y`.

use super::docx::maskieren;
use super::{ExportOptionen, Exportformat, Stil, Stueck, auswaehlen, zeile_aus_map};
use crate::satz::{GROESSE_ZU_ABSTAND, Satz, Schaetzbreite, ZeilenSatz, setzen};
use crate::seite::Seite;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::io::{self, Cursor, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

/// Ein Rahmen je Block (Feld) oder je Zeile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OdtJe {
    Block,
    Zeile,
}

/// Maße (und, wenn gewünscht, die Bytes) des Fotos einer Seite.
#[derive(Debug, Clone)]
pub struct FotoFuerExport {
    pub breite: u32,
    pub hoehe: u32,
    /// JPEG-Bytes für „Foto als Hintergrund“.
    pub jpeg: Option<Vec<u8>>,
}

/// Liefert zur `rel` einer Seite ihr Foto.
pub type FotoQuelle = Box<dyn Fn(&str) -> Option<FotoFuerExport> + Send + Sync>;

/// Name des Formats; in den Einstellungen steht der deutsche.
pub const NAME: sprache::Wort = sprache::Wort::neu("ODT mit Textfeldern", "ODT with text frames");

/// ODT mit Textfeldern. `foto(rel)` liefert zur `rel` der Seite das Foto; `None`: kein Foto
/// (A4 hoch).
pub struct OdtFelder {
    pub je: OdtJe,
    pub foto: FotoQuelle,
}

const SCHRIFT: &str = "Times New Roman";
const ROT: &str = "#A54A3E";
const GRAU: &str = "#5A6561";
const BREITE_A4: f64 = 21.0;
const HOEHE_A4: f64 = 29.7;
/// Gesamtfläche für Seiten ganz ohne Lage.
/// Zeilen, die weniger als 0,2 Grad geneigt sind, bleiben ungedreht.
const MIN_WINKEL: f64 = 0.2 * std::f64::consts::PI / 180.0;
const SCHRIFTFLAECHE: [f64; 4] = [0.05, 0.05, 0.95, 0.95];
/// Oberlänge von [`SCHRIFT`] in em: So weit unter der Oberkante des Absatzes steht die
/// Grundlinie seiner ersten Zeile.
const OBERLAENGE_EM: f64 = 0.891;
/// Dasselbe in gedrehten Rahmen: Dort rechnet LibreOffice den Durchschuss der Schrift
/// (0,042 em) mit über die erste Zeile.
const OBERLAENGE_GEDREHT_EM: f64 = 0.933;
/// Je Zeile: So weit (em der Feldschrift) liegt die Grundlinie unter der Mitte der Zeile, für
/// jeden Teil gleich, auch mit kleinerer Schrift.
const GRUNDLINIE_EM: f64 = 0.316;
/// Kleinste Schrift (pt).
const SCHRIFT_MIN_PT: f64 = 6.0;
/// Schrift der Lesarten im freien Band (pt) und ihre Zeilenhöhe (cm).
const LESARTEN_PT: f64 = 7.0;
const LESARTEN_ZEILE_CM: f64 = LESARTEN_PT * 1.25 / 72.0 * 2.54;
/// Rand unten auf der Fotoseite (cm), den der Text der Lesarten frei lässt.
const RAND_UNTEN_CM: f64 = 0.3;

const NS: &str = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" \
xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" \
xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" \
xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" \
xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" \
xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" \
xmlns:xlink=\"http://www.w3.org/1999/xlink\" \
xmlns:dc=\"http://purl.org/dc/elements/1.1/\" office:version=\"1.2\"";
const KOPF: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n";

fn cm(v: f64) -> String {
    format!("{v:.3}cm")
}

/// Schriftgröße in pt: auf 0,5 gerundet, mindestens 6.
fn pt(groesse: f64, hoehe_cm: f64) -> f64 {
    ((groesse * hoehe_cm / 2.54 * 72.0 * 2.0).round() / 2.0).max(6.0)
}

/// Seitengröße in cm aus den Fotomaßen: 21 cm breit, höchstens 29,7 cm hoch.
fn seitengroesse(foto: Option<&FotoFuerExport>) -> (f64, f64) {
    match foto {
        Some(f) if f.breite > 0 && f.hoehe > 0 => {
            let h = BREITE_A4 * f64::from(f.hoehe) / f64::from(f.breite);
            if h <= HOEHE_A4 {
                (BREITE_A4, h)
            } else {
                (
                    HOEHE_A4 * f64::from(f.breite) / f64::from(f.hoehe),
                    HOEHE_A4,
                )
            }
        }
        _ => (BREITE_A4, HOEHE_A4),
    }
}

/// Gültiger `xml:id` (NCName) aus einer Kennung.
fn ncname(id: &str) -> String {
    let mut s: String = id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if !s.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
        s.insert(0, '_');
    }
    s
}

/// Text für ODF: maskiert, Leerzeichenfolgen als `text:s`.
fn text_xml(t: &str) -> String {
    let m: String = maskieren(t)
        .chars()
        .filter(|c| !matches!(c, '\u{7f}'..='\u{9f}') || *c == '\u{85}')
        .collect();
    let mut aus = String::with_capacity(m.len());
    let mut leer = 0usize;
    let mut vorn = true;
    let ausgeben = |aus: &mut String, n: usize, vorn: bool| {
        if n == 0 {
            return;
        }
        if vorn {
            let _ = write!(aus, "<text:s text:c=\"{n}\"/>");
        } else {
            aus.push(' ');
            if n > 1 {
                let _ = write!(aus, "<text:s text:c=\"{}\"/>", n - 1);
            }
        }
    };
    for c in m.chars() {
        if c == ' ' {
            leer += 1;
        } else {
            ausgeben(&mut aus, leer, vorn);
            leer = 0;
            vorn = false;
            aus.push(c);
        }
    }
    ausgeben(&mut aus, leer, vorn);
    aus
}

/// Eigenschaften eines Zeichenstils (Auszeichnung und Stauchung).
fn zeichen_eigenschaften(st: Stil, skala: u32, halbe_pt: u32) -> String {
    let mut p = String::new();
    if st.kursiv {
        p.push_str(" fo:font-style=\"italic\"");
    }
    if st.gestrichen {
        p.push_str(
            " style:text-line-through-style=\"solid\" style:text-line-through-type=\"single\"",
        );
    }
    if st.rot {
        let _ = write!(p, " fo:color=\"{ROT}\"");
    } else if st.blei {
        let _ = write!(p, " fo:color=\"{GRAU}\"");
    }
    if st.doppelt {
        p.push_str(
            " style:text-underline-style=\"solid\" style:text-underline-type=\"double\" \
             style:text-underline-width=\"auto\" style:text-underline-color=\"font-color\"",
        );
    } else if st.unterstrichen {
        p.push_str(
            " style:text-underline-style=\"solid\" style:text-underline-type=\"single\" \
             style:text-underline-width=\"auto\" style:text-underline-color=\"font-color\"",
        );
    }
    if st.umrahmt {
        p.push_str(" fo:border=\"0.5pt solid #000000\"");
    }
    if st.darueber {
        p.push_str(" style:text-position=\"super 58%\"");
    } else if st.darunter {
        p.push_str(" style:text-position=\"sub 58%\"");
    }
    if st.kreis {
        p.push_str(" style:text-emphasize=\"circle above\"");
    }
    if halbe_pt != 0 {
        let _ = write!(p, " fo:font-size=\"{:.1}pt\"", f64::from(halbe_pt) / 2.0);
    }
    if skala != 100 {
        let _ = write!(p, " style:text-scale=\"{skala}%\"");
    }
    p
}

/// Gemeinsamer Zustand beim Schreiben des Dokuments.
#[derive(Default)]
struct Bau {
    /// Automatische Stile (Absatz, Zeichen) für `content.xml`.
    stile: String,
    absatzstile: usize,
    /// Auszeichnung, Stauchung (%), eigene Schrift in halben Punkten (0: die des Absatzes).
    zeichenstile: HashMap<(Stil, u32, u32), String>,
    ids: HashSet<String>,
}

impl Bau {
    fn zeichenstil(&mut self, st: Stil, skala: u32, halbe_pt: u32) -> Option<String> {
        if st == Stil::default() && skala == 100 && halbe_pt == 0 {
            return None;
        }
        let n = self.zeichenstile.len();
        let name = self
            .zeichenstile
            .entry((st, skala, halbe_pt))
            .or_insert_with(|| {
                let _ = write!(
                    self.stile,
                    "<style:style style:name=\"T{n}\" style:family=\"text\">\
                     <style:text-properties{}/></style:style>",
                    zeichen_eigenschaften(st, skala, halbe_pt)
                );
                format!("T{n}")
            })
            .clone();
        Some(name)
    }

    /// Neuer Absatzstil; liefert seinen Namen.
    fn absatzstil(&mut self, eigen: &str, tabs: &[f64], schrift_pt: f64) -> String {
        let name = format!("P{}", self.absatzstile);
        self.absatzstile += 1;
        let mut t = String::new();
        if !tabs.is_empty() {
            t.push_str("<style:tab-stops>");
            for x in tabs {
                let _ = write!(t, "<style:tab-stop style:position=\"{}\"/>", cm(*x));
            }
            t.push_str("</style:tab-stops>");
        }
        let _ = write!(
            self.stile,
            "<style:style style:name=\"{name}\" style:family=\"paragraph\">\
             <style:paragraph-properties{eigen} fo:margin-bottom=\"0cm\" fo:text-indent=\"0cm\" \
             fo:orphans=\"0\" fo:widows=\"0\">{t}</style:paragraph-properties>\
             <style:text-properties style:font-name=\"{SCHRIFT}\" fo:font-size=\"{schrift_pt:.1}pt\"/>\
             </style:style>"
        );
        name
    }

    /// Eindeutiger `xml:id` aus der Kennung der Zeile (bei Wiederholung mit Seitenvorsatz).
    fn xml_id(&mut self, id: &str, seite: usize) -> String {
        let mut k = ncname(id);
        if self.ids.contains(&k) {
            k = format!("s{seite}-{k}");
        }
        let mut n = 1;
        while !self.ids.insert(k.clone()) {
            n += 1;
            k = format!("s{seite}-{n}-{}", ncname(id));
        }
        k
    }
}

/// Stauchung und Schrift eines Teils (R104).
#[derive(Debug, Clone, Copy)]
struct TeilStil {
    skala: f64,
    /// Eigene Schrift in halben Punkten; 0: die des Absatzes.
    halbe_pt: u32,
}

/// Die Teile einer Zeile in einem Absatz mit der Schrift `absatz_pt` (auf 0,5 pt gerundet);
/// `basis`: die ungerundete Schrift des Feldes in pt. Ein kleinerer Teil bekommt seine eigene
/// Schrift, nie unter 6 pt; macht die Rundung oder die Untergrenze ihn breiter als seinen
/// Platz, wird er dafür enger (sonst liefe er über den nächsten Tabstopp).
fn teil_stile(z: &ZeilenSatz, basis: f64, absatz_pt: f64) -> Vec<TeilStil> {
    z.teile
        .iter()
        .map(|t| {
            let anteil = if z.groesse > 0.0 {
                t.groesse / z.groesse
            } else {
                1.0
            };
            // die Schrift des Feldes ist dann auch die des Absatzes
            if anteil > 0.999 {
                return TeilStil {
                    skala: t.skala,
                    halbe_pt: 0,
                };
            }
            let gewollt = basis * anteil;
            let halbe = (gewollt * 2.0).round().max(SCHRIFT_MIN_PT * 2.0);
            let gesetzt = halbe / 2.0;
            TeilStil {
                skala: t.skala * (gewollt / gesetzt).min(1.0),
                halbe_pt: if (gesetzt - absatz_pt).abs() < 0.01 {
                    0
                } else {
                    halbe as u32
                },
            }
        })
        .collect()
}

/// Die größte Schrift der Zeilen `r` als Anteil der des Feldes (1, wenn ein Teil sie hat):
/// die Schrift ihres Absatzes.
fn groesster_anteil<'a>(r: impl Iterator<Item = &'a ZeilenSatz>) -> f64 {
    r.filter(|z| z.groesse > 0.0)
        .flat_map(|z| z.teile.iter().map(|t| t.groesse / z.groesse))
        .fold(None, |a: Option<f64>, b| Some(a.map_or(b, |a| a.max(b))))
        .unwrap_or(1.0)
}

/// Eine Zeile als Absatz.
#[allow(clippy::too_many_arguments)]
fn absatz(
    bau: &mut Bau,
    stuecke: &[Stueck],
    teile: &[TeilStil],
    stil: &str,
    xml_id: Option<&str>,
    aus: &mut String,
) {
    let _ = write!(aus, "<text:p text:style-name=\"{stil}\"");
    if let Some(i) = xml_id {
        let _ = write!(aus, " xml:id=\"{i}\"");
    }
    aus.push('>');
    let mut teil = 0usize;
    for s in stuecke {
        match s {
            Stueck::Text(t, st) => {
                let TeilStil { skala, halbe_pt } = teile.get(teil).copied().unwrap_or(TeilStil {
                    skala: 1.0,
                    halbe_pt: 0,
                });
                let prozent = (skala * 100.0).round().clamp(1.0, 600.0) as u32;
                let x = text_xml(t);
                match bau.zeichenstil(*st, prozent, halbe_pt) {
                    Some(n) => {
                        let _ = write!(aus, "<text:span text:style-name=\"{n}\">{x}</text:span>");
                    }
                    None => aus.push_str(&x),
                }
            }
            Stueck::Tab => {
                aus.push_str("<text:tab/>");
                teil += 1;
            }
            Stueck::Fussnote(n) => {
                // Fußnoten in Textrahmen lädt LibreOffice nicht (die Datei bliebe unlesbar), Word
                // kennt sie dort auch nicht: hochgestellte Nummer, der Text steht im
                // Fußnotenrahmen am Seitenende.
                let _ = write!(aus, "<text:span text:style-name=\"Fnr\">{n}</text:span>");
            }
        }
    }
    aus.push_str("</text:p>");
}

/// Tabstopps der Teile der Zeilen `reihe` (nebeneinander in einem Absatz, je ein Tabulator
/// dazwischen) relativ zu `links` (Bruchteil der Seitenbreite), in cm: genau einer je
/// Tabulator, jeder hinter dem vorigen und hinter dem Text davor. Sonst spränge ein
/// Tabulator vor einem leeren Teil ohne eigenen Platz (R106 D) zu weit.
fn tabstopps<'a>(
    reihe: impl IntoIterator<Item = &'a ZeilenSatz>,
    links: f64,
    breite_cm: f64,
) -> Vec<f64> {
    let mut aus: Vec<f64> = Vec::new();
    let mut ende = 0.0_f64;
    for (k, t) in reihe.into_iter().flat_map(|z| &z.teile).enumerate() {
        if k > 0 {
            let x = ((t.x0 - links) * breite_cm).max(ende + 0.01);
            aus.push(x);
            ende = x;
        }
        ende = ende.max((t.x1 - links) * breite_cm);
    }
    aus
}

struct SeitenAusgabe {
    xml: String,
    /// Lesarten, die nicht auf die Seite passten (für den Anhang), in ihrer Nummernfolge.
    anhang: Vec<String>,
}

/// Geschätzte Höhe (cm) eines fortlaufenden Textes von `zeichen` Zeichen bei `pt` Punkt
/// in einer Breite von `breite` cm (Zeichen im Mittel 0,5 em breit, Zeilenhöhe 1,25).
fn texthoehe(zeichen: usize, pt: f64, breite: f64) -> f64 {
    let em = pt / 72.0 * 2.54;
    let je_zeile = (breite / (0.5 * em)).floor().max(1.0);
    (zeichen as f64 / je_zeile).ceil().max(1.0) * em * 1.25
}

/// Eine Reihe eines Feldes: Zeilen (Indizes in `satz.zeilen`), die auf gleicher Höhe
/// nebeneinander stehen (|Δy| unter dem halben Zeilenabstand), links nach rechts.
fn reihen(satz: &Satz, f: usize, abstand: f64) -> Vec<Vec<usize>> {
    let mut idx: Vec<usize> = (0..satz.zeilen.len())
        .filter(|&i| satz.zeilen[i].feld == f)
        .collect();
    idx.sort_by(|&a, &b| satz.zeilen[a].y.total_cmp(&satz.zeilen[b].y));
    let mut aus: Vec<Vec<usize>> = Vec::new();
    for i in idx {
        let y = satz.zeilen[i].y;
        // Nebeneinander: fast gleiche Höhe und waagerecht ohne Überlappung mit den Zeilen
        // der Reihe.
        let (a0, a1) = (satz.zeilen[i].x0, satz.zeilen[i].x1);
        match aus.last_mut() {
            Some(r)
                if (y - satz.zeilen[r[0]].y).abs() < abstand / 2.0
                    && r.iter().all(|&j| {
                        let (b0, b1) = (satz.zeilen[j].x0, satz.zeilen[j].x1);
                        a1 <= b0 || b1 <= a0
                    }) =>
            {
                r.push(i)
            }
            _ => aus.push(vec![i]),
        }
    }
    for r in &mut aus {
        r.sort_by(|&a, &b| {
            let x = |i: usize| {
                satz.zeilen[i]
                    .teile
                    .first()
                    .map_or(satz.zeilen[i].x0, |t| t.x0)
            };
            x(a).total_cmp(&x(b))
        });
    }
    aus
}

#[allow(clippy::too_many_arguments)]
fn seite_bauen(
    bau: &mut Bau,
    je: OdtJe,
    rel: &str,
    nummer: usize,
    s: &Seite,
    o: &ExportOptionen,
    (b, h): (f64, f64),
    bild: Option<&str>,
) -> SeitenAusgabe {
    let satz: Satz = setzen(s, b / h, &Schaetzbreite { verhaeltnis: b / h });
    let ganz_ohne_lage = !s.doc().get("felder").is_some_and(Value::is_array)
        && satz.zeilen.iter().all(|z| z.ohne_lage);
    let je = if ganz_ohne_lage { OdtJe::Block } else { je };
    let mut fussnoten: Vec<String> = Vec::new();
    // Stücke je Zeile des Satzes (Zeile i = satz.zeilen[i]).
    let mut stuecke: Vec<Vec<Stueck>> = Vec::with_capacity(satz.zeilen.len());
    for zs in &satz.zeilen {
        let Some(z) = s.zeile(zs.zeile) else {
            stuecke.push(Vec::new());
            continue;
        };
        stuecke.push(zeile_aus_map(z, o, true, &mut fussnoten));
    }
    let mut x = String::new();
    let mut z_index = 0;
    // Unterkante (cm) des tiefsten Rahmens mit Text: darunter ist das freie Band.
    let mut unten_belegt: f64 = 0.0;
    let kopf = |z: usize| {
        format!(
            "draw:z-index=\"{z}\" text:anchor-type=\"page\" text:anchor-page-number=\"{nummer}\""
        )
    };
    if let Some(bild) = bild {
        let _ = write!(
            x,
            "<draw:frame draw:style-name=\"Hintergrund\" draw:name=\"{}\" {} svg:x=\"0cm\" \
             svg:y=\"0cm\" svg:width=\"{}\" svg:height=\"{}\"><draw:image xlink:href=\"{bild}\" \
             xlink:type=\"simple\" xlink:show=\"embed\" xlink:actuate=\"onLoad\"/></draw:frame>",
            text_xml(&format!("{rel}#foto")),
            kopf(z_index),
            cm(b),
            cm(h)
        );
        z_index += 1;
    }
    let zeilen_id = |bau: &mut Bau, i: usize| -> Option<String> {
        let id = s.ansicht(satz.zeilen[i].zeile)?.id?;
        Some(bau.xml_id(&id, nummer))
    };
    let name = |id: Option<&str>| -> String {
        id.map(|i| format!(" draw:name=\"{}\"", text_xml(&format!("{rel}#{i}"))))
            .unwrap_or_default()
    };
    match je {
        OdtJe::Block => {
            let felder = crate::felder::felder(s);
            for (f, fs) in satz.felder.iter().enumerate() {
                let mut kasten = fs.kasten;
                if ganz_ohne_lage && satz.felder.len() == 1 {
                    kasten = SCHRIFTFLAECHE;
                }
                let orig = fs.kasten;
                let abstand = fs.groesse / GROESSE_ZU_ABSTAND;
                let reihen = reihen(&satz, f, abstand);
                // C-I1: Zeilen nebeneinander stehen in einem Absatz (Tab zur späteren); die
                // Abstände (über dem Absatz) wie auf dem Foto, nie negativ.
                let mut oben: Vec<f64> = Vec::with_capacity(reihen.len());
                let mut vorher: Option<f64> = None;
                for r in &reihen {
                    let y = satz.zeilen[r[0]].y;
                    oben.push(
                        match vorher {
                            Some(v) => y - v - abstand,
                            None => y - abstand / 2.0 - orig[1],
                        }
                        .max(0.0),
                    );
                    vorher = Some(y);
                }
                let unten = reihen
                    .last()
                    .map_or(0.0, |r| satz.zeilen[r[0]].y + abstand / 2.0);
                let verfuegbar = (kasten[3].max(unten).min(1.0) - kasten[1]).max(abstand);
                let noetig: f64 = oben.iter().sum::<f64>() + abstand * reihen.len() as f64;
                // Passt es nicht, wird alles im Feld kleiner (Schrift, Zeilenhöhe, Abstände);
                // die Schrift nie unter 6 pt.
                let faktor = if noetig > verfuegbar {
                    verfuegbar / noetig
                } else {
                    1.0
                };
                let schrift_voll = pt(fs.groesse, h);
                let schrift = (schrift_voll * faktor).max(SCHRIFT_MIN_PT);
                // Reicht auch 6 pt nicht, steht jede Reihe in einem eigenen Rahmen an ihrer
                // Lage (sie kann dann nicht wandern).
                let mut je_reihe = schrift_voll * faktor < SCHRIFT_MIN_PT && !reihen.is_empty();
                // Schrift einer Reihe: die des Feldes auf 0,5 pt; kleinere Teile haben ihre
                // eigene (R104, [`teil_stile`]). Unter 6 pt kann die Reihe umbrechen – dann
                // zählt jede ihrer Zeilen (N3).
                let reihen_schrift = |basis: f64| -> (f64, f64) {
                    let gesetzt = ((basis * 2.0).round() / 2.0).max(SCHRIFT_MIN_PT);
                    let zeilen = if basis > 0.0 && basis < SCHRIFT_MIN_PT {
                        (SCHRIFT_MIN_PT / basis).ceil()
                    } else {
                        1.0
                    };
                    (gesetzt, zeilen)
                };
                // R104: Ein zu breiter Text darf rechts über das Feld hinaus; der Rahmen wird
                // so breit, dass er dort nicht umbricht.
                let rechts = reihen
                    .iter()
                    .flatten()
                    .filter_map(|&i| satz.zeilen[i].teile.last())
                    .map(|t| t.x1)
                    .fold(kasten[2], f64::max)
                    .min(1.0)
                    .max(kasten[2]);
                let mut absaetze = String::new();
                let mut hoehe_text = 0.0;
                if !je_reihe {
                    for (r, ob) in reihen.iter().zip(&oben) {
                        let anteil = groesster_anteil(r.iter().map(|&i| &satz.zeilen[i]));
                        let (r_schrift, r_zeilen) = reihen_schrift(schrift_voll * faktor * anteil);
                        let zs0 = &satz.zeilen[r[0]];
                        let x0 = zs0.teile.first().map_or(0.0, |t| t.x0);
                        // Beginnt die Zeile links vom Feld, zählen die Tabs vom Rand des Feldes.
                        let links = (x0 - orig[0]).max(0.0);
                        let tabs =
                            tabstopps(r.iter().map(|&i| &satz.zeilen[i]), orig[0] + links, b);
                        let mut st: Vec<Stueck> = Vec::new();
                        let mut skalen = Vec::new();
                        for (k, &i) in r.iter().enumerate() {
                            let zs = &satz.zeilen[i];
                            if k > 0 {
                                st.push(Stueck::Tab);
                            }
                            st.extend(stuecke[i].iter().cloned());
                            skalen.extend(teil_stile(zs, schrift_voll * faktor, r_schrift));
                        }
                        let zeile = abstand * h * faktor;
                        hoehe_text += ob * h * faktor + zeile * r_zeilen;
                        let eigen = format!(
                            " fo:margin-left=\"{}\" fo:margin-top=\"{}\" fo:line-height=\"{}\"",
                            cm(links * b),
                            cm(ob * h * faktor),
                            cm(zeile)
                        );
                        let stil = bau.absatzstil(&eigen, &tabs, r_schrift);
                        let id = zeilen_id(bau, r[0]);
                        absatz(bau, &st, &skalen, &stil, id.as_deref(), &mut absaetze);
                    }
                    // R96: nie abschneiden – reicht der Text unter die Seite, je Reihe ein
                    // Rahmen.
                    if kasten[1] * h + hoehe_text > h + 1e-6 {
                        je_reihe = true;
                    }
                }
                if je_reihe {
                    for r in &reihen {
                        let anteil = groesster_anteil(r.iter().map(|&i| &satz.zeilen[i]));
                        let (g, zeilen) = reihen_schrift(schrift_voll * anteil);
                        let zs0 = &satz.zeilen[r[0]];
                        let x0 = zs0.teile.first().map_or(zs0.x0, |t| t.x0);
                        let tabs = tabstopps(r.iter().map(|&i| &satz.zeilen[i]), x0, b);
                        let mut st: Vec<Stueck> = Vec::new();
                        let mut skalen = Vec::new();
                        for (k, &i) in r.iter().enumerate() {
                            let zs = &satz.zeilen[i];
                            if k > 0 {
                                st.push(Stueck::Tab);
                            }
                            st.extend(stuecke[i].iter().cloned());
                            skalen.extend(teil_stile(zs, schrift_voll, g));
                        }
                        let stil = bau.absatzstil(" fo:margin-left=\"0cm\"", &tabs, g);
                        let mut a = String::new();
                        let id = zeilen_id(bau, r[0]);
                        absatz(bau, &st, &skalen, &stil, id.as_deref(), &mut a);
                        let roh_id = s.ansicht(zs0.zeile).and_then(|a| a.id);
                        let hoehe = abstand * h * zeilen;
                        let oben_cm = (zs0.y * h - abstand * h / 2.0).max(0.0);
                        let _ = write!(
                            x,
                            "<draw:frame draw:style-name=\"Rahmen\"{} {} svg:x=\"{}\" svg:y=\"{}\" \
                             svg:width=\"{}\" fo:min-height=\"{}\"><draw:text-box>{a}</draw:text-box>\
                             </draw:frame>",
                            name(roh_id.as_deref()),
                            kopf(z_index),
                            cm(x0 * b),
                            cm(oben_cm),
                            cm(((1.0 - x0) * b).max(0.5)),
                            cm(hoehe)
                        );
                        z_index += 1;
                        unten_belegt = unten_belegt.max(oben_cm + hoehe);
                    }
                    continue;
                }
                if absaetze.is_empty() {
                    let stil = bau.absatzstil("", &[], schrift);
                    absaetze = format!("<text:p text:style-name=\"{stil}\"/>");
                }
                let id = felder.get(f).and_then(|f| f.id.as_deref());
                let _ = write!(
                    x,
                    "<draw:frame draw:style-name=\"Rahmen\"{} {} svg:x=\"{}\" svg:y=\"{}\" \
                     svg:width=\"{}\" fo:min-height=\"{}\"><draw:text-box>{absaetze}\
                     </draw:text-box></draw:frame>",
                    name(id),
                    kopf(z_index),
                    cm(kasten[0] * b),
                    cm(kasten[1] * h),
                    cm((rechts - kasten[0]) * b),
                    cm((kasten[3] - kasten[1]) * h)
                );
                z_index += 1;
                unten_belegt = unten_belegt.max(kasten[1] * h + hoehe_text);
            }
        }
        OdtJe::Zeile => {
            for (i, zs) in satz.zeilen.iter().enumerate() {
                let g = zs.groesse;
                let hoehe = 2.0 * g * h;
                let start = zs.teile.first().map_or(zs.x0, |t| t.x0);
                let ende = zs
                    .teile
                    .last()
                    .map_or(zs.x1, |t| t.x1)
                    .max(zs.x1)
                    .max(start + g);
                let id = zeilen_id(bau, i);
                let roh_id = s.ansicht(zs.zeile).and_then(|a| a.id);
                // Linke Mitte der Zeile (Anfang des Textes); gedreht liegt sie auf der
                // Geraden durch den Drehpunkt (wie auf der Spiegelseite, R106 B).
                let (sin, cos) = zs.winkel.sin_cos();
                let punkt = |x: f64| {
                    let u = (x - zs.drehpunkt) * b;
                    (zs.drehpunkt * b + u * cos, zs.y * h + u * sin)
                };
                let (px, py) = (start * b, zs.y * h);
                // Oberkante des Textes in der Schrift `pt` über der Mitte der Zeile (cm).
                let ueber = |ober: f64, pt: f64| ober * pt / 72.0 * 2.54 - GRUNDLINIE_EM * g * h;
                if zs.winkel.abs() < MIN_WINKEL {
                    // Fast gerade: normaler Rahmen, Tabs wie im Block.
                    let voll = g * h / 2.54 * 72.0;
                    let absatz_pt = pt(g * groesster_anteil(std::iter::once(zs)), h);
                    let skalen = teil_stile(zs, voll, absatz_pt);
                    let eigen = format!(
                        " fo:margin-left=\"0cm\" fo:margin-top=\"{}\"",
                        cm((hoehe / 2.0 - ueber(OBERLAENGE_EM, absatz_pt)).max(0.0))
                    );
                    let stil = bau.absatzstil(&eigen, &tabstopps([zs], start, b), absatz_pt);
                    let mut a = String::new();
                    absatz(bau, &stuecke[i], &skalen, &stil, id.as_deref(), &mut a);
                    // C (25i): nie abschneiden – breit bis zum Seitenrand, die Höhe wächst mit.
                    let _ = write!(
                        x,
                        "<draw:frame draw:style-name=\"Rahmen\"{} {} svg:x=\"{}\" svg:y=\"{}\" \
                         svg:width=\"{}\" fo:min-height=\"{}\"><draw:text-box>{a}</draw:text-box>\
                         </draw:frame>",
                        name(roh_id.as_deref()),
                        kopf(z_index),
                        cm(px),
                        cm((py - hoehe / 2.0).max(0.0)),
                        cm(((ende - start) * b * 1.1).max(b - px).max(g * b)),
                        cm(hoehe)
                    );
                    z_index += 1;
                    unten_belegt = unten_belegt.max(py + hoehe / 2.0);
                    continue;
                }
                // Gedreht: LibreOffice dreht nur Rahmen ohne Elternstil, und dort stimmen
                // Tabstopps nicht; darum ein gedrehter Rahmen je Teil, an den Anfang des Teils
                // auf der Grundlinie gesetzt, ohne Tabulator. `margin-top` beachtet es in solchen
                // Rahmen nicht; die Höhe steckt ganz in der Lage des Rahmens.
                let mut teile: Vec<Vec<Stueck>> = vec![Vec::new()];
                for st in &stuecke[i] {
                    if matches!(st, Stueck::Tab) {
                        teile.push(Vec::new());
                    } else if let Some(t) = teile.last_mut() {
                        t.push(st.clone());
                    }
                }
                for (k, stk) in teile.iter().enumerate() {
                    let (x0, x1) = zs.teile.get(k).map_or((start, ende), |t| {
                        (
                            t.x0,
                            if k + 1 == teile.len() {
                                ende.max(t.x1)
                            } else {
                                t.x1
                            },
                        )
                    });
                    if k > 0
                        && stk
                            .iter()
                            .all(|s| matches!(s, Stueck::Text(t, _) if t.trim().is_empty()))
                    {
                        continue;
                    }
                    let (qx, qy) = punkt(x0);
                    let teil_pt = pt(zs.teile.get(k).map_or(g, |t| t.groesse), h);
                    let stile = teil_stile(zs, g * h / 2.54 * 72.0, teil_pt);
                    let ueber = ueber(OBERLAENGE_GEDREHT_EM, teil_pt);
                    let (tx, ty) = (qx + ueber * sin, qy - ueber * cos);
                    let stil = bau.absatzstil(" fo:margin-left=\"0cm\"", &[], teil_pt);
                    let mut a = String::new();
                    let kid = if k == 0 { id.as_deref() } else { None };
                    absatz(
                        bau,
                        stk,
                        stile.get(k..=k).unwrap_or_default(),
                        &stil,
                        kid,
                        &mut a,
                    );
                    let n = match (&roh_id, k) {
                        (Some(i), 0) => name(Some(i)),
                        (Some(i), k) => name(Some(&format!("{i}-{k}"))),
                        _ => String::new(),
                    };
                    let _ = write!(
                        x,
                        "<draw:frame draw:style-name=\"RahmenGedreht\"{n} {} \
                         draw:transform=\"rotate({:.6}) translate({} {})\" svg:width=\"{}\" \
                         svg:height=\"{}\"><draw:text-box>{a}</draw:text-box></draw:frame>",
                        kopf(z_index),
                        -zs.winkel,
                        cm(tx),
                        cm(ty),
                        cm(((x1 - x0) * b * 1.5).max(g * b)),
                        cm(hoehe)
                    );
                    z_index += 1;
                    unten_belegt = unten_belegt.max(qy + hoehe);
                }
            }
        }
    }
    // C-I2 (R96): Lesarten fortlaufend und klein im freien Band unter dem letzten Rahmen;
    // passen sie dort nicht, in den Anhang „Lesarten“ nach den Fotoseiten.
    let quelle = o.quelle.then(|| super::quelle_von(s)).flatten();
    // Die Quelle steht klein ganz unten; die Lesarten bleiben darüber.
    let quelle_hoehe = quelle
        .as_ref()
        .map_or(0.0, |q| texthoehe(q.chars().count(), LESARTEN_PT, 0.9 * b));
    let mut anhang = Vec::new();
    if !fussnoten.is_empty() {
        let mut lauf = String::from(tr!("Lesarten: ", "Readings: "));
        let mut zeichen = lauf.chars().count();
        for (i, t) in fussnoten.iter().enumerate() {
            let _ = write!(
                lauf,
                "<text:span text:style-name=\"Fnr\">{}</text:span> {}  ",
                i + 1,
                text_xml(t)
            );
            zeichen += t.chars().count() + 4;
        }
        let breite = 0.9 * b;
        let noetig = texthoehe(zeichen, LESARTEN_PT, breite) + LESARTEN_ZEILE_CM * 0.2;
        let oben = unten_belegt + 0.1;
        if oben + noetig <= h - RAND_UNTEN_CM - quelle_hoehe {
            let _ = write!(
                x,
                "<draw:frame draw:style-name=\"Rahmen\" draw:name=\"{}\" {} svg:x=\"{}\" \
                 svg:y=\"{}\" svg:width=\"{}\" fo:min-height=\"{}\"><draw:text-box>\
                 <text:p text:style-name=\"NotenLauf\">{lauf}</text:p></draw:text-box></draw:frame>",
                text_xml(&format!("{rel}#fussnoten")),
                kopf(z_index),
                cm(0.05 * b),
                cm(oben),
                cm(breite),
                cm(noetig)
            );
        } else {
            anhang = fussnoten;
        }
    }
    if let Some(q) = quelle {
        let _ = write!(
            x,
            "<draw:frame draw:style-name=\"Rahmen\" draw:name=\"{}\" {} svg:x=\"{}\" \
             svg:y=\"{}\" svg:width=\"{}\" fo:min-height=\"{}\"><draw:text-box>\
             <text:p text:style-name=\"NotenLauf\">{}</text:p></draw:text-box></draw:frame>",
            text_xml(&format!("{rel}#quelle")),
            kopf(z_index + 1),
            cm(0.05 * b),
            cm(h - RAND_UNTEN_CM - quelle_hoehe),
            cm(0.9 * b),
            cm(quelle_hoehe),
            text_xml(&q)
        );
    }
    SeitenAusgabe { xml: x, anhang }
}

/// Bildname im Paket aus der `rel` der Seite.
fn bildpfad(rel: &str, belegt: &mut HashSet<String>) -> String {
    let ohne = rel.rsplit_once('.').map_or(rel, |(a, _)| a);
    let sauber: String = ohne
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '/' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let sauber = sauber.trim_matches('/').replace("..", "_");
    let mut p = format!("Pictures/{sauber}.jpg");
    let mut n = 1;
    while !belegt.insert(p.clone()) {
        n += 1;
        p = format!("Pictures/{sauber}-{n}.jpg");
    }
    p
}

fn stile_xml(groessen: &[(i64, i64)], anhang: Option<usize>) -> String {
    let mut x = format!(
        "{KOPF}<office:document-styles {NS}>\
         <office:font-face-decls><style:font-face style:name=\"{SCHRIFT}\" \
         svg:font-family=\"'{SCHRIFT}'\" style:font-family-generic=\"roman\" \
         style:font-pitch=\"variable\"/></office:font-face-decls>\
         <office:styles><style:default-style style:family=\"paragraph\">\
         <style:paragraph-properties fo:margin-top=\"0cm\" fo:margin-bottom=\"0cm\"/>\
         <style:text-properties style:font-name=\"{SCHRIFT}\" fo:font-size=\"12pt\" \
         fo:language=\"de\" fo:country=\"DE\"/></style:default-style>\
         <style:style style:name=\"Standard\" style:family=\"paragraph\" style:class=\"text\"/>\
         <style:style style:name=\"Frame\" style:family=\"graphic\"><style:graphic-properties fo:padding=\"0cm\" fo:border=\"none\" \
         style:background-transparency=\"100%\" draw:stroke=\"none\"/></style:style>\
         </office:styles><office:automatic-styles>"
    );
    for (i, (br, ho)) in groessen.iter().enumerate() {
        let _ = write!(
            x,
            "<style:page-layout style:name=\"PL{i}\"><style:page-layout-properties \
             fo:page-width=\"{:.3}cm\" fo:page-height=\"{:.3}cm\" style:print-orientation=\"portrait\" \
             fo:margin=\"{}\"/></style:page-layout>",
            *br as f64 / 1000.0,
            *ho as f64 / 1000.0,
            if anhang == Some(i) { "2cm" } else { "0cm" }
        );
    }
    x.push_str("</office:automatic-styles><office:master-styles>");
    for i in 0..groessen.len() {
        let _ = write!(
            x,
            "<style:master-page style:name=\"M{i}\" style:page-layout-name=\"PL{i}\"/>"
        );
    }
    x.push_str("</office:master-styles></office:document-styles>");
    x
}

fn manifest_xml(bilder: &[String]) -> String {
    let mut x = format!(
        "{KOPF}<manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\" \
         manifest:version=\"1.2\"><manifest:file-entry manifest:full-path=\"/\" \
         manifest:version=\"1.2\" manifest:media-type=\"application/vnd.oasis.opendocument.text\"/>\
         <manifest:file-entry manifest:full-path=\"content.xml\" manifest:media-type=\"text/xml\"/>\
         <manifest:file-entry manifest:full-path=\"styles.xml\" manifest:media-type=\"text/xml\"/>"
    );
    for b in bilder {
        let _ = write!(
            x,
            "<manifest:file-entry manifest:full-path=\"{}\" manifest:media-type=\"image/jpeg\"/>",
            maskieren(b)
        );
    }
    x.push_str("</manifest:manifest>");
    x
}

impl Exportformat for OdtFelder {
    fn name(&self) -> &'static str {
        NAME.t()
    }

    fn endung(&self) -> &'static str {
        "odt"
    }

    fn schreiben(
        &self,
        seiten: &[(String, &Seite)],
        o: &ExportOptionen,
        ziel: &mut dyn Write,
    ) -> io::Result<()> {
        let mut bau = Bau::default();
        let mut groessen: Vec<(i64, i64)> = Vec::new();
        let mut belegt = HashSet::new();
        let mut bilder: Vec<(String, Vec<u8>)> = Vec::new();
        let mut seiten_xml = String::new();
        // Anhang „Lesarten“: je Fotoseite (Name, Lesarten); sein Seitenformat (A4 mit Rand).
        let mut anhang: Vec<(String, Vec<String>)> = Vec::new();
        let mut anhang_layout: Option<usize> = None;
        // Aufbau der Seitenabsätze: Stil je Seitengröße, erster ohne Umbruch.
        let mut absatzstile = String::new();
        for (n, (k, s)) in auswaehlen(seiten, o)?.into_iter().enumerate() {
            let foto = (self.foto)(&k.pfad);
            let (b, h) = seitengroesse(foto.as_ref());
            let g = ((b * 1000.0).round() as i64, (h * 1000.0).round() as i64);
            let m = groessen.iter().position(|x| *x == g).unwrap_or_else(|| {
                groessen.push(g);
                let m = groessen.len() - 1;
                let _ = write!(
                    absatzstile,
                    "<style:style style:name=\"S{m}\" style:family=\"paragraph\" \
                     style:master-page-name=\"M{m}\"><style:paragraph-properties \
                     fo:break-before=\"page\"/></style:style>\
                     <style:style style:name=\"S{m}E\" style:family=\"paragraph\" \
                     style:master-page-name=\"M{m}\"/>"
                );
                m
            });
            let bild = match foto.as_ref().and_then(|f| f.jpeg.as_ref()) {
                Some(jpeg) if o.foto_hintergrund => {
                    let p = bildpfad(&k.pfad, &mut belegt);
                    bilder.push((p.clone(), jpeg.clone()));
                    Some(p)
                }
                _ => None,
            };
            let inhalt = seite_bauen(
                &mut bau,
                self.je,
                &k.pfad,
                n + 1,
                s,
                o,
                (b, h),
                bild.as_deref(),
            );
            let stil = if n == 0 {
                format!("S{m}E")
            } else {
                format!("S{m}")
            };
            let _ = write!(
                seiten_xml,
                "<text:p text:style-name=\"{stil}\">{}</text:p>",
                inhalt.xml
            );
            if !inhalt.anhang.is_empty() {
                let titel = s
                    .doc()
                    .get("bild")
                    .and_then(Value::as_str)
                    .map_or_else(|| k.pfad.clone(), |b| format!("{} · {b}", k.pfad));
                anhang.push((titel, inhalt.anhang));
            }
        }
        if !anhang.is_empty() {
            let a = groessen.len();
            let _ = write!(
                absatzstile,
                "<style:style style:name=\"Anhang\" style:family=\"paragraph\" \
                 style:master-page-name=\"M{a}\"><style:paragraph-properties \
                 fo:break-before=\"page\" fo:margin-bottom=\"0.3cm\"/><style:text-properties \
                 style:font-name=\"{SCHRIFT}\" fo:font-size=\"14pt\" fo:font-weight=\"bold\"/>\
                 </style:style>"
            );
            groessen.push(((BREITE_A4 * 1000.0) as i64, (HOEHE_A4 * 1000.0) as i64));
            anhang_layout = Some(a);
            seiten_xml.push_str("<text:p text:style-name=\"Anhang\">Lesarten</text:p>");
            for (titel, noten) in &anhang {
                let _ = write!(
                    seiten_xml,
                    "<text:p text:style-name=\"AnhangKopf\">{}</text:p>",
                    text_xml(titel)
                );
                for (i, t) in noten.iter().enumerate() {
                    let _ = write!(
                        seiten_xml,
                        "<text:p text:style-name=\"Fussnote\"><text:span text:style-name=\"Fnr\">{}</text:span> {}</text:p>",
                        i + 1,
                        text_xml(t)
                    );
                }
            }
        }
        if groessen.is_empty() {
            seiten_xml.push_str("<text:p text:style-name=\"Standard\"/>");
            groessen.push(((BREITE_A4 * 1000.0) as i64, (HOEHE_A4 * 1000.0) as i64));
        }
        let hintergrund = if o.foto_hintergrund {
            "<style:style style:name=\"Hintergrund\" style:family=\"graphic\" style:parent-style-name=\"Frame\">\
             <style:graphic-properties style:wrap=\"run-through\" style:run-through=\"background\" \
             style:protect=\"position size\" style:vertical-pos=\"from-top\" \
             style:vertical-rel=\"page\" style:horizontal-pos=\"from-left\" \
             style:horizontal-rel=\"page\" fo:padding=\"0cm\" fo:border=\"none\" \
             draw:luminance=\"40%\" draw:image-opacity=\"40%\"/></style:style>"
        } else {
            ""
        };
        let content = format!(
            "{KOPF}<office:document-content {NS}>\
             <office:font-face-decls><style:font-face style:name=\"{SCHRIFT}\" \
             svg:font-family=\"'{SCHRIFT}'\" style:font-family-generic=\"roman\" \
             style:font-pitch=\"variable\"/></office:font-face-decls>\
             <office:automatic-styles>\
             <style:style style:name=\"Rahmen\" style:family=\"graphic\" style:parent-style-name=\"Frame\">\
             <style:graphic-properties style:wrap=\"run-through\" style:run-through=\"foreground\" \
             style:vertical-pos=\"from-top\" style:vertical-rel=\"page\" \
             style:horizontal-pos=\"from-left\" style:horizontal-rel=\"page\" \
             fo:padding=\"0cm\" fo:border=\"none\" style:background-transparency=\"100%\" draw:stroke=\"none\"/></style:style>{hintergrund}\
             <style:style style:name=\"RahmenGedreht\" style:family=\"graphic\">\
             <style:graphic-properties fo:padding=\"0cm\" fo:border=\"none\" draw:fill=\"none\" \
             draw:stroke=\"none\"/></style:style>\
             <style:style style:name=\"Fnr\" style:family=\"text\">\
             <style:text-properties style:text-position=\"super 58%\"/></style:style>\
             <style:style style:name=\"Fussnote\" style:family=\"paragraph\">\
             <style:text-properties style:font-name=\"{SCHRIFT}\" fo:font-size=\"9pt\"/></style:style>\
             <style:style style:name=\"NotenLauf\" style:family=\"paragraph\">\
             <style:paragraph-properties fo:margin-top=\"0cm\" fo:margin-bottom=\"0cm\"/>\
             <style:text-properties style:font-name=\"{SCHRIFT}\" fo:font-size=\"{LESARTEN_PT}pt\"/></style:style>\
             <style:style style:name=\"AnhangKopf\" style:family=\"paragraph\">\
             <style:paragraph-properties fo:margin-top=\"0.3cm\" fo:margin-bottom=\"0.1cm\"/>\
             <style:text-properties style:font-name=\"{SCHRIFT}\" fo:font-size=\"11pt\" fo:font-weight=\"bold\"/></style:style>\
             {absatzstile}{}</office:automatic-styles>\
             <office:body><office:text>{seiten_xml}</office:text></office:body>\
             </office:document-content>",
            bau.stile
        );
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        let gepackt = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        let roh = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        zip.start_file("mimetype", roh).map_err(io::Error::other)?;
        zip.write_all(b"application/vnd.oasis.opendocument.text")?;
        let namen: Vec<String> = bilder.iter().map(|(p, _)| p.clone()).collect();
        for (name, inhalt) in [
            ("META-INF/manifest.xml", manifest_xml(&namen)),
            ("content.xml", content),
            ("styles.xml", stile_xml(&groessen, anhang_layout)),
        ] {
            zip.start_file(name, gepackt).map_err(io::Error::other)?;
            zip.write_all(inhalt.as_bytes())?;
        }
        for (p, bytes) in &bilder {
            zip.start_file(p.as_str(), roh).map_err(io::Error::other)?;
            zip.write_all(bytes)?;
        }
        let bytes = zip.finish().map_err(io::Error::other)?.into_inner();
        ziel.write_all(&bytes)
    }
}
