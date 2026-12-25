//! Blöcke von unten her aus Zeilenstücken (Ruling R62, [`bloecke`]).

use image::GrayImage;

use super::linien::{Strich, striche, striche_entfernen};
use super::maske::{KLEINST_PX, Komp, komponenten};
use super::zeilen::{profil_zeilen, zeilen_im_block};
use super::{LageVorschlag, Px, Vereinigung, r4, tinte};

/// Waagerecht verschmieren: Lücken bis zu diesem Vielfachen des Zeilenabstands.
const SCHMIER_WAAG: f64 = 0.5;
/// Senkrecht verschmieren: Lücken bis zu diesem Vielfachen des Zeilenabstands.
const SCHMIER_SENK: f64 = 1.2;
/// Nebeneinander: waagerechte Überlappung höchstens dieser Anteil des schmaleren Blocks.
const UEBERLAPP: f64 = 0.3;
/// Grundlinien „fluchten“ bis zu diesem Vielfachen des Zeilenabstands.
const FLUCHT: f64 = 0.25;
/// Tabelle: so viele Zeilen beider Blöcke fluchten mindestens …
const TABELLE: f64 = 0.7;
/// … bei mindestens so vielen Zeilen je Block im gemeinsamen Höhenbereich (eine einzelne
/// Randnotiz neben einer Zeile ist keine Tabelle).
const TABELLE_ZEILEN: usize = 2;
/// Randnotiz statt Tabelle: Liegt zwischen zwei nebeneinander stehenden Blöcken eine
/// senkrechte Lücke von mindestens so vielen Zeilenabständen …
const RANDNOTIZ_LUECKE: f64 = 2.0;
/// … und ist der niedrigere weniger als dieser Anteil so hoch wie der höhere (eine Notiz neben
/// dem Haupttext; Spalten einer Tabelle sind etwa gleich hoch), bleiben sie getrennt.
const RANDNOTIZ_HOEHE: f64 = 0.5;
/// Eine Überschrift, die die Lücke kreuzt, darf die Zeilen der Notiz mit Ober- oder
/// Unterlängen so weit (Anteil von A) berühren.
const RANDNOTIZ_BERUEHRT: f64 = 0.5;
/// Für die Lücke zwischen Randnotiz und Haupttext zählen Flecken unter diesem Anteil von A²
/// Pixeln nicht (DSC04610: Flecken bis 40 px bei A = 60 px).
const RANDNOTIZ_FLECK: f64 = 0.02;
/// Ein waagerechter Strich teilt einen Block, wenn er mindestens diesen Anteil seiner Breite
/// überspannt …
const UEBERSPANNT: f64 = 0.5;
/// … und mindestens so viele Zeilenabstände von Ober- und Unterkante entfernt liegt.
const TEILEN_RAND: f64 = 0.3;

// ---------- Blöcke (Ruling R62) ----------

pub(super) fn ueberlapp(a0: u32, a1: u32, b0: u32, b1: u32) -> f64 {
    f64::from(a1.min(b1)) - f64::from(a0.max(b0))
}

/// Ein Block im Bau: Rechteck und Komponenten.
type Gruppe = (Px, Vec<usize>);

/// Rechteck (Pixel) einer Menge von Komponenten.
pub(super) fn kasten_der(komps: &[Komp], ks: &[usize]) -> Px {
    let mut b = Px {
        x0: u32::MAX,
        y0: u32::MAX,
        x1: 0,
        y1: 0,
    };
    for &k in ks {
        let c = komps[k];
        b.x0 = b.x0.min(c.x0);
        b.y0 = b.y0.min(c.y0);
        b.x1 = b.x1.max(c.x1);
        b.y1 = b.y1.max(c.y1);
    }
    b
}

