//! Satz der Spiegelseite (Task 25e): reine Geometrie, wo jede Zeile steht, wie groß die
//! Schrift ist, wie die Teile einer Zeile gestaucht und wie die Zeile gedreht wird.
//!
//! Alle Längen sind Bruchteile der Fotobreite (`x`) bzw. -höhe (`y`); `groesse` ist ein
//! Bruchteil der Fotohöhe. Das Seitenverhältnis (`verhaeltnis` = Breite / Höhe) rechnet
//! Schriftbreiten in Fotobreiten um. Gebogene Grundlinien werden gerade gesetzt (eine
//! robuste Gerade durch ihre Punkte, siehe [`winkel`]), nie gebogen.

use std::ops::Range;

use serde_json::{Map, Value};

use crate::felder::{felder, nur_text, zuordnung};
use crate::kurzschrift::klammern;
use crate::seite::Seite;
use crate::zeilen_bearbeiten::zeilenhoehe;
use crate::zeilenmodell::aus_auszeichnung;

/// Schriftgröße je Feld = dieser Anteil des mittleren Zeilenabstands.
pub const GROESSE_ZU_ABSTAND: f64 = 0.62;
/// Grenzen der waagerechten Skalierung je Teil.
pub const SKALA_MIN: f64 = 0.7;
pub const SKALA_MAX: f64 = 1.4;
/// Abstand zu einem Teil ohne bekannten Anfang, in em.
const LUECKE_EM: f64 = 0.5;
/// Kleinere `y`-Abstände zählen nicht als Zeilenabstand (gleiche Zeile nebeneinander).
const MIN_ABSTAND: f64 = 0.004;
/// Der Zeilenabstand eines Feldes bleibt zwischen diesen Vielfachen der Zeilenhöhe der
/// Seite (B-I1: ein großer Sprung oder zwei Zeilen allein blähen die Schrift nie auf).
const ABSTAND_MIN: f64 = 0.5;
const ABSTAND_MAX: f64 = 1.5;
/// R92/R104: Passt ein Lauf (siehe [`teile_setzen`]) selbst bei [`SKALA_MIN`] nicht, wird
/// **seine** Schrift kleiner, nie unter diesen Anteil der Schrift des Feldes; die anderen
/// Läufe der Zeile behalten ihre.
pub const SCHRIFT_MIN: f64 = 0.6;
/// R104: So weit rechts darf ein Text höchstens enden (Rand der Seite).
const SEITENRAND: f64 = 1.0;
/// U2: größter Drehwinkel einer Zeile (Grad); ein steilerer Wert ist ein Messfehler.
pub const WINKEL_MAX_GRAD: f64 = 8.0;
/// U2: Eine Grundlinie, deren Sehne kürzer als so viele Schriftgrößen ist, misst ihren
/// Winkel nicht selbst; sie nimmt den mittleren ihres Feldes (sonst 0).
const SEHNE_MIN_EM: f64 = 4.0;
/// R106 A: Weicht der Winkel einer Zeile um mehr als so viel (Grad) vom Median ihrer
/// Nachbarn ab, gilt der Median.
const WINKEL_AUSREISSER_GRAD: f64 = 2.0;
/// R106 A: So viele nächste Zeilen zählen höchstens als Nachbarn.
const NACHBARN: usize = 6;
/// R107: Ein Feld (bzw. seine Seitenhälfte) mit weniger Zeilen mit verlässlichem Winkel
/// behält seine eigenen Winkel.
const VERLAESSLICH_MIN: usize = 4;
/// R106 C: Abstand zweier Zeilen, die einander waagerecht überdecken, in Schriftgrößen,
/// bei dem ihre Zeichen (rund 1,04 em hoch) sich noch nicht sichtbar überlappen.
const ABSTAND_EM: f64 = 0.84;
/// Stufen des Anteils der Schrift bei engem Abstand: Beim Tippen springt die Schrift einer
/// engen Nachbarzeile so nicht mit jedem Buchstaben.
const ANTEIL_STUFEN: f64 = 20.0;
/// R106 D: Leere Teile vor dem ersten Text stehen zwischen diesen Abständen (em) links von
/// ihm: weit genug, um sie einzeln zu treffen, und noch im Klickband der Zeile.
const LEER_NAH_EM: f64 = 0.25;
const LEER_FERN_EM: f64 = 0.8;
/// R106 E: Ein Text zählt erst als Hindernis, wenn er so weit (em) hinter dem Anfang des
/// letzten Laufs beginnt; näher daran stehen beide ohnehin übereinander.
const HINDERNIS_MIN_EM: f64 = 1.5;
/// Schritt, mit dem zu breite Läufe enger als [`SKALA_MIN`] werden, und wie weit höchstens,
/// um vor einem Nachbarn zu enden (danach berühren sie ihn lieber, als unlesbar zu werden).
const ENGER_SCHRITT: f64 = 0.85;
const ENGER_MIN: f64 = 0.6;

/// Breite eines Textes in Einheiten der Fotobreite.
pub trait Breitenmass {
    /// Breite von `text` bei Schriftgröße `groesse` (Bruchteil der Fotohöhe).
    fn breite(&self, text: &str, groesse: f64) -> f64;
}

/// Grobe Breitentabelle für eine Times-artige Serifenschrift.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Schaetzbreite {
    /// Breite / Höhe des Fotos.
    pub verhaeltnis: f64,
}

