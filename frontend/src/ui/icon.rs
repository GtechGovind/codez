use std::borrow::Cow;

use gpui_kit::{
    Animation, AnimationExt, App, Bounds, ElementId, Hsla, IntoElement, Pixels, SharedString, Svg,
    Transformation, TransformationMatrix, Window, div, percentage, prelude::*, svg, white,
};

use crate::theme::{colors, motion};

/// Our icons are drawn here, as on the canvas, and not in files: a name, the width of its lines, and
/// what is inside the `<svg>` of 24 by 24.
macro_rules! icons {
    ($($name:ident, $line:literal, $drawing:literal;)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum IconName { $($name),* }

        impl IconName {
            const ALL: &[Self] = &[$(Self::$name),*];

            fn drawing(self) -> (&'static str, f32, &'static str) {
                match self { $(Self::$name => (stringify!($name), $line, $drawing)),* }
            }
        }
    };
}

icons! {
    Activity, 1.8, r#"<path d="M3 12h4l3-8 4 16 3-8h4"/>"#;
    Archive, 1.8, r#"<path d="M3 4h18v5H3zM5 9v11h14V9M10 13h4"/>"#;
    ArrowDown, 1.8, r#"<path d="M12 5v14M6 13l6 6 6-6"/>"#;
    ArrowUp, 2.0, r#"<path d="M12 19V5M6 11l6-6 6 6"/>"#;
    Bars, 2.2, r#"<path d="M5 19v-3M10 19v-6M15 19V9M20 19V5"/>"#;
    Bolt, 1.9, r#"<path d="M13 3 5 14h6l-1 7 8-11h-6z"/>"#;
    Chat, 1.8, r#"<path d="M4 5h16v12H9l-5 4z"/>"#;
    Check, 2.4, r#"<path d="m5 12 5 5 9-10"/>"#;
    ChevronDown, 2.4, r#"<path d="m6 9 6 6 6-6"/>"#;
    ChevronLeft, 2.0, r#"<path d="m15 6-6 6 6 6"/>"#;
    ChevronRight, 2.4, r#"<path d="m9 6 6 6-6 6"/>"#;
    ChevronUp, 2.4, r#"<path d="m6 15 6-6 6 6"/>"#;
    Chip, 2.4, r#"<rect x="7" y="7" width="10" height="10" rx="2"/><path d="M10 3v3M14 3v3M10 18v3M14 18v3M3 10h3M3 14h3M18 10h3M18 14h3"/>"#;
    CircleAlert, 1.8, r#"<circle cx="12" cy="12" r="9"/><path d="M12 7.5v5M12 16h.01"/>"#;
    CircleCheck, 2.0, r#"<circle cx="12" cy="12" r="9"/><path d="m8.5 12.2 2.4 2.4 4.8-5"/>"#;
    CircleHelp, 1.8, r#"<circle cx="12" cy="12" r="9"/><path d="M9.4 9.3a2.7 2.7 0 0 1 5.2 1c0 1.8-2.6 2.2-2.6 3.7M12 17h.01"/>"#;
    CirclePlus, 1.8, r#"<circle cx="12" cy="12" r="9"/><path d="M8 12h8M12 8v8"/>"#;
    Close, 1.8, r#"<path d="M6 6l12 12M18 6 6 18"/>"#;
    Contrast, 2.4, r#"<circle cx="12" cy="12" r="8"/><path d="M12 4a8 8 0 0 1 0 16z" fill="black"/>"#;
    Copy, 1.8, r#"<rect x="8" y="8" width="13" height="13" rx="2.5"/><path d="M16 8V5a2 2 0 0 0-2-2H5a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2h3"/>"#;
    Database, 2.4, r#"<ellipse cx="12" cy="6" rx="7" ry="3"/><path d="M5 6v12c0 1.7 3.1 3 7 3s7-1.3 7-3V6M5 12c0 1.7 3.1 3 7 3s7-1.3 7-3"/>"#;
    Dollar, 1.9, r#"<circle cx="12" cy="12" r="8.5"/><path d="M14.8 9.2c-.6-.9-1.6-1.2-2.8-1.2-1.6 0-2.7.8-2.7 2s1 1.7 2.7 2 2.8.8 2.8 2-1.2 2-2.8 2c-1.3 0-2.4-.4-3-1.3M12 6.5v11"/>"#;
    Edit, 1.9, r#"<path d="M4 20h4L19 9l-4-4L4 16z"/><path d="m13 7 4 4"/>"#;
    Effort, 2.6, r#"<path d="M5 20v-2M12 20v-6M19 20V9"/>"#;
    Ellipsis, 0.0, r#"<circle cx="5" cy="12" r="1.8" fill="black"/><circle cx="12" cy="12" r="1.8" fill="black"/><circle cx="19" cy="12" r="1.8" fill="black"/>"#;
    File, 1.9, r#"<path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z"/><path d="M14 3v5h5"/>"#;
    FilePlus, 1.9, r#"<path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z"/><path d="M12 11v6M9 14h6"/>"#;
    Fold, 1.8, r#"<path d="M4 12h16M12 3v5M9 5.5 12 8.5l3-3M12 21v-5M9 18.5l3-3 3 3"/>"#;
    Folder, 1.8, r#"<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>"#;
    FolderX, 1.8, r#"<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/><path d="M10 11l4 4M14 11l-4 4"/>"#;
    Globe, 1.8, r#"<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3c2.4 2.5 3.6 5.5 3.6 9s-1.2 6.5-3.6 9c-2.4-2.5-3.6-5.5-3.6-9S9.6 5.5 12 3z"/>"#;
    Gear, 1.8, r#"<circle cx="12" cy="12" r="3"/><path d="M12 3v3M12 18v3M3 12h3M18 12h3M5.6 5.6l2.2 2.2M16.2 16.2l2.2 2.2M5.6 18.4l2.2-2.2M16.2 7.8l2.2-2.2"/>"#;
    Image, 1.8, r#"<rect x="3" y="4" width="18" height="16" rx="3"/><circle cx="9" cy="10" r="1.8"/><path d="m21 16-5-5-9 9"/>"#;
    Key, 2.4, r#"<circle cx="8" cy="15" r="4"/><path d="m11 12 9-9M17 6l3 3"/>"#;
    Keyboard, 2.4, r#"<rect x="3" y="6" width="18" height="12" rx="2.5"/><path d="M7 10h.01M11 10h.01M15 10h.01M7 14h10"/>"#;
    Minus, 2.0, r#"<path d="M5 12h14"/>"#;
    Paperclip, 1.8, r#"<path d="m20 11.5-8.2 8.2a5 5 0 0 1-7.1-7.1l8.6-8.6a3.4 3.4 0 0 1 4.8 4.8l-8.5 8.5a1.7 1.7 0 0 1-2.4-2.4l7.8-7.8"/>"#;
    Lines, 2.0, r#"<path d="M4 6h16M4 12h10M4 18h7"/>"#;
    Maximize, 1.9, r#"<path d="M15 4h5v5M9 20H4v-5M20 4l-6 6M4 20l6-6"/>"#;
    Menu, 2.0, r#"<path d="M4 7h16M4 12h16M4 17h16"/>"#;
    PanelLeft, 1.8, r#"<rect x="3" y="4" width="18" height="16" rx="3"/><path d="M9 4v16"/>"#;
    PanelRight, 1.8, r#"<rect x="3" y="4" width="18" height="16" rx="3"/><path d="M15 4v16"/>"#;
    PanelRightOpen, 1.8, r#"<rect x="3" y="4" width="18" height="16" rx="3"/><path d="M15 4h3a3 3 0 0 1 3 3v10a3 3 0 0 1-3 3h-3z" fill="black"/>"#;
    Pen, 1.8, r#"<path d="M12 20h9"/><path d="M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4z"/>"#;
    Person, 1.9, r#"<circle cx="12" cy="8" r="4"/><path d="M4.5 20c1-4 4-5.5 7.5-5.5s6.5 1.5 7.5 5.5"/>"#;
    Pin, 2.0, r#"<path d="M12 17v5M9 10.8a2 2 0 0 1-1.1 1.8l-1.8.9A2 2 0 0 0 5 15.2V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.8a2 2 0 0 0-1.1-1.8l-1.8-.9a2 2 0 0 1-1.1-1.7V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z"/>"#;
    Plus, 2.0, r#"<path d="M12 5v14M5 12h14"/>"#;
    Prompt, 1.9, r#"<path d="m5 7 5 5-5 5M13 17h6"/>"#;
    Resume, 2.0, r#"<path d="M4 12a8 8 0 1 0 2.6-5.9"/><path d="M4 4v4.5h4.5"/>"#;
    Search, 1.8, r#"<circle cx="11" cy="11" r="7"/><path d="m20 20-3.5-3.5"/>"#;
    Server, 1.8, r#"<rect x="4" y="4" width="16" height="16" rx="4"/><path d="M9 9h6v6H9z"/>"#;
    Sliders, 1.9, r#"<path d="M4 7h10M18 7h2M4 17h2M10 17h10"/><circle cx="16" cy="7" r="2"/><circle cx="8" cy="17" r="2"/>"#;
    Sparkle, 1.9, r#"<path d="M12 3.5l2.2 6.3 6.3 2.2-6.3 2.2L12 20.5l-2.2-6.3L3.5 12l6.3-2.2z"/>"#;
    Spinner, 2.6, r#"<path d="M12 3a9 9 0 1 0 9 9"/>"#;
    SquarePen, 1.8, r#"<path d="M12 4H6a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-6"/><path d="M17.5 3.5a2.1 2.1 0 0 1 3 3L13 14l-4 1 1-4z"/>"#;
    Star, 2.6, r#"<path d="M12 3.5v17M4.6 7.75l14.8 8.5M19.4 7.75 4.6 16.25"/>"#;
    Stop, 0.0, r#"<rect x="3" y="3" width="18" height="18" rx="4" fill="black"/>"#;
    Tune, 1.8, r#"<path d="M3 6h8M15 6h6M3 12h4M11 12h10M3 18h11M18 18h3"/><path d="M15 3.5v5M7 9.5v5M14 15.5v5"/>"#;
    Unfold, 1.8, r#"<path d="M4 12h16M12 8.5v-5M9 6l3-3 3 3M12 15.5v5M9 18l3 3 3-3"/>"#;
    Wrap, 1.8, r#"<path d="M4 6h16M4 12h13a3 3 0 0 1 0 6h-4M4 18h5M15 16l-2 2 2 2"/>"#;
    Z, 2.8, r#"<path d="M6 6.5h12L6 17.5h8"/><path d="M17.5 17.5h.5"/>"#;
}

