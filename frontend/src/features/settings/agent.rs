//! Agent and commands: how the agent runs its commands.

use gpui_kit::{Context, Div, component::switch::Switch, div, prelude::*};

use super::{
    SettingsView, detail,
    state::{Field, PLAN_FIRST, RUN_WITHOUT_ASKING},
};
use crate::ui;

impl SettingsView {
    pub(super) fn agent(&self, cx: &Context<Self>) -> Div {
        // Not a switch: the backend cannot ask first.
        let stop = detail("Stop is always one click or Esc away", cx);
        let rows = vec![
            self.plan_first_row(cx).into_any_element(),
            self.row(RUN_WITHOUT_ASKING, Some(stop), div()).into_any_element(),
            self.field_row(Field::Shell, cx),
            self.field_row(Field::CommandTimeout, cx),
            self.field_row(Field::OutputLimit, cx),
        ];
        div().child(ui::group(rows, cx))
    }

    /// On: the agent shows a plan and waits for Approve before it changes files. Off: it may change files
    /// at once. Takes effect from the next task.
    fn plan_first_row(&self, cx: &Context<Self>) -> Div {
        let is_on = self.app.read(cx).settings.plan_first;
        let app = self.app.clone();
        let switch = Switch::new("plan-first").checked(is_on).on_change(move |on: &bool, _, cx| {
            let on = *on;
            app.update(cx, |app, cx| {
                // Only a wrong value elsewhere in the file could refuse this; it then stays as it was.
                let _ = app.save_settings(|settings| settings.plan_first = on, cx);
            });
        });
        let words = match is_on {
            true => "The agent shows a plan and waits for your OK before it changes files",
            false => "The agent changes files without showing a plan first",
        };
        self.row(PLAN_FIRST, Some(detail(words, cx)), switch)
    }
}
