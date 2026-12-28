//! Abschrift neben dem Foto: die Zeilen der offenen Seite als Liste mit Auszeichnung
//! (Entwurf „Prüfen“, mittlere Karte) und die Navigation mit Tastatur und Maus.
//!
//! Gespiegelt aus `pruefen.html`:
//! * Satz der Auszeichnung `setzen` (437–458) über den Kern
//!   ([`lesepult_kern::auszeichnung::zerlegen`]); Klassen der Stellen in `aufbauen`
//!   (757–771): Kurzschrift-Stellen zeigen nur `∿` (`ks-zeichen`, nie die Lesung der
//!   Maschine), sonst `falsch`, `mensch` (Prüfer), `nurmensch` (nur der Prüfer).
//! * Spalten (`inhalt` in `aufbauen`, 722–728): gemessene `spalten` je Teil, sonst der
//!   n-te Tab am n-ten Spaltenanfang (`tabstopps`), ohne Spalten `.tab` 1,4 em (76).
//!   Zu breite Spalten werden kleiner gesetzt (735–756; hier die Schrift, nie unter
//!   55 %). Regel R39: Eine Handschriftzeile bleibt eine Zeile der Liste. Reicht das
//!   Verkleinern nicht, endet die inaktive Zeile mit „…“ und zeigt den ganzen Text im
//!   Tooltip; die aktive zeigt alles und scrollt waagerecht. Nie wird Text ohne Hinweis
//!   abgeschnitten.
//! * Zeilennummer, gewählte Zeile `.zeile.sel`, Zeile mit Stelle `.zeile.u .nr` (69–73).
//! * Tasten (2363–2384), `naechsteUnsichere` (1918–1928), `blaettern` (699–702),
//!   `waehle` (996–1001).
//!
//! **Projektregel:** Die Liste setzt nie eine Lesung ein. `⟨?⟩` und Kurzschrift-Stellen
//! erscheinen als Platzhalter `∿`; ihr Aussehen (violett, aus Kurzschrift gelesen kursiv
//! blau) kommt vom Zusatz Bildausschnitte ([`Zusatz::zeilen_format`]).

use iced::font::{self, Font};
use iced::widget::operation::{self, AbsoluteOffset};
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::text::{Span, Wrapping};
use iced::widget::{
    Column, Id, Row, button, canvas, column, container, mouse_area, responsive, rich_text, row,
    scrollable, space, span, stack, text,
};
use iced::{Alignment, Border, Color, Element, Length, Size, Task};
use lesepult_kern::auszeichnung::{Format, Teil, zerlegen};
use lesepult_kern::seite::{Seite, UnsicherAnsicht, ZeileAnsicht};
use lesepult_kern::uebersicht::seite_kurz;
use lesepult_kern::unsicher::naechste_stelle;
use std::ops::Range;

use crate::app::Message;
use crate::editor::Editor;
use crate::foto::FotoAnsicht;
use crate::hilfe;
use crate::kopplung::{self, ListenAusschnitt, ListenRad};
use crate::projekt::ProjektTab;
use crate::pruefen::OffeneSeite;
use crate::seiten::gruppen_titel;
use crate::zusaetze::Zusatz;
use crate::zusaetze::kontext::Kontext;
use gestalt::{hinweis, info, klein, stil};

/// Standard-Schriftgröße der Abschrift (Entwurf: 14 px, IBM Plex Mono); die Einstellung
/// „Schriftgröße der Abschrift“ (13–20) gilt je offener Seite als
/// [`OffeneSeite::schrift`].
pub const SCHRIFT: f32 = 14.0;
/// Höhe einer Zeile der Liste in der Standardschrift ([`zeile_hoehe`] von [`SCHRIFT`]).
pub const ZEILE_HOEHE: f32 = 32.0;

/// Höhe einer Zeile der Liste bei der Schriftgröße `schrift`: Zeilenhöhe 1,6 (gerundet)
/// und Rand 5 px oben und unten (14 → 32, 13 → 31, 20 → 42). Fest je Schriftgröße, damit
/// sich die Lage jeder Zeile ohne Messen rechnen lässt ([`scroll_ziel_bei`], Kopplung).
pub fn zeile_hoehe(schrift: f32) -> f32 {
    (schrift * 1.6).round() + 10.0
}
/// Rand über der ersten und unter der letzten Zeile.
pub const LISTE_RAND: f32 = 8.0;
/// Die Liste beginnt dort, wo die Web-App den ersten Teil setzt: 5 % der Seitenbreite
/// (`W * 0.05`, pruefen.html:724).
pub const SATZ_RAND: f64 = 0.05;
/// Tab ohne Spalten: `.tab { width: 1.4em }` (pruefen.html:76).
pub const TAB_LEER: f32 = 1.4;
/// Breite eines Zeichens in IBM Plex Mono (600 von 1000 Einheiten je em).
pub const ZEICHEN_BREITE: f32 = 0.6;
/// Darüber und darunter Eingefügtes: `.ein`, `.unter` mit `font-size: .62em`
/// (pruefen.html:83-84).
pub const KLEIN: f32 = 0.62;
/// Geschätzte Höhe des Kopfes über der Liste (für die Höhe des Ausschnitts, solange die
/// Liste ihn noch nicht gemeldet hat).
pub const KOPF_HOEHE: f32 = 42.0;
/// Waagerechter Platz einer Zeile außer dem Text: Balken 3, Rand 15, Nummer 26,
/// Abstand 14, Rand rechts 18.
const ZEILE_RAHMEN: f32 = 76.0;
/// Platz links vom Text (Balken, Rand, Nummer, Abstand).
const ZEILE_LINKS: f32 = 58.0;

/// Id der scrollbaren Liste (für `scroll_to`).
pub const LISTE: Id = Id::new("abschrift-liste");

/// Id der waagerecht scrollbaren aktiven Zeile (R39).
pub const AKTIVE_ZEILE: Id = Id::new("abschrift-aktive-zeile");

/// Kleinste Schrift eines zu breiten Abschnitts, Anteil an [`SCHRIFT`] (R39).
pub const MIN_FAKTOR: f32 = 0.55;

/// Abstand zwischen zwei Spalten, Anteil der Seitenbreite (pruefen.html:737 `gap`).
const SPALT: f32 = 0.008;

