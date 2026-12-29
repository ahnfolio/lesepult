//! Das Widget der Spiegelseite (`iced::advanced::Widget`): baut die Seite bei jeder
//! neuen Revision auf ([`super::bauen_mit`]; beim Tippen nur die offene Zeile, Task 25h),
//! meldet Klick, Ziehen, Doppelklick, Hover, Mausrad, Rechtsklick, Alt+Ziehen und Größe
//! als Nachrichten und zeichnet in drei Ebenen: Grund und Blatt, das Foto blass dahinter
//! („Foto durchscheinen“), dann Markierung, Text (gemerkt je Aufbau und Maßstab, beim
//! Verschieben nur versetzt; die offene Zeile ungemerkt darüber) und Schreibmarke.
//!
//! **Tastatur** (Task 25h): Hat die Spiegelseite den Fokus (Klick hinein; ein Klick
//! daneben, den kein anderes Bedienelement nimmt, nimmt ihn weg) und eine Schreibmarke,
//! gehören ihr Tippen, ⌫, Entf, Enter, Tab, Pfeile (mit ⇧ markierend; ↑/↓ über die
//! Geometrie des Satzes, [`super::bearbeiten::senkrecht`]), Pos1/Ende und
//! Cmd/Strg+A/C/X/V (Einfügen liest die Zwischenablage hier). Andere Kürzel (Rückgängig,
//! Speichern, Formate) gehen an die App. Tote Tasten und Umlaute kommen über die
//! Eingabemethode (`InputMethod`): der Vorschlag steht über der Marke, geschrieben wird
//! erst das Ergebnis.

use std::cell::Cell;

use iced::advanced::clipboard::Kind;
use iced::advanced::graphics::geometry::Renderer as _;
use iced::advanced::image::Renderer as _;
use iced::advanced::input_method::{self, InputMethod, Preedit, Purpose};
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::widget::{Tree, tree};
use iced::advanced::{Clipboard, Shell, Widget};
use iced::keyboard::key::Named;
use iced::widget::canvas::{Cache, Frame};
use iced::{
    Border, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector, keyboard,
    mouse, window,
};
use lesepult_kern::schreibmarke::Marke;

use super::bearbeiten::{Wohin, anzeige, senkrecht};
use super::treffer::{self, Klick};
use super::zeichnen::Zeilen;
use super::{
    Bau, DURCHSCHEIN, IcedBreitenmass, SpiegelNachricht, bauen_mit, bildgroesse, zeichnen,
};
use crate::app::Message;
use crate::felder_werkzeug::FeldNachricht;
use crate::foto::{Abbildung, FotoAnsicht, KLICK_WEG, rad_delta, rahmen_aus};
use crate::pruefen::OffeneSeite;
use crate::zusaetze::Zusatz;
use crate::zusaetze::uebernehmen::Griff;
use gestalt::stil;

/// Die offene Zeile, für die `bau` gilt: Index in der Anzeige und Stand.
type OffenStand = (usize, u64);

/// Zustand des Widgets.
struct Zustand {
    /// Wofür `bau` gilt: Seite, Revision, Bildgröße.
    schluessel: Option<(String, u64, u32, u32)>,
    /// Die offene Zeile, für die `bau` gilt.
    offen: Option<OffenStand>,
    bau: Option<Bau>,
    /// Breitenmaß des letzten vollen Aufbaus (merkt gemessene Texte für das Tippen).
    mass: Option<IcedBreitenmass>,
    /// Gezeichneter Grund (Felder, Zeilen, Text) im Maßstab `cache_s`.
    cache: Cache,
    cache_schluessel: Cell<Option<(u64, u32, Zeilen)>>,
    /// Zähler der vollen Aufbauten (für `cache_schluessel`).
    stand: u64,
    tasten: keyboard::Modifiers,
    /// Maustaste gedrückt bei diesem Punkt (Ziehen markiert).
    ziehen: Option<(Point, f32)>,
    gezogen: Option<Marke>,
    klick: Option<iced::advanced::mouse::Click>,
    hover: Option<usize>,
    /// Der Tooltip „ohne Lage im Foto“ war beim letzten Zeichnen zu sehen.
    tipp: bool,
    /// Die Spiegelseite hat den Tastaturfokus.
    fokus: bool,
    /// Vorschlag der Eingabemethode (tote Taste), noch nicht geschrieben.
    preedit: Option<Preedit>,
    /// Waagerechte Lage für weitere ↑/↓ (Feldpunkte).
    senkrecht_x: Option<f32>,
    /// Alt+Ziehen: neues Feld von – bis (Feldpunkte).
    feld_zug: Option<(Point, Point)>,
}

