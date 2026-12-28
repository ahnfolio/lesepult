//! Farben, Schriften und Stile, wie in der Hausgeschichte.

use iced::widget::{button, container, text, text_input};
use iced::{Background, Border, Color, Font, Shadow, Theme, Vector, font};

/// Farbe aus einem Hexwert `0xRRGGBB`.
pub const fn rgb(hex: u32) -> Color {
    Color::from_rgb(
        ((hex >> 16) & 0xff) as f32 / 255.0,
        ((hex >> 8) & 0xff) as f32 / 255.0,
        (hex & 0xff) as f32 / 255.0,
    )
}

pub const GRUND: Color = rgb(0xF4F5F2);
pub const GRUND_HELL: Color = rgb(0xFAFBF9);
pub const LEISTE: Color = rgb(0xEEF1ED);
pub const FLAECHE: Color = rgb(0xFFFFFF);
pub const TINTE: Color = rgb(0x1E2624);
pub const TEXT2: Color = rgb(0x3B4643);
pub const GEDAEMPFT: Color = rgb(0x5A6561);
pub const LINIE: Color = rgb(0xDDE1DC);
pub const LINIE_HELL: Color = rgb(0xEEF0EC);
pub const RAND: Color = rgb(0xC9D0C9);
pub const BLAU: Color = rgb(0x2F5D73);
pub const BLAU_DUNKEL: Color = rgb(0x1F4252);
pub const HELLBLAU: Color = rgb(0xDCE6EA);
pub const BLAU_GRUND: Color = rgb(0xF1F6F8);
pub const BALKEN: Color = rgb(0xC9D8DF);
pub const BERNSTEIN: Color = rgb(0x6B4A00);
pub const BERNSTEIN_GRUND: Color = rgb(0xF6E7C1);
pub const BERNSTEIN_PUNKT: Color = rgb(0xC8962A);
pub const MARKIERT: Color = rgb(0xFFF1C9);
pub const ROT: Color = rgb(0xA54A3E);
pub const GRUEN: Color = rgb(0x2D5A3D);
pub const SCHWEBE: Color = rgb(0xE6EAE5);
/// Wasser auf der Karte: ein blasses Blau aus der Familie von HELLBLAU
pub const WASSER: Color = rgb(0xCFDFE6);
/// Violett für Stellen, die der Prüfer als unsicher kennzeichnet
pub const VIOLETT: Color = rgb(0x5B4A8A);
pub const VIOLETT_GRUND: Color = rgb(0xEEEAF6);
/// Fehlermeldung: Grund und Schrift
pub const FEHLER_GRUND: Color = rgb(0xFBE3DF);
pub const FEHLER_TEXT: Color = rgb(0x7A2418);

pub const SANS: Font = Font::with_name("IBM Plex Sans");
pub const SANS_MITTEL: Font = Font {
    weight: font::Weight::Medium,
    ..SANS
};
pub const SANS_HALBFETT: Font = Font {
    weight: font::Weight::Semibold,
    ..SANS
};
pub const MONO: Font = Font::with_name("IBM Plex Mono");

/// Die eingebetteten Schriften (SIL Open Font License, siehe `assets/fonts/OFL.txt`).
pub const SCHRIFTEN: [&[u8]; 4] = [
    include_bytes!("../assets/fonts/IBMPlexSans-Regular.ttf"),
    include_bytes!("../assets/fonts/IBMPlexSans-Medium.ttf"),
    include_bytes!("../assets/fonts/IBMPlexSans-SemiBold.ttf"),
    include_bytes!("../assets/fonts/IBMPlexMono-Regular.ttf"),
];

pub fn rand(farbe: Color, breite: f32, radius: f32) -> Border {
    Border {
        color: farbe,
        width: breite,
        radius: radius.into(),
    }
}

// ---------- Flächen ----------

pub fn grund(_: &Theme) -> container::Style {
    container::Style {
        background: Some(GRUND.into()),
        text_color: Some(TINTE),
        ..Default::default()
    }
}

/// Fortschrittsbalken in den Farben der App.
pub fn fortschritt(_: &Theme) -> iced::widget::progress_bar::Style {
    iced::widget::progress_bar::Style {
        background: RAND.into(),
        bar: BLAU.into(),
        border: iced::border::rounded(3),
    }
}

