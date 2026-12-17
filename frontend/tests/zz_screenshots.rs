//! Temporary: renders the real window to raw pixels for the README screenshots.

use std::{fs, path::Path};

use codez_app::{
    actions::{self, Run},
    app::{AppState, Route},
    bridge::Bridge,
    theme,
    workspace::Workspace,
};
use codez_backend::{
    Backend,
    domain::{AssistantMessage, Message, TaskEnd, ToolCall},
    keys::Keys,
    session::SessionStore,
};
use gpui_kit::{AppContext, Entity, TestAppContext, VisualContext, VisualTestContext, px, size};
use serde_json::json;
use tempfile::{TempDir, tempdir};
use tokio::runtime::Runtime;

const OUT: &str = "/tmp/codez-shots";

fn save(home: &Path, project: &Path, title: &str, turns: usize) -> String {
    let mut session = SessionStore::new(home.join("sessions")).create(project).unwrap();
    session.info.title = title.into();
    for turn in 0..turns {
        session.transcript.push(Message::User { text: format!("Question {turn}: please check the build") });
        session.transcript.push(Message::Assistant(AssistantMessage {
            text: "I will run the tests first.\n\nThen I will read the output.".into(),
            tool_calls: vec![ToolCall {
                id: format!("call{turn}"),
                tool: "bash".into(),
                input: json!({ "command": "cargo test --workspace" }),
                signatures: Vec::new(),
            }],
            ..AssistantMessage::default()
        }));
        session.transcript.push(Message::Output {
            call_id: format!("call{turn}"),
            text: "test result: ok. 42 passed; 0 failed\n[exit 0, 3.2s]".into(),
        });
    }
    session.info.last_task = Some(TaskEnd::Stopped { seconds: 3.0 });
    session.save().unwrap();
    session.info.id
}

fn write_raw(name: &str, w: u32, h: u32, bytes: &[u8]) {
    fs::write(format!("{OUT}/{name}.rgba"), bytes).unwrap();
    fs::write(format!("{OUT}/{name}.size"), format!("{w} {h}")).unwrap();
}

fn snap(vcx: &mut VisualTestContext, name: &str) {
    let handle = vcx.window_handle();
    let img = vcx.update_window(handle, |_, window, _| window.render_to_image()).unwrap().unwrap();
    write_raw(name, img.width(), img.height(), img.as_raw());
}

fn start(cx: &mut TestAppContext, home: &Path, tokio: &Runtime) -> Entity<AppState> {
    let backend = Backend::new(home, Keys::new("codez-shots"));
    let bridge = Bridge::new(backend, tokio.handle().clone());
    cx.update(gpui_kit::init);
    let app = cx.new(|_| AppState::new(home.into(), bridge));
    cx.update(|cx| {
        actions::bind_keys(cx);
        theme::apply(&app.read(cx).preferences.clone(), cx);
        let app = app.clone();
        cx.on_action(move |Run(action): &Run, cx| app.update(cx, |app, cx| app.run(*action, cx)));
    });
    app
}

fn window(cx: &mut TestAppContext, app: Entity<AppState>) -> VisualTestContext {
    let (_ws, cx) = cx.add_window_view(|window, cx| Workspace::new(app, window, cx));
    cx.simulate_resize(size(px(1280.0), px(820.0)));
    cx.run_until_parked();
    cx.clone()
}

#[gpui_kit::test]
fn shots(cx: &mut TestAppContext) {
    fs::create_dir_all(OUT).unwrap();
    let tokio = Runtime::new().unwrap();

    // 1. First run: the welcome screen.
    let empty = tempdir().unwrap();
    let app = start(cx, empty.path(), &tokio);
    app.update(cx, |app, cx| app.show(Route::Onboarding, cx));
    let mut vcx = window(cx, app.clone());
    vcx.run_until_parked();
    snap(&mut vcx, "01-welcome");

    // 2. A working home with sessions, and one open session.
    let home = tempdir().unwrap();
    let project = tempdir().unwrap();
    let ids = [
        save(home.path(), project.path(), "Fix the failing parser test", 3),
        save(home.path(), project.path(), "Add dark mode to settings", 2),
    ];
    let app = start(cx, home.path(), &tokio);
    app.update(cx, |app, cx| {
        app.preferences.onboarded = true;
        app.open_session(&ids[0], cx);
    });
    let mut vcx = window(cx, app.clone());
    vcx.run_until_parked();
    snap(&mut vcx, "02-session");
    eprintln!("ok");
}
