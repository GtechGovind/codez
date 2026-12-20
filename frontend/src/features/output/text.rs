//! Long text in the side panel: the output of a command, or a file. It is only for reading, but it can be
//! selected and copied.
//!
//! A list draws only the rows on screen. So long text is cut into chunks, and each one is a row.

use std::ops::Range;

use gpui_kit::{
    AnyElement, App, ElementId, HighlightStyle, IntoElement, ListAlignment, ListOffset, ListState, Pixels,
    SharedString, base::SelectableText, component::scroll::ScrollableElement, div, list, prelude::*, px,
};

use crate::theme::{
    TextStyles,
    code::Highlights,
    tokens::{scaled, text_size},
};

/// More than a screen, so that one can select a screen of text at once.
const CHUNK_LINES: usize = 100;
/// Of a line of a file, before the text size setting.
const LINE_HEIGHT: f32 = 20.0;
/// The size of the letters and the height of a line.
pub const FILE_TEXT: (f32, f32) = (text_size::CODE, LINE_HEIGHT);
/// As small as the command above it.
pub const OUTPUT_TEXT: (f32, f32) = (11.5, 17.0);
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
    (size, line_height): (f32, f32),
) -> impl IntoElement {
    div()
        .id(id)
        .w_full()
        .text_code()
        .text_size(scaled(size))
        .line_height(scaled(line_height))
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

    /// Scrolls to a line, from 1, with two lines above it. `rem` is the size of a rem in the window. A line
    /// that wraps above it makes the place a bit less exact.
    pub fn scroll_to_line(&mut self, line: usize, rem: Pixels) {
        let line = line.saturating_sub(1).min(self.line_count.saturating_sub(1));
        let (item_ix, inside) = (line / CHUNK_LINES, line % CHUNK_LINES);
        let line_height = rem * (LINE_HEIGHT / 16.0);
        self.list
            .scroll_to(ListOffset { item_ix, offset_in_item: line_height * inside.saturating_sub(2) as f32 });
    }

    pub fn toggle_wrap(&mut self) {
        self.wraps = !self.wraps;
        self.list.remeasure();
    }

    pub fn element(&self) -> impl IntoElement + use<> {
        let (chunks, wraps) = (self.chunks.clone(), self.wraps);
        let row = move |place: usize, _: &mut gpui_kit::Window, _: &mut App| -> AnyElement {
            let Chunk { text, marks } = chunks[place].clone();
            chunk_text(("chunk", place), text, marks, wraps, FILE_TEXT).into_any_element()
        };
        div().size_full().child(list(self.list.clone(), row).size_full()).vertical_scrollbar(&self.list)
    }
}
