//! Fußleiste unter Foto und rechter Seite (Task 25o, Entwurf „Variante A“): links der Zoom,
//! genau unter der Fuge zwischen Foto und Abschrift das Blättern, rechts die Auswahl
//! „Ansicht: …“ und der Stand der Seite.
//!
//! * **Nichts verschiebt sich:** Das Blättern hat eine feste Breite (nach der Zahl der Seiten,
//!   nicht nach der gerade offenen) und seine Mitte folgt nur dem Trenner
//!   ([`crate::pruefen::fuge_x`]); auch Zoomstufe und Stand sind fest breit.
//! * Wird es eng (schmales Fenster, Trenner weit außen), werden links und rechts erst die
//!   Wörter kürzer, dann bleibt je ein Knopf, der alles aufklappt ([`links_stufe`],
//!   [`rechts_stufe`]).
//! * Die Fußleiste ist die obere Schicht über Foto und Spiegelseite: Ein Klick auf ihr nimmt
//!   der Spiegelseite weder Fokus noch Auswahl.

use gestalt::{halbfett, hinweis, klein, linie, pfad, stil, symbol, symbole, t};
use iced::widget::{
    Column, Id, Row, button, column, container, opaque, responsive, row, space, stack, text,
};
use iced::{Alignment, Element, Length, Padding};
use lesepult_kern::seite::SeitenStand;

use crate::abschreiben::spiegel_aktiv;
use crate::abschrift;
use crate::app::{Menue, Message, Workspace};
use crate::band::wortbreite;
use crate::felder_werkzeug::FeldNachricht;
use crate::hilfe;
use crate::inspektor::InspektorNachricht;
use crate::projekt::ProjektTab;
use crate::pruefen::{LUPE_SCHRITT, OffeneSeite};
use crate::spiegelseite::SpiegelNachricht;

/// Höhe der Fußleiste samt Linie.
pub const HOEHE: f32 = 54.0;

pub const FUSS: Id = Id::new("fussleiste");
/// Zoom links (alle Knöpfe zusammen).
pub const ZOOM: Id = Id::new("fuss-zoom");
/// „‹ Seite n / m ›“.
pub const BLAETTERN: Id = Id::new("fuss-blaettern");
pub const ZURUECK: Id = Id::new("fuss-zurueck");
pub const WEITER: Id = Id::new("fuss-weiter");
/// Ansicht und Stand zusammen.
pub const RECHTS: Id = Id::new("fuss-rechts");
/// Knopf „Ansicht: … ▾“.
pub const ANSICHT: Id = Id::new("fuss-ansicht");
/// Stand der Seite.
pub const STAND: Id = Id::new("fuss-stand");

/// Rand links und rechts, Abstand der Knöpfe, Höhe der Knöpfe.
const RAND: f32 = 12.0;
const ABSTAND: f32 = 6.0;
const KNOPF: f32 = 28.0;
/// „Foto“ nur in „Eintragen“: aus- und einblenden.
pub const FOTO: Id = Id::new("fuss-foto");
/// Runde Knöpfe zum Blättern.
const RUND: f32 = 36.0;
const LUPE_BREITE: f32 = 32.0;
const PROZENT_BREITE: f32 = 54.0;
/// Breiten der aufgeklappten Auswahlen.
const ANSICHT_MENUE: f32 = 290.0;
const ZOOM_MENUE: f32 = 190.0;

fn wort(s: &str, groesse: f32) -> f32 {
    wortbreite(s, groesse).ceil() + 2.0
}

// ---------- Breiten ----------

/// Wie viel links bzw. rechts zu sehen ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FussStufe {
    /// Mit Wörtern.
    Voll,
    /// Kürzer (Symbole, „Ansicht ▾“).
    Kurz,
    /// Rechts: „Ansicht“ nur als Symbol, der Stand noch mit Wort (links wie `Kurz`).
    Eng,
    /// Ein Knopf klappt alles auf bzw. nur Symbole.
    Knapp,
}

