//! Story F4: scrolling in a long session.

use std::{
    fs,
    time::{Duration, Instant},
};

use codez_app::{
    app::{AppState, Route},
    bridge::Bridge,
    features::session::SessionView,
    theme,
};
use codez_backend::{
    Backend,
    domain::{AssistantMessage, Attached, Event, Message, ToolCall},
    keys::Keys,
    session::SessionStore,
};
use gpui_kit::{
    Context, Entity, Pixels, TestAppContext, VisualTestContext, Window, div, prelude::*, px, size,
};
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
    let height = list.max_offset_for_scrollbar().y;
    assert_eq!(list.item_count(), TURNS * 2);
    assert!(height > px(50_000.0), "the replies outside the screen count too: {height:?}");

    // What the user sees moves by the step, also where rows outside the screen were only guessed so far.
    let step = px(500.0);
    let mut steps = 0;
    // The rows above the screen are measured, so the offset tells how far it is to the top.
    while -list.scroll_px_offset_for_scrollbar().y > step {
        let top = list.logical_scroll_top().item_ix;
        let before = list.bounds_for_item(top).unwrap().top();
        list.scroll_by(-step);
        view.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        let after = list.bounds_for_item(top).unwrap().top();
        assert!(is_close(after - before, step), "moved {:?} at row {top}", after - before);
        steps += 1;
    }
    assert!(steps > 50, "it went all the way up in {steps} steps");
}

