//! Registereinträge und ihre Zellen (Task 25l/25m, Rulings R65, R70, R71): [`felder`].
//!
//! Ein **Eintrag** eines Registers liegt zwischen zwei waagerechten Linien (die Linien teilen
//! die Seite in Bereiche) oder, ohne Linie, so hoch wie seine senkrechten Striche – dann nur,
//! wenn seine Striche mit denen eines Nachbareintrags zwischen Linien fluchten (Task 25n: im
//! Fließtext ohne Linien keine Zellen, Nutzer 19.12.2026). Senkrechte
//! (oft schräg gezogene, leicht gebogene, unterbrochene) Striche, die mindestens 60 % der
//! Eintragshöhe überdecken, teilen ihn in **Zellen**; jede Zelle mit Schrift ist ein Feld. Die
//! Zellgrenze folgt dem Strich als Gerade. Was keine Zelle ist (Fließtext, Einträge ohne
//! Striche), bleibt in den Blöcken von unten her (Ruling R62).

use std::collections::HashMap;

use image::GrayImage;

use super::bloecke::{
    Gruppen, SPALTE_BLOCKHOEHE, kasten_der, lesereihenfolge, ueberlapp, zeilen_eigener_tinte,
};
use super::linien::{SPALTENSTRICH_STEIGUNG, Strich};
use super::maske::{KLEINST_PX, Komp};
use super::zeilen::zeilen_im_block;
use super::{LageVorschlag, Px, Vereinigung, r4, tinte};

/// Eine waagerechte Linie teilt die Seite in Einträge, wenn sie mindestens so viel der Breite
/// des Bereichs überspannt (kürzere sind Unterstreichungen).
const LINIE_BREIT: f64 = 0.4;
/// Zwei Linien näher als so viele Zeilenabstände (Doppellinie) begrenzen keinen Eintrag.
const LINIE_DOPPELT: f64 = 0.8;
/// Zellstriche: Neigungen (x je y) von −0,4 bis 0,4 in diesen Schritten.
const STRICH_SCHRITT: f64 = 0.02;
/// Ein Strich darf Lücken bis zu so vielen Zeilenabständen haben (abgesetzt, Schrift kreuzt).
const STRICH_LUECKE: f64 = 1.0;
/// Auf mindestens diesem Anteil seiner Länge liegt Tinte.
const STRICH_DICHTE: f64 = 0.55;
/// Neben einem Zellstrich läuft beiderseits ein freier Kanal: in einem der Abstände (Pixel)
/// aus diesem Bereich liegt entlang des Strichs …
const KANAL: std::ops::RangeInclusive<i64> = 6..=10;
/// … höchstens dieser Anteil seiner Tinte (Buchstaben, die zufällig auf einer Geraden
/// übereinander stehen, haben Nachbarn: 0,2–0,6) …
const KANAL_FREI: f64 = 0.12;
/// … oder höchstens dieser, wenn der Strich dicht ist ([`KANAL_DICHT`]) und eine Seite frei
/// ([`KANAL_EINSEITIG`]; Schrift, die einen Strich berührt).
const KANAL_LOCKER: f64 = 0.18;
const KANAL_DICHT: f64 = 0.7;
/// … und auf einer Seite höchstens so viel.
const KANAL_EINSEITIG: f64 = 0.1;
/// Ein Strich ist dünn: auf mindestens diesem Anteil seiner Tinte ist der waagerechte Lauf
/// höchstens [`DUENN_PX`] Pixel breit.
const DUENN_ANTEIL: f64 = 0.6;
const DUENN_PX: u32 = 7;
/// Zwei Striche liegen mindestens so weit (Pixel) auseinander.
const STRICH_ABSTAND: f64 = 12.0;
/// Halbe Dicke eines Zellstrichs (Pixel); daneben bleiben noch [`ZELLE_SAUM`] Pixel frei.
const STRICH_HALB: f64 = 2.0;
/// Am Zellstrich bleiben so viele Pixel neben seinem Lauf frei (sein Saum ist keine Schrift).
const ZELLE_SAUM: f64 = 2.0;
/// Ohne begrenzende Linien: ein Strich ist mindestens so viele Zeilenabstände lang …
const OFFEN_KURZ: f64 = 1.2;
/// … und der Eintrag (mindestens zwei Striche gleicher Höhe) so hoch – es sei denn, er reicht
/// an eine Linie heran: dann genügt [`OFFEN_KURZ`].
const OFFEN_HOCH: f64 = 1.8;
/// Enden die Striche so nah (Zeilenabstände) an einer Linie, reicht der Eintrag bis zu ihr.
const OFFEN_AN_LINIE: f64 = 0.6;
/// Ein Eintrag ohne Linie reicht so viele Zeilenabstände über und unter seine Striche.
const OFFEN_RAND: f64 = 0.3;
/// Ohne Linie auf beiden Seiten ist ein Zellstrich mindestens so lang wie dieser Anteil der
/// mittleren Länge der Striche seiner Gruppe.
const GRUPPE_LAENGE: f64 = 0.75;
/// Splitter: Zellen schmaler als dieser Anteil des Zeilenabstands …
const SPLITTER: f64 = 0.4;
/// … oder mit weniger Tinte (Pixel) …
const ZELLE_TINTE: usize = 2 * KLEINST_PX as usize;
/// … oder ohne eigenen Schriftzug gehen in die Nachbarzelle. Ein Strichrest (kein Schriftzug)
/// ist höchstens so breit (Anteil von A) …
const REST_BREIT: f64 = 0.25;
/// … und mindestens so hoch (Anteil von A, und doppelt so hoch wie breit).
const REST_HOCH: f64 = 0.6;

/// Grenze eines Eintrags oben oder unten: eine waagerechte Linie oder eine feste Höhe.
#[derive(Debug, Clone, Copy)]
enum Grenze<'a> {
    Linie(&'a Strich),
    Fest(f64),
}

impl Grenze<'_> {
    /// Höhe (Pixel) an der Stelle `x`.
    fn y(self, x: f64) -> f64 {
        match self {
            Grenze::Linie(s) => s.quer_bei(x.max(0.0) as u32),
            Grenze::Fest(y) => y,
        }
    }

    fn ist_linie(self) -> bool {
        matches!(self, Grenze::Linie(_))
    }
}

/// Ein Zellstrich `x = c + m · y` (Pixel), Tinte von `s` bis `e` (Höhe).
#[derive(Debug, Clone, Copy)]
struct Teiler {
    c: f64,
    m: f64,
    s: f64,
    e: f64,
    n: u32,
}

impl Teiler {
    fn x(&self, y: f64) -> f64 {
        self.c + self.m * y
    }
    fn laenge(&self) -> f64 {
        self.e - self.s
    }
}

