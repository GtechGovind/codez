use std::{path::PathBuf, sync::Arc};

/// What the user sends: the text, and what they added to it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Prompt {
    pub text: String,
    pub attachments: Vec<Attachment>,
}

/// Something added to a message before it is sent. `Backend::send` turns it into an
/// [`Attached`](super::Attached).
#[derive(Debug, Clone, PartialEq)]
pub enum Attachment {
    /// Checked and made small enough when it was added.
    Picture(Picture),
    /// A file or a folder. A file is read when the message is sent, so the AI sees it as it is then.
    Path(PathBuf),
    /// A long text that was pasted.
    Paste(String),
    /// A web page, fetched as text when it was added.
    Page { url: String, text: String },
}

/// A PNG, JPEG, GIF or WebP picture, at most `MAX_SIDE` pixels on its longest side.
#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    /// Such as `image/png`.
    pub mime: &'static str,
    pub bytes: Arc<[u8]>,
    pub width: u32,
    pub height: u32,
}

impl Prompt {
    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty() && self.attachments.is_empty()
    }
}

impl From<&str> for Prompt {
    fn from(text: &str) -> Self {
        Self { text: text.into(), attachments: Vec::new() }
    }
}

impl Picture {
    /// The file extension for its format.
    pub fn extension(&self) -> &'static str {
        self.mime.trim_start_matches("image/")
    }
}
