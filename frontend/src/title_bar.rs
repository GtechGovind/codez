//! The top of the window. On a Mac there is no bar: the pages go up to the edge, and the three window
//! buttons lie on the shell or on the page. So the pages leave room for them.

use std::{cell::Cell, rc::Rc};

use gpui_kit::{
    App, IntoElement, MouseButton, Pixels, Point, TitlebarOptions, Window, WindowOptions,
    component::TitleBar, div, point, prelude::*, px,
};

use crate::{
    app::Route,
    platform::IS_MAC,
    workspace::{COMPACT_WIDTH, GAP},
};

/// The middle of the header of a page, from the top of the window. The menu button stands there.
const MIDDLE: f32 = GAP + HEADER_HEIGHT / 2.0;
/// The middle of the window buttons above a sidebar. Without one, they stand beside the header.
const MIDDLE_ABOVE_SIDEBAR: f32 = 26.0;
const BUTTON_HEIGHT: f32 = 14.0;
const BUTTONS_LEFT: f32 = 22.0;
/// The header of a session, and the top of the side panel beside it.
pub const HEADER_HEIGHT: f32 = 48.0;
/// Where a text or a button can start beside the window buttons.
const BUTTONS_END: f32 = 90.0;
pub const MENU_SIZE: f32 = 28.0;

/// What is at the top left of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowTop {
    /// Windows and Linux: a title bar above the pages.
    Bar,
    /// A Mac: the three window buttons, on the page.
    Buttons,
    /// A Mac in full screen.
    Nothing,
}

impl WindowTop {
    pub fn of(window: &Window) -> Self {
        match window.is_fullscreen() {
            _ if !IS_MAC => Self::Bar,
            true => Self::Nothing,
            false => Self::Buttons,
        }
    }

    /// The space above the sheet and the output pane.
    pub fn sheet_gap(self) -> Pixels {
        px(if self == Self::Bar { 0.0 } else { GAP })
    }

    /// The space above a sidebar, measured from the top of the sheet beside it.
    pub fn sidebar_gap(self) -> Pixels {
        px(match self {
            Self::Bar => 0.0,
            Self::Buttons => 38.0,
            Self::Nothing => 10.0,
        })
    }

    /// From the left of the window to the first place beside the window buttons.
    pub fn buttons_end(self) -> Pixels {
        px(if self == Self::Buttons { BUTTONS_END } else { 2.0 * GAP })
    }

    /// The room the window buttons and the menu button take from the header of a page, at its left. The
    /// menu button is there while the sidebar is folded.
    pub fn header_inset(self, is_folded: bool) -> Pixels {
        match self {
            Self::Bar => px(0.0),
            _ if !is_folded => px(0.0),
            _ => self.buttons_end() + px(MENU_SIZE - 2.0 * GAP),
        }
    }

    /// The space above a page without a header, so that what scrolls up does not run under the buttons.
    pub fn scroll_gap(self) -> Pixels {
        px(if self == Self::Bar { 0.0 } else { MIDDLE + MENU_SIZE / 2.0 - GAP })
    }

    /// The space above the menu button.
    pub fn menu_gap(self) -> Pixels {
        px(MIDDLE - MENU_SIZE / 2.0)
    }
}

/// How much the header of a page moves to the right, now.
pub fn header_inset(is_sidebar_open: bool, window: &Window) -> Pixels {
    WindowTop::of(window).header_inset(is_compact(window) || !is_sidebar_open)
}

pub fn is_compact(window: &Window) -> bool {
    window.viewport_size().width < px(COMPACT_WIDTH)
}

/// Moves the window buttons to their place above the sidebar at 1, or beside the header of the page at 0.
/// Only a Mac has them.
#[cfg_attr(not(target_os = "macos"), allow(unused_variables))]
pub fn place_buttons(sidebar: f32, window: &Window) {
    #[cfg(target_os = "macos")]
    if WindowTop::of(window) == WindowTop::Buttons {
        window.set_traffic_light_position(buttons_place(sidebar));
    }
}

fn buttons_place(sidebar: f32) -> Point<Pixels> {
    let middle = MIDDLE + (MIDDLE_ABOVE_SIDEBAR - MIDDLE) * sidebar;
    point(px(BUTTONS_LEFT), px(middle - BUTTON_HEIGHT / 2.0))
}

pub fn window_options() -> WindowOptions {
    WindowOptions {
        titlebar: Some(TitlebarOptions {
            traffic_light_position: Some(buttons_place(1.0)),
            ..TitleBar::title_bar_options()
        }),
        ..TitleBar::window_options()
    }
}

/// Stands in for the title bar on a Mac: a drag moves the window, and a double click zooms it. It lies
/// behind the page, and it leaves a press alone that something in the page took, see
/// [`crate::ui::take_press`].
pub fn drag_area(route: Route, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    // The rows of the settings scroll up to the top, and they have controls. Elsewhere it is the header.
    let height = if route == Route::Settings { 36.0 } else { GAP + HEADER_HEIGHT };
    let clicks: Rc<Cell<usize>> = window.use_state(cx, |_, _| Rc::new(Cell::new(0))).read(cx).clone();
    let (moved, released, left) = (clicks.clone(), clicks.clone(), clicks.clone());
    div()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .h(px(height))
        .on_mouse_down(MouseButton::Left, move |event, window, _| {
            clicks.set(if window.default_prevented() { 0 } else { event.click_count });
        })
        .on_mouse_down_out(move |_, _, _| left.set(0))
        .on_mouse_move(move |event, window, _| {
            if moved.take() > 0 && event.pressed_button == Some(MouseButton::Left) {
                window.start_window_move();
            }
        })
        .on_mouse_up(MouseButton::Left, move |_, window, _| {
            if released.take() == 2 {
                window.titlebar_double_click();
            }
        })
}
