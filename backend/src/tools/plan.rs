//! The `plan` tool: the plan of a top-level session, kept in `<session folder>/plan.json`. See
//! `.context/pipeline.md`.
//!
//! `submit` waits for the user, through the [`crate::questions`] hub: [`crate::Backend::approve_plan`] or a
//! change request with [`crate::Backend::answer_question`].

use std::{
    path::Path,
    sync::{Mutex, PoisonError},
};

use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use super::{Pipeline, ToolSpec};
use crate::{
    domain::{
        Check, Decision, Event, OpenQuestion, Plan, PlanInput, PlanTask, Question, Size, Source, TaskStatus,
    },
    files::{read_json, write_json},
    questions::{Reply, now_ms},
    run::{Preflight, Runs},
};

/// The name of the plan's file in the session's folder.
pub const PLAN_FILE: &str = "plan.json";
/// How many times a task may go to redo before the user decides.
pub const MAX_REDOS: u32 = 2;

/// Held while a plan file is read and written, so that the tool and the app do not lose a change.
static LOCK: Mutex<()> = Mutex::new(());

pub fn spec() -> ToolSpec {
    ToolSpec {
        name: "plan",
        description: include_str!("../../prompts/plan_tool.md"),
        input: json!({
            "type": "object",
            "properties": {
                "action": { "type": "string", "enum": ["submit", "tiny", "task", "decide", "finish", "show"] },
                "size": { "type": "string", "enum": ["normal", "big"] },
                "sees": { "type": "array", "items": { "type": "string" } },
                "risks": { "type": "array", "items": { "type": "string" } },
                "not_included": { "type": "array", "items": { "type": "string" } },
                "baseline": { "type": "string" },
                "tasks": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {
                            "id": { "type": "string" },
                            "title": { "type": "string" },
                            "files": { "type": "array", "items": { "type": "string" } },
                            "needs": { "type": "array", "items": { "type": "string" } },
                            "check": { "type": "string", "enum": ["new_test", "stays_green", "you_check"] }
                        },
                        "required": ["id", "title", "files", "check"]
                    }
                },
                "reason": { "type": "string" },
                "files": { "type": "array", "items": { "type": "string" } },
                "id": { "type": "string" },
                "status": {
                    "type": "string",
                    "enum": ["todo", "building", "review", "done", "redo", "blocked", "dropped"]
                },
                "note": { "type": "string" },
                "owner": { "type": "string" },
                "text": { "type": "string" },
                "source": { "type": "string", "enum": ["user", "plan", "code"] },
                "evidence": { "type": "string" }
            },
            "required": ["action"],
            "additionalProperties": false
        }),
    }
}

/// The plan in `file`, or `None` if there is none yet.
pub fn read(file: &Path) -> Result<Option<Plan>> {
    let _lock = LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    read_unlocked(file)
}

fn read_unlocked(file: &Path) -> Result<Option<Plan>> {
    match file.exists() {
        true => read_json(file).map(Some),
        false => Ok(None),
    }
}

/// Reads the plan, lets `edit` change it, and writes it if there is one then.
fn change<T>(file: &Path, edit: impl FnOnce(&mut Option<Plan>) -> Result<T>) -> Result<T> {
    let _lock = LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let mut plan = read_unlocked(file)?;
    let result = edit(&mut plan)?;
    if let Some(plan) = &plan {
        write_json(file, plan)?;
    }
    Ok(result)
}

/// The user approves `version`. Refused if the plan has a newer version, or none.
pub fn approve(file: &Path, version: u32) -> Result<Plan> {
    change(file, |plan| {
        let plan = plan.as_mut().context("this session has no plan")?;
        ensure!(plan.version == version, "the plan is at version {} now, not {version}", plan.version);
        plan.approved = Some(version);
        Ok(plan.clone())
    })
}