const FOLDER: &str = "codez/";

impl IconName {
    fn path(self) -> SharedString {
        format!("{FOLDER}{}", self.drawing().0).into()
    }

    /// The SVG behind a path of [`Self::path`], for the assets of the app.
    pub fn load(path: &str) -> Option<Cow<'static, [u8]>> {
        let name = path.strip_prefix(FOLDER)?;
        let (_, line, drawing) = Self::ALL.iter().map(|icon| icon.drawing()).find(|icon| icon.0 == name)?;
        // GPUI uses only how opaque it is. The colour comes from the text.
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="{line}" stroke-linecap="round" stroke-linejoin="round">{drawing}</svg>"#
        );
        Some(Cow::Owned(svg.into_bytes()))
    }
}

/// An icon that keeps its size whatever the text size, for one drawn in a box of fixed size.
pub fn fixed_icon(name: IconName, size: f32, color: Hsla) -> Svg {
    svg().flex_none().size(gpui_kit::px(size)).path(name.path()).text_color(color)
}

/// `size` is in the design's pixels, and grows with the text size setting like the text does.
pub fn icon(name: IconName, size: f32, color: Hsla) -> Svg {
    svg().flex_none().size(crate::theme::tokens::scaled(size)).path(name.path()).text_color(color)
}

/// The arrow of something that folds. It turns, and at rest it is one of the two icons.
#[derive(IntoElement)]
pub struct Chevron {
    id: ElementId,
    is_folded: bool,
    size: f32,
    color: Hsla,
}