fn em_breite(c: char) -> f64 {
    match c {
        'i' | 'l' | '.' | ',' | ';' | ':' | '\'' | '|' | '!' => 0.28,
        'm' | 'w' => 0.78,
        'M' | 'W' => 0.94,
        '∿' => 1.0,
        c if c.is_uppercase() => 0.68,
        _ => 0.47,
    }
}

impl Breitenmass for Schaetzbreite {
    fn breite(&self, text: &str, groesse: f64) -> f64 {
        text.chars().map(em_breite).sum::<f64>() * groesse / self.verhaeltnis
    }
}

/// Ein Teil einer Zeile (zwischen Tabulatoren), gesetzt.
#[derive(Debug, Clone, PartialEq)]
pub struct TeilSatz {
    /// Modellzeichen `[von, bis)` (ohne den Tabulator).
    pub von: usize,
    pub bis: usize,
    pub x0: f64,
    /// Ende des gesetzten Textes (Anfang + natürliche Breite × `skala`).
    pub x1: f64,
    pub skala: f64,
    /// Schriftgröße dieses Teils (R104: höchstens die des Feldes, mindestens
    /// [`SCHRIFT_MIN`] davon).
    pub groesse: f64,
}

/// Eine gesetzte Zeile.
#[derive(Debug, Clone, PartialEq)]
pub struct ZeilenSatz {
    pub zeile: usize,
    pub feld: usize,
    /// Lotrechte Mitte der Zeile (Bruchteil der Fotohöhe).
    pub y: f64,
    /// Waagerechter Bereich der Zeile, in dem ihre Teile stehen (`x0`/`x1`, sonst bzw.
    /// ohne Lage der Kasten des Feldes).
    pub x0: f64,
    pub x1: f64,
    /// Drehung im Bogenmaß (sichtbarer Winkel, positiv = im Uhrzeigersinn, y wächst nach unten).
    pub winkel: f64,
    /// Punkt der Zeile, um den sie gedreht ist (Bruchteil der Fotobreite; dort gilt `y`): ihre
    /// Mitte, ohne `x0`/`x1` die Mitte ihrer Grundlinie (R106 B).
    pub drehpunkt: f64,
    /// Schriftgröße des Feldes; ein Teil kann kleiner sein ([`TeilSatz::groesse`]).
    pub groesse: f64,
    pub teile: Vec<TeilSatz>,
    /// Die Zeile hat kein `y`; ihre Stelle ist geschätzt.
    pub ohne_lage: bool,
    /// Die Auszeichnung der Zeile ist als Modell nicht darstellbar (App zeigt Klammern).
    pub quelltext: bool,
}

/// Ein Feld mit seiner Schriftgröße.
#[derive(Debug, Clone, PartialEq)]
pub struct FeldSatz {
    pub kasten: [f64; 4],
    pub groesse: f64,
}

/// Der Satz einer Seite.
#[derive(Debug, Clone, PartialEq)]
pub struct Satz {
    pub felder: Vec<FeldSatz>,
    pub zeilen: Vec<ZeilenSatz>,
}

fn zahl(z: &Map<String, Value>, k: &str) -> Option<f64> {
    z.get(k).and_then(Value::as_f64).filter(|v| v.is_finite())
}

fn median(mut v: Vec<f64>) -> Option<f64> {
    if v.is_empty() {
        return None;
    }
    v.sort_by(f64::total_cmp);
    let n = v.len();
    Some(if n % 2 == 1 {
        v[n / 2]
    } else {
        (v[n / 2 - 1] + v[n / 2]) / 2.0
    })
}

/// Punkte der `grundlinie` in Bildmaßen (x mal `verhaeltnis`, damit x und y dieselbe Einheit
/// haben: Bruchteile der Fotohöhe), nach x geordnet.
fn grundlinie(z: &Map<String, Value>, verhaeltnis: f64) -> Vec<[f64; 2]> {
    let mut p: Vec<[f64; 2]> = z
        .get("grundlinie")
        .and_then(Value::as_array)
        .map(|l| {
            l.iter()
                .filter_map(|p| {
                    let a = p.as_array()?;
                    let (x, y) = (a.first()?.as_f64()?, a.get(1)?.as_f64()?);
                    (x.is_finite() && y.is_finite()).then_some([x * verhaeltnis, y])
                })
                .collect()
        })
        .unwrap_or_default();
    p.sort_by(|a, b| a[0].total_cmp(&b[0]));
    p
}

/// Waagerechte Mitte der `grundlinie` (Bruchteil der Fotobreite), `None` ohne zwei Punkte.
fn grundlinie_mitte(z: &Map<String, Value>) -> Option<f64> {
    let p = grundlinie(z, 1.0);
    (p.len() >= 2).then(|| (p[0][0] + p[p.len() - 1][0]) / 2.0)
}

/// Winkel der Grundlinie und die Länge ihrer Sehne (beides in Bildmaßen), `None` ohne
/// zwei Punkte.
///
/// U2 (zu stark gedreht): Nicht die Sehne vom ersten zum letzten Punkt – deren Enden sitzen
/// oft auf Ober- und Unterlängen oder Schnörkeln –, sondern der Median der Steigungen aller
/// Punktpaare (Theil-Sen); ab fünf Punkten ohne den ersten und letzten. Das Seitenverhältnis
/// ist eingerechnet (x in Fotohöhen).
fn winkel_roh(z: &Map<String, Value>, verhaeltnis: f64) -> Option<(f64, f64)> {
    let mut p = grundlinie(z, verhaeltnis);
    if p.len() < 2 {
        return None;
    }
    let sehne = p[p.len() - 1][0] - p[0][0];
    if p.len() >= 5 {
        p = p[1..p.len() - 1].to_vec();
    }
    let mut steigungen = Vec::new();
    for a in 0..p.len() {
        for b in a + 1..p.len() {
            let dx = p[b][0] - p[a][0];
            if dx > 1e-9 {
                steigungen.push((p[b][1] - p[a][1]) / dx);
            }
        }
    }
    let m = median(steigungen)?;
    Some((m.atan(), sehne))
}

