//! Colours, type sizes and radii, as on the design system board (design/02-DesignSystem.png).

use gpui_kit::{BoxShadow, FontWeight, Hsla, Pixels, Rems, Styled, hsla, point, px, rems, rgb};

pub const FONT: &str = "Inter";
pub const CODE_FONT: &str = "JetBrains Mono";
/// The text size setting that shows the sizes below as they are.
pub const NORMAL_TEXT_SIZE: f32 = 14.0;

/// Type sizes in pixels, at the normal text size.
pub mod text_size {
    pub const DISPLAY: f32 = 32.0;
    pub const TITLE: f32 = 28.0;
    pub const HEADING: f32 = 17.0;
    pub const READING: f32 = 15.0;
    pub const UI: f32 = 13.5;
    pub const CAPTION: f32 = 12.5;
    pub const CODE: f32 = 12.5;
}

pub mod radius {
    use super::{Pixels, px};

    pub const ROW: Pixels = px(8.0);
    /// Groups and sheets.
    pub const GROUP: Pixels = px(14.0);
    pub const COMPOSER: Pixels = px(22.0);
    /// Buttons.
    pub const PILL: Pixels = px(999.0);
}

#[derive(Debug, Clone, PartialEq)]
pub struct Colors {
    /// Behind everything.
    pub shell: Hsla,
    /// The white page.
    pub sheet: Hsla,
    /// Grouped rows and command output.
    pub group: Hsla,
    /// Quiet buttons, message bubbles, hovered rows.
    pub fill: Hsla,
    /// Borders, and the empty part of bars.
    pub line: Hsla,
    /// Text, and the one primary button.
    pub ink: Hsla,
    pub on_ink: Hsla,
    pub secondary: Hsla,
    /// Links and selection.
    pub accent: Hsla,
    pub on_accent: Hsla,
    /// Agent replies in charts.
    pub purple: Hsla,
    pub working: Hsla,
    pub working_text: Hsla,
    pub working_fill: Hsla,
    pub done: Hsla,
    pub done_text: Hsla,
    pub done_fill: Hsla,
    /// Only for Stop, errors and delete.
    pub stop: Hsla,
    pub stop_text: Hsla,
    pub stop_fill: Hsla,
    /// Only for the logo and today's bar.
    pub ember: Hsla,
    pub later_text: Hsla,
    pub later_fill: Hsla,
    /// A switch that is off, and past days in charts.
    pub off: Hsla,
    /// The selected part of a segmented control.
    pub raised: Hsla,
}

impl Colors {
    pub fn light() -> Self {
        Self {
            shell: hex(0xEEECE8),
            sheet: hex(0xFFFFFF),
            group: hex(0xF7F6F3),
            fill: hex(0xF2F1EE),
            line: hex(0xE5E3DF),
            ink: hex(0x1D1D1F),
            on_ink: hex(0xFFFFFF),
            secondary: hex(0x6E6E73),
            accent: hex(0x0A66D8),
            on_accent: hex(0xFFFFFF),
            purple: hex(0x7A4FD6),
            working: hex(0xE08A00),
            working_text: hex(0x7A4A00),
            working_fill: hex(0xFFF6E5),
            done: hex(0x1F9D55),
            done_text: hex(0x1A7F45),
            done_fill: hex(0xEEF8F1),
            stop: hex(0xD13438),
            stop_text: hex(0xB3261E),
            stop_fill: hex(0xFDF0EF),
            ember: hex(0xF2542D),
            later_text: hex(0x6B3FC4),
            later_fill: hex(0xF1EBFC),
            off: hex(0xD9D6D0),
            raised: hex(0xFFFFFF),
        }
    }

    pub fn dark() -> Self {
        Self {
            shell: hex(0x151516),
            sheet: hex(0x1F1F21),
            group: hex(0x18181A),
            fill: hex(0x2C2C2F),
            line: hex(0x3A3A3D),
            ink: hex(0xF2F2F3),
            on_ink: hex(0x1D1D1F),
            secondary: hex(0xA1A1A6),
            accent: hex(0x5AA2FF),
            on_accent: hex(0x0B1A2E),
            purple: hex(0xA988F0),
            working: hex(0xE08A00),
            working_text: hex(0xFFC867),
            working_fill: hex(0x3A2A10),
            done: hex(0x1F9D55),
            done_text: hex(0x5FD08F),
            done_fill: hex(0x16301F),
            stop: hex(0xD13438),
            stop_text: hex(0xFF8A80),
            stop_fill: hex(0x3A1B1B),
            ember: hex(0xF2542D),
            later_text: hex(0xC3A8FF),
            later_fill: hex(0x2E2540),
            off: hex(0x48484C),
            raised: hex(0x3A3A3D),
        }
    }
}

fn hex(color: u32) -> Hsla {
    rgb(color).into()
}

/// The text styles of the design, such as `div().text_caption()`.
pub trait TextStyles: Styled + Sized {
    fn text_display(self) -> Self {
        self.text_size(scaled(text_size::DISPLAY)).font_weight(FontWeight::SEMIBOLD)
    }
    fn text_title(self) -> Self {
        self.text_size(scaled(text_size::TITLE)).font_weight(FontWeight::BOLD)
    }
    fn text_heading(self) -> Self {
        self.text_size(scaled(text_size::HEADING)).font_weight(FontWeight::SEMIBOLD)
    }
    fn text_reading(self) -> Self {
        self.text_size(scaled(text_size::READING)).line_height(rems(text_size::READING * 1.65 / 16.0))
    }
    fn text_ui(self) -> Self {
        self.text_size(scaled(text_size::UI))
    }
    fn text_caption(self) -> Self {
        self.text_size(scaled(text_size::CAPTION))
    }
    fn text_code(self) -> Self {
        self.text_size(scaled(text_size::CODE)).font_family(CODE_FONT)
    }
}

impl<T: Styled> TextStyles for T {}

/// A size from the design, in rems so that it follows the text size setting.
pub fn scaled(pixels: f32) -> Rems {
    rems(pixels / 16.0)
}

/// For things on the sheet, such as the composer.
pub fn low_shadow() -> Vec<BoxShadow> {
    vec![shadow(0.06, 4.0, 16.0)]
}

/// For things above the window, such as menus and the palette.
pub fn high_shadow() -> Vec<BoxShadow> {
    vec![shadow(0.16, 12.0, 32.0)]
}

fn shadow(strength: f32, down: f32, blur: f32) -> BoxShadow {
    BoxShadow {
        color: hsla(0.0, 0.0, 0.0, strength),
        offset: point(px(0.0), px(down)),
        blur_radius: px(blur),
        spread_radius: px(0.0),
        inset: false,
    }
}