/// Platz, den eine Spalte mindestens bekommt, Anteil der Seitenbreite (743).
const MIN_PLATZ: f32 = 0.04;

/// Legende, nur als ⓘ-Tooltip (Entwurf „Prüfen“; Wortlaut nach pruefen.html:396-397).
/// Die Tasten kommen aus [`crate::hilfe::KUERZEL`].
pub static LEGENDE: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    use crate::hilfe::{self, taste};
    trf!(
        "Unsicher: Bernstein = Maschine, Violett = Prüfer, Bernstein mit violettem Rand = \
beide, roter Rand = falsch gelesen; ? nicht gelesen. ∿ Kurzschrift, noch nicht gelesen; \
kursiv blau: aus Kurzschrift gelesen. ˄/˅ darüber/darunter eingefügt. Randbalken: im Foto \
sichtbar. {} Zeile, {}/{} nächste/vorige Stelle, {} Seite im Filter, {} bearbeiten.",
        "Unclear: amber = machine, violet = reviewer, amber with a violet edge = both, red edge = misread; ? not read. ∿ shorthand, not read yet; blue italics: read from shorthand. ˄/˅ inserted above/below. Bar in the margin: visible in the photo. {} line, {}/{} next/previous passage, {} page within the filter, {} edit.",
        taste(hilfe::ZEILE_WAEHLEN.t()).replace(hilfe::ODER.t(), "/"),
        taste(hilfe::NAECHSTE.t()),
        taste(hilfe::VORIGE.t()),
        taste(hilfe::BLAETTERN.t()).replace(hilfe::ODER.t(), "/"),
        taste(hilfe::BEARBEITEN.t()),
    )
});

/// Ein Textstück einer Zeile mit seinem Aussehen.
#[derive(Debug, Clone, PartialEq)]
pub struct Stueck {
    /// Gezeigter Text (ohne Auszeichnungsklammern).
    pub text: String,
    /// Index des ersten Zeichens im Zeilenmodell (Modellzeichen: Tab, `∿`, `○` je eins;
    /// eine Kurzschrift-Stelle zählt mit ihrem ganzen Text, auch wenn sie nur `∿` zeigt).
    pub zeichen: usize,
    /// `false` für die Zeichen `˄`/`˅` vor Eingefügtem: kein Zeichen der Zeile.
    pub zaehlt: bool,
    pub farbe: Option<Color>,
    pub grund: Option<Color>,
    pub rand: Option<Color>,
    /// Rand rund (Kreis) statt eckig (umrahmt, Stelle).
    pub rund: bool,
    pub gewicht: font::Weight,
    pub kursiv: bool,
    pub unterstrichen: bool,
    pub gestrichen: bool,
    /// Darüber/darunter eingefügt: kleiner.
    pub klein: bool,
    /// Darüber (`1`) bzw. darunter (`-1`) eingefügt: die Spiegelseite hebt bzw. senkt
    /// das Stück (Task 25g); `0` sonst.
    pub hoch: i8,
    /// Überschrieben: der Text vorher (Tooltip „vorher: …“).
    pub vorher: Option<String>,
}

impl Stueck {
    pub(crate) fn neu(text: String, zeichen: usize) -> Stueck {
        Stueck {
            text,
            zeichen,
            zaehlt: true,
            farbe: None,
            grund: None,
            rand: None,
            rund: false,
            gewicht: font::Weight::Normal,
            kursiv: false,
            unterstrichen: false,
            gestrichen: false,
            klein: false,
            hoch: 0,
            vorher: None,
        }
    }

    /// `˄`/`˅` vor darüber/darunter Eingefügtem.
    fn zeichen_davor(text: &str, zeichen: usize) -> Stueck {
        Stueck {
            zaehlt: false,
            klein: true,
            farbe: Some(stil::GEDAEMPFT),
            ..Stueck::neu(text.into(), zeichen)
        }
    }

    /// Geschätzte Breite in Bildschirmpunkten (Festbreitenschrift).
    fn breite(&self, em: f32) -> f32 {
        let groesse = if self.klein { em * KLEIN } else { em };
        self.text.chars().count() as f32 * ZEICHEN_BREITE * groesse
    }
}

/// Farben einer unsicheren Stelle (Grund, Rand) nach ihrer Herkunft: Maschine
/// `BERNSTEIN_GRUND`/`BERNSTEIN_PUNKT`, Prüfer `VIOLETT_GRUND`/`VIOLETT`, beide
/// Bernstein-Grund mit violettem Rand; falsch gelesen roter Rand (`.zw.falsch`).
/// Ohne Eintrag in `unsicher` gilt die Stelle als die der Maschine.
fn herkunft_farben(u: Option<&UnsicherAnsicht>) -> (Color, Color) {
    let (grund, rand) = match u {
        Some(u) if !u.maschine => (stil::VIOLETT_GRUND, stil::VIOLETT),
        Some(u) if u.pruefer => (stil::BERNSTEIN_GRUND, stil::VIOLETT),
        _ => (stil::BERNSTEIN_GRUND, stil::BERNSTEIN_PUNKT),
    };
    match u {
        Some(u) if u.falsch => (grund, stil::ROT),
        _ => (grund, rand),
    }
}

/// Formate des Kerns auf ein Stück legen (außen zuerst, das innere gewinnt).
fn formate_anwenden(s: &mut Stueck, formate: &[Format], z: &ZeileAnsicht) {
    for f in formate {
        match f {
            Format::Unsicher { k, leer } => {
                let (grund, rand) = herkunft_farben(z.unsicher.get(*k));
                s.grund = Some(grund);
                s.rand = Some(rand);
                s.rund = false;
                if *leer {
                    s.gewicht = font::Weight::Bold;
                    s.farbe = Some(stil::BERNSTEIN);
                }
            }
            Format::Gestrichen => s.gestrichen = true,
            Format::Darueber => {
                s.klein = true;
                s.hoch = 1;
            }
            Format::Darunter => {
                s.klein = true;
                s.hoch = -1;
            }
            Format::Umrahmt => {
                s.rand = Some(stil::TINTE);
                s.rund = false;
            }
            Format::Kreis => {
                s.rand = Some(stil::TINTE);
                s.rund = true;
            }
            Format::Unterstrichen => s.unterstrichen = true,
            Format::Doppelt => {
                s.unterstrichen = true;
                if s.gewicht != font::Weight::Bold {
                    s.gewicht = font::Weight::Semibold;
                }
            }
            Format::Rot => s.farbe = Some(stil::ROT),
            Format::Blei => s.farbe = Some(stil::GEDAEMPFT),
            Format::Ueberschrieben { vorher } => {
                s.vorher = Some(vorher.clone());
                s.grund.get_or_insert(stil::LINIE_HELL);
            }
            Format::AusKurzschrift | Format::KurzOffen | Format::Kreismarke => {}
        }
    }
    // Die Kreismarke ist selbst der Kreis.
    if formate.contains(&Format::Kreismarke) {
        s.rand = None;
    }
}