const STUFEN: [FussStufe; 4] = [
    FussStufe::Voll,
    FussStufe::Kurz,
    FussStufe::Eng,
    FussStufe::Knapp,
];

/// Lässt sich das Foto hier ausblenden? Eine Seite ohne Foto hat keins.
fn mit_foto_knopf(tab: &ProjektTab, o: &OffeneSeite) -> bool {
    tab.workspace == Workspace::Eintragen && !o.ohne_foto()
}

fn foto_wort() -> &'static str {
    tr!("Foto", "Photo")
}

fn foto_tipp(an: bool) -> &'static str {
    if an {
        tr!("Foto ausblenden", "Hide the photo")
    } else {
        tr!(
            "Foto neben dem Text zeigen",
            "Show the photo next to the text"
        )
    }
}

fn links_breite_mit_foto(s: FussStufe) -> f32 {
    let foto = match s {
        FussStufe::Voll => wort(foto_wort(), 13.0) + 2.0 * 9.0 + ABSTAND,
        FussStufe::Kurz | FussStufe::Eng => LUPE_BREITE + ABSTAND,
        FussStufe::Knapp => 0.0,
    };
    links_breite(s) + foto
}

fn links_breite(s: FussStufe) -> f32 {
    let lupen = 2.0 * LUPE_BREITE + PROZENT_BREITE + 4.0 * ABSTAND;
    match s {
        FussStufe::Voll => {
            lupen
                + wort(tr!("Anpassen", "Fit"), 13.0)
                + wort(tr!("Kontrast", "Contrast"), 13.0)
                + 4.0 * 9.0
        }
        FussStufe::Kurz | FussStufe::Eng => lupen + 2.0 * LUPE_BREITE,
        FussStufe::Knapp => PROZENT_BREITE + 12.0,
    }
}

/// Text des Knopfs „Ansicht: Spiegelseite · gekoppelt“.
fn ansicht_text(tab: &ProjektTab, s: FussStufe) -> Option<String> {
    match s {
        FussStufe::Voll => Some(trf!(
            "Ansicht: {}{}",
            "View: {}{}",
            if spiegel_aktiv(tab) {
                tr!("Spiegelseite", "Facing page")
            } else {
                tr!("Liste", "List")
            },
            if tab.gekoppelt && !tab.offen.as_ref().is_some_and(OffeneSeite::ohne_foto) {
                tr!(" · gekoppelt", " · linked")
            } else {
                ""
            }
        )),
        FussStufe::Kurz => Some(tr!("Ansicht", "View").into()),
        FussStufe::Eng | FussStufe::Knapp => None,
    }
}

/// Breite des Knopfs „Ansicht“ (für den längsten Text, damit er nicht springt).
fn ansicht_breite(s: FussStufe) -> f32 {
    let text = match s {
        FussStufe::Voll => {
            wort(
                tr!(
                    "Ansicht: Spiegelseite · gekoppelt",
                    "View: facing page · linked"
                ),
                13.5,
            ) + 6.0
                + 7.0
        }
        FussStufe::Kurz => wort(tr!("Ansicht", "View"), 13.5) + 4.0 + 7.0,
        FussStufe::Eng | FussStufe::Knapp => 4.0,
    };
    20.0 + 16.0 + 12.0 + text
}

fn stand_breite(s: FussStufe) -> f32 {
    match s {
        FussStufe::Knapp => KNOPF,
        _ => {
            [
                SeitenStand::Offen,
                SeitenStand::Bearbeitung,
                SeitenStand::Geprueft,
            ]
            .into_iter()
            .map(|s| wort(s.name(), 13.0) * 1.06)
            .fold(0.0, f32::max)
                + 24.0
        }
    }
}

fn rechts_breite(s: FussStufe) -> f32 {
    ansicht_breite(s) + ABSTAND + stand_breite(s)
}

