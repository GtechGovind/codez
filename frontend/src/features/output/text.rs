//! Long text in the side panel: the output of a command, or a file. It is only for reading, but it can be
//! selected and copied.
//!
//! A list draws only the rows on screen. So long text is cut into chunks, and each one is a row.

use std::ops::Range;

use gpui_kit::{
    AnyElement, App, ElementId, HighlightStyle, IntoElement, ListAlignment, ListState, SharedString,
    base::SelectableText, component::scroll::ScrollableElement, div, list, prelude::*, px,
};

use crate::theme::{TextStyles, code::Highlights, tokens::scaled};

/// More than a screen, so that one can select a screen of text at once.
const CHUNK_LINES: usize = 100;
/// How far beyond the edge of the screen the rows are ready.
pub const OVERDRAW: f32 = 600.0;

/// Some lines of a text, with their marks.
#[derive(Debug, Clone, PartialEq)]
pub struct Chunk<T> {
    pub text: SharedString,
    /// In `text`.
    pub marks: Vec<(Range<usize>, T)>,
}

/// Cuts a text at the ends of lines. The marks are in order.
pub fn chunks<T: Copy>(text: &str, marks: &[(Range<usize>, T)]) -> Vec<Chunk<T>> {
    let mut chunks = Vec::new();
    let mut start = 0;
    while start < text.len() {
        let rest = &text[start..];
        let length = rest
            .match_indices('\n')
            .nth(CHUNK_LINES - 1)
            .map_or(rest.trim_end_matches('\n').len(), |(at, _)| at);
        let end = start + length;
        let first = marks.partition_point(|(range, _)| range.end <= start);
        let inside = marks[first..].iter().take_while(|(range, _)| range.start < end);
        let place = |range: &Range<usize>| range.start.max(start) - start..range.end.min(end) - start;
        let marks = inside.map(|(range, mark)| (place(range), *mark)).collect();
        chunks.push(Chunk { text: text[start..end].to_owned().into(), marks });
        // The end of the line is not shown.
        start = end + 1;
    }
    chunks
}

/// The text of a chunk. Without `wraps`, one scrolls sideways to the end of long lines.
pub fn chunk_text(
    id: impl Into<ElementId>,
    text: SharedString,
    marks: impl IntoIterator<Item = (Range<usize>, HighlightStyle)>,
    wraps: bool,
) -> impl IntoElement {
    div()
        .id(id)
        .w_full()
        .text_code()
        .line_height(scaled(20.0))
        .cursor_text()
        .when(!wraps, |lines| lines.whitespace_nowrap().overflow_x_scroll().restrict_scroll_to_axis())
        .child(SelectableText::new("text", text).highlights(marks))
}

/// A file.
pub struct LongText {
    /// As it is in the file.
    pub text: String,
    pub line_count: usize,
    pub wraps: bool,
    chunks: Vec<Chunk<HighlightStyle>>,
    list: ListState,
}

impl Default for LongText {
    fn default() -> Self {
        let list = ListState::new(0, ListAlignment::Top, px(OVERDRAW)).measure_all();
        Self { text: String::new(), line_count: 0, wraps: true, chunks: Vec::new(), list }
    }
}

impl LongText {
    /// Shows a text from its start. The marks are in `shown`.
    pub fn show(&mut self, text: String, shown: &str, marks: &Highlights) {
        self.line_count = text.lines().count();
        self.chunks = chunks(shown, marks);
        self.text = text;
        self.list.reset(self.chunks.len());
    }

    pub fn toggle_wrap(&mut self) {
        self.wraps = !self.wraps;
        self.list.remeasure();
    }

    pub fn element(&self) -> impl IntoElement + use<> {
        let (chunks, wraps) = (self.chunks.clone(), self.wraps);
        let row = move |place: usize, _: &mut gpui_kit::Window, _: &mut App| -> AnyElement {
            let Chunk { text, marks } = chunks[place].clone();
            chunk_text(("chunk", place), text, marks, wraps).into_any_element()
        };
        div().size_full().child(list(self.list.clone(), row).size_full()).vertical_scrollbar(&self.list)
    }
}
