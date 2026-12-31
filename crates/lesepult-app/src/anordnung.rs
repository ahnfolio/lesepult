//! Foto, Text und Reiter frei anordnen: am Griff mit den sechs Punkten ziehen, neben oder unter
//! einen anderen Bereich, oder aus dem Fenster heraus in ein eigenes.
//!
//! * [`aufriss`] rechnet aus der [`Anordnung`] die Rechtecke; Ansicht, Schieber und Ziele benutzen
//!   dieselbe Rechnung. Angezeigt wird beim Ziehen genau der Platz, an dem der Bereich landet.
//! * [`flaeche`] ist das Widget dazu. Seine Kinder stehen immer in derselben Reihenfolge, deshalb
//!   behalten Foto, Text und Reiter beim Umstellen ihren Zustand.
//! * Eigene Fenster gibt es, solange ein Projekt offen ist (`fenster_abgleichen`). Der
//!   Datenstand ist derselbe, also folgen alle Fenster einander von selbst.

mod widget;

use std::cell::Cell;
use std::collections::BTreeMap;

use iced::widget::{
    Column, button, center, column, container, mouse_area, opaque, row, space, stack, text,
};
use iced::{Alignment, Element, Length, Point, Rectangle, Size, Task, Vector, window};
use lesepult_kern::anordnung::{Anordnung, Bereich, Fensterlage, Seite};

use crate::app::{App, Message, Tab, Workspace};
use crate::fussleiste;
use crate::inspektor;
use crate::projekt::ProjektTab;
use crate::pruefen::{self, FOTO_ANTEIL_MAX, FOTO_ANTEIL_MIN};
use gestalt::{stil, symbol};
pub use widget::flaeche;

/// Rand rundum und Fuge zwischen zwei Bereichen.
pub const RAND: f32 = 12.0;
/// Höhe der Zeile mit Griff und Name über jedem Bereich.
pub const KOPF: f32 = 28.0;
/// Weniger hoch wird ein Bereich am Schieber nicht.
const HOEHE_MIN: f32 = 90.0;
/// So liegt ein eigenes Fenster unter dem Zeiger, wenn es losgelassen wird.
const GRIFF_IM_FENSTER: Vector = Vector::new(40.0, 14.0);
/// Kleinstes eigenes Fenster.
const FENSTER_MIN: Size = Size::new(320.0, 240.0);

pub const EINER_BLEIBT: sprache::Wort = sprache::Wort::neu(
    "Ein Bereich bleibt immer im Hauptfenster.",
    "One area always stays in the main window.",
);
/// Eintrag im Menü „Ansicht“ und im Menü am Namen.
pub const STANDARD: sprache::Wort = sprache::Wort::neu("Standardanordnung", "Default layout");

pub fn name(b: Bereich) -> &'static str {
    match b {
        Bereich::Foto => tr!("Foto", "Photo"),
        Bereich::Text => tr!("Text", "Text"),
        Bereich::Reiter => tr!("Reiter", "Tabs"),
    }
}

/// Breiten und Höhen, die sich mit den Schiebern ändern.
#[derive(Debug, Clone, PartialEq)]
pub struct Masse {
    /// Anteil der Spalte mit dem Foto neben der mit dem Text.
    pub anteil: f32,
    /// Breite der Spalte, in der nur die Reiter stehen.
    pub reiter: f32,
    pub hoehen: BTreeMap<Bereich, f32>,
}

/// Was der Schieber zwischen zwei Bereichen verändert.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Schieber {
    /// Zwischen den Spalten `i` und `i + 1`.
    Spalten(usize),
    /// Zwischen zwei Bereichen untereinander.
    Hoehe(Bereich, Bereich),
}

/// Die Rechtecke einer Anordnung in einer Fläche.
#[derive(Debug, Clone, Default)]
pub struct Aufriss {
    pub bereiche: Vec<(Bereich, Rectangle)>,
    schieber: Vec<(Schieber, Rectangle)>,
    pub fuss: Rectangle,
    /// Lage der Spalten: links und Breite.
    spalten: Vec<(f32, f32)>,
    /// Spalte, in der nur die Reiter stehen (neben anderen).
    reiter: Option<usize>,
    /// Breite, die sich Foto und Text teilen.
    nutzbar: f32,
}

impl Aufriss {
    pub fn rechteck(&self, b: Bereich) -> Option<Rectangle> {
        self.bereiche.iter().find(|(x, _)| *x == b).map(|(_, r)| *r)
    }

    /// Mitte der Fuge zwischen Foto und Text, vom linken Rand der Fußleiste; sonst deren Mitte.
    /// Darunter steht das Blättern.
    pub fn fuge(&self, spalten: &[Vec<Bereich>]) -> f32 {
        let hat = |i: usize, b| spalten.get(i).is_some_and(|s| s.contains(&b));
        let nebeneinander = |i: usize| {
            (hat(i, Bereich::Foto) && hat(i + 1, Bereich::Text))
                || (hat(i, Bereich::Text) && hat(i + 1, Bereich::Foto))
        };
        (0..self.spalten.len().saturating_sub(1))
            .find(|i| nebeneinander(*i))
            .map_or(self.fuss.width / 2.0, |i| {
                self.spalten[i + 1].0 - RAND / 2.0 - self.fuss.x
            })
    }
}

