//! Stories 11, 12 and 13 in the window: pictures and long pastes in the composer, and messages that wait
//! while a task runs.

use std::{path::Path, time::Instant};

use codez_app::{
    actions,
    app::{AppState, Entry},
    bridge::Bridge,
    features::{
        model_picker::ModelPicker,
        session::{
            SessionView,
            attachments::{Draft, Item, Kind, PictureSource, Shown},
        },
    },
    theme,
};
use codez_backend::{
    Backend,
    domain::{AssistantMessage, Event, Message, Question, TaskEnd, ToolCall},
    keys::Keys,
    session::SessionStore,
};
use gpui_kit::{ClipboardItem, Entity, Image, ImageFormat, TestAppContext, VisualTestContext, prelude::*};
use tempfile::{TempDir, tempdir};
use tokio::runtime::Runtime;

/// A PNG of one pixel.
const PIXEL: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

fn save_session(home: &Path) -> String {
    let mut session = SessionStore::new(home.join("sessions")).create(home).unwrap();
    session.transcript.push(Message::user("Hi"));
    session.save().unwrap();
    session.info.id
}

struct Screen<'a> {
    app: Entity<AppState>,
    cx: &'a mut VisualTestContext,
    _tokio: Runtime,
}

fn open<'a>(home: &TempDir, cx: &'a mut TestAppContext) -> Screen<'a> {
    // Never driven: a task that is sent never starts, so the test needs no provider and stays on one thread.
    let tokio = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let backend = Backend::new(home.path(), Keys::new("codez-test-attachments"));
    let bridge = Bridge::new(backend, tokio.handle().clone());
    cx.update(gpui_kit::init);
    cx.update(actions::bind_keys);
    let app = cx.new(|_| AppState::new(home.path().into(), bridge));
    cx.update(|cx| theme::apply(&app.read(cx).preferences.clone(), cx));
    let shown = app.clone();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let picker = cx.new(|cx| ModelPicker::new(shown.clone(), window, cx)).into();
        SessionView::new(shown, picker, window, cx)
    });
    Screen { app, cx, _tokio: tokio }
}

impl Screen<'_> {
    fn show(&mut self, id: &str) {
        self.app.update(self.cx, |app, cx| app.open_session(id, cx));
        self.cx.run_until_parked();
    }

    fn paste(&mut self, item: ClipboardItem) {
        self.cx.write_to_clipboard(item);
        self.cx.simulate_keystrokes("secondary-v");
        self.cx.run_until_parked();
    }

    fn paste_picture(&mut self) {
        let bytes = data_url::DataUrl::process(PIXEL).unwrap().decode_to_vec().unwrap().0;
        self.paste(ClipboardItem::new_image(&Image::from_bytes(ImageFormat::Png, bytes)));
    }

    /// What is in the composer. Copies it, as the user would.
    fn text(&mut self) -> String {
        self.cx.write_to_clipboard(ClipboardItem::new_string(String::new()));
        self.cx.simulate_keystrokes("secondary-a secondary-c right");
        self.cx.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default()
    }

    fn entries(&mut self) -> Vec<Entry> {
        self.app.read_with(self.cx, |app, _| app.session().unwrap().entries.clone())
    }

    /// The attachments of the last message.
    fn last_attached(&mut self) -> Vec<Shown> {
        let entries = self.entries();
        let attached = entries.iter().rev().find_map(|entry| match entry {
            Entry::Attached(shown) => Some(shown.clone()),
            _ => None,
        });
        attached.unwrap_or_default()
    }

    /// The session acts as if a task runs, without a provider.
    fn start_a_task(&mut self) {
        self.app.update(self.cx, |app, _| app.session_mut().unwrap().start(&"Work".into(), Instant::now()));
    }

    fn waiting_texts(&mut self) -> Vec<String> {
        self.app.read_with(self.cx, |app, _| {
            app.session().unwrap().waiting.iter().map(|waiting| waiting.draft.text.clone()).collect()
        })
    }

    fn id(&mut self) -> String {
        self.app.read_with(self.cx, |app, _| app.current.clone().unwrap())
    }
}

