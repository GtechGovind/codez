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

/// How much of the desktop showed through the glass, in files saved before the transparency slider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum GlassStrength {
    Low,
    Medium,
    High,
}

impl GlassStrength {
    fn transparency(self) -> f32 {
        match self {
            GlassStrength::Low => 25.0,
            GlassStrength::Medium => 50.0,
            GlassStrength::High => 75.0,
        }
    }
}

/// How much moves on the screen. The system's Reduce motion makes Full act as Minimal.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Animations {
    /// Nothing moves: every change shows at once.
    Off,
    /// Only short fades: nothing slides, grows or shimmers.
    Minimal,
    #[default]
    Full,
}

/// The transparency of glass, in percent, goes in steps of this.
pub const TRANSPARENCY_STEP: f32 = 5.0;

/// A slight hue on the glass of the shell and the side panel.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GlassTint {
    #[default]
    Neutral,
    Warm,
    Cool,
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
    /// The desktop shows through the window, blurred, where the system can.
    pub glass: bool,
    /// How much of the desktop shows through the glass, from 0 (nearly solid) to 100 percent.
    pub glass_transparency: f32,
    /// The glass blurs the desktop behind it. Off, the window is only transparent.
    pub glass_blur: bool,
    pub glass_tint: GlassTint,
    pub animations: Animations,
    pub sidebar_open: bool,
    pub output_pane_open: bool,
    pub output_pane_width: f32,
    pub sidebar_width: f32,
    /// The folder of the last session.
    pub folder: Option<std::path::PathBuf>,
    pub window: Option<WindowPlace>,
}

/// What an older file may hold instead of today's fields.
#[derive(Deserialize)]
struct Old {
    glass_strength: Option<GlassStrength>,
    glass_transparency: Option<serde_json::Value>,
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
            glass: true,
            glass_transparency: 50.0,
            glass_blur: true,
            glass_tint: GlassTint::Neutral,
            animations: Animations::Full,
            sidebar_open: true,
            output_pane_open: false,
            output_pane_width: 382.0,
            sidebar_width: crate::workspace::SIDEBAR_WIDTH,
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
        // A file from before the slider has a strength instead.
        if let Ok(Old { glass_strength: Some(strength), glass_transparency: None }) =
            serde_json::from_str(&text)
        {
            preferences.glass_transparency = strength.transparency();
        }
        preferences.glass_transparency = match preferences.glass_transparency {
            value if value.is_finite() => {
                (value.clamp(0.0, 100.0) / TRANSPARENCY_STEP).round() * TRANSPARENCY_STEP
            }
            _ => defaults.glass_transparency,
        };
        let sizes = crate::features::settings::state::TEXT_SIZES;
        if !preferences.text_size.is_finite() {
            preferences.text_size = defaults.text_size;
        }
        preferences.text_size = preferences.text_size.clamp(*sizes.start(), *sizes.end());
        if !preferences.output_pane_width.is_finite() || preferences.output_pane_width < 200.0 {
            preferences.output_pane_width = defaults.output_pane_width;
        }
        preferences.sidebar_width = match preferences.sidebar_width {
            width if width.is_finite() => {
                width.clamp(crate::workspace::SIDEBAR_MIN, crate::workspace::SIDEBAR_MAX)
            }
            _ => defaults.sidebar_width,
        };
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
        assert!(loaded.glass, "an older file has no glass setting: it is on");
        assert_eq!((loaded.glass_transparency, loaded.glass_tint), (50.0, GlassTint::Neutral));
        assert_eq!((loaded.glass_blur, loaded.animations), (true, Animations::Full));
    }

    #[test]
    fn the_sidebar_width_is_kept_within_its_limits() {
        let home = tempfile::tempdir().unwrap();
        let width_of = |text: &str| {
            fs::write(home.path().join(FILE), text).unwrap();
            Preferences::load(home.path()).sidebar_width
        };
        assert_eq!(width_of(r#"{"onboarded":true}"#), 255.0, "an older file has none");
        assert_eq!(width_of(r#"{"sidebar_width":310}"#), 310.0);
        assert_eq!(width_of(r#"{"sidebar_width":12}"#), 200.0);
        assert_eq!(width_of(r#"{"sidebar_width":5000}"#), 400.0);
        assert_eq!(width_of(r#"{"sidebar_width":null}"#), 255.0, "a damaged file loads the defaults");
    }

    #[test]
    fn the_glass_settings_are_kept() {
        let home = tempfile::tempdir().unwrap();
        let preferences = Preferences {
            glass: false,
            glass_transparency: 85.0,
            glass_blur: false,
            glass_tint: GlassTint::Cool,
            animations: Animations::Minimal,
            ..Preferences::default()
        };
        preferences.save(home.path()).unwrap();
        let loaded = Preferences::load(home.path());
        assert_eq!(loaded, preferences);
        let text = fs::read_to_string(home.path().join(FILE)).unwrap();
        assert!(
            text.contains(r#""glass_transparency": 85.0"#)
                && text.contains(r#""glass_tint": "cool""#)
                && text.contains(r#""animations": "minimal""#),
            "{text}"
        );
    }

    #[test]
    fn an_old_glass_strength_becomes_a_transparency() {
        let home = tempfile::tempdir().unwrap();
        let transparency_of = |text: &str| {
            fs::write(home.path().join(FILE), text).unwrap();
            Preferences::load(home.path()).glass_transparency
        };
        assert_eq!(transparency_of(r#"{"glass_strength":"low","onboarded":true}"#), 25.0);
        assert_eq!(transparency_of(r#"{"glass_strength":"medium"}"#), 50.0);
        assert_eq!(transparency_of(r#"{"glass_strength":"high"}"#), 75.0);
        assert_eq!(
            transparency_of(r#"{"glass_strength":"high","glass_transparency":10}"#),
            10.0,
            "the new one wins"
        );
        assert_eq!(transparency_of(r#"{"glass_transparency":130}"#), 100.0);
        assert_eq!(transparency_of(r#"{"glass_transparency":-4}"#), 0.0);
        assert_eq!(transparency_of(r#"{"glass_transparency":33}"#), 35.0, "in steps of 5");
        assert_eq!(
            transparency_of(r#"{"glass_strength":"loud","onboarded":true}"#),
            50.0,
            "damaged: the defaults"
        );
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
