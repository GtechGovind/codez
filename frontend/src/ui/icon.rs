use gpui_kit::{
    Animation, AnimationExt, App, Hsla, Pixels, Svg, Transformation, div, percentage, prelude::*, px, svg,
    white,
};

pub use gpui_kit::assets::IconName;

use crate::{
    assets::LOGO,
    theme::{colors, motion},
};

/// A Lucide icon.
pub fn icon(name: IconName, size: f32, color: Hsla) -> Svg {
    svg().flex_none().size(px(size)).path(name.path()).text_color(color)
}

/// The white mark on its coral tile.
pub fn logo(size: Pixels, cx: &App) -> impl IntoElement {
    let tile = div().flex().flex_none().items_center().justify_center().size(size).rounded(size * 0.28);
    tile.bg(colors(cx).ember).child(svg().size(size * 0.66).path(LOGO).text_color(white()))
}

/// Turns until the work is done.
pub fn spinner(id: &'static str, size: f32, color: Hsla) -> impl IntoElement {
    let turn = Animation::new(motion::SPIN).repeat_synced();
    icon(IconName::LoaderCircle, size, color)
        .with_animation(id, turn, |icon, t| icon.with_transformation(Transformation::rotate(percentage(t))))
}
