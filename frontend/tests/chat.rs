//! Stories F4 and F5: reading and finding in the chat, in a real window without a screen.

use std::time::Instant;

use codez_app::{
    actions::{self, Run},
    app::{AppState, Route},
    bridge::Bridge,
    features::session::SessionView,
    theme,
};
use codez_backend::{
    Backend,
    domain::{AssistantMessage, Event, Message, TaskEnd, ToolCall},
    keys::Keys,
    session::SessionStore,
};
use gpui_kit::{Context, Entity, TestAppContext, VisualTestContext, Window, div, prelude::*};
use serde_json::json;
use tempfile::{TempDir, tempdir};
use tokio::runtime::Runtime;

struct NoPicker;

impl Render for NoPicker {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// Keeps what must live as long as the window.
struct Chat<'a> {
    app: Entity<AppState>,
    view: Entity<SessionView>,
    cx: &'a mut VisualTestContext,
    _home: TempDir,
    _tokio: Runtime,
}

fn save(home: &TempDir, turns: usize) -> String {
    let mut session = SessionStore::new(home.path().join("sessions")).create(home.path()).unwrap();
    for turn in 0..turns {
        session.transcript.push(Message::user(format!("Question {turn}")));
        session.transcript.push(Message::Assistant(AssistantMessage {
            text: "One **paragraph** of a reply.\n\n".repeat(8),
            tool_calls: vec![ToolCall {
                id: format!("call{turn}"),
                tool: "bash".into(),
                input: json!({ "command": format!("cargo test {turn}") }),
                signatures: Vec::new(),
            }],
            ..AssistantMessage::default()
        }));
        let text = "ok\n[exit 0, 0.1s]".into();
        session.transcript.push(Message::Output { call_id: format!("call{turn}"), text });
    }
    session.info.last_task = Some(TaskEnd::Stopped { seconds: 3.0 });
    session.save().unwrap();
    session.info.id
}

/// Two long sessions, with the first one open.
fn open(cx: &mut TestAppContext) -> (Chat<'_>, [String; 2]) {
    let home = tempdir().unwrap();
    let ids = [save(&home, 12), save(&home, 12)];
    let tokio = Runtime::new().unwrap();
    let backend = Backend::new(home.path(), Keys::new("codez-test-chat"));
    let bridge = Bridge::new(backend, tokio.handle().clone());

    cx.update(gpui_kit::init);
    let app = cx.new(|_| AppState::new(home.path().into(), bridge));
    cx.update(|cx| {
        actions::bind_keys(cx);
        theme::apply(&app.read(cx).preferences.clone(), cx);
        let app = app.clone();
        cx.on_action(move |Run(action): &Run, cx| app.update(cx, |app, cx| app.run(*action, cx)));
    });
    let (view, cx) = cx.add_window_view(|window, cx| {
        let picker = cx.new(|_| NoPicker).into();
        SessionView::new(app.clone(), picker, window, cx)
    });
    let mut chat = Chat { app, view, cx, _home: home, _tokio: tokio };
    chat.show(&ids[0]);
    (chat, ids)
}

impl Chat<'_> {
    fn show(&mut self, id: &str) {
        self.app.update(self.cx, |app, cx| app.open_session(id, cx));
        self.cx.run_until_parked();
    }

    /// Plays the part of the AI. Nothing is sent.
    fn task(&mut self, events: Vec<Event>) {
        self.app.update(self.cx, |app, cx| {
            let session = app.session_mut().unwrap();
            for event in events {
                session.apply(event, Instant::now());
            }
            cx.notify();
        });
        self.cx.run_until_parked();
    }

    fn press(&mut self, keys: &str) {
        self.cx.simulate_keystrokes(keys);
        self.cx.run_until_parked();
    }

    fn offset(&mut self) -> f32 {
        let list = self.view.read_with(self.cx, |view, cx| view.page.read(cx).chat().unwrap().list.clone());
        f32::from(-list.scroll_px_offset_for_scrollbar().y)
    }

    fn is_at_end(&mut self) -> bool {
        self.view.read_with(self.cx, |view, cx| view.page.read(cx).chat().unwrap().is_at_end())
    }

    fn news(&mut self) -> Option<&'static str> {
        self.view.read_with(self.cx, |view, cx| {
            let page = view.page.read(cx);
            page.chat().unwrap().news(page.app.read(cx).session().unwrap())
        })
    }

    fn found(&mut self) -> Option<String> {
        self.view.read_with(self.cx, |view, cx| view.page.read(cx).find_count(cx))
    }
}

fn text(text: &str) -> Event {
    Event::Text { text: text.into() }
}

