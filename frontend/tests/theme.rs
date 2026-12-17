//! Stories F1 and F14: the design tokens.

use codez_app::{
    preferences::ThemeChoice,
    theme::{Colors, is_dark, motion, radius, tokens::text_size},
};
use gpui_kit::{Hsla, WindowAppearance, px, rgb};

fn hex(color: u32) -> Hsla {
    rgb(color).into()
}

#[test]
fn theme_matches_the_design_tokens() {
    let light = Colors::light();
    for (color, expected) in [
        (light.shell, 0xEEECE8),
        (light.sheet, 0xFFFFFF),
        (light.group, 0xF7F6F3),
        (light.fill, 0xF2F1EE),
        (light.line, 0xE5E3DF),
        (light.ink, 0x1D1D1F),
        (light.secondary, 0x6E6E73),
        (light.accent, 0x0A66D8),
        (light.working, 0xE08A00),
        (light.done, 0x1F9D55),
        (light.stop, 0xD13438),
        (light.ember, 0xF2542D),
    ] {
        assert_eq!(color, hex(expected), "{expected:06X}");
    }

    let dark = Colors::dark();
    assert_eq!(dark.shell, hex(0x151516));
    assert_eq!(dark.sheet, hex(0x1F1F21));
    assert_eq!(dark.fill, hex(0x2C2C2F));
    assert_eq!(dark.accent, hex(0x5AA2FF));

    assert_eq!([text_size::DISPLAY, text_size::TITLE, text_size::HEADING], [32.0, 28.0, 17.0]);
    assert_eq!([text_size::READING, text_size::UI, text_size::CAPTION], [15.0, 13.5, 12.5]);
    assert_eq!([radius::ROW, radius::GROUP, radius::COMPOSER], [px(8.0), px(14.0), px(22.0)]);
}

#[test]
fn system_theme_follows_windows() {
    assert!(is_dark(ThemeChoice::System, WindowAppearance::Dark));
    assert!(!is_dark(ThemeChoice::System, WindowAppearance::Light));
    assert!(!is_dark(ThemeChoice::Light, WindowAppearance::Dark));
}

#[test]
fn motion_tokens_match_the_design() {
    let durations = [motion::QUICK, motion::STANDARD, motion::GENTLE, motion::PAYOFF];
    assert_eq!(durations.map(|duration| duration.as_millis()), [120, 200, 320, 360]);
    assert_eq!(motion::EASE, [0.2, 0.0, 0.0, 1.0]);
    assert_eq!(motion::SPRING, [0.34, 1.56, 0.64, 1.0]);

    for curve in [motion::ease, motion::spring] {
        assert!(curve(0.0).abs() < 0.01);
        assert_eq!(curve(1.0), 1.0);
    }
    assert!(motion::ease(0.5) > 0.7, "it starts fast");
    assert!(motion::spring(0.7) > 1.0, "only the spring goes too far");
}
