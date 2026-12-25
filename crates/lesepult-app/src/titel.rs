//! Titelzeile (Task 25o): Logo, Menüs, Rückgängig/Wiederholen, Tabs; rechts der Status des
//! Speicherns, „n zu prüfen“ und das Feld „Suchen und nachschlagen“.
//!
//! **Nichts Wichtiges fällt aus dem Fenster:** Der aktive Tab mit seinem ✕, das Suchfeld in
//! brauchbarer Breite und ein Speicherfehler mit „jetzt versuchen“ sind immer ganz zu sehen
//! (ab der Mindestbreite des Fensters, auch mit den Menüs im Fenster). Dafür wird die Zeile
//! aus gemessenen Breiten geplant ([`plan`]): Zuerst wird der Status zum Symbol (Text im
//! Tooltip), dann stehen statt aller Tabs der aktive und eine Auswahl da, dann „n zu prüfen“
//! nur mit der Zahl, dann rücken die Menüs zusammen, dann fehlt „Neue Fassung“, zuletzt wird
//! der Name des Tabs kürzer.

use iced::alignment::Vertical;
use iced::widget::{
    Column, Id, Row, button, column, container, mouse_area, opaque, responsive, row, space, text,
};
use iced::{Alignment, Color, Element, Length, Padding};

use crate::aktualisierung::AktualisierungNachricht;
use crate::app::{App, Menue, Message, Tab, Workspace};
use crate::band::wortbreite;
use crate::projekt::ProjektTab;
use crate::speicherdienst::SpeicherStatus;
use crate::suche::SUCHFELD_BREITE;
use crate::{hilfe, menueleiste};
use gestalt::{hinweis, linie, pfad, stil, symbol, tab_knopf_warnung, trenner};

/// Logo des Lesepults (Pult, Strich `GRUEN`).
const LOGO: &[u8] = include_bytes!("../../gestalt/assets/lesepult-logo.svg");

/// Höhe der Titelzeile (Entwurf „Start“).
pub(crate) const HOEHE: f32 = 48.0;

/// Der aktive Tab samt ✕.
pub const TAB_AKTIV: Id = Id::new("titel-tab-aktiv");
/// „▾“: alle Tabs (nur, wenn nicht alle Platz haben).
pub const TAB_AUSWAHL: Id = Id::new("titel-tabs");
/// Status des Speicherns.
pub const STATUS: Id = Id::new("titel-status");
/// „jetzt versuchen“ nach einem Speicherfehler.
pub const JETZT: Id = Id::new("titel-jetzt-versuchen");
/// „n zu prüfen“.
pub const ZU_PRUEFEN: Id = Id::new("titel-zu-pruefen");

/// „Neue Fassung“.
pub const NEUE_FASSUNG: Id = Id::new("titel-neue-fassung");

/// Rand links und rechts.
const RAND: f32 = 12.0;
/// Abstand der Teile rechts
/// (enger, wenn die Menüs zusammenrücken).
fn abstand(eng: bool) -> f32 {
    if eng { 6.0 } else { 10.0 }
}
/// Längster Text des Status; der ganze steht im Tooltip.
const STATUS_MAX: f32 = 260.0;
/// Status als Symbol.
const STATUS_KURZ: f32 = 24.0;
/// Halbfette Schrift ist etwas breiter als die gemessene normale.
const HALBFETT: f32 = 1.07;
/// Schmalste brauchbare Breite des Suchfelds.
pub const SUCHE_MIN: f32 = 120.0;
/// Auswahl aller Tabs.
const AUSWAHL_BREITE: f32 = 24.0;
/// Breite ihrer Liste.
const TABS_MENUE: f32 = 260.0;

const NEU_WORT: &str = "Neue Fassung";
const JETZT_WORT: &str = "jetzt versuchen";
const JETZT_TIPP: &str = "Gleich noch einmal speichern; sonst versucht es die App nach 5 s selbst";
const KONFLIKT_TIPP: &str = "Die Seite wurde anderswo geändert; gespeichert wird erst nach einer Entscheidung – Klick: Konfliktdialog";

// ---------- Plan ----------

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

/// Die erste Stufe, in der alles Platz hat (siehe Moduldoku).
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

fn wort(s: &str, groesse: f32) -> f32 {
    wortbreite(s, groesse).ceil() + 1.0
}

