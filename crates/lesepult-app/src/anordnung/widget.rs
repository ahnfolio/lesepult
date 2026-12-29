//! Die Fläche mit Foto, Text und Reitern: legt sie nach dem [`Aufriss`], nimmt Griffe und
//! Schieber und zeigt beim Ziehen den Platz, an dem der Bereich landet.

use std::cell::Cell;

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::text::Renderer as _;
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Shell, Widget, overlay, text};
use iced::{
    Border, Color, Element, Event, Length, Pixels, Point, Rectangle, Renderer, Shadow, Size, Theme,
    Vector, keyboard, mouse, window,
};
use lesepult_kern::anordnung::{Anordnung, Bereich};

use super::{
    AnordnungNachricht as N, Aufriss, KOPF, Masse, RAND, Schieber, aufriss, geschoben, name,
    sichtbare_spalten, ziel_bei,
};
use crate::app::Message;
use gestalt::mass::wortbreite;
use gestalt::stil;

/// Ab so viel Weg ist es ein Ziehen, vorher ein Klick auf den Namen.
const WEG: f32 = 6.0;
const FUSS: usize = 3;
const MENUE: usize = 4;

#[derive(Debug, Clone, Copy)]
enum Griff {
    /// `versatz`: wo in der Fuge gegriffen wurde.
    Schieber { was: Schieber, versatz: f32 },
    Bereich {
        bereich: Bereich,
        start: Point,
        jetzt: Point,
        zieht: bool,
    },
}

#[derive(Debug, Default)]
struct Zustand {
    griff: Option<Griff>,
}

/// Kinder: Foto, Text, Reiter, Fußleiste, Menü. Was nicht da ist, ist leer.
pub struct Flaeche<'a> {
    kinder: Vec<Element<'a, Message>>,
    anordnung: &'a Anordnung,
    /// Was davon gerade zu sehen ist.
    spalten: Vec<Vec<Bereich>>,
    masse: Masse,
    menue: Option<Bereich>,
    /// Größe des Hauptfensters: Dahinter losgelassen, wird es ein eigenes Fenster.
    fenster: Size,
    fremd: Option<(Bereich, Point)>,
    merken: Option<&'a Cell<Rectangle>>,
    /// Eigenes Fenster mit nur diesem Bereich.
    allein: Option<Bereich>,
}

pub fn flaeche<'a>(
    kinder: Vec<Element<'a, Message>>,
    anordnung: &'a Anordnung,
    spalten: Vec<Vec<Bereich>>,
    masse: Masse,
) -> Flaeche<'a> {
    Flaeche {
        kinder,
        anordnung,
        spalten,
        masse,
        menue: None,
        fenster: Size::INFINITE,
        fremd: None,
        merken: None,
        allein: None,
    }
}

fn senden(shell: &mut Shell<'_, Message>, n: N) {
    shell.publish(Message::Anordnung(n));
}

impl<'a> Flaeche<'a> {
    pub fn menue(mut self, b: Option<Bereich>) -> Self {
        self.menue = b;
        self
    }

    pub fn fenster(mut self, groesse: Size) -> Self {
        self.fenster = groesse;
        self
    }

    /// Ein Bereich aus einem eigenen Fenster wird über dieses gezogen.
    pub fn fremd(mut self, zug: Option<(Bereich, Point)>) -> Self {
        self.fremd = zug;
        self
    }

    pub fn merken(mut self, wohin: &'a Cell<Rectangle>) -> Self {
        self.merken = Some(wohin);
        self
    }

    pub fn allein(mut self, b: Bereich) -> Self {
        self.allein = Some(b);
        self
    }

    fn aufriss(&self, platz: Size) -> Aufriss {
        match self.allein {
            Some(b) => Aufriss {
                bereiche: vec![(b, Rectangle::with_size(platz))],
                ..Aufriss::default()
            },
            None => aufriss(&self.spalten, &self.masse, platz),
        }
    }