fn is_picture(shown: &Shown) -> bool {
    matches!(shown, Shown::Picture(PictureSource::Image(_), Some(_)))
}

// ---- Story 11 ----

#[gpui_kit::test]
fn pasting_a_picture_adds_a_tile(cx: &mut TestAppContext) {
    let home = tempdir().unwrap();
    let id = save_session(home.path());
    let mut screen = open(&home, cx);
    screen.show(&id);

    screen.paste_picture();
    assert_eq!(screen.text(), "", "the picture is not pasted as text");
    screen.paste(ClipboardItem::new_string("What is this?".into()));
    assert_eq!(screen.text(), "What is this?");

    screen.cx.simulate_keystrokes("enter");
    screen.cx.run_until_parked();
    let attached = screen.last_attached();
    assert_eq!(attached.len(), 1);
    assert!(is_picture(&attached[0]));
    assert!(screen.entries().contains(&Entry::User("What is this?".into())));
}

#[gpui_kit::test]
fn at_most_ten_pictures(cx: &mut TestAppContext) {
    let home = tempdir().unwrap();
    let id = save_session(home.path());
    let mut screen = open(&home, cx);
    screen.show(&id);

    for _ in 0..11 {
        screen.paste_picture();
    }
    screen.cx.simulate_keystrokes("enter");
    screen.cx.run_until_parked();
    assert_eq!(screen.last_attached().len(), 10);
}

#[gpui_kit::test]
fn each_session_keeps_its_pictures(cx: &mut TestAppContext) {
    let home = tempdir().unwrap();
    let ids = [save_session(home.path()), save_session(home.path())];
    let mut screen = open(&home, cx);
    screen.show(&ids[0]);
    screen.paste_picture();
    screen.show(&ids[1]);
    screen.show(&ids[0]);

    screen.cx.simulate_keystrokes("enter");
    screen.cx.run_until_parked();
    assert!(screen.last_attached().iter().any(is_picture));
}

#[gpui_kit::test]
fn a_picture_that_loads_stays_in_its_session(cx: &mut TestAppContext) {
    let home = tempdir().unwrap();
    let ids = [save_session(home.path()), save_session(home.path())];
    let mut screen = open(&home, cx);
    screen.show(&ids[0]);
    // The picture is checked in the background, and the user goes on before it is done.
    let bytes = data_url::DataUrl::process(PIXEL).unwrap().decode_to_vec().unwrap().0;
    screen.cx.write_to_clipboard(ClipboardItem::new_image(&Image::from_bytes(ImageFormat::Png, bytes)));
    screen.cx.simulate_keystrokes("secondary-v enter");
    assert!(!screen.last_attached().iter().any(is_picture), "not sent without its picture");
    screen.app.update(screen.cx, |app, cx| app.open_session(&ids[1], cx));
    screen.cx.run_until_parked();

    screen.cx.simulate_input("Here");
    screen.cx.simulate_keystrokes("enter");
    screen.cx.run_until_parked();
    assert!(screen.last_attached().is_empty(), "the other session did not get it");
    screen.show(&ids[0]);
    screen.cx.simulate_keystrokes("enter");
    screen.cx.run_until_parked();
    assert!(screen.last_attached().iter().any(is_picture));
}

#[gpui_kit::test]
fn backspace_at_the_start_takes_out_the_last_one(cx: &mut TestAppContext) {
    let home = tempdir().unwrap();
    let id = save_session(home.path());
    let mut screen = open(&home, cx);
    screen.show(&id);
    screen.paste_picture();
    screen.cx.simulate_input("x");

    screen.cx.simulate_keystrokes("backspace backspace");
    screen.cx.simulate_input("Hi again");
    screen.cx.simulate_keystrokes("enter");
    screen.cx.run_until_parked();
    let entries = screen.entries();
    assert!(!matches!(entries[entries.len() - 2], Entry::Attached(_)), "the picture was taken out");
}