fn passend(platz: f32, breite: fn(FussStufe) -> f32) -> FussStufe {
    STUFEN
        .into_iter()
        .find(|s| breite(*s) <= platz)
        .unwrap_or(FussStufe::Knapp)
}

/// Stufe links bei `platz` Punkten.
pub fn links_stufe(platz: f32) -> FussStufe {
    passend(platz, links_breite)
}

/// Stufe rechts bei `platz` Punkten.
pub fn rechts_stufe(platz: f32) -> FussStufe {
    passend(platz, rechts_breite)
}

/// Text zwischen den Pfeilen und die Breite, die er höchstens braucht.
fn stelle(tab: &ProjektTab, rel: &str, kurz: bool) -> (String, f32) {
    let liste = abschrift::blaetter_liste(tab);
    let m = liste.len();
    let vor = if kurz { "" } else { tr!("Seite ", "Page ") };
    let text = match liste.iter().position(|r| *r == rel) {
        Some(i) => format!("{vor}{} / {m}", i + 1),
        None if kurz => format!("– / {m}"),
        None => trf!("{m} Seiten", "{m} pages"),
    };
    let ziffern = "8".repeat(m.to_string().len());
    let breite = wort(&format!("{vor}{ziffern} / {ziffern}"), 15.0) * 1.06 + 8.0;
    (text, if kurz { breite } else { breite.max(110.0) })
}

/// Aufteilung der Fußleiste bei der Breite `breite`.
struct Aufteilung {
    links: FussStufe,
    rechts: FussStufe,
    /// Linke Kante des Blätterns.
    x: f32,
    text: String,
    text_breite: f32,
}

fn aufteilen(tab: &ProjektTab, o: &OffeneSeite, breite: f32) -> Aufteilung {
    let fuge = crate::anordnung::fuge(tab, breite);
    let links_breite = if mit_foto_knopf(tab, o) {
        links_breite_mit_foto
    } else {
        links_breite
    };
    let bei = |kurz: bool| {
        let (text, text_breite) = stelle(tab, &o.rel, kurz);
        let ganz = text_breite + 2.0 * RUND;
        let x = fuge - ganz / 2.0;
        let (l, r) = (x - 2.0 * RAND, breite - x - ganz - 2.0 * RAND);
        let a = Aufteilung {
            links: passend(l, links_breite),
            rechts: rechts_stufe(r),
            x,
            text,
            text_breite,
        };
        (
            links_breite(a.links) <= l && rechts_breite(a.rechts) <= r,
            a,
        )
    };
    match bei(false) {
        (true, a) => a,
        _ => bei(true).1,
    }
}

// ---------- Ansicht ----------

fn mitte(o: &OffeneSeite) -> bool {
    o.bild.is_some() && o.feld.is_some()
}

fn lupen<'a>(o: &OffeneSeite) -> [Element<'a, Message>; 2] {
    let lupe = |p: &'static str, faktor: f32, tipp: &'static str, taste: &'static str| {
        hinweis(
            button(
                container(symbol(p, 16.0, symbole::farbe(mitte(o), false))).center(Length::Fill),
            )
            .padding(0)
            .width(LUPE_BREITE)
            .height(KNOPF)
            .style(stil::knopf)
            .on_press_maybe(mitte(o).then_some(Message::Lupe(faktor))),
            hilfe::mit_taste(tipp, taste),
        )
    };
    [
        lupe(
            pfad::LUPE_MINUS,
            1.0 / LUPE_SCHRITT,
            tr!(
                "Verkleinern, auch mit dem Mausrad",
                "Zoom out, also with the mouse wheel"
            ),
            hilfe::KLEINER.t(),
        ),
        lupe(
            pfad::LUPE_PLUS,
            LUPE_SCHRITT,
            tr!(
                "Vergrößern, auch mit dem Mausrad",
                "Zoom in, also with the mouse wheel"
            ),
            hilfe::GROESSER.t(),
        ),
    ]
}