/// Teilt `platz` auf `spalten` auf (nur Bereiche, die gerade zu sehen sind). Unten bleibt Platz
/// für die Fußleiste, nur nicht neben ihr, wo die Reiter außen allein stehen.
pub fn aufriss(spalten: &[Vec<Bereich>], m: &Masse, platz: Size) -> Aufriss {
    let n = spalten.len();
    let nur_reiter = |s: &Vec<Bereich>| s.as_slice() == [Bereich::Reiter];
    let reiter = spalten.iter().position(nur_reiter).filter(|_| n > 1);
    let breite_reiter = m.reiter.min(platz.width / 2.0);
    let fugen = RAND * n.saturating_sub(1) as f32;
    let fest = if reiter.is_some() { breite_reiter } else { 0.0 };
    let nutzbar = (platz.width - 2.0 * RAND - fugen - fest).max(0.0);
    let flexibel = n - usize::from(reiter.is_some());
    // In Tausendsteln wie gemerkt.
    let anteil = (m.anteil * 1000.0).round() / 1000.0;
    let aussen = reiter.filter(|i| *i == 0 || *i + 1 == n);
    let mut aus = Aufriss {
        reiter,
        nutzbar,
        ..Aufriss::default()
    };
    let mut x = RAND;
    for (i, s) in spalten.iter().enumerate() {
        let breite = if reiter == Some(i) {
            breite_reiter
        } else if flexibel < 2 {
            nutzbar
        } else if s.contains(&Bereich::Foto) {
            nutzbar * anteil
        } else {
            nutzbar * (1.0 - anteil)
        };
        let unten = if aussen == Some(i) {
            RAND
        } else {
            RAND + fussleiste::HOEHE
        };
        let hoehe = (platz.height - RAND - unten).max(0.0);
        let gewicht = |b: &Bereich| m.hoehen.get(b).copied().unwrap_or(1.0);
        let summe: f32 = s.iter().map(gewicht).sum();
        let frei = (hoehe - RAND * s.len().saturating_sub(1) as f32).max(0.0);
        let mut y = RAND;
        for (k, b) in s.iter().enumerate() {
            let h = frei * gewicht(b) / summe;
            let ecke = Point::new(x, y);
            aus.bereiche
                .push((*b, Rectangle::new(ecke, Size::new(breite, h))));
            y += h;
            if let Some(darunter) = s.get(k + 1) {
                let fuge = Rectangle::new(Point::new(x, y), Size::new(breite, RAND));
                aus.schieber.push((Schieber::Hoehe(*b, *darunter), fuge));
            }
            y += RAND;
        }
        aus.spalten.push((x, breite));
        x += breite;
        if i + 1 < n {
            let bis_unten = platz.height - RAND - fussleiste::HOEHE;
            let hoehe = (bis_unten - RAND).max(0.0);
            let fuge = Rectangle::new(Point::new(x, RAND), Size::new(RAND, hoehe));
            aus.schieber.push((Schieber::Spalten(i), fuge));
        }
        x += RAND;
    }
    let belegt = if aussen.is_some() {
        breite_reiter + RAND
    } else {
        0.0
    };
    aus.fuss = Rectangle {
        x: if aussen == Some(0) { belegt } else { 0.0 },
        y: (platz.height - fussleiste::HOEHE).max(0.0),
        width: (platz.width - belegt).max(0.0),
        height: fussleiste::HOEHE.min(platz.height),
    };
    aus
}

/// Neue Maße, wenn die Fuge `s` jetzt bei `bei` beginnt (waagerecht bzw. senkrecht).
fn geschoben(a: &Aufriss, spalten: &[Vec<Bereich>], m: &Masse, s: Schieber, bei: f32) -> Masse {
    let mut neu = m.clone();
    match s {
        Schieber::Hoehe(oben, unten) => {
            let (Some(o), Some(u)) = (a.rechteck(oben), a.rechteck(unten)) else {
                return neu;
            };
            let beide = o.height + u.height;
            if beide < 2.0 * HOEHE_MIN {
                return neu;
            }
            let hoehe = (bei - o.y).clamp(HOEHE_MIN, beide - HOEHE_MIN);
            let gewicht = |b| m.hoehen.get(&b).copied().unwrap_or(1.0);
            let summe = gewicht(oben) + gewicht(unten);
            neu.hoehen.insert(oben, summe * hoehe / beide);
            neu.hoehen.insert(unten, summe * (1.0 - hoehe / beide));
        }
        Schieber::Spalten(i) => {
            let n = a.spalten.len();
            let (links, rechts) = (a.spalten[i], a.spalten[i + 1]);
            let platz = a.spalten[n - 1].0 + a.spalten[n - 1].1 + RAND;
            // Breite der Spalte `spalte` als Anteil des Fotos.
            let anteil = |spalte: usize, breite: f32, nutzbar: f32| {
                let q = breite / nutzbar;
                let q = if spalten[spalte].contains(&Bereich::Foto) {
                    q
                } else {
                    1.0 - q
                };
                if nutzbar > 0.0 && q.is_finite() {
                    q.clamp(FOTO_ANTEIL_MIN, FOTO_ANTEIL_MAX)
                } else {
                    m.anteil
                }
            };
            if a.reiter == Some(i + 1) && i + 2 == n {
                neu.reiter = inspektor::gezogen(bei + RAND, platz);
            } else if a.reiter == Some(i) && i == 0 {
                neu.reiter = inspektor::gezogen(platz - bei, platz);
            } else if a.reiter == Some(i) {
                // Mitten drin: Die Spalte links davon behält ihre Breite.
                neu.reiter = inspektor::gezogen(platz - RAND - (bei - links.0), platz);
                let nutzbar = a.nutzbar + links.1 - neu.reiter;
                neu.anteil = anteil(i - 1, a.spalten[i - 1].1, nutzbar);
            } else {
                neu.anteil = anteil(i, bei - links.0, a.nutzbar);
                debug_assert!(rechts.0 > links.0);
            }
        }
    }
    neu
}