/// Lesereihenfolge der Blöcke: stehen zwei nebeneinander (senkrecht mehr als ½ Zeilenabstand
/// gemeinsam, waagerecht weniger als 30 % des schmaleren), zuerst der linke; stehen sie
/// übereinander (waagerecht überlappend), zuerst der obere; sonst bestimmt das nichts. Unter
/// den freien zuerst der oberste (dann der linkeste). So kommt eine lange rechte Spalte nach
/// dem Kopf, neben dem sie steht.
pub(super) fn lesereihenfolge(k: &[Px], a: f64) -> Vec<usize> {
    let n = k.len();
    let mut vor: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mitte_x = |b: &Px| f64::from(b.x0 + b.x1) / 2.0;
    let mitte_y = |b: &Px| f64::from(b.y0 + b.y1) / 2.0;
    for i in 0..n {
        for j in i + 1..n {
            let (p, q) = (&k[i], &k[j]);
            let yov = ueberlapp(p.y0, p.y1, q.y0, q.y1);
            let xov = ueberlapp(p.x0, p.x1, q.x0, q.x1);
            let schmal = f64::from((p.x1 - p.x0).min(q.x1 - q.x0));
            let erst = if yov > 0.5 * a && xov < UEBERLAPP * schmal {
                Some(mitte_x(p) <= mitte_x(q))
            } else if yov <= 0.5 * a && xov > 0.0 {
                Some(mitte_y(p) <= mitte_y(q))
            } else if yov > 0.5 * a {
                Some((p.y0, p.x0) <= (q.y0, q.x0))
            } else {
                None
            };
            match erst {
                Some(true) => vor[j].push(i),
                Some(false) => vor[i].push(j),
                None => {}
            }
        }
    }
    let mut fertig = vec![false; n];
    let mut aus = Vec::with_capacity(n);
    let schluessel = |i: usize| (k[i].y0, k[i].x0);
    while aus.len() < n {
        let offen = (0..n).filter(|&i| !fertig[i]);
        let frei = offen
            .clone()
            .filter(|&i| vor[i].iter().all(|&j| fertig[j]))
            .min_by_key(|&i| schluessel(i));
        // Zyklus (sollte nicht vorkommen): der oberste offene
        let i = frei
            .or_else(|| offen.min_by_key(|&i| schluessel(i)))
            .expect("noch ein Block offen");
        fertig[i] = true;
        aus.push(i);
    }
    aus
}

/// Zeilenabstand (Pixel) für die Blöcke: Median der Abstände aus [`zeilen_im_block`] in drei
/// senkrechten Bändern des Bereichs, je Band nach der Zahl seiner Zeilen gewichtet (über die
/// ganze Breite verschwimmen versetzte Spalten); ohne Band mit 3 Zeilen der ganze Bereich.
fn seitenabstand(maske: &GrayImage, rand: [f64; 4]) -> f64 {
    let h = f64::from(maske.height());
    let breite = (rand[2] - rand[0]) / 3.0;
    let mut werte: Vec<(f64, usize)> = (0..3)
        .map(|i| {
            let x0 = rand[0] + f64::from(i) * breite;
            let (ys, a) = profil_zeilen(maske, [x0, rand[1], x0 + breite, rand[3]]);
            (a, ys.len())
        })
        .filter(|&(_, n)| n >= 3)
        .collect();
    if werte.is_empty() {
        return profil_zeilen(maske, rand).1 * h;
    }
    werte.sort_by(|p, q| p.0.total_cmp(&q.0));
    let gesamt: usize = werte.iter().map(|w| w.1).sum();
    let mut summe = 0;
    for (a, n) in &werte {
        summe += n;
        if 2 * summe >= gesamt {
            return a * h;
        }
    }
    werte[werte.len() - 1].0 * h
}

/// Blöcke als (Rechteck, Komponenten) in Lesereihenfolge, dazu die Komponenten-Nummern
/// je Pixel (aus `komponenten`).
pub(super) struct Gruppen {
    pub(super) lab: Vec<u32>,
    /// Die Komponenten (Nummer − 1 aus `lab`).
    pub(super) komps: Vec<Komp>,
    pub(super) bloecke: Vec<(Px, Vec<usize>)>,
    /// Zeilenabstand A (Pixel), siehe [`seitenabstand`].
    pub(super) a: f64,
}