pub fn grund_hell(_: &Theme) -> container::Style {
    container::Style {
        background: Some(GRUND_HELL.into()),
        text_color: Some(TINTE),
        ..Default::default()
    }
}

pub fn leiste(_: &Theme) -> container::Style {
    container::Style {
        background: Some(LEISTE.into()),
        text_color: Some(TINTE),
        ..Default::default()
    }
}

pub fn weiss(_: &Theme) -> container::Style {
    container::Style {
        background: Some(FLAECHE.into()),
        text_color: Some(TINTE),
        ..Default::default()
    }
}

pub fn karte(_: &Theme) -> container::Style {
    container::Style {
        background: Some(FLAECHE.into()),
        border: rand(LINIE, 1.0, 10.0),
        text_color: Some(TINTE),
        ..Default::default()
    }
}

/// Grund der Reiter oben in einer [`karte`].
pub fn reiter_leiste(_: &Theme) -> container::Style {
    container::Style {
        background: Some(GRUND_HELL.into()),
        border: iced::border::rounded(iced::border::top(9.0)),
        ..Default::default()
    }
}

/// Strich unter dem offenen Reiter.
pub fn reiter_strich(_: &Theme) -> container::Style {
    container::Style::default().background(BLAU)
}

/// Kleine Zahl an einem Symbol (offene Stellen).
pub fn zahl(_: &Theme) -> container::Style {
    container::Style {
        background: Some(BERNSTEIN_GRUND.into()),
        border: iced::border::rounded(8.0),
        ..Default::default()
    }
}

/// Karte in einer Auswahlliste; die gewählte mit blauem Rand.
pub fn auswahl_karte(aktiv: bool) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(if aktiv { BLAU_GRUND } else { FLAECHE }.into()),
        border: rand(if aktiv { BLAU } else { LINIE }, 1.0, 8.0),
        text_color: Some(TINTE),
        ..Default::default()
    }
}

/// Hervorgehobener Hinweis (etwa die Einschätzung eines Paares).
pub fn hinweis_band(_: &Theme) -> container::Style {
    container::Style {
        background: Some(BLAU_GRUND.into()),
        border: rand(HELLBLAU, 1.0, 8.0),
        text_color: Some(TINTE),
        ..Default::default()
    }
}

pub fn menue(_: &Theme) -> container::Style {
    container::Style {
        background: Some(FLAECHE.into()),
        border: rand(RAND, 1.0, 10.0),
        shadow: Shadow {
            color: Color { a: 0.18, ..TINTE },
            offset: Vector::new(0.0, 8.0),
            blur_radius: 24.0,
        },
        text_color: Some(TINTE),
        ..Default::default()
    }
}

pub fn pruefen_marke(_: &Theme) -> container::Style {
    container::Style {
        background: Some(BERNSTEIN_GRUND.into()),
        border: rand(BERNSTEIN_GRUND, 0.0, 4.0),
        text_color: Some(BERNSTEIN),
        ..Default::default()
    }
}

pub fn markiert(_: &Theme) -> container::Style {
    container::Style {
        background: Some(MARKIERT.into()),
        text_color: Some(TINTE),
        ..Default::default()
    }
}

/// Stelle, die der Prüfer als unsicher kennzeichnet (violett).
pub fn unsicher_pruefer(_: &Theme) -> container::Style {
    container::Style {
        background: Some(VIOLETT_GRUND.into()),
        border: rand(VIOLETT, 1.0, 4.0),
        text_color: Some(TINTE),
        ..Default::default()
    }
}

/// Tooltip: wie `menue`; den Innenabstand setzt der Aufrufer am Container.
pub fn tooltip(t: &Theme) -> container::Style {
    menue(t)
}

pub fn trenner(_: &Theme) -> container::Style {
    container::Style {
        background: Some(LINIE.into()),
        ..Default::default()
    }
}

pub fn meldung(fehler: bool) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(if fehler { FEHLER_GRUND } else { HELLBLAU }.into()),
        text_color: Some(if fehler { FEHLER_TEXT } else { BLAU_DUNKEL }),
        ..Default::default()
    }
}

// ---------- Knöpfe ----------