pub async fn call(
    pipeline: &Pipeline,
    call_id: &str,
    input: &Value,
    stop: &CancellationToken,
) -> Result<String> {
    let file = &pipeline.plan_file;
    let (plan, text) = match PlanInput::from_input(input)? {
        PlanInput::Submit { size, sees, risks, not_included, tasks, baseline } => {
            let new = Plan {
                version: 0,
                size,
                sees,
                risks,
                not_included,
                tasks,
                decisions: Vec::new(),
                baseline,
                approved: None,
                is_finished: false,
            };
            let plan = change(file, |plan| Ok(submit(plan, new)))?;
            pipeline.send(Event::PlanUpdated { plan: Box::new(plan.clone()) });
            return wait_for_approval(pipeline, call_id, &plan, stop).await;
        }
        PlanInput::Tiny { reason, files } => {
            let (plan, text) = change(file, |plan| tiny(plan, reason, files))?;
            (plan, format!("{text}{}", start_run(pipeline)?))
        }
        PlanInput::Task { id, status, note, owner } => {
            change(file, |plan| move_task(have(plan)?, &id, status, note, owner))?
        }
        PlanInput::Decide { text, source, evidence } => change(file, |plan| {
            ensure!(!text.trim().is_empty(), "write the decision in `text`");
            let plan = have(plan)?;
            let id = format!("D{}", plan.decisions.len() + 1);
            plan.decisions.push(Decision { id: id.clone(), text, source, evidence });
            Ok((plan.clone(), format!("Recorded {id}.")))
        })?,
        PlanInput::Finish => change(file, |plan| {
            let plan = have(plan)?;
            plan.is_finished = true;
            Ok((plan.clone(), "Finished: files may no longer change.".into()))
        })?,
        PlanInput::Show => {
            return Ok(read(file)?.map(|plan| show(&plan)).unwrap_or_else(|| "There is no plan yet.".into()));
        }
    };
    pipeline.send(Event::PlanUpdated { plan: Box::new(plan) });
    Ok(text)
}

/// A tiny change is approved by itself: its run starts at once, so that it too leaves the user's folder as
/// it is. What the agent should know about it.
fn start_run(pipeline: &Pipeline) -> Result<String> {
    let folder = &pipeline.folder;
    let note = match Runs::preflight(folder)? {
        Preflight::NotGit => return Ok(" No git here: you work in the user's folder.".into()),
        Preflight::Uncommitted { files } => format!(
            " The user's uncommitted changes ({}) are not in the run.",
            files.iter().take(5).cloned().collect::<Vec<_>>().join(", ")
        ),
        Preflight::Ready => String::new(),
    };
    let run = pipeline.runs.start(folder)?;
    Ok(format!(" You work on {} in {}.{note}", run.branch, run.worktree.display()))
}

fn have(plan: &mut Option<Plan>) -> Result<&mut Plan> {
    plan.as_mut().context("there is no plan yet: submit one first")
}

/// The new plan, as the next version of the current one. Decisions stay, and so does where each task of the
/// same id stands.
fn submit(current: &mut Option<Plan>, mut new: Plan) -> Plan {
    let old = current.take();
    for task in &mut new.tasks {
        let was = old.as_ref().and_then(|old| old.task(&task.id));
        task.status = was.map_or(TaskStatus::Todo, |was| was.status);
        task.redos = was.map_or(0, |was| was.redos);
        task.owner = was.and_then(|was| was.owner.clone());
        task.note = was.map(|was| was.note.clone()).unwrap_or_default();
    }
    if let Some(old) = old {
        new.version = old.version + 1;
        new.decisions = old.decisions;
        new.approved = old.approved;
        if new.baseline.is_empty() {
            new.baseline = old.baseline;
        }
    } else {
        new.version = 1;
    }
    *current = Some(new.clone());
    new
}