/// Zeilen ([`zeilen_im_block`]) nur in der Tinte der Komponenten `ks` (Nummern − 1 aus
/// `lab`) im Rechteck `px`, mit `spalten` aus den senkrechten `striche`n ([`spalten_setzen`]).
/// `puffer` ist eine leere Maske in Fotogröße; sie wird nur im Rechteck beschrieben und
/// danach wieder geleert (eine Maske für alle Blöcke).
pub(super) fn zeilen_eigener_tinte(
    puffer: &mut GrayImage,
    lab: &[u32],
    ks: &[usize],
    px: Px,
    striche: &[Strich],
) -> Vec<LageVorschlag> {
    let w = puffer.width() as usize;
    let mut gehoert = vec![false; ks.iter().max().map_or(0, |m| m + 2)];
    for &k in ks {
        gehoert[k + 1] = true;
    }
    let fuellen = |puffer: &mut GrayImage, an: bool| {
        let roh: &mut [u8] = puffer;
        for y in px.y0..px.y1 {
            for x in px.x0..px.x1 {
                let i = y as usize * w + x as usize;
                roh[i] = if an && gehoert.get(lab[i] as usize).copied().unwrap_or(false) {
                    255
                } else {
                    0
                };
            }
        }
    };
    fuellen(puffer, true);
    let mut zeilen = zeilen_im_block(puffer, px.bruchteile(puffer));
    spalten_setzen(puffer, px, striche, &mut zeilen);
    fuellen(puffer, false);
    zeilen
}

/// Senkrechte Striche, die mindestens so viel der Höhe ihres Blocks (nach dem Teilen an
/// waagerechten Linien, also je Registereintrag) überdecken, sind Spaltenstriche (Ruling R65).
pub(super) const SPALTE_BLOCKHOEHE: f64 = 0.6;

/// Senkrechte Striche im Block (mindestens [`SPALTE_BLOCKHOEHE`] seiner Höhe) werden
/// Spaltenanfänge: Für jede Zeile, die ein solcher Strich zwischen `x0` und `x1` kreuzt,
/// beginnt rechts von ihm ein Teil – bei der ersten Tinte im Band der Zeile (± 0,4
/// Zeilenabstände) vor dem nächsten Strich. Liegt bis zum nächsten Strich (oder bis `x1`)
/// keine Tinte (Doppelstrich, Strich am Zeilenende), gibt der Strich keinen Teil. `spalten` =
/// `[x0, Anfang 2, …]`, streng steigend; ohne Strich bleibt es leer.
fn spalten_setzen(maske: &GrayImage, px: Px, striche: &[Strich], zeilen: &mut [LageVorschlag]) {
    let (w, h) = maske.dimensions();
    let (wf, hf) = (f64::from(w), f64::from(h));
    let senkrecht: Vec<&Strich> = striche
        .iter()
        .filter(|s| {
            !s.waagerecht
                && ueberlapp(s.anfang(), s.ende(), px.y0, px.y1)
                    >= SPALTE_BLOCKHOEHE * f64::from(px.y1 - px.y0)
        })
        .collect();
    if senkrecht.is_empty() {
        return;
    }
    let mut abst: Vec<f64> = zeilen.windows(2).map(|p| p[1].y - p[0].y).collect();
    abst.sort_by(f64::total_cmp);
    let halb = 0.4 * abst.get(abst.len() / 2).copied().unwrap_or(0.025) * hf;
    for v in zeilen.iter_mut() {
        let y = v.y * hf;
        let (a, b) = (
            ((y - halb).max(f64::from(px.y0))) as u32,
            ((y + halb).ceil() as u32).min(px.y1),
        );
        let (x0, x1) = (v.x0 * wf, v.x1 * wf);
        let mut kreuzend: Vec<(u32, u32)> = senkrecht
            .iter()
            .filter(|s| f64::from(s.anfang()) <= y && f64::from(s.ende()) > y)
            .filter_map(|s| {
                let (links, rechts) = s.quer_bei_kante(y as u32);
                (f64::from(links) > x0 && f64::from(rechts) < x1).then_some((links, rechts))
            })
            .collect();
        if kreuzend.is_empty() {
            continue;
        }
        kreuzend.sort_unstable();
        let mut sp = vec![v.x0];
        for (i, &(_, rechts)) in kreuzend.iter().enumerate() {
            let bis = kreuzend
                .get(i + 1)
                .map_or((x1.ceil() as u32).min(px.x1), |n| n.0);
            // 2 px hinter dem Strich (sein Saum gehört nicht zum Text)
            let erste = (rechts + 2..bis).find(|&x| (a..b).any(|yy| tinte(maske, x, yy)));
            if let Some(x) = erste.map(|x| r4(f64::from(x) / wf))
                && sp.last().is_some_and(|&l| x > l)
            {
                sp.push(x);
            }
        }
        if sp.len() > 1 {
            v.spalten = sp;
        }
    }
}

