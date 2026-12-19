//! Mermaid and SVG diagrams in replies: zoom with gestures and buttons, the large view, the source, and
//! the card of a mistake. In a real window without a screen.

use codez_app::{
    actions::{self, Run},
    app::AppState,
    bridge::Bridge,
    features::session::SessionView,
    theme,
};
use codez_backend::{
    Backend,
    domain::{AssistantMessage, Message, TaskEnd},
    keys::Keys,
    session::SessionStore,
};
use gpui_kit::{
    Bounds, Context, Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, PinchEvent, Pixels,
    ScrollDelta, ScrollEvent, TestAppContext, TouchPhase, VisualTestContext, Window, div, point, prelude::*,
    px,
};
use tempfile::{TempDir, tempdir};
use tokio::runtime::Runtime;

const REPLY: &str = "Here:\n\n```mermaid\nflowchart LR\n  a[Ask] --> b[Plan] --> c[Answer]\n```\n";

struct NoPicker;

impl Render for NoPicker {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

struct Chat<'a> {
    cx: &'a mut VisualTestContext,
    _view: Entity<SessionView>,
    _home: TempDir,
    _tokio: Runtime,
}

fn open(cx: &mut TestAppContext) -> Chat<'_> {
    open_with(cx, REPLY)
}

fn open_with<'a>(cx: &'a mut TestAppContext, text: &str) -> Chat<'a> {
    let home = tempdir().unwrap();
    let mut session = SessionStore::new(home.path().join("sessions")).create(home.path()).unwrap();
    session.transcript.push(Message::user("Draw it"));
    let reply = AssistantMessage { text: text.into(), ..AssistantMessage::default() };
    session.transcript.push(Message::Assistant(reply));
    session.info.last_task = Some(TaskEnd::Stopped { seconds: 1.0 });
    session.save().unwrap();
    let id = session.info.id;

    let tokio = Runtime::new().unwrap();
    let backend = Backend::new(home.path(), Keys::new("codez-test-diagram"));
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
    app.update(cx, |app, cx| app.open_session(&id, cx));
    cx.run_until_parked();
    Chat { cx, _view: view, _home: home, _tokio: tokio }
}

impl Chat<'_> {
    fn picture(&mut self, place: &'static str) -> Option<Bounds<Pixels>> {
        self.cx.run_until_parked();
        self.cx.debug_bounds(place)
    }

    fn chat_picture(&mut self) -> Bounds<Pixels> {
        self.picture("diagram-picture-chat").expect("the diagram is drawn")
    }

    fn pinch(&mut self, at: gpui_kit::Point<Pixels>, delta: f32) {
        let event =
            PinchEvent { position: at, delta, modifiers: Modifiers::default(), phase: TouchPhase::Moved };
        self.cx.simulate_event(event);
    }

    fn double_click(&mut self, at: gpui_kit::Point<Pixels>) {
        for click_count in [1, 2] {
            let down = MouseDownEvent {
                button: MouseButton::Left,
                position: at,
                modifiers: Modifiers::default(),
                click_count,
                first_mouse: false,
            };
            self.cx.simulate_event(down);
            let up = MouseUpEvent {
                button: MouseButton::Left,
                position: at,
                modifiers: Modifiers::default(),
                click_count,
            };
            self.cx.simulate_event(up);
        }
    }
}

#[gpui_kit::test]
fn a_pinch_zooms_the_diagram(cx: &mut TestAppContext) {
    let mut chat = open(cx);
    let before = chat.chat_picture();
    let frame = chat.picture("diagram-frame-chat").unwrap();
    chat.pinch(before.center(), 0.5);
    let after = chat.chat_picture();
    assert!(after.size.width > before.size.width * 1.4, "{before:?} -> {after:?}");
    let zoomed_frame = chat.picture("diagram-frame-chat").unwrap();
    assert_eq!(zoomed_frame.size.height, frame.size.height, "the row keeps its height");
}

#[gpui_kit::test]
fn cmd_and_the_wheel_zoom_but_the_wheel_alone_does_not(cx: &mut TestAppContext) {
    let mut chat = open(cx);
    let before = chat.chat_picture();
    let wheel = |modifiers| ScrollEvent {
        position: before.center(),
        delta: ScrollDelta::Pixels(point(px(0.0), px(40.0))),
        modifiers,
        ..ScrollEvent::default()
    };
    chat.cx.simulate_event(wheel(Modifiers::default()));
    assert_eq!(chat.chat_picture().size, before.size);
    let secondary = chat.cx.update(|_, cx| Modifiers::secondary_key(cx));
    chat.cx.simulate_event(wheel(secondary));
    assert!(chat.chat_picture().size.width > before.size.width);
}

#[gpui_kit::test]
fn a_double_click_zooms_in_and_back(cx: &mut TestAppContext) {
    let mut chat = open(cx);
    let before = chat.chat_picture();
    chat.double_click(before.center());
    let zoomed = chat.chat_picture();
    assert!(zoomed.size.width > before.size.width * 1.5, "{before:?} -> {zoomed:?}");
    chat.double_click(before.center());
    assert_eq!(chat.chat_picture().size, before.size, "fits again");
}

#[gpui_kit::test]
fn the_large_view_opens_and_esc_closes_it(cx: &mut TestAppContext) {
    let mut chat = open(cx);
    let center = chat.chat_picture().center();
    chat.cx.simulate_mouse_move(center, None, Modifiers::default());
    let button = chat.picture("diagram-open-large").expect("the button is there");
    chat.cx.simulate_click(button.center(), Modifiers::default());
    let large = chat.picture("diagram-picture-window").expect("the large view is open");
    assert!(large.size.width > chat.chat_picture().size.width, "larger than in the chat");
    chat.cx.simulate_keystrokes("=");
    let zoomed = chat.picture("diagram-picture-window").unwrap();
    assert!(zoomed.size.width > large.size.width);
    chat.cx.simulate_keystrokes("escape");
    assert!(chat.picture("diagram-picture-window").is_none(), "closed");
}

#[gpui_kit::test]
fn code_flips_between_the_drawing_and_its_source(cx: &mut TestAppContext) {
    let mut chat = open(cx);
    let center = chat.chat_picture().center();
    chat.cx.simulate_mouse_move(center, None, Modifiers::default());
    let code = chat.picture("diagram-code").expect("the toolbar shows on hover");
    chat.cx.simulate_click(code.center(), Modifiers::default());
    assert!(chat.picture("diagram-picture-chat").is_none(), "the source instead");
    let code = chat.picture("diagram-code").unwrap();
    chat.cx.simulate_click(code.center(), Modifiers::default());
    assert!(chat.picture("diagram-picture-chat").is_some(), "the drawing again");
}

#[gpui_kit::test]
fn a_broken_diagram_says_why(cx: &mut TestAppContext) {
    let mut chat = open_with(cx, "```mermaid\nflowchart LR\n  A --> B\n  B -> C\n```\n");
    assert!(chat.picture("diagram-picture-chat").is_none());
    assert!(chat.picture("diagram-show-code").is_some(), "the card of the mistake");
}

#[gpui_kit::test]
fn an_svg_block_is_drawn(cx: &mut TestAppContext) {
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="60"><rect width="120" height="60" fill="teal"/></svg>"#;
    let mut chat = open_with(cx, &format!("```svg\n{svg}\n```\n"));
    let picture = chat.chat_picture();
    assert!(picture.size.width > px(100.0), "{picture:?}");
}
