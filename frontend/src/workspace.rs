//! The layout of the window: sidebar, sheet, output pane, and what opens above them.

use std::{cell::Cell, path::PathBuf, rc::Rc};

use anyhow::Result;
use gpui_kit::{
    AnyElement, AnyView, AnyWindowHandle, App, Bounds, Context, DispatchPhase, Div, DragMoveEvent, EmptyView,
    Entity, ExternalPaths, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Stateful, StyleRefinement,
    Task, TaskExt, Window, WindowBounds, WindowOptions, canvas, component::TitleBar, deferred, div, point,
    prelude::*, px, size,
};

use crate::{
    actions::{Quit, Run, UserAction},
    app::{AppState, Route, SessionPopup, Toast},
    features::{
        model_picker::ModelPicker, onboarding::Onboarding, output::OutputPane, palette::Palette,
        session::SessionView, session_menu::SessionMenu, settings::SettingsView, sidebar::Sidebar,
        states::StateView, transcript::TranscriptView, usage::UsageView,
    },
    preferences::{Preferences, WindowPlace},
    theme::{self, TextStyles, colors, motion, tokens},
    title_bar::{self, HEADER_HEIGHT, MENU_SIZE, WindowTop},
    ui::{self, IconName},
};

/// A narrower window folds the sidebar away.
pub const COMPACT_WIDTH: f32 = 900.0;
/// The width of the sidebar until the user drags its edge, and its limits.
pub const SIDEBAR_WIDTH: f32 = 255.0;
pub const SIDEBAR_MIN: f32 = 200.0;
pub const SIDEBAR_MAX: f32 = 400.0;
pub const GAP: f32 = 8.0;
/// The corner of a sheet or a side panel. The composer on a sheet has the same corner, so that the curves
/// match.
pub const SHEET_CORNER: f32 = 14.0;
/// The least width of a session and of the output pane beside it.
const SESSION_WIDTH: f32 = 420.0;
const OUTPUT_WIDTH: f32 = 320.0;
/// The page that stays seen beside the sidebar's drawer.
const DRAWER_ROOM: f32 = 48.0;
/// The output pane takes at most this much of the window.
const OUTPUT_SHARE: f32 = 0.6;
/// Inside the output pane, its edge can still be dragged.
const EDGE_INSET: f32 = 6.0;
/// The sidebar and the side panel come from this far.
const SLIDE: f32 = 32.0;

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

/// What is dragged to change the width of the sidebar.
struct SidebarEdge;

/// The widest the output pane can be beside the session.
fn output_room(window_width: f32, sidebar: SidebarPlace, sidebar_width: f32) -> f32 {
    let sidebar = if sidebar == SidebarPlace::Beside { sidebar_width + GAP } else { 0.0 };
    window_width - sidebar - SESSION_WIDTH - 3.0 * GAP
}

/// Keeps a dragged width of the sidebar within its limits. `beside`: what else must keep its room next to
/// the session, as the output pane at its least width, or 0.
pub fn sidebar_dragged_width(width: f32, window_width: f32, beside: f32) -> f32 {
    let widest = (window_width - beside - SESSION_WIDTH - 3.0 * GAP).min(SIDEBAR_MAX);
    width.clamp(SIDEBAR_MIN, widest.max(SIDEBAR_MIN))
}

/// Keeps a dragged width of the sidebar within its limits while it lies over the page, as a drawer: a strip
/// of the page stays beside it, to close it with a click.
pub fn drawer_dragged_width(width: f32, window_width: f32) -> f32 {
    let widest = (window_width - 2.0 * GAP - DRAWER_ROOM).min(SIDEBAR_MAX);
    width.clamp(SIDEBAR_MIN, widest.max(SIDEBAR_MIN))
}

/// Keeps a dragged width of the output pane within its limits.
pub fn dragged_width(width: f32, window_width: f32, room: f32) -> f32 {
    let widest = room.min(window_width * OUTPUT_SHARE).max(OUTPUT_WIDTH);
    width.clamp(OUTPUT_WIDTH, widest)
}

