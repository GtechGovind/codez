//! The menu of a session: right-click on its row, or the … button.

use std::path::{Path, PathBuf};

use gpui_kit::{
    AnimationExt, App, Context, Div, FocusHandle, Hsla, MouseButton, Pixels, Point, SharedString, Window,
    anchored, deferred, div, prelude::*, px,
};

use super::{ROW_HEIGHT, Sidebar};
use crate::{
    actions::{Run, UserAction},
    platform::FILE_MANAGER,
    theme::{TextStyles, colors, motion, radius, tokens::high_shadow},
    ui,
};

/// The menu that is open.
pub(super) struct SessionMenu {
    folder: PathBuf,
    position: Point<Pixels>,
    focus: FocusHandle,
    /// Gets the keyboard back when the menu closes.
    focus_before: Option<FocusHandle>,
}

impl Sidebar {
    pub(super) fn open_menu(
        &mut self,
        folder: &Path,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let focus = cx.focus_handle();
        let focus_before = window.focused(cx);
        window.focus(&focus, cx);
        self.menu = Some(SessionMenu { folder: folder.into(), position, focus, focus_before });
        cx.notify();
    }

    fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(focus) = self.menu.take().and_then(|menu| menu.focus_before) {
            window.focus(&focus, cx);
        }
        cx.notify();
    }

    fn open_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = &self.menu else { return };
        let folder = menu.folder.clone();
        self.close_menu(window, cx);
        if folder.is_dir() {
            cx.open_with_system(&folder);
        } else {
            self.app.update(cx, |app, cx| app.toast(format!("{} is gone", folder.display()), cx));
        }
    }

    /// Drawn by hand, because GPUI Kit's menu shows no tooltip on an item that is disabled.
    pub(super) fn session_menu(&self, menu: &SessionMenu, cx: &Context<Self>) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let ink = colors.ink;
        let hovered = colors.fill;
        let open_folder = item(format!("Open folder in {FILE_MANAGER}"), ink)
            .id("open-folder")
            .cursor_pointer()
            .hover(move |item| item.bg(hovered))
            // Not `on_click`: in a narrow window, pressing the mouse here also folds the sidebar, and
            // this menu with it.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|sidebar, _, window, cx| sidebar.open_folder(window, cx)),
            );
        let card = div()
            .relative()
            .w(px(302.0))
            .p(px(6.0))
            .rounded(radius::GROUP)
            .border_1()
            .border_color(colors.line)
            .bg(colors.sheet)
            .shadow(high_shadow())
            .occlude()
            .track_focus(&menu.focus)
            .on_mouse_down_out(cx.listener(|sidebar, _, window, cx| sidebar.close_menu(window, cx)))
            .on_action(cx.listener(|sidebar, Run(action): &Run, window, cx| {
                sidebar.close_menu(window, cx);
                // Esc only closes the menu. It must not stop the agent too.
                if *action != UserAction::Stop {
                    cx.propagate();
                }
            }))
            .child(later_item("Rename", Some("F2"), ink, cx))
            .child(later_item("Pin to top", None, ink, cx))
            .child(later_item("Duplicate from here", None, ink, cx))
            .child(open_folder)
            .child(later_item("Copy transcript as Markdown", None, ink, cx))
            .child(div().h(px(1.0)).mx(px(6.0)).my(px(4.0)).bg(colors.line))
            .child(later_item("Archive", None, ink, cx))
            .child(later_item("Delete…", Some("Del"), colors.stop_text, cx))
            .with_animation("session-menu", motion::standard(), |card, t| {
                card.opacity(t).top(px(4.0 * (1.0 - t)))
            });
        deferred(anchored().position(menu.position).snap_to_window_with_margin(px(8.0)).child(card))
    }
}

fn item(label: impl Into<SharedString>, color: Hsla) -> Div {
    div()
        .flex()
        .items_center()
        .h(px(ROW_HEIGHT))
        .px(px(10.0))
        .rounded(radius::ROW)
        .text_ui()
        .text_color(color)
        .child(div().flex_1().child(label.into()))
}

/// Something the backend cannot do yet.
fn later_item(label: &'static str, key: Option<&'static str>, color: Hsla, cx: &App) -> impl IntoElement {
    let key = key.map(|key| div().ml(px(18.0)).text_caption().child(key));
    ui::coming_soon(label, item(label, color).child(ui::later_badge(cx)).children(key))
}