impl Default for Zustand {
    fn default() -> Self {
        Zustand {
            schluessel: None,
            offen: None,
            bau: None,
            mass: None,
            cache: Cache::new(),
            cache_schluessel: Cell::new(None),
            stand: 0,
            tasten: keyboard::Modifiers::default(),
            ziehen: None,
            gezogen: None,
            klick: None,
            hover: None,
            tipp: false,
            fokus: false,
            preedit: None,
            senkrecht_x: None,
            feld_zug: None,
        }
    }
}

/// Das Widget der Spiegelseite.
pub struct Spiegelseite<'a> {
    pub offen: &'a OffeneSeite,
    pub zusaetze: &'a [Box<dyn Zusatz>],
    /// Ansicht (gekoppelt die des Fotos).
    pub sicht: FotoAnsicht,
    pub durchscheinen: bool,
    /// Wo Merkzettel hängen ([`crate::merkzettel::marken`]).
    pub zettel: Vec<(usize, Option<std::ops::Range<usize>>)>,
    /// Skalierungsfaktor des Fensters (Mausrad in Pixeln).
    pub skalierung: f32,
}

/// Rand um die Seite im gemerkten Bild (Zeilennummern links neben dem Blatt).
const CACHE_RAND: f32 = 60.0;

/// Was eine Taste auf der Spiegelseite tut.
enum Taste {
    Nachricht(Box<Message>),
    /// ↑/↓ (Ziel aus der Geometrie).
    Senkrecht {
        runter: bool,
        erweitern: bool,
    },
    /// Cmd/Strg+V: die Zwischenablage lesen.
    Einfuegen,
    /// Cmd/Strg+K: „Übernehmen als“ unter der Schreibmarke.
    Uebernehmen,
    /// Nehmen, aber nichts tun (etwa eine tote Taste).
    Schlucken,
    /// Gehört der App.
    Lassen,
}

fn spiegel(n: SpiegelNachricht) -> Taste {
    Taste::Nachricht(Box::new(Message::Spiegel(n)))
}

/// Nimmt die Spiegelseite selbst Strg/Cmd + dieses Zeichen (Alles wählen, Kopieren,
/// Ausschneiden, Einfügen, Übernehmen als)? Für Hilfe › Tastenkürzel ([`crate::hilfe`]).
pub fn befehl_nimmt(key: &keyboard::Key, m: keyboard::Modifiers) -> bool {
    matches!(key, keyboard::Key::Character(_))
        && (m.command() || m.control())
        && matches!(
            taste(key, m, None),
            Taste::Nachricht(_) | Taste::Einfuegen | Taste::Uebernehmen
        )
}

