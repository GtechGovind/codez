//! Pipeline phase 1: the Progress tab of the side panel. The plan of the session, the questions that wait,
//! and each task with its status, grouped in waves. See `.context/pipeline.md`.
//!
//! What it shows is made once per change of the plan or the questions, as plain data, and only drawn on
//! each render.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use codez_backend::domain::{OpenQuestion, Plan, PlanTask, Size, TaskStatus};
use gpui_kit::{
    Context, Div, Hsla, MouseButton, SharedString, Task, Transformation, div, percentage, prelude::*, px,
};

use super::OutputPane;
use crate::{
    app::SessionState,
    features::session::state::Entry,
    theme::{
        colors, radius,
        tokens::{Colors, TextStyles, scaled},
    },
    ui::{IconName, fixed_icon, take_press},
};

/// After this many redos the user decides (pipeline v16, section 7).
const MOST_REDOS: u32 = 2;

/// The label of the tab: how many tasks are done, of those not dropped.
pub fn tab_label(plan: &Plan) -> String {
    let (done, all) = plan.progress();
    format!("Progress {done}/{all}")
}

/// The tasks in waves, by their places in the plan: wave 1 needs nothing, wave k needs only tasks of earlier
/// waves. `None` if a task needs one that is not in the plan, or the needs go round.
pub fn waves(plan: &Plan) -> Option<Vec<Vec<usize>>> {
    let tasks = &plan.tasks;
    let mut wave: Vec<Option<usize>> = vec![None; tasks.len()];
    // Each round places at least one task, or the needs cannot be met.
    while wave.iter().any(Option::is_none) {
        let mut placed = false;
        for at in 0..tasks.len() {
            if wave[at].is_some() {
                continue;
            }
            let mut deepest = Some(0);
            for need in &tasks[at].needs {
                let need_at = tasks.iter().position(|task| task.id == *need)?;
                deepest = match (deepest, wave[need_at]) {
                    (Some(deepest), Some(need_wave)) => Some(deepest.max(need_wave + 1)),
                    _ => None,
                };
            }
            if let Some(deepest) = deepest {
                wave[at] = Some(deepest);
                placed = true;
            }
        }
        if !placed {
            return None;
        }
    }
    let count = wave.iter().flatten().max().map_or(0, |last| last + 1);
    let mut waves = vec![Vec::new(); count];
    for (at, wave) in wave.into_iter().enumerate() {
        waves[wave?].push(at);
    }
    Some(waves)
}

/// The shape of a status icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Shape {
    Ring,
    RingDot,
    Check,
    Arrow,
    Slash,
    Dash,
}

/// The colour of a status, by its role in the theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tone {
    Idle,
    Working,
    Review,
    Done,
    Stop,
    Faint,
}

impl Tone {
    /// Of the icon.
    fn mark(self, colors: &Colors) -> Hsla {
        match self {
            Self::Idle => colors.idle,
            Self::Working => colors.working,
            Self::Review => colors.purple,
            Self::Done => colors.done,
            Self::Stop => colors.stop,
            Self::Faint => colors.faint,
        }
    }

    /// Of the line below the title.
    fn text(self, colors: &Colors) -> Hsla {
        match self {
            Self::Idle => colors.secondary,
            Self::Working => colors.working_text,
            Self::Review => colors.purple,
            Self::Done => colors.done_text,
            Self::Stop => colors.stop_text,
            Self::Faint => colors.faint,
        }
    }
}

/// The icon of each status: no two look the same.
pub fn icon_of(status: TaskStatus) -> (Shape, Tone) {
    match status {
        TaskStatus::Todo => (Shape::Ring, Tone::Idle),
        TaskStatus::Building => (Shape::RingDot, Tone::Working),
        TaskStatus::Review => (Shape::RingDot, Tone::Review),
        TaskStatus::Done => (Shape::Check, Tone::Done),
        TaskStatus::Redo => (Shape::Arrow, Tone::Working),
        TaskStatus::Blocked => (Shape::Slash, Tone::Stop),
        TaskStatus::Dropped => (Shape::Dash, Tone::Faint),
    }
}

