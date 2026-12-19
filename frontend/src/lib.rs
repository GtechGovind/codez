//! The Codez window.
//!
//! It only shows things: all agent work is in `codez-backend`. To read the code, start at
//! [`app::AppState`] (what the window knows), then [`workspace`] (the layout), then one folder in
//! [`features`]. The plan is in `.context/frontend/architecture.md`.

pub mod actions;
pub mod app;
pub mod assets;
pub mod bridge;
pub mod demo;
pub mod features;
pub mod models;
pub mod numbers;
pub mod ollama;
pub mod paths;
pub mod platform;
pub mod preferences;
pub mod theme;
pub mod title_bar;
pub mod ui;
pub mod web;
pub mod workspace;
