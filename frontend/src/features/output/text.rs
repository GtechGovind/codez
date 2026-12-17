//! A long text in the side panel: it can be selected and copied, it wraps, and it follows the end.
//!
//! This is GPUI Kit's text area, read-only. It draws only the lines on screen, so long output stays fast.

use std::ops::Range;

use gpui_kit::{
    App, AppContext, Context, Entity, HighlightStyle, Hsla, IntoElement, Styled, Window,
    component::{
        Sizable, Size,
        input::{TextDecoration, Textarea, TextareaState},
    },
    relative,
};

use crate::theme::{TextStyles, tokens::scaled};

/// Far below the end. The text area stops at its end.
const END: f64 = -1e12;

pub struct OutputText {
    pub area: Entity<TextareaState>,
    /// What is in the text area.
    pub text: String,
    pub line_count: usize,
    pub wraps: bool,
}

impl OutputText {
    pub fn new<T>(window: &mut Window, cx: &mut Context<T>) -> Self {
        let area = cx.new(|cx| TextareaState::new(window, cx));
        Self { area, text: String::new(), line_count: 0, wraps: true }
    }

    pub fn toggle_wrap(&mut self, window: &mut Window, cx: &mut App) {
        self.wraps = !self.wraps;
        let wraps = self.wraps;
        self.area.update(cx, |area, cx| area.set_soft_wrap(wraps, window, cx));
    }

    /// Shows another text from its start, or from its end.
    pub fn show(&mut self, text: String, at_end: bool, window: &mut Window, cx: &mut App) {
        self.area.update(cx, |area, cx| {
            area.set_value(text.clone(), window, cx);
            if at_end {
                area.set_scroll_y_f64(END, cx);
            }
        });
        self.take(text);
    }

    /// Shows the same text after it changed, most often at its end. It follows the end, unless the user scrolled up to read.
    pub fn follow(&mut self, text: String, window: &mut Window, cx: &mut App) {
        if text == self.text {
            return;
        }
        // Only what is new goes into the text area, because it has to measure every line that it gets.
        let same = self.text.bytes().zip(text.bytes()).take_while(|(old, new)| old == new).count();
        let same = text.floor_char_boundary(self.text.floor_char_boundary(same));
        self.area.update(cx, |area, cx| {
            let (scroll, selected) = (area.scroll_y_f64(), area.selected_range());
            let hidden_below =
                area.content_height_f64() + scroll - f64::from(area.input_bounds().size.height);
            let line = area.line_height().map_or(0.0, f64::from);
            let was_at_end = hidden_below <= line;
            let end = area.text().len();
            area.set_selected_range(same..end, cx);
            area.replace(text[same..].to_owned(), window, cx);
            let length = text.len();
            area.set_selected_range(selected.start.min(length)..selected.end.min(length), cx);
            area.set_scroll_y_f64(if was_at_end { END } else { scroll }, cx);
        });
        self.take(text);
    }

    /// Puts this line of the text at the top, as far as there is enough text below it.
    pub fn scroll_to_row(&self, row: usize, cx: &mut App) {
        self.area.update(cx, |area, cx| {
            let line = area.line_height().map_or(0.0, f64::from);
            let row = area.display_map().buffer_line_to_display_row(row);
            area.set_scroll_y_f64(-(line * row as f64), cx);
        });
    }

    /// Shows the text after something in it was folded or unfolded. What is on screen stays where it is.
    pub fn refold(&mut self, text: String, window: &mut Window, cx: &mut App) {
        let scroll = self.area.read(cx).scroll_y_f64();
        self.follow(text, window, cx);
        self.area.update(cx, |area, cx| area.set_scroll_y_f64(scroll, cx));
    }

    pub fn scroll_to_end(&self, cx: &mut App) {
        self.area.update(cx, |area, cx| area.set_scroll_y_f64(END, cx));
    }

    /// How many pixels of text are below what is on screen.
    pub fn hidden_below(&self, cx: &App) -> f64 {
        let area = self.area.read(cx);
        area.content_height_f64() + area.scroll_y_f64() - f64::from(area.input_bounds().size.height)
    }

    pub fn line_height(&self, cx: &App) -> f64 {
        self.area.read(cx).line_height().map_or(0.0, f64::from)
    }

    /// What is in the text area now.
    pub fn shown(&self, cx: &App) -> String {
        self.area.read(cx).value().to_string()
    }

    fn take(&mut self, text: String) {
        self.line_count = text.lines().count();
        self.text = text;
    }

    pub fn color(&self, marks: Vec<(Range<usize>, HighlightStyle)>, cx: &mut App) {
        let marks = marks.into_iter().map(|(range, style)| TextDecoration::new(range, style)).collect();
        self.area.update(cx, |area, cx| area.set_decorations(marks, cx));
    }

    pub fn element(&self, color: Hsla) -> impl IntoElement + use<> {
        Textarea::new(&self.area)
            .readonly(true)
            .appearance(false)
            .bordered(false)
            .with_size(Size::Medium)
            .h(relative(1.0))
            .text_code()
            .text_color(color)
            .line_height(scaled(20.0))
    }
}