/// "T1, T2 and T3".
fn listed(ids: &[&str]) -> String {
    match ids {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

/// The tasks it needs that are not done yet.
fn missing_needs<'a>(plan: &'a Plan, task: &'a PlanTask) -> Vec<&'a str> {
    let is_done = |id: &str| plan.task(id).is_some_and(|need| need.status == TaskStatus::Done);
    task.needs.iter().map(String::as_str).filter(|id| !is_done(id)).collect()
}

/// The second line of a task: its status in words, and its note.
pub fn status_line(plan: &Plan, task: &PlanTask) -> String {
    let words = match task.status {
        TaskStatus::Todo => match missing_needs(plan, task)[..] {
            [] => "todo".to_owned(),
            ref missing => format!("todo · waits for {}", listed(missing)),
        },
        TaskStatus::Building => "building".to_owned(),
        TaskStatus::Review => "in review".to_owned(),
        TaskStatus::Done => "done".to_owned(),
        TaskStatus::Redo => match task.redos {
            0 => "redo".to_owned(),
            redos @ 1..=MOST_REDOS => format!("redo {redos} of {MOST_REDOS}"),
            redos => format!("redo {redos} · you decide"),
        },
        TaskStatus::Blocked => match missing_needs(plan, task)[..] {
            [] => "blocked".to_owned(),
            ref missing => format!("waits for {} to be merged", listed(missing)),
        },
        TaskStatus::Dropped => "dropped".to_owned(),
    };
    match task.note.trim() {
        "" => words,
        note => format!("{words} · {note}"),
    }
}

/// One task as the tab shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct TaskRow {
    pub status: TaskStatus,
    /// "T1  Model lists"
    pub title: SharedString,
    pub owner: SharedString,
    pub line: SharedString,
}

/// Tasks under one title: a wave, or all of them.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub title: SharedString,
    pub tasks: Vec<TaskRow>,
}

/// One open question as the tab shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct QuestionRow {
    pub id: String,
    /// "T3 · providers without a key?"
    pub title: SharedString,
    /// "waiting for you · safe, suggested in 24 min"
    pub line: SharedString,
    /// Where its card is in the chat, for the Answer link. `None` for a subchat's, which the lead answers.
    pub entry: Option<usize>,
}

/// Everything the tab shows.
#[derive(Debug, Clone, PartialEq)]
pub struct ProgressView {
    /// "Plan v2 · Big"
    pub title: SharedString,
    /// "approved", "waits for your OK" or "finished".
    pub state: SharedString,
    pub questions: Vec<QuestionRow>,
    pub groups: Vec<Group>,
}

fn size_name(size: Size) -> &'static str {
    match size {
        Size::Tiny => "Tiny",
        Size::Normal => "Normal",
        Size::Big => "Big",
    }
}

/// "in 24 min", "in 2 h 5 min", "now".
fn time_left(ms: u64) -> String {
    let minutes = ms.div_ceil(60_000);
    match minutes {
        0 => "now".to_owned(),
        1..60 => format!("in {minutes} min"),
        _ if minutes.is_multiple_of(60) => format!("in {} h", minutes / 60),
        _ => format!("in {} h {} min", minutes / 60, minutes % 60),
    }
}

/// Milliseconds since 1970.
pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_millis() as u64)
}

impl ProgressView {
    /// `own_id` is the session shown: a question of another session is a subchat's. `entry_of` finds the
    /// card of a question in the chat by its id.
    pub fn new(
        plan: &Plan,
        questions: &[OpenQuestion],
        own_id: &str,
        now_ms: u64,
        entry_of: impl Fn(&str) -> Option<usize>,
    ) -> Self {
        let approval = match (plan.is_finished, plan.approved == Some(plan.version)) {
            (true, _) => "finished",
            (false, true) => "approved",
            (false, false) => "waits for your OK",
        };
        let questions =
            questions.iter().map(|open| question_row(plan, open, own_id, now_ms, &entry_of)).collect();
        let row = |task: &PlanTask| TaskRow {
            status: task.status,
            title: format!("{}  {}", task.id, task.title).into(),
            owner: task.owner.clone().unwrap_or_default().into(),
            line: status_line(plan, task).into(),
        };
        let groups = match waves(plan) {
            Some(waves) if waves.len() > 1 => waves
                .iter()
                .enumerate()
                .map(|(wave, tasks)| Group {
                    title: format!("WAVE {}", wave + 1).into(),
                    tasks: tasks.iter().map(|at| row(&plan.tasks[*at])).collect(),
                })
                .collect(),
            _ if plan.tasks.is_empty() => Vec::new(),
            _ => vec![Group { title: "TASKS".into(), tasks: plan.tasks.iter().map(row).collect() }],
        };
        Self {
            title: format!("Plan v{} · {}", plan.version, size_name(plan.size)).into(),
            state: approval.into(),
            questions,
            groups,
        }
    }

