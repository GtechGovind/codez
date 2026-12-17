//! What is embedded in the binary: icons and fonts.

use std::borrow::Cow;

use anyhow::Result;
use gpui_kit::{App, AssetSource, SharedString, assets::AllAssets};

use crate::ui::IconName;

/// Our own icons, plus those that GPUI Kit's controls use.
pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match IconName::load(path).or_else(|| picture_font(path)) {
            Some(asset) => Ok(Some(asset)),
            None => AllAssets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        AllAssets.list(path)
    }
}

const REGULAR: &[u8] = include_bytes!("../assets/fonts/SchibstedGrotesk-Regular.ttf");
const BOLD: &[u8] = include_bytes!("../assets/fonts/SchibstedGrotesk-Bold.ttf");

/// The fonts for text inside pictures, such as diagrams. GPUI does not use the fonts of the app there, but
/// asks for these two files, so we hand it ours under their names.
fn picture_font(path: &str) -> Option<Cow<'static, [u8]>> {
    match path {
        "fonts/ibm-plex-sans/IBMPlexSans-Regular.ttf" => Some(REGULAR.into()),
        "fonts/lilex/Lilex-Regular.ttf" => Some(BOLD.into()),
        _ => None,
    }
}

pub fn load_fonts(cx: &App) {
    let fonts: [&'static [u8]; 7] = [
        REGULAR,
        include_bytes!("../assets/fonts/SchibstedGrotesk-Medium.ttf"),
        include_bytes!("../assets/fonts/SchibstedGrotesk-SemiBold.ttf"),
        BOLD,
        include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf"),
        include_bytes!("../assets/fonts/JetBrainsMono-Medium.ttf"),
        include_bytes!("../assets/fonts/JetBrainsMono-Bold.ttf"),
    ];
    // Without our fonts the app still works, with a system font.
    if let Err(error) = cx.text_system().add_fonts(fonts.into_iter().map(Cow::Borrowed).collect()) {
        eprintln!("the fonts could not be loaded: {error:#}");
    }
}