/// Ein Registereintrag: Grenzen, waagerechte Spanne (Pixel) und Zellstriche (links → rechts).
#[derive(Debug)]
struct Eintrag<'a> {
    oben: Grenze<'a>,
    unten: Grenze<'a>,
    x0: f64,
    x1: f64,
    teiler: Vec<Teiler>,
    /// Zeilenabstand (Pixel), mit dem der Eintrag gefunden wurde.
    a: f64,
}

/// Längster Lauf von Tinte entlang `x = xm + m · (y − ym)` für `y` in `ya..yb`, Lücken bis
/// `luecke` Pixel überbrückt: (Anfang, Ende, Tinte).
fn lauf(
    maske: &GrayImage,
    xm: f64,
    m: f64,
    ym: f64,
    ya: u32,
    yb: u32,
    luecke: u32,
) -> (u32, u32, u32) {
    let w = i64::from(maske.width());
    // (Anfang, Ende, Tinte)
    type Lauf = (u32, u32, u32);
    let (mut best, mut cur): (Lauf, Option<Lauf>) = ((0, 0, 0), None);
    for y in ya..yb {
        let xx = (xm + m * (f64::from(y) - ym)).round() as i64;
        if xx < 0 || xx >= w || !tinte(maske, xx as u32, y) {
            continue;
        }
        cur = match cur {
            Some((s, e, n)) if y - e <= luecke => Some((s, y + 1, n + 1)),
            alt => {
                if let Some(a) = alt
                    && a.1 - a.0 > best.1 - best.0
                {
                    best = a;
                }
                Some((y, y + 1, 1))
            }
        };
    }
    if let Some(a) = cur
        && a.1 - a.0 > best.1 - best.0
    {
        best = a;
    }
    best
}

/// Tinte entlang der Geraden von `s` bis `e`.
fn tinte_entlang(maske: &GrayImage, xm: f64, m: f64, ym: f64, s: u32, e: u32) -> u32 {
    let w = i64::from(maske.width());
    (s..e)
        .filter(|&y| {
            let xx = (xm + m * (f64::from(y) - ym)).round() as i64;
            xx >= 0 && xx < w && tinte(maske, xx as u32, y)
        })
        .count() as u32
}

/// Wie viele Pixel der Tinte entlang der Geraden (von `s` bis `e`) in einem waagerechten Lauf
/// von höchstens [`DUENN_PX`] Pixeln liegen (ein Strich ist dünn; Buchstaben, die zufällig
/// übereinander stehen, sind breiter).
fn duenn_anteil(maske: &GrayImage, xm: f64, m: f64, ym: f64, s: u32, e: u32) -> f64 {
    let w = i64::from(maske.width());
    let mut n = 0u32;
    for y in s..e {
        let xx = (xm + m * (f64::from(y) - ym)).round() as i64;
        if xx < 0 || xx >= w || !tinte(maske, xx as u32, y) {
            continue;
        }
        let ink = |x: i64| x >= 0 && x < w && tinte(maske, x as u32, y);
        let grenze = i64::from(DUENN_PX);
        let links = (1..=grenze).take_while(|d| ink(xx - d)).count() as i64;
        let rechts = (1..=grenze).take_while(|d| ink(xx + d)).count() as i64;
        if links + rechts < grenze {
            n += 1;
        }
    }
    f64::from(n)
}

/// Zellstriche zwischen `oben` und `unten` von `x0` bis `x1` (Pixel): gerade Linien mit
/// Neigung bis [`SPALTENSTRICH_STEIGUNG`] (≈ ±22°; Dickert V: oft 12–18°), auf denen ein Lauf
/// Tinte (Lücken bis [`STRICH_LUECKE`] × A) mindestens `bedarf` lang ist und zu
/// [`STRICH_DICHTE`] belegt, mit freiem Kanal beiderseits ([`KANAL_FREI`]). Gezählt wird längs der Linie
/// (Hough-artig), weil Schrift, die einen Strich kreuzt, ihn für die Strichverfolgung
/// unterbricht, und weil von Hand gezogene Striche leicht gebogen sind. Je Strich der
/// stärkste (längste) Kandidat; links → rechts.
fn kandidaten(
    maske: &GrayImage,
    x: (f64, f64),
    oben: Grenze,
    unten: Grenze,
    a: f64,
    mindest: f64,
) -> Vec<Teiler> {
    let h = maske.height();
    let schritte = (SPALTENSTRICH_STEIGUNG / STRICH_SCHRITT).round() as i64;
    let luecke = (STRICH_LUECKE * a).max(1.0) as u32;
    let (xa, xb) = (
        x.0.max(0.0) as u32,
        (x.1.max(0.0) as u32).min(maske.width()),
    );
    let mut kand: Vec<Teiler> = Vec::new();
    for xi in xa..xb {
        let xf = f64::from(xi);
        let (o, u) = (oben.y(xf), unten.y(xf));
        let (ya, yb) = (
            (o + 3.0).ceil().max(0.0) as u32,
            ((u - 3.0).floor().max(0.0) as u32).min(h),
        );
        if yb <= ya + 2 {
            continue;
        }
        let noetig = mindest;
        if f64::from(yb - ya) < noetig {
            continue;
        }
        let ym = (o + u) / 2.0;
        for k in -schritte..=schritte {
            let m = k as f64 * STRICH_SCHRITT;
            let (s, e, n) = lauf(maske, xf, m, ym, ya, yb, luecke);
            let len = f64::from(e - s);
            if len < noetig.max(3.0) || f64::from(n) < STRICH_DICHTE * len {
                continue;
            }
            let kanal = |seite: f64| {
                KANAL
                    .map(|d| tinte_entlang(maske, xf + seite * d as f64, m, ym, s, e))
                    .min()
                    .unwrap_or(0)
            };
            let k = f64::from(kanal(-1.0).max(kanal(1.0))) / f64::from(n);
            let dicht = f64::from(n) / len;
            let k_min = f64::from(kanal(-1.0).min(kanal(1.0))) / f64::from(n);
            if k > KANAL_LOCKER
                || (k > KANAL_FREI && (dicht < KANAL_DICHT || k_min > KANAL_EINSEITIG))
            {
                continue;
            }
            if duenn_anteil(maske, xf, m, ym, s, e) < DUENN_ANTEIL * f64::from(n) {
                continue;
            }
            kand.push(Teiler {
                c: xf - m * ym,
                m,
                s: f64::from(s),
                e: f64::from(e),
                n,
            });
        }
    }
    // die längsten zuerst; je Strich einer (in seiner Nähe kein zweiter)
    kand.sort_by(|p, q| {
        q.laenge()
            .total_cmp(&p.laenge())
            .then(q.n.cmp(&p.n))
            .then(p.c.total_cmp(&q.c))
    });
    let mut gewaehlt: Vec<Teiler> = Vec::new();
    for t in kand {
        let frei = gewaehlt.iter().all(|g| {
            let y = (t.s.max(g.s) + t.e.min(g.e)) / 2.0;
            let y = if t.e.min(g.e) > t.s.max(g.s) {
                y
            } else {
                (t.s + t.e) / 2.0
            };
            (g.x(y) - t.x(y)).abs() > STRICH_ABSTAND
        });
        if frei {
            gewaehlt.push(t);
        }
    }
    let ym = |t: &Teiler| (t.s + t.e) / 2.0;
    gewaehlt.sort_by(|p, q| p.x(ym(p)).total_cmp(&q.x(ym(q))));
    gewaehlt
}

