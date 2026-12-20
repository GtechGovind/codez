//! The Files tab: the files that Codez wrote in this session, each with its + and − lines, and below them the
//! change of the selected one.

#[path = "files_diff.rs"]
mod diff;

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

use diff::{Counts, DiffRows, DiffText, line_diff};
use gpui_kit::{
    ClickEvent, Context, Div, FontWeight, Pixels, SharedString, Stateful, Task, div, prelude::*, px,
};

use super::{
    OutputPane,
    state::{WrittenFile, paths_of, written_files},
    text::LongText,
};
use crate::{
    app::SessionState,
    features::session::{hints::written, plain_words::ADDED},
    theme::{Colors, TextStyles, Theme, code, colors, radius, tokens::scaled},
    ui,
};

/// A larger file opens only in its own app.
const LARGEST: u64 = 1_000_000;
/// The list of files on top is at most this high, and scrolls.
const LIST_HEIGHT: f32 = 186.0;
/// A task can write many files quickly, and each one would be read.
const PAUSE: Duration = Duration::from_millis(80);

#[derive(Default)]
pub(super) struct Files {
    /// A file without a known change, such as one that a link in a reply showed, with the colours of its code.
    text: LongText,
    /// The change of the shown file, when the text that it replaced is known.
    diff: Option<DiffText>,
    all: Vec<WrittenFile>,
    /// The + and − lines of each file, at the command that changed it last. `None`: not known.
    counts: HashMap<PathBuf, (usize, Option<Counts>)>,
    counting: Option<Task<()>>,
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
    /// The path and the command of the file in the text area, or on its way there, and whether that command
    /// had ended: a file is read again once the command that writes it ends.
    read: Option<(PathBuf, usize, bool)>,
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

/// A file to read, with what the session knows of the text that it had before.
struct Source {
    file: WrittenFile,
    /// What the last command added at its end, with `>>`.
    appended: Option<String>,
}

/// The file as it is now, a note why it is not, and the text that it had before, if that is known.
struct Read {
    text: String,
    note: Option<&'static str>,
    old: Option<String>,
}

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

