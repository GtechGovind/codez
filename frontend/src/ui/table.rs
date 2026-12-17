use std::iter;

use gpui_kit::{App, Div, FontWeight, div, prelude::*, px};

use super::{ROW_PADDING, group};
use crate::theme::{TextStyles, colors, radius, tokens::scaled};

/// Rows like those of a group, below quiet names of the columns. Each row is a list of cells that have
/// their own widths.
pub fn table(head: Vec<Div>, rows: impl IntoIterator<Item = Vec<Div>>, cx: &App) -> Div {
    let colors = colors(cx);
    let hovered = colors.fill.opacity(0.5);
    let row = |cells: Vec<Div>| div().flex().items_center().h(px(44.0)).px(px(ROW_PADDING)).children(cells);
    let head = row(head).text_size(scaled(13.0)).font_weight(FontWeight::MEDIUM).text_color(colors.secondary);
    let mut rows = rows.into_iter().peekable();
    let rows = iter::from_fn(|| {
        let row = row(rows.next()?).hover(move |row| row.bg(hovered));
        // The colour of the last row ends with the corners of the group.
        Some(row.when(rows.peek().is_none(), |row| row.rounded_b(radius::GROUP)).into_any_element())
    });
    group(iter::once(head.into_any_element()).chain(rows).collect(), cx).text_body()
}