fn median(mut v: Vec<f64>) -> Option<f64> {
    v.sort_by(f64::total_cmp);
    v.get(v.len() / 2).copied()
}

/// Die Einträge im Bereich zwischen `oben` und `unten` (von `x.0` bis `x.1`): Striche ab
/// [`OFFEN_KURZ`] × A, nach ihrer Höhe gruppiert (überdecken einander zur Hälfte; Höhe der
/// Gruppe: Median der Anfänge und Enden). Reicht eine Gruppe bis auf [`OFFEN_AN_LINIE`] × A an eine Linie heran, beginnt bzw. endet der Eintrag
/// dort, sonst [`OFFEN_RAND`] × A über bzw. unter den Strichen (die Höhe der Striche gilt als
/// Eintragshöhe). Ein Eintrag zwischen zwei Linien braucht einen Strich; an einer Linie
/// [`OFFEN_STRICHE`] Striche und [`OFFEN_KURZ`] × A Höhe; ganz ohne Linie ebenso viele Striche
/// und [`OFFEN_HOCH`] × A (ob er gilt, entscheidet dann [`eintraege`]).
/// Zellstriche sind die Striche der Gruppe, die mindestens [`SPALTE_BLOCKHOEHE`] der
/// Eintragshöhe überdecken (Ruling R65, gemessen am Eintrag, R70).
fn eintraege_im_bereich<'a>(
    maske: &GrayImage,
    x: (f64, f64),
    oben: Grenze<'a>,
    unten: Grenze<'a>,
    a: f64,
) -> Vec<Eintrag<'a>> {
    let mut kand = kandidaten(maske, x, oben, unten, a, OFFEN_KURZ * a);
    kand.sort_by(|p, q| p.s.total_cmp(&q.s));
    let mut gruppen: Vec<(f64, f64, Vec<Teiler>)> = Vec::new();
    for t in kand {
        match gruppen.iter_mut().find(|g| {
            let ov = t.e.min(g.1) - t.s.max(g.0);
            ov >= 0.5 * t.laenge().min(g.1 - g.0)
        }) {
            Some(g) => {
                g.0 = g.0.min(t.s);
                g.1 = g.1.max(t.e);
                g.2.push(t);
            }
            None => gruppen.push((t.s, t.e, vec![t])),
        }
    }
    let mut aus = Vec::new();
    for (_, _, mut st) in gruppen {
        // Höhe der Gruppe: Median der Anfänge und Enden (ein Strich, der über eine Lücke bis in
        // die Linie läuft, zählt nicht)
        let s = median(st.iter().map(|t| t.s).collect()).unwrap_or(0.0);
        let e = median(st.iter().map(|t| t.e).collect()).unwrap_or(0.0);
        let ys = (s + e) / 2.0;
        st.sort_by(|p, q| p.x(ys).total_cmp(&q.x(ys)));
        let xg = st.iter().map(|t| t.x(ys)).sum::<f64>() / st.len() as f64;
        let an_oben = oben.ist_linie() && s - oben.y(xg) <= OFFEN_AN_LINIE * a;
        let an_unten = unten.ist_linie() && unten.y(xg) - e <= OFFEN_AN_LINIE * a;
        let top = if an_oben { oben.y(xg) } else { s };
        let bot = if an_unten { unten.y(xg) } else { e };
        let he = bot - top;
        let passt = match (an_oben, an_unten) {
            (true, true) => true,
            (true, false) | (false, true) => st.len() >= OFFEN_STRICHE && he >= OFFEN_KURZ * a,
            (false, false) => st.len() >= OFFEN_STRICHE && he >= OFFEN_HOCH * a,
        };
        if !passt {
            continue;
        }
        // ohne Linie auf beiden Seiten ist die Höhe nur geschätzt: dann auch nicht viel kürzer
        // als die Striche der Gruppe sonst (ein Buchstabe, der zufällig gerade steht)
        let laenge = median(st.iter().map(Teiler::laenge).collect()).unwrap_or(0.0);
        let noetig = if an_oben && an_unten {
            SPALTE_BLOCKHOEHE * he
        } else {
            (SPALTE_BLOCKHOEHE * he).max(GRUPPE_LAENGE * laenge)
        };
        let teiler: Vec<Teiler> = st.into_iter().filter(|t| t.laenge() >= noetig).collect();
        if teiler.is_empty() {
            continue;
        }
        let (x0, x1) = x;
        aus.push(Eintrag {
            oben: if an_oben {
                oben
            } else {
                Grenze::Fest(s - OFFEN_RAND * a)
            },
            unten: if an_unten {
                unten
            } else {
                Grenze::Fest(e + OFFEN_RAND * a)
            },
            x0,
            x1,
            teiler,
            a,
        });
    }
    aus
}

