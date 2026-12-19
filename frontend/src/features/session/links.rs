//! File paths in replies open the file: `frontend/src/app.rs:385`, also `app.rs:385:7` or a plain path.
//!
//! A path in inline code is found by [`FilePaths`], a plugin of the text, so that it works while the reply is
//! still written. A path in plain text needs a link in the Markdown: [`linked`] writes one. Only paths of
//! files that exist inside the folder of the session become links, and what was looked up is kept.
//!
//! A click shows the file in the Files tab, at the line; ⌘-click (Ctrl elsewhere) opens it in its app.

use std::{
    collections::HashMap,
    fs,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex, PoisonError},
    time::{Duration, Instant},
};

use gpui_kit::{
    AnyView, App, ClickEvent, ElementId, FontWeight, Modifiers, SharedString, Window,
    component::text::{
        InlineElement, InlineRenderContext, MarkdownNode, MarkdownParseContext, MarkdownPlugin,
        markdown_ast::Node,
    },
    div,
    prelude::*,
    px,
};

use crate::{
    app::AppState,
    features::output::opens_as_program,
    theme::{colors, tokens},
    ui,
};

/// The address of a file link that [`linked`] writes: `codez-file:src/app.rs#L385`.
pub const SCHEME: &str = "codez-file:";
const NAME: &str = "file-path";
/// How many looked up paths are kept.
const KEPT: usize = 2048;
/// Lines of a file in the preview beside the mouse.
const PREVIEW_LINES: usize = 5;
/// How long a path whose file is missing is not looked up again. The agent may write the file later, and a
/// reply that is still written asks for the same path with each word.
const MISSING_FOR: Duration = Duration::from_secs(3);
/// By folder and path as written: the file it is, if there is one, and when it was looked up.
type FoundCache = Mutex<HashMap<(PathBuf, String), (Option<PathBuf>, Instant)>>;
static FOUND: LazyLock<FoundCache> = LazyLock::new(Mutex::default);

/// A path as it is written, with the line and column behind it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    pub path: String,
    pub line: Option<usize>,
    pub column: Option<usize>,
}

/// A file that exists, and the line to show. Cheap to clone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub path: PathBuf,
    pub line: Option<usize>,
}

/// Reads `path`, `path:42`, `path:42:7` or `path#L42`. `None` if it does not look like the path of a file:
/// it needs a `/` or an ending such as `.rs`.
pub fn reference(text: &str) -> Option<Reference> {
    let text = text.trim().trim_end_matches(['.', ',', ';', ':', ')', '!', '?', '\'', '"']);
    if text.is_empty() || text.contains("://") || text.starts_with(['-', '~', '@']) {
        return None;
    }
    let (rest, line) = match text.rsplit_once("#L") {
        Some((path, line)) => (path, Some(line.split('-').next()?.parse().ok()?)),
        None => (text, None),
    };
    let mut parts = rest.split(':');
    let path = parts.next()?;
    let numbers: Vec<usize> = parts.map(str::parse).collect::<Result<_, _>>().ok()?;
    let (line, column) = match numbers.as_slice() {
        [] => (line, None),
        [line] => (Some(*line), None),
        [line, column] => (Some(*line), Some(*column)),
        _ => return None,
    };
    let is_path_letter = |letter: char| letter.is_alphanumeric() || "_-./+".contains(letter);
    if !path.chars().all(is_path_letter) || line == Some(0) {
        return None;
    }
    let name = path.rsplit('/').next().unwrap_or_default();
    let has_ending = name.rsplit_once('.').is_some_and(|(stem, ending)| {
        !stem.is_empty() && ending.chars().next().is_some_and(char::is_alphabetic)
    });
    (has_ending || path.contains('/') && !path.ends_with('/')).then(|| Reference {
        path: path.to_owned(),
        line,
        column,
    })
}

/// The file of a path that is written in a reply, if it exists inside `folder`. Looked up once.
pub fn find(reference: &Reference, folder: &Path) -> Option<Target> {
    let key = (folder.to_path_buf(), reference.path.clone());
    let lock = || FOUND.lock().unwrap_or_else(PoisonError::into_inner);
    let known = lock().get(&key).cloned();
    let path = match known {
        Some((path, at)) if path.is_some() || at.elapsed() < MISSING_FOR => path,
        _ => {
            let path = look_up(&reference.path, folder);
            let mut found = lock();
            if found.len() >= KEPT {
                found.clear();
            }
            found.insert(key, (path.clone(), Instant::now()));
            path
        }
    };
    Some(Target { path: path?, line: reference.line })
}