#[gpui_kit::test]
fn each_session_keeps_its_place(cx: &mut TestAppContext) {
    let (mut chat, [first, second]) = open(cx);
    assert!(chat.is_at_end(), "a session starts at the bottom");
    chat.press("pageup");
    assert!(!chat.is_at_end());
    let place = chat.offset();

    chat.show(&second);
    assert!(chat.is_at_end());
    chat.show(&first);
    assert_eq!(chat.offset(), place);
    chat.show(&second);
    assert!(chat.is_at_end(), "left at the bottom, so it stays there");
}

#[gpui_kit::test]
fn the_keys_scroll_from_the_composer(cx: &mut TestAppContext) {
    let (mut chat, _) = open(cx);
    let bottom = chat.offset();
    chat.press("home");
    assert_eq!(chat.offset(), 0.0, "also from the very bottom");
    chat.press("end");
    chat.press("pageup");
    let above = chat.offset();
    assert!(above < bottom);
    chat.press("home");
    assert_eq!(chat.offset(), 0.0);
    chat.press("pagedown");
    assert!(chat.offset() > 0.0);
    chat.press("end");
    assert!(chat.is_at_end());

    chat.press("a shift-enter b");
    chat.press("pageup");
    assert!(chat.is_at_end(), "a text with two lines needs the key itself");
}

#[gpui_kit::test]
fn the_button_says_what_is_new(cx: &mut TestAppContext) {
    let (mut chat, _) = open(cx);
    chat.app.update(chat.cx, |app, _| app.session_mut().unwrap().start(&"Go on".into(), Instant::now()));
    chat.task(vec![text("First.")]);
    assert!(chat.is_at_end());
    chat.press("pageup");
    assert_eq!(chat.news(), None);

    chat.task(vec![text(" Second.")]);
    assert!(!chat.is_at_end(), "new text does not move the reader");
    assert_eq!(chat.news(), Some("New text"));
    chat.task(vec![Event::Done { text: String::new() }]);
    assert_eq!(chat.news(), Some("Answer ready"));
    chat.press("end");
    chat.task(Vec::new());
    assert_eq!(chat.news(), None);
}

#[gpui_kit::test]
fn finding_goes_to_messages(cx: &mut TestAppContext) {
    let (mut chat, _) = open(cx);
    chat.press("secondary-f");
    assert_eq!(chat.found().as_deref(), Some(""), "the bar is open and empty");

    chat.cx.simulate_input("question 1");
    chat.cx.run_until_parked();
    // 1, 10 and 11. The search starts where the user reads, near the end.
    assert_ne!(chat.found().as_deref(), Some("1 of 3"));
    while chat.found().as_deref() != Some("3 of 3") {
        chat.press("enter");
    }
    let last = chat.offset();
    chat.press("enter");
    assert_eq!(chat.found().as_deref(), Some("1 of 3"));
    assert!(chat.offset() < last - 100.0, "the chat follows the match");
    chat.press("shift-enter");
    assert_eq!(chat.found().as_deref(), Some("3 of 3"));

    chat.press("secondary-a");
    chat.cx.simulate_input("question 3");
    chat.cx.run_until_parked();
    assert_eq!(chat.found().as_deref(), Some("1 of 1"));
    chat.press("secondary-a");
    chat.cx.simulate_input("cargo test");
    chat.cx.run_until_parked();
    assert_eq!(chat.found().as_deref(), Some("No results"), "the chat does not show commands");
    chat.press("escape");
    assert_eq!(chat.found(), None);
}

#[gpui_kit::test]
fn only_what_comes_before_your_eyes_is_new(cx: &mut TestAppContext) {
    let (mut chat, [first, second]) = open(cx);
    let count = |chat: &mut Chat| chat.app.read_with(chat.cx, |app, _| app.session().unwrap().entries.len());
    let is_new = |chat: &mut Chat, entry| {
        chat.view.read_with(chat.cx, |view, cx| view.page.read(cx).arrival(entry).is_some())
    };
    let last = count(&mut chat) - 1;
    assert!(!is_new(&mut chat, last), "the session was only opened");

    chat.app.update(chat.cx, |app, _| app.session_mut().unwrap().start(&"Go on".into(), Instant::now()));
    chat.task(Vec::new());
    assert!(is_new(&mut chat, last + 1), "the message slides in");

    chat.app.update(chat.cx, |app, cx| app.show(Route::Usage, cx));
    chat.cx.run_until_parked();
    chat.show(&second);
    chat.app.update(chat.cx, |app, cx| {
        app.open_session(&first, cx);
        app.session_mut().unwrap().apply(Event::Stopped, Instant::now());
    });
    chat.cx.run_until_parked();
    assert!(!is_new(&mut chat, last + 2), "it ended while another chat was on screen");
}
