//! Appearance: the whole app changes at once.

use gpui_kit::{App, Context, Div, Window, div, prelude::*};

use super::{
    SettingsView,
    nav::theme_label,
    state::{Field, THEME},
};
use crate::{preferences::ThemeChoice, ui};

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
        let rows =
            vec![self.row(THEME, None, themes, cx).into_any_element(), self.field_row(Field::TextSize, cx)];
        div().child(ui::group(rows, cx))
    }
}