/// Die Bedeutung eines Tastendrucks bei Fokus auf der Spiegelseite (siehe Moduldoku).
fn taste(key: &keyboard::Key, m: keyboard::Modifiers, text: Option<&str>) -> Taste {
    let mac = cfg!(target_os = "macos");
    // AltGr (Windows) meldet Strg+Alt und schreibt Zeichen.
    let altgr = !mac && m.control() && m.alt();
    let befehl = (m.command() || m.control()) && !altgr;
    let wort = if mac { m.alt() } else { m.control() };
    let bewegen = |wohin: Wohin| {
        spiegel(SpiegelNachricht::Bewegen {
            wohin,
            erweitern: m.shift(),
        })
    };
    match key.as_ref() {
        keyboard::Key::Named(Named::Escape | Named::PageUp | Named::PageDown) => Taste::Lassen,
        keyboard::Key::Named(n @ (Named::ArrowLeft | Named::ArrowRight)) => {
            let links = n == Named::ArrowLeft;
            if mac && m.command() {
                bewegen(if links { Wohin::Pos1 } else { Wohin::Ende })
            } else if wort {
                bewegen(if links {
                    Wohin::WortLinks
                } else {
                    Wohin::WortRechts
                })
            } else {
                bewegen(if links { Wohin::Links } else { Wohin::Rechts })
            }
        }
        // Alt+↑/↓ verschiebt die Zeile (App).
        keyboard::Key::Named(Named::ArrowUp | Named::ArrowDown) if m.alt() => Taste::Lassen,
        keyboard::Key::Named(n @ (Named::ArrowUp | Named::ArrowDown)) => Taste::Senkrecht {
            runter: n == Named::ArrowDown,
            erweitern: m.shift(),
        },
        keyboard::Key::Named(Named::Home) => bewegen(Wohin::Pos1),
        keyboard::Key::Named(Named::End) => bewegen(Wohin::Ende),
        keyboard::Key::Named(Named::Backspace) if !befehl => spiegel(SpiegelNachricht::Ruecktaste),
        keyboard::Key::Named(Named::Delete) if !befehl => spiegel(SpiegelNachricht::Entf),
        keyboard::Key::Named(Named::Enter) if !befehl => spiegel(SpiegelNachricht::Enter),
        keyboard::Key::Named(Named::Tab) if !befehl && !m.shift() => {
            Taste::Nachricht(Box::new(Message::TabEinfuegen))
        }
        keyboard::Key::Character(c) if befehl => match c.to_lowercase().as_str() {
            "a" if !m.shift() => spiegel(SpiegelNachricht::AllesWaehlen),
            "c" if !m.shift() => spiegel(SpiegelNachricht::Kopieren),
            "x" if !m.shift() => spiegel(SpiegelNachricht::Ausschneiden),
            "v" if !m.shift() => Taste::Einfuegen,
            "k" if !m.shift() => Taste::Uebernehmen,
            _ => Taste::Lassen,
        },
        _ if befehl || m.logo() => Taste::Lassen,
        _ => {
            let t: String = text
                .unwrap_or("")
                .chars()
                .filter(|c| !c.is_control())
                .collect();
            if t.is_empty() {
                Taste::Schlucken
            } else {
                spiegel(SpiegelNachricht::Tippen(t))
            }
        }
    }
}

/// Was eine Taste in der Auswahl „Übernehmen als“ tut.
fn griff(key: &keyboard::Key, modified: &keyboard::Key, m: keyboard::Modifiers) -> Option<Griff> {
    Some(match (key.as_ref(), modified.as_ref()) {
        (keyboard::Key::Named(Named::ArrowLeft), _) => Griff::Teil(-1),
        (keyboard::Key::Named(Named::ArrowRight), _) => Griff::Teil(1),
        (keyboard::Key::Named(Named::Tab), _) => Griff::Teil(if m.shift() { -1 } else { 1 }),
        (keyboard::Key::Named(Named::ArrowUp), _) => Griff::Eintrag(-1),
        (keyboard::Key::Named(Named::ArrowDown), _) => Griff::Eintrag(1),
        (keyboard::Key::Character(k), keyboard::Key::Character(mit)) => {
            // Ziffern auch, wo sie mit Umschalt liegen (französische Tastatur).
            let ziffer = [k, mit].into_iter().find_map(|z| z.parse::<u8>().ok());
            match (ziffer, k.to_lowercase().as_str()) {
                (Some(z), _) => Griff::Feld(z),
                (None, "p") => Griff::NeuePerson,
                (None, "e") => Griff::NeuerEintrag,
                _ => return None,
            }
        }
        _ => return None,
    })
}

impl Spiegelseite<'_> {
    fn abbildung(&self, feld: Size) -> Abbildung {
        self.sicht.abbildung(feld, bildgroesse(self.offen))
    }

    /// Die offene Zeile (Index in der Anzeige, Stand), wenn es eine gibt.
    fn offen_stand(&self) -> Option<OffenStand> {
        self.offen
            .spiegel
            .zeile
            .as_ref()
            .filter(|z| !z.verwaist)
            .map(|z| (z.zeile, z.stand))
    }

    /// Die Schreibmarke als Rechteck (Feldpunkte), auch schwebend.
    fn marke_rechteck(&self, bau: &Bau, a: &Abbildung) -> Option<Rectangle> {
        let sm = self.offen.schreibmarke.as_ref()?;
        if let Some(s) = &sm.schwebend {
            let groesse =
                bau.felder.get(s.feld).map_or(0.02, |f| f.groesse) as f32 * a.bild_hoehe * a.s;
            let (x, y) = a.bruch_zu_feld(s.lage.x0.unwrap_or(0.0), s.lage.y);
            return Some(Rectangle::new(
                Point::new(x - 0.75, y - groesse / 2.0),
                Size::new(1.5, groesse),
            ));
        }
        treffer::punkt_von(bau, a, sm.auswahl.marke)
    }
}