/// Wo `b` landet, wenn es bei `p` losgelassen wird: Nachbar und Seite.
fn ziel_bei(a: &Aufriss, b: Bereich, p: Point) -> Option<(Bereich, Seite)> {
    let (an, r) = a.bereiche.iter().find(|(x, r)| *x != b && r.contains(p))?;
    let seite = if p.y > r.y + r.height * 0.62 {
        Seite::Unten
    } else if p.x < r.center_x() {
        Seite::Links
    } else {
        Seite::Rechts
    };
    Some((*an, seite))
}

/// Steht das Foto neben dem Text? In „Eintragen“ lässt es sich ausblenden.
pub(crate) fn foto_zu_sehen(tab: &ProjektTab) -> bool {
    tab.offen.as_ref().is_none_or(|o| !o.ohne_foto())
        && (tab.workspace != Workspace::Eintragen || tab.eintragen_foto)
}

/// Ist `b` bei der offenen Seite zu sehen? Ohne Foto fehlt das Foto, in „Abschreiben“ stehen die
/// Reiter nur mit dem Werkzeug „Inspektor“ da. Ein eigenes Fenster zeigt sie immer.
fn zu_sehen(tab: &ProjektTab, b: Bereich) -> bool {
    match b {
        Bereich::Foto => foto_zu_sehen(tab),
        Bereich::Text => true,
        Bereich::Reiter => inspektor::sichtbar(tab),
    }
}

/// Die Spalten, die im Hauptfenster gerade zu sehen sind.
pub fn sichtbare(tab: &ProjektTab, a: &Anordnung) -> Vec<Vec<Bereich>> {
    let da: Vec<_> = (Bereich::ALLE.into_iter())
        .filter(|b| zu_sehen(tab, *b))
        .collect();
    sichtbare_spalten(a, &da)
}

fn sichtbare_spalten(a: &Anordnung, da: &[Bereich]) -> Vec<Vec<Bereich>> {
    (a.spalten.iter())
        .map(|s| s.iter().copied().filter(|b| da.contains(b)).collect())
        .filter(|s: &Vec<Bereich>| !s.is_empty())
        .collect()
}

pub fn masse(tab: &ProjektTab) -> Masse {
    Masse {
        anteil: tab.foto_anteil,
        reiter: tab.rechte_spalte,
        hoehen: tab.anordnung.hoehen.clone(),
    }
}

/// Lage der Fußleiste in einer Fläche der Breite `breite`.
pub fn fuss(tab: &ProjektTab, breite: f32) -> Rectangle {
    let spalten = sichtbare(tab, &tab.anordnung);
    aufriss(&spalten, &masse(tab), Size::new(breite, 600.0)).fuss
}

/// Mitte der Fuge zwischen Foto und Text in der Fußleiste der Breite `breite`. Außen stehende
/// Reiter liegen neben ihr und zählen nicht mit.
pub fn fuge(tab: &ProjektTab, breite: f32) -> f32 {
    let mut spalten = sichtbare(tab, &tab.anordnung);
    let nur_reiter = |s: Option<&Vec<Bereich>>| s.is_some_and(|s| s[..] == [Bereich::Reiter]);
    if spalten.len() > 1 && nur_reiter(spalten.first()) {
        spalten.remove(0);
    } else if spalten.len() > 1 && nur_reiter(spalten.last()) {
        spalten.pop();
    }
    aufriss(&spalten, &masse(tab), Size::new(breite, 600.0)).fuge(&spalten)
}

// ---------- Ansicht ----------

/// Zeile über einem Bereich: sechs Punkte und der Name. Greifen lässt sich die ganze Zeile, das
/// übernimmt das Widget; ein Klick öffnet das Menü.
fn kopf<'a>(b: Bereich) -> Element<'a, Message> {
    container(
        row![
            symbol(gestalt::symbole::GRIFF, 16.0, stil::GEDAEMPFT),
            text(name(b)).size(13).font(stil::SANS_HALBFETT)
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .padding([0, 6])
    .width(Length::Fill)
    .height(KOPF)
    .align_y(Alignment::Center)
    .into()
}

fn bereich<'a>(tab: &'a ProjektTab, b: Bereich, skalierung: f32) -> Element<'a, Message> {
    let inhalt = match &tab.offen {
        Some(o) if b != Bereich::Foto || !o.ohne_foto() => pruefen::bereich(tab, o, b, skalierung),
        Some(_) => leer(tr!("Diese Seite hat kein Foto.", "This page has no photo.")),
        None => leer(tr!(
            "Hier erscheint die offene Seite.",
            "The open page appears here."
        )),
    };
    column![kopf(b), inhalt].into()
}

fn leer<'a>(t: &'a str) -> Element<'a, Message> {
    center(text(t).style(stil::text2)).into()
}

/// Kleines Menü unter dem Namen eines Bereichs.
fn menue<'a>(b: Bereich, draussen: bool) -> Element<'a, Message> {
    let eintrag = |t: &'static str, n| {
        gestalt::menue::eintrag(t, None, "", Some(Message::Anordnung(n)), None, false)
    };
    let erster = if draussen {
        eintrag(
            tr!("Zurück ins Hauptfenster", "Back to the main window"),
            AnordnungNachricht::Heim(b),
        )
    } else {
        eintrag(
            tr!("Eigenes Fenster", "Separate window"),
            AnordnungNachricht::Loesen {
                bereich: b,
                punkt: None,
                groesse: None,
            },
        )
    };
    let l = Column::new()
        .push(erster)
        .push(eintrag(STANDARD.t(), AnordnungNachricht::Standard));
    opaque(container(l).padding(5).width(230).style(stil::menue))
}