fn knopf_basis(hg: Color, schrift: Color, randfarbe: Color, radius: f32) -> button::Style {
    button::Style {
        background: Some(Background::Color(hg)),
        text_color: schrift,
        border: rand(randfarbe, 1.0, radius),
        shadow: Shadow::default(),
        snap: true,
    }
}

/// Weißer Knopf mit Rand.
pub fn knopf(_: &Theme, s: button::Status) -> button::Style {
    match s {
        button::Status::Hovered => knopf_basis(BLAU_GRUND, TINTE, BLAU, 6.0),
        button::Status::Disabled => knopf_basis(FLAECHE, Color { a: 0.45, ..TINTE }, LINIE, 6.0),
        _ => knopf_basis(FLAECHE, TINTE, RAND, 6.0),
    }
}

/// Weißer Knopf mit Rand, der an (hellblau) oder aus ist (etwa „Kontrast“).
pub fn knopf_an(an: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |t, s| {
        if an {
            knopf_basis(HELLBLAU, BLAU_DUNKEL, BLAU, 6.0)
        } else {
            knopf(t, s)
        }
    }
}

/// Runder weißer Knopf mit Rand (Blättern in der Fußleiste).
pub fn rund(t: &Theme, s: button::Status) -> button::Style {
    let mut st = knopf(t, s);
    st.border.radius = 999.0.into();
    if !matches!(s, button::Status::Disabled) {
        st.text_color = BLAU;
    }
    st
}

/// Blauer Hauptknopf.
pub fn knopf_primaer(_: &Theme, s: button::Status) -> button::Style {
    match s {
        button::Status::Hovered | button::Status::Pressed => {
            knopf_basis(BLAU_DUNKEL, FLAECHE, BLAU_DUNKEL, 6.0)
        }
        button::Status::Disabled => knopf_basis(
            Color { a: 0.5, ..BLAU },
            FLAECHE,
            Color { a: 0.0, ..BLAU },
            6.0,
        ),
        _ => knopf_basis(BLAU, FLAECHE, BLAU, 6.0),
    }
}

/// Flacher Knopf ohne Rand (Menüs, Werkzeuge, Leisten).
pub fn flach(_: &Theme, s: button::Status) -> button::Style {
    let hg = match s {
        button::Status::Hovered | button::Status::Pressed => SCHWEBE,
        _ => Color::TRANSPARENT,
    };
    let schrift = if matches!(s, button::Status::Disabled) {
        Color { a: 0.4, ..TINTE }
    } else {
        TINTE
    };
    knopf_basis(hg, schrift, Color::TRANSPARENT, 6.0)
}

/// Flacher Knopf, der als ausgewählt hervorgehoben ist.
pub fn flach_aktiv(_: &Theme, _: button::Status) -> button::Style {
    knopf_basis(HELLBLAU, BLAU_DUNKEL, Color::TRANSPARENT, 6.0)
}

/// Tab in der Anwendungsleiste.
pub fn tab(aktiv: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, s| {
        let mut st = if aktiv {
            knopf_basis(FLAECHE, TINTE, LINIE, 7.0)
        } else if matches!(s, button::Status::Hovered) {
            knopf_basis(SCHWEBE, TEXT2, Color::TRANSPARENT, 7.0)
        } else {
            knopf_basis(Color::TRANSPARENT, TEXT2, Color::TRANSPARENT, 7.0)
        };
        st.border.radius = iced::border::Radius {
            top_left: 7.0,
            top_right: 7.0,
            bottom_right: 0.0,
            bottom_left: 0.0,
        };
        st
    }
}

/// Runde Auswahl („Chip“), z. B. Filter oder Namen.
pub fn chip(aktiv: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, s| match (aktiv, s) {
        (true, _) => knopf_basis(BLAU, FLAECHE, BLAU, 14.0),
        (false, button::Status::Hovered) => knopf_basis(BLAU_GRUND, TINTE, BLAU, 14.0),
        _ => knopf_basis(FLAECHE, TINTE, rgb(0xD3D9D3), 14.0),
    }
}

