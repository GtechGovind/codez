//! Story F4: scrolling in a long session.

use std::fs;

use codez_app::{app::AppState, bridge::Bridge, features::session::SessionView, theme};
use codez_backend::{
    Backend,
    domain::{AssistantMessage, Message},
    keys::Keys,
    session::SessionStore,
};
use gpui_kit::{Context, Entity, Pixels, TestAppContext, VisualTestContext, Window, div, prelude::*, px};
use tempfile::{TempDir, tempdir};
use tokio::runtime::Runtime;

const TURNS: usize = 60;

struct NoPicker;

impl Render for NoPicker {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// Saves a session in which every second reply is so long that it is parsed in the background.
fn save_long_session(home: &TempDir) -> String {
    let mut session = SessionStore::new(home.path().join("sessions")).create(home.path()).unwrap();
    for turn in 0..TURNS {
        let paragraphs = if turn % 2 == 0 { 3 } else { 80 };
        session.transcript.push(Message::user(format!("Question {turn}")));
        session.transcript.push(Message::Assistant(AssistantMessage {
            text: "One paragraph of a reply, about as long as a real one is.\n\n".repeat(paragraphs),
            ..AssistantMessage::default()
        }));
    }
    session.save().unwrap();
    session.info.id
}

/// Opens the window with this session.
fn open<'a>(
    home: &TempDir,
    id: &str,
    tokio: &Runtime,
    cx: &'a mut TestAppContext,
) -> (Entity<SessionView>, Entity<AppState>, &'a mut VisualTestContext) {
    let backend = Backend::new(home.path(), Keys::new("codez-test-scrolling"));
    let bridge = Bridge::new(backend, tokio.handle().clone());
    cx.update(gpui_kit::init);
    let app = cx.new(|_| AppState::new(home.path().into(), bridge));
    cx.update(|cx| theme::apply(&app.read(cx).preferences.clone(), cx));
    let (view, cx) = cx.add_window_view(|window, cx| {
        let picker = cx.new(|_| NoPicker).into();
        SessionView::new(app.clone(), picker, window, cx)
    });
    app.update(cx, |app, cx| app.open_session(id, cx));
    cx.run_until_parked();
    (view, app, cx)
}

#[gpui_kit::test]
fn a_long_session_scrolls_evenly(cx: &mut TestAppContext) {
    let home = tempdir().unwrap();
    let id = save_long_session(&home);
    let tokio = Runtime::new().unwrap();
    let (view, _, cx) = open(&home, &id, &tokio, cx);
    let list = view.read_with(cx, |view, cx| view.page.read(cx).chat().unwrap().list.clone());
    let offset = |_: &mut VisualTestContext| -list.scroll_px_offset_for_scrollbar().y;
    let height = list.max_offset_for_scrollbar().y;
    assert_eq!(list.item_count(), TURNS * 2);
    assert!(height > px(50_000.0), "the replies outside the screen count too: {height:?}");

    let mut before = offset(cx);
    let step = px(500.0);
    while before > step {
        list.scroll_by(-step);
        view.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        let after = offset(cx);
        assert!(is_close(before - after, step), "moved {:?} at {before:?}", before - after);
        assert!(is_close(list.max_offset_for_scrollbar().y, height), "the scroll bar must not change");
        before = after;
    }
}

#[gpui_kit::test]
fn a_picture_gets_its_room_once_it_is_loaded(cx: &mut TestAppContext) {
    const PICTURE: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="400" height="300"/>"#;
    let home = tempdir().unwrap();
    let folder = tempdir().unwrap();
    let mut session = SessionStore::new(home.path().join("sessions")).create(folder.path()).unwrap();
    session.transcript.push(Message::User { text: "Show me the plan".into(), attached: Vec::new() });
    let text = "The plan:\n\n![Plan](docs/my%20plan.svg)".into();
    session.transcript.push(Message::Assistant(AssistantMessage { text, ..AssistantMessage::default() }));
    session.save().unwrap();

    let tokio = Runtime::new().unwrap();
    let (view, app, cx) = open(&home, &session.info.id, &tokio, cx);
    let list = view.read_with(cx, |view, cx| view.page.read(cx).chat().unwrap().list.clone());
    let height = |cx: &mut VisualTestContext| {
        for _ in 0..3 {
            app.update(cx, |_, cx| cx.notify());
            cx.run_until_parked();
        }
        list.bounds_for_item(1).unwrap().size.height
    };
    let missing = height(cx);
    assert!(missing < px(100.0), "only its name: {missing:?}");

    // The agent draws it after it was shown.
    fs::create_dir(folder.path().join("docs")).unwrap();
    fs::write(folder.path().join("docs/my plan.svg"), PICTURE).unwrap();
    let shown = height(cx);
    assert!(shown > missing + px(250.0), "{shown:?} is too low for the picture");
}

fn is_close(a: Pixels, b: Pixels) -> bool {
    (a - b).abs() < px(1.0)
}