/// Ein kleines Zeichen gehört zu einem Registereintrag, wenn über und unter ihm innerhalb so
/// vieler Zeilenabstände eine waagerechte Linie liegt.
const EINTRAG_KLEIN: f64 = 3.0;

/// Legt Blöcke zusammen, deren Kästen sich zu mindestens der Hälfte der kleineren Fläche
/// überdecken, bis keine solchen mehr da sind.
fn verschachtelte_zusammen(komps: &[Komp], mut b: Vec<(Px, Vec<usize>)>) -> Vec<(Px, Vec<usize>)> {
    let flaeche = |p: &Px| f64::from(p.x1 - p.x0) * f64::from(p.y1 - p.y0);
    loop {
        let mut uf = Vereinigung::neu(b.len());
        let mut geaendert = false;
        for i in 0..b.len() {
            for j in i + 1..b.len() {
                let (p, q) = (&b[i].0, &b[j].0);
                let (xo, yo) = (
                    ueberlapp(p.x0, p.x1, q.x0, q.x1),
                    ueberlapp(p.y0, p.y1, q.y0, q.y1),
                );
                if xo > 0.0 && yo > 0.0 && xo * yo >= 0.5 * flaeche(p).min(flaeche(q)) {
                    uf.verbinde(i, j);
                    geaendert = true;
                }
            }
        }
        if !geaendert {
            return b;
        }
        b = uf
            .gruppen()
            .into_iter()
            .map(|g| {
                let ks: Vec<usize> = g.iter().flat_map(|&i| b[i].1.iter().copied()).collect();
                (kasten_der(komps, &ks), ks)
            })
            .collect();
    }
}

/// Teilt jeden Block an den waagerechten Strichen, die ihn überspannen ([`UEBERSPANNT`]) und
/// in seinem Inneren liegen: jede Komponente kommt nach ihrer Mitte (gegen die Höhe des
/// Strichs an ihrer Stelle) in das Fach darüber oder darunter.
fn an_strichen_teilen(
    komps: &[Komp],
    bloecke: Vec<(Px, Vec<usize>)>,
    striche: &[Strich],
    a: f64,
) -> Vec<(Px, Vec<usize>)> {
    let mut aus = Vec::with_capacity(bloecke.len());
    for (b, ks) in bloecke {
        let mitte_x = (b.x0 + b.x1) / 2;
        let mut teiler: Vec<&Strich> = striche
            .iter()
            .filter(|s| {
                let y = s.quer_bei(mitte_x);
                s.waagerecht
                    && ueberlapp(s.anfang(), s.ende(), b.x0, b.x1)
                        >= UEBERSPANNT * f64::from(b.x1 - b.x0)
                    && y > f64::from(b.y0) + TEILEN_RAND * a
                    && y < f64::from(b.y1) - TEILEN_RAND * a
            })
            .collect();
        if teiler.is_empty() {
            aus.push((b, ks));
            continue;
        }
        teiler.sort_by(|p, q| p.quer_bei(mitte_x).total_cmp(&q.quer_bei(mitte_x)));
        let mut faecher: Vec<Vec<usize>> = vec![Vec::new(); teiler.len() + 1];
        for k in ks {
            let c = komps[k];
            let (cx, cy) = ((c.x0 + c.x1) / 2, f64::from(c.y0 + c.y1) / 2.0);
            let fach = teiler.iter().filter(|s| cy > s.quer_bei(cx)).count();
            faecher[fach].push(k);
        }
        aus.extend(
            faecher
                .into_iter()
                .filter(|f| !f.is_empty())
                .map(|f| (kasten_der(komps, &f), f)),
        );
    }
    aus
}