/// Die Einträge mit Zellstrichen im Bereich `px`: Die waagerechten Linien, die mindestens
/// [`LINIE_BREIT`] seiner Breite überspannen, teilen ihn in Bereiche (oben und unten der Rand,
/// dazwischen je zwei Linien; Doppellinien unter [`LINIE_DOPPELT`] × A begrenzen nichts); in
/// jedem Bereich [`eintraege_im_bereich`].
fn eintraege<'a>(maske: &GrayImage, px: Px, striche: &'a [Strich], a: f64) -> Vec<Eintrag<'a>> {
    let breite = f64::from(px.x1 - px.x0);
    let mitte = (px.x0 + px.x1) / 2;
    let mut linien: Vec<&Strich> = striche
        .iter()
        .filter(|s| {
            s.waagerecht
                && s.lang
                && ueberlapp(s.anfang(), s.ende(), px.x0, px.x1) >= LINIE_BREIT * breite
        })
        .collect();
    linien.sort_by(|p, q| p.quer_bei(mitte).total_cmp(&q.quer_bei(mitte)));
    // Zeilenabstand der Register: Ein Eintrag hat meist zwei Zeilen; bei mindestens
    // [`REGISTER_EINTRAEGE`] Bereichen zwischen Linien höchstens die halbe mittlere Höhe
    // (der Abstand der ganzen Seite fasst in dichten Registern beide Zeilen zu einer zusammen)
    let hoehen: Vec<f64> = linien
        .windows(2)
        .map(|p| p[1].quer_bei(mitte) - p[0].quer_bei(mitte))
        .filter(|&d| d > 0.0)
        .collect();
    let a = match median(hoehen.clone()) {
        Some(m) if hoehen.len() >= REGISTER_EINTRAEGE => a.min(m / 2.0),
        _ => a,
    };
    let mut grenzen: Vec<Grenze> = vec![Grenze::Fest(f64::from(px.y0))];
    grenzen.extend(linien.iter().map(|&s| Grenze::Linie(s)));
    grenzen.push(Grenze::Fest(f64::from(px.y1)));
    let mut aus = Vec::new();
    for paar in grenzen.windows(2) {
        let (oben, unten) = (paar[0], paar[1]);
        // die ganze Breite: Linien enden oft vor der ersten Zelle (Name), dort gilt ihr Ende
        let x = (f64::from(px.x0), f64::from(px.x1));
        let xm = (x.0 + x.1) / 2.0;
        if unten.y(xm) - oben.y(xm) < LINIE_DOPPELT * a {
            continue;
        }
        aus.extend(eintraege_im_bereich(maske, x, oben, unten, a));
    }
    // Spalten eines Registers laufen über mehrere Einträge: ein Eintrag zwischen zwei Linien
    // gilt, wenn mindestens [`FLUCHTEND`] seiner Striche (bei weniger Strichen alle) mit
    // Strichen eines anderen Eintrags fluchten oder er mindestens [`EINZELN_STRICHE`] Striche
    // hat (eine einzelne Tabellenzeile). Zufällig gerade übereinanderstehende Buchstaben im
    // Fließtext fluchten nicht und haben keine Linien.
    let mitte_x = |t: &Teiler| t.x((t.s + t.e) / 2.0);
    let gerahmt = |e: &Eintrag| e.oben.ist_linie() && e.unten.ist_linie();
    // wie viele Striche von `i` mit Strichen eines der Einträge `mit` fluchten
    let fluchtend = |i: usize, mit: &dyn Fn(usize) -> bool| {
        aus[i]
            .teiler
            .iter()
            .filter(|t| {
                (0..aus.len()).any(|j| {
                    j != i
                        && mit(j)
                        && aus[j]
                            .teiler
                            .iter()
                            .any(|u| (mitte_x(u) - mitte_x(t)).abs() <= FLUCHT_X * a)
                })
            })
            .count()
    };
    let mut gilt: Vec<bool> = (0..aus.len())
        .map(|i| {
            let e = &aus[i];
            gerahmt(e)
                && (fluchtend(i, &|_| true) >= FLUCHTEND.min(e.teiler.len())
                    || e.teiler.len() >= EINZELN_STRICHE)
        })
        .collect();
    // Ein Eintrag, den nicht zwei Linien begrenzen, gehört zum Register, wenn seine Striche mit
    // denen eines geltenden Nachbareintrags (höchstens [`OFFEN_NACHBAR`] × A darüber oder
    // darunter) fluchten – so wächst das Register von seinen gerahmten Einträgen aus
    let xm = (f64::from(px.x0) + f64::from(px.x1)) / 2.0;
    let abstand = |p: &Eintrag, q: &Eintrag| {
        let (p0, p1) = (p.oben.y(xm), p.unten.y(xm));
        let (q0, q1) = (q.oben.y(xm), q.unten.y(xm));
        (q0 - p1).max(p0 - q1).max(0.0)
    };
    loop {
        let neu: Vec<usize> = (0..aus.len())
            .filter(|&i| {
                !gilt[i]
                    && !gerahmt(&aus[i])
                    && fluchtend(i, &|j| {
                        gilt[j] && abstand(&aus[i], &aus[j]) <= OFFEN_NACHBAR * a
                    }) >= OFFEN_FLUCHTEND
            })
            .collect();
        if neu.is_empty() {
            break;
        }
        for i in neu {
            gilt[i] = true;
        }
    }
    aus.into_iter()
        .zip(gilt)
        .filter(|(_, g)| *g)
        .map(|(e, _)| e)
        .collect()
}

/// Zwei Striche verschiedener Einträge fluchten, wenn sie (je in ihrer Mitte) höchstens so
/// viele Zeilenabstände auseinander liegen (von Hand gezogene Spalten wandern etwas) …
const FLUCHT_X: f64 = 1.0;
/// … und so viele Striche eines Eintrags müssen fluchten.
const FLUCHTEND: usize = 2;
/// Ein Eintrag, den nicht zwei Linien begrenzen, gilt nur, wenn so viele seiner Striche mit
/// Strichen eines geltenden Nachbareintrags fluchten (Registertabelle; im Fließtext ohne
/// Linien gibt es keine Zellen, Nutzer 19.12.2026) …
const OFFEN_FLUCHTEND: usize = 3;
/// … der höchstens so viele Zeilenabstände über oder unter ihm liegt.
const OFFEN_NACHBAR: f64 = 4.0;
/// Ohne Linie oben oder unten braucht ein Eintrag so viele Striche.
const OFFEN_STRICHE: usize = 3;
/// Ein Eintrag zwischen zwei Linien ohne fluchtende Striche braucht so viele Striche.
const EINZELN_STRICHE: usize = 3;

/// So viele Bereiche zwischen Linien braucht die Schätzung des Zeilenabstands aus den
/// Einträgen.
const REGISTER_EINTRAEGE: usize = 3;

/// Ein Strichrest (kein Schriftzug): ein dünner, langer Zug – senkrecht höchstens
/// [`REST_BREIT`] × A breit und [`REST_HOCH`] × A hoch, doppelt so hoch wie breit (Rest eines
/// Zellstrichs), oder ebenso waagerecht (Strich in einer leeren Zelle, Rest einer Linie).
fn strichrest(k: Px, a: f64) -> bool {
    let (kw, kh) = (f64::from(k.x1 - k.x0), f64::from(k.y1 - k.y0));
    let duenn = |q: f64, l: f64| q <= REST_BREIT * a && l >= (REST_HOCH * a).max(2.0 * q);
    duenn(kw, kh) || duenn(kh, kw)
}

/// Ein Block aus nichts als Strichresten ([`strichrest`]), kleiner als dieser Anteil der
/// Seitenfläche, ist kein Feld (keine Schrift, Nutzer 18.12.2026).
const STRICH_FELD: f64 = 0.01;