/// Winkel höchstens ±[`WINKEL_MAX_GRAD`]; unter 0,2° ungedreht bleibt Sache der Zeichner.
fn winkel_begrenzt(w: f64) -> f64 {
    let max = WINKEL_MAX_GRAD.to_radians();
    w.clamp(-max, max)
}

/// Woher die Nachbarn einer Zeile kommen (R107): ihr Feld und ihre Seitenhälfte (`rechts`).
type Gruppe = (usize, bool);

/// R106 A, R107: Der Winkel `w` der Zeile `i`, oder der Median ihrer nächsten Zeilen, wenn er
/// mehr als [`WINKEL_AUSREISSER_GRAD`] davon abweicht. Nachbarn sind die bis zu
/// [`NACHBARN`] nach `y` nächsten Zeilen ihrer Gruppe mit verlässlichem eigenem Winkel
/// (`eigene`). Hat die Gruppe (mit der Zeile selbst) weniger als [`VERLAESSLICH_MIN`]
/// solche Zeilen, bleibt `w`. `lage` = (Gruppe, y) je Zeile.
fn winkel_mit_nachbarn(i: usize, w: f64, lage: &[(Gruppe, f64)], eigene: &[Option<f64>]) -> f64 {
    let (gruppe, y) = lage[i];
    let mut nah: Vec<(f64, f64)> = (0..lage.len())
        .filter(|&j| j != i && lage[j].0 == gruppe)
        .filter_map(|j| Some(((lage[j].1 - y).abs(), winkel_begrenzt(eigene[j]?))))
        .collect();
    if nah.len() + usize::from(eigene[i].is_some()) < VERLAESSLICH_MIN {
        return w;
    }
    nah.sort_by(|a, b| a.0.total_cmp(&b.0));
    nah.truncate(NACHBARN);
    let mitte = median(nah.into_iter().map(|n| n.1).collect()).unwrap_or(w);
    if (w - mitte).abs() > WINKEL_AUSREISSER_GRAD.to_radians() {
        mitte
    } else {
        w
    }
}

/// Sortierte Tabstopps der Seite.
fn tabstopps(s: &Seite) -> Vec<f64> {
    let mut st: Vec<f64> = s
        .doc()
        .get("tabstopps")
        .and_then(Value::as_array)
        .map(|l| l.iter().filter_map(Value::as_f64).collect())
        .unwrap_or_default();
    st.sort_by(f64::total_cmp);
    st
}

/// Der Platz einer Zeile für [`teile_setzen`].
struct Platz {
    /// Anfang und Ende der Schrift (`x0`/`x1`, sonst der Kasten des Feldes).
    x0: f64,
    x1: f64,
    /// `x0` steht in der Zeile: Hier beginnt die Schrift (R106 D).
    x0_bekannt: bool,
    /// Schriftgröße des Feldes.
    groesse: f64,
    /// Höchster Anteil daran (R106 C), zwischen [`SCHRIFT_MIN`] und 1.
    anteil_max: f64,
    /// Texte anderer Zeilen auf gleicher Höhe beginnen hier (R106 E).
    hindernisse: Vec<f64>,
}