/// Trennt Randnotizen vom Haupttext (Task 25l, DSC04610), wenn eine Überschrift oder ein
/// Vermerk sie beim Verschmieren verbunden hat: Gibt es eine senkrechte Lücke von mindestens
/// [`RANDNOTIZ_LUECKE`] × A Breite, die über die Höhe der linken Spalte (jede Pixelzeile, in
/// der sie Tinte hat) frei bleibt (darüber und darunter darf eine Überschrift sie kreuzen und
/// die Notiz dabei um bis zu [`RANDNOTIZ_BERUEHRT`] × A berühren), und
/// hat die linke Spalte weniger als [`RANDNOTIZ_HOEHE`] so viele Pixelzeilen mit Tinte wie
/// der Rest rechts (Notiz neben dem Haupttext; Spalten einer Tabelle sind gleich hoch), wird
/// geteilt: links, und alles andere (rechts, Überschrift) zum Haupttext. Flecken (unter
/// [`RANDNOTIZ_FLECK`] × A² Pixel) zählen für die Lücke nicht; sie kommen zur Seite, auf der
/// sie liegen. Die linke Spalte zerfällt danach an senkrechten Lücken über [`SCHMIER_SENK`] × A
/// wieder in eigene Blöcke; Teile daraus, die nur aus Flecken bestehen, fallen weg (wie zu
/// kleine Blöcke sonst auch).
fn randnotizen_trennen(komps: &[Komp], b: Px, ks: Vec<usize>, a: f64) -> Vec<(Px, Vec<usize>)> {
    let breit = (RANDNOTIZ_LUECKE * a).ceil() as u32;
    if b.x1 - b.x0 < 3 * breit {
        return vec![(b, ks)];
    }
    let zaehlt = |k: usize| f64::from(komps[k].n) >= RANDNOTIZ_FLECK * a * a;
    let hoehe = (b.y1 - b.y0) as usize;
    let zeilen_von = |ks: &mut dyn Iterator<Item = usize>| {
        let mut z = vec![false; hoehe];
        for k in ks {
            for y in komps[k].y0..komps[k].y1 {
                z[(y - b.y0) as usize] = true;
            }
        }
        z
    };
    let mut x_s = b.x0 + breit;
    while x_s + 2 * breit <= b.x1 {
        let links = zeilen_von(
            &mut ks
                .iter()
                .copied()
                .filter(|&k| zaehlt(k) && komps[k].x1 <= x_s),
        );
        let hl = links.iter().filter(|&&v| v).count();
        let rest = zeilen_von(
            &mut ks
                .iter()
                .copied()
                .filter(|&k| zaehlt(k) && komps[k].x1 > x_s),
        );
        let hr = rest.iter().filter(|&&v| v).count();
        let frei = ks.iter().all(|&k| {
            let c = komps[k];
            !zaehlt(k)
                || c.x1 <= x_s
                || c.x0 >= x_s + breit
                || f64::from((c.y0..c.y1).filter(|&y| links[(y - b.y0) as usize]).count() as u32)
                    <= RANDNOTIZ_BERUEHRT * a
        });
        if frei && f64::from(hl as u32) >= 2.0 * a && (hl as f64) < RANDNOTIZ_HOEHE * hr as f64 {
            let (l, r): (Vec<usize>, Vec<usize>) = ks.iter().partition(|&&k| {
                let c = komps[k];
                c.x1 <= x_s || (!zaehlt(k) && c.x1 <= x_s + breit / 2)
            });
            let mut aus: Vec<(Px, Vec<usize>)> = senkrecht_teilen(komps, l, a)
                .into_iter()
                .filter(|(_, g)| g.iter().any(|&k| zaehlt(k)))
                .collect();
            aus.push((kasten_der(komps, &r), r));
            return aus;
        }
        x_s += 4;
    }
    vec![(b, ks)]
}

/// Komponenten an senkrechten Lücken über [`SCHMIER_SENK`] × A in Blöcke geteilt.
fn senkrecht_teilen(komps: &[Komp], mut ks: Vec<usize>, a: f64) -> Vec<(Px, Vec<usize>)> {
    ks.sort_by_key(|&k| komps[k].y0);
    let mut aus: Vec<Vec<usize>> = Vec::new();
    let mut unten = 0u32;
    for k in ks {
        let c = komps[k];
        match aus.last_mut() {
            Some(g) if f64::from(c.y0) <= f64::from(unten) + SCHMIER_SENK * a => g.push(k),
            _ => aus.push(vec![k]),
        }
        unten = if aus.last().is_some_and(|g| g.len() == 1) {
            c.y1
        } else {
            unten.max(c.y1)
        };
    }
    aus.into_iter()
        .map(|g| (kasten_der(komps, &g), g))
        .collect()
}

