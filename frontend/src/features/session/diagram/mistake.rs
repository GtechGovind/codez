//! A diagram that could not be drawn says why: the message of merman, the line it means, and its code.

use std::ops::RangeInclusive;

use gpui_kit::{
    App, ClipboardItem, Div, ElementId, FontWeight, IntoElement, SharedString, Window, div, prelude::*, px,
};

use super::drawing::{Kind, Mistake};
use crate::{
    theme::{TextStyles, colors, radius, tokens::scaled},
    ui,
};

/// The card in place of the diagram.
#[derive(IntoElement)]
pub struct MistakeCard {
    id: ElementId,
    kind: Kind,
    source: SharedString,
    mistake: Mistake,
}

impl MistakeCard {
    pub fn new(id: ElementId, kind: Kind, source: SharedString, mistake: Mistake) -> Self {
        Self { id, kind, source, mistake }
    }
}

/// Which lines of the source the card shows: the bad one and the one before, or all of them. Counted
/// from 1. `None` for none.
pub fn shown_lines(line_count: usize, bad: Option<usize>, shows_all: bool) -> Option<RangeInclusive<usize>> {
    let last = line_count.max(1);
    match (shows_all, bad) {
        (true, _) => Some(1..=last),
        (false, Some(bad)) => {
            let bad = bad.clamp(1, last);
            Some(bad.saturating_sub(1).max(1)..=bad)
        }
        (false, None) => None,
    }
}

impl RenderOnce for MistakeCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let shows_all = window.use_keyed_state((self.id.clone(), "show-code"), cx, |_, _| false);
        let colors = colors(cx).clone();
        let lines: Vec<&str> = self.source.lines().collect();
        let bad = self.mistake.line.map(|line| line.clamp(1, lines.len().max(1)));
        let range = shown_lines(lines.len(), bad, *shows_all.read(cx));
        let width = range.as_ref().map_or(1, |range| range.end().to_string().len());
        let rows = range.clone().into_iter().flatten().map(|number| {
            let text = lines.get(number - 1).copied().unwrap_or_default();
            let is_bad = Some(number) == bad;
            div()
                .flex()
                .gap(px(12.0))
                .px(px(8.0))
                .rounded(px(3.0))
                .text_color(if is_bad { colors.ink } else { colors.secondary })
                .when(is_bad, |row| row.bg(colors.stop.opacity(0.15)))
                .child(div().flex_none().text_color(colors.quiet).child(format!("{number:>width$}")))
                .child(div().min_w_0().child(SharedString::from(text.to_owned())))
        });
        let excerpt = range.is_some().then(|| {
            div()
                .flex()
                .flex_col()
                .py(px(6.0))
                .px(px(4.0))
                .rounded(px(6.0))
                .bg(colors.fill)
                .text_code()
                .children(rows)
        });
        let title = match self.kind {
            Kind::Mermaid => "Diagram could not be drawn",
            Kind::Svg => "Picture could not be drawn",
        };
        let sign = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(16.0))
            .rounded(radius::PILL)
            .bg(colors.stop.opacity(0.25))
            .text_size(scaled(11.0))
            .font_weight(FontWeight::BOLD)
            .text_color(colors.stop_text)
            .child("!");
        let header = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(sign)
            .child(div().text_ui().font_weight(FontWeight::SEMIBOLD).text_color(colors.ink).child(title));
        let message = div().text_code().text_color(colors.stop_text).child(self.mistake.text());
        div()
            .id(self.id)
            .flex()
            .flex_col()
            .gap(px(10.0))
            .w_full()
            .p(px(14.0))
            .rounded(radius::GROUP)
            .border_1()
            .border_color(colors.line)
            .bg(colors.card)
            .child(div().flex().flex_col().gap(px(6.0)).child(header).child(message))
            .children(excerpt)
            .child(links(shows_all, self.mistake.text(), cx))
    }
}

/// Show code ▾ · Copy error
fn links(shows_all: gpui_kit::Entity<bool>, error: String, cx: &App) -> Div {
    let colors = colors(cx);
    let (secondary, ink) = (colors.secondary, colors.ink);
    let link = |id: &'static str, label: &'static str| {
        div()
            .id(id)
            .cursor_pointer()
            .text_color(secondary)
            .hover(move |link| link.text_color(ink))
            .child(label)
    };
    let label = if *shows_all.read(cx) { "Hide code ▴" } else { "Show code ▾" };
    let toggle =
        link("show-code", label).debug_selector(|| "diagram-show-code".into()).on_click(move |_, _, cx| {
            shows_all.update(cx, |shows_all, cx| {
                *shows_all = !*shows_all;
                cx.notify();
            })
        });
    let copy = link("copy-error", "Copy error")
        .tooltip(ui::tooltip("Copy the message and the line"))
        .on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(error.clone())));
    div()
        .flex()
        .items_center()
        .gap(px(10.0))
        .text_size(scaled(12.0))
        .child(toggle)
        .child(div().text_color(colors.quiet).child("·"))
        .child(copy)
}

#[cfg(test)]
mod tests {
    use super::shown_lines;

    #[test]
    fn the_bad_line_shows_with_the_one_before() {
        assert_eq!(shown_lines(5, Some(3), false), Some(2..=3));
        assert_eq!(shown_lines(5, Some(1), false), Some(1..=1));
        assert_eq!(shown_lines(5, Some(9), false), Some(4..=5));
        assert_eq!(shown_lines(5, None, false), None);
        assert_eq!(shown_lines(5, None, true), Some(1..=5));
    }
}
