//! GitHub callouts in replies: `> [!NOTE]`, `[!TIP]`, `[!IMPORTANT]`, `[!WARNING]` and `[!CAUTION]` are cards
//! with a coloured bar and a title. Their text stays part of the reply, so a selection goes through them.

use gpui_kit::{
    App, Div, FontWeight, Hsla, Window, component::text::MarkdownExtensions, div, prelude::*, px,
};

use crate::{
    theme::{Colors, colors, tokens::scaled},
    ui::{IconName, icon},
};

#[derive(Clone, Copy)]
enum Kind {
    Note,
    Tip,
    Important,
    Warning,
    Caution,
}

impl Kind {
    const ALL: [Kind; 5] = [Kind::Note, Kind::Tip, Kind::Important, Kind::Warning, Kind::Caution];

    /// What follows `[!` in the Markdown. Any case matches.
    fn name(self) -> &'static str {
        match self {
            Kind::Note => "note",
            Kind::Tip => "tip",
            Kind::Important => "important",
            Kind::Warning => "warning",
            Kind::Caution => "caution",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Kind::Note => "Note",
            Kind::Tip => "Tip",
            Kind::Important => "Important",
            Kind::Warning => "Warning",
            Kind::Caution => "Caution",
        }
    }

    /// The colour of the bar, and the one of the title, which is readable as text.
    fn colors(self, colors: &Colors) -> (Hsla, Hsla) {
        match self {
            Kind::Note => (colors.accent, colors.accent),
            Kind::Tip => (colors.done, colors.done_text),
            Kind::Important => (colors.purple, colors.purple),
            Kind::Warning => (colors.working, colors.working_text),
            Kind::Caution => (colors.stop, colors.stop_text),
        }
    }

    fn sign(self, color: Hsla) -> Div {
        let sign = div().flex_none().flex().items_center().justify_center().size(scaled(14.0));
        match self {
            // An "i" in a ring.
            Kind::Note => sign
                .rounded_full()
                .border(px(1.5))
                .border_color(color)
                .text_size(scaled(9.5))
                .line_height(scaled(9.5))
                .font_weight(FontWeight::BOLD)
                .text_color(color)
                .child("i"),
            Kind::Tip => sign.child(icon(IconName::Sparkle, 14.0, color)),
            Kind::Important => sign.child(icon(IconName::Bolt, 14.0, color)),
            Kind::Warning | Kind::Caution => sign.child(icon(IconName::CircleAlert, 14.0, color)),
        }
    }

    /// The card around the text of the callout.
    fn card(self, cx: &App) -> Div {
        let colors = colors(cx);
        let (bar, title) = self.colors(colors);
        let heading = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .mb(px(2.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(title)
            .child(self.sign(title))
            .child(self.title());
        div()
            .flex()
            .flex_col()
            .pl(px(12.0))
            .pr(px(14.0))
            .py(px(8.0))
            .border_l(px(3.0))
            .border_color(bar)
            .rounded_r(px(6.0))
            .bg(bar.opacity(0.07))
            .debug_selector(move || format!("callout-{}", self.name()))
            .child(heading)
    }
}

/// Adds the five kinds of callouts.
pub fn add(extensions: MarkdownExtensions) -> MarkdownExtensions {
    Kind::ALL.into_iter().fold(extensions, |extensions, kind| {
        extensions.block_surface(kind.name(), move |_: &mut Window, cx: &mut App| kind.card(cx))
    })
}
