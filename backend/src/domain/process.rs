use serde::Serialize;

/// A command that the agent started in the background, such as a server or a watcher. It keeps running
/// after the task, until it ends, the user stops it, or the app quits.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BackgroundProcess {
    /// 1 for the first one of a session, and so on.
    pub id: usize,
    pub command: String,
    pub state: ProcessState,
    /// The end of what it printed.
    pub output: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ProcessState {
    Running,
    /// `code` is `None` if it was killed from outside.
    Exited {
        code: Option<i32>,
    },
    Stopped,
}