/// Blattkante (nur ohne Schrift, R88): so viele Zeilenabstände breit ist der Randstreifen an
/// jeder Seite …
const KANTE_STREIFEN: f64 = 1.5;
/// … und so nah (Pixel) liegt ein Block an der Kante der Seitenfläche an.
const KANTE_NAH: u32 = 3;
/// An der erkannten Seitenfläche trägt ein Block mit so vielen Buchstaben Schrift …
const KANTE_SCHRIFT: usize = 3;
/// … ein Buchstabe ist mindestens so hoch …
const BUCHSTABE_HOCH: f64 = 0.4;
/// … und höchstens so breit (Zeilenabstände; breiter ist ein Kantenstück).
const BUCHSTABE_BREIT: f64 = 2.0;

/// Eine Zelle im Bau: ihre Pixel (Index im Bild), ihr Rechteck und je Komponente (Nummer − 1)
/// die Zahl ihrer Pixel in der Zelle und deren Rechteck.
#[derive(Default)]
struct Zelle {
    pixel: Vec<usize>,
    k: Option<Px>,
    komp: HashMap<usize, (u32, Px)>,
}

fn dazu(k: Option<Px>, x: u32, y: u32) -> Px {
    match k {
        None => Px {
            x0: x,
            y0: y,
            x1: x + 1,
            y1: y + 1,
        },
        Some(k) => Px {
            x0: k.x0.min(x),
            y0: k.y0.min(y),
            x1: k.x1.max(x + 1),
            y1: k.y1.max(y + 1),
        },
    }
}

/// Die Zellen eines Eintrags: Komponenten (ab [`KLEINST_PX`], noch nicht `vergeben`), deren
/// Mitte im Eintrag liegt, Pixel für Pixel zwischen den Zellstrichen geteilt (ohne den Strich
/// und seinen Saum). **Keine Splitter:** Zellen schmaler als [`SPLITTER`] × A, mit weniger als
/// [`ZELLE_TINTE`] Pixeln oder ohne eigenen Schriftzug (eine Komponente ab [`KLEINST_PX`], die
/// mindestens zur Hälfte – ohne die Strichbänder – in der Zelle liegt und kein Strichrest ist)
/// gehen in die nächste Nachbarzelle desselben Eintrags. Ergebnis: die Komponenten und die
/// Zellen (Rechteck, Pixel) links → rechts; `None`, wenn keine Zelle einen eigenen Schriftzug
/// hat (die Tinte bleibt dann in ihren Blöcken, R71).
#[allow(clippy::type_complexity)]
fn zellen_des_eintrags(
    e: &Eintrag,
    g: &Gruppen,
    w: u32,
    vergeben: &[bool],
) -> Option<(Vec<usize>, Vec<(Px, Vec<usize>)>)> {
    let a = e.a;
    let ks: Vec<usize> = g
        .komps
        .iter()
        .enumerate()
        .filter(|&(i, k)| {
            let (cx, cy) = (f64::from(k.x0 + k.x1) / 2.0, f64::from(k.y0 + k.y1) / 2.0);
            !vergeben[i]
                && k.n >= KLEINST_PX
                && cx >= e.x0
                && cx <= e.x1
                && cy >= e.oben.y(cx)
                && cy <= e.unten.y(cx)
        })
        .map(|(i, _)| i)
        .collect();
    if ks.is_empty() {
        return None;
    }
    let rand = STRICH_HALB + ZELLE_SAUM;
    let n = e.teiler.len();
    let mut zellen: Vec<Zelle> = (0..=n).map(|_| Zelle::default()).collect();
    let mut frei: HashMap<usize, u32> = HashMap::new();
    for &i in &ks {
        let k: &Komp = &g.komps[i];
        for y in k.y0..k.y1 {
            let yf = f64::from(y);
            for x in k.x0..k.x1 {
                let p = y as usize * w as usize + x as usize;
                if g.lab[p] as usize != i + 1 {
                    continue;
                }
                let xf = f64::from(x);
                let z = e.teiler.iter().filter(|t| t.x(yf) + rand < xf).count();
                if e.teiler.get(z).is_some_and(|t| xf >= t.x(yf) - rand) {
                    continue; // im Band des Strichs
                }
                let c = &mut zellen[z];
                c.pixel.push(p);
                c.k = Some(dazu(c.k, x, y));
                let eintrag = c.komp.entry(i).or_insert((
                    0,
                    Px {
                        x0: x,
                        y0: y,
                        x1: x + 1,
                        y1: y + 1,
                    },
                ));
                eintrag.0 += 1;
                eintrag.1 = dazu(Some(eintrag.1), x, y);
                *frei.entry(i).or_insert(0) += 1;
            }
        }
    }
    // Breite, eigener Schriftzug
    let rest = |k: Px| strichrest(k, a);
    let mitte_y = |c: &Zelle| c.k.map_or(0.0, |k| f64::from(k.y0 + k.y1) / 2.0);
    let breite = |z: usize, c: &Zelle| -> f64 {
        let Some(k) = c.k else { return 0.0 };
        let y = mitte_y(c);
        let links = z.checked_sub(1).map(|i| e.teiler[i].x(y) + rand);
        let rechts = e.teiler.get(z).map(|t| t.x(y) - rand);
        match (links, rechts) {
            (Some(l), Some(r)) => r - l,
            (Some(l), None) => f64::from(k.x1) - l,
            (None, Some(r)) => r - f64::from(k.x0),
            (None, None) => f64::from(k.x1 - k.x0),
        }
    };
    let eigen = |c: &Zelle| {
        c.komp.iter().any(|(i, &(cnt, k))| {
            cnt >= KLEINST_PX && 2 * cnt >= frei.get(i).copied().unwrap_or(0) && !rest(k)
        })
    };
    let mit: Vec<usize> = (0..=n).filter(|&z| !zellen[z].pixel.is_empty()).collect();
    let gut: Vec<bool> = (0..=n)
        .map(|z| {
            let c = &zellen[z];
            !c.pixel.is_empty()
                && c.pixel.len() >= ZELLE_TINTE
                && breite(z, c) >= SPLITTER * a
                && eigen(c)
        })
        .collect();
    if !mit.iter().any(|&z| gut[z]) {
        return None;
    }
    // Splitter in die nächste gute Nachbarzelle (nach dem Abstand der Tinte)
    let mut uf = Vereinigung::neu(n + 1);
    for &z in mit.iter().filter(|&&z| !gut[z]) {
        let k = zellen[z].k.expect("Zelle mit Tinte");
        let abstand = |j: usize| {
            let q = zellen[j].k.expect("Zelle mit Tinte");
            if q.x1 <= k.x0 {
                k.x0 - q.x1
            } else {
                q.x0.saturating_sub(k.x1)
            }
        };
        let links = mit.iter().rev().find(|&&j| j < z && gut[j]).copied();
        let rechts = mit.iter().find(|&&j| j > z && gut[j]).copied();
        let ziel = match (links, rechts) {
            (Some(l), Some(r)) => Some(if abstand(l) <= abstand(r) { l } else { r }),
            (l, r) => l.or(r),
        };
        if let Some(j) = ziel {
            uf.verbinde(z, j);
        }
    }
    let mut aus: Vec<(Px, Vec<usize>)> = Vec::new();
    for gruppe in uf.gruppen() {
        let mut pixel = Vec::new();
        let mut k: Option<Px> = None;
        for z in gruppe {
            let c = &mut zellen[z];
            pixel.append(&mut c.pixel);
            if let Some(q) = c.k {
                k = Some(match k {
                    None => q,
                    Some(p) => Px {
                        x0: p.x0.min(q.x0),
                        y0: p.y0.min(q.y0),
                        x1: p.x1.max(q.x1),
                        y1: p.y1.max(q.y1),
                    },
                });
            }
        }
        if let Some(k) = k {
            aus.push((k, pixel));
        }
    }
    aus.sort_by_key(|(k, _)| k.x0);
    Some((ks, aus))
}