/// Waits until the user approves the plan or asks for changes.
async fn wait_for_approval(
    pipeline: &Pipeline,
    call_id: &str,
    plan: &Plan,
    stop: &CancellationToken,
) -> Result<String> {
    let question = Question {
        question: format!("Approve plan v{}?", plan.version),
        context: String::new(),
        options: Vec::new(),
        multi: false,
        suggested: None,
        risky: true,
        from: String::new(),
    };
    let open = OpenQuestion {
        id: call_id.into(),
        session_id: pipeline.session_id.clone(),
        question,
        asked_at: now_ms(),
        times_out_at: None,
    };
    let reply = pipeline.questions.ask(open, true);
    let reply = tokio::select! {
        reply = reply => reply.ok(),
        () = stop.cancelled() => {
            pipeline.questions.remove(call_id);
            return Ok("[codez] Stopped by the user before the plan was approved.".into());
        }
    };
    match reply {
        Some(Reply::Approved) => {
            let plan = read(&pipeline.plan_file)?.context("the plan file is gone")?;
            pipeline.send(Event::PlanUpdated { plan: Box::new(plan.clone()) });
            Ok(format!("Approved. Start now: {}", next_steps(&plan)))
        }
        Some(Reply::Text(text)) => {
            Ok(format!("The user wants changes: {}. Change the plan and submit again.", text.trim()))
        }
        None => Ok("[codez] The plan got no answer. Submit it again.".into()),
    }
}

/// What the lead does after the approval.
fn next_steps(plan: &Plan) -> String {
    let is_done = |id: &String| plan.task(id).is_some_and(|task| task.status == TaskStatus::Done);
    let ready: Vec<&str> = plan
        .tasks
        .iter()
        .filter(|task| task.status == TaskStatus::Todo && task.needs.iter().all(is_done))
        .map(|task| task.id.as_str())
        .collect();
    match ready.is_empty() {
        true => {
            format!("plan v{} may change files. Move each task with `plan task` as it goes.", plan.version)
        }
        false => format!(
            "plan v{} may change files. Ready: {}. Move each task with `plan task` as it goes (building, \
             review, done).",
            plan.version,
            ready.join(", ")
        ),
    }
}

/// A tiny change: one task, approved at once.
fn tiny(current: &mut Option<Plan>, reason: String, files: Vec<String>) -> Result<(Plan, String)> {
    ensure!(!reason.trim().is_empty(), "say in `reason` why the change is tiny");
    ensure!(!files.is_empty(), "name the file in `files`");
    let old = current.take();
    let version = old.as_ref().map_or(1, |old| old.version + 1);
    let task = PlanTask {
        id: "T1".into(),
        title: reason.clone(),
        files: files.clone(),
        needs: Vec::new(),
        check: Check::StaysGreen,
        status: TaskStatus::Todo,
        owner: None,
        note: String::new(),
        redos: 0,
    };
    let plan = Plan {
        version,
        size: Size::Tiny,
        sees: vec![reason],
        risks: Vec::new(),
        not_included: Vec::new(),
        tasks: vec![task],
        decisions: old.map(|old| old.decisions).unwrap_or_default(),
        baseline: String::new(),
        approved: Some(version),
        is_finished: false,
    };
    *current = Some(plan.clone());
    Ok((plan, format!("Tiny change approved: change only {}.", files.join(", "))))
}

/// Moves a task, if the state machine and the tasks it needs allow it.
fn move_task(
    plan: &mut Plan,
    id: &str,
    to: TaskStatus,
    note: String,
    owner: Option<String>,
) -> Result<(Plan, String)> {
    let task = plan.task(id).with_context(|| format!("there is no task {id}. Call show"))?;
    let from = task.status;
    ensure!(
        from.can_move_to(to),
        "{id} cannot go from {} to {}. The moves are todo → building → review → done; building, review or \
         done → redo → todo; any → blocked → todo; any → dropped",
        from.name(),
        to.name()
    );
    if to == TaskStatus::Building || (from == TaskStatus::Blocked && to == TaskStatus::Todo) {
        let missing: Vec<&str> = task
            .needs
            .iter()
            .filter(|need| plan.task(need).is_none_or(|need| need.status != TaskStatus::Done))
            .map(String::as_str)
            .collect();
        ensure!(missing.is_empty(), "{id} needs {} to be done first", missing.join(", "));
    }
    ensure!(
        to != TaskStatus::Redo || task.redos < MAX_REDOS,
        "{id} went to redo {MAX_REDOS} times already: ask the user: more tries, drop, or a plan fix"
    );
    let task = plan.tasks.iter_mut().find(|task| task.id == id).expect("found above");
    if to == TaskStatus::Redo {
        task.redos += 1;
    }
    task.status = to;
    task.note = note;
    if owner.is_some() {
        task.owner = owner;
    }
    Ok((plan.clone(), format!("{id}: {} → {}.", from.name(), to.name())))
}

