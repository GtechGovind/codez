use gpui_kit::{
    App, FontWeight, IntoElement, SharedString, TextRun, Window, canvas, font, point, prelude::*, px, size,
};

use crate::theme::{
    colors,
    tokens::{FONT, scaled},
};

/// Large text on one line, with its letters closer together. GPUI has no letter spacing, so the letters
/// are placed here. `spacing` is a part of the text size, such as -0.02.
#[derive(IntoElement)]
pub struct Title {
    text: SharedString,
    size: f32,
    weight: FontWeight,
    spacing: f32,
}

pub fn title(text: impl Into<SharedString>, size: f32, weight: FontWeight, spacing: f32) -> Title {
    Title { text: text.into(), size, weight, spacing }
}

impl RenderOnce for Title {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let font_size = scaled(self.size).to_pixels(window.rem_size());
        let spacing = font_size * self.spacing;
        let color = colors(cx).ink;
        let mut font = font(FONT);
        font.weight = self.weight;
        let run = TextRun {
            len: self.text.len(),
            font,
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = window.text_system().shape_line(self.text.clone(), font_size, &[run], None);
        let letters = self.text.chars().count() as f32;
        let room = size((line.width + spacing * letters).max(px(0.0)), (font_size * 1.21).ceil());
        canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                // The middle of the line, as CSS places it.
                let top = (bounds.size.height - line.ascent - line.descent) / 2.0;
                let start = bounds.origin + point(px(0.0), top + line.ascent);
                let glyphs =
                    line.runs.iter().flat_map(|run| run.glyphs.iter().map(|glyph| (run.font_id, glyph)));
                for (index, (font, glyph)) in glyphs.enumerate() {
                    let at = start + glyph.position + point(spacing * index as f32, px(0.0));
                    // A letter that cannot be drawn is left out, as GPUI does.
                    let _ = window.paint_glyph(at, font, glyph.id, font_size, color);
                }
            },
        )
        .flex_none()
        .w(room.width)
        .h(room.height)
    }
}
