//! The Files tab: the files that Codez wrote in this session, as they are now.

use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use gpui_kit::{
    ClickEvent, Context, Div, FontWeight, Pixels, SharedString, Stateful, Task, div, prelude::*, px,
};

use super::{
    OutputPane,
    state::{WrittenFile, lines_text, written_files},
    text::LongText,
};
use crate::{
    app::SessionState,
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
    /// What `all` was made from, so that it is not made again on every render.
    made_from: Option<Commands>,
    /// Of the session when `made_from` was checked. The same revision has the same commands.
    revision: Option<u64>,
    /// The path of the file the user clicked. `None` follows the one that changed last.
    picked: Option<PathBuf>,
    /// A file of the folder that a link in a reply showed, which Codez did not write.
    linked: Option<WrittenFile>,
    /// The line to scroll to, from 1, once the file is read.
    line: Option<usize>,
    /// The line that the link asked for, shown in the note.
    shown_line: Option<usize>,
    /// The path and the command of the file in the text area, or on its way there.
    read: Option<(PathBuf, usize)>,
    /// Why the text area does not show the file as it is now, for example because it was deleted.
    note: Option<&'static str>,
    /// It cannot be read, and Codez did not write its text.
    is_missing: bool,
    is_dark: bool,
    reading: Option<Task<()>>,
}

/// The session, how many commands it has, how many of them ended, and the length of their text. The files
/// change only when one of these does.
type Commands = (String, usize, usize, usize);

impl Files {
    /// Shows the file at this full path.
    pub(super) fn pick(&mut self, path: impl Into<PathBuf>) {
        self.picked = Some(path.into());
        (self.line, self.shown_line) = (None, None);
    }

    /// Shows a file of the folder at a line, also one that Codez did not write. `folder` is the one of the
    /// session, for the name.
    pub(super) fn pick_at(&mut self, path: PathBuf, line: Option<usize>, folder: Option<&Path>) {
        if !self.all.iter().any(|file| file.path == path) {
            let name = folder.and_then(|folder| path.strip_prefix(folder).ok()).unwrap_or(&path);
            let name = name.display().to_string();
            self.linked = Some(WrittenFile {
                name,
                path: path.clone(),
                is_new: false,
                command: usize::MAX,
                content: None,
            });
        }
        self.picked = Some(path);
        (self.line, self.shown_line) = (line, line);
    }

    fn shown(&self) -> Option<&WrittenFile> {
        let picked = self.all.iter().find(|file| Some(&file.path) == self.picked.as_ref());
        let linked = self.linked.as_ref().filter(|file| Some(&file.path) == self.picked.as_ref());
        picked.or(linked).or(self.all.last())
    }

    /// Whether the file was not written by Codez, but shown from a link.
    fn is_linked(file: &WrittenFile) -> bool {
        file.command == usize::MAX
    }
}

/// The file as it is now, or what Codez wrote with a note why.
fn content_of(file: &WrittenFile) -> Option<(String, Option<&'static str>)> {
    let about = fs::metadata(&file.path).ok().filter(|about| about.is_file());
    let note = match about.map(|about| about.len()) {
        None => "Deleted or moved. This is what Codez wrote.",
        Some(bytes) if bytes > LARGEST => "Too large to show here, use Open. This is what Codez wrote.",
        Some(_) => match fs::read_to_string(&file.path) {
            Ok(text) => return Some((text, None)),
            Err(_) => "Not text. This is what Codez wrote.",
        },
    };
    file.content.clone().map(|content| (content, Some(note)))
}

fn commands_of(session: &SessionState) -> Commands {
    let ended = session.commands().filter(|command| command.result.is_some()).count();
    let bytes = session.commands().map(|command| command.text.len()).sum();
    (session.info.id.clone(), session.commands().count(), ended, bytes)
}

