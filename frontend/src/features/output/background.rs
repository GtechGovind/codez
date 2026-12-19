//! The background processes of the session, above the terminal: a server or a watcher that the agent
//! started, how it is, the end of its output, and a Stop button.

use codez_backend::domain::{BackgroundProcess, ProcessState};
use gpui_kit::{ClickEvent, Context, Div, FontWeight, MouseButton, Stateful, div, prelude::*, px};

use super::OutputPane;
use crate::{
    theme::{
        TextStyles, radius,
        tokens::{hex, terminal},
    },
    ui::take_press,
};

/// The end of the output that an opened process shows.
const SHOWN_LINES: usize = 8;
/// The strip never takes more of the panel than this.
const MOST_HEIGHT: f32 = 260.0;

impl OutputPane {
    /// `None` if the session has no background processes.
    pub(super) fn background(&self, cx: &Context<Self>) -> Option<Stateful<Div>> {
        let processes = self.app.read(cx).background();
        if processes.is_empty() {
            return None;
        }
        let running = processes.iter().filter(|process| process.state == ProcessState::Running).count();
        let title = match running {
            0 => "Background".to_owned(),
            count => format!("Background · {count} running"),
        };
        let heading = div().text_caption().text_color(hex(terminal::QUIET)).pb(px(4.0)).child(title);
        let rows = processes.iter().map(|process| self.process_row(process, cx));
        Some(
            div()
                .id("background")
                .flex_none()
                .max_h(px(MOST_HEIGHT))
                .overflow_y_scroll()
                .px(px(16.0))
                .pt(px(10.0))
                .pb(px(8.0))
                .border_b_1()
                .border_color(hex(terminal::HAIRLINE))
                .child(heading)
                .children(rows),
        )
    }

    /// One process. A click shows or hides the end of its output.
    fn process_row(&self, process: &BackgroundProcess, cx: &Context<Self>) -> Div {
        let id = process.id;
        let is_open = self.opened_processes.contains(&id);
        let (dot, state) = match process.state {
            ProcessState::Running => (terminal::PROMPT, "running".to_owned()),
            ProcessState::Exited { code: Some(0) } => (terminal::QUIET, "exit 0".to_owned()),
            ProcessState::Exited { code: Some(code) } => (terminal::ERROR, format!("exit {code}")),
            ProcessState::Exited { code: None } => (terminal::ERROR, "killed".to_owned()),
            ProcessState::Stopped => (terminal::QUIET, "stopped".to_owned()),
        };
        let toggle = cx.listener(move |pane: &mut Self, _: &ClickEvent, _, cx| {
            if !pane.opened_processes.remove(&id) {
                pane.opened_processes.insert(id);
            }
            cx.notify();
        });
        let line = div()
            .id(("process", id))
            .flex()
            .items_center()
            .gap(px(8.0))
            .h(px(28.0))
            .text_code()
            .cursor_pointer()
            .active(|line| line.opacity(0.7))
            .on_mouse_down(MouseButton::Left, take_press)
            .on_click(toggle)
            .child(div().flex_none().size(px(7.0)).rounded_full().bg(hex(dot)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(hex(terminal::COMMAND))
                    .child(process.command.clone()),
            )
            .child(div().flex_none().text_color(hex(terminal::QUIET)).child(state))
            .when(process.state == ProcessState::Running, |line| line.child(stop_button(id, cx)));
        let output = is_open.then(|| {
            let lines: Vec<&str> = process.output.lines().collect();
            let end = lines[lines.len().saturating_sub(SHOWN_LINES)..].join("\n");
            let end = if end.is_empty() { "No output yet.".to_owned() } else { end };
            div()
                .ml(px(15.0))
                .mb(px(6.0))
                .px(px(10.0))
                .py(px(6.0))
                .rounded(px(6.0))
                .bg(hex(terminal::CARD))
                .text_code()
                .text_color(hex(terminal::QUIET))
                .child(end)
        });
        div().child(line).children(output)
    }
}

fn stop_button(id: usize, cx: &Context<OutputPane>) -> Stateful<Div> {
    div()
        .id(("stop-process", id))
        .flex_none()
        .px(px(10.0))
        .h(px(22.0))
        .flex()
        .items_center()
        .rounded(radius::PILL)
        .border_1()
        .border_color(hex(terminal::BUTTON_EDGE))
        .text_caption()
        .font_weight(FontWeight::MEDIUM)
        .text_color(hex(terminal::ERROR))
        .cursor_pointer()
        .hover(|button| button.bg(hex(terminal::CONTROL)))
        .active(|button| button.bg(hex(terminal::RAISED)))
        .on_mouse_down(MouseButton::Left, take_press)
        .on_click(cx.listener(move |pane, _: &ClickEvent, _, cx| {
            cx.stop_propagation();
            pane.app.update(cx, |app, cx| app.stop_background(id, cx));
        }))
        .child("Stop")
}
