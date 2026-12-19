//! The look of the app: one global [`Theme`], light or dark.

pub mod code;
pub mod mermaid;
pub mod motion;
pub mod tokens;

use std::time::Duration;

use gpui_kit::{App, Global, Hsla, Pixels, Rgba, Task, WindowAppearance, component, px};

use crate::preferences::{Preferences, ThemeChoice};
pub use tokens::{Colors, TextStyles, radius};

pub struct Theme {
    pub colors: Colors,
    pub is_dark: bool,
    /// The way from the theme before to this one.
    fade: Option<Task<()>>,
}

/// Between two steps of the way from one theme to the other.
const FRAME: Duration = Duration::from_millis(16);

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

/// Shows the chosen theme and text size in the whole app, also in GPUI Kit's controls. From light to dark
/// and back it fades.
pub fn apply(preferences: &Preferences, cx: &mut App) {
    let is_dark = is_dark(preferences.theme, cx.window_appearance());
    let colors = if is_dark { Colors::dark() } else { Colors::light() };
    let text_size = preferences.text_size;
    let before = cx.try_global::<Theme>().filter(|theme| theme.is_dark != is_dark);
    match before.map(|theme| theme.colors.clone()) {
        Some(before) if !cx.reduce_motion() => fade(before, colors, is_dark, text_size, cx),
        _ => {
            install(&colors, is_dark, text_size, cx);
            cx.set_global(Theme { colors, is_dark, fade: None });
        }
    }
    cx.refresh_windows();
}

/// What follows the theme but cannot fade: GPUI Kit's controls and the colours of code.
fn install(colors: &Colors, is_dark: bool, text_size: f32, cx: &mut App) {
    let mode = if is_dark { component::ThemeMode::Dark } else { component::ThemeMode::Light };
    component::Theme::change(mode, None, cx);
    component::Theme::update(cx, |theme| style_controls(theme, colors, text_size));
    code::install(colors, is_dark, cx);
}

/// Mixes our colours in each frame. The rest changes once, halfway, where it stands out the least.
fn fade(from: Colors, to: Colors, is_dark: bool, text_size: f32, cx: &mut App) {
    let task = cx.spawn(async move |cx| {
        let started = cx.background_executor().now();
        let mut t = 0.0;
        while t < 1.0 {
            cx.background_executor().timer(FRAME).await;
            let passed = cx.background_executor().now() - started;
            t = motion::ease((passed.as_secs_f32() / motion::STANDARD.as_secs_f32()).min(1.0));
            cx.update(|cx| {
                if t >= 0.5 && cx.global::<Theme>().is_dark != is_dark {
                    install(&to, is_dark, text_size, cx);
                    cx.global_mut::<Theme>().is_dark = is_dark;
                }
                cx.global_mut::<Theme>().colors = if t < 1.0 { mix_all(&from, &to, t) } else { to.clone() };
                cx.refresh_windows();
            });
        }
    });
    // A fade that still runs ends here, and the new one goes on from its colours.
    cx.global_mut::<Theme>().fade = Some(task);
}

/// [`mix`] for every colour of a theme.
fn mix_all(from: &Colors, to: &Colors, t: f32) -> Colors {
    let between = |from: Hsla, to: Hsla| mix(from, to, t);
    Colors {
        shell: between(from.shell, to.shell),
        sheet: between(from.sheet, to.sheet),
        card: between(from.card, to.card),
        group: between(from.group, to.group),
        fill: between(from.fill, to.fill),
        line: between(from.line, to.line),
        hairline: between(from.hairline, to.hairline),
        sheet_edge: between(from.sheet_edge, to.sheet_edge),
        thread: between(from.thread, to.thread),
        ink: between(from.ink, to.ink),
        on_ink: between(from.on_ink, to.on_ink),
        soft: between(from.soft, to.soft),
        secondary: between(from.secondary, to.secondary),
        quiet: between(from.quiet, to.quiet),
        on_shell: between(from.on_shell, to.on_shell),
        accent: between(from.accent, to.accent),
        on_accent: between(from.on_accent, to.on_accent),
        purple: between(from.purple, to.purple),
        working: between(from.working, to.working),
        working_text: between(from.working_text, to.working_text),
        working_fill: between(from.working_fill, to.working_fill),
        done: between(from.done, to.done),
        done_text: between(from.done_text, to.done_text),
        done_fill: between(from.done_fill, to.done_fill),
        stop: between(from.stop, to.stop),
        stop_text: between(from.stop_text, to.stop_text),
        stop_fill: between(from.stop_fill, to.stop_fill),
        ember: between(from.ember, to.ember),
        off: between(from.off, to.off),
        past_day: between(from.past_day, to.past_day),
        idle: between(from.idle, to.idle),
        raised: between(from.raised, to.raised),
    }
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
    theme.mono_font_size = px(tokens::text_size::CODE * text_size / tokens::NORMAL_TEXT_SIZE);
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

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;

    use super::*;

    #[gpui_kit::test]
    fn the_theme_fades_from_light_to_dark(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let choose = |theme: ThemeChoice, cx: &mut TestAppContext| {
            cx.update(|cx| apply(&Preferences { theme, ..Preferences::default() }, cx));
            cx.run_until_parked();
        };
        let sheet = |cx: &mut TestAppContext| cx.update(|cx| colors(cx).sheet);
        choose(ThemeChoice::Light, cx);
        assert_eq!(sheet(cx), Colors::light().sheet, "the first theme shows at once");

        choose(ThemeChoice::Dark, cx);
        cx.executor().advance_clock(FRAME);
        let between = sheet(cx);
        assert!(between != Colors::light().sheet && between != Colors::dark().sheet);

        for _ in 0..20 {
            cx.executor().advance_clock(FRAME);
        }
        cx.update(|cx| {
            assert!(*colors(cx) == Colors::dark());
            assert!(cx.global::<Theme>().is_dark);
            assert!(component::Theme::global(cx).is_dark());
        });
    }
}