/// Filter-Chip (hellblau statt voll blau, wenn aktiv).
pub fn filter(aktiv: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, s| match (aktiv, s) {
        (true, _) => knopf_basis(HELLBLAU, BLAU_DUNKEL, BLAU, 14.0),
        (false, button::Status::Hovered) => knopf_basis(BLAU_GRUND, TINTE, BLAU, 14.0),
        _ => knopf_basis(FLAECHE, TINTE, rgb(0xD3D9D3), 14.0),
    }
}

/// Große Kachel auf der Startseite.
pub fn kachel(hervor: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, s| {
        let mut st = match (hervor, s) {
            (true, _) => knopf_basis(BLAU_GRUND, TINTE, BLAU, 12.0),
            (false, button::Status::Hovered) => knopf_basis(FLAECHE, TINTE, BLAU, 12.0),
            (false, button::Status::Disabled) => {
                knopf_basis(GRUND_HELL, Color { a: 0.5, ..TINTE }, LINIE, 12.0)
            }
            _ => knopf_basis(FLAECHE, TINTE, LINIE, 12.0),
        };
        if hervor {
            st.border.width = 2.0;
        }
        st
    }
}

/// Zeile in einer Liste (Fundstellen, Warteschlange, Quellen).
pub fn zeile(aktiv: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, s| match (aktiv, s) {
        (true, _) => knopf_basis(HELLBLAU, TINTE, Color::TRANSPARENT, 0.0),
        (false, button::Status::Hovered) => {
            knopf_basis(rgb(0xEEF1ED), TINTE, Color::TRANSPARENT, 0.0)
        }
        _ => knopf_basis(Color::TRANSPARENT, TINTE, Color::TRANSPARENT, 0.0),
    }
}

/// Karte als Knopf (Quellenliste, Fundstellen).
pub fn karten_knopf(aktiv: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, s| match (aktiv, s) {
        (true, _) => knopf_basis(FLAECHE, TINTE, BLAU, 8.0),
        (false, button::Status::Hovered) => knopf_basis(BLAU_GRUND, TINTE, BLAU, 8.0),
        _ => knopf_basis(FLAECHE, TINTE, LINIE, 8.0),
    }
}

/// Knopf über dem Foto (Ausschnitte der Fundstellen): weiß, fast deckend.
/// `aktiv` (etwa Kontrast an) blau wie „gekoppelt“ im Entwurf.
pub fn foto_knopf(aktiv: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, s| match (aktiv, s) {
        (true, _) => knopf_basis(BLAU, FLAECHE, Color::TRANSPARENT, 6.0),
        (false, button::Status::Hovered | button::Status::Pressed) => {
            knopf_basis(FLAECHE, TINTE, Color::TRANSPARENT, 6.0)
        }
        (false, button::Status::Disabled) => knopf_basis(
            Color { a: 0.7, ..FLAECHE },
            Color { a: 0.45, ..TINTE },
            Color::TRANSPARENT,
            6.0,
        ),
        _ => knopf_basis(Color { a: 0.92, ..FLAECHE }, TINTE, Color::TRANSPARENT, 6.0),
    }
}

/// Anzeige neben Knöpfen mit Rand (Zoomstufe in der Fußleiste).
pub fn anzeige(_: &Theme) -> container::Style {
    container::Style {
        background: Some(FLAECHE.into()),
        border: rand(RAND, 1.0, 6.0),
        text_color: Some(TINTE),
        ..Default::default()
    }
}

/// Schild über dem Foto (Leiste einer Erkennung): weiß, fast deckend.
pub fn foto_schild(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Color { a: 0.92, ..FLAECHE }.into()),
        border: rand(Color::TRANSPARENT, 0.0, 6.0),
        text_color: Some(TINTE),
        ..Default::default()
    }
}

/// Feld des Fotos: dunkler Grund, runde Ecken (Entwurf „Prüfen“).
pub fn foto_feld(_: &Theme) -> container::Style {
    container::Style {
        background: Some(rgb(0x2B2F2D).into()),
        border: rand(Color::TRANSPARENT, 0.0, 8.0),
        text_color: Some(FLAECHE),
        ..Default::default()
    }
}

/// Prüfzähler in der Werkzeugleiste.
pub fn pruef_knopf(_: &Theme, s: button::Status) -> button::Style {
    let hg = if matches!(s, button::Status::Hovered) {
        rgb(0xEFD9A0)
    } else {
        BERNSTEIN_GRUND
    };
    knopf_basis(hg, BERNSTEIN, Color::TRANSPARENT, 6.0)
}

