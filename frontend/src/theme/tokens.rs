//! Colours, type sizes and radii, as on the canvas.

use gpui_kit::{BoxShadow, FontWeight, Hsla, Pixels, Rems, Styled, hsla, point, px, rems, rgb};

pub const FONT: &str = "Schibsted Grotesk";
pub const CODE_FONT: &str = "JetBrains Mono";
/// The text size setting that shows the sizes below as they are.
pub const NORMAL_TEXT_SIZE: f32 = 14.0;

/// Type sizes in pixels, at the normal text size.
pub mod text_size {
    pub const DISPLAY: f32 = 44.0;
    pub const TITLE: f32 = 28.0;
    pub const HEADING: f32 = 17.0;
    pub const READING: f32 = 15.0;
    /// The text of a page and of the composer's controls.
    pub const BODY: f32 = 14.0;
    /// The text of menus and of the sidebar.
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
    /// The page.
    pub sheet: Hsla,
    /// What lies on the page: menus, fields, quiet buttons, the composer.
    pub card: Hsla,
    /// Grouped rows and command output.
    pub group: Hsla,
    /// Quiet buttons, message bubbles, hovered rows.
    pub fill: Hsla,
    /// Borders, and the empty part of bars.
    pub line: Hsla,
    /// The line below the header of a page. Quieter than `line`.
    pub hairline: Hsla,
    /// The border of the page.
    pub sheet_edge: Hsla,
    /// The line that ties the chats in the sidebar to their folder.
    pub thread: Hsla,
    /// Text, and the one primary button.
    pub ink: Hsla,
    pub on_ink: Hsla,
    /// The sentence below a title.
    pub soft: Hsla,
    pub secondary: Hsla,
    /// Small text on the shell, which needs more contrast there.
    pub quiet: Hsla,
    /// On the shell: a field, and a hovered row.
    pub on_shell: Hsla,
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
    /// Only for the logo, today's bar and the star of the AI that thinks.
    pub ember: Hsla,
    /// A switch that is off, and past days in charts.
    pub off: Hsla,
    /// Past days in the small chart of the sidebar.
    pub past_day: Hsla,
    /// The dot of a chat where nothing runs.
    pub idle: Hsla,
    /// The selected part of a segmented control.
    pub raised: Hsla,
}

impl Colors {
    pub fn light() -> Self {
        Self {
            shell: hex(0xEEECE8),
            sheet: hex(0xFFFFFF),
            card: hex(0xFFFFFF),
            group: hex(0xF7F6F3),
            fill: hex(0xF2F1EE),
            line: hex(0xE5E3DF),
            hairline: hex(0xEFEDE9),
            sheet_edge: hex(0xDFDDD9),
            thread: hex(0xD6D3CD),
            ink: hex(0x1D1D1F),
            on_ink: hex(0xFFFFFF),
            soft: hex(0x3A3A3C),
            secondary: hex(0x6E6E73),
            quiet: hex(0x5F5F66),
            on_shell: hsla(0.0, 0.0, 0.0, 0.05),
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
            off: hex(0xD9D6D0),
            past_day: hex(0xC9C6C0),
            idle: hex(0xB3B0A9),
            raised: hex(0xFFFFFF),
        }
    }

    pub fn dark() -> Self {
        Self {
            shell: hex(0x151516),
            sheet: hex(0x18181A),
            card: hex(0x1F1F21),
            group: hex(0x1F1F21),
            fill: hex(0x2C2C2F),
            line: hex(0x3A3A3D),
            hairline: hex(0x29292C),
            sheet_edge: hex(0x343437),
            thread: hex(0x343437),
            ink: hex(0xF2F2F3),
            on_ink: hex(0x1D1D1F),
            soft: hex(0xD1D1D6),
            secondary: hex(0xA1A1A6),
            quiet: hex(0xA1A1A6),
            on_shell: hsla(0.0, 0.0, 1.0, 0.08),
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
            off: hex(0x48484C),
            past_day: hex(0x4A4A4E),
            idle: hex(0x636368),
            raised: hex(0x3A3A3D),
        }
    }
}

