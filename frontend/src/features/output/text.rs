//! The text of the output: it can be selected and copied, it wraps, and it follows the end.
//!
//! This is GPUI Kit's text area, read-only. It draws only the lines on screen, so long output stays fast.

use gpui_kit::{
    App, AppContext, Context, Entity, HighlightStyle, IntoElement, Styled, Window,
    component::{
        Sizable, Size,
        input::{TextDecoration, Textarea, TextareaState},
    },
    relative,
};

use super::state::{LEFT_OUT, Verdict, verdicts};
use crate::theme::{TextStyles, Theme, colors, tokens::scaled};

/// Far below the end. The text area stops at its end.
const END: f64 = -1e12;

pub struct OutputText {
    area: Entity<TextareaState>,
    /// What is in the text area.
    pub text: String,
    pub line_count: usize,
    pub wraps: bool,
    is_dark: bool,
}

impl OutputText {
    pub fn new<T>(window: &mut Window, cx: &mut Context<T>) -> Self {
        let area = cx.new(|cx| TextareaState::new(window, cx));
        Self { area, text: String::new(), line_count: 0, wraps: true, is_dark: false }
    }

    pub fn toggle_wrap(&mut self, window: &mut Window, cx: &mut App) {
        self.wraps = !self.wraps;
        let wraps = self.wraps;
        self.area.update(cx, |area, cx| area.set_soft_wrap(wraps, window, cx));
    }

    /// Shows another command's output from its start, or from its end.
    pub fn show(&mut self, text: String, at_end: bool, window: &mut Window, cx: &mut App) {
        self.area.update(cx, |area, cx| {
            area.set_value(text.clone(), window, cx);
            if at_end {
                area.set_scroll_y_f64(END, cx);
            }
        });
        self.take(text, cx);
    }

    /// Shows more of the same output. It follows the end, unless the user scrolled up to read.
    pub fn follow(&mut self, text: String, window: &mut Window, cx: &mut App) {
        if text == self.text {
            return;
        }
        let added = text.strip_prefix(self.text.as_str()).map(str::to_owned);
        self.area.update(cx, |area, cx| {
            let (scroll, selected) = (area.scroll_y_f64(), area.selected_range());
            let hidden_below =
                area.content_height_f64() + scroll - f64::from(area.input_bounds().size.height);
            let line = area.line_height().map_or(0.0, f64::from);
            let was_at_end = hidden_below <= line;
            match added {
                Some(added) => {
                    let end = area.text().len();
                    area.set_selected_range(end..end, cx);
                    area.insert(added, window, cx);
                    area.set_selected_range(selected, cx);
                }
                None => area.set_value(text.clone(), window, cx),
            }
            area.set_scroll_y_f64(if was_at_end { END } else { scroll }, cx);
        });
        self.take(text, cx);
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

    fn take(&mut self, text: String, cx: &mut App) {
        self.line_count = text.lines().count();
        self.text = text;
        self.mark(cx);
    }

    /// Colours the words that say how something went.
    fn mark(&self, cx: &mut App) {
        let colors = colors(cx);
        let (good, bad, quiet) = (colors.done_text, colors.stop_text, colors.secondary);
        let mark = |range, color| {
            TextDecoration::new(range, HighlightStyle { color: Some(color), ..HighlightStyle::default() })
        };
        let left_out = self.text.find(LEFT_OUT).map(|start| mark(start..start + LEFT_OUT.len(), quiet));
        let verdicts = verdicts(&self.text)
            .into_iter()
            .map(|(range, verdict)| mark(range, if verdict == Verdict::Good { good } else { bad }));
        let marks = verdicts.chain(left_out).collect();
        self.area.update(cx, |area, cx| area.set_decorations(marks, cx));
    }

    pub fn element(&mut self, cx: &mut App) -> impl IntoElement + use<> {
        let is_dark = cx.global::<Theme>().is_dark;
        if std::mem::replace(&mut self.is_dark, is_dark) != is_dark {
            self.mark(cx);
        }
        Textarea::new(&self.area)
            .readonly(true)
            .appearance(false)
            .bordered(false)
            .with_size(Size::Medium)
            .h(relative(1.0))
            .text_code()
            .line_height(scaled(19.75))
    }
}