fn prozent(o: &OffeneSeite) -> String {
    format!("{} %", (o.ansicht.s * 100.0).round())
}

const ANPASSEN_TIPP: sprache::Wort = sprache::Wort::neu(
    "Auf die Breite einpassen, oben die erste Zeile",
    "Fit to width, with the first line at the top",
);
const KONTRAST_TIPP: sprache::Wort = sprache::Wort::neu(
    "Helligkeit strecken, damit blasse Schrift dunkler wird",
    "Stretch the brightness so that faint writing gets darker",
);

fn zoom<'a>(tab: &ProjektTab, o: &OffeneSeite, s: FussStufe) -> Element<'a, Message> {
    if o.ohne_foto() {
        return space().into();
    }
    let mit_bild = o.bild.is_some();
    let mit_kontrast = mit_bild && crate::anordnung::foto_zu_sehen(tab);
    if s == FussStufe::Knapp {
        return hinweis(
            button(
                container(
                    row![
                        t(prozent(o)).size(13).wrapping(text::Wrapping::None),
                        symbol(pfad::UNTEN, 11.0, stil::TEXT2),
                    ]
                    .spacing(3)
                    .align_y(Alignment::Center),
                )
                .center_y(Length::Fill),
            )
            .padding([0, 7])
            .height(KNOPF)
            .width(links_breite(s))
            .style(stil::knopf)
            .on_press(Message::MenueUmschalten(Menue::Zoom)),
            tr!(
                "Zoomstufe des Fotos: vergrößern, verkleinern, anpassen, Kontrast",
                "Zoom level of the photo: zoom in, zoom out, fit, contrast"
            ),
        );
    }
    let [kleiner, groesser] = lupen(o);
    let knopf = |wort: &'static str,
                 sym: &'static str,
                 an: bool,
                 m: Option<Message>,
                 tipp: &'static str| {
        let inhalt: Element<'a, Message> = if s == FussStufe::Voll {
            t(wort).size(13).wrapping(text::Wrapping::None).into()
        } else {
            symbol(sym, 16.0, symbole::farbe(m.is_some(), an)).into()
        };
        hinweis(
            button(container(inhalt).center_y(Length::Fill))
                .padding([0.0, if s == FussStufe::Voll { 9.0 } else { 8.0 }])
                .height(KNOPF)
                .style(stil::knopf_an(an))
                .on_press_maybe(m),
            tipp,
        )
    };
    let mut reihe = row![
        kleiner,
        groesser,
        hinweis(
            container(t(prozent(o)).size(13).wrapping(text::Wrapping::None))
                .center_x(PROZENT_BREITE)
                .center_y(KNOPF)
                .style(stil::anzeige),
            tr!(
                "Zoomstufe: Bildschirmpunkte je Pixel der Arbeitskopie",
                "Zoom level: screen points per pixel of the working copy"
            ),
        ),
        knopf(
            tr!("Anpassen", "Fit"),
            pfad::GANZ,
            false,
            mit_bild.then_some(Message::FotoEinpassen),
            hilfe::mit_taste(ANPASSEN_TIPP.t(), hilfe::EINPASSEN.t()),
        ),
        knopf(
            tr!("Kontrast", "Contrast"),
            symbole::KONTRAST,
            o.kontrast,
            mit_kontrast.then_some(Message::KontrastUmschalten),
            KONTRAST_TIPP.t(),
        ),
    ]
    .spacing(ABSTAND)
    .align_y(Alignment::Center);
    if mit_foto_knopf(tab, o) {
        let an = tab.eintragen_foto;
        let foto = knopf(
            foto_wort(),
            symbole::FOTO,
            an,
            Some(Message::EintragenFoto),
            foto_tipp(an),
        );
        reihe = reihe.push(container(foto).id(FOTO));
    }
    reihe.into()
}

