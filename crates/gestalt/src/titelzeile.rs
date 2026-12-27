//! Titelzeile beider Apps: Maße und der Plan, was bei welcher Breite zu sehen ist.
//!
//! **Nichts Wichtiges fällt aus dem Fenster:** Der aktive Tab mit seinem ✕ und das Suchfeld
//! in brauchbarer Breite sind immer zu sehen. Dafür wird die Zeile aus gemessenen Breiten
//! geplant ([`plan`]): Zuerst wird der Status zum Symbol, dann stehen statt aller Tabs der
//! aktive und eine Auswahl da, dann „n zu prüfen“ nur mit der Zahl, dann rücken die Menüs
//! zusammen, dann fehlt „Neue Fassung“, zuletzt wird der Name des Tabs kürzer.

use iced::Element;
use iced::widget::{button, text};

use crate::mass::wortbreite;
use crate::stil;

/// Höhe der Titelzeile (ohne die Linie darunter).
pub const HOEHE: f32 = 48.0;
/// Rand links und rechts.
pub const RAND: f32 = 12.0;
/// Halbfette Schrift ist etwas breiter als die gemessene normale.
pub const HALBFETT: f32 = 1.07;
/// Schmalste brauchbare Breite des Suchfelds.
pub const SUCHE_MIN: f32 = 120.0;
/// Größte Breite des Suchfelds.
pub const SUCHFELD_BREITE: f32 = 232.0;
/// Auswahl aller Tabs.
const AUSWAHL_BREITE: f32 = 24.0;
/// Breite ihrer Liste.
pub const TABS_MENUE: f32 = 260.0;

/// Abstand der Teile rechts (enger, wenn die Menüs zusammenrücken).
pub fn abstand(eng: bool) -> f32 {
    if eng { 6.0 } else { 10.0 }
}

/// Gemessene Breiten der Teile.
#[derive(Debug, Clone, Copy, Default)]
pub struct Masse {
    /// Logo, Menüs, Rückgängig: gewöhnlich und zusammengerückt.
    pub links: f32,
    pub links_eng: f32,
    /// Alle Tabs; der aktive allein und sein Rahmen ohne den Namen.
    pub tabs: f32,
    pub tab: f32,
    pub tab_rahmen: f32,
    /// Gibt es rechts etwas (Projekt offen, keine Datei-Ansicht)?
    pub rechts: bool,
    pub status: f32,
    pub status_kurz: f32,
    pub marke: f32,
    pub marke_kurz: f32,
    /// „Neue Fassung“; kurz als Symbol, sobald auch der Status es ist.
    pub neu: f32,
    pub neu_kurz: f32,
}

/// Wie die Titelzeile bei einer Breite aussieht.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plan {
    pub status_kurz: bool,
    pub nur_aktiver: bool,
    pub marke_kurz: bool,
    pub links_eng: bool,
    /// Platz für „Neue Fassung“?
    pub neu: bool,
    /// Breite des aktiven Tabs (kleiner als sein Maß: der Name wird gekürzt).
    pub tab: f32,
    pub suche: f32,
}

/// Die erste Stufe, in der alles Platz hat (siehe oben im Modul).
pub fn plan(breite: f32, m: &Masse) -> Plan {
    let rest = |stufe: usize| {
        let luecke = abstand(stufe >= 4);
        let teil = |b: f32| if b > 0.0 { b + luecke } else { 0.0 };
        let links = if stufe >= 4 { m.links_eng } else { m.links };
        let tabs = if stufe >= 2 {
            m.tab + AUSWAHL_BREITE
        } else {
            m.tabs
        };
        let status = if stufe >= 1 { m.status_kurz } else { m.status };
        let marke = if stufe >= 3 { m.marke_kurz } else { m.marke };
        let neu = if stufe >= 1 { m.neu_kurz } else { m.neu };
        breite - 2.0 * RAND - links - tabs - teil(status) - teil(marke) - teil(neu) - luecke
    };
    // In den ersten Stufen soll das Suchfeld bequem sein, später genügt das Nötige.
    let noetig = |stufe: usize| match (m.rechts, stufe) {
        (false, _) => 0.0,
        (true, 0) => 170.0,
        (true, 1 | 2) => 140.0,
        _ => SUCHE_MIN,
    };
    let stufe = (0..5).find(|&s| rest(s) >= noetig(s)).unwrap_or(5);
    // „Neue Fassung“ ist hier das Unwichtigste.
    if stufe == 5 && m.neu > 0.0 {
        return plan(
            breite,
            &Masse {
                neu: 0.0,
                neu_kurz: 0.0,
                ..*m
            },
        );
    }
    let platz = rest(stufe.min(4));
    let zu_wenig = (noetig(4) - platz).max(0.0);
    Plan {
        status_kurz: stufe >= 1,
        nur_aktiver: stufe >= 2,
        marke_kurz: stufe >= 3,
        links_eng: stufe >= 4,
        neu: m.neu > 0.0,
        tab: (m.tab - zu_wenig).max(m.tab_rahmen),
        suche: platz.clamp(SUCHE_MIN, SUCHFELD_BREITE),
    }
}

// ---------- Maße ----------

/// Platz für `s` in einer Zeile, aufgerundet.
pub fn wort(s: &str, groesse: f32) -> f32 {
    wortbreite(s, groesse).ceil() + 1.0
}

/// Innenabstand eines Menüknopfs, gewöhnlich oder eng.
pub fn menue_rand(eng: bool) -> f32 {
    if eng { 5.0 } else { 10.0 }
}
/// Breite des Logos samt Rand.
pub fn logo_breite(eng: bool) -> f32 {
    if eng { 28.0 } else { 36.0 }
}
/// Rückgängig und Wiederholen samt Abständen.
pub fn verlauf_breite(eng: bool) -> f32 {
    if eng {
        2.0 * 24.0 + 10.0
    } else {
        17.0 + 2.0 * 32.0 + 20.0
    }
}

/// Knopf eines Menüs in der Titelzeile.
pub fn menue_knopf<'a, M: Clone + 'a>(
    name: &'a str,
    offen: bool,
    eng: bool,
    nachricht: M,
) -> Element<'a, M> {
    button(
        text(name)
            .size(15)
            .font(stil::SANS)
            .wrapping(text::Wrapping::None),
    )
    .padding([5.0, menue_rand(eng)])
    .style(if offen {
        stil::flach_aktiv
    } else {
        stil::flach
    })
    .on_press(nachricht)
    .into()
}
