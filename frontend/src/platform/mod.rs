//! What differs per operating system: what GPUI does not offer, and what things are called.

pub mod glass;
#[cfg(target_os = "macos")]
pub mod login_path;
#[cfg(target_os = "macos")]
pub mod mac_menu;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(unix)]
pub use unix::utc_offset_s;
#[cfg(windows)]
pub use windows::utc_offset_s;

pub const IS_MAC: bool = cfg!(target_os = "macos");

/// Between the keys of a shortcut, where they are written as one word: `⌘K`, `Ctrl K`.
pub const KEY_GAP: &str = if IS_MAC { "" } else { " " };
/// The key of most shortcuts, as the user reads it. GPUI calls it `secondary`.
pub const MAIN_KEY: &str = if IS_MAC { "⌘" } else { "Ctrl" };
/// The key that deletes. A Mac has the key that other keyboards call Backspace.
pub const DELETE_KEY: &str = if IS_MAC { "⌫" } else { "Del" };
/// The app that shows folders.
pub const FILE_MANAGER: &str = if IS_MAC {
    "Finder"
} else if cfg!(windows) {
    "Explorer"
} else {
    "Files"
};
/// Where `codez_backend::keys` keeps the API keys.
pub const KEY_STORE: &str = if IS_MAC {
    "the macOS Keychain"
} else if cfg!(windows) {
    "Windows Credential Manager"
} else {
    "your system keyring"
};
/// The bash that is used if the user sets no other.
pub const SHELL_HINT: &str =
    if cfg!(windows) { "Git Bash, found automatically" } else { "bash, found automatically" };