/// Foto, Text und Reiter im Hauptfenster, darunter die Fußleiste.
pub fn ansicht<'a>(
    tab: &'a ProjektTab,
    lage: &'a Lage,
    fenster: Size,
    skalierung: f32,
) -> Element<'a, Message> {
    let Some(o) = &tab.offen else {
        return pruefen::keine_seite(tab);
    };
    let spalten = sichtbare(tab, &tab.anordnung);
    let da = |b: Bereich| spalten.iter().flatten().any(|x| *x == b);
    let mut kinder: Vec<Element<'a, Message>> = Bereich::ALLE
        .into_iter()
        .map(|b| {
            if da(b) {
                bereich(tab, b, skalierung)
            } else {
                space().into()
            }
        })
        .collect();
    kinder.push(fussleiste::ansicht(tab, o));
    let offen = lage.menue.filter(|b| da(*b));
    kinder.push(offen.map_or_else(|| space().into(), |b| menue(b, false)));
    let leer = spalten.is_empty();
    let inhalt = flaeche(kinder, &tab.anordnung, spalten, masse(tab))
        .menue(offen)
        .fenster(fenster)
        .fremd(lage.zug)
        .merken(&lage.flaeche);
    if !leer {
        return inhalt.into();
    }
    // Was im Hauptfenster stünde, hat diese Seite nicht.
    stack![
        center(
            column![
                text(tr!(
                    "Der Text steht im eigenen Fenster.",
                    "The text is in its own window."
                ))
                .style(stil::text2),
                button(text(tr!("Zurückholen", "Bring back")))
                    .padding([7, 16])
                    .style(stil::knopf)
                    .on_press(Message::Anordnung(AnordnungNachricht::Heim(Bereich::Text))),
            ]
            .spacing(12)
            .align_x(Alignment::Center)
        ),
        inhalt,
    ]
    .into()
}

// ---------- Ablauf ----------

#[derive(Debug, Clone, PartialEq)]
pub enum AnordnungNachricht {
    /// Am Schieber gezogen.
    Masse(Masse),
    /// Schieber losgelassen.
    Merken,
    /// Menü am Namen auf und zu.
    Menue(Option<Bereich>),
    Stellen {
        bereich: Bereich,
        an: Bereich,
        seite: Seite,
    },
    /// Eigenes Fenster; `punkt`: wo der Griff losgelassen wurde, im Hauptfenster gerechnet.
    Loesen {
        bereich: Bereich,
        punkt: Option<Point>,
        groesse: Option<Size>,
    },
    /// Zurück ins Hauptfenster.
    Heim(Bereich),
    Standard,
    /// Der Griff eines eigenen Fensters wird gezogen; Punkte in diesem Fenster gerechnet.
    ZugAussen {
        bereich: Bereich,
        punkt: Point,
    },
    ZugAussenLos {
        bereich: Bereich,
        start: Point,
        punkt: Point,
    },
    ZugAbbrechen,
    /// In ein eigenes Fenster geklickt, während im Hauptfenster ein Dialog wartet.
    HauptVor,
    /// Lage und Größe der eigenen Fenster speichern.
    FensterMerken,
}

/// Ereignisse der Fenster.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FensterArt {
    Groesse(Size),
    Skalierung(f32),
    Ort(Point),
}

/// Ein offenes eigenes Fenster.
#[derive(Debug, Clone, Copy)]
struct Eigenes {
    bereich: Bereich,
    skalierung: f32,
    ort: Option<Point>,
}

/// Die Fenster der App und was gerade gezogen wird.
#[derive(Debug, Default)]
pub struct Lage {
    haupt: Option<window::Id>,
    haupt_ort: Option<Point>,
    eigene: BTreeMap<window::Id, Eigenes>,
    /// Ein Bereich aus einem eigenen Fenster über dem Hauptfenster, dort gerechnet.
    zug: Option<(Bereich, Point)>,
    menue: Option<Bereich>,
    /// Wo im Hauptfenster die Bereiche stehen (setzt das Widget).
    flaeche: Cell<Rectangle>,
    /// Lage oder Größe eines Fensters ist anders als gespeichert.
    ungemerkt: bool,
}

impl Lage {
    pub fn ungemerkt(&self) -> bool {
        self.ungemerkt
    }

    pub fn menue(&self) -> Option<Bereich> {
        self.menue
    }

    /// Welchen Bereich das Fenster `id` zeigt; `None` beim Hauptfenster.
    pub fn bereich(&self, id: window::Id) -> Option<Bereich> {
        self.eigene.get(&id).map(|e| e.bereich)
    }

    fn fenster_von(&self, b: Bereich) -> Option<(window::Id, Eigenes)> {
        let e = self.eigene.iter().find(|(_, e)| e.bereich == b);
        e.map(|(id, e)| (*id, *e))
    }

    /// Schließen des Menüs mit Esc; `true`, wenn eins offen war.
    pub fn menue_zu(&mut self) -> bool {
        self.menue.take().is_some()
    }
}

/// Punkt `p` eines Fensters mit der Lage `ort` auf dem ganzen Schreibtisch. macOS rechnet dort
/// für alle Bildschirme in denselben Punkten, Windows und Linux in Bildpunkten.
fn global(ort: Point, p: Point, skalierung: f32) -> Point {
    let s = if cfg!(target_os = "macos") {
        1.0
    } else {
        skalierung
    };
    Point::new((ort.x + p.x) * s, (ort.y + p.y) * s)
}