/// Die Menüs im Fenster: Name, Nachricht, offen. Unter macOS stehen Bearbeiten, Ansicht und
/// Hilfe in der Systemleiste.
fn menues(app: &App) -> Vec<(&'static str, Message, bool)> {
    let mut aus = vec![("Datei", Message::DateiAnsicht, app.datei_ansicht_sichtbar())];
    if !menueleiste::aktiv() {
        for (name, m) in [
            ("Bearbeiten", Menue::Bearbeiten),
            ("Ansicht", Menue::Ansicht),
            ("Hilfe", Menue::Hilfe),
        ] {
            aus.push((name, Message::MenueUmschalten(m), app.menue == Some(m)));
        }
    }
    aus
}

/// Innenabstand eines Menüknopfs und Breite des Logos samt Rand, gewöhnlich oder eng.
fn menue_rand(eng: bool) -> f32 {
    if eng { 5.0 } else { 10.0 }
}
fn logo_breite(eng: bool) -> f32 {
    if eng { 28.0 } else { 36.0 }
}
/// Rückgängig und Wiederholen samt Abständen.
fn verlauf_breite(eng: bool) -> f32 {
    if eng {
        2.0 * 24.0 + 10.0
    } else {
        17.0 + 2.0 * 32.0 + 20.0
    }
}

fn links_breite(app: &App, eng: bool) -> f32 {
    logo_breite(eng)
        + menues(app)
            .iter()
            .map(|(n, ..)| wort(n, 15.0) + 2.0 * menue_rand(eng) + 2.0)
            .sum::<f32>()
        + verlauf_breite(eng)
}

/// Breite eines Tabs und die seines Rahmens (Ränder, ✕, Warnzeichen). `allein`: Steht nur der
/// aktive da, fehlt sein Warnzeichen – der Status daneben sagt dasselbe.
fn tab_breite(t: &Tab, allein: bool) -> (f32, f32) {
    let (rahmen, name) = match t {
        Tab::Start => (26.0, "Start"),
        Tab::Projekt(p) => (
            26.0 + 24.0 + if p.warnung() && !allein { 21.0 } else { 0.0 },
            p.anzeigename(),
        ),
    };
    (rahmen + wort(name, 14.0), rahmen)
}

fn status_text(p: &ProjektTab) -> Option<(&SpeicherStatus, String)> {
    let o = p.offen.as_ref()?;
    Some((&o.speicher, o.speicher.text()?))
}

fn jetzt_breite() -> f32 {
    wort(JETZT_WORT, 13.0) + 20.0
}

/// Der Status mit Text und als Symbol. Ohne Status bleibt sein gewöhnlicher Platz frei, damit
/// das Suchfeld nicht bei jedem Speichern springt.
fn status_breiten(p: &ProjektTab) -> (f32, f32) {
    if p.offen.is_none() {
        return (0.0, 0.0);
    }
    let platz = wort("Gespeichert 00:00", 13.0);
    match status_text(p) {
        None => (platz, STATUS_KURZ),
        Some((s, t)) => {
            let text = wort(&t, 13.0).min(STATUS_MAX);
            match s {
                SpeicherStatus::Fehler { .. } => (
                    text + 8.0 + jetzt_breite(),
                    STATUS_KURZ + 6.0 + jetzt_breite(),
                ),
                SpeicherStatus::Konflikt => (text + 20.0, text + 20.0),
                _ => (text.max(platz), STATUS_KURZ),
            }
        }
    }
}

fn marke_breite(n: u32, kurz: bool) -> f32 {
    let text = if kurz {
        n.to_string()
    } else {
        format!("{n} zu prüfen")
    };
    20.0 + 16.0 + 6.0 + (wort(&text, 14.0) * HALBFETT).ceil()
}

