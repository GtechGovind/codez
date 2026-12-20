//! The plan of a task, the questions the agents ask, and the rules for both. See `.context/pipeline.md`.
//!
//! The `plan` and `ask` tools take the inputs parsed here, and the app reads the same tool calls to draw its
//! cards, so both sides agree on one shape.

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// How big a request is. The lead picks it; it decides what has to happen before files change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Size {
    /// One file, under 10 lines, no new behaviour: no plan card, it counts as approved.
    Tiny,
    /// A plan card and the user's OK; the lead builds it.
    Normal,
    /// A plan card and the user's OK; subchats build it in waves.
    Big,
}

/// How a task proves that it is done.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Check {
    /// A new test that fails before the change and passes after it.
    NewTest,
    /// The old tests pass before and after: a refactor, docs, config.
    StaysGreen,
    /// The user looks: a screenshot or an output, ticked in the report.
    YouCheck,
}

/// Where a task stands. Only the moves in [`TaskStatus::can_move_to`] are allowed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Todo,
    Building,
    Review,
    Done,
    /// A review failed or the task changed: it waits for a wave again.
    Redo,
    /// It waits for tasks it needs.
    Blocked,
    /// Final: nothing brings it back.
    Dropped,
}

impl TaskStatus {
    /// The moves of the pipeline's state machine (pipeline v16, section 7).
    pub fn can_move_to(self, to: Self) -> bool {
        use TaskStatus::*;
        if self == to {
            return false;
        }
        match (self, to) {
            (Dropped, _) => false,
            (_, Dropped) => true,
            (Todo, Building | Blocked) => true,
            (Building, Review | Redo | Blocked) => true,
            (Review, Done | Redo | Blocked) => true,
            // A change to a done task, or to one it needs.
            (Done, Redo | Blocked) => true,
            (Redo, Todo | Blocked) => true,
            (Blocked, Todo) => true,
            _ => false,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Todo => "todo",
            Self::Building => "building",
            Self::Review => "review",
            Self::Done => "done",
            Self::Redo => "redo",
            Self::Blocked => "blocked",
            Self::Dropped => "dropped",
        }
    }
}

/// One task of a plan.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanTask {
    /// `T1`, `T2`, …
    pub id: String,
    pub title: String,
    /// The files it may change. No two tasks that run at the same time share one.
    #[serde(default)]
    pub files: Vec<String>,
    /// Ids of the tasks that must be done and merged before it starts.
    #[serde(default)]
    pub needs: Vec<String>,
    pub check: Check,
    #[serde(default = "todo")]
    pub status: TaskStatus,
    /// The subchat that works on it, if one does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    /// What the last change of status said, such as the reviewer's finding.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// How many times it went to redo. After 2 the user decides.
    #[serde(default)]
    pub redos: u32,
}

fn todo() -> TaskStatus {
    TaskStatus::Todo
}

/// Where the answer to a question came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    User,
    Plan,
    Code,
}

/// A decision, kept with the plan so that every agent reads the same one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Decision {
    /// `D1`, `D2`, …
    pub id: String,
    pub text: String,
    pub source: Source,
    /// A `path:line`, the plan's words, or the user's answer.
    #[serde(default)]
    pub evidence: String,
}

/// The plan of the session, as the `plan` tool keeps it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    /// Goes up with each `submit`, also for a fix.
    pub version: u32,
    pub size: Size,
    /// What the user will see change, in plain words. First on the card.
    #[serde(default)]
    pub sees: Vec<String>,
    #[serde(default)]
    pub risks: Vec<String>,
    #[serde(default)]
    pub not_included: Vec<String>,
    #[serde(default)]
    pub tasks: Vec<PlanTask>,
    #[serde(default)]
    pub decisions: Vec<Decision>,
    /// What the build and tests did before any change, such as "builds · 537 tests pass · 1 flaky".
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub baseline: String,
    /// The version the user approved. Files may change only while it equals `version`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approved: Option<u32>,
    /// The lead reported the work done: files may no longer change.
    #[serde(default)]
    pub is_finished: bool,
}

impl Plan {
    /// Whether the agents may change files now.
    pub fn allows_changes(&self) -> bool {
        !self.is_finished && self.approved == Some(self.version)
    }

    pub fn task(&self, id: &str) -> Option<&PlanTask> {
        self.tasks.iter().find(|task| task.id == id)
    }

    /// How many tasks are done, of those not dropped.
    pub fn progress(&self) -> (usize, usize) {
        let counted = self.tasks.iter().filter(|task| task.status != TaskStatus::Dropped);
        let done = counted.clone().filter(|task| task.status == TaskStatus::Done).count();
        (done, counted.count())
    }
}

/// One answer a question offers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Choice {
    pub label: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub detail: String,
}

/// A question from an agent, as the `ask` tool takes it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Question {
    pub question: String,
    /// What the asker already checked, shown under the question.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub context: String,
    #[serde(default)]
    pub options: Vec<Choice>,
    /// Several options may be picked.
    #[serde(default)]
    pub multi: bool,
    /// The index of the option the asker suggests. A safe question takes it after a timeout.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggested: Option<usize>,
    /// Deletes, pushes or widens the scope: it never times out.
    #[serde(default)]
    pub risky: bool,
    /// Who asked first, for a question the lead passes on: "SDE · task 3 picker".
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub from: String,
}