/// Komponenten liegen nahe beieinander (ein Block): waagerecht höchstens so viele
/// Zeilenabstände auseinander …
const NAH_WAAG: f64 = 0.5;
/// … und senkrecht höchstens so viele (wie das Verschmieren der Blöcke von unten her).
const NAH_SENK: f64 = 1.2;
/// Ein kleiner Rest (niedriger als so viele Zeilenabstände …
const KLEIN_HOCH: f64 = 1.5;
/// … und schmaler als dieser Anteil der Bildbreite) …
const KLEIN_BREIT: f64 = 0.04;
/// … kommt zu einer Zelle, deren Rechteck er auf so viele Zeilenabstände nahe kommt; sonst
/// ist er, wie ein Rest schmaler als [`SCHMAL`] × A, kein Block (wie in `gruppen`).
const KLEIN_NAH: f64 = 0.5;
const SCHMAL: f64 = 0.3;

/// Die Komponenten `ks` in Gruppen, deren Rechtecke einander nahe kommen ([`NAH_WAAG`],
/// [`NAH_SENK`]), jede Gruppe in der Reihenfolge von `ks`.
fn nach_naehe(ks: &[usize], kasten: &impl Fn(usize) -> Px, a: f64) -> Vec<Vec<usize>> {
    let mut uf = Vereinigung::neu(ks.len());
    let (dw, ds) = (NAH_WAAG * a, NAH_SENK * a);
    for (i, &ki) in ks.iter().enumerate() {
        let p = kasten(ki);
        for (j, &kj) in ks.iter().enumerate().skip(i + 1) {
            let q = kasten(kj);
            let lx = f64::from(p.x0.max(q.x0)) - f64::from(p.x1.min(q.x1));
            let ly = f64::from(p.y0.max(q.y0)) - f64::from(p.y1.min(q.y1));
            if lx <= dw && ly <= ds {
                uf.verbinde(i, j);
            }
        }
    }
    uf.gruppen()
        .into_iter()
        .map(|g| g.into_iter().map(|i| ks[i]).collect())
        .collect()
}

/// Hängt die Komponenten `teil` (Rechteck `k`) an die nächste Zelle eines Eintrags, deren
/// Höhenband sie überlappen und der sie waagerecht auf [`KLEIN_NAH`] × A nahe kommen;
/// `false`, wenn keine so nahe ist.
fn zur_zelle(stuecke: &mut [Stueck], teil: &[usize], k: Px, g: &Gruppen, w: u32, a: f64) -> bool {
    // nur neben der Zelle in ihrem Höhenband (Task 25n: eine Unterlänge des Nachbarn darüber
    // oder darunter vergrößert die Zelle nicht)
    let abstand = |z: &Px| {
        let lx = (f64::from(k.x0.max(z.x0)) - f64::from(k.x1.min(z.x1))).max(0.0);
        let ly = f64::from(k.y0.max(z.y0)) - f64::from(k.y1.min(z.y1));
        if ly > 0.0 { f64::INFINITY } else { lx }
    };
    let mut beste: Option<(f64, usize, usize)> = None;
    for (i, s) in stuecke.iter().enumerate() {
        if let Stueck::Eintrag(_, zellen) = s {
            for (j, (z, _)) in zellen.iter().enumerate() {
                let d = abstand(z);
                if d <= KLEIN_NAH * a && beste.is_none_or(|b| d < b.0) {
                    beste = Some((d, i, j));
                }
            }
        }
    }
    let Some((_, i, j)) = beste else {
        return false;
    };
    let Stueck::Eintrag(gesamt, zellen) = &mut stuecke[i] else {
        return false;
    };
    let (z, pixel) = &mut zellen[j];
    for &c in teil {
        let q = &g.komps[c];
        for y in q.y0..q.y1 {
            for x in q.x0..q.x1 {
                let p = y as usize * w as usize + x as usize;
                if g.lab[p] as usize == c + 1 {
                    pixel.push(p);
                }
            }
        }
    }
    let verein = |p: Px, q: Px| Px {
        x0: p.x0.min(q.x0),
        y0: p.y0.min(q.y0),
        x1: p.x1.max(q.x1),
        y1: p.y1.max(q.y1),
    };
    *z = verein(*z, k);
    *gesamt = verein(*gesamt, k);
    true
}

/// Ein Daumen (Finger, Nagel) an der erkannten Seitenfläche: ein kleiner Block (höchstens
/// [`DAUMEN_GROSS`] Zeilenabstände breit und hoch), dessen Tinte zu mehr als der Hälfte in
/// Komponenten liegt, die an der Kante der Seitenfläche anliegen, und von denen eine dick ist
/// (mindestens [`DAUMEN_KERN`] ihrer Pixel liegen tiefer als [`KERN_TIEFE`] Pixel im Zug –
/// Schrift ist dünner; der Umriss eines Nagels, den die Seitenfläche abschneidet, nicht).
fn fremd_am_rand(g: &Gruppen, w: u32, k: Px, ks: &[usize], seite: Px) -> bool {
    let a = g.a;
    if f64::from(k.x1 - k.x0) > DAUMEN_GROSS * a || f64::from(k.y1 - k.y0) > DAUMEN_GROSS * a {
        return false;
    }
    let liegt_an = |c: &Komp| {
        c.x0 <= seite.x0 + KANTE_NAH
            || c.y0 <= seite.y0 + KANTE_NAH
            || c.x1 + KANTE_NAH >= seite.x1
            || c.y1 + KANTE_NAH >= seite.y1
    };
    let gesamt: u32 = ks.iter().map(|&i| g.komps[i].n).sum();
    let an: Vec<usize> = ks
        .iter()
        .copied()
        .filter(|&i| liegt_an(&g.komps[i]))
        .collect();
    let an_n: u32 = an.iter().map(|&i| g.komps[i].n).sum();
    2 * an_n > gesamt && an.iter().any(|&i| kern_anteil(g, w, i) >= DAUMEN_KERN)
}