#[gpui_kit::test]
fn find_also_reads_the_texts_that_were_not_on_the_screen(cx: &mut TestAppContext) {
    let home = tempdir().unwrap();
    let id = save_long_session(&home);
    let tokio = Runtime::new().unwrap();
    let (view, _, cx) = open(&home, &id, &tokio, cx);
    let page = view.read_with(cx, |view, _| view.page.clone());
    assert!(
        page.read_with(cx, |page, _| page.chat().unwrap().text(0).is_none()),
        "not parsed before it is needed"
    );
    page.update_in(cx, |page, window, cx| page.open_find(window, cx));
    cx.run_until_parked();
    cx.simulate_input("question 1");
    cx.run_until_parked();
    // Question 1, and 10 to 19. It starts at the screen, which is at the end.
    assert_eq!(page.read_with(cx, |page, cx| page.find_count(cx)), Some("11 of 11".into()));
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

/// A white PNG of 30 × 400 pixels.
#[rustfmt::skip]
const TALL_PICTURE: [u8; 84] = [137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 30, 0, 0, 1, 144, 1, 0, 0, 0, 0, 145, 134, 237, 19, 0, 0, 0, 27, 73, 68, 65, 84, 120, 218, 99, 248, 15, 4, 12, 163, 196, 40, 49, 74, 140, 18, 163, 196, 40, 49, 74, 12, 101, 2, 0, 10, 173, 58, 27, 235, 170, 189, 226, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130];

#[gpui_kit::test]
fn a_tall_picture_stays_in_its_frame(cx: &mut TestAppContext) {
    let home = tempdir().unwrap();
    let mut session = SessionStore::new(home.path().join("sessions")).create(home.path()).unwrap();
    let attached = vec![Attached::Picture { file: "tall.png".into() }];
    session.transcript.push(Message::User { text: "What is this?".into(), attached });
    session.save().unwrap();
    let store = home.path().join("sessions").join(&session.info.id).join("attachments");
    fs::create_dir_all(&store).unwrap();
    fs::write(store.join("tall.png"), TALL_PICTURE).unwrap();

    let tokio = Runtime::new().unwrap();
    let (view, _, cx) = open(&home, &session.info.id, &tokio, cx);
    // Also once it is loaded, which takes a moment.
    for _ in 0..20 {
        view.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        let bounds = cx.debug_bounds("sent-picture").expect("the picture is in the message");
        assert!(bounds.size.height <= px(200.0), "{bounds:?} covers the chat below");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// A reply can be taller than the part of the chat that is drawn whole. At its end, what comes after it is
/// on the screen too.
#[gpui_kit::test]
fn what_follows_a_very_long_reply_stays_on_the_screen(cx: &mut TestAppContext) {
    const PICTURE: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="400" height="300"/>"#;
    let home = tempdir().unwrap();
    let folder = tempdir().unwrap();
    fs::write(folder.path().join("plan.svg"), PICTURE).unwrap();
    let reply = |text: String| Message::Assistant(AssistantMessage { text, ..AssistantMessage::default() });
    let mut session = SessionStore::new(home.path().join("sessions")).create(folder.path()).unwrap();
    session.transcript.push(Message::user("Explain it"));
    session.transcript.push(reply("One paragraph of a reply.\n\n".repeat(200)));
    session.transcript.push(Message::user("Show me the plan"));
    session.transcript.push(reply("![Plan](plan.svg)".into()));
    session.save().unwrap();

    let tokio = Runtime::new().unwrap();
    let (view, _, cx) = open(&home, &session.info.id, &tokio, cx);
    let list = view.read_with(cx, |view, cx| view.page.read(cx).chat().unwrap().list.clone());
    let draw = |cx: &mut VisualTestContext| {
        view.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
    };
    for _ in 0..100 {
        draw(cx);
        if cx.debug_bounds("reply-picture").is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(cx.debug_bounds("reply-picture").is_some(), "the picture did not load");
    for step in 0..5 {
        list.scroll_by(px(-40.0));
        draw(cx);
        assert_eq!(list.logical_scroll_top().item_ix, 1, "the end of the long reply is on the screen");
        assert!(cx.debug_bounds("reply-picture").is_some(), "the picture was gone after step {step}");
    }
}

/// Saves a session of `turns` times a question, a command and a reply.
fn save_huge_session(home: &TempDir, turns: usize) -> String {
    let mut session = SessionStore::new(home.path().join("sessions")).create(home.path()).unwrap();
    for turn in 0..turns {
        let call_id = format!("c{turn}");
        let input = serde_json::json!({ "command": format!("ls {turn}") });
        let call = ToolCall { id: call_id.clone(), tool: "bash".into(), input, signatures: Vec::new() };
        session.transcript.push(Message::user(format!("Question {turn}")));
        session.transcript.push(Message::Assistant(AssistantMessage {
            tool_calls: vec![call],
            ..AssistantMessage::default()
        }));
        session.transcript.push(Message::Output { call_id, text: "line of output\n".repeat(20) });
        session.transcript.push(Message::Assistant(AssistantMessage {
            text: "One paragraph of a reply, with `code` and **bold**.\n\n".repeat(3),
            ..AssistantMessage::default()
        }));
    }
    session.save().unwrap();
    session.info.id
}

/// The work of a frame must not grow with the length of the chat. The bounds are about ten times what it
/// takes, for slow machines, but below what drawing every row whole took: 1.7 s to open, 130 ms after a
/// resize, and 250 µs to look for changes.
#[gpui_kit::test]
fn a_huge_session_costs_little_per_frame(cx: &mut TestAppContext) {
    let home = tempdir().unwrap();
    let id = save_huge_session(&home, 1000);
    let tokio = Runtime::new().unwrap();
    let started = Instant::now();
    let (view, app, cx) = open(&home, &id, &tokio, cx);
    let opened = started.elapsed();
    let page = view.read_with(cx, |view, _| view.page.clone());
    let list = page.read_with(cx, |page, _| page.chat().unwrap().list.clone());
    assert_eq!(list.item_count(), 3000);
    assert!(opened < Duration::from_millis(800), "opening took {opened:?}");

    // Nothing changed, so the chat finds that at once.
    let started = Instant::now();
    for _ in 0..200 {
        page.read_with(cx, |page, cx| {
            let changes = page.chat().unwrap().changes(app.read(cx).session().unwrap());
            assert!(changes.is_empty());
        });
    }
    let per_frame = started.elapsed() / 200;
    assert!(per_frame < Duration::from_micros(30), "looking for changes took {per_frame:?}");

    // Another width draws only the rows near the screen whole. The fastest of three, so that a busy machine
    // that stops the test for a moment does not count.
    let mut per_resize = Duration::MAX;
    for step in 0..3 {
        let started = Instant::now();
        cx.simulate_resize(size(px(1000.0 + 20.0 * step as f32), px(800.0)));
        cx.run_until_parked();
        per_resize = per_resize.min(started.elapsed());
    }
    assert!(per_resize < Duration::from_millis(60), "a frame after a resize took {per_resize:?}");
    assert!(list.max_offset_for_scrollbar().y > px(100_000.0), "the rows outside the screen still count");

    // Scrolling draws the rows that come near whole, and only those.
    let started = Instant::now();
    let frames = 30;
    for _ in 0..frames {
        list.scroll_by(px(-400.0));
        view.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
    }
    let per_frame = started.elapsed() / frames;
    eprintln!("a frame while scrolling took {per_frame:?}");
    assert!(per_frame < Duration::from_millis(60), "a frame while scrolling took {per_frame:?}");
}

/// A retry while the user looks at another page replaces the reply. Coming back, the chat shows the new
/// one, not the start of the old one with the end of the new one.
#[gpui_kit::test]
fn a_reply_that_was_replaced_meanwhile_is_shown_whole(cx: &mut TestAppContext) {
    let home = tempdir().unwrap();
    let id = save_huge_session(&home, 2);
    let tokio = Runtime::new().unwrap();
    let (view, app, cx) = open(&home, &id, &tokio, cx);
    let apply = |events: Vec<Event>, cx: &mut VisualTestContext| {
        app.update(cx, |app, cx| {
            let session = app.session_mut().unwrap();
            for event in events {
                session.apply(event, Instant::now());
            }
            cx.notify();
        });
        cx.run_until_parked();
    };
    app.update(cx, |app, _| app.session_mut().unwrap().start(&"Go on".into(), Instant::now()));
    apply(vec![Event::Text { text: "Old words".into() }], cx);

    app.update(cx, |app, cx| app.show(Route::Usage, cx));
    cx.run_until_parked();
    let retry = Event::Retrying { reason: "HTTP 529 overloaded".into(), wait_s: 1 };
    apply(vec![retry, Event::Text { text: "A new reply that is longer".into() }], cx);
    app.update(cx, |app, cx| app.show(Route::Session, cx));
    cx.run_until_parked();

    let page = view.read_with(cx, |view, _| view.page.clone());
    let shown = page.read_with(cx, |page, cx| {
        let chat = page.chat().unwrap();
        let entries = app.read(cx).session().unwrap().entries.len();
        let row = chat.row_of(entries - 1).unwrap();
        chat.text(row).map(|text| text.read(cx).rendered_text().as_str().to_owned())
    });
    let shown = shown.expect("the reply is on the screen, so it is parsed");
    assert!(shown.contains("A new reply that is longer"), "{shown:?}");
    assert!(!shown.contains("Old"), "{shown:?}");
}

fn is_close(a: Pixels, b: Pixels) -> bool {
    (a - b).abs() < px(1.0)
}
