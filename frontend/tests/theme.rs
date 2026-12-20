//! Stories F1 and F14: the design tokens.

use codez_app::{
    preferences::{GlassTint, ThemeChoice},
    theme::{
        Colors, is_dark, motion, radius,
        tokens::{self, Glass, text_size},
    },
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
    // Neutral greys, and the shell darker than the page.
    assert_eq!(dark.shell, hex(0x141414));
    assert_eq!(dark.sheet, hex(0x1E1E1E));
    assert_eq!(dark.group, hex(0x232323));
    assert_eq!(dark.fill, hex(0x2C2C2C));
    assert_eq!(dark.line, hex(0x2F2F2F));
    assert_eq!(dark.ink, hex(0xECECEC));
    assert_eq!(dark.faint, hex(0x5E5E5E));
    assert_eq!(dark.accent, hex(0x5AA2FF));
    // The composer keeps the colours it had.
    let composer = [dark.composer, dark.composer_edge, dark.composer_hint, dark.composer_text];
    assert_eq!(composer, [0x1F1F21, 0x3A3A3D, 0xA1A1A6, 0xF2F2F3].map(hex));

    assert_eq!([text_size::DISPLAY, text_size::TITLE, text_size::HEADING], [44.0, 28.0, 17.0]);
    assert_eq!([text_size::READING, text_size::UI, text_size::CAPTION], [15.5, 13.5, 12.5]);
    assert_eq!(text_size::COMPOSER, 15.0);
    assert_eq!([radius::ROW, radius::GROUP, radius::COMPOSER], [px(8.0), px(14.0), px(22.0)]);
}

#[test]
fn glass_lets_the_desktop_through_but_not_through_the_page() {
    let alpha = |color: Hsla| (color.a * 100.0).round() / 100.0;
    for is_dark in [false, true] {
        let (opaque, glass) = (Colors::of(is_dark, None), Colors::of(is_dark, Some(Glass::default())));
        assert_eq!(opaque, if is_dark { Colors::dark() } else { Colors::light() }, "off: as before");
        assert_eq!(
            [opaque.shell.a, opaque.sheet.a, opaque.panel.a, opaque.selected_row.a],
            [1.0, 1.0, 1.0, 0.0]
        );
        // The panel has the colour of the page while the window is opaque.
        assert_eq!(opaque.panel, opaque.sheet);
        assert_eq!(alpha(glass.sheet), 0.93, "the page stays nearly solid for reading");
        assert_eq!(glass.card, opaque.card, "menus and dialogs stay opaque");
        assert_eq!(glass.composer, opaque.composer);
        assert_eq!(tokens::solid(glass.shell).a, 1.0);
    }
    let dark = Colors::of(true, Some(Glass::default()));
    assert_eq!(tokens::solid(dark.shell), hex(0x0E0E0E));
    assert_eq!([alpha(dark.shell), alpha(dark.panel), alpha(dark.selected_row)], [0.5, 0.58, 0.1]);
    assert_eq!(tokens::solid(dark.panel), hex(0x181818));
    assert_eq!(alpha(dark.on_shell), 0.08, "the search field");
    let light = Colors::of(false, Some(Glass::default()));
    assert_eq!(tokens::solid(light.shell), hex(0xF6F6F4));
    assert_eq!([alpha(light.shell), alpha(light.panel)], [0.6, 0.62]);
    assert!(light.selected_row.l == 0.0 && light.selected_row.a > 0.0, "dark on the light glass");
}

#[test]
fn more_transparent_glass_shows_more_of_the_desktop_but_never_through_the_page() {
    let alpha = |color: Hsla| (color.a * 100.0).round() / 100.0;
    let with = |is_dark: bool, transparency: f32| {
        Colors::of(is_dark, Some(Glass { transparency, tint: GlassTint::Neutral }))
    };
    assert_eq!(Glass::default().transparency, 50.0, "50 is the look glass was made with");
    for is_dark in [false, true] {
        let steps: Vec<_> = (0..=20).map(|step| with(is_dark, step as f32 * 5.0)).collect();
        for pair in steps.windows(2) {
            assert!(pair[0].shell.a > pair[1].shell.a && pair[0].panel.a > pair[1].panel.a);
        }
        for colors in &steps {
            assert_eq!(alpha(colors.sheet), 0.93, "the chat stays nearly solid");
            assert!(colors.panel.a >= colors.shell.a, "the panel holds its text better than the shell");
            assert!(colors.shell.a >= 0.3, "never so clear that the sidebar cannot be read");
        }
        assert!(steps[0].shell.a > 0.9, "0 is nearly solid");
    }
    let alphas = |is_dark: bool| {
        [0.0, 50.0, 100.0].map(|transparency| {
            let (shell, panel) = Glass { transparency, tint: GlassTint::Neutral }.alphas(is_dark);
            ((shell * 100.0).round() / 100.0, (panel * 100.0).round() / 100.0)
        })
    };
    assert_eq!(alphas(true), [(0.92, 0.94), (0.5, 0.58), (0.3, 0.4)]);
    assert_eq!(alphas(false), [(0.94, 0.95), (0.6, 0.62), (0.38, 0.44)]);
    assert_eq!(with(true, 25.0).shell.a, (0.92 + 0.5) / 2.0, "a straight line between the marks");
    assert_eq!(with(true, 500.0), with(true, 100.0), "out of range: kept in");
}

#[test]
fn the_tint_gives_the_glass_a_slight_hue() {
    let with = |is_dark: bool, tint: GlassTint| Colors::of(is_dark, Some(Glass { transparency: 50.0, tint }));
    for is_dark in [false, true] {
        let [neutral, warm, cool] =
            [GlassTint::Neutral, GlassTint::Warm, GlassTint::Cool].map(|tint| with(is_dark, tint));
        assert_eq!(neutral, Colors::of(is_dark, Some(Glass::default())), "neutral: as before");
        for tinted in [&warm, &cool] {
            for (color, grey) in [(tinted.shell, neutral.shell), (tinted.panel, neutral.panel)] {
                assert!((color.l - grey.l).abs() < 1e-6 && color.a == grey.a, "only the hue changes");
                assert!(color.s > 0.0 && color.s <= 0.3, "slight");
            }
            assert_eq!(tinted.sheet, neutral.sheet, "the page keeps its colour");
            assert_eq!(tinted.card, neutral.card);
        }
        assert!(warm.shell.h < 0.15, "warm is orange");
        assert!((0.5..0.7).contains(&cool.shell.h), "cool is blue");
    }
    assert_eq!(tokens::tinted(hex(0x0E0E0E), GlassTint::Neutral), hex(0x0E0E0E));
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
