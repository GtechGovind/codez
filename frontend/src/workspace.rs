//! The layout of the window: sidebar, sheet, output pane, and what opens above them.

use anyhow::Result;
use gpui_kit::{
    AnimationExt, AnyElement, AnyWindowHandle, App, Bounds, Context, Div, DragMoveEvent, EmptyView, Entity,
    MouseButton, MouseDownEvent, Stateful, Task, TaskExt, Window, WindowBounds, WindowOptions,
    component::TitleBar, deferred, div, point, prelude::*, px, size,
};

use crate::{
    actions::Quit,
    app::{AppState, Overlay, Route, SessionPopup},
    features::{
        model_picker::ModelPicker, onboarding::Onboarding, output::OutputPane, palette::Palette,
        session::SessionView, session_menu::SessionMenu, settings::SettingsView, sidebar::Sidebar,
        states::StateView, transcript::TranscriptView, usage::UsageView,
    },
    preferences::{Preferences, WindowPlace},
    theme::{self, TextStyles, colors, motion, radius, tokens},
    title_bar::{self, MENU_SIZE, WindowTop},
    ui::{self, IconName},
};

/// A narrower window folds the sidebar away.
pub const COMPACT_WIDTH: f32 = 900.0;
pub const SIDEBAR_WIDTH: f32 = 255.0;
pub const GAP: f32 = 8.0;
/// The least width of a session and of the output pane beside it.
const SESSION_WIDTH: f32 = 420.0;
const OUTPUT_WIDTH: f32 = 320.0;
/// The output pane takes at most this much of the window.
const OUTPUT_SHARE: f32 = 0.6;
/// Inside the output pane, its edge can still be dragged.
const EDGE_INSET: f32 = 6.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarPlace {
    Beside,
    /// Folded away, with a button to bring it back.
    Folded,
    /// Over the sheet, in a narrow window.
    Above,
}

/// `is_peeking`: the menu button was pressed in a narrow window.
pub fn sidebar_place(window_width: f32, is_open: bool, is_peeking: bool) -> SidebarPlace {
    match window_width < COMPACT_WIDTH {
        true if is_peeking => SidebarPlace::Above,
        false if is_open => SidebarPlace::Beside,
        _ => SidebarPlace::Folded,
    }
}

/// What is dragged to change the width of the output pane.
struct OutputEdge;

/// The widest the output pane can be beside the session.
fn output_room(window_width: f32, sidebar: SidebarPlace) -> f32 {
    let sidebar = if sidebar == SidebarPlace::Beside { SIDEBAR_WIDTH + GAP } else { 0.0 };
    window_width - sidebar - SESSION_WIDTH - 3.0 * GAP
}

/// Keeps a dragged width of the output pane within its limits.
pub fn dragged_width(width: f32, window_width: f32, room: f32) -> f32 {
    let widest = room.min(window_width * OUTPUT_SHARE).max(OUTPUT_WIDTH);
    width.clamp(OUTPUT_WIDTH, widest)
}

pub struct Workspace {
    app: Entity<AppState>,
    is_peeking: bool,
    /// While the output pane is resized: how far from its edge the mouse holds it.
    edge_grip: Option<f32>,
    onboarding: Entity<Onboarding>,
    sidebar: Entity<Sidebar>,
    session: Entity<SessionView>,
    session_menu: Entity<SessionMenu>,
    output: Entity<OutputPane>,
    transcript: Entity<TranscriptView>,
    settings: Entity<SettingsView>,
    usage: Entity<UsageView>,
    palette: Entity<Palette>,
    states: Entity<StateView>,
}

pub fn open_window(app: Entity<AppState>, cx: &mut App) {
    let options = WindowOptions {
        window_bounds: Some(window_bounds(app.read(cx).preferences.window, cx)),
        window_min_size: Some(size(px(480.0), px(400.0))),
        ..title_bar::window_options()
    };
    let opened = gpui_kit::open_window(options, cx, move |window, cx| {
        window.set_window_title("Codez");
        remember_place(&app, window, cx);
        follow_system_theme(&app, window, cx);
        cx.new(|cx| Workspace::new(app, window, cx))
    });
    come_to_front(opened, cx);
    cx.on_window_closed(|cx, _| {
        if cx.windows().is_empty() {
            cx.quit();
        }
    })
    .detach();
}