// ---- Story 12 ----

#[gpui_kit::test]
fn a_long_paste_becomes_a_chip(cx: &mut TestAppContext) {
    let home = tempdir().unwrap();
    let id = save_session(home.path());
    let mut screen = open(&home, cx);
    screen.show(&id);

    let text: String = (0..240).map(|line| format!("line {line}\n")).collect();
    screen.paste(ClipboardItem::new_string(text.clone()));
    assert_eq!(screen.text(), "");
    screen.paste(ClipboardItem::new_string("a\nb".into()));
    assert_eq!(screen.text(), "a\nb", "a short paste stays text");

    screen.cx.simulate_keystrokes("enter");
    screen.cx.run_until_parked();
    let attached = screen.last_attached();
    let [Shown::Chip { kind: Kind::Paste, label, path: None, letters: Some(letters) }] = &attached[..] else {
        panic!("{attached:?}")
    };
    assert_eq!(label, "Pasted text · 240 lines");
    assert!(letters.abs_diff(text.len()) < 4, "counted from the text: {letters}");
}

#[gpui_kit::test]
fn a_message_that_cannot_be_sent_comes_back(cx: &mut TestAppContext) {
    let home = tempdir().unwrap();
    let id = save_session(home.path());
    let mut screen = open(&home, cx);
    screen.show(&id);
    let gone = home.path().join("gone.txt");
    let draft = Draft { text: "Read this".into(), items: vec![Item::path(&gone, Some(home.path()), 10)] };
    let before = screen.entries();

    screen.app.update(screen.cx, |app, cx| app.send(draft, cx));
    screen.cx.run_until_parked();
    assert_eq!(screen.entries(), before, "the chat looks as before");
    assert_eq!(screen.text(), "Read this", "the message is back in the box");
    let is_working = screen.app.read_with(screen.cx, |app, _| app.session().unwrap().is_working());
    assert!(!is_working);
}

// ---- Story 13 ----

#[gpui_kit::test]
fn messages_wait_while_a_task_runs(cx: &mut TestAppContext) {
    let home = tempdir().unwrap();
    let id = save_session(home.path());
    let mut screen = open(&home, cx);
    screen.show(&id);
    screen.start_a_task();

    screen.cx.simulate_input("also add a test");
    screen.cx.simulate_keystrokes("enter");
    screen.cx.simulate_input("and docs");
    screen.cx.simulate_keystrokes("enter");
    screen.cx.run_until_parked();

    assert_eq!(screen.waiting_texts(), ["also add a test", "and docs"]);
    assert_eq!(screen.text(), "", "the box is empty again");
    assert!(!screen.entries().contains(&Entry::User("and docs".into())), "not in the chat before it is read");
}

#[gpui_kit::test]
fn a_waiting_message_goes_into_the_chat_when_it_is_read(cx: &mut TestAppContext) {
    let home = tempdir().unwrap();
    let id = save_session(home.path());
    let mut screen = open(&home, cx);
    screen.show(&id);
    screen.start_a_task();
    screen.cx.simulate_input("also add a test");
    screen.cx.simulate_keystrokes("enter");
    screen.cx.run_until_parked();

    let id = screen.id();
    screen.app.update(screen.cx, |app, cx| {
        let key = app.session().unwrap().waiting[0].key;
        app.session_mut().unwrap().set_waiting_id(key, 7);
        app.take_events(
            &id,
            vec![Event::MessagesRead { ids: vec![7] }, Event::Text { text: "On it.".into() }],
            cx,
        );
    });
    assert!(screen.waiting_texts().is_empty());
    let entries = screen.entries();
    assert_eq!(
        entries[entries.len() - 2..],
        [Entry::User("also add a test".into()), Entry::Reply("On it.".into())]
    );
}