/// Setzt die Teile einer Zeile (Regel R68).
///
/// * Anfang eines Teils: Teil 0 bei `spalten[0]`, sonst `x0` der Zeile; Teil k >= 1 bei
///   `spalten[k]`, sonst beim Tabstopp `k` (der letzte, wenn es weniger Stopps als Tabs
///   gibt), sonst direkt hinter dem vorigen Teil. Nie vor dem Ende des vorigen Teils plus
///   Lücke (0,5 em in Fotobreite).
/// * **R106 D, R107:** Hat die Zeile ein `x0`, beginnt der erste Teil mit Text immer dort. Die
///   leeren Teile davor nehmen keinen Platz ein: mit bekannter Spalte links vom Text stehen
///   sie dort, sonst dicht links vor ihm (für Schreibmarke und Klick; [`leere_davor`]).
///   Spalten für Teile hinter ihm gelten nur, wenn sie rechts von `x0` liegen (R108).
///   Ohne `x0` ist der Anfang der Schrift nicht bekannt, sie behalten ihre Lücken.
/// * Ein Teil mit bekanntem Anfang und die Teile ohne bekannten Anfang dahinter bilden
///   einen Lauf. Verfügbar ist die Breite von seinem Anfang bis zum nächsten bekannten
///   Anfang minus Lücke, im letzten Lauf bis `x1`; natürlich ist die Summe der
///   Teilbreiten plus Lücken. Eine Skala für den ganzen Lauf, begrenzt auf [0,7; 1,4]
///   (sonst 1,0), gilt für Teile und Lücken.
/// * **R104:** Jeder Lauf wird für sich eingepasst. Reicht 0,7 nicht, wird nur seine Schrift
///   kleiner, höchstens bis [`SCHRIFT_MIN`]. Ist er auch dann zu breit, nutzt er den freien
///   Platz bis zum Anfang des nächsten Laufs, der letzte den bis zum nächsten Text auf
///   gleicher Höhe (R106 E), höchstens bis zum Rand der Seite. Nur wenn
///   er selbst darüber hinausreicht, rückt der nächste Lauf nach rechts (er wird dabei enger,
///   aber nicht kleiner). Liefe die Zeile dann über diese Grenze, werden zuerst die zu
///   breiten Läufe enger als 0,7, zuletzt die ganze Zeile, damit nichts abgeschnitten wird.
/// * **R106 E:** Beginnt der letzte Lauf rechts von `x1`, ist sein Platz der freie bis zu
///   dieser Grenze (ohne Dehnung).
/// * Die Listenansicht lässt bei Tabs ganz ohne Stopps 1,4 em Abstand, die Spiegelseite
///   0,5 em.
fn teile_setzen(
    teile: &[(usize, usize, String)],
    breiten: &[f64],
    spalten: &[Option<f64>],
    stopps: &[f64],
    platz: &Platz,
    verhaeltnis: f64,
) -> Vec<TeilSatz> {
    let n = teile.len();
    let groesse = platz.groesse;
    let em = groesse / verhaeltnis;
    let luecke = LUECKE_EM * em;
    // Bekannter Anfang je Teil; nur Teile mit eigenem Stopp (nicht der letzte für alle
    // weiteren Tabs) beginnen einen neuen Lauf.
    let mut bekannt: Vec<Option<f64>> = (0..n)
        .map(|k| {
            spalten
                .get(k)
                .copied()
                .flatten()
                .or_else(|| k.checked_sub(1).and_then(|k| stopps.get(k).copied()))
        })
        .collect();
    // R106 D, R107: Mit `x0` beginnt der erste Text dort; die leeren Teile davor stellt
    // `leere_davor`.
    let erster = if platz.x0_bekannt {
        teile
            .iter()
            .position(|t| !t.2.trim().is_empty())
            .unwrap_or(0)
    } else {
        0
    };
    if let Some(b) = bekannt.get_mut(erster) {
        let text = platz.x0_bekannt && !teile[erster].2.trim().is_empty();
        *b = b.filter(|_| !text).or(Some(platz.x0));
        // R108: Eine Spalte, die nicht rechts vom Textanfang liegt, widerspricht `x0`; die
        // Teile dahinter folgen dann dem Text, statt ihm den Platz zu nehmen.
        if text {
            for b in &mut bekannt[erster + 1..] {
                *b = b.filter(|x| *x > platz.x0);
            }
        }
    }
    let grenze = platz
        .hindernisse
        .iter()
        .copied()
        .filter(|h| {
            let letzter = bekannt.iter().rev().flatten().next().copied();
            letzter.is_some_and(|a| *h > a + HINDERNIS_MIN_EM * em)
        })
        .min_by(f64::total_cmp)
        .map_or(SEITENRAND, |h| (h - luecke).min(SEITENRAND));
    let x1 = platz.x1;
    // Jeder Lauf für sich: Anfang, Ende seines Platzes, natürliche Breite bei der Schrift
    // des Feldes und der Anteil der Schrift, mit dem er bei 0,7 passt.
    let mut laeufe: Vec<Lauf> = Vec::new();
    let mut a = erster;
    while a < n {
        let mut b = a + 1;
        while b < n && bekannt[b].is_none() {
            b += 1;
        }
        // N3: Ein Anfang am oder hinter dem Seitenrand ließe keinen Platz mehr.
        let anfang = bekannt[a]
            .unwrap_or(platz.x0)
            .clamp(0.0, (SEITENRAND - em).max(0.0));
        let naechster = bekannt.get(b).copied().flatten();
        let frei = naechster.is_none() && anfang >= x1;
        let ende = match naechster {
            Some(k) => k - luecke,
            None if frei => grenze,
            None => x1,
        };
        let natuerlich = breiten[a..b].iter().sum::<f64>() + luecke * (b - a - 1) as f64;
        let anteil = if natuerlich > 0.0 {
            ((ende - anfang) / natuerlich / SKALA_MIN).clamp(SCHRIFT_MIN, platz.anteil_max)
        } else {
            platz.anteil_max
        };
        laeufe.push(Lauf {
            teile: a..b,
            anfang,
            ende,
            natuerlich,
            anteil,
            skala_max: if frei { 1.0 } else { SKALA_MAX },
        });
        a = b;
    }
    let mut enger = 1.0;
    let mut aus = laeufe_stellen(teile, breiten, &laeufe, groesse, luecke, enger);
    let zu_weit = |aus: &[TeilSatz], g: f64| aus.last().is_some_and(|t| t.x1 > g + 1e-9);
    // Weiter rechts als `x1` nur in den freien Platz: die Läufe an der Untergrenze werden so
    // viel enger wie nötig, vor einem Nachbarn nur, solange sie lesbar bleiben.
    for (g, min) in [(grenze.max(x1), ENGER_MIN), (SEITENRAND, 0.1)] {
        while zu_weit(&aus, g.min(SEITENRAND)) && enger * ENGER_SCHRITT >= min {
            enger *= ENGER_SCHRITT;
            aus = laeufe_stellen(teile, breiten, &laeufe, groesse, luecke, enger);
        }
    }
    // N3: Reicht das nicht, rückt die ganze Zeile zusammen.
    if zu_weit(&aus, SEITENRAND)
        && let (Some(von), Some(bis)) = (aus.first().map(|t| t.x0), aus.last().map(|t| t.x1))
        && bis > von
        && von < SEITENRAND
    {
        let f = (SEITENRAND - von) / (bis - von);
        for t in &mut aus {
            t.x0 = von + (t.x0 - von) * f;
            t.x1 = von + (t.x1 - von) * f;
            t.skala *= f;
        }
    }
    leere_davor(teile, breiten, &bekannt[..erster], groesse, em, &mut aus);
    aus
}