    /// Bereich, dessen Zeile mit dem Griff bei `p` (in der Fläche) liegt.
    fn kopf_bei(&self, a: &Aufriss, p: Point) -> Option<Bereich> {
        let im_kopf = |r: &Rectangle| {
            let hoehe = KOPF.min(r.height);
            Rectangle {
                height: hoehe,
                ..*r
            }
            .contains(p)
        };
        a.bereiche.iter().find(|(_, r)| im_kopf(r)).map(|(b, _)| *b)
    }

    /// Wo `b` landet, wenn es bei `p` losgelassen wird; `None`, wenn sich nichts ändert.
    fn landung(&self, a: &Aufriss, b: Bereich, p: Point, platz: Size) -> Option<Rectangle> {
        let (an, seite) = ziel_bei(a, b, p)?;
        let mut neu = self.anordnung.clone();
        if !neu.stellen(b, an, seite) || neu.spalten == self.anordnung.spalten {
            return None;
        }
        let mut zu_sehen: Vec<Bereich> = self.spalten.iter().flatten().copied().collect();
        zu_sehen.push(b);
        aufriss(&sichtbare_spalten(&neu, &zu_sehen), &self.masse, platz).rechteck(b)
    }

    /// Was gerade gezogen wird und wo der Zeiger in der Fläche steht.
    fn zug(&self, tree: &Tree, ecke: Vector) -> Option<(Bereich, Point)> {
        match tree.state.downcast_ref::<Zustand>().griff {
            Some(Griff::Bereich {
                bereich,
                jetzt,
                zieht: true,
                ..
            }) => Some((bereich, jetzt - ecke)),
            _ => self.fremd.map(|(b, p)| (b, p - ecke)),
        }
    }

    /// Ereignis bei gehaltenem Griff.
    fn halten(
        &self,
        zustand: &mut Zustand,
        event: &Event,
        bounds: Rectangle,
        shell: &mut Shell<'_, Message>,
    ) {
        let ecke = bounds.position() - Point::ORIGIN;
        let Some(griff) = zustand.griff.as_mut() else {
            return;
        };
        match event {
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                match griff {
                    Griff::Schieber { was, versatz } => {
                        let p = *position - ecke;
                        let bei = match was {
                            Schieber::Spalten(_) => p.x,
                            Schieber::Hoehe(..) => p.y,
                        } - *versatz;
                        let a = self.aufriss(bounds.size());
                        let m = geschoben(&a, &self.spalten, &self.masse, *was, bei);
                        if m != self.masse {
                            senden(shell, N::Masse(m));
                        }
                    }
                    Griff::Bereich {
                        bereich,
                        start,
                        jetzt,
                        zieht,
                    } => {
                        *jetzt = *position;
                        *zieht |= start.distance(*jetzt) > WEG;
                        if *zieht && self.allein.is_some() {
                            senden(
                                shell,
                                N::ZugAussen {
                                    bereich: *bereich,
                                    punkt: *jetzt,
                                },
                            );
                        }
                        shell.request_redraw();
                    }
                }
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                let griff = *griff;
                zustand.griff = None;
                match griff {
                    Griff::Schieber { .. } => senden(shell, N::Merken),
                    Griff::Bereich {
                        bereich,
                        zieht: false,
                        ..
                    } => {
                        let auf = self.menue != Some(bereich);
                        senden(shell, N::Menue(auf.then_some(bereich)));
                    }
                    Griff::Bereich {
                        bereich,
                        start,
                        jetzt,
                        ..
                    } => self.loslassen(bereich, start, jetzt, bounds, shell),
                }
                shell.request_redraw();
                shell.capture_event();
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Escape),
                ..
            }) => {
                self.abbrechen(zustand, shell);
                shell.capture_event();
            }
            // Fokus weg oder das Loslassen kam nie an (der Schreibtisch hat übernommen).
            Event::Window(window::Event::Unfocused)
            | Event::Mouse(mouse::Event::ButtonPressed(_)) => self.abbrechen(zustand, shell),
            _ => {}
        }
    }

    fn abbrechen(&self, zustand: &mut Zustand, shell: &mut Shell<'_, Message>) {
        match zustand.griff.take() {
            Some(Griff::Schieber { .. }) => senden(shell, N::Merken),
            Some(Griff::Bereich { .. }) if self.allein.is_some() => senden(shell, N::ZugAbbrechen),
            _ => {}
        }
        shell.request_redraw();
    }

    fn loslassen(
        &self,
        bereich: Bereich,
        start: Point,
        punkt: Point,
        bounds: Rectangle,
        shell: &mut Shell<'_, Message>,
    ) {
        if self.allein.is_some() {
            let n = N::ZugAussenLos {
                bereich,
                start,
                punkt,
            };
            senden(shell, n);
            return;
        }
        let a = self.aufriss(bounds.size());
        if !Rectangle::with_size(self.fenster).contains(punkt) {
            let groesse = a.rechteck(bereich).map(|r| r.size());
            let n = N::Loesen {
                bereich,
                punkt: Some(punkt),
                groesse,
            };
            senden(shell, n);
        } else if let Some((an, seite)) =
            ziel_bei(&a, bereich, punkt - (bounds.position() - Point::ORIGIN))
        {
            senden(shell, N::Stellen { bereich, an, seite });
        }
    }
}

