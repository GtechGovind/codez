//! The card of a plan the lead submits: what the user will see change, the risks, the tasks, and Approve.
//! An approved or older plan folds into one line; the approved one shows how far its tasks are.

use codez_backend::{
    domain::{Check, PlanTask},
    run::BeforeRun,
};
use gpui_kit::{AnyElement, Context, Div, FontWeight, Hsla, Stateful, div, prelude::*, px, relative};

use super::{
    pipeline::{self, PlanCard, PlanLook, StartChoices, TaskChange},
    state::Entry,
    view::SessionPage,
};
use crate::{
    theme::{
        Colors, colors, radius,
        tokens::{CODE_FONT, scaled},
    },
    ui::{Button, ButtonStyle},
};

/// The card of the plan at this entry.
pub fn plan_row(page: &SessionPage, entry: usize, cx: &mut Context<SessionPage>) -> Option<AnyElement> {
    let session = page.app.read(cx).session()?;
    let Entry::Plan(card) = session.entries.get(entry)? else { return None };
    let look = pipeline::plan_look(card, session.plan.as_ref(), session.newest_plan());
    // A fix is shown against the approved plan: what it adds, changes, keeps and removes.
    let approved = match look {
        PlanLook::Waiting { is_fix: true } => session
            .plan
            .as_ref()
            .and_then(|plan| plan.approved)
            .and_then(|version| session.plan_card(version))
            .map(|approved| approved.plan.tasks.clone()),
        _ => None,
    };
    let choices = match look {
        PlanLook::Waiting { is_fix } => {
            pipeline::start_choices(session.preflight.as_ref(), session.run.is_some(), is_fix, card.version())
        }
        _ => pipeline::start_choices(None, true, true, card.version()),
    };
    let card = card.clone();
    let colors = colors(cx).clone();
    let session_id = page.session.clone()?;
    Some(match look {
        PlanLook::Waiting { is_fix } => {
            waiting(&card, is_fix, approved.as_deref(), &choices, entry, session_id, cx).into_any_element()
        }
        look => {
            let branch = session.run.as_ref().map(|run| run.branch.clone());
            folded(&card, &look, branch.as_deref(), &colors).into_any_element()
        }
    })
}