/// Die Stücke einer Zeile, je Spalte (getrennt an den Tabs) eine Liste.
///
/// `teile` ist [`zerlegen`] des Zeilentexts. Kurzschrift-Stellen (`unsicher` mit
/// [`UnsicherAnsicht::kurzschrift`]) zeigen nur `∿`, nie den Text darin; `⟨?⟩` bleibt
/// `∿`, `(○)` wird `○`. Danach legen die Zusätze ihre Formate darüber
/// ([`Zusatz::zeilen_format`], in ihrer Reihenfolge).
pub fn stuecke(z: &ZeileAnsicht, teile: &[Teil], zusaetze: &[Box<dyn Zusatz>]) -> Vec<Vec<Stueck>> {
    let mut segmente: Vec<Vec<Stueck>> = vec![Vec::new()];
    let mut zeichen = 0usize;
    // Die Kurzschrift-Stelle, deren `∿` schon steht (eine Stelle kann aus mehreren
    // Teilen bestehen).
    let mut letzte_kurz: Option<usize> = None;
    // Darüber/darunter im vorigen Stück: `˄`/`˅` nur am Anfang.
    let mut vorher_eingefuegt = (false, false);
    for teil in teile {
        let (text, formate) = match teil {
            Teil::Tab => {
                segmente.push(Vec::new());
                zeichen += 1;
                letzte_kurz = None;
                vorher_eingefuegt = (false, false);
                continue;
            }
            Teil::Text { text, formate } => (text, formate),
        };
        let kreismarke = formate.contains(&Format::Kreismarke);
        let laenge = text.chars().count().max(usize::from(kreismarke));
        let kurz = formate.iter().find_map(|f| match f {
            Format::Unsicher { k, .. } if z.unsicher.get(*k).is_some_and(|u| u.kurzschrift) => {
                Some(*k)
            }
            _ => None,
        });
        let (gezeigt, gezeigt_formate) = match kurz {
            Some(k) if letzte_kurz == Some(k) => {
                zeichen += laenge;
                continue;
            }
            Some(k) => {
                letzte_kurz = Some(k);
                (
                    "∿".to_string(),
                    vec![Format::AusKurzschrift, Format::KurzOffen],
                )
            }
            None => {
                letzte_kurz = None;
                let t = if kreismarke {
                    "○".into()
                } else {
                    text.clone()
                };
                (t, formate.clone())
            }
        };
        let mut s = Stueck::neu(gezeigt, zeichen);
        if kurz.is_none() {
            formate_anwenden(&mut s, formate, z);
        }
        let teil = Teil::Text {
            text: s.text.clone(),
            formate: gezeigt_formate,
        };
        for st in zusaetze.iter().filter_map(|zu| zu.zeilen_format(&teil)) {
            if st.farbe.is_some() {
                s.farbe = st.farbe;
            }
            if st.grund.is_some() {
                s.grund = st.grund;
            }
            s.kursiv |= st.kursiv;
        }
        let eingefuegt = if kurz.is_some() {
            (false, false)
        } else {
            (
                formate.contains(&Format::Darueber),
                formate.contains(&Format::Darunter),
            )
        };
        let seg = segmente.last_mut().expect("mindestens eine Spalte");
        if eingefuegt.0 && !vorher_eingefuegt.0 {
            seg.push(Stueck::zeichen_davor("˄", zeichen));
        }
        if eingefuegt.1 && !vorher_eingefuegt.1 {
            seg.push(Stueck::zeichen_davor("˅", zeichen));
        }
        vorher_eingefuegt = eingefuegt;
        if !s.text.is_empty() {
            seg.push(s);
        }
        zeichen += laenge;
    }
    segmente
}

/// Ort eines Bruchteils `f` der Seite in der Liste: Sie beginnt bei 5 % der Seite.
fn x_von(f: f64, breite: f32) -> f32 {
    (((f - SATZ_RAND) / (1.0 - SATZ_RAND)) as f32 * breite).max(0.0)
}

/// Linke Kanten der `anzahl` Spalten einer Zeile im Textfeld der Breite `breite`
/// (pruefen.html:722-725): gemessene `spalten[j]` (auch für die erste), sonst die erste
/// am Rand, die n-te am n-ten Spaltenanfang der Seite (`tabstopps`, sortiert, nach dem
/// letzten der letzte), ohne Spaltenanfänge 0,05 + j·0,2. `None`: Die Zeile fließt
/// (keine `spalten` und keine `tabstopps`, oder nur ein Teil); dann trennt ein Tab
/// 1,4 em.
pub fn spalten_anfaenge(
    spalten: Option<&[Option<f64>]>,
    tabstopps: &[f64],
    anzahl: usize,
    breite: f32,
) -> Option<Vec<f32>> {
    if spalten.is_none() && (tabstopps.is_empty() || anzahl < 2) {
        return None;
    }
    let anfang = |j: usize| -> f64 {
        if let Some(f) = spalten.and_then(|s| s.get(j).copied().flatten()) {
            f
        } else if j == 0 {
            SATZ_RAND
        } else if tabstopps.is_empty() {
            SATZ_RAND + j as f64 * 0.2
        } else {
            tabstopps[j.min(tabstopps.len()) - 1]
        }
    };
    Some((0..anzahl).map(|j| x_von(anfang(j), breite)).collect())
}

/// Ein Abschnitt einer Zeile: eine Spalte, in fließenden Zeilen alle Teile.
#[derive(Debug, Clone, PartialEq)]
pub struct Abschnitt {
    /// Linke Kante im Textfeld.
    pub x: f32,
    /// Breite in voller Schrift ([`SCHRIFT`]).
    pub breite: f32,
    /// Platz bis zur nächsten Spalte bzw. zum Rand.
    pub platz: f32,
    /// Schriftgröße als Anteil an [`SCHRIFT`] (1 oder kleiner, nie unter [`MIN_FAKTOR`]).
    pub faktor: f32,
    /// Passt in den Platz (sonst „…“ bzw. waagerecht scrollen).
    pub passt: bool,
    /// Die Teile der Zeile (nach Tabs) in diesem Abschnitt.
    pub spalten: Range<usize>,
}