/// Anteil der Pixel der Komponente `i`, um die waagerecht und senkrecht je [`KERN_TIEFE`]
/// Pixel Tinte liegt (der Kern eines dicken Zugs).
fn kern_anteil(g: &Gruppen, w: u32, i: usize) -> f64 {
    let c = &g.komps[i];
    let h = (g.lab.len() / w.max(1) as usize) as i64;
    let ink = |x: i64, y: i64| {
        x >= 0
            && y >= 0
            && x < i64::from(w)
            && y < h
            && g.lab[y as usize * w as usize + x as usize] > 0
    };
    let t = i64::from(KERN_TIEFE);
    let (mut n, mut kern) = (0u32, 0u32);
    for y in c.y0..c.y1 {
        for x in c.x0..c.x1 {
            if g.lab[y as usize * w as usize + x as usize] as usize != i + 1 {
                continue;
            }
            n += 1;
            let (xi, yi) = (i64::from(x), i64::from(y));
            if (1..=t)
                .all(|d| ink(xi - d, yi) && ink(xi + d, yi) && ink(xi, yi - d) && ink(xi, yi + d))
            {
                kern += 1;
            }
        }
    }
    if n == 0 {
        0.0
    } else {
        f64::from(kern) / f64::from(n)
    }
}

/// Ein Daumen ist höchstens so viele Zeilenabstände breit und hoch …
const DAUMEN_GROSS: f64 = 4.0;
/// … und mindestens dieser Anteil einer anliegenden Komponente ist Kern ([`kern_anteil`]).
const DAUMEN_KERN: f64 = 0.25;
/// Tiefe (Pixel) des Kerns eines dicken Zugs.
const KERN_TIEFE: u32 = 3;

/// Ein Feld in der Lesereihenfolge: ein Block von unten her oder ein Eintrag mit Zellen.
enum Stueck {
    Block(Px, Vec<usize>),
    Eintrag(Px, Vec<(Px, Vec<usize>)>),
}

