//! Sessions on disk.
//!
//! ```text
//! sessions/<id>/
//! ├─ session.json      SessionInfo
//! ├─ transcript.json   the messages; the AI and the user may edit this file
//! ├─ last_good.json    the same, but without an edit the provider has not accepted yet
//! ├─ plan.md           the plan of a large task, if the AI wrote one
//! └─ outputs/          full output of every command
//! ```

mod markdown;
mod search;
mod store;
mod transcript;

pub use markdown::to_markdown;
pub use store::{PLAN, Session, SessionStore};
pub use transcript::Transcript;