/// Started from a terminal, a Mac app stays behind the terminal until it asks for the front. It can
/// only do that once it has a window: the window is made after `open_window` returns.
fn come_to_front<V: 'static>(opened: Task<Result<(AnyWindowHandle, V)>>, cx: &mut App) {
    cx.spawn(async move |cx| {
        let (window, _) = opened.await?;
        window.update(cx, |_, window, cx| {
            cx.activate(true);
            window.activate_window();
        })
    })
    .detach_and_log_err(cx);
}

fn window_bounds(place: Option<WindowPlace>, cx: &App) -> WindowBounds {
    let Some(place) = place else {
        return WindowBounds::centered(None, size(px(1440.0), px(900.0)), cx);
    };
    let bounds = Bounds::new(point(px(place.x), px(place.y)), size(px(place.width), px(place.height)));
    match place.maximized {
        true => WindowBounds::Maximized(bounds),
        false => WindowBounds::Windowed(bounds),
    }
}

/// Saves the size and position when the window closes, or when the app quits.
fn remember_place(app: &Entity<AppState>, window: &mut Window, cx: &mut App) {
    let on_close = app.clone();
    window.on_window_should_close(cx, move |window, cx| {
        save_place(&on_close, window, cx);
        true
    });
    let (on_quit, handle) = (app.clone(), window.window_handle());
    cx.on_action(move |_: &Quit, cx| {
        let app = on_quit.clone();
        // Later, because the window cannot be read while it handles this action.
        cx.defer(move |cx| {
            let _ = handle.update(cx, |_, window, cx| save_place(&app, window, cx));
            cx.quit();
        });
    });
}

fn save_place(app: &Entity<AppState>, window: &Window, cx: &mut App) {
    let shown = window.window_bounds();
    let bounds = shown.get_bounds();
    let place = WindowPlace {
        x: bounds.origin.x.into(),
        y: bounds.origin.y.into(),
        width: bounds.size.width.into(),
        height: bounds.size.height.into(),
        maximized: matches!(shown, WindowBounds::Maximized(_)),
    };
    app.update(cx, |app, cx| app.save_preferences(|preferences| preferences.window = Some(place), cx));
}

fn follow_system_theme(app: &Entity<AppState>, window: &mut Window, _: &mut App) {
    let app = app.clone();
    window
        .observe_window_appearance(move |_, cx| {
            // Also if Codez has its own theme: GPUI Kit's follows the system by itself.
            let preferences = app.read(cx).preferences.clone();
            cx.defer(move |cx| theme::apply(&preferences, cx));
        })
        .detach();
}

