//! The commands that the user ran from a reply, with ▶ on a shell block: above the terminal, each with its
//! output as it comes, how it ended, and Stop. They run with the bash of the backend, in the folder of the
//! session, with its time limit and output limit, and they are not part of the transcript.

use std::{path::Path, time::Duration};

use codez_backend::tools::bash::{Bash, BashResult, Control};
use gpui_kit::{ClickEvent, Context, Div, FontWeight, MouseButton, Stateful, Task, div, prelude::*, px};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::{OutputPane, state::Tab};
use crate::{
    theme::{
        TextStyles, radius,
        tokens::{hex, terminal},
    },
    ui::{self, IconName, icon, take_press},
};

/// The end of the output that a command shows.
const SHOWN_LINES: usize = 12;
/// What is kept of a long output, from its end.
const KEPT_BYTES: usize = 200_000;
/// The strip never takes more of the panel than this.
const MOST_HEIGHT: f32 = 300.0;

#[derive(Default)]
pub(super) struct Runs {
    all: Vec<Run>,
    next: usize,
}

struct Run {
    id: usize,
    session: String,
    command: String,
    output: String,
    /// How it ended: `exit 0, 1.2s`. `None` while it runs.
    ending: Option<Ending>,
    stop: CancellationToken,
    _task: Task<()>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Ending {
    pub text: String,
    pub is_success: bool,
}

/// How a command ended, in a few words.
pub fn ending_of(result: &BashResult) -> Ending {
    let seconds = result.duration.as_secs_f32();
    let text = match result.exit_code {
        _ if result.stopped => format!("stopped, {seconds:.1}s"),
        _ if result.timed_out => format!("time limit, {seconds:.1}s"),
        Some(code) => format!("exit {code}, {seconds:.1}s"),
        None => format!("killed, {seconds:.1}s"),
    };
    Ending { text, is_success: result.exit_code == Some(0) && !result.stopped && !result.timed_out }
}

/// Adds new output, and keeps only the end of a long one, from the start of a line.
pub fn append(output: &mut String, text: &str) {
    output.push_str(text);
    if output.len() > KEPT_BYTES {
        let mut cut = output.len() - KEPT_BYTES;
        while !output.is_char_boundary(cut) {
            cut += 1;
        }
        let cut = output[cut..].find('\n').map_or(cut, |line| cut + line + 1);
        output.drain(..cut);
    }
}

/// The last lines of an output. It runs on every frame, so only the end of the output is read.
pub fn end_of(output: &str) -> String {
    let output = output.trim_end();
    let start = output.rmatch_indices('\n').nth(SHOWN_LINES - 1).map_or(0, |(newline, _)| newline + 1);
    output[start..].lines().collect::<Vec<_>>().join("\n")
}

impl OutputPane {
    /// Runs a command that the user said yes to, in the folder of the session on screen.
    pub(super) fn run_command(&mut self, command: String, cx: &mut Context<Self>) {
        let app = self.app.read(cx);
        let Some(session) = app.session() else { return };
        let (session, folder) = (session.info.id.clone(), session.info.folder.clone());
        let (settings, bridge) = (app.settings.clone(), app.bridge().clone());
        let id = self.runs.next;
        self.runs.next += 1;
        self.tab = Tab::Terminal;
        let stop = CancellationToken::new();
        let (sender, mut receiver) = mpsc::unbounded_channel::<String>();
        let output_file = std::env::temp_dir().join(format!("codez-run-{}-{id}.txt", std::process::id()));
        let running = bridge.run_async(cx, {
            let (command, stop) = (command.clone(), stop.clone());
            move |_| async move { run(&command, &folder, &settings, &output_file, sender, &stop).await }
        });
        let task = cx.spawn(async move |pane, cx| {
            while let Some(text) = receiver.recv().await {
                let added = pane.update(cx, |pane, cx| {
                    if let Some(run) = pane.runs.all.iter_mut().find(|run| run.id == id) {
                        append(&mut run.output, &text);
                    }
                    cx.notify();
                });
                if added.is_err() {
                    return;
                }
            }
            let ended = running.await;
            let _ = pane.update(cx, |pane, cx| {
                let Some(run) = pane.runs.all.iter_mut().find(|run| run.id == id) else { return };
                let ending = match ended {
                    Some(Ok(result)) => {
                        // As much as the output that came while it ran, not the whole limit of the settings.
                        run.output.clear();
                        append(&mut run.output, &result.output);
                        ending_of(&result)
                    }
                    Some(Err(error)) => {
                        Ending { text: format!("could not run: {error:#}"), is_success: false }
                    }
                    None => Ending { text: "could not run".into(), is_success: false },
                };
                run.ending = Some(ending);
                cx.notify();
            });
        });
        self.runs.all.push(Run {
            id,
            session,
            command,
            output: String::new(),
            ending: None,
            stop,
            _task: task,
        });
        cx.notify();
    }

