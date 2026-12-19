//! The Files tab: the files that Codez wrote in this session, as they are now.

use std::{fs, path::Path, time::Duration};

use gpui_kit::{ClickEvent, Context, Div, FontWeight, SharedString, Stateful, Task, div, prelude::*, px};

use super::{
    OutputPane,
    state::{WrittenFile, lines_text, written_files},
    text::LongText,
};
use crate::{
    theme::{TextStyles, Theme, code, colors, radius},
    ui::{self, Button, ButtonStyle, IconName, round_button},
};

/// A larger file opens only in its own app.
const LARGEST: u64 = 1_000_000;
/// The others are in a list below the file, of at most this height.
const LIST_HEIGHT: f32 = 150.0;
/// A task can write many files quickly, and each one would be read.
const PAUSE: Duration = Duration::from_millis(80);

#[derive(Default)]
pub(super) struct Files {
    text: LongText,
    all: Vec<WrittenFile>,
    /// The name of the file the user clicked. `None` follows the one that changed last.
    picked: Option<String>,
    /// What is in the text area, or on its way there.
    read: Option<WrittenFile>,
    /// It cannot be read, for example because it was deleted.
    is_missing: bool,
    is_dark: bool,
    reading: Option<Task<()>>,
}

impl Files {
    pub(super) fn pick(&mut self, name: String) {
        self.picked = Some(name);
    }

    fn shown(&self) -> Option<&WrittenFile> {
        let picked = self.all.iter().find(|file| Some(&file.name) == self.picked.as_ref());
        picked.or(self.all.last())
    }
}

/// The file as it is now, or what Codez wrote if it is gone.
fn content_of(file: &WrittenFile) -> Option<String> {
    let is_small =
        |path: &Path| fs::metadata(path).is_ok_and(|about| about.is_file() && about.len() <= LARGEST);
    let now = is_small(&file.path).then(|| fs::read_to_string(&file.path).ok()).flatten();
    now.or_else(|| file.content.clone())
}

impl OutputPane {
    /// Reads the shown file again after each command that changed it.
    pub(super) fn update_files(&mut self, cx: &mut Context<Self>) {
        if self.tab != super::Tab::Files {
            return;
        }
        self.files.all = self.app.read(cx).session().map(written_files).unwrap_or_default();
        let is_dark = cx.global::<Theme>().is_dark;
        let shown = self.files.shown().cloned();
        if shown == self.files.read && is_dark == self.files.is_dark {
            return;
        }
        (self.files.read, self.files.is_dark) = (shown.clone(), is_dark);
        let Some(file) = shown else { return };
        let colors = colors(cx).clone();
        self.files.reading = Some(cx.spawn(async move |pane, cx| {
            cx.background_executor().timer(PAUSE).await;
            let read = cx.background_executor().spawn(async move {
                let text = content_of(&file)?;
                let ending = file.path.extension().and_then(|ending| ending.to_str()).unwrap_or_default();
                // A tab has no width in a list of lines.
                let shown = text.replace('\t', "    ");
                let marks = code::highlights(ending, &shown, &colors, is_dark);
                Some((text, shown, marks))
            });
            let read = read.await;
            let _ = pane.update(cx, |pane, cx| {
                pane.files.is_missing = read.is_none();
                let (text, shown, marks) = read.unwrap_or_default();
                pane.files.text.show(text, &shown, &marks);
                cx.notify();
            });
        }));
    }

    pub(super) fn files(&self, cx: &Context<Self>) -> Div {
        let page = div().flex().flex_col().flex_1().min_h_0().pt(px(8.0));
        let secondary = colors(cx).secondary;
        let Some(file) = self.files.shown() else {
            let note = div().px(px(16.0)).py(px(8.0)).text_caption().text_color(secondary);
            return page.child(note.child("The files that Codez writes in this session show here."));
        };
        let code = div()
            .flex_1()
            .min_h_0()
            .mt(px(3.0))
            .mx(px(14.0))
            .mb(px(14.0))
            .py(px(2.0))
            .pl(px(4.0))
            .pr(px(4.0))
            .rounded(px(10.0))
            .bg(colors(cx).group)
            .map(|code| match self.files.is_missing {
                true => code.p(px(14.0)).text_ui().text_color(secondary).child("This file cannot be shown."),
                false => code.child(self.files.text.element()),
            });
        page.child(self.file_name(file, cx))
            .child(self.file_tools(file, cx))
            .child(code)
            .children(self.other_files(file, cx))
    }

    fn file_name(&self, file: &WrittenFile, cx: &Context<Self>) -> Div {
        let full_path = SharedString::from(file.path.display().to_string());
        let (copied, opened) = (full_path.to_string(), file.path.clone());
        let name = div()
            .id("file-name")
            .flex_1()
            .min_w_0()
            .truncate()
            .text_ellipsis_start()
            .text_code()
            .font_weight(FontWeight::MEDIUM)
            .child(file.name.clone())
            .tooltip(ui::tooltip(full_path));
        let copy = small_button("copy-path", IconName::Copy, "Copy the path", cx)
            .on_click(cx.listener(move |pane, _: &ClickEvent, _, cx| pane.copy(copied.clone(), cx)));
        let open =
            Button::new("open-file", "Open", ButtonStyle::Secondary).small().on_click(move |_, _, cx| {
                // Opening a script or a program would run what the AI wrote: show it in its folder instead.
                if opens_as_program(&opened) { cx.reveal_path(&opened) } else { cx.open_with_system(&opened) }
            });
        div().flex().flex_none().items_center().gap(px(8.0)).px(px(14.0)).child(name).child(copy).child(open)
    }