/// Umkehrung von [`global`] für die Ecke eines Fensters.
fn lokal(g: Point, skalierung: f32) -> Point {
    if cfg!(target_os = "macos") || skalierung <= 0.0 {
        g
    } else {
        Point::new(g.x / skalierung, g.y / skalierung)
    }
}

/// Zeigt gerade ein Bildschirm diesen Punkt? Unter Linux sorgt der Schreibtisch selbst dafür,
/// dass ein neues Fenster zu sehen ist.
#[cfg(windows)]
fn auf_bildschirm(p: Point) -> bool {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromPoint};
    let p = POINT {
        x: p.x as i32,
        y: p.y as i32,
    };
    // SAFETY: Der Aufruf bekommt nur Werte.
    unsafe { !MonitorFromPoint(p, MONITOR_DEFAULTTONULL).is_null() }
}

#[cfg(target_os = "macos")]
fn auf_bildschirm(p: Point) -> bool {
    #[repr(C)]
    struct CgPoint {
        x: f64,
        y: f64,
    }
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGGetDisplaysWithPoint(p: CgPoint, max: u32, ids: *mut u32, n: *mut u32) -> i32;
    }
    let (mut id, mut n) = (0u32, 0u32);
    let p = CgPoint {
        x: f64::from(p.x),
        y: f64::from(p.y),
    };
    // SAFETY: Beide Zeiger zeigen auf eigene Variablen; `max` ist 1.
    let ok = unsafe { CGGetDisplaysWithPoint(p, 1, &mut id, &mut n) } == 0;
    !ok || n > 0
}

#[cfg(not(any(windows, target_os = "macos")))]
fn auf_bildschirm(_: Point) -> bool {
    true
}

/// Symbol der Fenster (Windows, Linux); unter macOS kommt es aus der App.
const SYMBOL: &[u8] = include_bytes!("../../../packaging/linux/lesepult.png");

fn fenster_einstellungen(size: Size, min: Size, ort: Option<Point>) -> window::Settings {
    window::Settings {
        size,
        min_size: Some(min),
        position: ort.map_or(window::Position::Default, window::Position::Specific),
        icon: window::icon::from_file_data(SYMBOL, None).ok(),
        // Schließen fragt erst die App (`Message::FensterSchliessen`): sie speichert vorher und
        // wartet auf das Ergebnis.
        exit_on_close_request: false,
        // Gleicher Name wie die `.desktop`-Datei: So findet der Schreibtisch das Symbol.
        #[cfg(target_os = "linux")]
        platform_specific: window::settings::PlatformSpecific {
            application_id: "io.github.joberndo.lesepult".into(),
            ..Default::default()
        },
        ..window::Settings::default()
    }
}

impl App {
    /// Start des Programms: [`App::neu`] mit dem Hauptfenster.
    pub fn starten() -> (App, Task<Message>) {
        let (mut app, task) = App::neu();
        // Schmaler wird es nicht: Band und Fußleiste zeigen dann noch jeden Knopf. So passt auf
        // einem Laptop der Browser daneben (Seiten ohne Foto).
        let (id, auf) = window::open(fenster_einstellungen(
            Size::new(1440.0, 900.0),
            Size::new(640.0, 560.0),
            None,
        ));
        app.lage.haupt = Some(id);
        (app, Task::batch([auf.discard(), task]))
    }

    pub fn titel_von(&self, id: window::Id) -> String {
        match self.lage.bereich(id) {
            Some(b) => format!("{} – {}", name(b), self.titel()),
            None => self.titel(),
        }
    }

