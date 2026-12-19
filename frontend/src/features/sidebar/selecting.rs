//! The sidebar while chats are picked: a check on each row, and a bar with what to do with them.

use gpui_kit::{App, Context, Div, FontWeight, Hsla, KeyDownEvent, Stateful, div, prelude::*, px};

use super::{Sidebar, pressed, selection::Mark};
use crate::{
    theme::{TextStyles, colors, radius, tokens::scaled},
    ui::{self, IconName},
};

/// The check of a chat, and the smaller one of a subchat.
const CHECK: f32 = 14.0;
const SUBCHAT_CHECK: f32 = 10.0;

/// In place of the status dot: a filled circle with a check if picked, a ring with a check if it goes
/// with its parent, and an empty ring if not picked.
pub(super) fn check(mark: Mark, is_subchat: bool, cx: &App) -> Div {
    let colors = colors(cx);
    let size = if is_subchat { SUBCHAT_CHECK } else { CHECK };
    let circle = div().flex().items_center().justify_center().size(px(size)).rounded(px(size / 2.0));
    match mark {
        Mark::Picked => {
            circle.bg(colors.accent).child(ui::icon(IconName::Check, size * 0.7, colors.on_accent))
        }
        Mark::Carried => circle.border(px(1.5)).border_color(colors.accent).child(ui::icon(
            IconName::Check,
            size * 0.7,
            colors.accent,
        )),
        Mark::No => circle.border(px(1.5)).border_color(colors.quiet),
    }
}

/// The size of the place of the check, so that the line keeps clear of it.
pub(super) fn check_size(is_subchat: bool) -> f32 {
    if is_subchat { SUBCHAT_CHECK } else { CHECK }
}

/// The soft fill of a row that is picked, lighter for a subchat that goes with it.
pub(super) fn picked_fill(mark: Mark, cx: &App) -> Option<Hsla> {
    let accent = colors(cx).accent;
    match mark {
        Mark::Picked => Some(accent.opacity(0.2)),
        Mark::Carried => Some(accent.opacity(0.1)),
        Mark::No => None,
    }
}

impl Sidebar {
    /// In place of Settings and the cost card: how many are picked, Archive or Unarchive, Delete, and ✕.
    pub(super) fn selection_bar(&self, cx: &Context<Self>) -> Div {
        let colors = colors(cx);
        let app = self.app.read(cx);
        let Some(selection) = app.selection.as_ref() else { return div() };
        let count = selection.picked(&app.sessions).len();
        let archive = match selection.in_archive {
            true => bar_button("unarchive", None, "Unarchive", colors.fill, colors.ink),
            false => bar_button("archive", Some(IconName::Archive), "Archive", colors.fill, colors.ink),
        };
        let archive = archive.on_click(cx.listener(|sidebar, _, _, cx| {
            sidebar.app.update(cx, |app, cx| app.archive_selected(cx));
        }));
        let delete = bar_button("delete", None, "Delete", colors.stop.opacity(0.18), colors.stop_text)
            .on_click(cx.listener(|sidebar, _, _, cx| {
                sidebar.app.update(cx, |app, cx| app.ask_to_delete_selected(cx));
            }));
        let end = ui::round_button("end-selection", IconName::Close, cx)
            .size(px(26.0))
            .tooltip(ui::tooltip("Stop selecting"))
            .on_click(cx.listener(|sidebar, _, _, cx| {
                sidebar.app.update(cx, |app, cx| app.end_selection(cx));
            }));
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.0))
            .mt(px(12.0))
            .mb(px(2.0))
            .h(px(46.0))
            .pl(px(12.0))
            .pr(px(6.0))
            .rounded(px(11.0))
            .border_1()
            .border_color(colors.line)
            .bg(colors.card)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_ui()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors.ink)
                    .child(format!("{count} selected")),
            )
            .child(archive)
            .child(delete)
            .child(end)
    }

    /// Backspace or Delete asks to delete the picked chats, and ⌘A picks all chats of the folder.
    pub(super) fn on_selection_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        let is_all = keystroke.key == "a" && keystroke.modifiers.secondary(cx);
        let is_delete = matches!(keystroke.key.as_str(), "backspace" | "delete");
        if self.app.read(cx).selection.is_none() || !(is_all || is_delete) {
            return;
        }
        cx.stop_propagation();
        self.app.update(cx, |app, cx| match is_all {
            true => app.select_all_in_folder(cx),
            false => app.ask_to_delete_selected(cx),
        });
    }
}

/// A small button of the bar.
fn bar_button(
    id: &'static str,
    icon: Option<IconName>,
    label: &'static str,
    fill: Hsla,
    text: Hsla,
) -> Stateful<Div> {
    let (hovered, active) = (pressed(fill), pressed(pressed(fill)));
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(5.0))
        .h(scaled(26.0))
        .px(px(9.0))
        .rounded(radius::ROW)
        .bg(fill)
        .text_caption()
        .font_weight(FontWeight::MEDIUM)
        .text_color(text)
        .cursor_pointer()
        .hover(move |button| button.bg(hovered))
        .active(move |button| button.bg(active))
        .children(icon.map(|icon| ui::icon(icon, 12.0, text)))
        .child(label)
}