fn blaettern<'a>(tab: &ProjektTab, o: &OffeneSeite, a: &Aufteilung) -> Element<'a, Message> {
    let liste = abschrift::blaetter_liste(tab);
    let pfeil = |id: Id, p: &'static str, d: i32, tipp: String| {
        let ziel = abschrift::blaettern_ziel(&liste, &o.rel, d).is_some();
        let farbe = if ziel { stil::BLAU } else { stil::RAND };
        container(hinweis(
            button(container(symbol(p, 18.0, farbe)).center(Length::Fill))
                .padding(0)
                .width(RUND)
                .height(RUND)
                .style(stil::rund)
                .on_press_maybe(ziel.then_some(Message::Blaettern(d))),
            tipp,
        ))
        .id(id)
    };
    row![
        pfeil(
            ZURUECK,
            pfad::ZURUECK,
            -1,
            hilfe::mit_taste_nr(
                tr!("Vorige Seite im Filter", "Previous page within the filter"),
                hilfe::BLAETTERN.t(),
                0
            )
        ),
        container(halbfett(a.text.clone(), 15).wrapping(text::Wrapping::None))
            .center_x(a.text_breite),
        pfeil(
            WEITER,
            pfad::WEITER,
            1,
            hilfe::mit_taste_nr(
                tr!("Nächste Seite im Filter", "Next page within the filter"),
                hilfe::BLAETTERN.t(),
                1
            )
        ),
    ]
    .align_y(Alignment::Center)
    .into()
}

fn rechts<'a>(tab: &ProjektTab, o: &OffeneSeite, s: FussStufe) -> Element<'a, Message> {
    let mut inhalt = Row::new()
        .spacing(6)
        .align_y(Alignment::Center)
        .push(symbol(
            if spiegel_aktiv(tab) {
                symbole::SPIEGELSEITE
            } else {
                symbole::LISTE
            },
            16.0,
            stil::TEXT2,
        ));
    if let Some(wort) = ansicht_text(tab, s) {
        inhalt = inhalt.push(
            text(wort)
                .size(13.5)
                .font(stil::SANS)
                .wrapping(text::Wrapping::None)
                .width(Length::Fill),
        );
    }
    inhalt = inhalt.push(symbol(pfad::UNTEN, 12.0, stil::TEXT2));
    let ansicht = hinweis(
        button(container(inhalt).center_y(Length::Fill))
            .padding([0, 10])
            .height(KNOPF)
            .width(ansicht_breite(s))
            .style(stil::knopf)
            .on_press(Message::MenueUmschalten(Menue::AnsichtFuss)),
        tr!(
            "Was rechts neben dem Foto steht und was im Foto zu sehen ist",
            "What is shown to the right of the photo and what is visible in the photo"
        ),
    );
    let st = o.seite.stand_der_seite();
    let fertig = st == SeitenStand::Geprueft;
    let stand: Element<'a, Message> = if s == FussStufe::Knapp {
        let (sym, farbe) = match st {
            SeitenStand::Geprueft => (pfad::HAKEN, stil::BLAU_DUNKEL),
            SeitenStand::Bearbeitung => (pfad::STIFT, stil::TEXT2),
            SeitenStand::Offen => (pfad::DOKUMENT, stil::TEXT2),
        };
        symbol(sym, 16.0, farbe).into()
    } else {
        text(st.name())
            .size(13)
            .font(stil::SANS_MITTEL)
            .wrapping(text::Wrapping::None)
            .into()
    };
    let stand = hinweis(
        button(container(stand).center(Length::Fill))
            .padding(0)
            .width(stand_breite(s))
            .height(KNOPF)
            .style(stil::filter(fertig))
            .on_press(Message::StandUmschalten),
        trf!(
            "Stand der Seite: {} – Klick: geprüft ↔ in Bearbeitung ({})",
            "Status of the page: {} – click: reviewed ↔ in progress ({})",
            st.name(),
            hilfe::taste(hilfe::STAND.t())
        ),
    );
    row![container(ansicht).id(ANSICHT), container(stand).id(STAND)]
        .spacing(ABSTAND)
        .align_y(Alignment::Center)
        .into()
}