/// Blöcke und Zellen des Bereichs `px` als (Rechteck, Zeilen) in Lesereihenfolge.
///
/// Die Blöcke von unten her (`g`, Ruling R62) bleiben, außer wo ein Registereintrag mit
/// Zellstrichen liegt ([`eintraege`], auf `mit_strichen`, der Maske mit den kurzen Strichen):
/// dort gehören alle Komponenten, deren Mitte im Eintrag liegt, zu seinen Zellen
/// ([`zellen_des_eintrags`]), und jede Zelle mit Schrift ist ein Feld (Nutzer 13.12.2026,
/// Markierung V/SAM_6158). In der Lesereihenfolge steht ein Eintrag als Ganzes (oben vor
/// unten, nebeneinander links vor rechts), seine Zellen links → rechts. Die Zeilen eines
/// Blocks werden nur in seiner eigenen Tinte gesucht, mit `spalten` an senkrechten Strichen;
/// die einer Zelle in ihr (findet sich keine, ist ihre Tinte eine Zeile). Blöcke ohne Zeile
/// fallen weg.
pub(super) fn felder(
    g: &Gruppen,
    mit_strichen: &GrayImage,
    px: Px,
    seite_px: Px,
    zuschnitt: bool,
    striche: &[Strich],
) -> Vec<(Px, Vec<LageVorschlag>)> {
    let (w, h) = mit_strichen.dimensions();
    if g.komps.is_empty() || g.a <= 0.0 {
        return Vec::new();
    }
    let mut vergeben = vec![false; g.komps.len()];
    let mut stuecke: Vec<Stueck> = Vec::new();
    for e in eintraege(mit_strichen, px, striche, g.a) {
        if let Some((ks, zellen)) = zellen_des_eintrags(&e, g, w, &vergeben) {
            for &k in &ks {
                vergeben[k] = true;
            }
            let k = zellen.iter().fold(zellen[0].0, |p, (q, _)| Px {
                x0: p.x0.min(q.x0),
                y0: p.y0.min(q.y0),
                x1: p.x1.max(q.x1),
                y1: p.y1.max(q.y1),
            });
            stuecke.push(Stueck::Eintrag(k, zellen));
        }
    }
    // Was in den Blöcken bleibt, nach Nähe neu gruppiert (sonst überdeckte der Rest eines
    // Blocks die Zellen); kleine Reste neben einer Zelle kommen zu ihr
    let seite = f64::from(px.x1 - px.x0) * f64::from(px.y1 - px.y0);
    let a = g.a;
    let komp_px = |i: usize| {
        let c = &g.komps[i];
        Px {
            x0: c.x0,
            y0: c.y0,
            x1: c.x1,
            y1: c.y1,
        }
    };
    // Blattkante: ein niedriger (bzw. schmaler) Block, der oben oder unten (bzw. links oder
    // rechts) an der Seitenfläche anliegt und ganz in ihrem Randstreifen liegt. Am Zuschnitt
    // der Nutzer nur, wenn er keine Schrift trägt (Ruling R88/R71: jede Komponente ein
    // Strichrest; eine Schriftzeile, die am engen Zuschnitt klebt, bleibt). An der erkannten
    // Seitenfläche (Task 25n, Nutzer 19.12.2026: dicke Kanten der Blätter darunter) genügt
    // weniger: der Block hat weniger als [`KANTE_SCHRIFT`] Buchstaben (die Schichten einer
    // Blattkante sind flache Stücke; eine Schriftzeile am Rand hat viele, R71); dazu der Daumen
    // ([`fremd_am_rand`])
    // Buchstaben im Block: Komponenten, die kein Strichrest sind, mindestens
    // [`BUCHSTABE_HOCH`] × A hoch und höchstens [`BUCHSTABE_BREIT`] × A breit
    let buchstaben = |_k: Px, ks: &[usize]| {
        ks.iter()
            .filter(|&&i| {
                let c = komp_px(i);
                let (kw, kh) = (f64::from(c.x1 - c.x0), f64::from(c.y1 - c.y0));
                !strichrest(c, a) && kh >= BUCHSTABE_HOCH * a && kw <= BUCHSTABE_BREIT * a
            })
            .count()
    };
    let blattkante = |k: Px, ks: &[usize]| {
        let rand = KANTE_STREIFEN * a;
        let streifen = |lo: u32, hi: u32, rand_lo: u32, rand_hi: u32| {
            let dick = f64::from(hi - lo);
            dick < a
                && ((lo <= rand_lo + KANTE_NAH && f64::from(hi) <= f64::from(rand_lo) + rand)
                    || (hi + KANTE_NAH >= rand_hi && f64::from(lo) >= f64::from(rand_hi) - rand))
        };
        let am_rand = streifen(k.y0, k.y1, seite_px.y0, seite_px.y1)
            || streifen(k.x0, k.x1, seite_px.x0, seite_px.x1);
        if zuschnitt {
            return am_rand && ks.iter().all(|&i| strichrest(komp_px(i), a));
        }
        // an der erkannten Seitenfläche auch eine Ecke aus Kantenstücken (anliegend, jedes
        // Stück im Randstreifen einer Seite)
        let r = rand as u32;
        let anliegend = k.x0 <= seite_px.x0 + KANTE_NAH
            || k.y0 <= seite_px.y0 + KANTE_NAH
            || k.x1 + KANTE_NAH >= seite_px.x1
            || k.y1 + KANTE_NAH >= seite_px.y1;
        let ecke = anliegend
            && ks.iter().all(|&i| {
                let c = komp_px(i);
                c.x1 <= seite_px.x0 + r
                    || c.y1 <= seite_px.y0 + r
                    || c.x0 + r >= seite_px.x1
                    || c.y0 + r >= seite_px.y1
            });
        ((am_rand || ecke) && buchstaben(k, ks) < KANTE_SCHRIFT)
            || fremd_am_rand(g, w, k, ks, seite_px)
    };
    for (b, ks) in &g.bloecke {
        let rest: Vec<usize> = ks.iter().copied().filter(|&k| !vergeben[k]).collect();
        if rest.len() == ks.len() {
            // unberührt: der Block bleibt, wie er ist
            let b = *b;
            let nur_striche = rest.iter().all(|&i| strichrest(komp_px(i), a));
            let flaeche = f64::from(b.x1 - b.x0) * f64::from(b.y1 - b.y0);
            if !(nur_striche && flaeche < STRICH_FELD * seite) && !blattkante(b, &rest) {
                stuecke.push(Stueck::Block(b, rest));
            }
            continue;
        }
        for teil in nach_naehe(&rest, &komp_px, a) {
            let k = kasten_der(&g.komps, &teil);
            let (bw, bh) = (f64::from(k.x1 - k.x0), f64::from(k.y1 - k.y0));
            let klein = bh < KLEIN_HOCH * a && bw < KLEIN_BREIT * f64::from(w);
            if klein && zur_zelle(&mut stuecke, &teil, k, g, w, a) {
                continue;
            }
            // zu klein für einen Block (wie in `gruppen`: keine Schrift)
            if klein || bw < SCHMAL * a {
                continue;
            }
            let nur_striche = teil.iter().all(|&i| strichrest(komp_px(i), a));
            if (nur_striche && bw * bh < STRICH_FELD * seite) || blattkante(k, &teil) {
                continue;
            }
            stuecke.push(Stueck::Block(k, teil));
        }
    }
    let kaesten: Vec<Px> = stuecke
        .iter()
        .map(|s| match s {
            Stueck::Block(k, _) | Stueck::Eintrag(k, _) => *k,
        })
        .collect();
    let ordnung = lesereihenfolge(&kaesten, g.a);
    let mut stuecke: Vec<Option<Stueck>> = stuecke.into_iter().map(Some).collect();
    let mut puffer = GrayImage::new(w, h);
    let mut aus = Vec::new();
    for i in ordnung {
        match stuecke[i].take() {
            Some(Stueck::Block(k, ks)) => {
                let zeilen = zeilen_eigener_tinte(&mut puffer, &g.lab, &ks, k, striche);
                if !zeilen.is_empty() {
                    aus.push((k, zeilen));
                }
            }
            Some(Stueck::Eintrag(_, zellen)) => {
                for (k, pixel) in zellen {
                    {
                        let roh: &mut [u8] = &mut puffer;
                        for &p in &pixel {
                            roh[p] = 255;
                        }
                    }
                    let b = k.bruchteile(&puffer);
                    let mut zz = zeilen_im_block(&puffer, b);
                    {
                        let roh: &mut [u8] = &mut puffer;
                        for &p in &pixel {
                            roh[p] = 0;
                        }
                    }
                    if zz.is_empty() {
                        zz.push(LageVorschlag {
                            y: r4((b[1] + b[3]) / 2.0),
                            x0: b[0],
                            x1: b[2],
                            spalten: Vec::new(),
                        });
                    }
                    aus.push((k, zz));
                }
            }
            None => {}
        }
    }
    aus
}

#[cfg(test)]
mod tests {
    use super::*;

    /// R71: Liegt alle Tinte eines Eintrags im Band seiner Zellstriche, gibt es keine Zellen
    /// (`None`; die Tinte bleibt in ihren Blöcken), nicht `Some(leer)`.
    #[test]
    fn zellen_ohne_tinte_neben_den_strichen() {
        let (w, h) = (400u32, 300u32);
        let mut lab = vec![0u32; (w * h) as usize];
        for y in 55..245 {
            for x in 199..202 {
                lab[(y * w + x) as usize] = 1;
            }
        }
        let linie = |y: u32| Strich {
            waagerecht: true,
            lang: true,
            stuecke: (0..w).map(|x| (x, y - 1, y + 2)).collect(),
        };
        let (l0, l1) = (linie(50), linie(250));
        let e = Eintrag {
            oben: Grenze::Linie(&l0),
            unten: Grenze::Linie(&l1),
            x0: 0.0,
            x1: f64::from(w),
            teiler: vec![Teiler {
                c: 200.0,
                m: 0.0,
                s: 55.0,
                e: 245.0,
                n: 190,
            }],
            a: 30.0,
        };
        let g = Gruppen {
            lab,
            komps: vec![Komp {
                n: 570,
                start: (55 * w + 199) as usize,
                x0: 199,
                y0: 55,
                x1: 202,
                y1: 245,
            }],
            bloecke: vec![(
                Px {
                    x0: 199,
                    y0: 55,
                    x1: 202,
                    y1: 245,
                },
                vec![0],
            )],
            a: 30.0,
        };
        assert!(zellen_des_eintrags(&e, &g, w, &[false]).is_none());
    }
}
