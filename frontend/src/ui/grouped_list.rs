use gpui_kit::{AnyElement, App, Div, SharedString, div, prelude::*, px};

use crate::theme::{TextStyles, colors, radius, tokens::scaled};

/// From the edge of a group to what is in it.
pub const ROW_PADDING: f32 = 20.0;

/// Rows on one quiet background with lines between them, as in Apple's settings.
pub fn group(rows: Vec<AnyElement>, cx: &App) -> Div {
    let line = colors(cx).line;
    let rows = rows
        .into_iter()
        .enumerate()
        .map(|(index, row)| div().when(index > 0, |row| row.border_t_1().border_color(line)).child(row));
    div().flex().flex_col().rounded(radius::GROUP).bg(colors(cx).group).children(rows)
}

/// One row: what it is on the left, its control on the right.
pub fn row(text: impl IntoElement, control: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(24.0))
        .min_h(px(60.0))
        .px(px(ROW_PADDING))
        .py(px(14.0))
        .text_body()
        .line_height(scaled(20.0))
        .child(text)
        .child(control)
}

/// The left side of a row: a title, and a smaller line below it.
pub fn row_text(title: impl Into<SharedString>, detail: Option<SharedString>, cx: &App) -> Div {
    let secondary = colors(cx).secondary;
    let detail = detail.map(|detail| div().text_caption().text_color(secondary).child(detail));
    div().flex().flex_col().min_w_0().child(title.into()).children(detail)
}