/// R106 D, R107: Stellt die leeren Teile vor dem ersten Text, jeden an seine eigene Stelle:
/// bei seiner bekannten Spalte (`bekannt`, ein Eintrag je leerem Teil), wenn sie links vom
/// Text und vom nächsten Teil liegt, sonst dicht links davor (am linken Rand der Seite
/// zusammengeschoben). Leerzeichen darin werden auf ihren Platz gestaucht.
fn leere_davor(
    teile: &[(usize, usize, String)],
    breiten: &[f64],
    bekannt: &[Option<f64>],
    groesse: f64,
    em: f64,
    aus: &mut Vec<TeilSatz>,
) {
    let anzahl = bekannt.len();
    let Some(mut rechts) = aus.first().map(|t| t.x0).filter(|_| anzahl > 0) else {
        return;
    };
    let schritt = if anzahl > 1 {
        ((LEER_FERN_EM - LEER_NAH_EM) / (anzahl - 1) as f64).min(LEER_NAH_EM)
    } else {
        0.0
    };
    let mut davor: Vec<TeilSatz> = Vec::with_capacity(anzahl);
    for k in (0..anzahl).rev() {
        let (von, bis, _) = teile[k];
        let abstand = if k + 1 == anzahl {
            LEER_NAH_EM
        } else {
            schritt
        };
        let dicht = rechts - abstand * em;
        let x0 = bekannt[k].map_or(dicht, |s| s.min(dicht)).max(0.0);
        let skala = if breiten[k] > 0.0 {
            ((rechts - x0) / breiten[k]).clamp(0.0, 1.0)
        } else {
            1.0
        };
        davor.push(TeilSatz {
            von,
            bis,
            x0,
            x1: x0 + breiten[k] * skala,
            skala,
            groesse,
        });
        rechts = x0;
    }
    davor.reverse();
    aus.splice(0..0, davor);
}

/// Ein Lauf einer Zeile (siehe [`teile_setzen`]).
struct Lauf {
    teile: Range<usize>,
    anfang: f64,
    ende: f64,
    /// Breite bei der Schrift des Feldes und Skala 1.
    natuerlich: f64,
    /// Anteil der Schrift des Feldes.
    anteil: f64,
    /// Größte Dehnung, um den Platz zu füllen; darüber bleibt der Lauf ungedehnt.
    skala_max: f64,
}

/// Stellt die Läufe nebeneinander; `enger` staucht die an der Untergrenze der Schrift weiter.
fn laeufe_stellen(
    teile: &[(usize, usize, String)],
    breiten: &[f64],
    laeufe: &[Lauf],
    groesse: f64,
    luecke: f64,
    enger: f64,
) -> Vec<TeilSatz> {
    let mut aus: Vec<TeilSatz> = Vec::with_capacity(teile.len());
    for l in laeufe {
        // Der bekannte Anfang gilt, solange der vorige Text nicht darüber hinausreicht.
        let anfang = match aus.last() {
            Some(v) if v.x1 > l.anfang => v.x1 + luecke * SKALA_MIN,
            _ => l.anfang,
        };
        let breite = l.natuerlich * l.anteil;
        let skala = if breite > 0.0 {
            let roh = (l.ende - anfang) / breite;
            if roh > l.skala_max {
                1.0
            } else if l.anteil <= SCHRIFT_MIN {
                roh.max(SKALA_MIN * enger)
            } else {
                roh.max(SKALA_MIN)
            }
        } else {
            1.0
        };
        let mut x = anfang;
        for k in l.teile.clone() {
            let (von, bis, _) = teile[k];
            let ende = x + breiten[k] * l.anteil * skala;
            aus.push(TeilSatz {
                von,
                bis,
                x0: x,
                x1: ende,
                skala,
                groesse: groesse * l.anteil,
            });
            x = ende + luecke * l.anteil * skala;
        }
    }
    aus
}

/// Eine Zeile vor dem Setzen ihrer Teile.
struct Vorlage {
    stuecke: Vec<(usize, usize, String)>,
    /// Breiten der Teile bei der Schrift des Feldes.
    breiten: Vec<f64>,
    spalten: Vec<Option<f64>>,
    platz: Platz,
}

/// Höhe (Bruchteil der Fotohöhe) der gedrehten Zeile an der Stelle `x`.
fn hoehe_bei(z: &ZeilenSatz, x: f64, verhaeltnis: f64) -> f64 {
    z.y + (x - z.drehpunkt) * verhaeltnis * z.winkel.tan()
}

/// Die Teile mit Text der Zeile `z`.
fn textteile<'a>(z: &'a ZeilenSatz, v: &'a Vorlage) -> impl Iterator<Item = &'a TeilSatz> {
    z.teile
        .iter()
        .zip(&v.stuecke)
        .filter(|(_, s)| !s.2.trim().is_empty())
        .map(|(t, _)| t)
}

/// R106 E: Anfänge der Texte anderer Zeilen, die auf der Höhe der Zeile `i` stehen (näher
/// als [`ABSTAND_EM`]).
fn hindernisse(
    i: usize,
    zeilen: &[ZeilenSatz],
    vorlagen: &[Vorlage],
    verhaeltnis: f64,
) -> Vec<f64> {
    let z = &zeilen[i];
    zeilen
        .iter()
        .zip(vorlagen)
        .enumerate()
        .filter(|&(j, _)| j != i)
        .flat_map(|(_, (a, v))| textteile(a, v).map(move |t| (a, t.x0)))
        .filter(|&(a, x)| {
            let d = hoehe_bei(a, x, verhaeltnis) - hoehe_bei(z, x, verhaeltnis);
            d.abs() < ABSTAND_EM * z.groesse
        })
        .map(|(_, x)| x)
        .collect()
}

