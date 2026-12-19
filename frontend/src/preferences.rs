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
    /// Numbers out of range, as in a file edited by hand, are brought back in: a text size of 0 would leave
    /// nothing readable.
    pub fn load(home: &Path) -> Self {
        let text = fs::read_to_string(home.join(FILE)).unwrap_or_default();
        let mut preferences: Self = serde_json::from_str(&text).unwrap_or_default();
        let defaults = Self::default();
        let sizes = crate::features::settings::state::TEXT_SIZES;
        if !preferences.text_size.is_finite() {
            preferences.text_size = defaults.text_size;
        }
        preferences.text_size = preferences.text_size.clamp(*sizes.start(), *sizes.end());
        if !preferences.output_pane_width.is_finite() || preferences.output_pane_width < 200.0 {
            preferences.output_pane_width = defaults.output_pane_width;
        }
        preferences
    }

    /// Through a new file, so that a crash cannot leave half a file and lose every preference.
    pub fn save(&self, home: &Path) -> Result<()> {
        fs::create_dir_all(home)?;
        let new = home.join(format!("{FILE}.{}.new", std::process::id()));
        fs::write(&new, serde_json::to_string_pretty(self)?)?;
        Ok(fs::rename(new, home.join(FILE))?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_out_of_range_are_brought_back() {
        let home = tempfile::tempdir().unwrap();
        fs::write(home.path().join(FILE), r#"{"text_size":0,"output_pane_width":-3,"onboarded":true}"#)
            .unwrap();
        let loaded = Preferences::load(home.path());
        assert_eq!((loaded.text_size, loaded.output_pane_width, loaded.onboarded), (12.0, 382.0, true));
    }

    #[test]
    fn saving_leaves_only_the_file() {
        let home = tempfile::tempdir().unwrap();
        Preferences::default().save(home.path()).unwrap();
        let names: Vec<_> =
            fs::read_dir(home.path()).unwrap().map(|entry| entry.unwrap().file_name()).collect();
        assert_eq!(names, [FILE]);
    }
}