fn waiting(
    card: &PlanCard,
    is_fix: bool,
    approved: Option<&[PlanTask]>,
    choices: &StartChoices,
    entry: usize,
    session_id: String,
    cx: &mut Context<SessionPage>,
) -> Stateful<Div> {
    let colors = &colors(cx).clone();
    let plan = &card.plan;
    let version = card.version();
    let chip = div()
        .flex_none()
        .px(px(8.0))
        .py(px(2.0))
        .rounded(radius::PILL)
        .bg(colors.fill)
        .text_size(scaled(11.5))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(colors.soft)
        .child(pipeline::plan_chip(plan));
    let fix = is_fix.then(|| {
        div()
            .text_size(scaled(13.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(colors.accent)
            .child("a fix · needs your OK because it changes files")
    });
    let summary = approved.map(|approved| {
        div()
            .debug_selector(|| "plan-fix-summary".into())
            .mt(px(4.0))
            .text_size(scaled(12.5))
            .text_color(colors.secondary)
            .child(format!("Against the approved plan: {}", pipeline::change_summary(approved, &plan.tasks)))
    });
    let header = div()
        .flex()
        .items_center()
        .gap(px(10.0))
        .child(
            div()
                .flex_none()
                .text_size(scaled(16.0))
                .font_weight(FontWeight::BOLD)
                .child(format!("Plan v{version}")),
        )
        .child(chip)
        .children(fix)
        .child(div().flex_1())
        .child(
            div()
                .flex_none()
                .text_size(scaled(13.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.accent)
                .child("waiting for you"),
        );
    let sees = plan.sees.iter().map(|line| {
        div()
            .flex()
            .gap(px(8.0))
            .text_size(scaled(14.0))
            .text_color(colors.ink)
            .child(div().flex_none().child("•"))
            .child(div().flex_1().min_w_0().child(line.clone()))
    });
    let risks = plan.risks.iter().map(|risk| format!("Risk: {risk}"));
    let not_included = plan.not_included.iter().map(|left_out| format!("Not included: {left_out}"));
    let risks: Vec<Div> = risks
        .chain(not_included)
        .map(|line| div().text_size(scaled(13.5)).text_color(colors.soft).child(line))
        .collect();
    let has_risks = !risks.is_empty();
    let removed = approved.map(|approved| pipeline::removed_tasks(approved, &plan.tasks)).unwrap_or_default();
    let rows = plan
        .tasks
        .iter()
        .map(|task| (task, approved.map(|approved| pipeline::task_change(approved, task))))
        .chain(removed.into_iter().map(|task| (task, Some(TaskChange::Removed))));
    let tasks = rows.enumerate().map(|(index, (task, change))| {
        let is_removed = change == Some(TaskChange::Removed);
        let (label, color) = match is_removed {
            true => ("removed", colors.faint),
            false => check_look(task.check, colors),
        };
        let mark = change.map(|change| {
            let color = match change {
                TaskChange::Added => colors.done_text,
                TaskChange::Changed => colors.accent,
                TaskChange::Same => colors.faint,
                TaskChange::Removed => colors.stop_text,
            };
            div()
                .flex_none()
                .w(px(14.0))
                .font_family(CODE_FONT)
                .text_size(scaled(15.0))
                .font_weight(FontWeight::BOLD)
                .text_color(color)
                .child(change.mark())
        });
        div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .py(px(7.0))
            .when(index > 0, |row| row.border_t_1().border_color(colors.hairline))
            .when(is_removed, |row| row.opacity(0.6))
            .children(mark)
            .child(
                div()
                    .flex_none()
                    .w(px(26.0))
                    .font_family(CODE_FONT)
                    .text_size(scaled(12.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors.secondary)
                    .child(task.id.clone()),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(scaled(14.0))
                            .font_weight(FontWeight::MEDIUM)
                            .child(task.title.clone()),
                    )
                    .child(
                        div()
                            .text_size(scaled(12.0))
                            .text_color(colors.secondary)
                            .child(pipeline::task_detail(task, plan.size)),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .text_size(scaled(12.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(color)
                    .child(label),
            )
    });
    let baseline = (!plan.baseline.is_empty()).then(|| {
        div()
            .mt(px(8.0))
            .px(px(12.0))
            .py(px(6.0))
            .rounded(px(8.0))
            .bg(colors.group)
            .text_size(scaled(12.5))
            .text_color(colors.secondary)
            .child(format!("Before starting: {}", plan.baseline))
    });
    let approve_button = |id: &'static str, (label, before): (String, BeforeRun), style| {
        let page = cx.entity();
        let session_id = session_id.clone();
        Button::new((id, entry), label, style).on_click(move |_, _, cx| {
            let session_id = session_id.clone();
            page.update(cx, |page, cx| {
                page.app.update(cx, |app, cx| app.approve_plan(&session_id, version, before, cx))
            });
        })
    };
    let approve = approve_button("plan-approve", choices.approve.clone(), ButtonStyle::Primary);
    let other = choices.other.clone().map(|other| {
        div().debug_selector(|| "plan-approve-other".into()).child(approve_button(
            "plan-approve-other",
            other,
            ButtonStyle::Secondary,
        ))
    });
    let notice = choices.notice.clone().map(|notice| {
        div()
            .debug_selector(|| "plan-folder-notice".into())
            .mt(px(12.0))
            .px(px(12.0))
            .py(px(8.0))
            .rounded(px(8.0))
            .bg(colors.accent.opacity(0.08))
            .text_size(scaled(13.0))
            .text_color(colors.ink)
            .child(notice)
    });
    let change = Button::new(("plan-change", entry), "Change…", ButtonStyle::Secondary).on_click({
        let page = cx.entity();
        move |_, _, cx| page.update(cx, |page, cx| page.app.update(cx, |app, cx| app.change_plan(cx)))
    });
    let footer = div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .mt(px(14.0))
        .child(div().debug_selector(|| "plan-approve".into()).child(approve))
        .children(other)
        .child(div().debug_selector(|| "plan-change".into()).child(change))
        // Wraps on a narrow card, rather than run past its edge.
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_right()
                .text_size(scaled(12.0))
                .text_color(colors.faint)
                .child(choices.note),
        );
    div()
        .id(("plan", entry))
        .debug_selector(|| "plan-card".into())
        .flex()
        .flex_col()
        .w_full()
        .px(px(16.0))
        .py(px(14.0))
        .rounded(px(14.0))
        .border(px(1.5))
        .border_color(colors.accent)
        .bg(colors.card)
        .text_color(colors.ink)
        .child(header)
        .children(summary)
        .child(section("What you will see change", colors))
        .child(div().flex().flex_col().gap(px(2.0)).children(sees))
        .when(has_risks, |card| {
            card.child(section("Risks · not included", colors))
                .child(div().flex().flex_col().gap(px(2.0)).children(risks))
        })
        .child(div().flex().justify_between().child(section("Tasks", colors)).child(section("check", colors)))
        .child(div().flex().flex_col().children(tasks))
        .children(baseline)
        .children(notice)
        .child(footer)
}

/// One line: approved with its progress, replaced, or answered.
fn folded(card: &PlanCard, look: &PlanLook, branch: Option<&str>, colors: &Colors) -> Div {
    let version = card.version();
    let (words, progress) = match look {
        PlanLook::Approved { done, total } => {
            let on = branch.map(|branch| format!(" · on {branch}")).unwrap_or_default();
            (format!("approved · {done} of {total} done{on}"), Some(*done as f32 / (*total).max(1) as f32))
        }
        PlanLook::Replaced { by } => (format!("replaced by v{by}"), None),
        PlanLook::Answered if card.answer.as_deref().is_some_and(|answer| !answer.is_empty()) => {
            ("you asked for changes".into(), None)
        }
        _ => ("not approved".into(), None),
    };
    let line = div()
        .flex()
        .items_baseline()
        .gap(px(12.0))
        .child(
            div()
                .flex_none()
                .text_size(scaled(15.0))
                .font_weight(FontWeight::BOLD)
                .text_color(colors.ink)
                .child(format!("Plan v{version}")),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(scaled(13.0))
                .text_color(colors.secondary)
                .child(words),
        );
    let bar = progress.map(|share| {
        div()
            .mt(px(10.0))
            .h(px(6.0))
            .w_full()
            .rounded(px(3.0))
            .bg(colors.fill)
            .child(div().h_full().w(relative(share.clamp(0.0, 1.0))).rounded(px(3.0)).bg(colors.done))
    });
    div()
        .debug_selector(|| "plan-folded".into())
        .flex()
        .flex_col()
        .w_full()
        .px(px(16.0))
        .py(px(12.0))
        .rounded(px(14.0))
        .border_1()
        .border_color(colors.line)
        .bg(colors.card)
        .child(line)
        .children(bar)
}

/// `WHAT YOU WILL SEE CHANGE`
fn section(title: &str, colors: &Colors) -> Div {
    div()
        .mt(px(14.0))
        .mb(px(4.0))
        .text_size(scaled(11.0))
        .font_weight(FontWeight::BOLD)
        .text_color(colors.faint)
        .child(title.to_uppercase())
}

/// New test is accent, stays green the done text, you check purple.
fn check_look(check: Check, colors: &Colors) -> (&'static str, Hsla) {
    let color = match check {
        Check::NewTest => colors.accent,
        Check::StaysGreen => colors.done_text,
        Check::YouCheck => colors.purple,
    };
    (pipeline::check_label(check), color)
}
