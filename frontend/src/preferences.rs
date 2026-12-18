//! What the window remembers for itself. The agent's settings are the backend's.

use std::{fs, path::Path};

use anyhow::Result;
use serde::{Deserialize, Serialize};

pub const FILE: &str = "window.json";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeChoice {
    Light,
    Dark,
    #[default]
    System,
}

/// A field missing from the file gets its default.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    /// The three first steps are done.
    pub onboarded: bool,
    pub theme: ThemeChoice,
    /// Size of normal text, in pixels. Everything scales with it.
    pub text_size: f32,
    pub sidebar_open: bool,
    pub output_pane_open: bool,
    pub output_pane_width: f32,
    /// The folder of the last session.
    pub folder: Option<std::path::PathBuf>,
    pub window: Option<WindowPlace>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WindowPlace {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub maximized: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            onboarded: false,
            theme: ThemeChoice::System,
            text_size: 14.0,
            sidebar_open: true,
            output_pane_open: false,
            output_pane_width: 382.0,
            folder: None,
            window: None,
        }
    }
}

impl Preferences {
    /// Missing or damaged: the defaults.
    pub fn load(home: &Path) -> Self {
        let text = fs::read_to_string(home.join(FILE)).unwrap_or_default();
        serde_json::from_str(&text).unwrap_or_default()
    }

    /// Through a new file, so that a crash cannot leave half a file and lose every preference.
    pub fn save(&self, home: &Path) -> Result<()> {
        fs::create_dir_all(home)?;
        let new = home.join(format!("{FILE}.{}.new", std::process::id()));
        fs::write(&new, serde_json::to_string_pretty(self)?)?;
        Ok(fs::rename(new, home.join(FILE))?)
    }
}
