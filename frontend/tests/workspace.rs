//! Story F1: the layout of the window.

use codez_app::workspace::{
    SidebarPlace, dragged_width, drawer_dragged_width, sidebar_dragged_width, sidebar_place,
};

#[test]
fn narrow_window_folds_the_sidebar() {
    assert_eq!(sidebar_place(1440.0, true, false), SidebarPlace::Beside);
    assert_eq!(sidebar_place(880.0, true, false), SidebarPlace::Folded);
    assert_eq!(sidebar_place(880.0, true, true), SidebarPlace::Above, "the menu button brings it back");
    assert_eq!(sidebar_place(1440.0, false, false), SidebarPlace::Folded, "folded by the user");
}

#[test]
fn the_sidebar_keeps_to_its_limits() {
    assert_eq!(sidebar_dragged_width(300.0, 1440.0, 0.0), 300.0);
    assert_eq!(sidebar_dragged_width(90.0, 1440.0, 0.0), 200.0, "never too narrow to read");
    assert_eq!(sidebar_dragged_width(900.0, 1440.0, 0.0), 400.0, "never wider than its most");
    assert_eq!(sidebar_dragged_width(400.0, 1000.0, 328.0), 228.0, "the chat and the pane keep their room");
    assert_eq!(sidebar_dragged_width(400.0, 600.0, 0.0), 200.0, "a small window still has its least width");
}

#[test]
fn the_drawer_keeps_to_its_limits() {
    assert_eq!(drawer_dragged_width(300.0, 600.0), 300.0, "a narrow window does not need room for the chat");
    assert_eq!(drawer_dragged_width(900.0, 700.0), 400.0);
    assert_eq!(drawer_dragged_width(400.0, 440.0), 376.0, "a strip of the page stays beside it");
    assert_eq!(drawer_dragged_width(90.0, 480.0), 200.0);
}

#[test]
fn the_output_pane_keeps_to_its_limits() {
    assert_eq!(dragged_width(400.0, 1440.0, 700.0), 400.0);
    assert_eq!(dragged_width(90.0, 1440.0, 700.0), 320.0, "never too narrow to read");
    assert_eq!(dragged_width(900.0, 1440.0, 700.0), 700.0, "the chat keeps its room");
    assert_eq!(dragged_width(900.0, 1000.0, 700.0), 600.0, "never most of the window");
}
