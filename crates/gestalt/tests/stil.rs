use gestalt::stil::*;
use iced::Theme;
use iced::widget::button;

#[test]
fn farben_wie_hausgeschichte() {
    assert_eq!(rgb(0x2F5D73), BLAU);
    assert_eq!(BERNSTEIN_GRUND, rgb(0xF6E7C1));
    assert_eq!(VIOLETT, rgb(0x5B4A8A));
}

#[test]
fn schriften_eingebettet() {
    for schrift in SCHRIFTEN {
        assert_eq!(&schrift[..4], &[0, 1, 0, 0]);
    }
}

#[test]
fn knopf_hover_blau() {
    let st = knopf(&Theme::Light, button::Status::Hovered);
    assert_eq!(st.border.color, BLAU);
}
