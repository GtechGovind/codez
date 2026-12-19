// No console window beside the app in a release build.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::{env, path::PathBuf};

use anyhow::Result;
#[cfg(target_os = "macos")]
use codez_app::platform;
use codez_app::{
    actions,
    app::AppState,
    assets::{self, AppAssets},
    bridge::Bridge,
    demo, theme, web, workspace,
};
use codez_backend::{Backend, keys::Keys};

fn main() -> Result<()> {
    #[cfg(target_os = "macos")]
    platform::login_path::use_login_path();
    let tokio = tokio::runtime::Runtime::new()?;
    // CODEZ_HOME is for trying the app with other data. It then uses other keys too.
    let (home, keys) = match env::var_os("CODEZ_HOME") {
        Some(home) => (PathBuf::from(home), "codez-try"),
        None => (Backend::default_home()?, "codez"),
    };
    let backend = Backend::new(&home, Keys::new(keys));
    let bridge = Bridge::new(backend, tokio.handle().clone());
    let web = web::client(tokio.handle().clone())?;

    gpui_kit::application().with_assets(AppAssets).run(move |cx| {
        gpui_kit::init(cx);
        assets::load_fonts(cx);
        cx.set_http_client(web);
        actions::bind_keys(cx);
        #[cfg(target_os = "macos")]
        platform::mac_menu::add(cx);
        let app = AppState::start(home, bridge, cx);
        theme::apply(&app.read(cx).preferences.clone(), cx);
        workspace::open_window(app.clone(), cx);
        // Only with CODEZ_DEMO=1: a tour of the window, for watching it.
        demo::start(app, cx);
    });
    Ok(())
}
