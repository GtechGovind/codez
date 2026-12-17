//! Agent and commands: how the agent runs its commands.

use gpui_kit::{Context, Div, div, prelude::*};

use super::{
    SettingsView, detail,
    state::{Field, RUN_WITHOUT_ASKING},
};
use crate::ui;

impl SettingsView {
    pub(super) fn agent(&self, cx: &Context<Self>) -> Div {
        // Not a switch: the backend cannot ask first.
        let stop = detail("Stop is always one click or Esc away", cx);
        let rows = vec![
            self.row(RUN_WITHOUT_ASKING, Some(stop), div(), cx).into_any_element(),
            self.field_row(Field::Shell, cx),
            self.field_row(Field::CommandTimeout, cx),
            self.field_row(Field::OutputLimit, cx),
        ];
        div().child(ui::group(rows, cx))
    }
}