/// Blöcke im Bereich `rand` (siehe [`bloecke`]); `striche` sind aus `maske` schon gelöscht.
pub(super) fn gruppen(maske: &GrayImage, rand: [f64; 4], striche: &[Strich]) -> Gruppen {
    let (w, h) = maske.dimensions();
    let px = Px::aus(maske, rand);
    if w == 0 || h == 0 || px.leer() {
        return Gruppen {
            lab: Vec::new(),
            komps: Vec::new(),
            bloecke: Vec::new(),
            a: 0.0,
        };
    }
    let a = seitenabstand(maske, rand);
    let (lab, komps) = komponenten(maske, px);
    let wu = w as usize;
    let schrift = |i: usize| lab[i] > 0 && komps[lab[i] as usize - 1].n >= KLEINST_PX;

    // 1. Verschmieren: waagerechte Lücken bis 0,5 A, senkrechte bis 1,2 A füllen.
    let (gw, gs) = ((SCHMIER_WAAG * a) as u32, (SCHMIER_SENK * a) as u32);
    let mut s = vec![0u8; lab.len()];
    for y in px.y0..px.y1 {
        let mut letzte: Option<u32> = None;
        for x in px.x0..px.x1 {
            let i = y as usize * wu + x as usize;
            if !schrift(i) {
                continue;
            }
            if let Some(l) = letzte.filter(|&l| x - l - 1 <= gw) {
                for f in l + 1..x {
                    s[y as usize * wu + f as usize] = 255;
                }
            }
            s[i] = 255;
            letzte = Some(x);
        }
    }
    for x in px.x0..px.x1 {
        let mut letzte: Option<u32> = None;
        for y in px.y0..px.y1 {
            let i = y as usize * wu + x as usize;
            if !schrift(i) {
                continue;
            }
            if let Some(l) = letzte.filter(|&l| y - l - 1 <= gs) {
                for f in l + 1..y {
                    s[f as usize * wu + x as usize] = 255;
                }
            }
            letzte = Some(y);
        }
    }
    let verschmiert = GrayImage::from_raw(w, h, s).expect("Größe stimmt");
    let (slab, sk) = komponenten(&verschmiert, px);
    let mut je: Vec<Vec<usize>> = vec![Vec::new(); sk.len()];
    for (k, c) in komps.iter().enumerate() {
        if c.n >= KLEINST_PX {
            je[slab[c.start] as usize - 1].push(k);
        }
    }
    let mut roh: Vec<(Px, Vec<usize>)> = je
        .into_iter()
        .filter(|ks| !ks.is_empty())
        .map(|ks| (kasten_der(&komps, &ks), ks))
        .collect();

    // Ein Block, der zur Hälfte im Kasten eines anderen liegt (Hochstellung, Akzent, eine
    // abgesetzte Zahl am Zeilenende), gehört zu ihm; danach fallen zu kleine weg (unter 1,5 A
    // hoch und zugleich unter 4 % breit, oder schmaler als 0,3 A: keine Schrift).
    let wf = f64::from(w);
    let (mut gross, klein): (Vec<Gruppe>, Vec<Gruppe>) = verschachtelte_zusammen(&komps, roh)
        .into_iter()
        .partition(|(b, _)| {
            let (bw, bh) = (f64::from(b.x1 - b.x0), f64::from(b.y1 - b.y0));
            (bh >= 1.5 * a || bw >= 0.04 * wf) && bw >= 0.3 * a
        });
    // Ein kleines Zeichen in einer Registerzelle („, eine Ziffer) gehört zum Eintrag daneben,
    // wenn es zwischen zwei waagerechten Linien steht und ein senkrechter Strich zwischen ihnen
    // auf seiner Höhe liegt (Task 25l: Zellen).
    for (b, ks) in klein {
        let ym = (b.y0 + b.y1) / 2;
        // nur in einem Registereintrag: waagerechte Linien über und unter dem Zeichen
        let linie = |oben: bool| {
            striche.iter().any(|s| {
                let y = s.quer_bei((b.x0 + b.x1) / 2);
                s.waagerecht
                    && s.anfang() <= b.x0
                    && s.ende() >= b.x1
                    && if oben {
                        y < f64::from(b.y0) && y >= f64::from(ym) - EINTRAG_KLEIN * a
                    } else {
                        y > f64::from(b.y1) && y <= f64::from(ym) + EINTRAG_KLEIN * a
                    }
            })
        };
        if !(linie(true) && linie(false)) {
            continue;
        }
        let ziel = gross
            .iter()
            .enumerate()
            .filter(|(_, (g, _))| g.y0 <= ym && ym < g.y1)
            .filter(|(_, (g, _))| {
                let (l, r) = if g.x1 <= b.x0 {
                    (g.x1, b.x0)
                } else {
                    (b.x1, g.x0)
                };
                striche.iter().any(|s| {
                    !s.waagerecht
                        && s.anfang() <= ym
                        && ym < s.ende()
                        && (l..r).contains(&(s.quer_bei(ym) as u32))
                })
            })
            .min_by_key(|(_, (g, _))| g.x0.abs_diff(b.x1).min(b.x0.abs_diff(g.x1)))
            .map(|(i, _)| i);
        if let Some(i) = ziel {
            gross[i].1.extend(ks);
            gross[i].0 = kasten_der(&komps, &gross[i].1);
        }
    }
    roh = gross
        .into_iter()
        .flat_map(|(b, ks)| randnotizen_trennen(&komps, b, ks, a))
        .collect();

    // 2. Nebeneinander: zwei Blöcke sind einer (Tabelle), wenn ihre Zeilen im gemeinsamen
    //    Höhenbereich beidseitig zu mindestens 70 % fluchten (≤ 0,25 A).
    let mut puffer = GrayImage::new(w, h);
    let reihen: Vec<Vec<f64>> = roh
        .iter()
        .map(|(b, ks)| {
            zeilen_eigener_tinte(&mut puffer, &lab, ks, *b, &[])
                .into_iter()
                .map(|v| v.y * f64::from(h))
                .collect()
        })
        .collect();
    let mut neben = Vereinigung::neu(roh.len());
    for i in 0..roh.len() {
        for j in i + 1..roh.len() {
            let (p, q) = (&roh[i].0, &roh[j].0);
            let schmal = f64::from((p.x1 - p.x0).min(q.x1 - q.x0));
            if ueberlapp(p.y0, p.y1, q.y0, q.y1) <= 0.0
                || ueberlapp(p.x0, p.x1, q.x0, q.x1) >= UEBERLAPP * schmal
            {
                continue;
            }
            // Randnotiz neben dem Haupttext (Task 25l, DSC04610): breite Lücke, ungleich hoch
            let (hp, hq) = (f64::from(p.y1 - p.y0), f64::from(q.y1 - q.y0));
            if -ueberlapp(p.x0, p.x1, q.x0, q.x1) >= RANDNOTIZ_LUECKE * a
                && hp.min(hq) < RANDNOTIZ_HOEHE * hp.max(hq)
            {
                continue;
            }
            let (lo, hi) = (
                f64::from(p.y0.max(q.y0)) - FLUCHT * a,
                f64::from(p.y1.min(q.y1)) + FLUCHT * a,
            );
            let im = |r: &[f64]| -> Vec<f64> {
                r.iter().copied().filter(|&y| y >= lo && y <= hi).collect()
            };
            let (ri, rj) = (im(&reihen[i]), im(&reihen[j]));
            let anteil = |r: &[f64], s: &[f64]| {
                r.iter()
                    .filter(|&&y| s.iter().any(|&z| (y - z).abs() <= FLUCHT * a))
                    .count() as f64
                    / r.len().max(1) as f64
            };
            if ri.len() >= TABELLE_ZEILEN
                && rj.len() >= TABELLE_ZEILEN
                && anteil(&ri, &rj) >= TABELLE
                && anteil(&rj, &ri) >= TABELLE
            {
                neben.verbinde(i, j);
            }
        }
    }

    // 3. Nach dem Zusammenlegen nochmals Verschachteltes zusammen, dann Lesereihenfolge.
    let bloecke: Vec<(Px, Vec<usize>)> = neben
        .gruppen()
        .into_iter()
        .map(|g| {
            let ks: Vec<usize> = g.iter().flat_map(|&i| roh[i].1.iter().copied()).collect();
            (kasten_der(&komps, &ks), ks)
        })
        .collect();
    let bloecke = verschachtelte_zusammen(&komps, bloecke);
    // 4. An waagerechten Strichen teilen (jeder Eintrag eines Registers ein Block).
    let bloecke = an_strichen_teilen(&komps, bloecke, striche, a);
    let ordnung = lesereihenfolge(&bloecke.iter().map(|b| b.0).collect::<Vec<_>>(), a);
    let mut bloecke: Vec<Option<(Px, Vec<usize>)>> = bloecke.into_iter().map(Some).collect();
    let bloecke = ordnung
        .into_iter()
        .filter_map(|i| bloecke[i].take())
        .collect();
    Gruppen {
        lab,
        komps,
        bloecke,
        a,
    }
}