/// Wie pruefen.html:735-756: Jede Spalte beginnt an ihrem Anfang, frühestens einen
/// Spaltabstand nach dem Ende der vorigen; ihr Platz reicht bis zum nächsten Anfang (bis
/// zum Rand bei der letzten). Ist sie breiter, wird die Schrift kleiner, bis auf
/// [`MIN_FAKTOR`]. `voll`: Was nicht passt, steht in ganzer Breite (aktive Zeile, die
/// waagerecht scrollt), sonst nur im Platz (mit „…“).
fn layout(anfaenge: &[f32], breiten: &[f32], gesamt: f32, voll: bool) -> Vec<Abschnitt> {
    let seite = gesamt / (1.0 - SATZ_RAND as f32);
    let (spalt, min) = (SPALT * seite, MIN_PLATZ * seite);
    let n = anfaenge.len().min(breiten.len());
    let mut rechts = f32::NEG_INFINITY;
    (0..n)
        .map(|i| {
            let x = anfaenge[i].max(rechts + spalt).max(0.0);
            let ende = if i + 1 < n {
                anfaenge[i + 1].max(x + min) - spalt
            } else {
                gesamt
            };
            let platz = (ende - x).max(min);
            let w = breiten[i];
            let faktor = if w > platz {
                (platz / w).max(MIN_FAKTOR)
            } else {
                1.0
            };
            let passt = w * faktor <= platz + 0.5;
            rechts = x + if passt || voll { w * faktor } else { platz };
            Abschnitt {
                x,
                breite: w,
                platz,
                faktor,
                passt,
                spalten: i..i + 1,
            }
        })
        .collect()
}

/// Die Abschnitte einer inaktiven Zeile: Spalten mit linken Kanten `anfaenge` und
/// Breiten `breiten` (volle Schrift) im Textfeld der Breite `gesamt` (siehe
/// [`Abschnitt`]).
pub fn zeilen_layout(anfaenge: &[f32], breiten: &[f32], gesamt: f32) -> Vec<Abschnitt> {
    layout(anfaenge, breiten, gesamt, false)
}

/// Was eine Zeile der Liste zeigt (R39).
#[derive(Debug, Clone)]
pub struct Darstellung {
    /// Die Stücke je Teil ([`stuecke`]).
    pub segmente: Vec<Vec<Stueck>>,
    pub abschnitte: Vec<Abschnitt>,
    /// Inaktive Zeile, die nicht ganz passt: endet mit „…“, Tooltip [`Self::voll`].
    pub gekuerzt: bool,
    /// Aktive Zeile, die nicht ganz passt: ganz gesetzt, waagerecht scrollbar.
    pub scrollt: bool,
    /// Höhe der Zeile in der Liste: immer eine Zeile ([`zeile_hoehe`]).
    pub hoehe: f32,
    /// Der ganze gezeigte Text (Teile mit drei Leerzeichen getrennt), für den Tooltip.
    pub voll: String,
    /// Überschriebener Text vorher, für den Tooltip „vorher: …“.
    pub vorher: Vec<String>,
}

/// Setzt eine Zeile für die Liste: Stücke ([`stuecke`]), Spalten
/// ([`spalten_anfaenge`]), Verkleinern und Kürzen bzw. Scrollen ([`Abschnitt`]).
/// `breite` ist die Breite des Textfelds.
pub fn darstellung(
    z: &ZeileAnsicht,
    teile: &[Teil],
    aktiv: bool,
    tabstopps: &[f64],
    breite: f32,
    zusaetze: &[Box<dyn Zusatz>],
) -> Darstellung {
    darstellung_bei(z, teile, aktiv, tabstopps, breite, zusaetze, SCHRIFT)
}

/// [`darstellung`] in der Schriftgröße `schrift` (Breiten, Höhe [`zeile_hoehe`]).
pub fn darstellung_bei(
    z: &ZeileAnsicht,
    teile: &[Teil],
    aktiv: bool,
    tabstopps: &[f64],
    breite: f32,
    zusaetze: &[Box<dyn Zusatz>],
    schrift: f32,
) -> Darstellung {
    let segmente = stuecke(z, teile, zusaetze);
    let breiten: Vec<f32> = segmente
        .iter()
        .map(|s| s.iter().map(|t| t.breite(schrift)).sum())
        .collect();
    let abschnitte = match spalten_anfaenge(z.spalten.as_deref(), tabstopps, segmente.len(), breite)
    {
        Some(anfaenge) => layout(&anfaenge, &breiten, breite, aktiv),
        None => {
            let tabs = segmente.len().saturating_sub(1) as f32 * TAB_LEER * schrift;
            let w = breiten.iter().sum::<f32>() + tabs;
            let mut a = layout(&[0.0], &[w], breite, aktiv);
            a[0].spalten = 0..segmente.len();
            a
        }
    };
    let passt = abschnitte.iter().all(|a| a.passt);
    let voll = segmente
        .iter()
        .map(|s| s.iter().map(|t| t.text.as_str()).collect::<String>())
        .collect::<Vec<_>>()
        .join("   ");
    let mut vorher: Vec<String> = Vec::new();
    for v in segmente.iter().flatten().filter_map(|s| s.vorher.as_ref()) {
        if !vorher.contains(v) {
            vorher.push(v.clone());
        }
    }
    Darstellung {
        segmente,
        abschnitte,
        gekuerzt: !aktiv && !passt,
        scrollt: aktiv && !passt,
        hoehe: zeile_hoehe(schrift),
        voll,
        vorher,
    }
}

/// Ob die Zeilennummer eine offene Stelle anzeigt (`.zeile.u`): wie `stellenZahl`
/// (pruefen.html:459) das Kleinere aus der Zahl der `[?…]` im Text und der Einträge in
/// `unsicher` ohne Kurzschrift, größer als null.
pub fn hat_offene_stelle(z: &ZeileAnsicht) -> bool {
    let mut im_text = 0;
    let mut rest = z.text.as_str();
    while let Some(a) = rest.find("[?") {
        match rest[a + 2..].find(']') {
            Some(e) => {
                im_text += 1;
                rest = &rest[a + 2 + e + 1..];
            }
            None => break,
        }
    }
    im_text.min(z.eintraege_ohne_kurz) > 0
}

