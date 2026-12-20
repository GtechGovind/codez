//! The background processes of the session, such as a server or a watcher that the agent started: in the
//! list with the commands, after the turn in which they were first seen, with how they are and Stop.

use codez_backend::domain::{BackgroundProcess, ProcessState};
use gpui_kit::{ClickEvent, Context, Div, MouseButton, SharedString, Stateful, div, prelude::*};

use super::{
    OutputPane,
    cards::{Dot, Line, line_row, output_box, pill},
    state::{Extra, Placed},
};
use crate::{
    app::Command,
    features::session::hints::step_title,
    theme::colors,
    ui::{self, take_press},
};

/// The end of the output that an opened process shows.
const SHOWN_LINES: usize = 8;

impl OutputPane {
    /// The processes of the session on screen, and where they go: after the commands that the session had
    /// when the panel first saw them.
    pub(super) fn placed_processes(
        &mut self,
        session: &str,
        commands: usize,
        cx: &Context<Self>,
    ) -> Vec<Placed> {
        let processes = self.app.read(cx).background();
        let placed = processes.iter().map(|process| {
            let key = (session.to_owned(), process.id);
            let after = *self.seen_processes.entry(key).or_insert(commands);
            let has_failed = matches!(process.state, ProcessState::Exited { code } if code != Some(0));
            let is_running = process.state == ProcessState::Running;
            Placed { extra: Extra::Process(process.id), after, is_running, has_failed }
        });
        placed.collect()
    }

    /// One process. A click shows or hides the end of its output.
    pub(super) fn process_row(&self, id: usize, cx: &Context<Self>) -> Stateful<Div> {
        let processes = self.app.read(cx).background();
        let Some(process) = processes.iter().find(|process| process.id == id) else {
            return div().id(("process", id));
        };
        let colors = colors(cx);
        let (dot, state) = match process.state {
            ProcessState::Running => (Dot::Live, String::new()),
            ProcessState::Exited { code: Some(0) } => (Dot::Good, "exit 0".to_owned()),
            ProcessState::Exited { code: Some(code) } => (Dot::Bad, format!("exit {code}")),
            ProcessState::Exited { code: None } => (Dot::Bad, "killed".to_owned()),
            ProcessState::Stopped => (Dot::Quiet, "stopped".to_owned()),
        };
        let right = match process.state {
            ProcessState::Running => stop_button(id, cx).into_any_element(),
            _ => {
                let color = if matches!(dot, Dot::Bad) { colors.stop_text } else { colors.faint };
                div().text_color(color).child(state).into_any_element()
            }
        };
        let command = Command { text: process.command.clone(), ..Command::default() };
        let first = process.command.lines().next().unwrap_or_default().to_owned();
        let line = Line {
            dot,
            title: step_title(&command).into(),
            command: first.into(),
            tag: Some("Background"),
            right,
        };
        let group: SharedString = format!("process-{id}").into();
        line_row(("process", id), group, line, cx)
            .cursor_pointer()
            .tooltip(ui::tooltip(process.command.clone()))
            .on_mouse_down(MouseButton::Left, take_press)
            .on_click(
                cx.listener(move |pane, _: &ClickEvent, _, cx| pane.toggle_extra(Extra::Process(id), cx)),
            )
    }

    /// The end of what a process printed.
    pub(super) fn process_output(&self, id: usize, cx: &Context<Self>) -> Div {
        let processes = self.app.read(cx).background();
        let Some(process) = processes.iter().find(|process| process.id == id) else { return div() };
        output_box(end_of(process), cx)
    }
}

/// The last lines of a process. Only the end of its output is read, because it can be long.
fn end_of(process: &BackgroundProcess) -> String {
    let output = process.output.trim_end();
    let start = output.rmatch_indices('\n').nth(SHOWN_LINES - 1).map_or(0, |(newline, _)| newline + 1);
    let end = output[start..].lines().collect::<Vec<_>>().join("\n");
    match (end.is_empty(), &process.state) {
        (true, ProcessState::Running) => "No output yet.".to_owned(),
        (true, _) => "No output.".to_owned(),
        (false, _) => end,
    }
}

fn stop_button(id: usize, cx: &Context<OutputPane>) -> Stateful<Div> {
    pill(("stop-process", id), "Stop", cx).on_click(cx.listener(move |pane, _: &ClickEvent, _, cx| {
        cx.stop_propagation();
        pane.app.update(cx, |app, cx| app.stop_background(id, cx));
    }))
}
