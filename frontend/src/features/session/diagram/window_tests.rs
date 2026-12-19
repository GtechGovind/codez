//! Diagrams and pictures of a reply in a real window without a screen, with only these plugins.

use std::path::PathBuf;

use gpui_kit::{
    Context, Entity, Modifiers, TestAppContext, VisualTestContext, Window,
    component::text::{MarkdownExtensions, TextView, TextViewState},
    div,
    prelude::*,
    px,
};

use super::Diagrams;
use crate::{features::session::pictures::InlinePictures, preferences::Preferences, theme};

/// A picture of one pixel.
const PIXEL: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

struct Reply {
    text: Entity<TextViewState>,
    is_finished: bool,
}

impl Render for Reply {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let diagrams = Diagrams::new(cx).with_pictures_in(PathBuf::new()).finished(self.is_finished);
        let extensions =
            MarkdownExtensions::default().plugin(diagrams).plugin(InlinePictures::new(PathBuf::new()));
        let text = TextView::new(&self.text).selectable(true).markdown_extensions(extensions);
        div().w(px(640.0)).child(text)
    }
}

fn show<'a>(markdown: &str, is_finished: bool, cx: &'a mut TestAppContext) -> &'a mut VisualTestContext {
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::apply(&Preferences::default(), cx);
    });
    let markdown = markdown.to_owned();
    let (_, cx) = cx.add_window_view(move |_, cx| {
        let text = cx.new(|cx| TextViewState::markdown(&markdown, cx));
        Reply { text, is_finished }
    });
    cx.run_until_parked();
    // Once more, for what the background thread drew.
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx
}

const UNCLOSED: &str = "Here:\n\n```mermaid\nflowchart LR\n  A --> B\n  B -> C\n";

#[gpui_kit::test]
fn a_block_without_its_fence_waits_while_the_reply_is_written(cx: &mut TestAppContext) {
    let cx = show(UNCLOSED, false, cx);
    assert!(cx.debug_bounds("diagram-show-code").is_none(), "no mistake while it is written");
}

#[gpui_kit::test]
fn a_finished_reply_draws_a_block_without_its_fence_whole(cx: &mut TestAppContext) {
    let cx = show(UNCLOSED, true, cx);
    assert!(cx.debug_bounds("diagram-show-code").is_some(), "the card of the mistake");
}

#[gpui_kit::test]
fn a_picture_in_a_line_opens_large(cx: &mut TestAppContext) {
    let cx = show(&format!("A dot ![dot]({PIXEL}) in a line."), true, cx);
    let picture = cx.debug_bounds("reply-picture").expect("the picture is ours");
    cx.simulate_click(picture.center(), Modifiers::none());
    cx.run_until_parked();
    assert!(cx.debug_bounds("diagram-picture-window").is_some(), "the large view");
}

#[gpui_kit::test]
fn a_picture_alone_opens_large(cx: &mut TestAppContext) {
    let cx = show(&format!("Look:\n\n![dot]({PIXEL})\n"), true, cx);
    let picture = cx.debug_bounds("reply-picture").expect("the picture is ours");
    cx.simulate_click(picture.center(), Modifiers::none());
    cx.run_until_parked();
    assert!(cx.debug_bounds("diagram-picture-window").is_some(), "the large view");
}
