//! The default model, and the custom address that an older version may have saved.

use gpui_kit::{Context, Div, component::select::Select, div, prelude::*, px};

use super::{
    SettingsView, detail,
    state::{DEFAULT_MODEL, Field},
};
use crate::{theme::TextStyles, ui};

impl SettingsView {
    pub(super) fn models(&self, cx: &Context<Self>) -> Div {
        let per_session = detail("For new sessions. Each session remembers its own model.", cx);
        let model =
            div().flex_none().w(px(300.0)).max_w_full().child(Select::new(&self.model).h(px(32.0)).text_ui());
        let mut rows = vec![self.row(DEFAULT_MODEL, Some(per_session), model).into_any_element()];
        // Custom providers took its place, so it shows only to be cleared.
        if self.app.read(cx).settings.endpoint.is_some() {
            rows.push(self.field_row(Field::Endpoint, cx));
        }
        div().child(ui::group(rows, cx))
    }
}
