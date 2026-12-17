//! Story F1: the layout of the window.

use codez_app::workspace::{SidebarPlace, dragged_width, sidebar_place};

#[test]
fn narrow_window_folds_the_sidebar() {
    assert_eq!(sidebar_place(1440.0, true, false), SidebarPlace::Beside);
    assert_eq!(sidebar_place(880.0, true, false), SidebarPlace::Folded);
    assert_eq!(sidebar_place(880.0, true, true), SidebarPlace::Above, "the menu button brings it back");
    assert_eq!(sidebar_place(1440.0, false, false), SidebarPlace::Folded, "folded by the user");
}

#[test]
fn the_output_pane_keeps_to_its_limits() {
    assert_eq!(dragged_width(400.0, 1440.0, 700.0), 400.0);
    assert_eq!(dragged_width(90.0, 1440.0, 700.0), 320.0, "never too narrow to read");
    assert_eq!(dragged_width(900.0, 1440.0, 700.0), 700.0, "the chat keeps its room");
    assert_eq!(dragged_width(900.0, 1000.0, 700.0), 600.0, "never most of the window");
}