/// Welche Zeilen im sichtbaren Ausschnitt des Fotos liegen (Randbalken): dieselbe Regel
/// wie die Kopplung ([`kopplung::sichtbare_zeilen`]: Lage aus `y` bzw. Mitte der
/// `grundlinie`, bei `seite_teil` nur die waagerecht sichtbare Hälfte). Ohne Feld oder
/// Bild keine; Zeilen ohne Lage nie.
pub fn im_foto(seite: &Seite, ansicht: &FotoAnsicht, feld: Size, bild: Size) -> Vec<bool> {
    let n = seite.zeilen_anzahl();
    let mut aus = vec![false; n];
    if !(feld.width > 0.0 && feld.height > 0.0 && bild.width > 0.0 && bild.height > 0.0) {
        return aus;
    }
    let bereich = kopplung::sichtbarer_bereich(ansicht, feld, bild);
    for i in kopplung::sichtbare_zeilen(seite, bereich) {
        aus[i] = true;
    }
    aus
}

/// Neuer Abstand von oben, damit Zeile `zeile` im Ausschnitt (`oben`, `hoehe`) zu sehen
/// ist, mit einer Zeile Luft; `None`, wenn sie schon sichtbar ist oder die Höhe
/// unbekannt.
pub fn scroll_ziel(zeile: usize, oben: f32, hoehe: f32) -> Option<f32> {
    scroll_ziel_bei(zeile, oben, hoehe, ZEILE_HOEHE)
}

/// [`scroll_ziel`] mit der Zeilenhöhe `zh` ([`zeile_hoehe`]).
pub fn scroll_ziel_bei(zeile: usize, oben: f32, hoehe: f32, zh: f32) -> Option<f32> {
    if hoehe <= 0.0 {
        return None;
    }
    let anfang = LISTE_RAND + zeile as f32 * zh;
    let ende = anfang + zh;
    if anfang < oben {
        Some((anfang - zh).max(0.0))
    } else if ende > oben + hoehe {
        Some(ende + zh - hoehe)
    } else {
        None
    }
}

/// Die Seite `d` Schritte neben `jetzt` in `liste` (`blaettern`, pruefen.html:699-702):
/// Ist `jetzt` nicht in der Liste, zählt es als Stelle −1 (wie `findIndex`).
pub fn blaettern_ziel(liste: &[&str], jetzt: &str, d: i32) -> Option<String> {
    let i = liste
        .iter()
        .position(|r| *r == jetzt)
        .map_or(-1, |i| i as i64);
    let j = i + i64::from(d);
    usize::try_from(j)
        .ok()
        .and_then(|j| liste.get(j))
        .map(|r| (*r).to_string())
}

/// Die Seiten, zwischen denen Bild↑/Bild↓ blättert: die im aktuellen Filter und in der
/// Suche der Seitenübersicht ([`crate::seiten::sichtbare`]), ohne nicht lesbare.
pub fn blaetter_liste(tab: &ProjektTab) -> Vec<&str> {
    crate::seiten::sichtbare(tab)
        .into_iter()
        .filter(|k| tab.bestand.contains_key(&k.pfad))
        .map(|k| k.pfad.as_str())
        .collect()
}

impl OffeneSeite {
    /// ↑ (pruefen.html:2373): ohne Wahl die letzte Zeile, sonst eine höher (nicht über die
    /// erste hinaus).
    pub fn zeile_hoch(&mut self) {
        let n = self.seite.zeilen_anzahl();
        if n > 0 {
            let i = self.auswahl.map_or(n - 1, |i| i.saturating_sub(1));
            self.zeile_waehlen(Some(i));
        }
    }

    /// ↓ (pruefen.html:2372): ohne Wahl die erste Zeile, sonst eine tiefer.
    pub fn zeile_runter(&mut self) {
        let n = self.seite.zeilen_anzahl();
        if n > 0 {
            let i = self.auswahl.map_or(0, |i| (i + 1).min(n - 1));
            self.zeile_waehlen(Some(i));
        }
    }

    /// n/N: nächste bzw. vorige unsichere Stelle ohne Kurzschrift, rundum
    /// (`naechsteUnsichere`, Kern [`naechste_stelle`]).
    pub fn stelle_springen(&mut self, vorwaerts: bool) {
        let jetzt = self.auswahl.map(|i| (i, self.stelle));
        if let Some((i, k)) = naechste_stelle(&self.seite, jetzt, vorwaerts) {
            self.auswahl = Some(i);
            self.stelle = Some(k);
        }
    }

    /// Zeilen im sichtbaren Ausschnitt des Fotos ([`im_foto`]).
    pub fn im_foto(&self) -> Vec<bool> {
        match (self.feld, self.bildgroesse()) {
            (Some(feld), Some(bild)) if self.bild.is_some() => {
                im_foto(&self.seite, &self.ansicht, feld, bild)
            }
            _ => vec![false; self.seite.zeilen_anzahl()],
        }
    }

    /// Scrollt die Liste, falls die gewählte Zeile außerhalb des Ausschnitts liegt, und
    /// die aktive Zeile an ihren Anfang. Die Höhe des Ausschnitts kommt aus
    /// `ListeGescrollt`, vorher aus dem Foto-Feld daneben (gleich hoch) ohne den Kopf.
    /// Das Scrollen läuft über [`OffeneSeite::liste_scrollen`]: Sein Echo bewegt das Foto
    /// nicht (Quelle Kopplung).
    pub fn sichtbar_halten(&mut self) -> Task<Message> {
        let Some(i) = self.auswahl else {
            return Task::none();
        };
        let hoehe = self.liste_ausschnitt_hoehe();
        // Die neue aktive Zeile beginnt links (R39: sie scrollt waagerecht).
        let links = operation::scroll_to(
            AKTIVE_ZEILE,
            AbsoluteOffset {
                x: Some(0.0),
                y: None,
            },
        );
        match scroll_ziel_bei(i, self.liste_oben, hoehe, self.zeile_hoehe()) {
            Some(y) => Task::batch([self.liste_scrollen(y), links]),
            None => links,
        }
    }
}