    /// `None` if the user ran nothing in this session.
    pub(super) fn runs(&self, cx: &Context<Self>) -> Option<Stateful<Div>> {
        let session = self.app.read(cx).session().map(|session| session.info.id.clone())?;
        let runs: Vec<&Run> = self.runs.all.iter().filter(|run| run.session == session).collect();
        if runs.is_empty() {
            return None;
        }
        let heading =
            div().text_caption().text_color(hex(terminal::QUIET)).pb(px(4.0)).child("Run from the chat");
        Some(
            div()
                .id("runs")
                .flex_none()
                .max_h(px(MOST_HEIGHT))
                .overflow_y_scroll()
                .px(px(16.0))
                .pt(px(10.0))
                .pb(px(8.0))
                .border_b_1()
                .border_color(hex(terminal::HAIRLINE))
                .child(heading)
                .children(runs.into_iter().rev().map(|run| run_card(run, cx))),
        )
    }
}

async fn run(
    command: &str,
    folder: &Path,
    settings: &codez_backend::domain::Settings,
    output_file: &Path,
    sender: mpsc::UnboundedSender<String>,
    stop: &CancellationToken,
) -> anyhow::Result<BashResult> {
    let bash = Bash::new(folder, settings, Default::default())?;
    let on_output = move |text: String| {
        let _ = sender.send(text);
    };
    let control = Control { on_output: &on_output, stop };
    let time_limit = Some(Duration::from_secs(settings.command_timeout_s));
    let result = bash.run(command, time_limit, output_file, &control).await;
    let _ = std::fs::remove_file(output_file);
    result
}

fn run_card(run: &Run, cx: &Context<OutputPane>) -> Div {
    let id = run.id;
    let (dot, state) = match &run.ending {
        None => (terminal::PROMPT, "running".to_owned()),
        Some(ending) if ending.is_success => (terminal::QUIET, ending.text.clone()),
        Some(ending) => (terminal::ERROR, ending.text.clone()),
    };
    let first_line = run.command.lines().next().unwrap_or_default().to_owned();
    let first_line =
        if run.command.lines().nth(1).is_some() { format!("{first_line} …") } else { first_line };
    let button = match run.ending {
        None => stop_button(id, cx).into_any_element(),
        Some(_) => close_button(id, cx).into_any_element(),
    };
    let line = div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .h(px(28.0))
        .text_code()
        .child(div().flex_none().size(px(7.0)).rounded_full().bg(hex(dot)))
        .child(
            div()
                .id(("run-command", id))
                .flex_1()
                .min_w_0()
                .truncate()
                .text_color(hex(terminal::COMMAND))
                .tooltip(ui::tooltip(run.command.clone()))
                .child(format!("$ {first_line}")),
        )
        .child(
            div()
                .flex_none()
                .text_color(hex(terminal::QUIET))
                .when(run.ending.is_some(), |state| state.debug_selector(|| "run-ended".into()))
                .child(state),
        )
        .child(button);
    let end = end_of(&run.output);
    let end = match (end.is_empty(), &run.ending) {
        (true, None) => "No output yet.".to_owned(),
        (true, Some(_)) => "No output.".to_owned(),
        (false, _) => end,
    };
    let output = div()
        .ml(px(15.0))
        .mb(px(6.0))
        .px(px(10.0))
        .py(px(6.0))
        .rounded(px(6.0))
        .bg(hex(terminal::CARD))
        .text_code()
        .text_color(hex(terminal::QUIET))
        .child(end);
    div().child(line).child(output)
}

fn stop_button(id: usize, cx: &Context<OutputPane>) -> Stateful<Div> {
    div()
        .id(("stop-run", id))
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
            if let Some(run) = pane.runs.all.iter().find(|run| run.id == id) {
                run.stop.cancel();
            }
            cx.notify();
        }))
        .child("Stop")
}

fn close_button(id: usize, cx: &Context<OutputPane>) -> Stateful<Div> {
    div()
        .id(("close-run", id))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .size(px(22.0))
        .rounded(radius::ROW)
        .cursor_pointer()
        .hover(|button| button.bg(hex(terminal::CONTROL)))
        .active(|button| button.bg(hex(terminal::RAISED)))
        .on_mouse_down(MouseButton::Left, take_press)
        .tooltip(ui::tooltip("Remove"))
        .on_click(cx.listener(move |pane, _: &ClickEvent, _, cx| {
            pane.runs.all.retain(|run| run.id != id);
            cx.notify();
        }))
        .child(icon(IconName::Close, 13.0, hex(terminal::QUIET)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_output_keeps_its_end_from_a_line() {
        let mut output = String::new();
        for line in 0..30_000 {
            append(&mut output, &format!("line {line}\n"));
        }
        assert!(output.len() <= KEPT_BYTES);
        assert!(output.starts_with("line ") && output.ends_with("line 29999\n"));
        assert_eq!(end_of(&output).lines().count(), SHOWN_LINES);
        assert!(end_of(&output).ends_with("line 29999"));
        assert!(end_of(&output).starts_with(&format!("line {}", 30_000 - SHOWN_LINES)));
    }

    #[test]
    fn the_end_of_a_short_output_is_all_of_it() {
        assert_eq!(end_of("a\r\nb\n\n"), "a\nb");
        assert_eq!(end_of("one"), "one");
        assert_eq!(end_of(""), "");
    }

    #[test]
    fn the_ending_says_how_it_went() {
        let result = |exit_code, stopped| BashResult {
            output: String::new(),
            exit_code,
            timed_out: false,
            stopped,
            duration: Duration::from_millis(1200),
        };
        assert_eq!(
            ending_of(&result(Some(0), false)),
            Ending { text: "exit 0, 1.2s".into(), is_success: true }
        );
        assert!(!ending_of(&result(Some(2), false)).is_success);
        assert_eq!(ending_of(&result(None, true)).text, "stopped, 1.2s");
    }
}
