//! Code blocks, patches and file links in a reply, in a real window without a screen.

use std::{fs, path::PathBuf};

use gpui_kit::{
    Context, Entity, Modifiers, Pixels, TestAppContext, VisualTestContext, Window,
    component::text::{MarkdownExtensions, TextView, TextViewState},
    div,
    prelude::*,
    px,
};

use super::CodeBlocks;
use crate::{
    features::session::{
        find::{in_code, state::ranges_of},
        links::FilePaths,
    },
    preferences::Preferences,
    theme,
};

struct Reply {
    text: Entity<TextViewState>,
    folder: PathBuf,
}

impl Render for Reply {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let extensions = MarkdownExtensions::default()
            .plugin(FilePaths::new(self.folder.clone()))
            .plugin(CodeBlocks::new(self.folder.clone()));
        let text = TextView::new(&self.text).selectable(true).markdown_extensions(extensions);
        let message = div().w(px(640.0)).debug_selector(|| "message".into()).child(text);
        div().flex().flex_col().items_start().child(message)
    }
}

fn show<'a>(markdown: &str, folder: PathBuf, cx: &'a mut TestAppContext) -> &'a mut VisualTestContext {
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::apply(&Preferences::default(), cx);
    });
    let markdown = markdown.to_owned();
    let (_, cx) = cx.add_window_view(move |_, cx| {
        let text = cx.new(|cx| TextViewState::markdown(&markdown, cx));
        Reply { text, folder }
    });
    cx.run_until_parked();
    cx
}

fn height(cx: &mut VisualTestContext) -> Pixels {
    cx.run_until_parked();
    cx.debug_bounds("message").expect("the message is drawn").size.height
}

fn click(name: &'static str, cx: &mut VisualTestContext) {
    let bounds = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is drawn"));
    cx.simulate_click(bounds.center(), Modifiers::none());
    cx.run_until_parked();
}

#[gpui_kit::test]
fn a_long_block_is_folded_until_shown_whole(cx: &mut TestAppContext) {
    let code: Vec<String> = (1..=240).map(|line| format!("let a{line} = {line};")).collect();
    let reply = format!("```rust\n{}\n```", code.join("\n"));
    let cx = show(&reply, PathBuf::new(), cx);
    assert!(cx.debug_bounds("code-block").is_some());
    let folded = height(cx);
    click("code-show-all", cx);
    assert!(height(cx) > folded * 10.0, "{folded:?}");
}

#[gpui_kit::test]
fn a_shell_block_asks_before_it_runs(cx: &mut TestAppContext) {
    let cx = show("```bash\ncargo build --release\n./target/release/codez\n```", PathBuf::new(), cx);
    assert!(cx.debug_bounds("run-question").is_none());
    click("code-run", cx);
    assert!(cx.debug_bounds("run-question").is_some());
}

#[gpui_kit::test]
fn other_code_has_no_run_button(cx: &mut TestAppContext) {
    let cx = show("```rust\nfn main() {}\n```\n\n```bash\nstill being writ", PathBuf::new(), cx);
    assert!(cx.debug_bounds("code-block").is_some());
    assert!(cx.debug_bounds("code-run").is_none(), "not for rust, nor for a block that is not finished");
}

#[gpui_kit::test]
fn a_patch_folds_its_unchanged_lines(cx: &mut TestAppContext) {
    let same: String = (1..=12).map(|line| format!(" line {line}\n")).collect();
    let reply = format!("```diff\n--- a/app.rs\n+++ b/app.rs\n@@ -1,14 +1,14 @@\n-old\n+new\n{same}```");
    let cx = show(&reply, PathBuf::new(), cx);
    assert!(cx.debug_bounds("diff-block").is_some());
    let folded = height(cx);
    click("diff-fold", cx);
    assert!(height(cx) > folded, "the unchanged lines are shown");
    click("diff-mode", cx);
    assert!(cx.debug_bounds("diff-block").is_some(), "side by side");
}

#[gpui_kit::test]
fn only_paths_of_files_in_the_folder_are_links(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("app.rs"), "fn main() {}\n").unwrap();
    let cx = show("The bug is in `app.rs:1` and not in `gone.rs:3`.", folder.path().to_path_buf(), cx);
    let links = cx.debug_bounds("file-link");
    assert!(links.is_some());

    let mut other = TestAppContext::single();
    let cx = show("Only `gone.rs:3`.", folder.path().to_path_buf(), &mut other);
    assert!(cx.debug_bounds("file-link").is_none());
}

#[gpui_kit::test]
fn a_long_patch_shows_its_first_rows_until_shown_whole(cx: &mut TestAppContext) {
    let added: String = (1..=1000).map(|line| format!("+line {line}\n")).collect();
    let reply = format!("```diff\n--- /dev/null\n+++ b/big.rs\n@@ -0,0 +1,1000 @@\n{added}```");
    let cx = show(&reply, PathBuf::new(), cx);
    // Tall enough that the button below the first rows can be clicked.
    cx.simulate_resize(gpui_kit::size(px(800.0), px(6000.0)));
    let shown = height(cx);
    click("diff-show-all", cx);
    assert!(height(cx) > shown * 4.0, "{shown:?}");
}

#[gpui_kit::test]
fn a_match_in_folded_lines_opens_the_block(cx: &mut TestAppContext) {
    let code: Vec<String> = (1..=240).map(|line| format!("let a{line} = {line};")).collect();
    let reply = format!("```rust\n{}\n```", code.join("\n"));
    let cx = show(&reply, PathBuf::new(), cx);
    let folded = height(cx);
    let find = |query: &'static str, cx: &mut VisualTestContext| {
        let text = cx.new(|cx| TextViewState::markdown(&reply, cx));
        cx.run_until_parked();
        cx.update(|window, cx| {
            let text = text.read(cx).rendered_text();
            let range = ranges_of(query, text.as_str()).first().cloned().expect("it is there");
            in_code::set(query.into(), Some((text, range)), cx);
            in_code::reveal(cx);
            window.refresh();
        });
        cx.run_until_parked();
    };
    find("let a3 ", cx);
    assert_eq!(height(cx), folded, "the line shows already");
    find("let a200 ", cx);
    assert!(height(cx) > folded * 10.0);
    assert!(!cx.update(|_, cx| in_code::take_reveal(cx)), "the line asked to be scrolled to");
    cx.update(|window, cx| {
        in_code::clear(cx);
        window.refresh();
    });
    assert_eq!(height(cx), folded, "it folds again");
}