impl Widget<Message, Theme, Renderer> for Flaeche<'_> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Zustand>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Zustand::default())
    }

    fn children(&self) -> Vec<Tree> {
        self.kinder.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.kinder);
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let platz = limits.max();
        let a = self.aufriss(platz);
        let menue = self.menue.and_then(|b| a.rechteck(b)).map(|r| {
            // Am rechten Rand nach links gerückt, damit es ganz zu sehen ist.
            let x = (r.x + 6.0).min(platz.width - 236.0).max(0.0);
            let ecke = Point::new(x, r.y + KOPF);
            Rectangle::new(ecke, Size::new(platz.width - x, platz.height - ecke.y))
        });
        let kinder = (self.kinder.iter_mut())
            .zip(&mut tree.children)
            .enumerate()
            .map(|(i, (kind, tree))| {
                let r = match i {
                    FUSS => Some(a.fuss),
                    MENUE => menue,
                    i => a.rechteck(Bereich::ALLE[i]),
                };
                let r = r.unwrap_or_default();
                let limits = layout::Limits::new(Size::ZERO, r.size());
                (kind.as_widget_mut())
                    .layout(tree, renderer, &limits)
                    .move_to(r.position())
            })
            .collect();
        layout::Node::with_children(platz, kinder)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let bounds = layout.bounds();
        operation.container(None, bounds);
        for (s, r) in &self.aufriss(bounds.size()).schieber {
            if let Schieber::Spalten(_) = s {
                let id = if self.neben_reitern(*s) {
                    crate::inspektor::GRIFF
                } else {
                    crate::pruefen::TEILER
                };
                operation.container(Some(&id), *r + (bounds.position() - Point::ORIGIN));
            }
        }
        operation.traverse(&mut |operation| {
            for ((kind, tree), layout) in (self.kinder.iter_mut())
                .zip(&mut tree.children)
                .zip(layout.children())
            {
                (kind.as_widget_mut()).operate(tree, layout, renderer, operation);
            }
        });
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        if let Some(m) = self.merken {
            m.set(bounds);
        }
        let zustand = tree.state.downcast_mut::<Zustand>();
        if zustand.griff.is_some() {
            self.halten(zustand, event, bounds, shell);
            if shell.is_event_captured() {
                return;
            }
        }
        let gedrueckt = matches!(
            event,
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
        );
        let mut cursor = cursor;
        // Das Menü liegt über allem; daneben geklickt, geht es zu.
        if self.menue.is_some() {
            let lage = layout.child(MENUE);
            (self.kinder[MENUE].as_widget_mut()).update(
                &mut tree.children[MENUE],
                event,
                lage,
                cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            );
            if shell.is_event_captured() {
                return;
            }
            if cursor.is_over(lage.bounds()) {
                cursor = mouse::Cursor::Unavailable;
            }
        }
        if gedrueckt && let Some(p) = cursor.position_in(bounds) {
            let a = self.aufriss(bounds.size());
            let schieber = a.schieber.iter().find(|(_, r)| r.contains(p));
            let griff = if let Some((was, r)) = schieber {
                let versatz = match was {
                    Schieber::Spalten(_) => p.x - r.x,
                    Schieber::Hoehe(..) => p.y - r.y,
                };
                Some(Griff::Schieber { was: *was, versatz })
            } else {
                self.kopf_bei(&a, p).map(|bereich| {
                    let start = p + (bounds.position() - Point::ORIGIN);
                    Griff::Bereich {
                        bereich,
                        start,
                        jetzt: start,
                        zieht: false,
                    }
                })
            };
            let anderer =
                |b: Bereich| matches!(griff, Some(Griff::Bereich { bereich, .. }) if bereich == b);
            if self.menue.is_some_and(|b| !anderer(b)) {
                senden(shell, N::Menue(None));
            }
            if griff.is_some() {
                tree.state.downcast_mut::<Zustand>().griff = griff;
                shell.request_redraw();
                shell.capture_event();
                return;
            }
        }
        // Die Fußleiste zuerst: Ein Klick darauf gehört nicht dem Bereich daneben.
        for i in [FUSS, 0, 1, 2] {
            (self.kinder[i].as_widget_mut()).update(
                &mut tree.children[i],
                event,
                layout.child(i),
                cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            );
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        let form = |s: &Schieber| match s {
            Schieber::Spalten(_) => mouse::Interaction::ResizingHorizontally,
            Schieber::Hoehe(..) => mouse::Interaction::ResizingVertically,
        };
        match &tree.state.downcast_ref::<Zustand>().griff {
            Some(Griff::Schieber { was, .. }) => return form(was),
            Some(Griff::Bereich { zieht: true, .. }) => return mouse::Interaction::Grabbing,
            _ => {}
        }
        let kind = |i: usize| {
            self.kinder[i].as_widget().mouse_interaction(
                &tree.children[i],
                layout.child(i),
                cursor,
                viewport,
                renderer,
            )
        };
        if self.menue.is_some() && cursor.is_over(layout.child(MENUE).bounds()) {
            return kind(MENUE);
        }
        if let Some(p) = cursor.position_in(layout.bounds()) {
            let a = self.aufriss(layout.bounds().size());
            if let Some((s, _)) = a.schieber.iter().find(|(_, r)| r.contains(p)) {
                return form(s);
            }
            if self.kopf_bei(&a, p).is_some() {
                return mouse::Interaction::Grab;
            }
        }
        (0..MENUE).map(kind).max().unwrap_or_default()
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let ecke = bounds.position() - Point::ORIGIN;
        let a = self.aufriss(bounds.size());
        let zug = self.zug(tree, ecke);
        // Solange gezogen wird, leuchtet darunter nichts auf.
        let zeiger = if zug.is_some() {
            mouse::Cursor::Unavailable
        } else {
            cursor
        };
        let malen = |renderer: &mut Renderer, i: usize| {
            let lage = layout.child(i);
            let Some(sicht) = lage.bounds().intersection(viewport) else {
                return;
            };
            renderer.with_layer(sicht, |r| {
                self.kinder[i].as_widget().draw(
                    &tree.children[i],
                    r,
                    theme,
                    style,
                    lage,
                    zeiger,
                    &sicht,
                );
            });
        };
        for i in 0..MENUE {
            malen(renderer, i);
        }
        for (s, r) in &a.schieber {
            let (breite, hoehe) = match s {
                Schieber::Spalten(_) => (2.0, 36.0),
                Schieber::Hoehe(..) => (36.0, 2.0),
            };
            let mitte = r.center() + ecke;
            let strich = Rectangle {
                x: mitte.x - breite / 2.0,
                y: mitte.y - hoehe / 2.0,
                width: breite,
                height: hoehe,
            };
            fuellen(renderer, strich, stil::LINIE, 1.0);
        }
        if self.menue.is_some() {
            malen(renderer, MENUE);
        }
        let Some((b, p)) = zug else {
            return;
        };
        renderer.with_layer(bounds, |r| {
            if let Some(kopf) = a.rechteck(b) {
                let kopf = Rectangle {
                    height: KOPF.min(kopf.height),
                    ..kopf
                };
                let grund = Color {
                    a: 0.5,
                    ..stil::GRUND
                };
                fuellen(r, kopf + ecke, grund, 0.0);
            }
            if self.allein.is_none()
                && let Some(ziel) = self.landung(&a, b, p, bounds.size())
            {
                let farbe = Color {
                    a: 0.35,
                    ..stil::BLAU
                };
                fuellen(r, ziel + ecke, farbe, 8.0);
            }
        });
        if Rectangle::with_size(bounds.size()).contains(p) {
            renderer.with_layer(bounds, |r| schild(r, name(b), p, bounds));
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        overlay::from_children(
            &mut self.kinder,
            tree,
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

impl Flaeche<'_> {
    /// Steht neben diesem Schieber die Spalte, in der nur die Reiter sind?
    fn neben_reitern(&self, s: Schieber) -> bool {
        let nur =
            |i: usize| (self.spalten.get(i)).is_some_and(|s| s.as_slice() == [Bereich::Reiter]);
        matches!(s, Schieber::Spalten(i) if nur(i) || nur(i + 1))
    }
}

fn fuellen(r: &mut Renderer, wo: Rectangle, farbe: Color, rund: f32) {
    let quad = renderer::Quad {
        bounds: wo,
        border: iced::border::rounded(rund),
        ..renderer::Quad::default()
    };
    r.fill_quad(quad, farbe);
}

/// Der Name des gezogenen Bereichs neben dem Zeiger, ganz in der Fläche.
fn schild(r: &mut Renderer, name: &str, p: Point, bounds: Rectangle) {
    const HOEHE: f32 = 28.0;
    let breite = wortbreite(name, 14.0) * 1.08 + 24.0;
    let x = (p.x + 14.0).min(bounds.width - breite - 6.0).max(0.0);
    let y = (p.y + 14.0).min(bounds.height - HOEHE - 6.0).max(0.0);
    let wo = Rectangle {
        x: bounds.x + x,
        y: bounds.y + y,
        width: breite,
        height: HOEHE,
    };
    let quad = renderer::Quad {
        bounds: wo,
        border: Border::default().rounded(8.0),
        shadow: Shadow {
            color: Color::BLACK.scale_alpha(0.3),
            offset: Vector::new(0.0, 4.0),
            blur_radius: 12.0,
        },
        ..renderer::Quad::default()
    };
    r.fill_quad(quad, stil::BLAU);
    r.fill_text(
        text::Text {
            content: name.to_owned(),
            bounds: wo.size(),
            size: Pixels(14.0),
            line_height: text::LineHeight::default(),
            font: stil::SANS_HALBFETT,
            align_x: text::Alignment::Center,
            align_y: iced::alignment::Vertical::Center,
            shaping: text::Shaping::default(),
            wrapping: text::Wrapping::None,
        },
        wo.center(),
        stil::FLAECHE,
        wo,
    );
}

impl<'a> From<Flaeche<'a>> for Element<'a, Message> {
    fn from(f: Flaeche<'a>) -> Self {
        Element::new(f)
    }
}

/// Damit die Fuge zwischen Griff und Rand überall gleich breit bleibt.
const _: () = assert!(RAND == crate::pruefen::INSPEKTOR_ABSTAND);