fn look_up(written: &str, folder: &Path) -> Option<PathBuf> {
    let folder = fs::canonicalize(folder).ok()?;
    let path = fs::canonicalize(folder.join(written)).ok()?;
    (path.starts_with(&folder) && path.is_file()).then_some(path)
}

/// The file of a link in a reply: one that [`linked`] wrote, or a relative link to a file of the folder.
pub fn target_of_link(address: &str, folder: &Path) -> Option<Target> {
    let written = address.strip_prefix(SCHEME).unwrap_or(address);
    let written = written.strip_prefix("file://").unwrap_or(written);
    if written.contains("://") || written.starts_with("mailto:") || written.starts_with('#') {
        return None;
    }
    let written = written.strip_prefix(&format!("{}/", folder.display())).unwrap_or(written);
    find(&reference(written)?, folder)
}

/// What a click on a file link does. With ⌘ (Ctrl elsewhere) the file opens in its app; a script or a
/// program is shown in its folder instead, so that a click does not run it.
pub fn open(target: &Target, modifiers: Modifiers, cx: &mut App) {
    if modifiers.secondary(cx) {
        match opens_as_program(&target.path) {
            true => cx.reveal_path(&target.path),
            false => cx.open_with_system(&target.path),
        }
        return;
    }
    if let Some(app) = AppState::global(cx) {
        let (path, line) = (target.path.clone(), target.line);
        app.update(cx, |app, cx| app.show_file_at(path, line, cx));
    }
}

/// For `TextView::on_link_click` of a reply: a file link opens the file, a web or mail link opens as usual.
/// Other addresses are not opened: a `file://` link out of the folder could start a program, and another
/// scheme an app.
pub fn on_link_click(
    folder: PathBuf,
) -> impl Fn(&SharedString, &ClickEvent, &mut Window, &mut App) + Send + Sync {
    move |address, event, _, cx| match target_of_link(address, &folder) {
        Some(target) => open(&target, event.modifiers(), cx),
        None if opens_in_browser(address) => cx.open_url(address),
        None => {}
    }
}

/// `https://…`, `http://…` or `mailto:…`.
pub fn opens_in_browser(address: &str) -> bool {
    let scheme = address.split_once(':').map_or("", |(scheme, _)| scheme);
    ["http", "https", "mailto"].iter().any(|known| scheme.eq_ignore_ascii_case(known))
}

/// For `TextView::link_tooltip` of a reply: a file link shows the lines around its line.
pub fn link_tooltip(
    folder: PathBuf,
) -> impl Fn(&SharedString, &mut Window, &mut App) -> AnyView + Send + Sync {
    move |address, window, cx| {
        let text = match target_of_link(address, &folder) {
            Some(target) => preview(&target),
            None => address.to_string(),
        };
        ui::tooltip(text)(window, cx)
    }
}

/// The name of the file, how to open it, and some lines around the line.
pub fn preview(target: &Target) -> String {
    let name = target.path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let mut text = match target.line {
        Some(line) => format!("{name}, line {line} · ⌘-click: open in your editor"),
        None => format!("{name} · ⌘-click: open in your editor"),
    };
    let Some(line) = target.line else { return text };
    let Ok(file) = fs::File::open(&target.path) else { return text };
    let first = line.saturating_sub(PREVIEW_LINES / 2).max(1);
    let lines = BufReader::new(file).lines().map_while(Result::ok).enumerate().skip(first - 1);
    for (index, shown) in lines.take(PREVIEW_LINES) {
        let shown: String = shown.chars().take(80).collect();
        text.push_str(&format!("\n{:>4}  {shown}", index + 1));
    }
    text
}

/// Finds the paths in inline code of a reply, and draws them as links.
pub struct FilePaths {
    folder: PathBuf,
}

impl FilePaths {
    pub fn new(folder: PathBuf) -> Self {
        Self { folder }
    }
}

impl MarkdownPlugin for FilePaths {
    fn name(&self) -> &str {
        NAME
    }

    fn parse(&self, node: &Node, cx: &MarkdownParseContext<'_>) -> Option<MarkdownNode> {
        let Node::InlineCode(code) = node else { return None };
        let target = find(&reference(&code.value)?, &self.folder)?;
        let source = cx.node_source(node).unwrap_or_default().to_owned();
        Some(MarkdownNode::new(NAME, target).text(code.value.clone()).markdown(source))
    }

