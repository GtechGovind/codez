//! Stories 11 and 12: what the user adds to a message, in the composer and in the chat. Plain data.

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

use codez_backend::{
    attachments,
    domain::{Attached, Attachment, Picture, Prompt},
};
use gpui_kit::{Image, ImageFormat, SharedString};

/// A paste with more lines becomes a chip.
pub const LONG_PASTE: usize = 30;
/// Over this share of the context window, the composer warns before sending.
pub const WARN_SHARE: f64 = 0.25;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Picture,
    File,
    Folder,
    Pdf,
    Paste,
    Page,
}

/// Something added to the message being written.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// Tells the item apart while it loads, even if others are added, taken out or moved to another
    /// session's draft.
    pub id: u64,
    pub kind: Kind,
    pub label: SharedString,
    pub state: ItemState,
    /// The picture and its width and height, to show it.
    pub picture: Option<(Arc<Image>, (u32, u32))>,
    /// About how many tokens it adds.
    pub tokens: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ItemState {
    Ready(Attachment),
    /// A picture or file that is checked, or a page that is fetched.
    Loading,
    /// A page that could not be fetched, and why.
    Failed(String),
}

/// What the user writes: the text and what they added.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Draft {
    pub text: String,
    pub items: Vec<Item>,
}

/// What a sent message shows of its attachments.
#[derive(Debug, Clone, PartialEq)]
pub enum Shown {
    /// With its width and height, if they are known.
    Picture(PictureSource, Option<(u32, u32)>),
    /// `path` is the file of a file chip, from the project folder or full. `letters` is about how many
    /// letters it adds to the context, if that is known.
    Chip { kind: Kind, label: String, path: Option<String>, letters: Option<usize> },
}

#[derive(Debug, Clone, PartialEq)]
pub enum PictureSource {
    File(PathBuf),
    /// Before it is stored.
    Image(Arc<Image>),
}

fn next_id() -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    LAST.fetch_add(1, Ordering::Relaxed) + 1
}

impl Item {
    /// A picture or file that is still checked.
    pub fn loading(kind: Kind, label: impl Into<SharedString>) -> Self {
        Self { id: next_id(), kind, label: label.into(), state: ItemState::Loading, picture: None, tokens: 0 }
    }

    pub fn picture(picture: Picture) -> Self {
        let format = ImageFormat::from_mime_type(picture.mime).unwrap_or(ImageFormat::Png);
        let image = Arc::new(Image::from_bytes(format, picture.bytes.to_vec()));
        // How providers count a picture.
        let tokens = u64::from(picture.width) * u64::from(picture.height) / 750;
        let label = format!("{} × {}", picture.width, picture.height).into();
        let size = (picture.width, picture.height);
        Self {
            id: next_id(),
            kind: Kind::Picture,
            label,
            state: ItemState::Ready(Attachment::Picture(picture)),
            picture: Some((image, size)),
            tokens,
        }
    }

    /// A checked file or folder. `size` is the file's size in bytes.
    pub fn path(path: &Path, project: Option<&Path>, size: u64) -> Self {
        let is_folder = path.is_dir();
        let is_pdf = path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("pdf"));
        let (kind, tokens) = match (is_folder, is_pdf) {
            (true, _) => (Kind::Folder, 400),
            (false, true) => (Kind::Pdf, size / 60),
            // The backend sends at most about 200 KB of a text file.
            (false, false) => (Kind::File, size.min(200_000) / 4),
        };
        let mut label = shown_path(path, project);
        if is_folder {
            label.push('/');
        }
        Self {
            id: next_id(),
            kind,
            label: label.into(),
            state: ItemState::Ready(Attachment::Path(path.into())),
            picture: None,
            tokens,
        }
    }

    pub fn paste(text: String) -> Self {
        let label = format!("Pasted text · {} lines", text.lines().count()).into();
        let tokens = text.len() as u64 / 4;
        Self {
            id: next_id(),
            kind: Kind::Paste,
            label,
            state: ItemState::Ready(Attachment::Paste(text)),
            picture: None,
            tokens,
        }
    }

    pub fn loading_page(url: &str) -> Self {
        Self::loading(Kind::Page, page_label(url))
    }

    /// The fetched page, or why it could not be fetched.
    pub fn set_page(&mut self, page: Result<Attachment, String>) {
        match page {
            Ok(page) => {
                if let Attachment::Page { text, .. } = &page {
                    self.tokens = text.len() as u64 / 4;
                }
                self.state = ItemState::Ready(page);
            }
            Err(error) => self.state = ItemState::Failed(error),
        }
    }

    /// The text of a pasted chip, to turn it back into plain text.
    pub fn pasted_text(&self) -> Option<&str> {
        match &self.state {
            ItemState::Ready(Attachment::Paste(text)) => Some(text),
            _ => None,
        }
    }

    /// The file of a file chip.
    pub fn file(&self) -> Option<&Path> {
        match &self.state {
            ItemState::Ready(Attachment::Path(path)) => Some(path),
            _ => None,
        }
    }

    fn shown(&self) -> Shown {
        // A token is about 4 letters. An item that still loads weighs nothing yet.
        let letters = (self.tokens > 0).then_some(self.tokens as usize * 4);
        let chip = |path| Shown::Chip { kind: self.kind, label: self.label.to_string(), path, letters };
        match (&self.picture, &self.state) {
            (Some((image, size)), _) => Shown::Picture(PictureSource::Image(image.clone()), Some(*size)),
            (None, ItemState::Ready(Attachment::Path(path))) if self.kind == Kind::File => {
                chip(Some(path.display().to_string()))
            }
            _ => chip(None),
        }
    }
}

