//! The words of the project, as plain data. See `.context/domain.md`.
//!
//! Nothing here reads files, uses the network, or knows the AI library.

mod event;
mod message;
mod process;
mod prompt;
mod provider;
mod question;
mod session;
mod settings;
mod usage;

pub use event::Event;
pub use message::{AssistantMessage, Attached, Message, ToolCall, without_notes};
pub use process::{BackgroundProcess, ProcessState};
pub use prompt::{Attachment, Picture, Prompt};
pub use provider::{Balance, CustomProvider, ModelInfo, ModelList};
pub use question::{Choice, Question};
pub use session::{SearchHit, SessionDetails, SessionInfo, TaskEnd, title_of};
pub use settings::Settings;
pub use usage::{ModelUsage, Tokens, Usage};
