//! Story F1: the layout of the window.

use codez_app::workspace::{SidebarPlace, sidebar_place};

#[test]
fn narrow_window_folds_the_sidebar() {
    assert_eq!(sidebar_place(1440.0, true, false), SidebarPlace::Beside);
    assert_eq!(sidebar_place(880.0, true, false), SidebarPlace::Folded);
    assert_eq!(sidebar_place(880.0, true, true), SidebarPlace::Above, "the menu button brings it back");
    assert_eq!(sidebar_place(1440.0, false, false), SidebarPlace::Folded, "folded by the user");
}