    fn file_tools(&self, file: &WrittenFile, cx: &Context<Self>) -> Div {
        let kind = if file.is_new { "Written in full" } else { "Changed file" };
        let text = &self.files.text;
        let note = match self.files.is_missing {
            true => kind.to_owned(),
            false => format!("{kind} · {}", lines_text(text.line_count)),
        };
        let wrap_label = if text.wraps { "Do not wrap long lines" } else { "Wrap long lines" };
        let wrap = small_button("wrap-file", IconName::Wrap, wrap_label, cx).on_click(cx.listener(
            |pane, _: &ClickEvent, _, cx| {
                pane.files.text.toggle_wrap();
                cx.notify();
            },
        ));
        let copy = small_button("copy-file", IconName::Copy, "Copy the file", cx)
            .on_click(cx.listener(|pane, _: &ClickEvent, _, cx| pane.copy(pane.files.text.text.clone(), cx)));
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.0))
            .pt(px(3.0))
            .px(px(14.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_caption()
                    .text_color(colors(cx).secondary)
                    .child(note),
            )
            .child(wrap)
            .child(copy)
    }

    /// A click shows the file.
    fn other_files(&self, shown: &WrittenFile, cx: &Context<Self>) -> Option<Stateful<Div>> {
        let colors = colors(cx);
        let (hovered, pressed) = (colors.fill, colors.line);
        let others = self.files.all.iter().rev().filter(|file| file.path != shown.path);
        let rows: Vec<_> = others
            .enumerate()
            .map(|(index, file)| {
                let name = file.name.clone();
                div()
                    .id(("file", index))
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(12.0))
                    .h(px(28.0))
                    .px(px(8.0))
                    .rounded(radius::ROW)
                    .cursor_pointer()
                    .hover(move |row| row.bg(hovered))
                    .active(move |row| row.bg(pressed))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_ellipsis_start()
                            .text_code()
                            .child(name.clone()),
                    )
                    .child(
                        div().flex_none().text_caption().text_color(colors.secondary).child(if file.is_new {
                            "New"
                        } else {
                            "Changed"
                        }),
                    )
                    .on_click(cx.listener(move |pane, _: &ClickEvent, _, cx| {
                        pane.files.pick(name.clone());
                        cx.notify();
                    }))
            })
            .collect();
        let list = div()
            .id("other-files")
            .flex()
            .flex_col()
            .flex_none()
            .max_h(px(LIST_HEIGHT))
            .overflow_y_scroll()
            .px(px(8.0))
            .py(px(6.0))
            .border_t_1()
            .border_color(colors.hairline);
        (!rows.is_empty()).then(|| list.children(rows))
    }
}

fn small_button(
    id: &'static str,
    name: IconName,
    label: &'static str,
    cx: &Context<OutputPane>,
) -> Stateful<Div> {
    round_button(id, name, cx).size(px(28.0)).tooltip(ui::tooltip(label))
}

/// Files that the system runs when they are opened, or that are programs or installers.
pub(crate) fn opens_as_program(path: &std::path::Path) -> bool {
    const PROGRAMS: &[&str] = &[
        "app",
        "command",
        "tool",
        "terminal",
        "workflow",
        "pkg",
        "mpkg",
        "dmg",
        "scpt",
        "applescript",
        "jar",
        "exe",
        "com",
        "bat",
        "cmd",
        "ps1",
        "vbs",
        "vbe",
        "js",
        "jse",
        "wsf",
        "wsh",
        "msi",
        "msc",
        "scr",
        "lnk",
        "url",
        "hta",
        "cpl",
        "reg",
        "pif",
        "sh",
        "bash",
        "zsh",
        "desktop",
        "appimage",
        "run",
        "bin",
        "deb",
        "rpm",
    ];
    let extension = path.extension().map(|extension| extension.to_string_lossy().to_lowercase());
    // No extension: on Linux and macOS this is often a program.
    extension.is_none_or(|extension| PROGRAMS.contains(&extension.as_str())) || path.is_dir()
}

#[cfg(test)]
mod tests {
    #[test]
    fn programs_are_shown_and_not_run() {
        for file in ["run.command", "a.BAT", "setup.exe", "x.sh", "tool", "Codez.app"] {
            assert!(super::opens_as_program(std::path::Path::new(file)), "{file}");
        }
        for file in ["plan.png", "notes.md", "index.html", "report.pdf"] {
            assert!(!super::opens_as_program(std::path::Path::new(file)), "{file}");
        }
    }
}
