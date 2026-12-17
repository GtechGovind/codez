//! Agent and commands: how the agent runs its commands.

use gpui_kit::{Context, Div, div, prelude::*};

use super::{
    SettingsView,
    more::{soon_link, soon_switch},
    providers::fixed_value,
    state::{Field, MAX_STEPS, RUN_WITHOUT_ASKING, SYSTEM_PROMPT},
};
use crate::{
    theme::{TextStyles, colors},
    ui::{self, coming_soon},
};

impl SettingsView {
    pub(super) fn agent(&self, cx: &Context<Self>) -> Div {
        let stop = div()
            .text_caption()
            .text_color(colors(cx).secondary)
            .child("Stop is always one click or Esc away");
        let max_steps = coming_soon("max-steps", fixed_value("No limit", 160.0, cx)).flex_none();
        let rows = vec![
            // The backend cannot ask, so this is always on.
            self.row(RUN_WITHOUT_ASKING, Some(stop), soon_switch("ask", true, cx), cx).into_any_element(),
            self.field_row(Field::Shell, cx),
            self.field_row(Field::CommandTimeout, cx),
            self.field_row(Field::OutputLimit, cx),
            self.row(MAX_STEPS, None, max_steps, cx).into_any_element(),
            self.row(SYSTEM_PROMPT, None, soon_link("system-prompt", "Edit"), cx).into_any_element(),
        ];
        div().child(ui::group(rows, cx))
    }
}