/// Die gemessenen Breiten für den Zustand der App.
pub fn masse(app: &App) -> Masse {
    let breiten: Vec<(f32, f32)> = app.tabs.iter().map(|t| tab_breite(t, false)).collect();
    let (tab, tab_rahmen) = app
        .tabs
        .get(app.aktiv)
        .map(|t| tab_breite(t, true))
        .unwrap_or_default();
    let mut m = Masse {
        links: links_breite(app, false),
        links_eng: links_breite(app, true),
        tabs: breiten.iter().map(|b| b.0 + 2.0).sum(),
        tab,
        tab_rahmen,
        ..Masse::default()
    };
    if crate::aktualisierung::angebot(app).is_some() {
        m.neu = 20.0 + 16.0 + 6.0 + wort(NEU_WORT, 14.0);
        m.neu_kurz = 20.0 + 16.0;
    }
    if let Some(p) = app.projekt().filter(|_| !app.datei_offen) {
        m.rechts = true;
        (m.status, m.status_kurz) = status_breiten(p);
        let n = crate::inspektor::zu_pruefen(p);
        if n > 0 {
            m.marke = marke_breite(n, false);
            m.marke_kurz = marke_breite(n, true);
        }
    }
    m
}

// ---------- Ansicht ----------

fn links_ansicht(app: &App, eng: bool) -> Element<'_, Message> {
    let mut knoepfe = Row::new().spacing(2).align_y(Alignment::Center);
    for (name, m, an) in menues(app) {
        knoepfe = knoepfe.push(
            button(
                text(name)
                    .size(15)
                    .font(stil::SANS)
                    .wrapping(text::Wrapping::None),
            )
            .padding([5.0, menue_rand(eng)])
            .style(if an { stil::flach_aktiv } else { stil::flach })
            .on_press(m),
        );
    }
    let verlauf = |p: &'static str, nachricht: Option<Message>, tipp: String| {
        let farbe = if nachricht.is_some() {
            stil::TEXT2
        } else {
            stil::RAND
        };
        hinweis(
            button(symbol(p, 18.0, farbe))
                .padding([5, if eng { 3 } else { 7 }])
                .style(stil::flach)
                .on_press_maybe(nachricht),
            tipp,
        )
    };
    let projekt = app.projekt();
    let zurueck = projekt.and_then(|p| p.rueckgaengig_text());
    let vor = projekt.and_then(|p| p.wiederholen_text());
    let mut r = row![
        container(gestalt::logo(LOGO)).padding(Padding::ZERO.left(2).right(if eng {
            4.0
        } else {
            12.0
        })),
        knoepfe,
    ]
    .align_y(Alignment::Center);
    r = if eng {
        r.push(space().width(4))
    } else {
        r.push(container(trenner(22.0)).padding([0, 8]))
    };
    r.push(verlauf(
        pfad::RUECKGAENGIG,
        zurueck.map(|_| Message::Rueckgaengig),
        verlauf_tipp("Rückgängig", zurueck, hilfe::taste(hilfe::RUECKGAENGIG)),
    ))
    .push(verlauf(
        pfad::WIEDERHOLEN,
        vor.map(|_| Message::Wiederholen),
        verlauf_tipp("Wiederholen", vor, hilfe::taste_nr(hilfe::WIEDERHOLEN, 0)),
    ))
    .into()
}

/// Tooltip der Verlaufsknöpfe: „Rückgängig: Spaltenanfang (Cmd+Z)“, ohne Schritt nur
/// „Rückgängig (Cmd+Z)“.
pub fn verlauf_tipp(was: &str, schritt: Option<&str>, kuerzel: &str) -> String {
    match schritt {
        Some(s) => format!("{was}: {s} ({kuerzel})"),
        None => format!("{was} ({kuerzel})"),
    }
}

/// Ein Tab; `breite` kürzt seinen Namen (der ganze steht dann im Tooltip).
fn tab_ansicht<'a>(app: &'a App, i: usize, breite: Option<f32>) -> Element<'a, Message> {
    let aktiv = i == app.aktiv;
    let t = &app.tabs[i];
    let (name, zu, warnung) = match t {
        Tab::Start => ("Start", None, false),
        Tab::Projekt(p) => (
            p.anzeigename(),
            Some(Message::TabSchliessen(i)),
            p.warnung() && breite.is_none(),
        ),
    };
    let (ganz, rahmen) = tab_breite(t, breite.is_some());
    let gekuerzt = breite.is_some_and(|b| b + 0.5 < ganz);
    let gezeigt = if gekuerzt {
        crate::band::kuerzen(name, 14.0, breite.unwrap_or(ganz) - rahmen)
    } else {
        name.to_owned()
    };
    let knopf = tab_knopf_warnung(gezeigt, aktiv, Message::TabWaehlen(i), zu, warnung);
    let knopf = if gekuerzt {
        hinweis(knopf, name)
    } else {
        knopf
    };
    if aktiv {
        container(knopf).id(TAB_AKTIV).into()
    } else {
        knopf
    }
}