#[gpui_kit::test]
fn stopping_gives_waiting_messages_back(cx: &mut TestAppContext) {
    let home = tempdir().unwrap();
    let id = save_session(home.path());
    let mut screen = open(&home, cx);
    screen.show(&id);
    screen.start_a_task();
    screen.cx.simulate_input("first");
    screen.cx.simulate_keystrokes("enter");
    screen.cx.simulate_input("second");
    screen.cx.simulate_keystrokes("enter");
    screen.cx.run_until_parked();

    let id = screen.id();
    screen.app.update(screen.cx, |app, cx| app.take_events(&id, vec![Event::Stopped], cx));
    screen.cx.run_until_parked();
    assert!(screen.waiting_texts().is_empty());
    assert_eq!(screen.text(), "first\n\nsecond");
}

#[gpui_kit::test]
fn after_a_finished_task_waiting_messages_start_the_next(cx: &mut TestAppContext) {
    let home = tempdir().unwrap();
    let id = save_session(home.path());
    let mut screen = open(&home, cx);
    screen.show(&id);
    screen.start_a_task();
    screen.cx.simulate_input("one more thing");
    screen.cx.simulate_keystrokes("enter");
    screen.cx.run_until_parked();

    let id = screen.id();
    screen
        .app
        .update(screen.cx, |app, cx| app.take_events(&id, vec![Event::Done { text: "Done.".into() }], cx));
    assert!(screen.waiting_texts().is_empty());
    assert_eq!(screen.entries().last(), Some(&Entry::User("one more thing".into())));
}

#[gpui_kit::test]
fn a_waiting_message_can_be_taken_back(cx: &mut TestAppContext) {
    let home = tempdir().unwrap();
    let id = save_session(home.path());
    let mut screen = open(&home, cx);
    screen.show(&id);
    screen.start_a_task();
    screen.cx.simulate_input("forget this");
    screen.cx.simulate_keystrokes("enter");
    screen.cx.run_until_parked();

    let taken = screen.app.update(screen.cx, |app, _| {
        let key = app.session().unwrap().waiting[0].key;
        app.take_back(key)
    });
    assert_eq!(taken.map(|draft| draft.text), Some("forget this".into()));
    assert!(screen.waiting_texts().is_empty());
}

// ---- Story 16 ----

#[gpui_kit::test]
fn a_choice_is_sent_with_a_click(cx: &mut TestAppContext) {
    let home = tempdir().unwrap();
    let mut session = SessionStore::new(home.path().join("sessions")).create(home.path()).unwrap();
    let input = serde_json::json!({
        "question": "Which currency?",
        "choices": [{ "answer": "Rupee" }, { "answer": "Dollar" }],
        "why": "The shop sells in India."
    });
    let call = ToolCall { id: "a".into(), tool: Question::TOOL.into(), input, signatures: Vec::new() };
    session.transcript.push(Message::user("Add prices"));
    session
        .transcript
        .push(Message::Assistant(AssistantMessage { tool_calls: vec![call], ..AssistantMessage::default() }));
    session.transcript.push(Message::Output { call_id: "a".into(), text: Question::SHOWN.into() });
    session.info.last_task =
        Some(TaskEnd::Done { seconds: 1.0, commands: 0, tokens: 1, reported_cost_usd: None, asks: true });
    session.save().unwrap();
    let mut screen = open(&home, cx);
    screen.show(&session.info.id);

    let choice = screen.cx.debug_bounds("choice-1").expect("the choices are shown");
    screen.cx.simulate_click(choice.center(), gpui_kit::Modifiers::default());
    assert_eq!(screen.entries().last(), Some(&Entry::User("Dollar".into())));
    screen.cx.run_until_parked();
    assert!(screen.cx.debug_bounds("choice-1").is_none(), "an answered question has no choices");
}