/// Liste nach oben (eine andere Seite ist offen). Das Ziel 0 wird erwartet (R42), sein
/// Echo bewegt das Foto also nicht.
pub fn nach_oben(o: &mut OffeneSeite) -> Task<Message> {
    o.liste_oben = 0.0;
    o.erwarten(0.0);
    operation::scroll_to(
        LISTE,
        AbsoluteOffset {
            x: None,
            y: Some(0.0),
        },
    )
}

/// Ein Stück als Span der Festbreitenschrift.
fn span_aus<'a>(s: &Stueck, em: f32) -> Span<'a, (), Font> {
    let font = Font {
        weight: s.gewicht,
        style: if s.kursiv {
            font::Style::Italic
        } else {
            font::Style::Normal
        },
        ..stil::MONO
    };
    let mut sp = span(s.text.clone())
        .font(font)
        .size(if s.klein { em * KLEIN } else { em })
        .color(s.farbe.unwrap_or(stil::TINTE))
        .underline(s.unterstrichen)
        .strikethrough(s.gestrichen);
    if let Some(g) = s.grund {
        sp = sp.background(g);
    }
    if let Some(r) = s.rand {
        sp = sp.border(Border {
            color: r,
            width: 1.0,
            radius: if s.rund { 8.0 } else { 2.0 }.into(),
        });
    }
    sp
}

/// Teilt eine Spalte in Wörter (Nichtleerzeichen samt folgendem Leerraum), je Wort der
/// Index seines ersten Zeichens; `˄`/`˅` gehören zum folgenden Wort.
fn woerter(seg: &[Stueck]) -> Vec<(usize, Vec<Stueck>)> {
    let mut aus: Vec<(usize, Vec<Stueck>)> = Vec::new();
    let mut nach_leer = true;
    for s in seg {
        if !s.zaehlt {
            if nach_leer || aus.is_empty() {
                aus.push((s.zeichen, Vec::new()));
                nach_leer = false;
            }
            if let Some(w) = aus.last_mut() {
                w.1.push(s.clone());
            }
            continue;
        }
        let mut stueck = String::new();
        for (j, c) in s.text.chars().enumerate() {
            let leer = c.is_whitespace();
            if aus.is_empty() || (!leer && nach_leer) {
                if !stueck.is_empty()
                    && let Some(w) = aus.last_mut()
                {
                    w.1.push(Stueck {
                        text: std::mem::take(&mut stueck),
                        ..s.clone()
                    });
                }
                aus.push((s.zeichen + j, Vec::new()));
            }
            stueck.push(c);
            nach_leer = leer;
        }
        if !stueck.is_empty()
            && let Some(w) = aus.last_mut()
        {
            w.1.push(Stueck {
                text: stueck,
                ..s.clone()
            });
        }
    }
    aus
}

/// Ein Abschnitt als Reihe von Wörtern in der Schriftgröße `em` (Doppelklick auf ein
/// Wort meldet `WortDoppelklick`); Teile in fließenden Zeilen mit 1,4 em Abstand.
fn abschnitt_woerter<'a>(i: usize, d: &Darstellung, a: &Abschnitt, em: f32) -> Row<'a, Message> {
    let mut reihe = Row::new().align_y(Alignment::Center);
    for (k, j) in a.spalten.clone().enumerate() {
        if k > 0 {
            reihe = reihe.push(space().width(TAB_LEER * em));
        }
        for (zeichen, wort) in woerter(&d.segmente[j]) {
            let spans: Vec<Span<'a, (), Font>> = wort.iter().map(|s| span_aus(s, em)).collect();
            reihe = reihe.push(
                mouse_area(
                    rich_text(spans)
                        .font(stil::MONO)
                        .size(em)
                        .wrapping(Wrapping::None),
                )
                .on_double_click(Message::WortDoppelklick { zeile: i, zeichen }),
            );
        }
    }
    reihe
}

/// Eine Zeile der Liste.
///
/// `i` ist der Index der Zeile (für `ZeileWaehlen` und `WortDoppelklick`), `teile`
/// [`zerlegen`] ihres Texts, `tabstopps` die Spaltenanfänge der Seite (sortiert, 0–1),
/// `breite` die Breite des Textfelds, `zusaetze` die eingeschalteten Zusätze (ihre
/// Formate, [`Zusatz::zeilen_format`]).
///
/// Text in `MONO`, gesetzt nach [`darstellung`] (R39: immer eine Zeile hoch); Zeilennummer
/// links (mit offener Stelle bernsteinfarben und fett wie `.zeile.u .nr`,
/// [`hat_offene_stelle`]); aktive Zeile `HELLBLAU` mit Balken `BLAU`; im Foto sichtbare
/// Zeilen mit Randbalken `BALKEN`. Klick wählt die Zeile, Doppelklick auf ein Wort meldet
/// `WortDoppelklick` (Bearbeiten kommt mit Task 25). Der Tooltip der Zeile zeigt bei
/// gekürzter Zeile den ganzen Text, bei Überschriebenem den Text vorher („vorher: …“).
#[allow(clippy::too_many_arguments)]
pub fn zeile_ansicht<'a>(
    i: usize,
    z: &ZeileAnsicht,
    teile: &[Teil],
    aktiv: bool,
    im_foto: bool,
    tabstopps: &[f64],
    breite: f32,
    zusaetze: &[Box<dyn Zusatz>],
    schrift: f32,
) -> Element<'a, Message> {
    let d = darstellung_bei(z, teile, aktiv, tabstopps, breite, zusaetze, schrift);
    let mut inhalt = Row::new().align_y(Alignment::Center);
    let mut rechts = 0.0f32;
    for a in &d.abschnitte {
        if a.x > rechts {
            inhalt = inhalt.push(space().width(a.x - rechts));
        }
        let woerter = abschnitt_woerter(i, &d, a, schrift * a.faktor);
        if a.passt || aktiv {
            inhalt = inhalt.push(woerter);
            rechts = a.x + a.breite * a.faktor;
        } else {
            // Gekürzt, nie ohne Hinweis: „…“ am Ende, der ganze Text im Tooltip.
            let marke = ZEICHEN_BREITE * schrift;
            inhalt = inhalt.push(
                row![
                    container(woerter)
                        .width((a.platz - marke).max(0.0))
                        .clip(true),
                    text("…")
                        .font(stil::MONO)
                        .size(schrift)
                        .color(stil::GEDAEMPFT)
                        .width(marke),
                ]
                .align_y(Alignment::Center),
            );
            rechts = a.x + a.platz;
        }
    }
    let inhalt: Element<'a, Message> = if d.scrollt {
        scrollable(inhalt)
            .id(AKTIVE_ZEILE)
            .direction(Direction::Horizontal(
                Scrollbar::new().width(4).scroller_width(4),
            ))
            .width(Length::Fill)
            .into()
    } else {
        inhalt.into()
    };
    let mut tipp: Vec<String> = Vec::new();
    if d.gekuerzt {
        tipp.push(d.voll.clone());
    }
    tipp.extend(d.vorher.iter().map(|v| trf!("vorher: {v}", "before: {v}")));
    let inhalt: Element<'a, Message> = if tipp.is_empty() {
        inhalt
    } else {
        hinweis(inhalt, tipp.join("\n"))
    };

    let zeile = zeilen_rahmen(z, aktiv, im_foto, inhalt, d.hoehe);
    mouse_area(zeile)
        .on_press(Message::ZeileWaehlen(Some(i)))
        .interaction(iced::mouse::Interaction::Pointer)
        .into()
}