impl Chevron {
    pub fn new(id: impl Into<ElementId>, is_folded: bool, size: f32, color: Hsla) -> Self {
        Self { id: id.into(), is_folded, size, color }
    }
}

impl RenderOnce for Chevron {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let folded = if self.is_folded { 1.0 } else { 0.0 };
        let folded = motion::glide(self.id, folded, motion::STANDARD, window, cx);
        let icon = |name| icon(name, self.size, self.color);
        if folded <= 0.0 {
            icon(IconName::ChevronDown)
        } else if folded >= 1.0 {
            icon(IconName::ChevronRight)
        } else {
            let turn = Transformation::rotate(percentage(1.0 - 0.25 * folded));
            icon(IconName::ChevronDown).with_transformation(turn)
        }
    }
}

/// For what is painted without elements.
pub fn paint_icon(name: IconName, bounds: Bounds<Pixels>, color: Hsla, window: &mut Window, cx: &App) {
    // Without the icon everything else still works.
    let _ = window.paint_svg(bounds, name.path(), None, TransformationMatrix::unit(), color, cx);
}

/// The white mark on its coral tile.
pub fn logo(size: Pixels, cx: &App) -> impl IntoElement {
    let tile = div().flex().flex_none().items_center().justify_center().size(size).rounded(size * 0.28);
    tile.bg(colors(cx).ember).child(icon(IconName::Z, f32::from(size) * 0.57, white()))
}

/// Turns until the work is done.
pub fn spinner(id: &'static str, size: f32, color: Hsla) -> impl IntoElement {
    let turn = Animation::new(motion::SPIN).repeat_synced();
    icon(IconName::Spinner, size, color)
        .with_animation(id, turn, |icon, t| icon.with_transformation(Transformation::rotate(percentage(t))))
}
