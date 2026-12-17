//! Story F1: the top of the window on a Mac, where there is no title bar.

use codez_app::title_bar::WindowTop;
use gpui_kit::px;

#[test]
fn pages_go_to_the_top_and_leave_room_for_the_window_buttons() {
    assert_eq!(WindowTop::Buttons.sheet_gap(), px(8.0), "the same gap as at the other edges");
    assert!(WindowTop::Buttons.sheet_gap() + WindowTop::Buttons.sidebar_gap() > px(37.0), "below them");
    assert!(WindowTop::Nothing.sidebar_gap() < WindowTop::Buttons.sidebar_gap(), "none in full screen");
    assert_eq!(WindowTop::Bar.sheet_gap(), px(0.0), "Windows has its title bar there");
}

#[test]
fn header_makes_room_only_while_the_sidebar_is_folded() {
    assert_eq!(WindowTop::Buttons.header_inset(false), px(0.0));
    assert_eq!(WindowTop::Bar.header_inset(true), px(0.0), "the menu button is in the title bar");
    let menu_button = px(28.0);
    for top in [WindowTop::Buttons, WindowTop::Nothing] {
        // The sheet starts at 8 px, and a header at 20 px in it.
        let title = px(28.0) + top.header_inset(true);
        assert!(title > top.buttons_end() + menu_button, "{top:?}: {title:?}");
    }
}

#[cfg(target_os = "macos")]
mod window {
    use codez_app::{
        app::{AppState, Route},
        bridge::Bridge,
        platform::mac_menu,
        preferences::Preferences,
        theme,
        title_bar::WindowTop,
        workspace::Workspace,
    };
    use codez_backend::{Backend, keys::Keys};
    use gpui_kit::{
        Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext, point, prelude::*,
        px, size,
    };
    use tempfile::{TempDir, tempdir};
    use tokio::runtime::Runtime;

    /// What a test needs to stay alive while it runs.
    type Alive = (TempDir, Runtime);

    /// The Home screen in a window, with the sidebar folded.
    fn home(cx: &mut TestAppContext) -> (Alive, Entity<AppState>, &mut VisualTestContext) {
        let folder = tempdir().unwrap();
        let preferences = Preferences { onboarded: true, sidebar_open: false, ..Preferences::default() };
        preferences.save(folder.path()).unwrap();
        let tokio = Runtime::new().unwrap();
        let backend = Backend::new(folder.path(), Keys::new("codez-test-title-bar"));
        let bridge = Bridge::new(backend, tokio.handle().clone());

        cx.update(gpui_kit::init);
        let app = cx.new(|_| AppState::new(folder.path().into(), bridge));
        cx.update(|cx| theme::apply(&app.read(cx).preferences.clone(), cx));
        let view = app.clone();
        let (_, cx) = cx.add_window_view(|window, cx| Workspace::new(view, window, cx));
        cx.simulate_resize(size(px(1200.0), px(800.0)));
        ((folder, tokio), app, cx)
    }

    /// Presses the mouse and moves it a little, as a drag starts.
    fn drag(at: Point<Pixels>, cx: &mut VisualTestContext) {
        cx.simulate_mouse_move(at, None, Modifiers::none());
        cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_move(at + point(px(3.0), px(0.0)), MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_up(at + point(px(3.0), px(0.0)), MouseButton::Left, Modifiers::none());
    }

    // The window of a test cannot move: GPUI panics when it is asked to. That is how these tests see it.

    #[gpui_kit::test]
    #[should_panic(expected = "not implemented")]
    fn drag_of_the_empty_top_moves_the_window(cx: &mut TestAppContext) {
        let (_alive, _, cx) = home(cx);
        drag(point(px(600.0), px(20.0)), cx);
    }

    #[gpui_kit::test]
    fn press_on_the_menu_button_does_not_move_the_window(cx: &mut TestAppContext) {
        let (_alive, app, cx) = home(cx);
        let menu = point(WindowTop::Buttons.buttons_end() + px(10.0), px(30.0));
        drag(menu, cx);
        assert!(app.read_with(cx, |app, _| app.preferences.sidebar_open), "it opens the sidebar");
    }
    #[gpui_kit::test]
    fn press_in_a_text_field_does_not_move_the_window(cx: &mut TestAppContext) {
        let (_alive, app, cx) = home(cx);
        app.update(cx, |app, cx| app.show(Route::Settings, cx));
        // In a narrow window the search field is at the top, beside the window buttons.
        cx.simulate_resize(size(px(800.0), px(600.0)));
        drag(point(px(700.0), px(28.0)), cx);
    }

    #[gpui_kit::test]
    fn about_in_the_menu_shows_the_version(cx: &mut TestAppContext) {
        let (_alive, _, cx) = home(cx);
        cx.update(|window, cx| {
            window.activate_window();
            mac_menu::add(cx);
        });
        cx.dispatch_action(mac_menu::About);
        let (title, detail) = cx.pending_prompt().unwrap();
        assert_eq!(title, "Codez");
        assert!(detail.contains(env!("CARGO_PKG_VERSION")), "{detail}");
    }
}