/// Die Fußleiste der offenen Seite.
pub fn ansicht<'a>(tab: &'a ProjektTab, o: &'a OffeneSeite) -> Element<'a, Message> {
    let inhalt = responsive(move |platz| {
        let a = aufteilen(tab, o, platz.width);
        let schicht = |e: Element<'a, Message>, rand: Padding, ende: bool| {
            container(e)
                .padding(rand)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(if ende {
                    Alignment::End
                } else {
                    Alignment::Start
                })
                .align_y(Alignment::Center)
        };
        stack![
            schicht(
                container(zoom(tab, o, a.links)).id(ZOOM).into(),
                Padding::ZERO.left(RAND),
                false
            ),
            schicht(
                container(rechts(tab, o, a.rechts)).id(RECHTS).into(),
                Padding::ZERO.right(RAND),
                true
            ),
            schicht(
                container(blaettern(tab, o, &a)).id(BLAETTERN).into(),
                Padding::ZERO.left(a.x.max(0.0)),
                false
            ),
        ]
        .into()
    });
    opaque(
        container(column![linie(), inhalt])
            .id(FUSS)
            .height(HOEHE)
            .width(Length::Fill)
            .style(stil::grund_hell),
    )
}

/// Eine Zeile der Auswahl: Zustand (Punkt oder Häkchen), Symbol, Text.
fn zeile<'a>(
    marke: &'static str,
    an: bool,
    sym: &'static str,
    titel: &'static str,
    tipp: String,
    m: Option<Message>,
) -> Element<'a, Message> {
    let aktiv = m.is_some();
    let farbe = if !aktiv {
        symbole::farbe(false, false)
    } else if an {
        stil::BLAU
    } else {
        stil::TEXT2
    };
    let schrift = text(titel)
        .size(14)
        .font(if an { stil::SANS_MITTEL } else { stil::SANS });
    let schrift = if an {
        schrift.color(stil::BLAU)
    } else {
        schrift
    };
    hinweis(
        button(
            row![
                symbol(marke, 15.0, farbe),
                symbol(sym, 16.0, farbe),
                schrift.width(Length::Fill),
            ]
            .spacing(9)
            .align_y(Alignment::Center),
        )
        .padding([6, 8])
        .width(Length::Fill)
        .style(stil::flach)
        .on_press_maybe(m),
        tipp,
    )
}

const PUNKT: &str = r#"<circle cx="12" cy="12" r="8"/>"#;
const PUNKT_AN: &str =
    r#"<circle cx="12" cy="12" r="8"/><circle cx="12" cy="12" r="4" fill="black"/>"#;
const KASTEN: &str = r#"<rect x="4" y="4" width="16" height="16" rx="2"/>"#;
const KASTEN_AN: &str =
    r#"<rect x="4" y="4" width="16" height="16" rx="2"/><path d="m8 12 3 3 5-6"/>"#;

