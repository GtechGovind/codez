//! The look of the app: one global [`Theme`], light or dark.

pub mod code;
pub mod mermaid;
pub mod motion;
pub mod tokens;

use gpui_kit::{App, Global, Hsla, Pixels, Rgba, WindowAppearance, component, px};

use crate::preferences::{Preferences, ThemeChoice};
pub use tokens::{Colors, TextStyles, radius};

pub struct Theme {
    pub colors: Colors,
    pub is_dark: bool,
}

impl Global for Theme {}

/// The colours of the current theme.
pub fn colors(cx: &App) -> &Colors {
    &cx.global::<Theme>().colors
}

/// From one colour at 0 to another at 1. Not in HSL, because that goes through other colours.
pub fn mix(from: Hsla, to: Hsla, t: f32) -> Hsla {
    let between = |from: f32, to: f32| from + (to - from) * t;
    let (from, to) = (Rgba::from(from), Rgba::from(to));
    let (r, g, b) = (between(from.r, to.r), between(from.g, to.g), between(from.b, to.b));
    Rgba { r, g, b, a: between(from.a, to.a) }.into()
}

/// Shows the chosen theme and text size in the whole app, also in GPUI Kit's controls.
pub fn apply(preferences: &Preferences, cx: &mut App) {
    let is_dark = is_dark(preferences.theme, cx.window_appearance());
    let colors = if is_dark { Colors::dark() } else { Colors::light() };
    let mode = if is_dark { component::ThemeMode::Dark } else { component::ThemeMode::Light };
    component::Theme::change(mode, None, cx);
    component::Theme::update(cx, |theme| style_controls(theme, &colors, preferences.text_size));
    code::install(&colors, is_dark, cx);
    cx.set_global(Theme { colors, is_dark });
    cx.refresh_windows();
}

pub fn is_dark(choice: ThemeChoice, system: WindowAppearance) -> bool {
    match choice {
        ThemeChoice::Light => false,
        ThemeChoice::Dark => true,
        ThemeChoice::System => matches!(system, WindowAppearance::Dark | WindowAppearance::VibrantDark),
    }
}

/// One rem. Every text size is in rems of 16 px at the normal text size, so all text scales together.
pub fn rem_size(text_size: f32) -> Pixels {
    px(16.0 * text_size / tokens::NORMAL_TEXT_SIZE)
}

/// Gives GPUI Kit's controls our colours.
fn style_controls(theme: &mut component::Theme, colors: &Colors, text_size: f32) {
    theme.font_family = tokens::FONT.into();
    theme.mono_font_family = tokens::CODE_FONT.into();
    theme.font_size = rem_size(text_size);
    theme.mono_font_size = px(12.5 * text_size / tokens::NORMAL_TEXT_SIZE);
    theme.radius = radius::ROW;
    theme.radius_lg = radius::GROUP;

    theme.background = colors.card;
    theme.foreground = colors.ink;
    theme.border = colors.line;
    theme.input = colors.line;
    theme.ring = colors.accent;
    theme.caret = colors.ink;
    theme.muted = colors.fill;
    theme.muted_foreground = colors.secondary;
    theme.accent = colors.fill;
    theme.accent_foreground = colors.ink;
    theme.primary = colors.ink;
    theme.primary_foreground = colors.on_ink;
    theme.secondary = colors.fill;
    theme.secondary_foreground = colors.ink;
    theme.popover = colors.card;
    theme.popover_foreground = colors.ink;
    theme.link = colors.accent;
    theme.link_hover = colors.accent;
    theme.link_active = colors.accent;
    theme.danger = colors.stop;
    theme.success = colors.done;
    theme.warning = colors.working;
    theme.selection = colors.accent.opacity(0.25);
    theme.switch = colors.off;
    theme.title_bar = colors.shell;
    theme.title_bar_border = colors.shell;
    theme.list_active = colors.fill;
    theme.list_hover = colors.fill;
    theme.table_head = colors.fill;
    theme.table_head_foreground = colors.ink;
    theme.table_hover = colors.fill.opacity(0.5);
}
