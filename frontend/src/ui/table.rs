use gpui_kit::{App, Div, FontWeight, div, prelude::*, px};

use crate::theme::{TextStyles, colors, tokens::scaled};

/// Rows with a line below each, and quiet names of the columns above them. Each row is a list of cells
/// that have their own widths.
pub fn table(head: Vec<Div>, rows: impl IntoIterator<Item = Vec<Div>>, cx: &App) -> Div {
    let colors = colors(cx);
    let (line, secondary) = (colors.line, colors.secondary);
    let hovered = colors.fill.opacity(0.5);
    let row = |cells: Vec<Div>| {
        let row = div().flex().flex_none().items_center().h(px(41.0));
        row.border_b_1().border_color(line).children(cells)
    };
    let head = row(head).text_size(scaled(13.0)).font_weight(FontWeight::MEDIUM).text_color(secondary);
    div()
        .flex()
        .flex_col()
        .text_body()
        .child(head)
        .children(rows.into_iter().map(|cells| row(cells).hover(move |row| row.bg(hovered))))
}
