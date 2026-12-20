//! Finding in code blocks. They draw themselves, so the text around them cannot mark what is in them.

use std::{cell::Cell, ops::Range};

use gpui_kit::{App, Global, HighlightStyle, base::text::RenderedText, px};

use super::state::ranges_of;
use crate::theme::colors;

/// What the find bar looks for now. Gone while it is closed.
pub struct InCode {
    query: String,
    /// The text of the current match, and where it is in it.
    current: Option<(RenderedText, Range<usize>)>,
    /// The current match is not on the screen yet.
    is_awaited: Cell<bool>,
}

impl Global for InCode {}

/// The marks in one block.
#[derive(Default)]
pub struct CodeMarks {
    pub all: Vec<(Range<usize>, HighlightStyle)>,
    /// Where the current match starts, if it is in this block.
    pub current: Option<usize>,
}

pub fn set(query: String, current: Option<(RenderedText, Range<usize>)>, cx: &mut App) {
    cx.set_global(InCode { query, current, is_awaited: Cell::new(false) });
}

pub fn clear(cx: &mut App) {
    if cx.has_global::<InCode>() {
        cx.remove_global::<InCode>();
    }
}

/// The current match comes on the screen the next time its line is drawn.
pub fn reveal(cx: &App) {
    if let Some(find) = cx.try_global::<InCode>() {
        find.is_awaited.set(true);
    }
}

/// Whether the line of the current match has to scroll into view. True once.
pub fn take_reveal(cx: &App) -> bool {
    cx.try_global::<InCode>().is_some_and(|find| find.is_awaited.take())
}

pub fn marks(code: &str, cx: &App) -> CodeMarks {
    let Some(find) = cx.try_global::<InCode>() else { return CodeMarks::default() };
    let current = find.current.as_ref().and_then(|(text, range)| place_in(code, text.as_str(), range));
    let all = ranges_of(&find.query, code).into_iter().map(|range| {
        let style = style(Some(range.start) == current, cx);
        (range, style)
    });
    CodeMarks { all: all.collect(), current }
}

/// The same colours as in the text around the code.
pub fn style(is_current: bool, cx: &App) -> HighlightStyle {
    let color = colors(cx).working.opacity(strength(is_current));
    HighlightStyle { background_color: Some(color), ..HighlightStyle::default() }
}

pub fn strength(is_current: bool) -> f32 {
    if is_current { 0.75 } else { 0.3 }
}

/// Where a match of the whole text starts in this code, if it is in it.
fn place_in(code: &str, text: &str, range: &Range<usize>) -> Option<usize> {
    if code.is_empty() {
        return None;
    }
    let mut places = text.match_indices(code).map(|(at, _)| at).take_while(|at| *at <= range.start);
    places.find(|at| range.end <= at + code.len()).map(|at| range.start - at)
}

/// So much stays free around the line of the match: the find bar covers the top of the chat.
pub const ROOM: gpui_kit::Pixels = px(80.0);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_match_is_found_in_its_block() {
        let text = "let a\nlet a = 1;\nend a\nlet a = 1;\n";
        let code = "let a = 1;";
        assert_eq!(place_in(code, text, &(4..5)), None, "in the text before");
        assert_eq!(place_in(code, text, &(10..11)), Some(4));
        assert_eq!(place_in(code, text, &(27..28)), Some(4), "in the second block");
        assert_eq!(place_in("", text, &(4..5)), None);
    }
}
