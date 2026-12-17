//! What is embedded in the binary: icons and fonts.

use std::borrow::Cow;

use anyhow::Result;
use gpui_kit::{App, AssetSource, SharedString, assets::AllAssets};

pub const LOGO: &str = "codez/logo.svg";

/// Our own icons, plus every Lucide icon from GPUI Kit.
pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match path {
            LOGO => Ok(Some(Cow::Borrowed(include_bytes!("../assets/icons/logo.svg")))),
            _ => AllAssets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        AllAssets.list(path)
    }
}

pub fn load_fonts(cx: &App) {
    let fonts: [&'static [u8]; 7] = [
        include_bytes!("../assets/fonts/Inter-Regular.ttf"),
        include_bytes!("../assets/fonts/Inter-Medium.ttf"),
        include_bytes!("../assets/fonts/Inter-SemiBold.ttf"),
        include_bytes!("../assets/fonts/Inter-Bold.ttf"),
        include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf"),
        include_bytes!("../assets/fonts/JetBrainsMono-Medium.ttf"),
        include_bytes!("../assets/fonts/JetBrainsMono-Bold.ttf"),
    ];
    // Without our fonts the app still works, with a system font.
    if let Err(error) = cx.text_system().add_fonts(fonts.into_iter().map(Cow::Borrowed).collect()) {
        eprintln!("the fonts could not be loaded: {error:#}");
    }
}