impl Widget<Message, Theme, Renderer> for Spiegelseite<'_> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Zustand>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Zustand::default())
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let z = tree.state.downcast_mut::<Zustand>();
        let g = bildgroesse(self.offen);
        let schluessel = (
            self.offen.rel.clone(),
            self.offen.revision,
            g.width as u32,
            g.height as u32,
        );
        let offen = self.offen_stand();
        let voll = z.schluessel.as_ref() != Some(&schluessel)
            || z.bau.is_none()
            || z.mass.is_none()
            || (offen.is_none() && z.offen.is_some())
            || matches!((offen, z.offen), (Some((i, _)), Some((j, _))) if i != j);
        if voll {
            // Neue Revision (Übernehmen, andere Änderung): alles neu, das Maß frisch.
            let mass = IcedBreitenmass::neu(f64::from(g.width / g.height));
            z.bau = Some(bauen_mit(&anzeige(self.offen), &mass, self.zusaetze, None));
            z.mass = Some(mass);
            z.schluessel = Some(schluessel);
            z.offen = offen;
            z.stand += 1;
        } else if offen != z.offen
            && let Some((i, _)) = offen
            && let (Some(alt), Some(mass)) = (z.bau.take(), z.mass.as_ref())
        {
            // Tippen in der offenen Zeile: nur sie neu (die übrigen Zeilen und das Bild
            // des Grundes bleiben).
            let neu = bauen_mit(&anzeige(self.offen), mass, self.zusaetze, Some((&alt, i)));
            let andere_gleich = neu.zeilen.len() == alt.zeilen.len()
                && neu
                    .zeilen
                    .iter()
                    .zip(&alt.zeilen)
                    .all(|(n, a)| n.satz.zeile == i || n.satz == a.satz);
            if !andere_gleich {
                z.stand += 1;
            }
            z.bau = Some(neu);
            z.offen = offen;
        }
        layout::Node::new(limits.max())
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let z = tree.state.downcast_mut::<Zustand>();
        let bounds = layout.bounds();
        let a = self.abbildung(bounds.size());
        let lokal = |p: Point| Point::new(p.x - bounds.x, p.y - bounds.y);
        let senden = |shell: &mut Shell<'_, Message>, n: SpiegelNachricht| {
            shell.publish(Message::Spiegel(n));
        };
        // Offene Auswahl „Übernehmen als“: Die Tasten gelten ihr, nie dem Text darunter.
        let waehlt = self.offen.spiegel.menue.is_some() && self.offen.spiegel.uebernehmen.is_some();
        let schreibt = self.offen.schreibmarke.is_some() && !waehlt;
        // Fokus: im Widget (sofort) oder in der App (bleibt, wenn sich die Ansicht ringsum
        // ändert und das Widget neu entsteht).
        let fokus = z.fokus || self.offen.spiegel.fokus;
        match event {
            Event::Window(window::Event::RedrawRequested(_)) => {
                if self.offen.spiegel_feld != Some(bounds.size()) {
                    senden(shell, SpiegelNachricht::Feld(bounds.size()));
                }
                // Eingabemethode an der Schreibmarke (tote Tasten, Umlaute).
                if fokus
                    && schreibt
                    && let Some(bau) = z.bau.as_ref()
                    && let Some(r) = self.marke_rechteck(bau, &a)
                {
                    shell.request_input_method(&InputMethod::Enabled {
                        cursor: Rectangle::new(
                            Point::new(r.x + bounds.x, r.y + bounds.y),
                            r.size(),
                        ),
                        purpose: Purpose::Normal,
                        preedit: z.preedit.clone(),
                    });
                }
            }
            Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => z.tasten = *m,
            Event::Keyboard(keyboard::Event::KeyPressed {
                key,
                modified_key,
                modifiers,
                ..
            }) if waehlt
                && !shell.is_event_captured()
                && !matches!(key, keyboard::Key::Named(Named::Escape))
                && !(modifiers.command() || modifiers.control() || modifiers.logo()) =>
            {
                if let Some(g) = griff(key, modified_key, *modifiers) {
                    senden(shell, SpiegelNachricht::UebernehmenTaste(g));
                }
                shell.capture_event();
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                key,
                modifiers,
                text,
                ..
            }) if fokus && schreibt && !shell.is_event_captured() => {
                let t = taste(key, *modifiers, text.as_deref());
                if !matches!(t, Taste::Senkrecht { .. } | Taste::Lassen) {
                    z.senkrecht_x = None;
                }
                match t {
                    Taste::Lassen => return,
                    Taste::Schlucken => {}
                    Taste::Nachricht(n) => shell.publish(*n),
                    Taste::Einfuegen => {
                        if let Some(text) = clipboard.read(Kind::Standard) {
                            senden(shell, SpiegelNachricht::Einfuegen(Some(text)));
                        }
                    }
                    Taste::Uebernehmen => {
                        let r = (z.bau.as_ref()).and_then(|bau| self.marke_rechteck(bau, &a));
                        if let Some(r) = r {
                            let ort = Point::new(r.x, r.y + r.height + 6.0);
                            senden(shell, SpiegelNachricht::UebernehmenBei(ort));
                        }
                    }
                    Taste::Senkrecht { runter, erweitern } => {
                        let marke = self
                            .offen
                            .schreibmarke
                            .as_ref()
                            .filter(|s| s.schwebend.is_none())
                            .map(|s| s.auswahl.marke);
                        if let (Some(m), Some(bau)) = (marke, z.bau.as_ref())
                            && let Some((ziel, x)) = senkrecht(bau, &a, m, runter, z.senkrecht_x)
                        {
                            z.senkrecht_x = Some(x);
                            senden(
                                shell,
                                SpiegelNachricht::Gehe {
                                    marke: ziel,
                                    erweitern,
                                },
                            );
                        }
                    }
                }
                shell.capture_event();
            }
            Event::InputMethod(ereignis) if fokus && schreibt => match ereignis {
                input_method::Event::Opened | input_method::Event::Closed => {
                    z.preedit = None;
                    shell.request_redraw();
                }
                input_method::Event::Preedit(inhalt, auswahl) => {
                    z.preedit = (!inhalt.is_empty()).then(|| Preedit {
                        content: inhalt.clone(),
                        selection: auswahl.clone(),
                        text_size: None,
                    });
                    shell.request_redraw();
                    shell.capture_event();
                }
                input_method::Event::Commit(text) => {
                    z.preedit = None;
                    z.senkrecht_x = None;
                    if !text.is_empty() {
                        senden(shell, SpiegelNachricht::Tippen(text.clone()));
                    }
                    shell.capture_event();
                }
            },
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                let Some(p) = cursor.position_in(bounds) else {
                    return;
                };
                let (dx, dy) = rad_delta(*delta, self.skalierung);
                let n = if z.tasten.command() || z.tasten.control() {
                    SpiegelNachricht::Zoom {
                        faktor: FotoAnsicht::rad_faktor(dy),
                        um: p,
                    }
                } else {
                    SpiegelNachricht::Verschieben(Vector::new(-dx, -dy))
                };
                senden(shell, n);
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonPressed(knopf)) => {
                let Some(p) = cursor.position_in(bounds) else {
                    // Ein Klick daneben nimmt den Fokus, wenn ihn kein Bedienelement nahm.
                    if cursor.position().is_some() && !shell.is_event_captured() {
                        z.fokus = false;
                        if self.offen.spiegel.fokus {
                            senden(shell, SpiegelNachricht::FokusWeg);
                        }
                    }
                    return;
                };
                z.fokus = true;
                z.senkrecht_x = None;
                let Some(bau) = z.bau.as_ref() else {
                    return;
                };
                shell.capture_event();
                if *knopf == mouse::Button::Right {
                    let marke = match treffer::klick(bau, &a, p) {
                        Some(Klick::Marke { marke, .. }) => Some(marke),
                        _ => None,
                    };
                    senden(shell, SpiegelNachricht::Kontextmenue { ort: p, marke });
                    return;
                }
                if *knopf != mouse::Button::Left {
                    return;
                }
                if z.tasten.alt() {
                    z.feld_zug = Some((p, p));
                    return;
                }
                let klick = iced::advanced::mouse::Click::new(p, mouse::Button::Left, z.klick);
                z.klick = Some(klick);
                z.ziehen = Some((p, 0.0));
                z.gezogen = None;
                let Some(k) = treffer::klick(bau, &a, p) else {
                    return;
                };
                match (klick.kind(), &k) {
                    (iced::advanced::mouse::click::Kind::Double, Klick::Marke { marke, .. }) => {
                        senden(shell, SpiegelNachricht::Doppelklick(*marke));
                    }
                    _ => {
                        senden(
                            shell,
                            SpiegelNachricht::Klick {
                                klick: k,
                                erweitern: z.tasten.shift(),
                            },
                        );
                    }
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                let p = lokal(*position);
                if let Some((von, _)) = z.feld_zug {
                    z.feld_zug = Some((von, p));
                    shell.request_redraw();
                    return;
                }
                if let Some((start, weg)) = z.ziehen {
                    let d = p - start;
                    let weg = weg.max(d.x.abs() + d.y.abs());
                    z.ziehen = Some((start, weg));
                    if weg > KLICK_WEG
                        && let Some(bau) = z.bau.as_ref()
                        && let Some(m) = treffer::naechste_marke(bau, &a, p)
                        && z.gezogen != Some(m)
                    {
                        z.gezogen = Some(m);
                        senden(shell, SpiegelNachricht::Ziehen(m));
                    }
                    return;
                }
                let hover = cursor
                    .position_in(bounds)
                    .and_then(|p| treffer::zeile_bei(z.bau.as_ref()?, &a, p));
                if hover != z.hover {
                    z.hover = hover;
                    senden(shell, SpiegelNachricht::Hover(hover));
                }
                // Tooltip „ohne Lage im Foto“ folgt dem Zeiger (nur neu zeichnen, wenn er
                // zu sehen ist oder war).
                let tipp = cursor.position_in(bounds).is_some_and(|p| {
                    z.bau
                        .as_ref()
                        .is_some_and(|b| zeichnen::tooltip_bei(b, &a, p).is_some())
                });
                if tipp || z.tipp {
                    z.tipp = tipp;
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                z.ziehen = None;
                z.gezogen = None;
                if let Some((von, bis)) = z.feld_zug.take() {
                    let d = bis - von;
                    if d.x.abs() + d.y.abs() > KLICK_WEG {
                        let (x0, y0) = a.feld_zu_bruch(von.x, von.y);
                        let (x1, y1) = a.feld_zu_bruch(bis.x, bis.y);
                        shell.publish(Message::Feld(FeldNachricht::Neu(rahmen_aus(
                            [x0, y0],
                            [x1, y1],
                        ))));
                    }
                    shell.request_redraw();
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::CursorLeft) if z.hover.take().is_some() => {
                senden(shell, SpiegelNachricht::Hover(None));
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        let z = tree.state.downcast_ref::<Zustand>();
        let bounds = layout.bounds();
        match cursor.position_in(bounds) {
            Some(_) if z.tasten.alt() || z.feld_zug.is_some() => mouse::Interaction::Crosshair,
            Some(_) if z.bau.is_some() => mouse::Interaction::Text,
            _ => mouse::Interaction::default(),
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let z = tree.state.downcast_ref::<Zustand>();
        let bounds = layout.bounds();
        let a = self.abbildung(bounds.size());
        let (w, h) = (a.bild_breite * a.s, a.bild_hoehe * a.s);
        let blatt = Rectangle::new(
            Point::new(bounds.x + a.tx, bounds.y + a.ty),
            Size::new(w, h),
        );
        renderer.with_layer(bounds, |r| {
            r.fill_quad(
                renderer::Quad {
                    bounds,
                    ..renderer::Quad::default()
                },
                stil::GRUND,
            );
            r.fill_quad(
                renderer::Quad {
                    bounds: blatt,
                    border: Border {
                        color: stil::LINIE,
                        width: 1.0,
                        radius: 0.0.into(),
                    },
                    ..renderer::Quad::default()
                },
                stil::FLAECHE,
            );
        });
        if self.durchscheinen
            && let Some((handle, _, _)) = &self.offen.bild
        {
            renderer.with_layer(bounds, |r| {
                r.draw_image(
                    iced::advanced::image::Image {
                        opacity: DURCHSCHEIN,
                        filter_method: iced::advanced::image::FilterMethod::Linear,
                        ..iced::advanced::image::Image::new(handle.clone())
                    },
                    blatt,
                    bounds,
                );
                // Task 25j: dieselbe Ansicht wie im Foto – außerhalb der Seite überdeckt.
                if let Some(k) = self.offen.flaeche_sichtbar() {
                    let (x0, x1) = (blatt.x + k[0] as f32 * w, blatt.x + k[2] as f32 * w);
                    let (y0, y1) = (blatt.y + k[1] as f32 * h, blatt.y + k[3] as f32 * h);
                    let aussen = [blatt.x, blatt.y, blatt.x + w, blatt.y + h];
                    for (x, y, br, ho) in crate::foto::ohne_kasten(aussen, [x0, y0, x1, y1]) {
                        r.fill_quad(
                            renderer::Quad {
                                bounds: Rectangle::new(Point::new(x, y), Size::new(br, ho)),
                                ..renderer::Quad::default()
                            },
                            crate::foto::unterlage_farbe(),
                        );
                    }
                }
            });
        }
        let Some(bau) = z.bau.as_ref() else {
            return;
        };
        let auswahl = self.offen.spiegel_auswahl();
        let schwebend = self
            .offen
            .schreibmarke
            .as_ref()
            .and_then(|s| s.schwebend.as_ref());
        let offen = z.offen.map(|(i, _)| i);
        let welche = offen.map_or(Zeilen::Alle, Zeilen::Ohne);
        renderer.with_layer(bounds, |r| {
            // Markierung unter dem Text.
            let mut f = Frame::new(r, bounds.size());
            let unten = zeichnen::auswahlliste(bau, &a, auswahl, self.offen.spiegel_hover);
            zeichnen::malen(&mut f, bau, &a, &unten);
            let unter = f.into_geometry();
            r.with_translation(Vector::new(bounds.x, bounds.y), |r| r.draw_geometry(unter));
            // Grund und Text, gemerkt je Aufbau und Maßstab (Verschieben zeichnet nicht neu;
            // die offene Zeile steht nicht darin).
            let schluessel = Some((z.stand, a.s.to_bits(), welche));
            if z.cache_schluessel.get() != schluessel {
                z.cache.clear();
                z.cache_schluessel.set(schluessel);
            }
            let mut ac = a;
            ac.tx = CACHE_RAND;
            ac.ty = CACHE_RAND;
            let groesse = Size::new(w + 2.0 * CACHE_RAND, h + 2.0 * CACHE_RAND);
            let grund = z.cache.draw(r, groesse, |f| {
                zeichnen::malen(f, bau, &ac, &zeichnen::grundliste_von(bau, &ac, welche));
            });
            r.with_translation(
                Vector::new(bounds.x + a.tx - CACHE_RAND, bounds.y + a.ty - CACHE_RAND),
                |r| r.draw_geometry(grund),
            );
            // Die offene Zeile, die Schreibmarke und ein gezogenes Feld darüber.
            let mut f = Frame::new(r, bounds.size());
            if let Some(i) = offen {
                zeichnen::malen(
                    &mut f,
                    bau,
                    &a,
                    &zeichnen::grundliste_von(bau, &a, Zeilen::Nur(i)),
                );
            }
            zeichnen::malen(
                &mut f,
                bau,
                &a,
                &zeichnen::markenliste(bau, &a, auswahl, schwebend),
            );
            zeichnen::malen(
                &mut f,
                bau,
                &a,
                &zeichnen::zettelliste(bau, &a, &self.zettel),
            );
            if let Some((von, bis)) = z.feld_zug {
                zeichnen::malen(
                    &mut f,
                    bau,
                    &a,
                    &[zeichnen::Strich::Umriss {
                        ecken: [von, Point::new(bis.x, von.y), bis, Point::new(von.x, bis.y)],
                        farbe: stil::BLAU,
                        breite: 1.5,
                    }],
                );
            }
            let oben = f.into_geometry();
            r.with_translation(Vector::new(bounds.x, bounds.y), |r| r.draw_geometry(oben));
        });
        // Tooltip „ohne Lage im Foto“ (eigene Ebene über allem).
        if let Some(p) = cursor.position_in(bounds)
            && let Some(tipp) = zeichnen::tooltip_bei(bau, &a, p)
        {
            renderer.with_layer(bounds, |r| {
                let mut f = Frame::new(r, bounds.size());
                zeichnen::tooltip(&mut f, p, tipp, bounds.size());
                let g = f.into_geometry();
                r.with_translation(Vector::new(bounds.x, bounds.y), |r| r.draw_geometry(g));
            });
        }
    }
}

impl<'a> From<Spiegelseite<'a>> for Element<'a, Message> {
    fn from(s: Spiegelseite<'a>) -> Self {
        Element::new(s)
    }
}