/// Aufgeklappte Auswahl „Ansicht“ (ihre Lage: [`menue`]).
fn ansicht_menue<'a>(tab: &'a ProjektTab) -> Element<'a, Message> {
    let Some(o) = tab.offen.as_ref() else {
        return space().into();
    };
    let wahl = |an: bool, sym, titel, tipp: &str, m| {
        zeile(
            if an { PUNKT_AN } else { PUNKT },
            an,
            sym,
            titel,
            tipp.to_owned(),
            m,
        )
    };
    let haken = |an: bool, sym, titel, tipp: String, m| {
        zeile(
            if an { KASTEN_AN } else { KASTEN },
            an,
            sym,
            titel,
            tipp,
            Some(m),
        )
    };
    let abschreiben = tab.workspace == Workspace::Abschreiben;
    let immer_spiegel = tab.workspace != Workspace::Pruefen;
    let spiegel = spiegel_aktiv(tab);
    let umschalten = Message::Spiegel(SpiegelNachricht::Umschalten);
    let mut liste = Column::new()
        .spacing(1)
        .push(container(klein(tr!("Rechte Seite", "Right-hand page"))).padding([2, 8]))
        .push(wahl(
            spiegel,
            symbole::SPIEGELSEITE,
            tr!("Spiegelseite", "Facing page"),
            tr!("Die Abschrift an ihrer Stelle neben dem Foto, mit Formatierung statt Klammern", "The transcription in its place next to the photo, with formatting instead of brackets"),
            Some(if spiegel {
                Message::MenueSchliessen
            } else {
                umschalten.clone()
            }),
        ))
        .push(wahl(
            !spiegel,
            symbole::LISTE,
            tr!("Liste", "List"),
            if immer_spiegel {
                tr!("Die Liste gibt es nur in „Prüfen“; sonst steht immer die Spiegelseite da", "The list is only available in “Review”; elsewhere the facing page is always shown")
            } else if spiegel {
                tr!("Die Abschrift als Zeilenliste mit Auszeichnung", "The transcription as a list of lines with markup")
            } else {
                tr!("Klick: zurück zur Spiegelseite", "Click: back to the facing page")
            },
            (!immer_spiegel).then_some(umschalten),
        ));
    // Alles Übrige betrifft das Foto.
    if !o.ohne_foto() {
        liste = liste
        .push(container(linie()).padding([4, 0]))
        .push(haken(
            tab.gekoppelt,
            pfad::KOPPLUNG,
            tr!("Foto und Text gekoppelt", "Photo and text linked"),
            tr!("Foto und Abschrift folgen einander: Zoom zeigt dieselben Zeilen, Scrollen verschiebt das Foto", "Photo and transcription follow each other: zooming shows the same lines, scrolling moves the photo").into(),
            Message::KopplungUmschalten,
        ));
        if spiegel {
            liste = liste.push(haken(
                crate::spiegelseite::durchscheinen_an(tab, o),
                symbole::DURCHSCHEINEN,
                tr!("Foto durchscheinen", "Show photo through text"),
                tr!(
                    "Das Foto blass hinter der Spiegelseite: so sieht man, wo die Schrift steht",
                    "The photo faintly behind the facing page: this shows where the writing is"
                )
                .into(),
                Message::Spiegel(SpiegelNachricht::Durchscheinen),
            ));
        }
        liste = liste.push(haken(
        tab.felder_zeigen,
        symbole::FELDER,
        tr!("Felder und Zeilen im Foto zeigen", "Show regions and lines in the photo"),
        trf!(
            "Bleibt an, auch ohne Werkzeug. {}: Felder anfassen (Klick wählt, Ziehen ändert die Lage, Alt+Ziehen legt an, Rechtsklick: Reihenfolge und Löschen). {}: Zeilen anfassen (Alt+Ziehen legt an, Cmd/Strg+Klick teilt)", "Stays on, even without a tool. {}: handle regions (click selects, dragging changes the position, Alt+drag creates one, right-click: order and delete). {}: handle lines (Alt+drag creates one, Cmd/Ctrl+click splits)",
            hilfe::taste(hilfe::FELDER.t()),
            hilfe::taste(hilfe::LAGE.t())
        ),
        Message::Feld(FeldNachricht::ZeigenUmschalten),
    ));
    }
    if abschreiben {
        liste = liste.push(haken(
            tab.inspektor_an,
            symbole::RECHTE_SPALTE,
            tr!("Inspektor", "Inspector"),
            crate::inspektor::WERKZEUG_TIPP.t().into(),
            Message::Inspektor(InspektorNachricht::Umschalten),
        ));
    }
    opaque(
        container(liste)
            .style(stil::menue)
            .padding(6)
            .width(ANSICHT_MENUE),
    )
}

