//! Tables in replies: a wide one scrolls sideways, and its buttons copy it as Markdown or as CSV.

use std::time::Duration;

use gpui_kit::{
    App, ClipboardItem, IntoElement, Overflow, SharedString, StyleRefinement, Window,
    component::text::TableData, div, prelude::*, px,
};

use super::REPLY;
use crate::theme::{colors, radius, tokens::scaled};

const COPIED_TIME: Duration = Duration::from_millis(1500);

/// A table keeps the width of its columns and scrolls sideways when the chat is narrower.
pub fn style() -> StyleRefinement {
    let mut style = StyleRefinement::default();
    style.overflow.x = Some(Overflow::Scroll);
    style
}

/// The two copy buttons below a table. They are shown while the mouse is over the reply.
#[derive(IntoElement)]
pub struct TableActions {
    markdown: SharedString,
    csv: SharedString,
}

impl TableActions {
    pub fn of(table: &TableData) -> Self {
        Self { markdown: table.markdown.clone().into(), csv: csv(table).into() }
    }
}

impl RenderOnce for TableActions {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div()
            .flex()
            .gap(px(4.0))
            .invisible()
            .group_hover(REPLY, |actions| actions.visible())
            .debug_selector(|| "table-actions".into())
            .child(CopyButton { id: "copy-markdown", label: "Copy as Markdown", text: self.markdown })
            .child(CopyButton { id: "copy-csv", label: "Copy as CSV", text: self.csv })
    }
}

#[derive(IntoElement)]
struct CopyButton {
    id: &'static str,
    label: &'static str,
    text: SharedString,
}

impl RenderOnce for CopyButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let is_copied =
            window.use_keyed_state(SharedString::from(format!("{}-copied", self.id)), cx, |_, _| false);
        let colors = colors(cx);
        let (hovered, pressed) = (colors.fill, colors.line);
        let label = if *is_copied.read(cx) { "Copied" } else { self.label };
        let text = self.text;
        div()
            .id(self.id)
            .h(px(22.0))
            .px(px(6.0))
            .flex()
            .items_center()
            .rounded(radius::ROW)
            .text_size(scaled(12.0))
            .line_height(scaled(16.0))
            .text_color(colors.secondary)
            .cursor_pointer()
            .hover(move |button| button.bg(hovered))
            .active(move |button| button.bg(pressed))
            .child(label)
            .on_click(move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
                is_copied.update(cx, |is_copied, cx| {
                    *is_copied = true;
                    cx.notify();
                });
                let is_copied = is_copied.downgrade();
                cx.spawn(async move |cx| {
                    cx.background_executor().timer(COPIED_TIME).await;
                    let _ = is_copied.update(cx, |is_copied, cx| {
                        *is_copied = false;
                        cx.notify();
                    });
                })
                .detach();
            })
    }
}

/// The table as comma-separated values, the header first. A cell with a comma, a quote or a line break
/// is quoted.
pub fn csv(table: &TableData) -> String {
    let field = |cell: &String| match cell.contains([',', '"', '\n', '\r']) {
        true => format!("\"{}\"", cell.replace('"', "\"\"")),
        false => cell.clone(),
    };
    let line = |row: &Vec<String>| row.iter().map(field).collect::<Vec<_>>().join(",");
    std::iter::once(&table.headers).chain(&table.rows).map(line).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_becomes_csv_with_quotes_where_needed() {
        let table = TableData {
            headers: vec!["Model".into(), "Input".into()],
            rows: vec![vec!["opus".into(), "$15".into()], vec!["a, \"b\"".into(), "$3".into()]],
            ..TableData::default()
        };
        assert_eq!(csv(&table), "Model,Input\nopus,$15\n\"a, \"\"b\"\"\",$3");
    }
}