fn tabs_ansicht<'a>(app: &'a App, plan: &Plan) -> Element<'a, Message> {
    let mut tabs = Row::new().spacing(2).align_y(Alignment::End);
    if plan.nur_aktiver {
        tabs = tabs.push(tab_ansicht(app, app.aktiv, Some(plan.tab)));
        if app.tabs.len() > 1 {
            tabs = tabs.push(
                container(hinweis(
                    button(symbol(pfad::UNTEN, 12.0, stil::TEXT2))
                        .padding([10, 5])
                        .style(stil::flach)
                        .on_press(Message::MenueUmschalten(Menue::Tabs)),
                    "Alle offenen Projekte",
                ))
                .id(TAB_AUSWAHL),
            );
        }
    } else {
        for i in 0..app.tabs.len() {
            tabs = tabs.push(tab_ansicht(app, i, None));
        }
    }
    container(tabs)
        .height(Length::Fill)
        .width(Length::Fill)
        .align_y(Vertical::Bottom)
        .clip(true)
        .into()
}

fn status_ansicht<'a>(p: &'a ProjektTab, kurz: bool) -> Option<Element<'a, Message>> {
    let (status, ganz) = status_text(p)?;
    let farbe = if status.warnung() {
        stil::ROT
    } else {
        stil::TEXT2
    };
    let schrift = |t: String, farbe: Color| {
        text(t)
            .size(13)
            .font(stil::SANS)
            .color(farbe)
            .wrapping(text::Wrapping::None)
    };
    let anzeige: Element<'a, Message> = if let SpeicherStatus::Konflikt = status {
        hinweis(
            button(schrift(ganz, farbe))
                .padding([4, 10])
                .style(stil::flach)
                .on_press(Message::KonfliktZeigen(p.id)),
            KONFLIKT_TIPP,
        )
    } else if kurz {
        let sym = match status {
            SpeicherStatus::Gespeichert(_) => pfad::HAKEN,
            s if s.warnung() => pfad::WARN,
            _ => pfad::STIFT,
        };
        hinweis(
            container(symbol(sym, 16.0, farbe)).center_x(STATUS_KURZ),
            ganz,
        )
    } else {
        let gezeigt = crate::band::kuerzen(&ganz, 13.0, STATUS_MAX);
        if gezeigt == ganz {
            schrift(gezeigt, farbe).into()
        } else {
            hinweis(schrift(gezeigt, farbe), ganz)
        }
    };
    let anzeige: Element<'a, Message> = container(anzeige).id(STATUS).into();
    Some(if let SpeicherStatus::Fehler { .. } = status {
        let jetzt = hinweis(
            button(schrift(JETZT_WORT.to_owned(), stil::TINTE))
                .padding([4, 10])
                .style(stil::knopf)
                .on_press(Message::JetztSpeichern),
            JETZT_TIPP,
        );
        row![anzeige, container(jetzt).id(JETZT)]
            .spacing(6)
            .align_y(Alignment::Center)
            .into()
    } else {
        anzeige
    })
}