/// R106 C: Anteil der Schrift des Feldes, bei dem die Zeile `i` die nächste Zeile, deren
/// Text sie waagerecht überdeckt, nicht überlappt (gemessen, wo sie sich überdecken);
/// abgerundet auf Stufen ([`ANTEIL_STUFEN`]), zwischen [`SCHRIFT_MIN`] und 1.
fn anteil_nach_abstand(
    i: usize,
    zeilen: &[ZeilenSatz],
    vorlagen: &[Vorlage],
    verhaeltnis: f64,
) -> f64 {
    let z = &zeilen[i];
    let mut abstand = f64::INFINITY;
    for (j, (a, v)) in zeilen.iter().zip(vorlagen).enumerate() {
        if j == i || (a.y - z.y).abs() > 4.0 * z.groesse.max(a.groesse) {
            continue;
        }
        for t in textteile(z, &vorlagen[i]) {
            for u in textteile(a, v) {
                let (von, bis) = (t.x0.max(u.x0), t.x1.min(u.x1));
                if bis <= von {
                    continue;
                }
                let d = |x: f64| hoehe_bei(a, x, verhaeltnis) - hoehe_bei(z, x, verhaeltnis);
                let (d0, d1) = (d(von), d(bis));
                // Kreuzen sie sich, ist der Abstand 0.
                abstand = abstand.min(if d0 * d1 <= 0.0 {
                    0.0
                } else {
                    d0.abs().min(d1.abs())
                });
            }
        }
    }
    let anteil = abstand / ABSTAND_EM / z.groesse;
    ((anteil * ANTEIL_STUFEN + 1e-9).floor() / ANTEIL_STUFEN).clamp(SCHRIFT_MIN, 1.0)
}

/// Teile eines Klartextes an `\t`: `(von, bis, text)` in Zeichen. Zeichen in einem der
/// `kurz`-Bereiche (Kurzschrift-Stellen) stehen im Text nur als ein `∿` je Bereich.
fn zerlegen(klar: &str, kurz: &[Range<usize>]) -> Vec<(usize, usize, String)> {
    let mut aus = Vec::new();
    let mut von = 0;
    let mut text = String::new();
    let mut n = 0;
    for c in klar.chars() {
        if c == '\t' {
            aus.push((von, n, std::mem::take(&mut text)));
            von = n + 1;
        } else {
            match kurz.iter().find(|r| r.contains(&n)) {
                Some(r) if r.start == n || n == von => text.push('∿'),
                Some(_) => {}
                None => text.push(c),
            }
        }
        n += 1;
    }
    aus.push((von, n, text));
    aus
}

/// Bereiche der Kurzschrift einer Zeile, die die Spiegelseite (und der Export) nur als `∿`
/// zeigt, nie mit der Lesung der Maschine darin.
///
/// * Zeilen, die das Zeilenmodell darstellt: **Modellzeichen**-Bereiche der Stellen
///   `[?…]`, die nach [`klammern`] Kurzschrift sind (R94).
/// * Quelltext-Zeilen (das Modell lehnt ab; gezeigt mit Klammern): **rohe Zeichen**, und
///   zwar das Innere jeder solchen Stelle `[?…]` (gezählt wie in der Liste,
///   `auszeichnung::zerlegen`: `[?` bis zum nächsten `]`) und das Innere jedes `⟨…⟩`.
///   Die Klammern bleiben sichtbar.
///
/// Die Bereiche sind aufsteigend und überlappen nicht.
pub fn kurzschrift_bereiche(z: &Map<String, Value>) -> Vec<Range<usize>> {
    let text = z.get("text").and_then(Value::as_str).unwrap_or("");
    // R94: ob die k-te Stelle Kurzschrift ist, entscheidet `kurzschrift::klammern`.
    let flags: Vec<bool> = klammern(z).iter().map(|k| k.kurz).collect();
    let kurz = |k: usize| flags.get(k).copied().unwrap_or(false);
    match aus_auszeichnung(text) {
        Ok(m) => m
            .stellen()
            .into_iter()
            .filter(|st| st.herkunft.is_some_and(kurz))
            .map(|st| st.bereich)
            .collect(),
        Err(_) => quelltext_kurzschrift(text, kurz),
    }
}

/// Rohe Zeichenbereiche der Kurzschrift in einer Quelltext-Zeile (siehe
/// [`kurzschrift_bereiche`]).
fn quelltext_kurzschrift(text: &str, kurz: impl Fn(usize) -> bool) -> Vec<Range<usize>> {
    let z: Vec<char> = text.chars().collect();
    let schluss = |von: usize, c: char| z[von..].iter().position(|&x| x == c).map(|p| von + p);
    let mut bereiche = Vec::new();
    // `[?…]`: k zählt die vollständigen Stellen in Textreihenfolge.
    let (mut i, mut k) = (0, 0);
    while i + 1 < z.len() {
        if z[i] == '[' && z[i + 1] == '?' {
            let Some(ende) = schluss(i + 2, ']') else {
                break;
            };
            if kurz(k) && ende > i + 2 {
                bereiche.push(i + 2..ende);
            }
            k += 1;
            i = ende + 1;
        } else {
            i += 1;
        }
    }
    // `⟨…⟩`
    let mut i = 0;
    while i < z.len() {
        if z[i] == '⟨'
            && let Some(ende) = schluss(i + 1, '⟩')
        {
            if ende > i + 1 {
                bereiche.push(i + 1..ende);
            }
            i = ende + 1;
        } else {
            i += 1;
        }
    }
    // Aufsteigend, Überlappungen zusammengefasst.
    bereiche.sort_by_key(|r| r.start);
    let mut aus: Vec<Range<usize>> = Vec::new();
    for r in bereiche {
        match aus.last_mut() {
            Some(l) if r.start < l.end => l.end = l.end.max(r.end),
            _ => aus.push(r),
        }
    }
    aus
}