/// The tiles of folders and of the pages of the settings. The same in light and dark.
pub mod tile {
    pub const BLUE: u32 = 0x2D6BE0;
    pub const PURPLE: u32 = 0x7A4FD6;
    pub const GREEN: u32 = 0x1A7F45;
    pub const BROWN: u32 = 0xB8500F;
    pub const PINK: u32 = 0xB03078;
    pub const TEAL: u32 = 0x0E7480;
    pub const INDIGO: u32 = 0x4B50D6;
    pub const GRAPHITE: u32 = 0x3A3A3D;
    pub const GREY: u32 = 0x6E6E73;
    pub const EMBER: u32 = 0xF2542D;

    /// Folders take these in turn.
    pub const FOLDERS: [u32; 6] = [BLUE, PURPLE, GREEN, BROWN, PINK, TEAL];
}

/// The terminal in the side panel. It is dark in both themes.
pub mod terminal {
    pub const BACKGROUND: u32 = 0x18181A;
    pub const EDGE: u32 = 0x343437;
    pub const HAIRLINE: u32 = 0x29292C;
    pub const CONTROL: u32 = 0x2C2C2F;
    pub const RAISED: u32 = 0x3A3A3D;
    pub const BUTTON_EDGE: u32 = 0x4A4A4E;
    /// A command with its output lies on a card.
    pub const CARD: u32 = 0x202023;
    pub const CARD_EDGE: u32 = 0x303034;
    /// The edge of a card that the user clicked in the chat.
    pub const SHOWN_EDGE: u32 = 0x6B6B72;
    pub const TEXT: u32 = 0xE6E6E8;
    pub const QUIET: u32 = 0xA1A1A6;
    pub const COMMAND: u32 = 0xFFFFFF;
    pub const PROMPT: u32 = 0x5FD08F;
    pub const PATH: u32 = 0x8AB8FF;
    pub const ERROR: u32 = 0xFF8A80;
}

/// `0xRRGGBB`
pub fn hex(color: u32) -> Hsla {
    rgb(color).into()
}

/// The text styles of the design, such as `div().text_caption()`.
pub trait TextStyles: Styled + Sized {
    fn text_heading(self) -> Self {
        self.text_size(scaled(text_size::HEADING)).font_weight(FontWeight::SEMIBOLD)
    }
    fn text_reading(self) -> Self {
        self.text_size(scaled(text_size::READING)).line_height(rems(text_size::READING * 1.65 / 16.0))
    }
    fn text_body(self) -> Self {
        self.text_size(scaled(text_size::BODY))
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

/// What GPUI Kit's text area adds around its text, at the sides and above and below.
pub const TEXTAREA_PADDING: (f32, f32) = (10.0, 8.0);

/// For the composer.
pub fn low_shadow() -> Vec<BoxShadow> {
    vec![shadow(0.06, 8.0, 24.0)]
}

/// For the selected part of a segmented control.
pub fn small_shadow() -> Vec<BoxShadow> {
    vec![shadow(0.1, 1.0, 3.0)]
}

/// For things above the window, such as menus and the palette.
pub fn high_shadow() -> Vec<BoxShadow> {
    vec![shadow(0.16, 18.0, 44.0)]
}

/// A line around a box, outside of it.
pub fn ring(color: Hsla, width: f32) -> BoxShadow {
    BoxShadow { color, spread_radius: px(width), ..shadow(0.0, 0.0, 0.0) }
}

/// The numbers are those of the design. GPUI blurs twice as far as CSS for the same number.
pub fn shadow(strength: f32, down: f32, blur: f32) -> BoxShadow {
    BoxShadow {
        color: hsla(0.0, 0.0, 0.0, strength),
        offset: point(px(0.0), px(down)),
        blur_radius: px(blur / 2.0),
        spread_radius: px(0.0),
        inset: false,
    }
}
