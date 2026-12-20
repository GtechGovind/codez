//! The commands that the user ran from a reply, with ▶ on a shell block: above the terminal, each with its
//! output as it comes, how it ended, and Stop. They run with the bash of the backend, in the folder of the
//! session, with its time limit and output limit, and they are not part of the transcript.

use std::{
    path::Path,
    time::{Duration, Instant},
};

use codez_backend::tools::bash::{Bash, BashResult, Control};
use gpui_kit::{ClickEvent, Context, Div, MouseButton, SharedString, Stateful, Task, div, prelude::*};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::{
    OutputPane,
    cards::{Dot, Line, hover_action, line_row, output_box, pill},
    state::{Extra, Placed, Tab},
};
use crate::{
    features::session::{hints::seconds_text, words::clock},
    theme::colors,
    ui::{self, take_press},
};

/// The end of the output that a command shows.
const SHOWN_LINES: usize = 12;
/// What is kept of a long output, from its end.
const KEPT_BYTES: usize = 200_000;

#[derive(Default)]
pub(super) struct Runs {
    all: Vec<Run>,
    next: usize,
    /// Draws again in a second, for the clock of a command that runs and prints nothing. The app redraws
    /// only while a task of the agent runs.
    clock: Option<Task<()>>,
}

struct Run {
    id: usize,
    session: String,
    command: String,
    /// How many commands the session had when it started.
    after: usize,
    started: Instant,
    output: String,
    /// How it ended: `1.2s`, `exit 1 · 0.3s`. `None` while it runs.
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
    let seconds = seconds_text(result.duration.as_secs_f64());
    let text = match result.exit_code {
        _ if result.stopped => format!("stopped · {seconds}"),
        _ if result.timed_out => format!("timed out · {seconds}"),
        Some(0) => seconds,
        Some(code) => format!("exit {code} · {seconds}"),
        None => format!("killed · {seconds}"),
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
        let after = app.session().map_or(0, |session| session.commands().count());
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
            after,
            started: Instant::now(),
            output: String::new(),
            ending: None,
            stop,
            _task: task,
        });
        cx.notify();
    }
}

impl OutputPane {
    /// Draws again in a second while a command of the user runs.
    pub(super) fn keep_run_clock(&mut self, cx: &Context<Self>) {
        if self.runs.clock.is_some() || self.runs.all.iter().all(|run| run.ending.is_some()) {
            return;
        }
        self.runs.clock = Some(cx.spawn(async move |pane, cx| {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            let _ = pane.update(cx, |pane, cx| {
                pane.runs.clock = None;
                cx.notify();
            });
        }));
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

impl OutputPane {
    /// The commands that the user ran in this session, and where they go: after the commands of the session
    /// that were there when they started.
    pub(super) fn placed_runs(&self, session: &str) -> Vec<Placed> {
        let runs = self.runs.all.iter().filter(|run| run.session == session);
        let placed = runs.map(|run| Placed {
            extra: Extra::Run(run.id),
            after: run.after,
            is_running: run.ending.is_none(),
            has_failed: run.ending.as_ref().is_some_and(|ending| !ending.is_success),
        });
        placed.collect()
    }

    /// A command that the user ran: what it is, how it went, and Stop or, while the mouse is on it, Remove.
    pub(super) fn run_row(&self, id: usize, cx: &Context<Self>) -> Stateful<Div> {
        let Some(run) = self.runs.all.iter().find(|run| run.id == id) else { return div().id(("run", id)) };
        let colors = colors(cx);
        let group: SharedString = format!("run-{id}").into();
        let (dot, right) = match &run.ending {
            None => {
                let time = clock(run.started.elapsed().as_secs_f64());
                (Dot::Running, stop_button(id, time, cx).into_any_element())
            }
            Some(ending) => {
                let color = if ending.is_success { colors.faint } else { colors.stop_text };
                let state = div()
                    .text_color(color)
                    .debug_selector(|| "run-ended".into())
                    .group_hover(group.clone(), |state| state.opacity(0.0))
                    .child(ending.text.clone());
                let remove = hover_action(("remove-run", id), "Remove", group.clone(), cx).on_click(
                    cx.listener(move |pane, _: &ClickEvent, _, cx| {
                        cx.stop_propagation();
                        pane.runs.all.retain(|run| run.id != id);
                        cx.notify();
                    }),
                );
                let dot = if ending.is_success { Dot::Good } else { Dot::Bad };
                (dot, div().relative().flex().justify_end().child(state).child(remove).into_any_element())
            }
        };
        let first = run.command.lines().next().unwrap_or_default();
        let title =
            if run.command.lines().nth(1).is_some() { format!("{first} …") } else { first.to_owned() };
        let line = Line {
            dot,
            title: title.into(),
            command: "run with ▶ from the chat".into(),
            tag: Some("You"),
            right,
        };
        line_row(("run", id), group, line, cx)
            .cursor_pointer()
            .tooltip(ui::tooltip(run.command.clone()))
            .on_mouse_down(MouseButton::Left, take_press)
            .on_click(cx.listener(move |pane, _: &ClickEvent, _, cx| pane.toggle_extra(Extra::Run(id), cx)))
    }

    /// The end of what a command of the user printed.
    pub(super) fn run_output(&self, id: usize, cx: &Context<Self>) -> Div {
        let Some(run) = self.runs.all.iter().find(|run| run.id == id) else { return div() };
        let end = end_of(&run.output);
        let end = match (end.is_empty(), &run.ending) {
            (true, None) => "No output yet.".to_owned(),
            (true, Some(_)) => "No output.".to_owned(),
            (false, _) => end,
        };
        output_box(end, cx)
    }
}

fn stop_button(id: usize, time: String, cx: &Context<OutputPane>) -> Stateful<Div> {
    pill(("stop-run", id), format!("Stop · {time}"), cx).on_click(cx.listener(
        move |pane, _: &ClickEvent, _, cx| {
            cx.stop_propagation();
            if let Some(run) = pane.runs.all.iter().find(|run| run.id == id) {
                run.stop.cancel();
            }
            cx.notify();
        },
    ))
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
        assert_eq!(ending_of(&result(Some(0), false)), Ending { text: "1.2s".into(), is_success: true });
        assert!(!ending_of(&result(Some(2), false)).is_success);
        assert_eq!(ending_of(&result(None, true)).text, "stopped · 1.2s");
        assert_eq!(ending_of(&result(Some(2), false)).text, "exit 2 · 1.2s");
    }
}
