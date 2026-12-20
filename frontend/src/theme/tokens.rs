//! Colours, type sizes and radii, as on the canvas.

use gpui_kit::{BoxShadow, FontWeight, Hsla, Pixels, Rems, Styled, hsla, point, px, rems, rgb};

use crate::preferences::GlassTint;

pub const FONT: &str = "Schibsted Grotesk";
pub const CODE_FONT: &str = "JetBrains Mono";
/// The text size setting that shows the sizes below as they are.
pub const NORMAL_TEXT_SIZE: f32 = 14.0;

/// Type sizes in pixels, at the normal text size.
pub mod text_size {
    pub const DISPLAY: f32 = 44.0;
    pub const TITLE: f32 = 28.0;
    pub const HEADING: f32 = 17.0;
    /// The replies in the chat.
    pub const READING: f32 = 15.5;
    /// The text field of the composer, which keeps its size.
    pub const COMPOSER: f32 = 15.0;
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
    /// The side panel. Glass, as the shell, when the window is.
    pub panel: Hsla,
    /// The open chat in the sidebar. Only glass shows it.
    pub selected_row: Hsla,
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
    /// Quieter than `secondary`: the numbers of a turn and how long a command took.
    pub faint: Hsla,
    /// The selected part of a segmented control.
    pub raised: Hsla,
    /// The composer keeps its colours when the page around it changes: its box, its border, its border
    /// at rest, its quiet words and its text.
    pub composer: Hsla,
    pub composer_edge: Hsla,
    pub composer_hairline: Hsla,
    pub composer_hint: Hsla,
    pub composer_text: Hsla,
}

impl Colors {
    pub fn light() -> Self {
        Self {
            shell: hex(0xEEECE8),
            sheet: hex(0xFFFFFF),
            panel: hex(0xFFFFFF),
            selected_row: hsla(0.0, 0.0, 0.0, 0.0),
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
            faint: hex(0x9A9A9E),
            raised: hex(0xFFFFFF),
            composer: hex(0xFFFFFF),
            composer_edge: hex(0xE5E3DF),
            composer_hairline: hex(0xEFEDE9),
            composer_hint: hex(0x6E6E73),
            composer_text: hex(0x1D1D1F),
        }
    }

    /// Neutral greys, so that nothing but the accent and the states has a colour.
    pub fn dark() -> Self {
        Self {
            shell: hex(0x141414),
            sheet: hex(0x1E1E1E),
            panel: hex(0x1E1E1E),
            selected_row: hsla(0.0, 0.0, 1.0, 0.0),
            card: hex(0x262626),
            group: hex(0x232323),
            fill: hex(0x2C2C2C),
            line: hex(0x2F2F2F),
            hairline: hex(0x282828),
            sheet_edge: hex(0x2E2E2E),
            thread: hex(0x333333),
            ink: hex(0xECECEC),
            on_ink: hex(0x1E1E1E),
            soft: hex(0xD4D4D4),
            secondary: hex(0x8E8E8E),
            quiet: hex(0x9E9E9E),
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
            stop_text: hex(0xE5877E),
            stop_fill: hex(0x3A1B1B),
            ember: hex(0xF2542D),
            off: hex(0x484848),
            past_day: hex(0x4A4A4A),
            idle: hex(0x666666),
            faint: hex(0x5E5E5E),
            raised: hex(0x383838),
            composer: hex(0x1F1F21),
            composer_edge: hex(0x3A3A3D),
            composer_hairline: hex(0x29292C),
            composer_hint: hex(0xA1A1A6),
            composer_text: hex(0xF2F2F3),
        }
    }
}

impl Colors {
    /// The theme, light or dark, as glass or opaque.
    pub fn of(is_dark: bool, glass: Option<Glass>) -> Self {
        let base = if is_dark { Self::dark() } else { Self::light() };
        let Some(glass) = glass else { return base };
        let (shell, panel) = if is_dark { (0x0E0E0E, 0x181818) } else { (0xF6F6F4, 0xFAFAF8) };
        let (shell_alpha, panel_alpha) = glass.alphas(is_dark);
        let shell = tinted(hex(shell), glass.tint).opacity(shell_alpha);
        let panel = tinted(hex(panel), glass.tint).opacity(panel_alpha);
        base.glass(shell, panel, is_dark)
    }

    /// The shell and the side panel let the desktop through. The page stays nearly solid for reading, and
    /// the quiet text on the shell gets darker or lighter, as the desktop below may be anything.
    fn glass(self, shell: Hsla, panel: Hsla, is_dark: bool) -> Self {
        let (selected_row, quiet) = match is_dark {
            true => (hsla(0.0, 0.0, 1.0, 0.10), hex(0xB4B4B4)),
            false => (hsla(0.0, 0.0, 0.0, 0.06), hex(0x48484E)),
        };
        Self { shell, panel, selected_row, quiet, sheet: self.sheet.opacity(0.93), ..self }
    }
}

/// The look of glass, as the user sets it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glass {
    /// From 0 (nearly solid) to 100 percent (as clear as the text allows).
    pub transparency: f32,
    pub tint: GlassTint,
}

impl Default for Glass {
    fn default() -> Self {
        Self { transparency: 50.0, tint: GlassTint::Neutral }
    }
}

impl Glass {
    /// How opaque the shell and the side panel are: the more transparent the glass, the more of the
    /// desktop shows. 50 is the look the glass was made with; from there it goes in a straight line to
    /// nearly solid at 0, and to the clearest glass whose small text still reads at 100.
    pub fn alphas(self, is_dark: bool) -> (f32, f32) {
        let (solid, made, clear) = match is_dark {
            true => ((0.92, 0.94), (0.5, 0.58), (0.3, 0.4)),
            false => ((0.94, 0.95), (0.6, 0.62), (0.38, 0.44)),
        };
        let percent = self.transparency.clamp(0.0, 100.0);
        let (from, to, t) =
            if percent <= 50.0 { (solid, made, percent / 50.0) } else { (made, clear, percent / 50.0 - 1.0) };
        let between = |from: f32, to: f32| from + (to - from) * t;
        (between(from.0, to.0), between(from.1, to.1))
    }
}

/// A grey of glass with the slight hue of the tint. Neutral leaves it as it is.
pub fn tinted(color: Hsla, tint: GlassTint) -> Hsla {
    let hue = match tint {
        GlassTint::Neutral => return color,
        GlassTint::Warm => 35.0,
        GlassTint::Cool => 215.0,
    };
    Hsla { h: hue / 360.0, s: 0.3, ..color }
}

/// A colour of glass made solid, for what lies above the page, such as a drawer.
pub fn solid(color: Hsla) -> Hsla {
    Hsla { a: 1.0, ..color }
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
        self.text_size(scaled(text_size::READING)).line_height(scaled(22.0))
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