/// Blöcke im Bereich `rand` (`[x0, y0, x1, y1]`, Bruchteile des ganzen Fotos), von unten her
/// aus der Schrift gebaut (Ruling R62, statt eines XY-Schnitts):
///
/// 1. Zeilenabstand `A` wie [`zeilen_im_block`], als Median über drei senkrechte Bänder.
/// 2. Tinte ab [`KLEINST_PX`] Pixeln je Komponente wird **verschmiert**: waagerechte Lücken
///    unter 0,5 A (Wortlücken) und senkrechte unter 1,2 A (Zeilenzwischenraum) werden
///    gefüllt; jede Zusammenhangskomponente ist ein Block. Zeilenstücke derselben Zeile mit
///    breiterer Lücke bleiben getrennt (zwei Blöcke mit ≈ 40 px Abstand), Stücke übereinander
///    stapeln sich, solange der Zwischenraum klein bleibt (ein Absatzsprung trennt).
/// 3. Blöcke **nebeneinander** (waagerecht < 30 % des schmaleren überlappend) sind einer
///    (Tabelle; die Teile einer Zeile sind dann Tab-Teile), wenn ihre Zeilen im gemeinsamen
///    Höhenbereich (je mindestens 2) beidseitig zu mindestens 70 % fluchten (≤ 0,25 A);
///    versetzte Grundlinien bleiben getrennte Blöcke. Eine **Randnotiz** bleibt eigener Block:
///    mindestens 2 A Lücke und weniger als halb so hoch wie der Block daneben (Task 25l).
/// 4. Ein Block wird an jedem waagerechten Strich ([`linien`](super::linien)), der mindestens
///    50 % seiner Breite überspannt und mindestens 0,3 A von Ober- und Unterkante liegt,
///    geteilt (jeder Eintrag eines Registers ein Feld). Die Striche werden dafür in `maske`
///    gesucht und aus ihr gelöscht; Schrift, die sie berührt, bleibt.
///
/// Vor und nach 3. gehen Blöcke, deren Kästen sich zu mindestens der Hälfte der kleineren
/// Fläche überdecken, ineinander auf (Hochstellungen, Akzente, abgesetzte Zahlen, blasse
/// Schrift in Stücken); vor 3. fallen Blöcke unter 1,5 A Höhe und zugleich 4 % Breite weg,
/// ebenso solche schmaler als 0,3 A (Ränder, Striche – keine Schrift) – außer ein kleines
/// Zeichen in einer Registerzelle („, Ziffer), das über einen senkrechten Strich hinweg neben
/// einem Block auf seiner Höhe steht: es kommt zu ihm (und wird in `layout` eine Zelle).
///
/// Kasten = Rechteck der Tinte des Blocks. Reihenfolge: Lesereihenfolge (oben vor unten,
/// nebeneinander links vor rechts; eine lange Spalte neben einem Kopf nach diesem).
pub fn bloecke(maske: &GrayImage, rand: [f64; 4]) -> Vec<[f64; 4]> {
    let st = striche(maske, Px::aus(maske, rand));
    let mut ohne = maske.clone();
    striche_entfernen(&mut ohne, &st);
    gruppen(&ohne, rand, &st)
        .bloecke
        .into_iter()
        .map(|(b, _)| b.bruchteile(maske))
        .collect()
}