/// Die Zeile im Feld (Task 25): derselbe Rahmen wie [`zeile_ansicht`] (aktiv), statt der
/// Wörter das Eingabefeld ([`Editor::ansicht`]). Keine Knöpfe an der Zeile.
/// `schrift` ist die Schriftgröße der Liste.
pub fn editor_zeile<'a>(
    z: &ZeileAnsicht,
    editor: &'a Editor,
    schrift: f32,
) -> Element<'a, Message> {
    zeilen_rahmen(
        z,
        true,
        false,
        editor.ansicht_bei(schrift),
        zeile_hoehe(schrift),
    )
}

/// Rahmen einer Zeile der Liste: Balken, Nummer, Inhalt; aktive Zeile `HELLBLAU`.
fn zeilen_rahmen<'a>(
    z: &ZeileAnsicht,
    aktiv: bool,
    im_foto: bool,
    inhalt: Element<'a, Message>,
    hoehe: f32,
) -> Element<'a, Message> {
    let (nr_farbe, nr_font) = if aktiv {
        (stil::BLAU, stil::MONO)
    } else if hat_offene_stelle(z) {
        (
            stil::BERNSTEIN,
            Font {
                weight: font::Weight::Bold,
                ..stil::MONO
            },
        )
    } else {
        (stil::GEDAEMPFT, stil::MONO)
    };
    let nummer = text(z.n.to_string())
        .size(12)
        .font(nr_font)
        .color(nr_farbe)
        .width(26)
        .align_x(Alignment::End);
    let balken_farbe = if aktiv {
        Some(stil::BLAU)
    } else if im_foto {
        Some(stil::BALKEN)
    } else {
        None
    };
    let balken = container(space())
        .width(3)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: balken_farbe.map(Into::into),
            ..container::Style::default()
        });
    let zeile = row![
        balken,
        space().width(15),
        nummer,
        space().width(14),
        container(inhalt).width(Length::Fill),
        space().width(18),
    ]
    .align_y(Alignment::Center)
    .height(hoehe);
    let grund = aktiv.then_some(stil::HELLBLAU);
    container(zeile)
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: grund.map(Into::into),
            ..container::Style::default()
        })
        .into()
}

/// Lage der Mini-Leiste in der Liste (links, oben), wenn die Liste `breite` breit ist:
/// über der Zeile `zeile` am Anfang der Auswahl ([`Editor::auswahl_x`]: am Feldanfang,
/// wenn das Feld waagerecht verschoben sein kann); ist darüber kein Platz, darunter.
/// `schrift` ist die Schriftgröße der Liste.
pub fn minileiste_lage(
    editor: &Editor,
    zeile: usize,
    liste_oben: f32,
    breite: f32,
    schrift: f32,
) -> (f32, f32) {
    let zh = zeile_hoehe(schrift);
    let oben = LISTE_RAND + zeile as f32 * zh - liste_oben;
    let y = oben - crate::kontextleiste::MINI_HOEHE - 2.0;
    let y = if y < 0.0 { oben + zh + 2.0 } else { y };
    let feld = (breite - ZEILE_RAHMEN).max(0.0);
    (ZEILE_LINKS + editor.auswahl_x_bei(feld, schrift), y)
}

/// Kopf „<Gruppe> · <Bild>“ der offenen Seite (Gruppe wie in der Seitenübersicht, etwa
/// „Band VI“; ohne Gruppe nur das Bild).
pub fn kopf_titel(o: &OffeneSeite) -> String {
    let k = seite_kurz(&o.rel, &o.seite);
    if k.gruppe.is_empty() {
        k.bild
    } else {
        format!("{} · {}", gruppen_titel(&k.gruppe), k.bild)
    }
}

/// Zeile, in der das Feld in der Liste steht: nicht, wenn es verwaist ist (die Zeile gibt
/// es nach „Neu laden“ nicht mehr, Task 25a) – dann stünde es an einer fremden Zeile.
pub fn feld_in_zeile(o: &OffeneSeite) -> Option<usize> {
    o.editor
        .as_ref()
        .filter(|e| !e.verwaist && e.zeile < o.seite.zeilen_anzahl())
        .map(|e| e.zeile)
}

/// Tooltip des verwaisten Feldes; die Tasten kommen aus [`crate::hilfe::KUERZEL`].
pub static VERWAIST_TIPP: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    use crate::hilfe::{self, taste};
    trf!(
        "Dein Text ist nicht übernommen. Kopiere ihn ({}, {}) und setze ihn in die richtige Zeile; {} verwirft ihn.",
        "Your text has not been applied. Copy it ({}, {}) and put it in the right line; {} discards it.",
        taste(hilfe::ALLES.t()),
        taste(hilfe::KOPIEREN.t()),
        taste(hilfe::ESC.t()),
    )
});

