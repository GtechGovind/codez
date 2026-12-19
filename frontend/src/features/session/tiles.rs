//! How attachments look: picture tiles and chips, in the composer and in a sent message.

use std::sync::Arc;

use gpui_kit::{
    App, Div, ElementId, Hsla, ImageSource, ObjectFit, SharedString, Stateful, div, img, prelude::*, px,
};

use super::attachments::{Kind, PictureSource, Shown};
use crate::{
    theme::{colors, radius, tokens::scaled},
    ui::{self, IconName, icon},
};

/// The side of a picture tile in the composer.
pub const TILE: f32 = 56.0;
/// The longest side of a picture in the chat.
const SENT_PICTURE: f32 = 200.0;
/// The shortest side of a picture in the chat, so a tiny one can still be seen and clicked.
const SMALLEST_PICTURE: f32 = 40.0;

pub fn kind_icon(kind: Kind) -> IconName {
    match kind {
        Kind::Picture => IconName::Image,
        Kind::File => IconName::File,
        Kind::Folder => IconName::Folder,
        Kind::Pdf => IconName::File,
        Kind::Paste => IconName::Lines,
        Kind::Page => IconName::Globe,
    }
}

pub fn source(picture: &PictureSource) -> ImageSource {
    match picture {
        PictureSource::File(path) => ImageSource::from(path.clone()),
        PictureSource::Image(image) => ImageSource::from(Arc::clone(image)),
    }
}

/// A small picture, cut to a square.
pub fn picture_tile(id: impl Into<ElementId>, picture: ImageSource, cx: &App) -> Stateful<Div> {
    // The picture is rounded too: the frame's clip is square.
    let picture = img(picture).size_full().rounded(px(9.0)).object_fit(ObjectFit::Cover);
    div()
        .id(id)
        .relative()
        .flex_none()
        .size(px(TILE))
        .rounded(px(10.0))
        .overflow_hidden()
        .border_1()
        .border_color(colors(cx).line)
        .bg(colors(cx).fill)
        .child(picture)
}

/// A file, folder, PDF, pasted text or page. `failed` draws it in red.
pub fn chip(
    id: impl Into<ElementId>,
    kind: Kind,
    label: SharedString,
    failed: bool,
    cx: &App,
) -> Stateful<Div> {
    let colors = colors(cx);
    let (text, line): (Hsla, Hsla) =
        if failed { (colors.stop_text, colors.stop) } else { (colors.ink, colors.line) };
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.0))
        .max_w(px(280.0))
        .h(px(28.0))
        .pl(px(9.0))
        .pr(px(10.0))
        .rounded(radius::PILL)
        .border_1()
        .border_color(line)
        .bg(colors.card)
        .text_size(scaled(12.5))
        .text_color(text)
        .child(icon(kind_icon(kind), 14.0, if failed { text } else { colors.secondary }))
        // The end of a path names the file, so the start is cut.
        .child(div().min_w_0().truncate().text_ellipsis_start().child(label))
}

/// The attachments of a sent message, on the right like the message. `on_file` opens a file chip.
pub fn sent_row(
    entry: usize,
    shown: &[Shown],
    on_file: impl Fn(String, &mut App) + Clone + 'static,
    cx: &App,
) -> Div {
    let items = shown.iter().enumerate().map(|(index, shown)| match shown {
        Shown::Picture(picture, size) => {
            // Sized to the picture, so a wide or tall one shows whole, without empty bands.
            let (width, height) = match *size {
                Some((width, height)) if width > 0 && height > 0 => {
                    let scale = (SENT_PICTURE / width.max(height) as f32).min(1.0);
                    let side = |side: u32| (side as f32 * scale).max(SMALLEST_PICTURE);
                    (side(width), side(height))
                }
                _ => (SENT_PICTURE, SENT_PICTURE * 0.75),
            };
            let file = match picture {
                PictureSource::File(file) => Some(file.clone()),
                PictureSource::Image(_) => None,
            };
            let hovered = colors(cx).secondary;
            div()
                .id(("sent-picture", entry * 100 + index))
                .flex_none()
                .w(px(width))
                .h(px(height))
                .rounded(px(12.0))
                .border_1()
                .border_color(colors(cx).line)
                .bg(colors(cx).fill)
                .child(img(source(picture)).size_full().rounded(px(11.0)).object_fit(ObjectFit::Contain))
                .when_some(file, |frame, file| {
                    frame
                        .cursor_pointer()
                        .hover(move |frame| frame.border_color(hovered))
                        .tooltip(ui::tooltip("Open"))
                        .on_click(move |_, _, cx| cx.open_with_system(&file))
                })
                .into_any_element()
        }
        Shown::Chip { kind, label, path } => {
            let chip = chip(("sent-chip", entry * 100 + index), *kind, label.clone().into(), false, cx);
            match path.clone() {
                Some(path) => {
                    let on_file = on_file.clone();
                    let hovered = colors(cx).fill;
                    chip.cursor_pointer()
                        .hover(move |chip| chip.bg(hovered))
                        .on_click(move |_, _, cx| on_file(path.clone(), cx))
                        .into_any_element()
                }
                None => chip.into_any_element(),
            }
        }
    });
    let items = div()
        .flex()
        .flex_wrap()
        .items_end()
        .justify_end()
        .gap(px(6.0))
        .max_w(gpui_kit::relative(0.8))
        .children(items);
    div().flex().justify_end().w_full().child(items)
}