    /// Of the session shown, if it has a plan.
    pub fn of(session: &SessionState, now_ms: u64) -> Option<Self> {
        let plan = session.plan.as_ref()?;
        let entry_of = |id: &str| {
            session.entries.iter().position(|entry| match entry {
                Entry::Question(card) => card.call_id == id,
                Entry::Command(command) => command.call_id == id,
                _ => false,
            })
        };
        let mut view = Self::new(plan, &session.questions, &session.info.id, now_ms, entry_of);
        if let Some(run) = &session.run {
            view.state = format!("{} · on {}", view.state, run.branch).into();
        }
        Some(view)
    }
}

fn question_row(
    plan: &Plan,
    open: &OpenQuestion,
    own_id: &str,
    now_ms: u64,
    entry_of: &impl Fn(&str) -> Option<usize>,
) -> QuestionRow {
    let question = &open.question;
    let is_subchat = open.session_id != own_id;
    let task = plan.tasks.iter().find(|task| task.owner.as_deref() == Some(open.session_id.as_str()));
    let asker = match (task, question.from.trim()) {
        (Some(task), _) if is_subchat => Some(task.id.clone()),
        (_, "") => None,
        (_, from) => Some(from.to_owned()),
    };
    let title = match asker {
        Some(asker) => format!("{asker} · {}", question.question.trim()),
        None => question.question.trim().to_owned(),
    };
    let who = if is_subchat { "lead answering" } else { "waiting for you" };
    let timeout = match (open.times_out_at, question.risky) {
        (Some(at), _) => Some(format!("safe, suggested {}", time_left(at.saturating_sub(now_ms)))),
        (None, true) => Some("risky, waits".to_owned()),
        (None, false) => None,
    };
    let line = match timeout {
        Some(timeout) => format!("{who} · {timeout}"),
        None => who.to_owned(),
    };
    let entry = if is_subchat { None } else { entry_of(&open.id) };
    QuestionRow { id: open.id.clone(), title: title.into(), line: line.into(), entry }
}

/// What the tab keeps between renders.
#[derive(Default)]
pub(super) struct Progress {
    /// What `view` was made from: the session, its plan and questions, and the minute.
    made_from: Option<(String, Option<Plan>, Vec<OpenQuestion>, u64)>,
    pub(super) view: Option<ProgressView>,
    /// Draws again when the minutes of a timeout change.
    timer: Option<Task<()>>,
}

impl OutputPane {
    /// Makes the view again if the plan, the questions or the minute changed.
    pub(super) fn update_progress(&mut self, cx: &mut Context<Self>) {
        let app = self.app.clone();
        let session = app.read(cx).session();
        let Some(session) = session else { return };
        let now = now_ms();
        let has_timeouts = session.questions.iter().any(|open| open.times_out_at.is_some());
        let minute = if has_timeouts { now / 60_000 } else { 0 };
        let progress = &mut self.progress;
        let is_same = progress.made_from.as_ref().is_some_and(|(id, plan, questions, made_minute)| {
            *id == session.info.id
                && *plan == session.plan
                && *questions == session.questions
                && *made_minute == minute
        });
        if !is_same {
            progress.view = ProgressView::of(session, now);
            progress.made_from =
                Some((session.info.id.clone(), session.plan.clone(), session.questions.clone(), minute));
        }
        if has_timeouts && progress.timer.is_none() {
            let wait = Duration::from_millis(60_000 - now % 60_000 + 50);
            progress.timer = Some(cx.spawn(async move |pane, cx| {
                cx.background_executor().timer(wait).await;
                let _ = pane.update(cx, |pane, cx| {
                    pane.progress.timer = None;
                    cx.notify();
                });
            }));
        }
    }

    /// The view of the tab, for tests.
    pub fn progress_view(&self) -> Option<&ProgressView> {
        self.progress.view.as_ref()
    }

