//! The words of the project, as plain data. See `.context/domain.md`.
//!
//! Nothing here reads files, uses the network, or knows the AI library.

mod event;
mod message;
mod process;
mod session;
mod settings;
mod usage;

pub use event::Event;
pub use message::{AssistantMessage, Message, ToolCall, without_notes};
pub use process::{BackgroundProcess, ProcessState};
pub use session::{SearchHit, SessionDetails, SessionInfo, TaskEnd, title_of};
pub use settings::Settings;
pub use usage::{ModelUsage, Tokens, Usage};