impl Question {
    /// The input of an `ask` call.
    pub fn from_input(input: &Value) -> Result<Self> {
        let question: Self = serde_json::from_value(input.clone()).context("the input of ask")?;
        ensure!(!question.question.trim().is_empty(), "write the question");
        ensure!(question.options.len() <= 6, "give at most 6 options");
        if let Some(index) = question.suggested {
            ensure!(index < question.options.len(), "suggested must be the index of an option");
        }
        Ok(question)
    }

    /// The answer a safe question takes when nobody answers in time.
    pub fn fallback(&self) -> Option<&str> {
        if self.risky {
            return None;
        }
        self.options.get(self.suggested?).map(|choice| choice.label.as_str())
    }
}

/// A question that waits for its answer. Its id is the id of the `ask` call.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OpenQuestion {
    pub id: String,
    /// The session that asked: the one shown, or one of its subchats.
    pub session_id: String,
    pub question: Question,
    /// Milliseconds since 1970.
    pub asked_at: u64,
    /// When a safe question takes its suggested answer, in milliseconds since 1970. `None` if it waits.
    pub times_out_at: Option<u64>,
}

/// The input of a `plan` call.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum PlanInput {
    /// A new plan, or a fix of the current one. Waits for the user's answer.
    Submit {
        size: Size,
        #[serde(default)]
        sees: Vec<String>,
        #[serde(default)]
        risks: Vec<String>,
        #[serde(default)]
        not_included: Vec<String>,
        tasks: Vec<PlanTask>,
        #[serde(default)]
        baseline: String,
    },
    /// A tiny change: it counts as approved at once.
    Tiny {
        reason: String,
        files: Vec<String>,
    },
    /// Moves a task to another status.
    Task {
        id: String,
        status: TaskStatus,
        #[serde(default)]
        note: String,
        #[serde(default)]
        owner: Option<String>,
    },
    /// Records a decision.
    Decide {
        text: String,
        source: Source,
        #[serde(default)]
        evidence: String,
    },
    /// The work is reported: files may no longer change.
    Finish,
    Show,
}

impl PlanInput {
    pub fn from_input(input: &Value) -> Result<Self> {
        let parsed: Self = serde_json::from_value(input.clone()).context("the input of plan")?;
        if let Self::Submit { tasks, sees, .. } = &parsed {
            ensure!(!sees.is_empty(), "say in `sees` what the user will see change");
            ensure!(!tasks.is_empty(), "a plan needs at least one task");
            let mut ids = std::collections::HashSet::new();
            for task in tasks {
                ensure!(ids.insert(task.id.as_str()), "task id {} is used twice", task.id);
            }
            for task in tasks {
                for need in &task.needs {
                    if !ids.contains(need.as_str()) {
                        bail!("task {} needs {need}, which is not in the plan", task.id);
                    }
                }
            }
        }
        Ok(parsed)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn statuses_move_only_the_allowed_ways() {
        use TaskStatus::*;
        assert!(Todo.can_move_to(Building));
        assert!(Review.can_move_to(Done));
        assert!(Redo.can_move_to(Todo));
        assert!(Blocked.can_move_to(Todo));
        assert!(!Todo.can_move_to(Done), "done needs a build and a review");
        assert!(!Redo.can_move_to(Building), "a redo waits for a wave like any todo");
        assert!(!Dropped.can_move_to(Todo), "dropped is final");
        assert!(Building.can_move_to(Dropped));
    }

    #[test]
    fn a_plan_allows_changes_only_when_its_version_is_approved() {
        let mut plan = Plan {
            version: 2,
            size: Size::Normal,
            sees: vec!["x".into()],
            risks: vec![],
            not_included: vec![],
            tasks: vec![],
            decisions: vec![],
            baseline: String::new(),
            approved: Some(1),
            is_finished: false,
        };
        assert!(!plan.allows_changes());
        plan.approved = Some(2);
        assert!(plan.allows_changes());
        plan.is_finished = true;
        assert!(!plan.allows_changes());
    }

    #[test]
    fn a_submit_needs_known_tasks() {
        let input = json!({"action": "submit", "size": "big", "sees": ["a"], "tasks": [
            {"id": "T1", "title": "a", "check": "new_test"},
            {"id": "T2", "title": "b", "check": "you_check", "needs": ["T3"]}]});
        let error = PlanInput::from_input(&input).unwrap_err().to_string();
        assert!(error.contains("needs T3"), "{error}");
    }

    #[test]
    fn a_safe_question_falls_back_to_its_suggestion() {
        let input =
            json!({"question": "Which?", "options": [{"label": "A"}, {"label": "B"}], "suggested": 1});
        let question = Question::from_input(&input).unwrap();
        assert_eq!(question.fallback(), Some("B"));
        let risky = Question { risky: true, ..question };
        assert_eq!(risky.fallback(), None);
    }
}