// ---------- Eingabe ----------

pub fn suchfeld(_: &Theme, s: text_input::Status) -> text_input::Style {
    let randfarbe = if matches!(s, text_input::Status::Focused { .. }) {
        BLAU
    } else {
        RAND
    };
    text_input::Style {
        background: Background::Color(GRUND),
        border: rand(randfarbe, 1.0, 8.0),
        icon: GEDAEMPFT,
        placeholder: GEDAEMPFT,
        value: TINTE,
        selection: HELLBLAU,
    }
}

pub fn feld(_: &Theme, s: text_input::Status) -> text_input::Style {
    let randfarbe = if matches!(s, text_input::Status::Focused { .. }) {
        BLAU
    } else {
        RAND
    };
    text_input::Style {
        background: Background::Color(FLAECHE),
        border: rand(randfarbe, 1.0, 6.0),
        icon: GEDAEMPFT,
        placeholder: GEDAEMPFT,
        value: TINTE,
        selection: HELLBLAU,
    }
}

/// Auswahlliste im Stil der Eingabefelder.
pub fn auswahl(_: &Theme, s: iced::widget::pick_list::Status) -> iced::widget::pick_list::Style {
    use iced::widget::pick_list::Status;
    let randfarbe = match s {
        Status::Active => RAND,
        Status::Hovered | Status::Opened { .. } => BLAU,
    };
    iced::widget::pick_list::Style {
        text_color: TINTE,
        placeholder_color: GEDAEMPFT,
        handle_color: TEXT2,
        background: Background::Color(FLAECHE),
        border: rand(randfarbe, 1.0, 6.0),
    }
}

/// Kästchen zum Ankreuzen im App-Blau.
pub fn kaestchen(_: &Theme, s: iced::widget::checkbox::Status) -> iced::widget::checkbox::Style {
    use iced::widget::checkbox::Status;
    let an = match s {
        Status::Active { is_checked }
        | Status::Hovered { is_checked }
        | Status::Disabled { is_checked } => is_checked,
    };
    let hover = matches!(s, Status::Hovered { .. });
    iced::widget::checkbox::Style {
        background: Background::Color(if an { BLAU } else { FLAECHE }),
        icon_color: FLAECHE,
        border: rand(if an || hover { BLAU } else { RAND }, 1.0, 4.0),
        text_color: Some(TINTE),
    }
}

// ---------- Text ----------

pub fn gedaempft(_: &Theme) -> text::Style {
    text::Style {
        color: Some(GEDAEMPFT),
    }
}

pub fn text2(_: &Theme) -> text::Style {
    text::Style { color: Some(TEXT2) }
}

pub fn bernstein(_: &Theme) -> text::Style {
    text::Style {
        color: Some(BERNSTEIN),
    }
}

pub fn violett(_: &Theme) -> text::Style {
    text::Style {
        color: Some(VIOLETT),
    }
}

/// Schalter (Toggler): an `BLAU`, aus `RAND`; gesperrt (nur Anzeige) blasser, an
/// `BALKEN`.
pub fn schalter(_: &Theme, s: iced::widget::toggler::Status) -> iced::widget::toggler::Style {
    use iced::widget::toggler::Status;
    let (grund, knopf) = match s {
        Status::Active { is_toggled: true } => (BLAU, FLAECHE),
        Status::Hovered { is_toggled: true } => (BLAU_DUNKEL, FLAECHE),
        Status::Active { is_toggled: false } => (RAND, FLAECHE),
        Status::Hovered { is_toggled: false } => (GEDAEMPFT, FLAECHE),
        Status::Disabled { is_toggled: true } => (BALKEN, GRUND_HELL),
        Status::Disabled { is_toggled: false } => (LINIE, GRUND_HELL),
    };
    iced::widget::toggler::Style {
        background: grund.into(),
        background_border_width: 0.0,
        background_border_color: Color::TRANSPARENT,
        foreground: knopf.into(),
        foreground_border_width: 0.0,
        foreground_border_color: Color::TRANSPARENT,
        text_color: None,
        border_radius: None,
        padding_ratio: 0.1,
    }
}