impl Workspace {
    pub fn new(app: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&app, |_, _, cx| cx.notify()).detach();
        let model_picker = cx.new(|cx| ModelPicker::new(app.clone(), window, cx));
        Self {
            is_peeking: false,
            edge_grip: None,
            onboarding: cx.new(|cx| Onboarding::new(app.clone(), window, cx)),
            sidebar: cx.new(|cx| Sidebar::new(app.clone(), window, cx)),
            session: cx.new(|cx| SessionView::new(app.clone(), model_picker.into(), window, cx)),
            session_menu: cx.new(|cx| SessionMenu::new(app.clone(), window, cx)),
            output: cx.new(|cx| OutputPane::new(app.clone(), window, cx)),
            transcript: cx.new(|cx| TranscriptView::new(app.clone(), window, cx)),
            settings: cx.new(|cx| SettingsView::new(app.clone(), window, cx)),
            usage: cx.new(|cx| UsageView::new(app.clone(), window, cx)),
            palette: cx.new(|cx| Palette::new(app.clone(), window, cx)),
            states: cx.new(|cx| StateView::new(app.clone(), window, cx)),
            app,
        }
    }

    fn sidebar_place(&self, window: &Window, cx: &App) -> SidebarPlace {
        let app = self.app.read(cx);
        let width = window.viewport_size().width.into();
        match sidebar_place(width, app.preferences.sidebar_open, self.is_peeking) {
            // A session is renamed in the sidebar, so it comes back for that.
            SidebarPlace::Folded if matches!(app.popup, Some(SessionPopup::Rename { .. })) => {
                SidebarPlace::Above
            }
            place => place,
        }
    }

    /// `None` if the output pane is closed, or if the session would get too narrow beside it.
    fn output_width(&self, sidebar: SidebarPlace, window: &Window, app: &AppState) -> Option<f32> {
        let is_open =
            app.route == Route::Session && app.preferences.output_pane_open && app.session().is_some();
        let room = output_room(window.viewport_size().width.into(), sidebar);
        (is_open && room >= OUTPUT_WIDTH).then(|| app.preferences.output_pane_width.min(room))
    }

    /// The gap before the output pane and a bit of the pane. Dragging it changes the width.
    fn output_edge(&self, width: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let line = div().absolute().left(px(GAP / 2.0 - 1.0)).top(px(12.0)).bottom(px(12.0)).w(px(2.0));
        let line = line.rounded(px(1.0)).group_hover("output-edge", {
            let color = colors(cx).off;
            move |line| line.bg(color)
        });
        let line = line.when(self.edge_grip.is_some(), |line| line.bg(colors(cx).off));
        let grab = cx.listener(move |workspace, event: &MouseDownEvent, window: &mut Window, cx| {
            ui::take_press(event, window, cx);
            let edge = f32::from(window.viewport_size().width) - GAP - width;
            workspace.edge_grip = Some(f32::from(event.position.x) - edge);
        });
        div()
            .id("output-edge")
            .group("output-edge")
            .absolute()
            .left(px(-GAP))
            .top_0()
            .h_full()
            .w(px(GAP + EDGE_INSET))
            .cursor_col_resize()
            .on_mouse_down(MouseButton::Left, grab)
            .on_drag(OutputEdge, |_, _, _, cx| cx.new(|_| EmptyView))
            .on_drag_move(cx.listener(Self::resize_output))
            .capture_any_mouse_up(cx.listener(|workspace, _, _, cx| workspace.end_resize(cx)))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|workspace, _, _, cx| workspace.end_resize(cx)))
            .child(line)
    }

    fn resize_output(
        &mut self,
        drag: &DragMoveEvent<OutputEdge>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let window_width = f32::from(window.viewport_size().width);
        let edge = f32::from(drag.event.position.x) - self.edge_grip.unwrap_or_default();
        let room = output_room(window_width, self.sidebar_place(window, cx));
        let width = dragged_width(window_width - GAP - edge, window_width, room);
        self.app.update(cx, |app, cx| {
            app.preferences.output_pane_width = width;
            cx.notify();
        });
    }

    /// The width is saved once, when the drag ends.
    fn end_resize(&mut self, cx: &mut Context<Self>) {
        if self.edge_grip.take().is_some() {
            self.app.update(cx, |app, cx| app.save_preferences(|_| {}, cx));
        }
    }

    /// The sidebar, the sheet and the output pane.
    fn main_screen(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let place = self.sidebar_place(window, cx);
        let app = self.app.read(cx);
        let page: AnyElement = match app.route {
            Route::Transcript => self.transcript.clone().into_any_element(),
            Route::Usage => self.usage.clone().into_any_element(),
            _ if StateView::is_needed(app) => self.states.clone().into_any_element(),
            _ => self.session.clone().into_any_element(),
        };
        let output_width = self.output_width(place, window, app);
        let is_usage = app.route == Route::Usage;
        let top = WindowTop::of(window);

        div()
            .relative()
            // From the right to the left, so that the sidebar is drawn last: the bubble of the open chat
            // lies on the border of the sheet.
            .flex()
            .flex_row_reverse()
            .size_full()
            .gap(px(GAP))
            .px(px(GAP))
            .pt(top.sheet_gap())
            .pb(px(GAP))
            .when_some(output_width, |screen, width| {
                let pane = div().relative().flex_none().h_full();
                let pane = pane.child(self.output.clone());
                let pane = pane.child(self.output_edge(width, cx));
                // The session makes room while the pane slides in.
                screen.child(
                    pane.with_animation("output-pane", motion::gentle(), move |pane, t| {
                        pane.w(px(width * t))
                    }),
                )
            })
            .child(
                sheet(cx)
                    .flex_1()
                    .when(is_usage && place != SidebarPlace::Beside, |sheet| sheet.pt(top.scroll_gap()))
                    .child(page),
            )
            .when(place == SidebarPlace::Beside, |screen| {
                let sidebar = div().flex_none().w(px(SIDEBAR_WIDTH)).h_full().pt(top.sidebar_gap());
                screen.child(sidebar.child(self.sidebar.clone()))
            })
            .when(place == SidebarPlace::Above, |screen| screen.child(self.sidebar_above(top, cx)))
            .into_any_element()
    }

    fn sidebar_above(&self, top: WindowTop, cx: &mut Context<Self>) -> impl IntoElement {
        let sidebar = div()
            .absolute()
            .top_0()
            .left_0()
            .bottom(px(GAP))
            .w(px(SIDEBAR_WIDTH + 2.0 * GAP))
            .px(px(GAP))
            .pt(top.sheet_gap() + top.sidebar_gap())
            .bg(colors(cx).shell)
            .rounded(radius::GROUP)
            .shadow(tokens::high_shadow())
            .occlude()
            .on_mouse_down_out(cx.listener(|workspace, _, _, cx| {
                workspace.is_peeking = false;
                cx.notify();
            }))
            .child(self.sidebar.clone());
        deferred(sidebar)
    }

    /// Brings a folded sidebar back.
    fn menu_button(&self, window: &Window, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let has_sidebar = !matches!(self.app.read(cx).route, Route::Onboarding | Route::Settings);
        let is_folded = self.sidebar_place(window, cx) == SidebarPlace::Folded;
        let open_sidebar = cx.listener(|workspace, _, window: &mut Window, cx| {
            if f32::from(window.viewport_size().width) < COMPACT_WIDTH {
                workspace.is_peeking = true;
            } else {
                let open = |preferences: &mut Preferences| preferences.sidebar_open = true;
                workspace.app.update(cx, |app, cx| app.save_preferences(open, cx));
            }
            cx.notify();
        });
        let menu = ui::round_button("menu", IconName::Menu, cx).size(px(MENU_SIZE)).on_click(open_sidebar);
        (has_sidebar && is_folded).then_some(menu)
    }

    /// Windows: the strip with the window's own buttons. It has the colour of the shell, so it is not
    /// seen as a bar.
    fn title_bar(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shell = colors(cx).shell;
        TitleBar::new().bg(shell).border_color(shell).children(self.menu_button(window, cx))
    }

    fn toasts(&self, cx: &App) -> impl IntoElement {
        let toasts = self.app.read(cx).toasts.iter();
        div()
            .absolute()
            .bottom(px(24.0))
            .left_0()
            .right_0()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(8.0))
            .children(toasts.map(|toast| {
                let (app, id) = (self.app.clone(), toast.id);
                let undo = toast.archived.is_some().then(|| {
                    let app = app.clone();
                    ui::toast_button("undo", "Undo", cx)
                        .on_click(move |_, _, cx| app.update(cx, |app, cx| app.undo_archive(id, cx)))
                        .into_any_element()
                });
                div()
                    .id(id)
                    .on_hover(move |is_hovered, _, cx| {
                        app.update(cx, |app, _| app.hover_toast(id, *is_hovered));
                    })
                    .child(ui::toast(id, toast.text.clone(), toast.is_success, undo, cx))
            }))
    }
}

