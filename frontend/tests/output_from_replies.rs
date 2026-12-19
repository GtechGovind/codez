//! The side panel for links and ▶ in replies: a file of the folder at a line, and a command the user runs.

use std::{fs, time::Duration};

use codez_app::{app::AppState, bridge::Bridge, features::output::OutputPane, theme};
use codez_backend::{Backend, keys::Keys, session::SessionStore};
use gpui_kit::{Entity, TestAppContext, VisualTestContext, prelude::*, px, size};
use tempfile::{TempDir, tempdir};
use tokio::runtime::Runtime;

fn open<'a>(
    home: &TempDir,
    tokio: &Runtime,
    cx: &'a mut TestAppContext,
) -> (Entity<AppState>, &'a mut VisualTestContext) {
    let mut session = SessionStore::new(home.path().join("sessions")).create(home.path()).unwrap();
    session.save().unwrap();
    let bridge = Bridge::new(Backend::new(home.path(), Keys::new("codez-test-runs")), tokio.handle().clone());
    cx.update(gpui_kit::init);
    let app = cx.new(|_| AppState::new(home.path().into(), bridge));
    cx.update(|cx| theme::apply(&app.read(cx).preferences.clone(), cx));
    let (_, cx) = cx.add_window_view(|_, cx| OutputPane::new(app.clone(), cx));
    cx.simulate_resize(size(px(400.0), px(800.0)));
    app.update(cx, |app, cx| app.open_session(&session.info.id, cx));
    cx.run_until_parked();
    (app, cx)
}

#[gpui_kit::test]
fn a_link_shows_a_file_of_the_folder_at_its_line(cx: &mut TestAppContext) {
    let (home, tokio) = (tempdir().unwrap(), Runtime::new().unwrap());
    let path = home.path().join("notes.md");
    fs::write(&path, "one\ntwo\nthree\n").unwrap();
    let (app, cx) = open(&home, &tokio, cx);
    app.update(cx, |app, cx| app.show_file_at(path, Some(2), cx));
    cx.run_until_parked();
    assert!(cx.debug_bounds("file-line").is_some(), "the Files tab shows the file and its line");
}

#[gpui_kit::test]
fn a_command_from_a_reply_runs_in_the_terminal(cx: &mut TestAppContext) {
    let (home, tokio) = (tempdir().unwrap(), Runtime::new().unwrap());
    // The command runs on the threads of tokio.
    cx.executor().allow_parking();
    let (app, cx) = open(&home, &tokio, cx);
    app.update(cx, |app, cx| app.run_in_terminal("echo hello from a reply".into(), cx));
    let mut has_ended = false;
    for _ in 0..200 {
        cx.run_until_parked();
        if cx.debug_bounds("run-ended").is_some() {
            has_ended = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    assert!(has_ended, "the command ended and says so");
}