impl OutputPane {
    /// Reads the shown file again after each command that changed it.
    pub(super) fn update_files(&mut self, rem: Pixels, cx: &mut Context<Self>) {
        if self.tab != super::Tab::Files {
            return;
        }
        let session = self.app.read(cx).session();
        let revision = session.map(SessionState::revision);
        if revision.is_none() || revision != self.files.revision {
            self.files.revision = revision;
            let made_from = session.map(commands_of);
            if made_from != self.files.made_from {
                self.files.all = session.map(written_files).unwrap_or_default();
                self.files.made_from = made_from;
            }
        }
        let is_dark = cx.global::<Theme>().is_dark;
        // Compared without a copy, because a file that Codez wrote carries its whole text.
        let shown = self.files.shown();
        let is_read = match (shown, &self.files.read) {
            (Some(file), Some((path, command))) => file.path == *path && file.command == *command,
            (None, None) => true,
            _ => false,
        };
        if is_read && is_dark == self.files.is_dark {
            if self.files.reading.is_none()
                && let Some(line) = self.files.line.take()
            {
                self.files.text.scroll_to_line(line, rem);
            }
            return;
        }
        let shown = shown.cloned();
        let read = shown.as_ref().map(|file| (file.path.clone(), file.command));
        (self.files.read, self.files.is_dark) = (read, is_dark);
        let Some(file) = shown else { return };
        let colors = colors(cx).clone();
        self.files.reading = Some(cx.spawn(async move |pane, cx| {
            cx.background_executor().timer(PAUSE).await;
            let read = cx.background_executor().spawn(async move {
                let (text, note) = content_of(&file)?;
                let ending = file.path.extension().and_then(|ending| ending.to_str()).unwrap_or_default();
                // A tab has no width in a list of lines.
                let shown = text.replace('\t', "    ");
                let marks = code::highlights(ending, &shown, &colors, is_dark);
                Some((text, shown, marks, note))
            });
            let read = read.await;
            let _ = pane.update(cx, |pane, cx| {
                pane.files.is_missing = read.is_none();
                let (text, shown, marks, note) = read.unwrap_or_default();
                pane.files.note = note;
                pane.files.text.show(text, &shown, &marks);
                pane.files.reading = None;
                if let Some(line) = pane.files.line.take() {
                    pane.files.text.scroll_to_line(line, rem);
                }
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
        let kind = match (Files::is_linked(file), self.files.shown_line) {
            (true, Some(line)) => format!("Line {line}"),
            (true, None) => "From the chat".to_owned(),
            (false, Some(line)) if self.files.picked.as_ref() == Some(&file.path) => format!("Line {line}"),
            (false, _) if file.is_new => "Written in full".to_owned(),
            (false, _) => "Changed file".to_owned(),
        };
        let text = &self.files.text;
        let note = match (self.files.is_missing, self.files.note) {
            (true, _) => kind.clone(),
            (false, None) => format!("{kind} · {}", lines_text(text.line_count)),
            (false, Some(note)) => format!("{kind} · {note}"),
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
                    .when(self.files.shown_line.is_some(), |note| note.debug_selector(|| "file-line".into()))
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
                let (name, path) = (file.name.clone(), file.path.clone());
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
                    .child(div().flex_1().min_w_0().truncate().text_ellipsis_start().text_code().child(name))
                    .child(
                        div().flex_none().text_caption().text_color(colors.secondary).child(if file.is_new {
                            "New"
                        } else {
                            "Changed"
                        }),
                    )
                    .on_click(cx.listener(move |pane, _: &ClickEvent, _, cx| {
                        pane.files.pick(path.clone());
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

/// Whether "Open" should show the file in its folder instead of opening it. Only documents, pictures and
/// source files that no system runs open in their app: anything else could be a script, a program, an
/// installer or a link that runs what the AI wrote.
pub(crate) fn opens_as_program(path: &Path) -> bool {
    #[rustfmt::skip]
    const DOCUMENTS: &[&str] = &[
        // Text and data.
        "txt", "md", "markdown", "rst", "log", "csv", "tsv", "json", "jsonl", "toml", "yaml", "yml", "xml",
        "ini", "cfg", "conf", "lock", "diff", "patch",
        // Pages and styles, which open in a browser.
        "html", "htm", "css", "scss",
        // Source files that are not run when they are opened.
        "rs", "c", "h", "cc", "cpp", "hpp", "go", "java", "kt", "swift", "ts", "tsx", "jsx", "cs", "sql",
        "dart", "zig", "hs", "ml", "scala", "vue", "svelte",
        // Pictures, sound and video.
        "png", "jpg", "jpeg", "gif", "webp", "bmp", "tif", "tiff", "heic", "ico", "svg", "mp3", "wav",
        "flac", "ogg", "m4a", "mp4", "mov", "webm", "mkv",
        // Office documents without macros.
        "pdf", "rtf", "docx", "xlsx", "pptx", "odt", "ods", "odp", "epub",
    ];
    let is_program = |path: &Path| {
        let extension = path.extension().map(|extension| extension.to_string_lossy().to_lowercase());
        // No extension: on Linux and macOS this is often a program.
        !extension.is_some_and(|extension| DOCUMENTS.contains(&extension.as_str())) || path.is_dir()
    };
    // A link named `notes.md` can lead to a program.
    is_program(path) || fs::canonicalize(path).is_ok_and(|target| is_program(&target))
}

#[cfg(test)]
mod tests {
    #[test]
    fn programs_are_shown_and_not_run() {
        let programs = ["run.command", "a.BAT", "setup.exe", "x.sh", "tool", "Codez.app", "a.py", "b.xlsm"];
        for file in
            programs.into_iter().chain(["x.desktop", "tool.AppImage", "a.appref-ms", "s.fish", "a.js"])
        {
            assert!(super::opens_as_program(std::path::Path::new(file)), "{file}");
        }
        for file in ["plan.png", "notes.md", "index.html", "report.pdf", "main.RS", "fix.patch"] {
            assert!(!super::opens_as_program(std::path::Path::new(file)), "{file}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_a_program_is_a_program() {
        let folder = tempfile::tempdir().unwrap();
        let program = folder.path().join("setup.command");
        std::fs::write(&program, "").unwrap();
        let link = folder.path().join("notes.md");
        std::os::unix::fs::symlink(&program, &link).unwrap();
        assert!(super::opens_as_program(&link));
    }
}
