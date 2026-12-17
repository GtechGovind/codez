use gpui_kit::{Div, FontWeight, div, prelude::*, px, white};

use crate::theme::tokens::{hex, scaled, tile};

/// The colour tile of a folder, with its first letter. `order` is the place of the folder among all
/// folders, and gives the colour.
pub fn letter_tile(name: &str, order: usize, size: f32) -> Div {
    let letter: String = name.chars().next().into_iter().flat_map(char::to_uppercase).collect();
    color_tile(tile::FOLDERS[order % tile::FOLDERS.len()], size)
        .text_size(scaled(size * 0.59))
        .font_weight(FontWeight::BOLD)
        .text_color(white())
        .child(letter)
}

/// A small rounded square, for a letter or an icon.
pub fn color_tile(color: u32, size: f32) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(size))
        .rounded(px(size * 0.3))
        .bg(hex(color))
}