pub struct Workspace {
    app: Entity<AppState>,
    is_peeking: bool,
    /// How the sidebar was shown last, for the time in which it leaves.
    sidebar_kind: SidebarPlace,
    /// The last width of the output pane, for the time in which it leaves.
    pane_width: f32,
    /// The pane lies over the session, also while it leaves.
    pane_over: bool,
    toasts: Vec<ShownToast>,
    /// While the output pane is resized: how far from its edge the mouse holds it.
    edge_grip: Option<f32>,
    /// While the sidebar is resized: how far from its edge the mouse holds it.
    sidebar_grip: Option<f32>,
    /// The files being dragged over the window, for a drop that GPUI does not deliver.
    dragged: Vec<PathBuf>,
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

/// A toast stays here until it has faded out.
struct ShownToast {
    toast: Toast,
    /// With the gap below it. Known once it is drawn.
    height: Rc<Cell<Pixels>>,
}

pub fn open_window(app: Entity<AppState>, cx: &mut App) {
    let options = WindowOptions {
        window_bounds: Some(window_bounds(app.read(cx).preferences.window, cx)),
        window_min_size: Some(size(px(480.0), px(400.0))),
        // Linux finds the icon with it: the name of the .desktop file.
        app_id: Some("codez".into()),
        window_background: theme::window_background(cx),
        ..title_bar::window_options()
    };
    let opened = gpui_kit::open_window(options, cx, move |window, cx| {
        window.set_window_title("Codez");
        crate::platform::glass::set_native_glass(window, theme::has_blur(cx));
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
    let centered = || WindowBounds::centered(None, size(px(1440.0), px(900.0)), cx);
    let Some(place) = place else { return centered() };
    let bounds = Bounds::new(point(px(place.x), px(place.y)), size(px(place.width), px(place.height)));
    // A screen that was unplugged, or a window that was minimized, would open where nobody sees it.
    let is_usable = place.width >= 400.0 && place.height >= 300.0;
    let title_bar = Bounds::new(bounds.origin, size(bounds.size.width, px(40.0)));
    let is_seen = cx.displays().iter().any(|display| display.bounds().intersects(&title_bar));
    if !is_usable || !is_seen {
        return centered();
    }
    match place.maximized {
        true => WindowBounds::Maximized(bounds),
        false => WindowBounds::Windowed(bounds),
    }
}

/// Saves the size and position when the window closes, or when the app quits in any way.
fn remember_place(app: &Entity<AppState>, window: &mut Window, cx: &mut App) {
    let on_close = app.clone();
    window.on_window_should_close(cx, move |window, cx| {
        save_place(&on_close, window, cx);
        true
    });
    let handle = window.window_handle();
    // The place is saved below, as for any other quit.
    cx.on_action(|_: &Quit, cx| cx.quit());
    // Any quit: the Quit action, the Dock, or when the user logs out.
    let on_app_quit = app.clone();
    cx.on_app_quit(move |cx| {
        let _ = handle.update(cx, |_, window, cx| save_place(&on_app_quit, window, cx));
        async {}
    })
    .detach();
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
        // A sidebar that lies over a narrow window goes away once a session is picked, or another page shown.
        let mut shown = (app.read(cx).current.clone(), app.read(cx).route);
        cx.observe(&app, move |workspace: &mut Self, app, cx| {
            let now = (app.read(cx).current.clone(), app.read(cx).route);
            if now != shown {
                shown = now;
                workspace.is_peeking = false;
            }
            cx.notify();
        })
        .detach();
        // The user may have changed the system's transparency while Codez was behind another app.
        cx.observe_window_activation(window, |workspace: &mut Self, window, cx| {
            if window.is_window_active() {
                let preferences = workspace.app.read(cx).preferences.clone();
                cx.defer(move |cx| theme::follow_transparency(&preferences, cx));
            }
        })
        .detach();
        let model_picker = cx.new(|cx| ModelPicker::new(app.clone(), window, cx));
        Self {
            is_peeking: false,
            sidebar_kind: SidebarPlace::Beside,
            pane_width: 0.0,
            pane_over: false,
            toasts: Vec::new(),
            edge_grip: None,
            sidebar_grip: None,
            dragged: Vec::new(),
            onboarding: cx.new(|cx| Onboarding::new(app.clone(), window, cx)),
            sidebar: cx.new(|cx| Sidebar::new(app.clone(), window, cx)),
            session: cx.new(|cx| SessionView::new(app.clone(), model_picker.into(), window, cx)),
            session_menu: cx.new(|cx| SessionMenu::new(app.clone(), window, cx)),
            output: cx.new(|cx| OutputPane::new(app.clone(), cx)),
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

    /// Closes the side panel while it lies over the session.
    fn close_pane(&mut self, cx: &mut Context<Self>) {
        if self.pane_over && self.is_pane_wanted(cx) {
            self.app.update(cx, |app, cx| {
                app.save_preferences(|preferences| preferences.output_pane_open = false, cx)
            });
        }
    }

    fn is_pane_wanted(&self, cx: &App) -> bool {
        let app = self.app.read(cx);
        app.preferences.output_pane_open && app.current.is_some() && app.route == Route::Session
    }

    /// `None` if the output pane is closed, or if the session would get too narrow beside it.
    fn output_width(&self, sidebar: SidebarPlace, window: &Window, app: &AppState) -> Option<f32> {
        let is_open = app.preferences.output_pane_open && app.current.is_some();
        let room = output_room(window.viewport_size().width.into(), sidebar, app.preferences.sidebar_width);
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
        let sidebar_width = self.app.read(cx).preferences.sidebar_width;
        let room = output_room(window_width, self.sidebar_place(window, cx), sidebar_width);
        let width = dragged_width(window_width - GAP - edge, window_width, room);
        self.app.update(cx, |app, cx| {
            app.preferences.output_pane_width = width;
            cx.notify();
        });
    }

    /// The width is saved once, when the drag ends.
    fn end_resize(&mut self, cx: &mut Context<Self>) {
        if self.edge_grip.take().is_some() | self.sidebar_grip.take().is_some() {
            self.app.update(cx, |app, cx| app.save_preferences(|_| {}, cx));
        }
    }

    /// The gap after the sidebar and a bit of it. Dragging it changes the width; a double click brings
    /// back the first width. The sidebar's content starts `GAP` from the window's left edge, beside the sheet
    /// as over it.
    fn sidebar_edge(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let line = div().absolute().left(px(EDGE_INSET + GAP / 2.0 - 1.0)).top(px(12.0)).bottom(px(12.0));
        let line = line.w(px(2.0)).rounded(px(1.0)).group_hover("sidebar-edge", {
            let color = colors(cx).off;
            move |line| line.bg(color)
        });
        let line = line.when(self.sidebar_grip.is_some(), |line| line.bg(colors(cx).off));
        let grab = cx.listener(|workspace, event: &MouseDownEvent, window: &mut Window, cx| {
            ui::take_press(event, window, cx);
            if event.click_count == 2 {
                workspace.sidebar_grip = None;
                workspace.app.update(cx, |app, cx| {
                    app.save_preferences(|preferences| preferences.sidebar_width = SIDEBAR_WIDTH, cx)
                });
                return;
            }
            let edge = GAP + workspace.app.read(cx).preferences.sidebar_width;
            workspace.sidebar_grip = Some(f32::from(event.position.x) - edge);
        });
        div()
            .id("sidebar-edge")
            .group("sidebar-edge")
            .absolute()
            .right(px(-GAP))
            .top_0()
            .h_full()
            .w(px(GAP + EDGE_INSET))
            .cursor_col_resize()
            .on_mouse_down(MouseButton::Left, grab)
            .on_drag(SidebarEdge, |_, _, _, cx| cx.new(|_| EmptyView))
            .on_drag_move(cx.listener(Self::resize_sidebar))
            .capture_any_mouse_up(cx.listener(|workspace, _, _, cx| workspace.end_resize(cx)))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|workspace, _, _, cx| workspace.end_resize(cx)))
            .child(line)
    }

    fn resize_sidebar(
        &mut self,
        drag: &DragMoveEvent<SidebarEdge>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(grip) = self.sidebar_grip else { return };
        let window_width = f32::from(window.viewport_size().width);
        let width = f32::from(drag.event.position.x) - grip - GAP;
        let width = match self.sidebar_place(window, cx) {
            // Over the page, the session needs no room beside it.
            SidebarPlace::Above => drawer_dragged_width(width, window_width),
            _ => {
                // The output pane beside the session keeps at least its least width.
                let is_pane_beside = self.is_pane_wanted(cx) && !self.pane_over;
                let beside = if is_pane_beside { OUTPUT_WIDTH + GAP } else { 0.0 };
                sidebar_dragged_width(width, window_width, beside)
            }
        };
        self.app.update(cx, |app, cx| {
            if app.preferences.sidebar_width != width {
                app.preferences.sidebar_width = width;
                cx.notify();
            }
        });
    }

    /// How far the sidebar and the output pane are open, from 0 to 1. Asked on every page, so that they do
    /// not slide in again when the user comes back.
    fn slide(&mut self, place: SidebarPlace, window: &mut Window, cx: &mut Context<Self>) -> Slide {
        let output_width = self.output_width(place, window, self.app.read(cx));
        // Too narrow to lie beside the session: the pane lies over it, at most as wide as the window allows.
        let over_width = (output_width.is_none() && self.is_pane_wanted(cx)).then(|| {
            self.app
                .read(cx)
                .preferences
                .output_pane_width
                .min(f32::from(window.viewport_size().width) - 2.0 * GAP)
        });
        self.pane_width = output_width.or(over_width).unwrap_or(self.pane_width);
        self.pane_over = over_width.is_some() || (output_width.is_none() && self.pane_over);
        if place != SidebarPlace::Folded {
            self.sidebar_kind = place;
        }
        let mut open = |id, is_open| {
            let (to, time) = if is_open { (1.0, motion::GENTLE) } else { (0.0, motion::GENTLE / 2) };
            motion::glide(id, to, time, window, cx)
        };
        let sidebar = open("sidebar-slide", place != SidebarPlace::Folded);
        let pane = open("pane-slide", output_width.is_some() || over_width.is_some());
        Slide { place, sidebar, output_width, pane, pane_over: over_width.is_some() }
    }

    /// The sidebar, the sheet and the output pane. The sheet has its last width from the start, because the
    /// chat measures all its rows again when its width changes. Only what lies beside it moves.
    fn main_screen(&self, slide: Slide, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let Slide { place, sidebar, output_width, pane, pane_over } = slide;
        let app = self.app.read(cx);
        let page: AnyElement = match app.route {
            Route::Transcript => fade_in("transcript", self.transcript.clone()),
            Route::Usage => fade_in("usage", self.usage.clone()),
            // It fades in by itself, because it has several pages.
            _ if StateView::is_needed(app) => self.states.clone().into_any_element(),
            _ if app.current.is_none() => fade_in("home", cached(&self.session)),
            _ => fade_in("session", cached(&self.session)),
        };
        let has_pane = app.route == Route::Session && app.current.is_some();
        let room = |width: f32| div().flex_none().w(px(width));
        let is_usage = app.route == Route::Usage;
        let sidebar_width = app.preferences.sidebar_width;
        let top = WindowTop::of(window);

        div()
            .relative()
            .flex()
            .size_full()
            .gap(px(GAP))
            .px(px(GAP))
            .pt(top.sheet_gap())
            .pb(px(GAP))
            .when(place == SidebarPlace::Beside, |screen| screen.child(room(sidebar_width)))
            .child(
                sheet(cx)
                    .flex_1()
                    .when(is_usage && place != SidebarPlace::Beside, |sheet| sheet.pt(top.scroll_gap()))
                    .child(page),
            )
            .when(has_pane, |screen| {
                let is_open = output_width.is_some() || pane_over;
                screen.children(output_width.map(room)).when(is_open || pane > 0.0, |screen| {
                    screen.child(self.output_pane(is_open, pane, top, cx))
                })
            })
            .when(place != SidebarPlace::Folded || sidebar > 0.0, |screen| {
                screen.child(match self.sidebar_kind {
                    SidebarPlace::Above => self.sidebar_above(place, sidebar, top, cx),
                    _ => self.sidebar_beside(place, sidebar, top, cx),
                })
            })
            .into_any_element()
    }

    fn output_pane(&self, is_open: bool, shown: f32, top: WindowTop, cx: &mut Context<Self>) -> Div {
        let (top_gap, bottom_gap) = match self.pane_over {
            true => (top.sheet_gap() + px(HEADER_HEIGHT), px(PANE_ABOVE_COMPOSER)),
            false => (top.sheet_gap(), px(GAP)),
        };
        // A click on the chat closes it. The header is left out: its own button closes it there.
        let header_end = top.sheet_gap() + px(HEADER_HEIGHT);
        let close = cx.listener(move |workspace, event: &MouseDownEvent, _, cx| {
            if event.position.y > header_end {
                workspace.close_pane(cx);
            }
        });
        div()
            .absolute()
            .top(top_gap)
            .bottom(bottom_gap)
            .right(px(GAP - SLIDE * (1.0 - shown)))
            .w(px(self.pane_width))
            .opacity(shown)
            .when(self.pane_over, |pane| {
                // Over the page, the glass would show the chat through the pane.
                let solid = tokens::solid(colors(cx).panel);
                let pane = pane.rounded(px(SHEET_CORNER)).bg(solid).shadow(tokens::high_shadow()).occlude();
                pane.when(is_open, |pane| pane.on_mouse_down_out(close))
            })
            .child(cached(&self.output))
            .map(|pane| match is_open {
                true => pane.child(self.output_edge(self.pane_width, cx)),
                false => pane.child(shield()),
            })
    }

    fn sidebar_beside(
        &self,
        place: SidebarPlace,
        shown: f32,
        top: WindowTop,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let width = self.app.read(cx).preferences.sidebar_width;
        div()
            .absolute()
            .top(top.sheet_gap())
            .bottom(px(GAP))
            .left(px(GAP - SLIDE * (1.0 - shown)))
            .w(px(width))
            .pt(top.sidebar_gap())
            .opacity(shown)
            .child(self.sidebar.clone())
            .map(|sidebar| match place {
                // The sheet is below it already.
                SidebarPlace::Folded => sidebar.bg(tokens::solid(colors(cx).shell)).child(shield()),
                _ => sidebar.child(self.sidebar_edge(cx)),
            })
            .into_any_element()
    }

    fn sidebar_above(
        &self,
        place: SidebarPlace,
        shown: f32,
        top: WindowTop,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let width = self.app.read(cx).preferences.sidebar_width;
        let sidebar = div()
            .absolute()
            .top_0()
            .left(px(-SLIDE * (1.0 - shown)))
            // A drawer from the window's edge: full height, rounded only where it ends.
            .bottom_0()
            .w(px(width + 2.0 * GAP))
            .px(px(GAP))
            .pt(top.sheet_gap() + top.sidebar_gap())
            .pb(px(GAP))
            .bg(tokens::solid(colors(cx).shell))
            .rounded_tr(px(SHEET_CORNER))
            .rounded_br(px(SHEET_CORNER))
            .shadow(tokens::high_shadow())
            .occlude()
            .opacity(shown)
            .child(self.sidebar.clone())
            .map(|sidebar| match place {
                SidebarPlace::Folded => sidebar.child(shield()),
                // Its edge lies inside the drawer, so that a press on it does not close the drawer.
                _ => sidebar
                    .child(div().absolute().top_0().bottom_0().right(px(GAP)).child(self.sidebar_edge(cx)))
                    .on_mouse_down_out(cx.listener(|workspace, _, _, cx| {
                        workspace.is_peeking = false;
                        cx.notify();
                    })),
            });
        deferred(sidebar).into_any_element()
    }

    /// Brings a folded sidebar back.
    fn menu_button(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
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
        let shown = motion::presence("menu", is_folded, motion::STANDARD, window, cx)?;
        let menu = ui::round_button("menu", IconName::Menu, cx).size(px(MENU_SIZE)).opacity(shown);
        has_sidebar.then(|| menu.when(is_folded, |menu| menu.on_click(open_sidebar)))
    }

    /// Windows: the strip with the window's own buttons. It has the colour of the shell, so it is not
    /// seen as a bar.
    fn title_bar(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shell = colors(cx).shell;
        TitleBar::new().bg(shell).border_color(shell).children(self.menu_button(window, cx))
    }

    fn toasts(
        &mut self,
        left: f32,
        right: f32,
        bottom: f32,
        window: &mut Window,
        cx: &mut App,
    ) -> impl IntoElement {
        let current = self.app.read(cx).toasts.clone();
        for toast in &current {
            if self.toasts.iter().all(|shown| shown.toast.id != toast.id) {
                self.toasts.push(ShownToast { toast: toast.clone(), height: Rc::default() });
            }
        }
        let mut rows = Vec::new();
        self.toasts.retain(|shown| {
            let is_open = current.iter().any(|toast| toast.id == shown.toast.id);
            let id = ("toast", shown.toast.id.to_string());
            let open = motion::presence(id, is_open, motion::GENTLE, window, cx);
            rows.extend(open.map(|open| shown.row(is_open, open, &self.app, cx)));
            open.is_some()
        });
        let place = div().absolute().bottom(px(bottom - TOAST_GAP)).left(px(left)).right(px(right));
        place.flex().flex_col().items_center().children(rows)
    }
}

/// Between two toasts.
const TOAST_GAP: f32 = 8.0;
/// From the bottom of a session page: above its message box and the line under it.
const TOAST_ABOVE_COMPOSER: f32 = 190.0;
/// Over the session, the side panel leaves its header and the message box free.
const PANE_ABOVE_COMPOSER: f32 = 170.0;

impl ShownToast {
    /// Its place opens and closes with it, so the toasts above move up and down with it. A new toast comes
    /// up from below. One that leaves stays where it is.
    fn row(&self, is_open: bool, open: f32, app: &Entity<AppState>, cx: &App) -> AnyElement {
        let Toast { id, text, is_success, archived, .. } = self.toast.clone();
        let undo = archived.is_some().then(|| {
            let app = app.clone();
            ui::toast_button("undo", "Undo", cx)
                .on_click(move |_, _, cx| app.update(cx, |app, cx| app.undo_archive(id, cx)))
                .into_any_element()
        });
        let height = self.height.clone();
        let measure = canvas(move |bounds, _, _| height.set(bounds.size.height), |_, _, _, _| {});
        let toast = div()
            .relative()
            .flex_none()
            .pb(px(TOAST_GAP))
            .child(measure.absolute().size_full())
            .child(ui::toast(text, is_success, undo, cx));
        let app = app.clone();
        let place = div().id(id).flex_none().opacity(open);
        let height = self.height.get();
        // Below Full animations its place does not grow or shrink: it only fades.
        let open_place = motion::moving(open);
        match is_open {
            true => place
                .when(open_place < 1.0, |place| place.h(height * open_place))
                .on_hover(move |is_hovered, _, cx| {
                    app.update(cx, |app, _| app.hover_toast(id, *is_hovered));
                })
                .child(toast),
            false => {
                place.h(height * open_place).child(toast.top(-height * (1.0 - open_place)).child(shield()))
            }
        }
        .into_any_element()
    }
}

/// How far the sidebar and the output pane are open.
struct Slide {
    place: SidebarPlace,
    sidebar: f32,
    /// `None` if the pane is closed, or closes.
    output_width: Option<f32>,
    pane: f32,
    /// The pane lies over the session, because the window is too narrow for both.
    pane_over: bool,
}

/// Lies over something that is leaving, so that it takes no clicks.
fn shield() -> Div {
    div().absolute().inset_0().occlude()
}

/// A page that comes in the place of another one fades in. `id` tells the pages apart. The sheet below it
/// must not fade, else the whole window blinks.
pub fn fade_in(id: &'static str, page: impl IntoElement) -> AnyElement {
    let page = div().size_full().child(page);
    motion::fade_in(page, id, motion::QUICK).into_any_element()
}

/// A view that draws again only when it changes, or when its room does. Scrolling the chat then does not
/// draw the output pane again, nor the other way round.
fn cached<V: Render>(view: &Entity<V>) -> impl IntoElement + use<V> {
    AnyView::from(view.clone()).cached(StyleRefinement::default().size_full())
}

/// A page on the shell.
pub fn sheet(cx: &App) -> Div {
    div()
        .h_full()
        .min_w_0()
        .rounded(px(SHEET_CORNER))
        .border_1()
        .border_color(colors(cx).sheet_edge)
        .bg(colors(cx).sheet)
        .overflow_hidden()
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let AppState { route, .. } = *self.app.read(cx);
        let glass = cx.try_global::<theme::Theme>().is_some_and(|theme| theme.glass);
        let top = WindowTop::of(window);
        let place = self.sidebar_place(window, cx);
        // The sidebar notes the open session's row again if it draws it.
        self.app.read(cx).menu_places.row.replace(None);
        let slide = self.slide(place, window, cx);
        // Toasts are centred on the page, not on the window with the sidebar and the side panel in it.
        let app = self.app.read(cx);
        let has_pane = route == Route::Session && app.current.is_some();
        let toast_left = if route != Route::Onboarding && place == SidebarPlace::Beside {
            SIDEBAR_WIDTH + GAP
        } else {
            0.0
        };
        let toast_right = slide.output_width.filter(|_| has_pane).map_or(0.0, |width| width + GAP);
        // Above the message box, never over it.
        let toast_bottom = if has_pane { TOAST_ABOVE_COMPOSER } else { 24.0 };
        let has_sidebar =
            route == Route::Settings && !title_bar::is_compact(window) || place != SidebarPlace::Folded;
        let above_sidebar = if has_sidebar { 1.0 } else { 0.0 };
        let above_sidebar = motion::glide("window-buttons", above_sidebar, motion::STANDARD, window, cx);
        title_bar::place_buttons(above_sidebar, window);
        let screen = match route {
            Route::Onboarding => {
                let gap = if title_bar::is_compact(window) { top.scroll_gap() } else { px(0.0) };
                let page =
                    sheet(cx).size_full().pt(gap).child(fade_in("onboarding", self.onboarding.clone()));
                let screen = div().size_full().px(px(GAP)).pt(top.sheet_gap()).pb(px(GAP));
                screen.child(page).into_any_element()
            }
            Route::Settings => self.settings.clone().into_any_element(),
            _ => self.main_screen(slide, window, cx),
        };
        // On a Mac the menu button lies on the page, beside the window buttons.
        let floating_menu = (top != WindowTop::Bar).then(|| self.menu_button(window, cx)).flatten();
        // In a narrow window the sidebar lies over the page: its shortcut and Esc open and close it there.
        let peek = cx.listener(|workspace, Run(action): &Run, window, cx| {
            let is_narrow = f32::from(window.viewport_size().width) < COMPACT_WIDTH;
            // The find bar would open under the side panel.
            if *action == UserAction::FindInSession && workspace.pane_over {
                workspace.close_pane(cx);
                return;
            }
            match action {
                UserAction::ToggleSidebar if is_narrow => workspace.is_peeking = !workspace.is_peeking,
                UserAction::Stop if workspace.is_peeking => workspace.is_peeking = false,
                _ => return,
            }
            cx.stop_propagation();
            cx.notify();
        });
        // After everything above it had its turn: a menu, a list or a large picture closes first.
        let close_pane = cx.listener(|workspace, Run(action): &Run, _, cx| {
            let app = workspace.app.read(cx);
            let is_above = app.popup.is_some() || app.overlay.is_some();
            if *action == UserAction::Stop && !is_above && workspace.pane_over && workspace.is_pane_wanted(cx)
            {
                workspace.close_pane(cx);
            } else {
                // An action stops here unless it is let through.
                cx.propagate();
            }
        });
        // Files dropped anywhere, the sidebar too, go to the message box. Its frame takes them first.
        let drop = cx.listener(|workspace, dropped: &ExternalPaths, window, cx| {
            if workspace.app.read(cx).route == Route::Session {
                let paths = dropped.paths().to_vec();
                SessionView::add_dropped(&workspace.session, paths, window, cx);
            }
        });
        // Right after a key press GPUI sees no element under the mouse, so no `on_drop` runs. The drop is
        // caught here instead, with the paths of the last drag move.
        let drag = cx.listener(|workspace, drag: &DragMoveEvent<ExternalPaths>, _, cx| {
            workspace.dragged = drag.drag(cx).paths().to_vec();
        });
        let this = cx.entity();
        let catch = canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                window.on_mouse_event(move |_: &MouseUpEvent, phase, window, cx| {
                    let is_lost = phase == DispatchPhase::Capture
                        && cx.has_active_drag()
                        && window.last_input_was_keyboard();
                    if !is_lost {
                        return;
                    }
                    let paths = this.update(cx, |workspace, _| std::mem::take(&mut workspace.dragged));
                    let workspace = this.read(cx);
                    let (session, route) = (workspace.session.clone(), workspace.app.read(cx).route);
                    if !paths.is_empty() && route == Route::Session {
                        cx.stop_active_drag(window);
                        SessionView::add_dropped(&session, paths, window, cx);
                    }
                });
            },
        );
        div()
            .capture_action(peek)
            .on_drag_move(drag)
            .child(catch.absolute().size_0())
            .on_action(close_pane)
            .on_drop(drop)
            .relative()
            .flex()
            .flex_col()
            .size_full()
            // With glass the kit's root paints the shell already, and a second coat would hide the desktop.
            .when(!glass, |page| page.bg(colors(cx).shell))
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
            .child(self.toasts(toast_left, toast_right, toast_bottom, window, cx))
            .child(self.palette.clone())
            .children(crate::demo::caption(cx))
    }
}