impl From<&str> for Draft {
    fn from(text: &str) -> Self {
        Self { text: text.into(), items: Vec::new() }
    }
}

impl Draft {
    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty() && self.items.is_empty()
    }

    /// Why it cannot be sent yet.
    pub fn problem(&self) -> Option<&'static str> {
        let states = self.items.iter().map(|item| &item.state);
        if states.clone().any(|state| matches!(state, ItemState::Failed(_))) {
            return Some("Take out the page that could not be loaded.");
        }
        if states.clone().any(|state| matches!(state, ItemState::Loading)) {
            return Some("Still adding an attachment. Send again in a moment.");
        }
        None
    }

    pub fn prompt(&self) -> Prompt {
        let attachments = self.items.iter().filter_map(|item| match &item.state {
            ItemState::Ready(attachment) => Some(attachment.clone()),
            _ => None,
        });
        Prompt { text: self.text.trim().to_owned(), attachments: attachments.collect() }
    }

    pub fn shown(&self) -> Vec<Shown> {
        self.items.iter().map(Item::shown).collect()
    }

    /// Adds another draft behind this one, such as messages that were given back.
    pub fn append(&mut self, other: Draft) {
        let text = other.text.trim();
        if !text.is_empty() {
            if !self.text.trim().is_empty() {
                self.text.push_str("\n\n");
            }
            self.text.push_str(text);
        }
        self.items.extend(other.items);
    }

    /// The text for the title of a new session: the text, or the first attachment.
    pub fn title_text(&self) -> String {
        match self.text.trim() {
            "" => match self.items.first() {
                Some(item) if item.kind == Kind::Picture => "Picture".into(),
                Some(item) => item.label.to_string(),
                None => String::new(),
            },
            text => text.to_owned(),
        }
    }
}

/// What a message from the transcript shows. `store` is the session's attachments folder.
pub fn shown_of(attached: &[Attached], store: &Path) -> Vec<Shown> {
    let chip = |kind, label: &str, text: Option<&str>| Shown::Chip {
        kind,
        label: label.to_owned(),
        path: None,
        letters: text.map(str::len),
    };
    attached
        .iter()
        .map(|attached| match attached {
            // The transcript can be edited, so only a plain name in the store is read. A full path would
            // replace the store, and one to another computer would be reached as soon as the session opens.
            Attached::Picture { file } if is_plain_name(file) && !store.as_os_str().is_empty() => {
                let file = store.join(file);
                let size = attachments::picture_size(&file);
                Shown::Picture(PictureSource::File(file), size)
            }
            Attached::Picture { file } => chip(Kind::Picture, file, None),
            Attached::Pdf { name, .. } => chip(Kind::Pdf, name, None),
            Attached::File { path, text } => Shown::Chip {
                kind: Kind::File,
                label: path.clone(),
                path: Some(path.clone()),
                letters: Some(text.len()),
            },
            Attached::Folder { path, tree } => chip(Kind::Folder, path, Some(tree)),
            Attached::Paste { text } => chip(Kind::Paste, &attached.label(), Some(text)),
            Attached::Page { url, text } => chip(Kind::Page, &page_label(url), Some(text)),
        })
        .collect()
}

/// A file name with no folder in it, as the backend stores an attachment.
fn is_plain_name(name: &str) -> bool {
    !name.is_empty() && !name.contains(['/', '\\', ':']) && name != ".." && name != "."
}

/// A link alone, as it may be pasted: one word that starts with http(s).
pub fn link_in(text: &str) -> Option<&str> {
    let text = text.trim();
    let is_link = (text.starts_with("https://") || text.starts_with("http://"))
        && text.len() > "https://".len()
        && !text.contains(char::is_whitespace);
    is_link.then_some(text)
}

/// The `@` word that the cursor is in, and where it starts: `@` at the start or after a space, then no
/// space up to the cursor.
pub fn mention_at(text: &str, cursor: usize) -> Option<(usize, &str)> {
    let before = text.get(..cursor)?;
    let start = before.rfind('@')?;
    let is_word_start = start == 0 || before[..start].ends_with(char::is_whitespace);
    let query = &before[start + 1..];
    (is_word_start && !query.contains(char::is_whitespace)).then_some((start, query))
}