    /// How many files Codez wrote in the session: the number in the header of the tab.
    pub(super) fn count(&self) -> usize {
        self.all.len()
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

    fn counts_of(&self, file: &WrittenFile) -> Option<Counts> {
        self.counts
            .get(&file.path)
            .filter(|(command, _)| *command == file.command)
            .and_then(|(_, counts)| *counts)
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

/// The text of a file before the session changed it: the last commit for a file in git, also if Codez wrote
/// all of it again, none for a new file, or the text without what `>>` added at its end.
fn old_text(source: &Source, now: &str) -> Option<String> {
    if Files::is_linked(&source.file) {
        return None;
    }
    committed(&source.file.path).or_else(|| {
        if source.file.is_new {
            return Some(String::new());
        }
        let appended = source.appended.as_deref()?;
        now.strip_suffix(appended).map(str::to_owned)
    })
}

/// The text of a file in the last commit of its git repository, with the line ends of a checkout.
fn committed(path: &Path) -> Option<String> {
    let (folder, name) = (path.parent()?, path.file_name()?.to_str()?);
    let mut git = Command::new("git");
    git.arg("-C").arg(folder).args(["cat-file", "--filters", &format!("HEAD:./{name}")]);
    git.stdin(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // No console window flashes.
        git.creation_flags(0x0800_0000);
    }
    let output = git.output().ok().filter(|output| output.status.success())?;
    String::from_utf8(output.stdout).ok()
}

fn read(source: &Source) -> Option<Read> {
    let (text, note) = content_of(&source.file)?;
    let old = old_text(source, &text);
    Some(Read { text, note, old })
}

/// What the last command of a file added at its end, if it only added.
fn appended_of(session: &SessionState, file: &WrittenFile) -> Option<String> {
    let command = session.commands().nth(file.command)?;
    let start = &session.info.folder;
    let written = written(command);
    let words = written.iter().rfind(|words| paths_of(start, words).contains(&file.path))?;
    (words.verb == ADDED).then(|| file.content.clone()).flatten()
}

/// Whether the command that wrote a file ended, so that the file is as it left it. A file from a link has
/// no command.
fn has_ended(session: Option<&SessionState>, file: &WrittenFile) -> bool {
    let command = session.and_then(|session| session.commands().nth(file.command));
    command.is_none_or(|command| command.result.is_some())
}

fn commands_of(session: &SessionState) -> Commands {
    let ended = session.commands().filter(|command| command.result.is_some()).count();
    let bytes = session.commands().map(|command| command.text.len()).sum();
    (session.info.id.clone(), session.commands().count(), ended, bytes)
}

/// The file name, and its folder with a `/` at the end.
fn name_and_folder(name: &str) -> (&str, &str) {
    match name.rfind(['/', '\\']) {
        Some(end) => (&name[end + 1..], &name[..=end]),
        None => (name, ""),
    }
}

impl OutputPane {
    /// Keeps the list of files, and reads the shown file again after each command that changed it.
    pub(super) fn update_files(&mut self, rem: Pixels, cx: &mut Context<Self>) {
        let session = self.app.read(cx).session();
        let revision = session.map(SessionState::revision);
        if revision.is_none() || revision != self.files.revision {
            self.files.revision = revision;
            let made_from = session.map(commands_of);
            let id_of =
                |made_from: &Option<Commands>| made_from.as_ref().map(|made_from| made_from.0.clone());
            if id_of(&made_from) != id_of(&self.files.made_from) {
                // What another session showed and counted is not of this one.
                let files = &mut self.files;
                (files.picked, files.linked, files.line, files.shown_line) = (None, None, None, None);
                (files.counts, files.counting) = (HashMap::new(), None);
            }
            if made_from != self.files.made_from {
                self.files.all = session.map(written_files).unwrap_or_default();
                self.files.made_from = made_from;
            }
        }
        // The list is kept for the number in the header, but only the tab reads the files.
        if self.tab != super::Tab::Files {
            return;
        }
        self.count_files(cx);
        let is_dark = cx.global::<Theme>().is_dark;
        // Compared without a copy, because a file that Codez wrote carries its whole text.
        let shown = self.files.shown();
        let ended = shown.is_some_and(|file| has_ended(self.app.read(cx).session(), file));
        let is_read = match (shown, &self.files.read) {
            (Some(file), Some((path, command, was_ended))) => {
                file.path == *path && file.command == *command && ended == *was_ended
            }
            (None, None) => true,
            _ => false,
        };
        if is_read && is_dark == self.files.is_dark {
            if self.files.reading.is_none() {
                self.scroll_file(rem);
            }
            return;
        }
        let shown = shown.cloned();
        let read_now = shown.as_ref().map(|file| (file.path.clone(), file.command, ended));
        (self.files.read, self.files.is_dark) = (read_now, is_dark);
        let Some(file) = shown else { return };
        let appended = self.app.read(cx).session().and_then(|session| appended_of(session, &file));
        let source = Source { file, appended };
        let colors = colors(cx).clone();
        self.files.reading = Some(cx.spawn(async move |pane, cx| {
            cx.background_executor().timer(PAUSE).await;
            let read = cx.background_executor().spawn(async move {
                let Read { text, note, old } = read(&source)?;
                // A tab has no width in a list of lines.
                let shown = text.replace('\t', "    ");
                let diff = old.map(|old| DiffRows::of(&line_diff(&old.replace('\t', "    "), &shown)));
                let marks = match diff {
                    Some(_) => Vec::new(),
                    None => {
                        let path = &source.file.path;
                        let ending = path.extension().and_then(|ending| ending.to_str()).unwrap_or_default();
                        code::highlights(ending, &shown, &colors, is_dark)
                    }
                };
                Some((source.file, text, shown, marks, note, diff))
            });
            let read = read.await;
            let _ = pane.update(cx, |pane, cx| {
                pane.files.is_missing = read.is_none();
                let (text, shown, marks, note, diff) = match read {
                    Some((file, text, shown, marks, note, diff)) => {
                        if let Some(diff) = &diff {
                            pane.files.counts.insert(file.path, (file.command, Some(diff.counts)));
                        }
                        (text, shown, marks, note, diff)
                    }
                    None => Default::default(),
                };
                pane.files.note = note;
                pane.files.text.show(text, &shown, &marks);
                pane.files.diff = diff.map(DiffText::new);
                pane.files.reading = None;
                // A change opens at its first changed line, unless a link asked for a line.
                if pane.files.line.is_none()
                    && let Some(diff) = &mut pane.files.diff
                {
                    diff.scroll_to(None, rem);
                }
                pane.scroll_file(rem);
                cx.notify();
            });
        }));
    }

    /// Scrolls to the line that a link asked for, once.
    fn scroll_file(&mut self, rem: Pixels) {
        let Some(line) = self.files.line.take() else { return };
        match &mut self.files.diff {
            Some(diff) => diff.scroll_to(Some(line), rem),
            None => self.files.text.scroll_to_line(line, rem),
        }
    }

    /// Counts the + and − lines of the files whose last change is not counted yet.
    fn count_files(&mut self, cx: &mut Context<Self>) {
        if self.files.counting.is_some() {
            return;
        }
        let session = self.app.read(cx).session();
        // A file is counted once the command that writes it ended, and not again.
        let uncounted = self.files.all.iter().filter(|file| {
            has_ended(session, file)
                && self.files.counts.get(&file.path).is_none_or(|(command, _)| *command != file.command)
        });
        let sources: Vec<_> = uncounted
            .map(|file| Source {
                appended: session.and_then(|session| appended_of(session, file)),
                file: file.clone(),
            })
            .collect();
        if sources.is_empty() {
            return;
        }
        self.files.counting = Some(cx.spawn(async move |pane, cx| {
            cx.background_executor().timer(PAUSE).await;
            let counted = cx.background_executor().spawn(async move {
                let count = |source: Source| {
                    let counts = read(&source).and_then(|Read { text, old, .. }| {
                        old.map(|old| diff::counts(&line_diff(&old, &text)))
                    });
                    (source.file.path, (source.file.command, counts))
                };
                sources.into_iter().map(count).collect::<Vec<_>>()
            });
            let counted = counted.await;
            let _ = pane.update(cx, |pane, cx| {
                pane.files.counts.extend(counted);
                pane.files.counting = None;
                cx.notify();
            });
        }));
    }

    pub(super) fn files(&self, cx: &Context<Self>) -> Div {
        let page = div().flex().flex_col().flex_1().min_h_0();
        let colors = colors(cx);
        let Some(file) = self.files.shown() else {
            let note = div().px(px(16.0)).py(px(8.0)).text_caption().text_color(colors.secondary);
            return page
                .pt(px(8.0))
                .child(note.child("The files that Codez writes in this session show here."));
        };
        let code = div()
            .flex_1()
            .min_h_0()
            .mt(px(10.0))
            .mx(px(14.0))
            .mb(px(14.0))
            .py(px(4.0))
            .rounded(px(8.0))
            .overflow_hidden()
            .bg(colors.group)
            .map(|code| match (self.files.is_missing, &self.files.diff) {
                (true, _) => code
                    .p(px(14.0))
                    .text_ui()
                    .text_color(colors.secondary)
                    .child("This file cannot be shown."),
                (false, Some(diff)) => code.child(diff.element(colors)),
                (false, None) => code.px(px(4.0)).child(self.files.text.element()),
            });
        page.children(self.file_list(file, cx))
            .child(self.file_name(file, cx))
            .children(self.file_note(file, colors))
            .child(code)
    }

    /// The files that Codez wrote, the last one first. A click shows one.
    fn file_list(&self, shown: &WrittenFile, cx: &Context<Self>) -> Option<Stateful<Div>> {
        let colors = colors(cx);
        let rows: Vec<_> = self
            .files
            .all
            .iter()
            .rev()
            .enumerate()
            .map(|(index, file)| self.file_row(index, file, file.path == shown.path, colors, cx))
            .collect();
        let list = div()
            .id("files")
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(4.0))
            .max_h(px(LIST_HEIGHT))
            .overflow_y_scroll()
            .px(px(6.0))
            .pt(px(6.0))
            .pb(px(10.0))
            .border_b_1()
            .border_color(colors.hairline);
        (self.files.count() > 0).then(|| list.children(rows))
    }

    fn file_row(
        &self,
        index: usize,
        file: &WrittenFile,
        is_shown: bool,
        colors: &Colors,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let (name, folder) = name_and_folder(&file.name);
        let counts = self.files.counts_of(file).map(|Counts { added, removed }| {
            div()
                .flex()
                .flex_none()
                .gap(px(4.0))
                .text_size(scaled(11.5))
                .when(added > 0 || removed == 0, |line| {
                    line.child(div().text_color(colors.done_text).child(format!("+{added}")))
                })
                .when(removed > 0, |line| {
                    line.child(div().text_color(colors.stop_text).child(format!("−{removed}")))
                })
        });
        let tag = div()
            .flex_none()
            .px(px(8.0))
            .rounded(radius::PILL)
            .bg(colors.line)
            .text_size(scaled(11.0))
            .text_color(colors.secondary)
            .child(if file.is_new { "New" } else { "Changed" });
        let path = file.path.clone();
        let (hovered, pressed) = (colors.fill, colors.line);
        let text = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .truncate()
                    .text_size(scaled(13.0))
                    .font_weight(FontWeight::MEDIUM)
                    .child(name.to_owned()),
            )
            .when(!folder.is_empty(), |text| {
                text.child(
                    div()
                        .truncate()
                        .text_ellipsis_start()
                        .font_family(crate::theme::tokens::CODE_FONT)
                        .text_size(scaled(11.5))
                        .text_color(colors.secondary)
                        .child(folder.to_owned()),
                )
            });
        div()
            .id(("file", index))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .min_h(px(40.0))
            .px(px(8.0))
            .py(px(3.0))
            .rounded(radius::ROW)
            .cursor_pointer()
            .when(is_shown, |row| row.bg(hovered))
            .hover(move |row| row.bg(hovered))
            .active(move |row| row.bg(pressed))
            .tooltip(ui::tooltip(SharedString::from(file.path.display().to_string())))
            .child(text)
            .children(counts)
            .child(tag)
            .on_click(cx.listener(move |pane, _: &ClickEvent, _, cx| {
                pane.files.pick(path.clone());
                cx.notify();
            }))
    }

    /// The shown file's name, with Open and Copy path.
    fn file_name(&self, file: &WrittenFile, cx: &Context<Self>) -> Div {
        let colors = colors(cx);
        let full_path = SharedString::from(file.path.display().to_string());
        let (copied, opened) = (full_path.to_string(), file.path.clone());
        let name = div()
            .id("file-name")
            .flex_1()
            .min_w_0()
            .truncate()
            .text_size(scaled(13.0))
            .font_weight(FontWeight::MEDIUM)
            .child(name_and_folder(&file.name).0.to_owned())
            .tooltip(ui::tooltip(full_path));
        let action = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .cursor_pointer()
                .text_color(colors.secondary)
                .hover(|action| action.text_color(colors.ink))
                .child(label)
        };
        // Opening a script or a program would run what the AI wrote: show it in its folder instead.
        let open = action("open-file", "Open").on_click(move |_, _, cx| {
            if opens_as_program(&opened) { cx.reveal_path(&opened) } else { cx.open_with_system(&opened) }
        });
        let copy = action("copy-path", "Copy path")
            .on_click(cx.listener(move |pane, _: &ClickEvent, _, cx| pane.copy(copied.clone(), cx)));
        let actions = div()
            .flex()
            .flex_none()
            .gap(px(4.0))
            .text_size(scaled(11.5))
            .child(open)
            .child(div().text_color(colors.secondary).child("·"))
            .child(copy);
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .pt(px(12.0))
            .px(px(14.0))
            .child(name)
            .child(actions)
    }

    /// The line that a link asked for, a file from the chat, or why the file is not shown as it is now.
    fn file_note(&self, file: &WrittenFile, colors: &Colors) -> Option<Div> {
        let at_line = self.files.picked.as_ref() == Some(&file.path) || Files::is_linked(file);
        let kind = match (Files::is_linked(file), self.files.shown_line.filter(|_| at_line)) {
            (_, Some(line)) => Some(format!("Line {line}")),
            (true, None) => Some("From the chat".to_owned()),
            (false, None) => None,
        };
        let note = self.files.note.filter(|_| !self.files.is_missing);
        let text = match (kind, note) {
            (Some(kind), Some(note)) => format!("{kind} · {note}"),
            (Some(text), None) => text,
            (None, Some(note)) => note.to_owned(),
            (None, None) => return None,
        };
        let line = div().pt(px(2.0)).px(px(14.0)).truncate().text_caption().text_color(colors.secondary);
        Some(
            line.when(self.files.shown_line.is_some(), |line| line.debug_selector(|| "file-line".into()))
                .child(text),
        )
    }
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
