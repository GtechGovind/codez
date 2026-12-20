//! Appearance: the whole app changes at once.

use gpui_kit::{
    App, Context, Div, FontWeight, Window,
    component::{Disableable, switch::Switch},
    div,
    prelude::*,
    px,
};

use super::{
    SettingsView, detail,
    nav::theme_label,
    state::{ANIMATIONS, Field, GLASS, GLASS_BLUR, GLASS_TINT, THEME, TRANSPARENCY},
};
use crate::{
    platform::glass,
    preferences::{Animations, GlassTint, Preferences, TRANSPARENCY_STEP, ThemeChoice},
    theme::{colors, tokens::scaled},
    ui,
};

const THEMES: [ThemeChoice; 3] = [ThemeChoice::Light, ThemeChoice::Dark, ThemeChoice::System];

impl SettingsView {
    pub(super) fn appearance(&self, cx: &Context<Self>) -> Div {
        let current = self.app.read(cx).preferences.theme;
        let selected = THEMES.iter().position(|theme| *theme == current).unwrap_or_default();
        let app = self.app.clone();
        let choose = move |index: usize, _: &mut Window, cx: &mut App| {
            app.update(cx, |app, cx| {
                app.save_preferences(|preferences| preferences.theme = THEMES[index], cx);
            });
        };
        let labels = THEMES.map(|theme| theme_label(theme).into()).to_vec();
        let themes = ui::segmented("theme", labels, selected, choose, cx);
        let mut rows = vec![self.row(THEME, None, themes).into_any_element()];
        if glass::IS_AVAILABLE {
            rows.push(self.glass_row(cx).into_any_element());
            rows.push(self.transparency_row(cx).into_any_element());
            rows.push(self.blur_row(cx).into_any_element());
            rows.push(self.tint_row(cx).into_any_element());
        }
        rows.push(self.field_row(Field::TextSize, cx));
        rows.push(self.animations_row(cx).into_any_element());
        div().child(ui::group(rows, cx))
    }

    /// Off, while the system cannot show glass, or while it reduces transparency, the window is opaque.
    fn glass_row(&self, cx: &Context<Self>) -> Div {
        let wanted = self.app.read(cx).preferences.glass;
        let (unavailable, reduced) = (glass::unavailable(), glass::reduced());
        let app = self.app.clone();
        let switch = Switch::new("glass")
            .checked(wanted && unavailable.is_none())
            .disabled(unavailable.is_some() || reduced.is_some())
            .on_change(move |on: &bool, _, cx| {
                let on = *on;
                app.update(cx, |app, cx| app.save_preferences(|preferences| preferences.glass = on, cx));
            });
        // Whenever the switch is greyed, say why: also when glass is off and could not be turned on.
        let why = unavailable.or(reduced).map(|why| detail(why, cx));
        self.row(GLASS, why, switch)
    }

    /// The glass changes while the knob moves, and is saved when it is let go, as the width of a pane.
    fn transparency_row(&self, cx: &Context<Self>) -> Div {
        let is_on = self.is_glass_shown(cx);
        let percent = self.app.read(cx).preferences.glass_transparency;
        let step = (percent / TRANSPARENCY_STEP).round() as usize;
        let last = (100.0 / TRANSPARENCY_STEP) as usize;
        let (app, saved) = (self.app.clone(), self.app.clone());
        let select = move |step: usize, _: &mut Window, cx: &mut App| {
            if is_on {
                let percent = step as f32 * TRANSPARENCY_STEP;
                app.update(cx, |app, cx| {
                    app.preview_preferences(|preferences| preferences.glass_transparency = percent, cx)
                });
            }
        };
        let slider = ui::step_slider(step, last, select, cx)
            .id("glass-transparency")
            .focus(&self.transparency_focus)
            .on_release(move |_, cx| saved.update(cx, |app, cx| app.save_preferences(|_| {}, cx)));
        let label = div().flex_none().w(px(44.0)).text_right().text_size(scaled(13.0));
        let label = label.font_weight(FontWeight::MEDIUM).text_color(colors(cx).secondary);
        let control = div()
            .flex()
            .flex_none()
            .items_center()
            .w(px(260.0))
            .when(!is_on, |control| control.opacity(0.45))
            .child(slider)
            .child(label.child(format!("{percent:.0} %")));
        self.row(TRANSPARENCY, Some(detail("How much of the desktop shows.", cx)), control)
    }

    /// Off, the desktop shows through clear, not frosted.
    fn blur_row(&self, cx: &Context<Self>) -> Div {
        let is_on = self.is_glass_shown(cx);
        let blur = self.app.read(cx).preferences.glass_blur;
        let app = self.app.clone();
        let switch =
            Switch::new("glass-blur").checked(blur).disabled(!is_on).on_change(move |on: &bool, _, cx| {
                let on = *on;
                app.update(cx, |app, cx| app.save_preferences(|preferences| preferences.glass_blur = on, cx));
            });
        self.row(GLASS_BLUR, None, switch)
    }

    fn tint_row(&self, cx: &Context<Self>) -> Div {
        let current = self.app.read(cx).preferences.glass_tint;
        let is_on = self.is_glass_shown(cx);
        let control = self.choice("glass-tint", &TINTS, current, tint_label, is_on, cx, |p, choice| {
            p.glass_tint = choice;
        });
        self.row(GLASS_TINT, None, control)
    }

    fn animations_row(&self, cx: &Context<Self>) -> Div {
        let current = self.app.read(cx).preferences.animations;
        let control = self.choice(
            "animations",
            &ANIMATION_CHOICES,
            current,
            animations_label,
            true,
            cx,
            |p, choice| {
                p.animations = choice;
            },
        );
        let why = (current == Animations::Full && cx.reduce_motion())
            .then(|| detail("Minimal while the system reduces motion.", cx));
        self.row(ANIMATIONS, why, control)
    }

    fn is_glass_shown(&self, cx: &Context<Self>) -> bool {
        glass::is_shown(self.app.read(cx).preferences.glass)
    }

    /// A segmented choice. One that means nothing now, as the tint without glass, is greyed and still.
    #[allow(clippy::too_many_arguments)]
    fn choice<T: Copy + PartialEq + 'static>(
        &self,
        id: &'static str,
        choices: &'static [T],
        current: T,
        label: fn(T) -> &'static str,
        is_on: bool,
        cx: &Context<Self>,
        set: fn(&mut Preferences, T),
    ) -> Div {
        let selected = choices.iter().position(|choice| *choice == current).unwrap_or_default();
        let app = self.app.clone();
        let choose = move |index: usize, _: &mut Window, cx: &mut App| {
            if is_on {
                app.update(cx, |app, cx| {
                    app.save_preferences(|preferences| set(preferences, choices[index]), cx)
                });
            }
        };
        let labels = choices.iter().map(|choice| label(*choice).into()).collect();
        div()
            .when(!is_on, |control| control.opacity(0.45))
            .child(ui::segmented(id, labels, selected, choose, cx))
    }
}

const TINTS: [GlassTint; 3] = [GlassTint::Neutral, GlassTint::Warm, GlassTint::Cool];
const ANIMATION_CHOICES: [Animations; 3] = [Animations::Full, Animations::Minimal, Animations::Off];

pub fn tint_label(tint: GlassTint) -> &'static str {
    match tint {
        GlassTint::Neutral => "Neutral",
        GlassTint::Warm => "Warm",
        GlassTint::Cool => "Cool",
    }
}

pub fn animations_label(animations: Animations) -> &'static str {
    match animations {
        Animations::Full => "Full",
        Animations::Minimal => "Minimal",
        Animations::Off => "Off",
    }
}
