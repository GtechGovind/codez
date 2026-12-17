use serde::Serialize;

use super::{ToolCall, Usage};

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
    ToolStarted {
        call: ToolCall,
    },
    ToolFinished {
        call_id: String,
        output: String,
    },
    /// The session's new totals, after each turn.
    UsageUpdated {
        usage: Usage,
    },
    /// The task is finished. `text` is the final answer.
    Done {
        text: String,
    },
    Stopped,
    Failed {
        message: String,
    },
}