/// The files that fit a query, best first: the letters in order, a match in the name before one in the
/// folder, and shorter paths first.
pub fn find_files<'a>(files: &'a [String], query: &str, most: usize) -> Vec<&'a str> {
    let query = query.to_lowercase();
    let mut found: Vec<(u32, &str)> = files
        .iter()
        .filter_map(|file| {
            let lower = file.to_lowercase();
            let name_start = lower.trim_end_matches('/').rfind('/').map_or(0, |slash| slash + 1);
            let score = if query.is_empty() || lower[name_start..].starts_with(&query) {
                0
            } else if lower[name_start..].contains(&query) {
                1
            } else if lower.contains(&query) {
                2
            } else if has_in_order(&lower, &query) {
                3
            } else {
                return None;
            };
            Some((score * 1000 + file.len().min(999) as u32, file.as_str()))
        })
        .collect();
    found.sort();
    found.into_iter().take(most).map(|(_, file)| file).collect()
}

fn has_in_order(text: &str, letters: &str) -> bool {
    let mut text = text.chars();
    letters.chars().all(|letter| text.any(|other| other == letter))
}

fn page_label(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    rest.trim_end_matches('/').to_owned()
}

fn shown_path(path: &Path, project: Option<&Path>) -> String {
    match project.and_then(|project| path.strip_prefix(project).ok()) {
        Some(relative) => {
            relative.components().map(|part| part.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/")
        }
        None => path.display().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mention_is_the_word_at_the_cursor() {
        assert_eq!(mention_at("look at @src/ma", 15), Some((8, "src/ma")));
        assert_eq!(mention_at("@", 1), Some((0, "")));
        assert_eq!(mention_at("mail me@home", 12), None, "not at the start of a word");
        assert_eq!(mention_at("@src done", 9), None, "the cursor left the word");
    }

    #[test]
    fn files_that_fit_come_first() {
        let files: Vec<String> =
            ["README.md", "src/", "src/main.rs", "src/domain/main_menu.rs", "tests/smain.rs"]
                .map(Into::into)
                .into();
        assert_eq!(
            find_files(&files, "mai", 3),
            ["src/main.rs", "src/domain/main_menu.rs", "tests/smain.rs"]
        );
        assert_eq!(find_files(&files, "sm", 5), ["tests/smain.rs", "src/main.rs", "src/domain/main_menu.rs"]);
        assert_eq!(find_files(&files, "", 2), ["src/", "README.md"]);
    }

    #[test]
    fn a_link_alone_can_become_a_page() {
        assert_eq!(link_in(" https://example.com/docs "), Some("https://example.com/docs"));
        assert_eq!(link_in("see https://example.com"), None);
        assert_eq!(link_in("https://"), None);
    }

    #[test]
    fn a_draft_waits_for_its_pages() {
        let mut draft = Draft { text: "Read".into(), items: vec![Item::loading_page("https://a.com")] };
        assert_eq!(draft.problem(), Some("Still adding an attachment. Send again in a moment."));
        draft.items[0].set_page(Err("a.com answered 404".into()));
        assert_eq!(draft.problem(), Some("Take out the page that could not be loaded."));
        draft.items[0].set_page(Ok(Attachment::Page { url: "https://a.com".into(), text: "Hi".into() }));
        assert_eq!(draft.problem(), None);
        assert_eq!(draft.prompt().attachments.len(), 1);
    }

    #[test]
    fn a_long_paste_becomes_a_chip() {
        let text: String = (0..240).map(|line| format!("{line}\n")).collect();
        let item = Item::paste(text.clone());
        assert_eq!(item.label, "Pasted text · 240 lines");
        assert_eq!(item.pasted_text(), Some(text.as_str()));
    }

    #[test]
    fn given_back_drafts_are_appended() {
        let mut draft = Draft { text: "mine".into(), items: vec![] };
        draft.append(Draft { text: "waiting".into(), items: vec![Item::paste("x".into())] });
        assert_eq!(draft.text, "mine\n\nwaiting");
        assert_eq!(draft.items.len(), 1);
    }

    #[test]
    fn a_sent_picture_is_read_only_from_the_store() {
        let picture = |file: &str| [Attached::Picture { file: file.into() }];
        let store = Path::new("/store");
        let shown = shown_of(&picture("a.png"), store);
        assert!(
            matches!(&shown[0], Shown::Picture(PictureSource::File(file), _) if file == Path::new("/store/a.png"))
        );
        for file in ["\\\\evil\\s\\x.png", "/net/host/a.png", "../a.png", "C:a.png", ".."] {
            assert!(matches!(shown_of(&picture(file), store)[0], Shown::Chip { .. }), "{file}");
        }
        assert!(matches!(shown_of(&picture("a.png"), Path::new(""))[0], Shown::Chip { .. }), "no store");
    }
}