/// Aufgeklappter Zoom (nur, wenn links kein Platz ist).
fn zoom_menue<'a>(tab: &ProjektTab, o: &OffeneSeite) -> Element<'a, Message> {
    let mit_bild = o.bild.is_some();
    let eintrag = |sym: &'static str, titel: &'static str, tipp: &'static str, an: bool, m| {
        let m: Option<Message> = m;
        hinweis(
            button(
                row![
                    symbol(sym, 16.0, symbole::farbe(m.is_some(), an)),
                    text(titel).size(14)
                ]
                .spacing(9)
                .align_y(Alignment::Center),
            )
            .padding([6, 8])
            .width(Length::Fill)
            .style(if an { stil::flach_aktiv } else { stil::flach })
            .on_press_maybe(m),
            tipp,
        )
    };
    let an = tab.eintragen_foto;
    let foto = mit_foto_knopf(tab, o).then(|| {
        eintrag(
            symbole::FOTO,
            foto_wort(),
            foto_tipp(an),
            an,
            Some(Message::EintragenFoto),
        )
    });
    opaque(
        container(
            column![
                eintrag(
                    pfad::LUPE_PLUS,
                    tr!("Vergrößern", "Zoom in"),
                    hilfe::mit_taste(
                        tr!("Auch mit dem Mausrad", "Also with the mouse wheel"),
                        hilfe::GROESSER.t()
                    ),
                    false,
                    mitte(o).then_some(Message::Lupe(LUPE_SCHRITT))
                ),
                eintrag(
                    pfad::LUPE_MINUS,
                    tr!("Verkleinern", "Zoom out"),
                    hilfe::mit_taste(
                        tr!("Auch mit dem Mausrad", "Also with the mouse wheel"),
                        hilfe::KLEINER.t()
                    ),
                    false,
                    mitte(o).then_some(Message::Lupe(1.0 / LUPE_SCHRITT))
                ),
                eintrag(
                    pfad::GANZ,
                    tr!("Anpassen", "Fit"),
                    hilfe::mit_taste(ANPASSEN_TIPP.t(), hilfe::EINPASSEN.t()),
                    false,
                    mit_bild.then_some(Message::FotoEinpassen)
                ),
                eintrag(
                    symbole::KONTRAST,
                    tr!("Kontrast", "Contrast"),
                    KONTRAST_TIPP.t(),
                    o.kontrast,
                    (mit_bild && crate::anordnung::foto_zu_sehen(tab))
                        .then_some(Message::KontrastUmschalten)
                ),
            ]
            .push(foto)
            .spacing(1),
        )
        .style(stil::menue)
        .padding(6)
        .width(ZOOM_MENUE),
    )
}

/// Lage einer Auswahl der Fußleiste: über ihr, links am Rand bzw. rechtsbündig mit dem Knopf
/// „Ansicht“.
pub fn menue(tab: &ProjektTab, welche: Menue) -> Element<'_, Message> {
    let Some(o) = tab.offen.as_ref() else {
        return space().into();
    };
    responsive(move |platz| {
        let fuss = crate::anordnung::fuss(tab, platz.width);
        let (karte, rand, ende) = if welche == Menue::Zoom {
            let rand = Padding::ZERO.left(fuss.x + RAND);
            (zoom_menue(tab, o), rand, Alignment::Start)
        } else {
            let a = aufteilen(tab, o, fuss.width);
            let rechts =
                platz.width - fuss.x - fuss.width + RAND + stand_breite(a.rechts) + ABSTAND;
            let rechts = rechts.min(platz.width - ANSICHT_MENUE - 8.0).max(0.0);
            (
                ansicht_menue(tab),
                Padding::ZERO.right(rechts),
                Alignment::End,
            )
        };
        container(karte)
            .padding(rand.bottom(HOEHE - 6.0))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(ende)
            .align_y(Alignment::End)
            .into()
    })
    .into()
}
