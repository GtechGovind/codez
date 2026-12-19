//! Replies with callouts, task lists, foldable sections and tables, in a real window without a screen.

use std::path::PathBuf;

use gpui_kit::{
    Context, Entity, Modifiers, Pixels, TestAppContext, VisualTestContext, Window,
    component::text::TextViewState, div, prelude::*, px,
};

use super::{markdown, reply, user_bubble};
use crate::{features::session::state::Entry, preferences::Preferences, theme};

struct Reply {
    text: Entity<TextViewState>,
    is_yours: bool,
}

impl Render for Reply {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let message = match self.is_yours {
            true => user_bubble(&self.text, cx),
            false => reply(&self.text, PathBuf::new(), true, cx),
        };
        div()
            .flex()
            .flex_col()
            .items_start()
            .child(div().w(px(640.0)).debug_selector(|| "message".into()).child(message))
    }
}

fn show<'a>(markdown: &str, is_yours: bool, cx: &'a mut TestAppContext) -> &'a mut VisualTestContext {
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::apply(&Preferences::default(), cx);
    });
    let markdown = markdown.to_owned();
    let (_, cx) = cx.add_window_view(move |_, cx| {
        let text = cx.new(|cx| TextViewState::markdown(&markdown, cx));
        Reply { text, is_yours }
    });
    cx.run_until_parked();
    cx
}

fn height(cx: &mut VisualTestContext) -> Pixels {
    cx.run_until_parked();
    cx.debug_bounds("message").expect("the message is drawn").size.height
}

#[gpui_kit::test]
fn callouts_and_tasks_have_their_cards(cx: &mut TestAppContext) {
    let reply = "> [!NOTE]\n> The index is still being built.\n\n> [!WARNING]\n> This deletes the transcripts.\n\n\
                 - [x] fix scroll\n- [ ] diagrams\n- [ ] math\n\n| Model | Input |\n|---|---|\n| opus | $15 |\n";
    let cx = show(reply, false, cx);
    cx.run_until_parked();
    assert!(cx.debug_bounds("callout-note").is_some());
    assert!(cx.debug_bounds("callout-warning").is_some());
    assert!(cx.debug_bounds("task-progress").is_some());
    assert!(cx.debug_bounds("table-actions").is_some());
}

#[gpui_kit::test]
fn a_section_opens_with_a_click(cx: &mut TestAppContext) {
    let reply = "Before.\n\n<details>\n<summary>Full build log</summary>\n\n```\nok\n```\n\nAll of it.\n\n</details>\n\nAfter.";
    let cx = show(reply, false, cx);
    let closed = height(cx);
    assert!(cx.debug_bounds("details-body").is_none(), "closed at first");
    let summary = cx.debug_bounds("details-summary").expect("the summary is drawn");
    cx.simulate_click(summary.center(), Modifiers::none());
    assert!(height(cx) > closed);
    assert!(cx.debug_bounds("details-body").is_some());
}

#[gpui_kit::test]
fn a_closed_section_takes_the_room_of_one_line(cx: &mut TestAppContext) {
    let reply = "Before.\n\n<details>\n<summary>Full build log</summary>\n\n```\nok\n```\n\nAll of it.\n\n</details>\n\nAfter.";
    let with_section = height(show(reply, false, cx));
    let mut other = TestAppContext::single();
    let plain = height(show("Before.\n\nFull build log\n\nAfter.", false, &mut other));
    assert!((with_section - plain).abs() < px(8.0), "{with_section:?} against {plain:?}");
}

#[gpui_kit::test]
fn a_section_at_the_end_takes_the_room_of_one_line(cx: &mut TestAppContext) {
    let reply = "Before.\n\n<details>\n<summary>Full build log</summary>\n\nAll of it.\n\n</details>\n";
    let with_section = height(show(reply, false, cx));
    let mut other = TestAppContext::single();
    let plain = height(show("Before.\n\nFull build log", false, &mut other));
    assert!((with_section - plain).abs() < px(8.0), "{with_section:?} against {plain:?}");
}

#[gpui_kit::test]
fn your_plain_text_keeps_its_lines(cx: &mut TestAppContext) {
    let text = markdown(&Entry::User("one\ntwo\nthree".into())).unwrap();
    let lines = height(show(&text, true, cx));
    let mut other = TestAppContext::single();
    let line = height(show("one", true, &mut other));
    assert!(lines > line + px(40.0), "three lines: {lines:?}, one: {line:?}");
}
