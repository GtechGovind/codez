//! Sessions on disk.
//!
//! ```text
//! sessions/<id>/
//! ├─ session.json      SessionInfo
//! ├─ transcript.json   the messages; the AI and the user may edit this file
//! ├─ last_good.json    the same, but without an edit the provider has not accepted yet
//! └─ outputs/          full output of every command
//! ```

mod markdown;
mod search;
mod store;
mod transcript;

pub use markdown::to_markdown;
pub use store::{Session, SessionStore};
pub use transcript::Transcript;