/// Das Zeichen „n zu prüfen“; mit offener Seite springt ein Klick zur nächsten Stelle.
fn zu_pruefen_marke<'a>(offen: u32, seite_offen: bool, kurz: bool) -> Element<'a, Message> {
    let marke = container(
        row![
            symbol(pfad::WARN, 16.0, stil::BERNSTEIN),
            text(if kurz {
                offen.to_string()
            } else {
                format!("{offen} zu prüfen")
            })
            .size(14)
            .font(stil::SANS_HALBFETT)
            .wrapping(text::Wrapping::None),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .padding([5, 10])
    .style(stil::pruefen_marke);
    let marke: Element<'a, Message> = if seite_offen {
        mouse_area(marke)
            .on_press(Message::Inspektor(
                crate::inspektor::InspektorNachricht::ZuPruefenKlick,
            ))
            .interaction(iced::mouse::Interaction::Pointer)
            .into()
    } else {
        marke.into()
    };
    let tipp = format!(
        "{offen} zu prüfen: offene unsichere Stellen auf ungeprüften Seiten{}",
        if seite_offen {
            " – Klick: nächste Stelle, nach der letzten die nächste Seite"
        } else {
            ""
        }
    );
    container(hinweis(marke, tipp)).id(ZU_PRUEFEN).into()
}

/// Der Knopf „Neue Fassung“ ([`crate::aktualisierung`]).
fn neue_fassung_knopf<'a>(version: &str, kurz: bool) -> Element<'a, Message> {
    let mut inhalt = row![symbol(pfad::LADEN, 16.0, stil::BLAU)]
        .spacing(6)
        .align_y(Alignment::Center);
    if !kurz {
        inhalt = inhalt.push(text(NEU_WORT).size(14).wrapping(text::Wrapping::None));
    }
    let knopf = button(inhalt)
        .padding([5, 10])
        .style(stil::knopf)
        .on_press(Message::Aktualisierung(AktualisierungNachricht::Zeigen));
    container(hinweis(knopf, format!("Lesepult {version} ist da")))
        .id(NEUE_FASSUNG)
        .into()
}

/// Die Titelzeile.
pub fn ansicht(app: &App) -> Element<'_, Message> {
    let leiste = responsive(move |platz| {
        let plan = plan(platz.width, &masse(app));
        let mut leiste = row![
            links_ansicht(app, plan.links_eng),
            space().width(if plan.links_eng { 6 } else { 16 }),
            tabs_ansicht(app, &plan),
        ]
        .align_y(Alignment::Center)
        .padding([0.0, RAND])
        .height(HOEHE);
        if let Some(f) = crate::aktualisierung::angebot(app).filter(|_| plan.neu) {
            leiste = leiste
                .push(space().width(abstand(plan.links_eng)))
                .push(neue_fassung_knopf(&f.version, plan.status_kurz));
        }
        if let Some(p) = app.projekt().filter(|_| !app.datei_offen) {
            let mut r = Row::new()
                .spacing(abstand(plan.links_eng))
                .align_y(Alignment::Center);
            if let Some(status) = status_ansicht(p, plan.status_kurz) {
                r = r.push(status);
            }
            // Task 27: die offene Seite zählt, wie sie gerade ist.
            let offen = crate::inspektor::zu_pruefen(p);
            if offen > 0 {
                let seite_offen = p.workspace != Workspace::Seiten && p.offen.is_some();
                r = r.push(zu_pruefen_marke(offen, seite_offen, plan.marke_kurz));
            }
            leiste = leiste
                .push(space().width(abstand(plan.links_eng)))
                .push(r.push(crate::suche::suchfeld(p, plan.suche)));
        }
        leiste.into()
    });
    column![
        container(leiste)
            .style(stil::leiste)
            .width(Length::Fill)
            .height(HOEHE),
        linie()
    ]
    .into()
}

/// Waagerechte Lage des Menüs `menue` unter seinem Knopf bei der Fensterbreite `breite`.
pub fn menue_x(app: &App, menue: Menue, breite: f32) -> f32 {
    let eng = plan(breite, &masse(app)).links_eng;
    let mut x = RAND + logo_breite(eng);
    for (name, m, _) in menues(app) {
        if matches!(m, Message::MenueUmschalten(k) if k == menue) {
            break;
        }
        x += wort(name, 15.0) + 2.0 * menue_rand(eng) + 2.0;
    }
    x
}

/// Die Auswahl aller offenen Projekte unter dem aktiven Tab.
pub fn tabs_menue(app: &App) -> Element<'_, Message> {
    responsive(move |platz| {
        let p = plan(platz.width, &masse(app));
        let links = RAND + links_breite(app, p.links_eng);
        let liste = Column::with_children(app.tabs.iter().enumerate().map(|(i, t)| {
            let name = match t {
                Tab::Start => "Start",
                Tab::Projekt(p) => p.anzeigename(),
            };
            button(text(name).size(14))
                .padding([7, 12])
                .width(Length::Fill)
                .style(if i == app.aktiv {
                    stil::flach_aktiv
                } else {
                    stil::flach
                })
                .on_press(Message::TabWaehlen(i))
                .into()
        }))
        .spacing(2);
        let karte = container(liste)
            .style(stil::menue)
            .padding(6)
            .width(TABS_MENUE);
        container(opaque(karte))
            .padding(
                Padding::ZERO
                    .top(HOEHE)
                    .left(links.min(platz.width - TABS_MENUE - 8.0).max(0.0)),
            )
            .into()
    })
    .into()
}