/// Ein verwaistes Feld an neutraler Stelle über der Liste: der Text bleibt zum Kopieren,
/// Esc bzw. „Abbrechen“ verwirft ihn.
fn verwaistes_feld(e: &Editor, schrift: f32) -> Element<'_, Message> {
    container(
        column![
            row![
                text(tr!(
                    "Diese Zeile gibt es nach dem Neuladen nicht mehr",
                    "This line no longer exists after reloading"
                ))
                .size(12)
                .font(stil::SANS_HALBFETT)
                .color(stil::ROT),
                info(VERWAIST_TIPP.as_str()),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
            e.ansicht_bei(schrift),
        ]
        .spacing(6),
    )
    .padding([8, 18])
    .width(Length::Fill)
    .into()
}

/// Die Abschrift-Karte: Kopf („<Gruppe> · <Bild>“, „n Zeilen“ bzw. „Zeile i von n“,
/// Legende als ⓘ) und die scrollbare Zeilenliste; darüber die Ebene [`ListenRad`]
/// (Strg/Cmd+Mausrad zoomt das Foto, `skalierung` wie im Foto).
pub fn ansicht<'a>(
    tab: &'a ProjektTab,
    o: &'a OffeneSeite,
    skalierung: f32,
) -> Element<'a, Message> {
    let n = o.seite.zeilen_anzahl();
    let wo = match o.auswahl {
        Some(i) => trf!("Zeile {} von {n}", "Line {} of {n}", i + 1),
        None => trf!("{n} Zeilen", "{n} lines"),
    };
    let sichtbar = o.im_foto();
    let mut tabstopps: Vec<f64> = o
        .tabstopps()
        .into_iter()
        .filter(|x| *x > 0.0 && *x < 1.0)
        .collect();
    tabstopps.sort_by(f64::total_cmp);
    let zusaetze = &tab.zusaetze;
    let editor = o.editor.as_ref().filter(|_| tab.workspace.mit_seite());
    // Task 25o: Das Band bleibt beim Bearbeiten; „Abbrechen“ und „Fertig“ stehen hier.
    let mut kopf = row![
        text(kopf_titel(o))
            .size(13)
            .font(stil::SANS_HALBFETT)
            .color(stil::TINTE)
            .wrapping(text::Wrapping::None),
        space().width(Length::Fill),
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    kopf = match editor {
        Some(e) => {
            let knopf = |titel: &'static str, m: Message, haupt: bool, tipp: &'static str| {
                hinweis(
                    button(text(titel).size(13))
                        .padding([3, 12])
                        .style(if haupt {
                            stil::knopf_primaer
                        } else {
                            stil::knopf
                        })
                        .on_press(m),
                    tipp,
                )
            };
            kopf.push(
                text(trf!(
                    "Zeile {} bearbeiten",
                    "Edit line {}",
                    crate::editor::zeilen_nummer(&o.seite, e.zeile)
                ))
                .size(13)
                .font(stil::SANS_HALBFETT)
                .color(stil::BLAU),
            )
            .push(knopf(
                tr!("Abbrechen", "Cancel"),
                Message::EditorAbbrechen,
                false,
                hilfe::mit_taste(tr!("Verwerfen", "Discard"), hilfe::ESC.t()),
            ))
            .push(knopf(
                tr!("Fertig", "Done"),
                Message::EditorFertig,
                true,
                hilfe::mit_taste(tr!("Übernehmen", "Apply"), hilfe::BEARBEITEN.t()),
            ))
        }
        None => kopf.push(klein(wo)).push(info(LEGENDE.as_str())),
    };
    let kopf = container(kopf)
        .padding([0, 18])
        .height(KOPF_HOEHE)
        .align_y(Alignment::Center);
    let feld_zeile = feld_in_zeile(o);
    let verwaist = editor.filter(|e| e.verwaist);
    let schrift = o.schrift;
    let liste = responsive(move |groesse| {
        let breite = (groesse.width - ZEILE_RAHMEN).max(0.0);
        let zeilen = (0..n).filter_map(|i| {
            let z = o.seite.ansicht(i)?;
            if let Some(e) = editor.filter(|_| feld_zeile == Some(i)) {
                return Some(editor_zeile(&z, e, schrift));
            }
            let teile = zerlegen(&z.text);
            Some(zeile_ansicht(
                i,
                &z,
                &teile,
                o.auswahl == Some(i),
                sichtbar.get(i).copied().unwrap_or(false),
                &tabstopps,
                breite,
                zusaetze,
                schrift,
            ))
        });
        scrollable(container(Column::with_children(zeilen)).padding([LISTE_RAND, 0.0]))
            .id(LISTE)
            .on_scroll(|v| Message::ListeGescrollt(ListenAusschnitt::aus(v)))
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    });
    // Strg/Cmd+Mausrad über der Liste zoomt das Foto (unsichtbare Ebene darüber).
    let rad = ListenRad {
        feld: o.feld.filter(|_| o.bild.is_some()),
        skalierung,
    };
    let mut liste = stack![liste, canvas(rad).width(Length::Fill).height(Length::Fill)];
    // Die Mini-Leiste schwebt über der Auswahl im Feld (eigene Ebene, kein Overlay).
    let (projekt, workspace, liste_oben) = (&tab.projekt, tab.workspace, o.liste_oben);
    let kontext = move || Kontext {
        projekt,
        seite: Some(o),
        workspace,
    };
    if let Some(e) = editor
        && feld_zeile.is_some()
        && crate::kontextleiste::minileiste(e, zusaetze, &kontext()).is_some()
    {
        // `responsive`: die Breite entscheidet, ob die Lage im Feld verlässlich ist.
        liste = liste.push(responsive(move |groesse| {
            let (x, y) = minileiste_lage(e, e.zeile, liste_oben, groesse.width, schrift);
            match crate::kontextleiste::minileiste(e, zusaetze, &kontext()) {
                Some(mini) => container(mini)
                    .padding(iced::Padding {
                        top: y.max(0.0),
                        left: x.max(0.0),
                        ..iced::Padding::ZERO
                    })
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .into(),
                None => space().into(),
            }
        }));
    }
    let trenner = || {
        container(space())
            .width(Length::Fill)
            .height(1)
            .style(|_| container::Style {
                background: Some(stil::LINIE_HELL.into()),
                ..container::Style::default()
            })
    };
    let mut karte = column![kopf, trenner()];
    if let Some(e) = verwaist {
        karte = karte.push(verwaistes_feld(e, o.schrift)).push(trenner());
    }
    container(karte.push(liste))
        .width(Length::Fill)
        .height(Length::Fill)
        .style(stil::karte)
        .into()
}