    pub fn ansicht_von(&self, id: window::Id) -> Element<'_, Message> {
        match self.lage.eigene.get(&id) {
            Some(e) => self.fenster_ansicht(e.bereich, e.skalierung),
            None => self.view(),
        }
    }

    /// Das eigene Fenster von `b`, wenn es offen ist.
    pub fn fenster_id(&self, b: Bereich) -> Option<window::Id> {
        self.lage.fenster_von(b).map(|(id, _)| id)
    }

    /// Inhalt eines eigenen Fensters.
    pub fn fenster_ansicht(&self, b: Bereich, skalierung: f32) -> Element<'_, Message> {
        let tab = self
            .projekt()
            .filter(|t| t.workspace.mit_seite() && !self.datei_offen);
        let Some(t) = tab else {
            return container(leer(tr!(
                "Hier erscheint die offene Seite.",
                "The open page appears here."
            )))
            .style(stil::grund)
            .into();
        };
        let mut kinder: Vec<Element<'_, Message>> = Bereich::ALLE
            .into_iter()
            .map(|x| {
                if x == b {
                    bereich(t, x, skalierung)
                } else {
                    space().into()
                }
            })
            .collect();
        kinder.push(space().into());
        let offen = self.lage.menue.filter(|x| *x == b);
        kinder.push(offen.map_or_else(|| space().into(), |b| menue(b, true)));
        let inhalt = flaeche(kinder, &t.anordnung, Vec::new(), masse(t))
            .menue(offen)
            .allein(b);
        let mut ebenen = vec![container(inhalt).style(stil::grund).into()];
        // Ein Dialog im Hauptfenster geht vor.
        if self.dialog.is_some() {
            ebenen.push(opaque(
                mouse_area(space().width(Length::Fill).height(Length::Fill))
                    .on_press(Message::Anordnung(AnordnungNachricht::HauptVor)),
            ));
        }
        stack(ebenen).into()
    }

    /// Ist `id` das Hauptfenster? In Tests ist keins gemeldet, dann ist es jedes nicht eigene.
    pub(crate) fn ist_hauptfenster(&self, id: window::Id) -> bool {
        match self.lage.haupt {
            Some(h) => h == id,
            None => !self.lage.eigene.contains_key(&id),
        }
    }

    /// Öffnet und schließt eigene Fenster, bis sie zur Anordnung passen.
    pub(crate) fn fenster_abgleichen(&mut self) -> Task<Message> {
        let projekt = self.tabs.iter().any(|t| matches!(t, Tab::Projekt(_)));
        let soll = match &self.einstellungen.anordnung {
            Some(a) if projekt => a.clone().gueltig(),
            _ if self.lage.eigene.is_empty() => return Task::none(),
            _ => Anordnung::default(),
        };
        let mut tasks = Vec::new();
        let zu: Vec<window::Id> = (self.lage.eigene.iter())
            .filter(|(_, e)| !soll.fenster.contains_key(&e.bereich))
            .map(|(id, _)| *id)
            .collect();
        for id in zu {
            self.lage.eigene.remove(&id);
            tasks.push(window::close(id));
        }
        for (b, l) in &soll.fenster {
            if self.lage.fenster_von(*b).is_some() {
                continue;
            }
            let ort = l.ort.map(|(x, y)| Point::new(x, y));
            // Der Bildschirm von neulich ist nicht da: zurück ins Hauptfenster.
            if ort.is_some_and(|o| !auf_bildschirm(o + GRIFF_IM_FENSTER)) {
                let mut a = soll.clone();
                a.zurueckholen(*b);
                tasks.push(self.anordnung_setzen(a));
                return Task::batch(tasks);
            }
            let (id, auf) = window::open(fenster_einstellungen(
                Size::new(l.breite, l.hoehe),
                FENSTER_MIN,
                ort.map(|o| lokal(o, self.skalierung)),
            ));
            self.lage.eigene.insert(
                id,
                Eigenes {
                    bereich: *b,
                    skalierung: self.skalierung,
                    ort: None,
                },
            );
            tasks.push(auf.discard());
        }
        Task::batch(tasks)
    }

    /// Ein Fenster ist offen: Skalierung und Lage erfragen.
    pub(crate) fn fenster_offen(&mut self, id: window::Id) -> Task<Message> {
        let skalierung =
            window::scale_factor(id).map(move |f| Message::Fenster(id, FensterArt::Skalierung(f)));
        let gewuenscht = (self.lage.bereich(id))
            .and_then(|b| self.einstellungen.anordnung.as_ref()?.fenster.get(&b)?.ort);
        // Auf einem Bildschirm mit anderer Skalierung läge es sonst daneben.
        let hin = match gewuenscht {
            Some((x, y)) => window::scale_factor(id)
                .then(move |f| window::move_to(id, lokal(Point::new(x, y), f))),
            None => Task::none(),
        };
        let ort = window::position(id)
            .and_then(move |p| Task::done(Message::Fenster(id, FensterArt::Ort(p))));
        skalierung.chain(hin).chain(ort)
    }

    pub(crate) fn fenster_ereignis(&mut self, id: window::Id, art: FensterArt) -> Task<Message> {
        if let Some(e) = self.lage.eigene.get_mut(&id) {
            match art {
                FensterArt::Skalierung(f) if f > 0.0 && f.is_finite() => e.skalierung = f,
                FensterArt::Skalierung(_) => return Task::none(),
                FensterArt::Ort(p) => e.ort = Some(p),
                FensterArt::Groesse(_) => {}
            }
            let e = *e;
            let ist = self.einstellungen.anordnung.as_mut();
            if let Some(l) = ist.and_then(|a| a.fenster.get_mut(&e.bereich)) {
                let alt = *l;
                if let FensterArt::Groesse(s) = art
                    && s.width > 0.0
                    && s.height > 0.0
                {
                    (l.breite, l.hoehe) = (s.width, s.height);
                }
                if let Some(o) = e.ort {
                    let g = global(o, Point::ORIGIN, e.skalierung);
                    // Verkleinert liegt es unter Windows weit draußen.
                    if g.x > -30000.0 {
                        l.ort = Some((g.x, g.y));
                    }
                }
                self.lage.ungemerkt |= *l != alt;
            }
            return Task::none();
        }
        // Von einem schon geschlossenen eigenen Fenster.
        if !self.ist_hauptfenster(id) {
            return Task::none();
        }
        match art {
            FensterArt::Groesse(s) => self.update(Message::FensterGroesse(s)),
            FensterArt::Skalierung(f) => self.update(Message::Skalierung(f)),
            FensterArt::Ort(p) => {
                self.lage.haupt_ort = Some(p);
                Task::none()
            }
        }
    }

    /// Das eigene Fenster `id` soll schließen: Der Bereich kommt zurück ins Hauptfenster.
    pub(crate) fn eigenes_schliessen(&mut self, id: window::Id) -> Task<Message> {
        match self.lage.bereich(id) {
            Some(b) => self.anordnung_nachricht(AnordnungNachricht::Heim(b)),
            None => Task::none(),
        }
    }

    pub(crate) fn anordnung(&self) -> Anordnung {
        self.einstellungen
            .anordnung
            .clone()
            .map_or_else(Anordnung::default, Anordnung::gueltig)
    }

    fn anordnung_setzen(&mut self, a: Anordnung) -> Task<Message> {
        self.lage.menue = None;
        for t in &mut self.tabs {
            if let Tab::Projekt(p) = t {
                p.anordnung = a.clone();
            }
        }
        let neu = (a != Anordnung::default()).then_some(a);
        if self.einstellungen.anordnung == neu {
            return Task::none();
        }
        self.einstellungen.anordnung = neu;
        self.lage.ungemerkt = false;
        self.einstellungen_speichern()
    }

    /// Punkt des eigenen Fensters `e` im Hauptfenster.
    fn im_hauptfenster(&self, e: &Eigenes, p: Point) -> Option<Point> {
        let g = global(e.ort?, p, e.skalierung);
        let haupt = global(self.lage.haupt_ort?, Point::ORIGIN, self.skalierung);
        Some(lokal(
            Point::new(g.x - haupt.x, g.y - haupt.y),
            self.skalierung,
        ))
    }

    fn fenster_groesse(&self) -> Size {
        self.fenster.unwrap_or(Size::new(1440.0, 900.0))
    }

    pub(crate) fn anordnung_nachricht(&mut self, n: AnordnungNachricht) -> Task<Message> {
        use AnordnungNachricht as N;
        match n {
            N::Masse(m) => {
                let aktiv = self.projekt().map(|t| t.id);
                for t in &mut self.tabs {
                    if let Tab::Projekt(p) = t {
                        p.rechte_spalte = m.reiter;
                        p.anordnung.hoehen.clone_from(&m.hoehen);
                        if Some(p.id) == aktiv {
                            p.foto_anteil = m.anteil;
                        }
                    }
                }
                Task::none()
            }
            N::Merken => self.masse_merken(),
            N::Menue(b) => {
                self.lage.menue = b;
                Task::none()
            }
            N::Stellen { bereich, an, seite } => {
                let mut a = self.anordnung();
                if a.stellen(bereich, an, seite) {
                    self.anordnung_setzen(a)
                } else {
                    Task::none()
                }
            }
            N::Loesen {
                bereich,
                punkt,
                groesse,
            } => {
                let mut a = self.anordnung();
                let groesse = groesse.unwrap_or(Size::new(640.0, 760.0));
                let ort = punkt.zip(self.lage.haupt_ort).map(|(p, o)| {
                    let g = global(o, p - GRIFF_IM_FENSTER, self.skalierung);
                    (g.x, g.y)
                });
                let lage = Fensterlage {
                    breite: groesse.width.max(FENSTER_MIN.width),
                    hoehe: groesse.height.max(FENSTER_MIN.height),
                    ort,
                };
                if a.auskoppeln(bereich, lage) {
                    return self.anordnung_setzen(a);
                }
                self.lage.menue = None;
                self.melden(EINER_BLEIBT.t(), false, None);
                Task::none()
            }
            N::Heim(b) => {
                let mut a = self.anordnung();
                a.zurueckholen(b);
                self.anordnung_setzen(a)
            }
            N::Standard => self.anordnung_setzen(Anordnung::default()),
            N::ZugAussen { bereich, punkt } => {
                let Some((id, e)) = self.lage.fenster_von(bereich) else {
                    return Task::none();
                };
                // Wayland verrät keine Lage: dann verschiebt der Griff das Fenster.
                if e.ort.is_none() {
                    return window::drag(id);
                }
                let p = self.im_hauptfenster(&e, punkt);
                self.lage.zug = p.map(|p| (bereich, p));
                Task::none()
            }
            N::ZugAussenLos {
                bereich,
                start,
                punkt,
            } => {
                self.lage.zug = None;
                let Some((id, e)) = self.lage.fenster_von(bereich) else {
                    return Task::none();
                };
                let (Some(p), Some(ort)) = (self.im_hauptfenster(&e, punkt), e.ort) else {
                    return Task::none();
                };
                if !Rectangle::with_size(self.fenster_groesse()).contains(p) {
                    return window::move_to(id, ort + (punkt - start));
                }
                let f = self.lage.flaeche.get();
                let ziel = self.projekt().and_then(|t| {
                    let spalten = sichtbare(t, &t.anordnung);
                    let a = aufriss(&spalten, &masse(t), f.size());
                    ziel_bei(&a, bereich, p - Vector::new(f.x, f.y))
                });
                match ziel {
                    Some((an, seite)) => {
                        self.anordnung_nachricht(N::Stellen { bereich, an, seite })
                    }
                    None => Task::none(),
                }
            }
            N::ZugAbbrechen => {
                self.lage.zug = None;
                Task::none()
            }
            N::HauptVor => self.lage.haupt.map_or_else(Task::none, window::gain_focus),
            N::FensterMerken => {
                if !std::mem::take(&mut self.lage.ungemerkt) {
                    return Task::none();
                }
                let a = self.anordnung();
                for t in &mut self.tabs {
                    if let Tab::Projekt(p) = t {
                        p.anordnung.fenster.clone_from(&a.fenster);
                    }
                }
                self.einstellungen_speichern()
            }
        }
    }

    /// Merkt, was die Schieber eingestellt haben: den Anteil je Projekt, das Übrige für alle.
    fn masse_merken(&mut self) -> Task<Message> {
        let Some(t) = self.projekt() else {
            return Task::none();
        };
        let (name, m) = (t.projekt.name.clone(), masse(t));
        let e = &mut self.einstellungen;
        let promille = Some((m.anteil * 1000.0).round() as u16);
        let spalte = Some(m.reiter.round() as u16);
        let mut anders = false;
        // Was nie gezogen wurde, bleibt beim Standard.
        let war = e.ansicht.get(&name).and_then(|a| a.foto_promille);
        if war != promille && (war.is_some() || m.anteil != pruefen::FOTO_ANTEIL) {
            e.ansicht.entry(name).or_default().foto_promille = promille;
            anders = true;
        }
        let breite = self.fenster.map_or(1440.0, |f| f.width);
        if (inspektor::breite_im_fenster(e.rechte_spalte, breite) - m.reiter).abs() >= 0.5 {
            e.rechte_spalte = spalte;
            anders = true;
        }
        let mut a = e.anordnung.clone().unwrap_or_default();
        if a.hoehen != m.hoehen {
            a.hoehen = m.hoehen;
            e.anordnung = Some(a);
            anders = true;
        }
        if anders {
            self.einstellungen_speichern()
        } else {
            Task::none()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Bereich::{Foto, Reiter, Text};
    use super::*;

    const PLATZ: Size = Size::new(1440.0, 800.0);

    fn m() -> Masse {
        Masse {
            anteil: 0.5,
            reiter: 340.0,
            hoehen: BTreeMap::new(),
        }
    }

    fn schieber(a: &Aufriss, s: Schieber) -> Rectangle {
        a.schieber.iter().find(|(x, _)| *x == s).unwrap().1
    }

    #[test]
    fn standard_wie_bisher() {
        let s = [vec![Foto], vec![Text], vec![Reiter]];
        let a = aufriss(&s, &m(), PLATZ);
        let (f, t, r) = (
            a.rechteck(Foto).unwrap(),
            a.rechteck(Text).unwrap(),
            a.rechteck(Reiter).unwrap(),
        );
        assert_eq!((f.x, f.width, t.x, t.width), (12.0, 526.0, 550.0, 526.0));
        assert_eq!((r.x, r.width, r.height), (1088.0, 340.0, 776.0));
        assert_eq!(f.height, 800.0 - 24.0 - fussleiste::HOEHE);
        assert_eq!((a.fuss.x, a.fuss.width), (0.0, 1088.0));
        assert_eq!(a.fuge(&s), 544.0);
        // Die Schieber ändern genau, was neben ihnen steht, und springen nicht.
        for (i, x) in [(0, 538.0), (1, 1076.0)] {
            assert_eq!(schieber(&a, Schieber::Spalten(i)).x, x);
            assert_eq!(geschoben(&a, &s, &m(), Schieber::Spalten(i), x), m());
        }
        let n = geschoben(&a, &s, &m(), Schieber::Spalten(1), 976.0);
        assert_eq!((n.reiter, n.anteil), (440.0, 0.5));
        let n = geschoben(&a, &s, &m(), Schieber::Spalten(0), 12.0);
        assert_eq!((n.reiter, n.anteil), (340.0, FOTO_ANTEIL_MIN));
    }

    #[test]
    fn andere_anordnungen() {
        // Reiter links außen: Die Fußleiste beginnt daneben.
        let s = [vec![Reiter], vec![Text], vec![Foto]];
        let a = aufriss(&s, &m(), PLATZ);
        assert_eq!((a.fuss.x, a.fuss.width), (352.0, 1088.0));
        assert_eq!(a.fuge(&s), 544.0);
        let n = geschoben(&a, &s, &m(), Schieber::Spalten(0), 452.0);
        assert_eq!(n.reiter, 440.0);
        let foto = |m: &Masse| aufriss(&s, m, PLATZ).rechteck(Foto).unwrap();
        let n = geschoben(&a, &s, &m(), Schieber::Spalten(1), 990.0);
        assert!((foto(&n).x - 1002.0).abs() < 1.0);

        // Reiter in der Mitte: Rechts davon gezogen, bleibt die Spalte links stehen.
        let s = [vec![Foto], vec![Reiter], vec![Text]];
        let a = aufriss(&s, &m(), PLATZ);
        let vorher = a.rechteck(Foto).unwrap().width;
        assert_eq!(a.fuss.width, 1440.0);
        let x = schieber(&a, Schieber::Spalten(1)).x;
        let n = geschoben(&a, &s, &m(), Schieber::Spalten(1), x + 60.0);
        assert_eq!(n.reiter, 400.0);
        let nachher = aufriss(&s, &n, PLATZ).rechteck(Foto).unwrap().width;
        assert!((vorher - nachher).abs() < 1.0, "{vorher} {nachher}");

        // Untereinander: Der Schieber teilt die Höhe.
        let s = [vec![Foto], vec![Text, Reiter]];
        let a = aufriss(&s, &m(), PLATZ);
        let t = a.rechteck(Text).unwrap();
        assert_eq!(t.height, a.rechteck(Reiter).unwrap().height);
        let n = geschoben(&a, &s, &m(), Schieber::Hoehe(Text, Reiter), t.y + 200.0);
        let b = aufriss(&s, &n, PLATZ);
        assert!((b.rechteck(Text).unwrap().height - 200.0).abs() < 0.1);
        let n = geschoben(&b, &s, &n, Schieber::Hoehe(Text, Reiter), -50.0);
        let b = aufriss(&s, &n, PLATZ);
        assert!((b.rechteck(Text).unwrap().height - HOEHE_MIN).abs() < 0.1);

        // Winzig: nichts wird negativ.
        let a = aufriss(&s, &m(), Size::new(5.0, 5.0));
        assert!((a.bereiche.iter()).all(|(_, r)| r.width >= 0.0 && r.height >= 0.0));
    }

    #[test]
    fn ziele() {
        let s = [vec![Foto], vec![Text], vec![Reiter]];
        let a = aufriss(&s, &m(), PLATZ);
        let bei = |x, y| ziel_bei(&a, Foto, Point::new(x, y));
        assert_eq!(bei(600.0, 100.0), Some((Text, Seite::Links)));
        assert_eq!(bei(1000.0, 100.0), Some((Text, Seite::Rechts)));
        assert_eq!(bei(1000.0, 650.0), Some((Text, Seite::Unten)));
        assert_eq!(bei(100.0, 100.0), None, "über sich selbst");
        assert_eq!(bei(600.0, 795.0), None, "Fußleiste");
    }
}
