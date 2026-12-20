use serde::Serialize;

use super::{OpenQuestion, Plan, SessionDetails, ToolCall, Usage};

/// What the app can show while a task runs. The last event of a task is always `Done`, `Stopped` or
/// `Failed`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    /// The next piece of the reply.
    Text {
        text: String,
    },
    /// The request failed and will be sent again. Discard the text of this turn so far.
    Retrying {
        reason: String,
        wait_s: u64,
    },
    /// The AI is writing a tool call, which can take a while for a long file. Sent now and then, with
    /// how much there is so far. `ToolStarted` follows when the call is complete.
    WritingCommand {
        characters: usize,
    },
    ToolStarted {
        call: ToolCall,
    },
    /// What a running command printed since the last event of this kind.
    ToolOutput {
        call_id: String,
        text: String,
    },
    /// The command ended, also because the user stopped it. `output` is the whole text the AI sees.
    ToolFinished {
        call_id: String,
        output: String,
    },
    /// The session's new totals, after each turn.
    UsageUpdated {
        usage: Usage,
    },
    /// The AI read these messages, which the user sent while the task ran (`Backend::add_to_task`). They
    /// are now in the transcript, in this order.
    MessagesRead {
        ids: Vec<u64>,
    },
    /// The task is finished. `text` is the final answer.
    Done {
        text: String,
    },
    Stopped,
    Failed {
        message: String,
    },
    /// The agent started a subchat, or sent one a follow-up. `details` is the subchat before `text`.
    SubchatStarted {
        details: Box<SessionDetails>,
        text: String,
    },
    /// The plan of the session changed: submitted, approved, a task moved, a decision recorded.
    PlanUpdated {
        plan: Box<Plan>,
    },
    /// An agent asks and waits. A subchat's question comes inside [`Event::Subchat`].
    QuestionAsked {
        question: Box<OpenQuestion>,
    },
    /// The question got its answer: from the user, the lead, or its suggested answer after the timeout.
    QuestionAnswered {
        id: String,
        answer: String,
    },
    /// An event of a subchat's task. These can still come after the parent's last event.
    Subchat {
        session_id: String,
        event: Box<Event>,
    },
}
