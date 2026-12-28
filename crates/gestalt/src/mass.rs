//! Gemessene Textbreiten in der Schrift der Apps, für Leisten, aus denen nichts fallen darf.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Once;

use iced::advanced::graphics::text::{Paragraph, font_system};
use iced::advanced::text::{Alignment, LineHeight, Paragraph as _, Shaping, Wrapping};
use iced::alignment::Vertical;
use iced::{Pixels, Size};

use crate::stil;

/// Lädt die eingebetteten Schriften in die Textschicht (für Messungen ohne Fenster, etwa
/// in Tests; die App lädt sie über ihre Einstellungen).
pub fn schriften_laden() {
    static EINMAL: Once = Once::new();
    EINMAL.call_once(|| {
        let mut fs = font_system().write().expect("Schriften");
        for s in stil::SCHRIFTEN {
            fs.load_font(std::borrow::Cow::Borrowed(s));
        }
    });
}

/// Breite von `text` in [`stil::SANS`] bei `groesse`.
pub fn textbreite(text: &str, groesse: f32) -> f32 {
    Paragraph::with_text(iced::advanced::Text {
        content: text,
        bounds: Size::INFINITE,
        size: Pixels(groesse),
        line_height: LineHeight::default(),
        font: stil::SANS,
        align_x: Alignment::Left,
        align_y: Vertical::Top,
        shaping: Shaping::Advanced,
        wrapping: Wrapping::None,
    })
    .min_width()
}

/// Breite von `wort` in der Schrift der App bei `groesse` (gemessen und gemerkt).
pub fn wortbreite(wort: &str, groesse: f32) -> f32 {
    thread_local! {
        static MASS: RefCell<HashMap<String, f32>> = RefCell::default();
    }
    const GROB: f32 = 100.0;
    let je = MASS.with(|m| {
        if let Some(b) = m.borrow().get(wort) {
            return *b;
        }
        schriften_laden();
        let b = textbreite(wort, GROB);
        m.borrow_mut().insert(wort.to_owned(), b);
        b
    });
    je / GROB * groesse
}

/// `s` in Größe `groesse` auf höchstens `breite` Punkte gekürzt, dann mit „…“ am Ende.
pub fn kuerzen(s: &str, groesse: f32, breite: f32) -> String {
    let passt = |s: &str| textbreite(s, groesse) <= breite;
    if passt(s) {
        return s.to_owned();
    }
    let zeichen: Vec<char> = s.chars().collect();
    // so viele Zeichen, wie gerade noch passen (Halbierung)
    let (mut von, mut bis) = (0, zeichen.len());
    while von + 1 < bis {
        let m = (von + bis) / 2;
        let probe: String = zeichen[..m].iter().chain(['…'].iter()).collect();
        if passt(&probe) {
            von = m;
        } else {
            bis = m;
        }
    }
    let kurz: String = zeichen[..von].iter().collect();
    format!("{}…", kurz.trim_end())
}
