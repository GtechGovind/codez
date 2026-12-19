//! Stories F4, F7 and F8: the text field and the bar below it.

use std::path::Path;

use codez_app::{
    actions,
    app::{AppEvent, AppState, Overlay},
    bridge::Bridge,
    features::{
        model_picker::ModelPicker,
        session::{SessionView, controls::Fit},
    },
    models::Effort,
    theme,
};
use codez_backend::{Backend, domain::Message, keys::Keys, session::SessionStore};
use gpui_kit::{Entity, TestAppContext, VisualTestContext, prelude::*};
use tempfile::{TempDir, tempdir};
use tokio::runtime::Runtime;

fn save_session(home: &Path, messages: &[&str]) -> String {
    let mut session = SessionStore::new(home.join("sessions")).create(home).unwrap();
    for text in messages {
        session.transcript.push(Message::User { text: (*text).into(), attached: Vec::new() });
    }
    session.save().unwrap();
    session.info.id
}

struct Screen<'a> {
    app: Entity<AppState>,
    cx: &'a mut VisualTestContext,
    _tokio: Runtime,
}

fn open<'a>(home: &TempDir, cx: &'a mut TestAppContext) -> Screen<'a> {
    let tokio = Runtime::new().unwrap();
    let backend = Backend::new(home.path(), Keys::new("codez-test-composer"));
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
    fn show(&mut self, session: Option<&str>) {
        self.app.update(self.cx, |app, cx| match session {
            Some(id) => app.open_session(id, cx),
            None => app.new_session(cx),
        });
        self.cx.run_until_parked();
    }

    /// What is in the composer. Copies it, as the user would.
    fn text(&mut self) -> String {
        self.cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(String::new()));
        self.cx.simulate_keystrokes("secondary-a secondary-c right");
        self.cx.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default()
    }
}

#[gpui_kit::test]
fn each_session_keeps_its_draft(cx: &mut TestAppContext) {
    let home = tempdir().unwrap();
    let ids = [save_session(home.path(), &["one"]), save_session(home.path(), &["two"])];
    let mut screen = open(&home, cx);

    screen.show(None);
    screen.cx.simulate_input("for home");
    screen.show(Some(&ids[0]));
    assert_eq!(screen.text(), "");
    screen.cx.simulate_input("for the first");
    screen.show(Some(&ids[1]));
    assert_eq!(screen.text(), "");

    screen.show(Some(&ids[0]));
    assert_eq!(screen.text(), "for the first");
    screen.show(None);
    assert_eq!(screen.text(), "for home");

    // A text that comes together with another session goes to that session.
    screen.app.update(screen.cx, |app, cx| {
        app.open_session(&ids[1], cx);
        cx.emit(AppEvent::FillComposer("for the second".into()));
    });
    screen.cx.run_until_parked();
    assert_eq!(screen.text(), "for the second");
    screen.show(None);
    assert_eq!(screen.text(), "for home");
}

#[gpui_kit::test]
fn the_up_arrow_brings_back_messages(cx: &mut TestAppContext) {
    let home = tempdir().unwrap();
    let id = save_session(home.path(), &["older", "newer"]);
    let mut screen = open(&home, cx);
    screen.show(Some(&id));

    screen.cx.simulate_keystrokes("up");
    assert_eq!(screen.text(), "newer");
    screen.cx.simulate_keystrokes("up");
    assert_eq!(screen.text(), "older");
    screen.cx.simulate_keystrokes("down down");
    assert_eq!(screen.text(), "");

    screen.cx.simulate_input("mine");
    screen.cx.simulate_keystrokes("up");
    assert_eq!(screen.text(), "mine");
}

#[gpui_kit::test]
fn on_home_the_model_and_effort_are_for_new_sessions(cx: &mut TestAppContext) {
    let home = tempdir().unwrap();
    let screen = open(&home, cx);
    screen.app.update(screen.cx, |app, cx| {
        app.toggle_overlay(Overlay::Effort, cx);
        app.use_effort(Some(Effort::High), cx);
        assert_eq!(app.settings.model, "claude-opus-5-5-high");
        assert_eq!(app.overlay, Some(Overlay::Effort), "the slider can still be moved");
        app.use_effort(None, cx);
        assert_eq!(app.model(), "claude-opus-5-5");
    });
}

#[test]
fn a_narrow_bar_leaves_out_whole_parts() {
    let fit = |width| Fit::of(width, 14.0);
    assert_eq!(fit(680.0), Fit { effort_text: true, meter_text: true });
    assert_eq!(fit(430.0), Fit { effort_text: false, meter_text: true });
    assert_eq!(fit(350.0), Fit { effort_text: false, meter_text: false });
    assert!(!Fit::of(500.0, 18.0).effort_text, "large text needs more room");
}
