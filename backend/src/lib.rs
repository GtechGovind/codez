//! The Codez agent, with no user interface.
//!
//! The desktop frontend uses [`Backend`] and the types in [`domain`]. Everything runs in the same
//! process. Nothing in here may depend on the frontend.
//!
//! To read the code, follow one task: [`Backend::send`] -> [`agent::run_task`] -> [`llm`] and
//! [`tools`] -> [`session`].

pub mod agent;
pub mod attachments;
mod backend;
pub mod catalog;
pub mod domain;
mod files;
pub mod keys;
pub mod llm;
pub mod project;
pub mod questions;
pub mod run;
pub mod session;
pub mod tools;

pub use backend::Backend;