/// A page on the shell.
pub fn sheet(cx: &App) -> Div {
    div()
        .h_full()
        .min_w_0()
        .rounded(radius::GROUP)
        .border_1()
        .border_color(colors(cx).sheet_edge)
        .bg(colors(cx).sheet)
        .overflow_hidden()
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let AppState { route, overlay, .. } = *self.app.read(cx);
        let top = WindowTop::of(window);
        let has_sidebar = route == Route::Settings && !title_bar::is_compact(window)
            || self.sidebar_place(window, cx) != SidebarPlace::Folded;
        title_bar::place_buttons(has_sidebar, window);
        let screen = match route {
            Route::Onboarding => {
                let gap = if title_bar::is_compact(window) { top.scroll_gap() } else { px(0.0) };
                let page = sheet(cx).size_full().pt(gap).child(self.onboarding.clone());
                div().size_full().px(px(GAP)).pt(top.sheet_gap()).pb(px(GAP)).child(page).into_any_element()
            }
            Route::Settings => self.settings.clone().into_any_element(),
            _ => self.main_screen(window, cx),
        };
        // On a Mac the menu button lies on the page, beside the window buttons.
        let floating_menu = (top != WindowTop::Bar).then(|| self.menu_button(window, cx)).flatten();
        div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(colors(cx).shell)
            .text_color(colors(cx).ink)
            .font_family(tokens::FONT)
            .text_ui()
            .map(|page| match top {
                WindowTop::Bar => page.child(self.title_bar(window, cx)),
                WindowTop::Buttons => page.child(title_bar::drag_area(route, window, cx)),
                WindowTop::Nothing => page,
            })
            .child(div().flex_1().min_h_0().child(screen))
            .child(self.session_menu.clone())
            .children(floating_menu.map(|menu| menu.absolute().top(top.menu_gap()).left(top.buttons_end())))
            .child(self.toasts(cx))
            .when(overlay == Some(Overlay::Palette), |window| window.child(self.palette.clone()))
    }
}