    pub(super) fn progress(&self, cx: &Context<Self>) -> Div {
        let colors = colors(cx).clone();
        let page = div().flex().flex_col().flex_1().min_h_0();
        let Some(view) = &self.progress.view else {
            let note = div().px(px(16.0)).py(px(8.0)).text_caption().text_color(colors.secondary);
            return page.pt(px(8.0)).child(note.child("The plan of this session shows here."));
        };
        let heading = |title: &'static str| {
            div()
                .px(px(16.0))
                .pt(px(14.0))
                .pb(px(6.0))
                .text_size(scaled(11.0))
                .font_weight(gpui_kit::FontWeight::BOLD)
                .text_color(colors.faint)
                .child(title)
        };
        let top = div()
            .flex()
            .items_baseline()
            .justify_between()
            .px(px(16.0))
            .pt(px(16.0))
            .child(
                div()
                    .text_size(scaled(14.0))
                    .font_weight(gpui_kit::FontWeight::BOLD)
                    .child(view.title.clone()),
            )
            .child(div().text_size(scaled(12.0)).text_color(colors.secondary).child(view.state.clone()));
        let questions = (!view.questions.is_empty()).then(|| {
            div()
                .flex()
                .flex_col()
                .child(heading("OPEN QUESTIONS"))
                .children(view.questions.iter().map(|question| self.question_card(question, &colors, cx)))
        });
        let groups = view.groups.iter().map(|group| {
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .px(px(16.0))
                        .pt(px(14.0))
                        .pb(px(6.0))
                        .text_size(scaled(11.0))
                        .font_weight(gpui_kit::FontWeight::BOLD)
                        .text_color(colors.faint)
                        .child(group.title.clone()),
                )
                .children(group.tasks.iter().map(|task| task_card(task, &colors)))
        });
        page.child(
            div()
                .id("progress")
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .pb(px(16.0))
                .child(top)
                .children(questions)
                .children(groups),
        )
    }

    fn question_card(&self, question: &QuestionRow, colors: &Colors, cx: &Context<Self>) -> Div {
        let answer = question.entry.map(|entry| {
            let accent = colors.accent;
            div()
                .id(SharedString::from(format!("answer-{}", question.id)))
                .flex_none()
                .text_size(scaled(12.5))
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .text_color(accent)
                .cursor_pointer()
                .hover(|link| link.opacity(0.8))
                .on_mouse_down(MouseButton::Left, take_press)
                .on_click(cx.listener(move |pane, _, _, cx| {
                    pane.app.update(cx, |app, cx| app.show_in_chat(entry, cx));
                }))
                .child("Answer")
        });
        div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .mx(px(12.0))
            .mb(px(6.0))
            .px(px(12.0))
            .py(px(8.0))
            .rounded(radius::ROW)
            .bg(colors.accent.opacity(0.1))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(scaled(13.0))
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .text_color(colors.ink)
                            .child(question.title.clone()),
                    )
                    .child(
                        div().text_size(scaled(12.0)).text_color(colors.accent).child(question.line.clone()),
                    ),
            )
            .children(answer)
    }
}

fn task_card(task: &TaskRow, colors: &Colors) -> Div {
    let (_, tone) = icon_of(task.status);
    let title_color = if task.status == TaskStatus::Dropped { colors.faint } else { colors.ink };
    div()
        .flex()
        .gap(px(8.0))
        .mx(px(12.0))
        .mb(px(6.0))
        .px(px(10.0))
        .py(px(8.0))
        .rounded(radius::ROW)
        .border_1()
        .border_color(colors.line)
        .bg(colors.card)
        .child(div().flex_none().pt(px(2.0)).child(status_icon(task.status, colors)))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(2.0))
                .child(
                    div()
                        .flex()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(scaled(13.0))
                                .text_color(title_color)
                                .child(task.title.clone()),
                        )
                        .child(
                            div()
                                .flex_none()
                                .text_size(scaled(12.0))
                                .text_color(colors.faint)
                                .child(task.owner.clone()),
                        ),
                )
                .child(div().text_size(scaled(12.0)).text_color(tone.text(colors)).child(task.line.clone())),
        )
}

/// The icon of a status, 16 px: rings, dots and marks from the theme's colours.
pub fn status_icon(status: TaskStatus, colors: &Colors) -> Div {
    const SIZE: f32 = 16.0;
    let (shape, tone) = icon_of(status);
    let color = tone.mark(colors);
    let circle = || div().flex().flex_none().items_center().justify_center().size(px(SIZE)).rounded_full();
    let ring = |width: f32| circle().border(px(width)).border_color(color);
    match shape {
        Shape::Ring => ring(1.5),
        Shape::RingDot => ring(2.0).child(div().size(px(6.0)).rounded_full().bg(color)),
        Shape::Check => circle().bg(color).child(fixed_icon(IconName::Check, 10.0, colors.on_accent)),
        Shape::Arrow => ring(2.0).child(fixed_icon(IconName::Resume, 9.0, color)),
        Shape::Slash => ring(1.8).child(
            fixed_icon(IconName::Minus, 13.0, color)
                .with_transformation(Transformation::rotate(percentage(0.875))),
        ),
        Shape::Dash => ring(1.5).child(fixed_icon(IconName::Minus, 10.0, color)),
    }
}