/// The plan as short text.
pub fn show(plan: &Plan) -> String {
    let state = match () {
        _ if plan.is_finished => "finished",
        _ if plan.allows_changes() => "approved",
        _ => "waiting for approval",
    };
    let (done, all) = plan.progress();
    let size = match plan.size {
        Size::Tiny => "tiny",
        Size::Normal => "normal",
        Size::Big => "big",
    };
    let mut lines = vec![format!("Plan v{} ({size}), {state}. {done}/{all} tasks done.", plan.version)];
    let mut list = |name: &str, items: &[String]| {
        if !items.is_empty() {
            lines.push(format!("{name}: {}", items.join("; ")));
        }
    };
    list("Sees", &plan.sees);
    list("Risks", &plan.risks);
    list("Not included", &plan.not_included);
    if !plan.baseline.is_empty() {
        lines.push(format!("Baseline: {}", plan.baseline));
    }
    lines.extend(plan.tasks.iter().map(task_line));
    lines.extend(plan.decisions.iter().map(|decision| {
        let source = match decision.source {
            Source::User => "user",
            Source::Plan => "plan",
            Source::Code => "code",
        };
        format!("{} ({source}): {} [{}]", decision.id, decision.text, decision.evidence)
    }));
    lines.join("\n")
}

fn task_line(task: &PlanTask) -> String {
    let check = match task.check {
        Check::NewTest => "new_test",
        Check::StaysGreen => "stays_green",
        Check::YouCheck => "you_check",
    };
    let files = task.files.join(", ");
    let mut line =
        format!("{} [{}] {} · files: {files} · check: {check}", task.id, task.status.name(), task.title);
    if !task.needs.is_empty() {
        line.push_str(&format!(" · needs: {}", task.needs.join(", ")));
    }
    if let Some(owner) = &task.owner {
        line.push_str(&format!(" · owner: {owner}"));
    }
    if task.redos > 0 {
        line.push_str(&format!(" · redos: {}", task.redos));
    }
    if !task.note.is_empty() {
        line.push_str(&format!(" · {}", task.note));
    }
    line
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use serde_json::json;

    use super::*;
    use crate::tools::tests::pipeline;

    async fn run(pipeline: &Pipeline, input: Value) -> Result<String> {
        call(pipeline, "c", &input, &CancellationToken::new()).await
    }

    fn two_tasks() -> Value {
        json!({"action": "submit", "size": "normal", "sees": ["a button"], "tasks": [
            {"id": "T1", "title": "core", "files": ["a.rs"], "check": "new_test"},
            {"id": "T2", "title": "ui", "files": ["b.rs"], "needs": ["T1"], "check": "you_check"}]})
    }

    /// Submits and approves, as the user would.
    async fn approved(pipeline: &Pipeline, input: Value) -> String {
        let submitting = {
            let pipeline = pipeline.clone();
            tokio::spawn(async move { call(&pipeline, "submit-1", &input, &CancellationToken::new()).await })
        };
        while !pipeline.questions.is_open("submit-1") {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let version = read(&pipeline.plan_file).unwrap().unwrap().version;
        approve(&pipeline.plan_file, version).unwrap();
        assert!(pipeline.questions.approve_plan(&pipeline.session_id));
        submitting.await.unwrap().unwrap()
    }

    #[tokio::test]
    async fn a_change_request_comes_back_and_the_next_submit_keeps_progress() {
        let (pipeline, _events, _folder) = pipeline("s1", Duration::from_secs(60));
        let text = approved(&pipeline, two_tasks()).await;
        assert!(text.starts_with("Approved. Start now: plan v1 may change files. Ready: T1."), "{text}");
        run(&pipeline, json!({"action": "task", "id": "T1", "status": "building", "owner": "sub"}))
            .await
            .unwrap();
        run(&pipeline, json!({"action": "decide", "text": "use X", "source": "user", "evidence": "said so"}))
            .await
            .unwrap();

        let submitting = {
            let pipeline = pipeline.clone();
            tokio::spawn(
                async move { call(&pipeline, "submit-2", &two_tasks(), &CancellationToken::new()).await },
            )
        };
        while !pipeline.questions.is_open("submit-2") {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let plan = read(&pipeline.plan_file).unwrap().unwrap();
        assert_eq!(plan.version, 2);
        assert!(!plan.allows_changes(), "a new version needs a new approval");
        assert_eq!(plan.task("T1").unwrap().status, TaskStatus::Building);
        assert_eq!(plan.task("T1").unwrap().owner.as_deref(), Some("sub"));
        assert_eq!(plan.decisions.len(), 1);
        assert!(pipeline.questions.answer(&["s1".into()], "submit-2", Reply::Text("drop T2".into())));
        let text = submitting.await.unwrap().unwrap();
        assert_eq!(text, "The user wants changes: drop T2. Change the plan and submit again.");
    }

    #[tokio::test]
    async fn tasks_move_only_the_allowed_ways() {
        let (pipeline, _events, _folder) = pipeline("s1", Duration::from_secs(60));
        approved(&pipeline, two_tasks()).await;
        let task = |id: &str, status: &str| json!({"action": "task", "id": id, "status": status});
        let error = run(&pipeline, task("T1", "done")).await.unwrap_err().to_string();
        assert!(error.contains("cannot go from todo to done"), "{error}");
        let error = run(&pipeline, task("T2", "building")).await.unwrap_err().to_string();
        assert!(error.contains("T2 needs T1 to be done first"), "{error}");
        run(&pipeline, task("T2", "blocked")).await.unwrap();
        assert!(run(&pipeline, task("T2", "todo")).await.is_err(), "T1 is not done");

        for status in ["building", "redo", "todo", "building", "redo", "todo", "building"] {
            run(&pipeline, task("T1", status)).await.unwrap();
        }
        let error = run(&pipeline, task("T1", "redo")).await.unwrap_err().to_string();
        assert!(error.contains("ask the user: more tries, drop, or a plan fix"), "{error}");
        run(&pipeline, task("T1", "review")).await.unwrap();
        assert_eq!(run(&pipeline, task("T1", "done")).await.unwrap(), "T1: review → done.");
        run(&pipeline, task("T2", "todo")).await.unwrap();
        run(&pipeline, task("T2", "building")).await.unwrap();
        let plan = read(&pipeline.plan_file).unwrap().unwrap();
        assert_eq!(plan.task("T1").unwrap().redos, 2);
        run(&pipeline, json!({"action": "finish"})).await.unwrap();
        let shown = run(&pipeline, json!({"action": "show"})).await.unwrap();
        assert!(shown.starts_with("Plan v1 (normal), finished. 1/2 tasks done."), "{shown}");
    }

    #[tokio::test]
    async fn a_tiny_change_is_approved_at_once() {
        let (pipeline, mut events, _folder) = pipeline("s1", Duration::from_secs(60));
        let text =
            run(&pipeline, json!({"action": "tiny", "reason": "typo", "files": ["a.rs"]})).await.unwrap();
        assert_eq!(
            text,
            "Tiny change approved: change only a.rs. No git here: you work in the user's folder."
        );
        let plan = read(&pipeline.plan_file).unwrap().unwrap();
        assert!(plan.allows_changes());
        assert_eq!((plan.size, plan.tasks.len()), (Size::Tiny, 1));
        assert!(matches!(events.recv().await, Some(Event::PlanUpdated { .. })));
    }
}
