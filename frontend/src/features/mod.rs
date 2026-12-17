//! One folder per feature, named after its user story. Features never use each other: they talk
//! through [`crate::app::AppState`].

pub mod model_picker;
pub mod onboarding;
pub mod output;
pub mod palette;
pub mod session;
pub mod session_menu;
pub mod settings;
pub mod sidebar;
pub mod states;
pub mod transcript;
pub mod usage;