/// Zeilenabstand auf einer Seite aus reinem Text, Anteil an der Breite des Blatts.
const TEXT_ABSTAND: f64 = 0.03;
/// Rand des Textes auf einer solchen Seite, Anteil an der Breite des Blatts.
const TEXT_RAND: f64 = 0.03;

/// Höhe des gedachten Blatts einer Seite ohne Foto, Anteil an seiner Breite: A4, bei reinem
/// Text so hoch, dass alle Zeilen (und eine neue) darauf Platz haben.
pub fn blatt_hoehe(s: &Seite) -> f64 {
    let a4: f64 = 1.414;
    if nur_text(s) {
        a4.max((s.zeilen_anzahl() + 1) as f64 * TEXT_ABSTAND + 2.0 * TEXT_RAND)
    } else {
        a4
    }
}

/// Höhe der Zeile `i` auf einer Seite aus reinem Text, Bruchteil des Blatts; sonst `None`.
pub fn text_lage(s: &Seite, i: usize) -> Option<f64> {
    (nur_text(s) && i < s.zeilen_anzahl())
        .then(|| (TEXT_RAND + (i as f64 + 0.5) * TEXT_ABSTAND) / blatt_hoehe(s))
}

/// Setzt die Seite: Schriftgröße je Feld, Stelle, Teile, Stauchung und Drehung je Zeile.
pub fn setzen(s: &Seite, verhaeltnis: f64, mass: &dyn Breitenmass) -> Satz {
    let verhaeltnis = if verhaeltnis.is_finite() && verhaeltnis > 0.0 {
        verhaeltnis
    } else {
        1.0
    };
    let mut fl = felder(s);
    let text = nur_text(s);
    if text && let [f] = &mut fl[..] {
        f.kasten = [TEXT_RAND, TEXT_RAND * verhaeltnis, 1.0 - TEXT_RAND, 1.0];
    }
    let zu = zuordnung(s);
    let stopps = tabstopps(s);
    // Reiner Text: Das Blatt wächst mit den Zeilen ([`blatt_hoehe`]), ihr Abstand bleibt.
    let standard = if text {
        TEXT_ABSTAND * verhaeltnis
    } else {
        zeilenhoehe(s)
    };

    // Zeilenabstand je Feld (B-I1): je Zeile der Abstand zur nächsten tieferen Zeile des
    // Feldes, die sie waagerecht überlappt (wie `zeilenhoehe`); ab drei solchen Abständen
    // ihr Median, sonst der kleinste, ohne die Zeilenhöhe der Seite; immer zwischen
    // [`ABSTAND_MIN`] und [`ABSTAND_MAX`] mal der Zeilenhöhe der Seite.
    let abstaende: Vec<f64> = (0..fl.len())
        .map(|f| {
            let kasten = fl[f].kasten;
            let zeilen: Vec<(f64, f64, f64)> = zu
                .iter()
                .enumerate()
                .filter(|&(_, &g)| g == f)
                .filter_map(|(i, _)| {
                    let z = s.zeile(i)?;
                    let y = zahl(z, "y")?;
                    let x0 = zahl(z, "x0").unwrap_or(kasten[0]);
                    let x1 = zahl(z, "x1").unwrap_or(kasten[2]);
                    Some((y, x0.min(x1), x0.max(x1)))
                })
                .collect();
            let ds: Vec<f64> = zeilen
                .iter()
                .filter_map(|&(y, a0, a1)| {
                    zeilen
                        .iter()
                        .filter(|&&(y2, b0, b1)| y2 > y + MIN_ABSTAND && a0 < b1 && b0 < a1)
                        .map(|&(y2, ..)| y2 - y)
                        .min_by(f64::total_cmp)
                })
                .collect();
            let a = if ds.len() >= 3 {
                median(ds).unwrap_or(standard)
            } else {
                ds.into_iter().min_by(f64::total_cmp).unwrap_or(standard)
            };
            a.clamp(ABSTAND_MIN * standard, ABSTAND_MAX * standard)
        })
        .collect();
    let groessen: Vec<f64> = abstaende.iter().map(|a| a * GROESSE_ZU_ABSTAND).collect();

    let mut letzte_y: Vec<Option<f64>> = vec![None; fl.len()];
    let mut zeilen: Vec<ZeilenSatz> = Vec::with_capacity(zu.len());
    let mut vorlagen: Vec<Vorlage> = Vec::with_capacity(zu.len());
    // Verlässlicher eigener Winkel je Zeile und ob sie eine Grundlinie hat.
    let mut eigene: Vec<Option<f64>> = Vec::with_capacity(zu.len());
    let mut mit_grundlinie: Vec<bool> = Vec::with_capacity(zu.len());
    // (Gruppe, y) je Zeile; eine Zeile ohne `seite_teil` steht auf der Hälfte der vorigen.
    let mut lagen: Vec<(Gruppe, f64)> = Vec::with_capacity(zu.len());
    let mut rechts = false;
    for (i, &f) in zu.iter().enumerate() {
        let Some(z) = s.zeile(i) else { continue };
        let kasten = fl[f].kasten;
        let eigene_y = zahl(z, "y");
        let ohne_lage = eigene_y.is_none();
        let y = eigene_y.unwrap_or_else(|| match letzte_y[f] {
            Some(v) => v + abstaende[f],
            None => kasten[1] + abstaende[f] / 2.0,
        });
        letzte_y[f] = Some(y);
        rechts = z
            .get("seite_teil")
            .and_then(Value::as_str)
            .map_or(rechts, |t| t == "rechts");
        lagen.push(((f, rechts), y));
        let lage = |k: &str| zahl(z, k).filter(|_| !ohne_lage);
        let (eigen0, eigen1) = (lage("x0"), lage("x1"));
        let (x0, x1) = (eigen0.unwrap_or(kasten[0]), eigen1.unwrap_or(kasten[2]));
        let text = z.get("text").and_then(Value::as_str).unwrap_or("");
        let (klar, quelltext) = match aus_auszeichnung(text) {
            Ok(m) => (m.klartext(), false),
            Err(_) => (text.to_owned(), true),
        };
        let stuecke = zerlegen(&klar, &kurzschrift_bereiche(z));
        let groesse = groessen[f];
        // U2: Ohne Grundlinie (oder ohne Lage) ungedreht; eine zu kurze Sehne misst nicht
        // selbst.
        let roh = if ohne_lage {
            None
        } else {
            winkel_roh(z, verhaeltnis)
        };
        mit_grundlinie.push(roh.is_some());
        eigene.push(roh.and_then(|(w, sehne)| (sehne >= SEHNE_MIN_EM * groesse).then_some(w)));
        // R106 B: `y` gehört zur Mitte der Grundlinie.
        let drehpunkt = match (eigen0, eigen1) {
            (Some(a), Some(b)) => (a + b) / 2.0,
            _ => grundlinie_mitte(z)
                .filter(|_| !ohne_lage)
                .unwrap_or((x0 + x1) / 2.0),
        };
        vorlagen.push(Vorlage {
            breiten: stuecke
                .iter()
                .map(|(_, _, t)| mass.breite(t, groesse))
                .collect(),
            stuecke,
            spalten: z
                .get("spalten")
                .and_then(Value::as_array)
                .map(|l| l.iter().map(Value::as_f64).collect())
                .unwrap_or_default(),
            platz: Platz {
                x0,
                x1,
                x0_bekannt: eigen0.is_some(),
                groesse,
                anteil_max: 1.0,
                hindernisse: Vec::new(),
            },
        });
        zeilen.push(ZeilenSatz {
            zeile: i,
            feld: f,
            y,
            x0,
            x1,
            winkel: 0.0,
            drehpunkt,
            groesse,
            teile: Vec::new(),
            ohne_lage,
            quelltext,
        });
    }
    // U2: Zeilen mit zu kurzer Sehne nehmen den Median der verlässlichen Zeilen ihrer Gruppe
    // (Feld und Seitenhälfte), sonst 0; alle höchstens ±8°. R106 A: Ausreißer nehmen den der
    // Nachbarn.
    let mitte = |g: Gruppe| {
        let in_gruppe = lagen.iter().zip(&eigene).filter(|(l, _)| l.0 == g);
        median(
            in_gruppe
                .filter_map(|(_, w)| *w)
                .filter(|w| *w != 0.0)
                .collect(),
        )
        .unwrap_or(0.0)
    };
    for (i, z) in zeilen.iter_mut().enumerate() {
        if mit_grundlinie[i] {
            let w = winkel_begrenzt(eigene[i].unwrap_or_else(|| mitte(lagen[i].0)));
            z.winkel = winkel_mit_nachbarn(i, w, &lagen, &eigene);
        }
    }

    // Die Teile: zuerst jede Zeile für sich, dann mit den Texten auf gleicher Höhe (R106 E),
    // zuletzt mit der Schrift nach dem Abstand (R106 C).
    let teile = |v: &Vorlage| {
        teile_setzen(
            &v.stuecke,
            &v.breiten,
            &v.spalten,
            &stopps,
            &v.platz,
            verhaeltnis,
        )
    };
    for (z, v) in zeilen.iter_mut().zip(&vorlagen) {
        z.teile = teile(v);
    }
    let alle: Vec<Vec<f64>> = (0..zeilen.len())
        .map(|i| hindernisse(i, &zeilen, &vorlagen, verhaeltnis))
        .collect();
    for ((z, v), h) in zeilen.iter_mut().zip(&mut vorlagen).zip(alle) {
        if !h.is_empty() {
            v.platz.hindernisse = h;
            z.teile = teile(v);
        }
    }
    let anteile: Vec<f64> = (0..zeilen.len())
        .map(|i| anteil_nach_abstand(i, &zeilen, &vorlagen, verhaeltnis))
        .collect();
    for ((z, v), a) in zeilen.iter_mut().zip(&mut vorlagen).zip(anteile) {
        if a < 1.0 {
            v.platz.anteil_max = a;
            z.teile = teile(v);
        }
    }
    Satz {
        felder: fl
            .iter()
            .zip(&groessen)
            .map(|(f, &g)| FeldSatz {
                kasten: f.kasten,
                groesse: g,
            })
            .collect(),
        zeilen,
    }
}