    fn render_inline(
        &self,
        node: &MarkdownNode,
        context: &InlineRenderContext,
        _: &mut Window,
        cx: &mut App,
    ) -> Option<InlineElement> {
        let target = node.data::<Target>()?.clone();
        let start = node.source_range().map_or(0, |range| range.start);
        let id = ElementId::from((SharedString::from(format!("file-link-{}", target.path.display())), start));
        let colors = colors(cx);
        let (accent, hovered) = (colors.accent, colors.fill);
        // Read from the file only when the tooltip shows, not on each frame.
        let preview = {
            let target = target.clone();
            move |window: &mut Window, cx: &mut App| ui::tooltip(preview(&target))(window, cx)
        };
        let link = div()
            .id(id)
            .debug_selector(|| "file-link".into())
            .px(px(2.0))
            .rounded(px(4.0))
            .font_family(tokens::CODE_FONT)
            .text_size(context.font_size() * 0.9)
            .line_height(context.line_height())
            .font_weight(FontWeight::NORMAL)
            .text_color(accent)
            .underline()
            .cursor_pointer()
            .hover(move |link| link.bg(hovered))
            .tooltip(preview)
            .on_click(move |event, _, cx| open(&target, event.modifiers(), cx))
            .child(SharedString::from(node.as_text().to_owned()));
        Some(InlineElement::new(link))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(text: &str) -> Option<(String, Option<usize>, Option<usize>)> {
        reference(text).map(|found| (found.path, found.line, found.column))
    }

    #[test]
    fn a_path_may_have_a_line_and_a_column() {
        assert_eq!(parsed("frontend/src/app.rs:385"), Some(("frontend/src/app.rs".into(), Some(385), None)));
        assert_eq!(parsed("file.rs:42:7"), Some(("file.rs".into(), Some(42), Some(7))));
        assert_eq!(parsed("src/a.rs#L12"), Some(("src/a.rs".into(), Some(12), None)));
        assert_eq!(parsed("Cargo.toml."), Some(("Cargo.toml".into(), None, None)));
        assert_eq!(parsed("src/tools"), Some(("src/tools".into(), None, None)));
    }

    #[test]
    fn other_words_are_no_paths() {
        for text in
            ["https://a.b/c.rs", "1.0.2", "hello", "a.rs:x", "-rf", "~/a.rs", "a b.rs", "a.rs:0", ".env"]
        {
            assert_eq!(parsed(text), None, "{text}");
        }
    }

    #[test]
    fn only_files_inside_the_folder_are_found() {
        let folder = tempfile::tempdir().unwrap();
        fs::create_dir(folder.path().join("src")).unwrap();
        fs::write(folder.path().join("src/app.rs"), "a\nb\nc\n").unwrap();
        let found = |text: &str| reference(text).and_then(|reference| find(&reference, folder.path()));
        assert_eq!(found("src/app.rs:2").unwrap().line, Some(2));
        assert!(found("src/missing.rs").is_none());
        assert!(found("src").is_none(), "a folder is no file");
        assert!(found("../outside.rs").is_none());
        assert!(found("src/later.rs").is_none());
        fs::write(folder.path().join("src/later.rs"), "").unwrap();
        assert!(found("src/later.rs").is_none(), "a missing file is not looked up again at once");
        let mut kept = FOUND.lock().unwrap_or_else(PoisonError::into_inner);
        kept.values_mut().for_each(|(_, at)| *at = at.checked_sub(MISSING_FOR).unwrap_or(*at));
        drop(kept);
        assert!(found("src/later.rs").is_some(), "a file that the agent wrote later is found");
    }

    #[test]
    fn only_web_and_mail_links_open_outside() {
        assert!(opens_in_browser("https://example.com") && opens_in_browser("HTTP://a.b"));
        assert!(opens_in_browser("mailto:a@b.c"));
        for address in ["file:///Applications/Calculator.app", "smb://server/share", "javascript:x", "a.rs"] {
            assert!(!opens_in_browser(address), "{address}");
        }
    }

    #[test]
    fn a_link_address_leads_to_its_file() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("app.rs"), "one\ntwo\nthree\n").unwrap();
        let target = |address: &str| target_of_link(address, folder.path());
        assert_eq!(target("codez-file:app.rs#L2").unwrap().line, Some(2));
        assert!(target("app.rs").is_some());
        assert!(target("https://example.com/app.rs").is_none());
        assert!(target("#heading").is_none());
        let preview = preview(&target("app.rs:2").unwrap());
        assert!(preview.starts_with("app.rs, line 2") && preview.contains("   2  two"), "{preview}");
    }
}
