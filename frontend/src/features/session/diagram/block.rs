//! A ` ```mermaid ` or ` ```svg ` block of a reply: a light placeholder while it is drawn, the drawing, or
//! the card that says why it could not be drawn. While the reply is written, the last version that could
//! be drawn stays, with a small "Drawing…".

use std::sync::Arc;

use gpui_kit::{App, ElementId, IntoElement, Window, div, prelude::*, px};

use super::{
    drawing::{Diagram, Drawing, Kind, Slot},
    mistake::MistakeCard,
    viewer::DiagramBlock,
};
use crate::{
    theme::{colors, radius, tokens::scaled},
    ui,
};

/// Its height while it is drawn the first time.
const PLACEHOLDER: f32 = 96.0;

#[derive(IntoElement)]
pub struct DrawingBlock {
    id: ElementId,
    /// `None` while not even one line is written.
    slot: Option<Arc<Slot>>,
    /// The block is closed: its reply wrote all of it.
    is_whole: bool,
}

impl DrawingBlock {
    pub fn new(id: ElementId, slot: Option<Arc<Slot>>, is_whole: bool) -> Self {
        Self { id, slot, is_whole }
    }
}

impl RenderOnce for DrawingBlock {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let last = window.use_keyed_state((self.id.clone(), "last-drawn"), cx, |_, _| None::<Diagram>);
        let drawing = match &self.slot {
            Some(slot) => {
                slot.start(window, cx);
                slot.drawing()
            }
            None => Drawing::Waiting,
        };
        let title = match self.slot.as_ref().map(|slot| slot.kind()) {
            Some(Kind::Svg) => "Picture",
            _ => "Diagram",
        };
        match drawing {
            Drawing::Drawn(diagram) => {
                let is_new =
                    last.read(cx).as_ref().is_none_or(|last| !Arc::ptr_eq(&last.light, &diagram.light));
                if is_new {
                    last.update(cx, |last, _| *last = Some(diagram.clone()));
                }
                DiagramBlock::new(self.id, diagram, title).drawing(!self.is_whole).into_any_element()
            }
            Drawing::Failed(mistake) if self.is_whole => {
                let slot = self.slot.as_ref().expect("only a drawn source fails");
                MistakeCard::new(self.id, slot.kind(), slot.source().clone(), mistake).into_any_element()
            }
            _ => match last.read(cx).clone() {
                Some(diagram) => DiagramBlock::new(self.id, diagram, title).drawing(true).into_any_element(),
                None => placeholder(cx).into_any_element(),
            },
        }
    }
}

/// A light box with "Drawing…", until the first drawing is there.
fn placeholder(cx: &App) -> impl IntoElement {
    let colors = colors(cx);
    div()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .w_full()
        .h(px(PLACEHOLDER))
        .rounded(radius::GROUP)
        .border_1()
        .border_color(colors.line)
        .bg(colors.fill.opacity(0.5))
        .text_size(scaled(12.0))
        .text_color(colors.quiet)
        .child(ui::spinner("diagram-placeholder", 12.0, colors.quiet))
        .child("Drawing…")
}
