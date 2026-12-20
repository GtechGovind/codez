//! The bar below the text: the model, the effort, the context meter, and Send, which turns into Stop.

use gpui_kit::{
    Anchor, App, Bounds, Context, Div, Entity, FontWeight, Hsla, IntoElement, MouseButton, Pixels, Stateful,
    Transformation, Window, anchored, canvas, deferred, div, percentage, prelude::*, px,
};

use super::composer::Composer;
use crate::{
    app::{AppState, Overlay, SessionState},
    models::{self, Effort},
    platform::{KEY_GAP, MAIN_KEY},
    theme::{
        TextStyles, colors, motion, radius,
        tokens::{self, high_shadow, scaled, text_size},
    },
    ui::{self, IconName, fixed_icon, icon, step_slider},
};

/// Between a menu and the edge of the window.
const MARGIN: f32 = 12.0;
/// In a very low window a menu covers its pill, so that it stays usable.
const LEAST_MENU_HEIGHT: f32 = 252.0;
/// The strip at the top, with the window's own buttons.
const TITLE_BAR: f32 = 34.0;

/// What fits in the bar. In a narrow one whole parts are left out, the least important first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fit {
    pub effort_text: bool,
    pub meter_text: bool,
}

impl Fit {
    /// `text_size` is the one of the preferences: larger text needs more room.
    pub fn of(width: f32, text_size: f32) -> Self {
        let width = width * tokens::NORMAL_TEXT_SIZE / text_size;
        Self { effort_text: width >= 440.0, meter_text: width >= 360.0 }
    }
}

impl Composer {
    pub(super) fn controls(&self, is_home: bool, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let meter = (!is_home).then(|| div().flex_none().child(self.meter.clone()));
        div()
            .relative()
            .flex()
            .items_center()
            .gap(px(if is_home { 2.0 } else { 6.0 }))
            .child(self.measure(cx))
            // First, so it stays in place while the meter's text changes width.
            // Its icon lines up with the text above, as the pills' words do on Home.
            .child(self.add_button(cx).when(!is_home, |button| button.ml(px(-7.0))))
            .child(self.model_pill(is_home, window, cx))
            .children(self.effort_pill(is_home, window, cx))
            .child(div().flex_1())
            .children(meter)
            .child(self.send_button(is_home, window, cx))
    }

    /// Tells the composer where the bar is, for what depends on it.
    fn measure(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let composer = cx.entity().downgrade();
        let prepaint = move |bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App| {
            // Later, because nothing can change while the window is drawn.
            window.defer(cx, move |window, cx| {
                let _ = composer.update(cx, |composer, cx| composer.set_bar(bounds, window, cx));
            });
        };
        div().absolute().inset_0().child(canvas(prepaint, |_, (), _, _| {}).size_full())
    }

    fn model_pill(&self, is_home: bool, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let app = self.app.read(cx);
        let label = models::short_label(app.model()).to_owned();
        let is_free = models::find(app.model()).is_some_and(|model| model.is_free);
        let is_open = app.overlay == Some(Overlay::ModelPicker);
        let ink = if is_home { colors(cx).quiet } else { colors(cx).composer_text };
        let open = motion::presence("model-menu", is_open, motion::STANDARD, window, cx);
        // In a session the name is in line with the text above it, so only the fill sticks out.
        let pill = pill("model", Overlay::ModelPicker, open, is_home, if is_home { 0.0 } else { 10.0 }, cx)
            .when(!is_home, |pill| pill.pl_0())
            .font_weight(FontWeight::MEDIUM)
            .child(div().min_w_0().max_w(px(220.0)).truncate().child(label))
            .children(is_free.then(|| ui::free_badge(cx)))
            .child(chevron(11.0, ink, open))
            // Not over its own open menu.
            .when(!is_open, |pill| pill.tooltip(ui::tooltip(format!("Switch model ({MAIN_KEY}{KEY_GAP}M)"))));
        let picker = open.map(|t| self.menu(is_home, self.model_picker.clone(), is_open, t, window));
        div().relative().min_w_0().child(pill).children(picker)
    }

    /// `None` for a model without levels.
    fn effort_pill(&self, is_home: bool, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let is_open = self.app.read(cx).overlay == Some(Overlay::Effort);
        let open = motion::presence("effort-menu", is_open, motion::STANDARD, window, cx);
        let app = self.app.read(cx);
        if models::efforts(app.model()).is_empty() {
            return None;
        }
        let level = models::split_effort(app.model()).1;
        let label = models::effort_label(level);
        // The same sign and weight as on Home, only the colour differs, like the model's name.
        let ink = if is_home { colors(cx).quiet } else { colors(cx).composer_text };
        let pill = pill("effort", Overlay::Effort, open, is_home, 0.0, cx)
            .font_weight(FontWeight::MEDIUM)
            .child(icon(IconName::Effort, 13.0, ink))
            .when(self.fit.effort_text, |pill| pill.child(label))
            .when(!is_open, |pill| {
                pill.tooltip(ui::tooltip(format!("Effort: {label}. How much the AI thinks")))
            });
        let menu = open.map(|t| self.menu(is_home, self.effort_menu(is_open, cx), is_open, t, window));
        Some(div().relative().flex_none().child(pill).children(menu))
    }

    fn effort_menu(&self, is_open: bool, cx: &App) -> Div {
        let (app, menu_app) = (self.app.clone(), self.app.clone());
        let use_effort = move |effort, cx: &mut App| app.update(cx, |app, cx| app.use_effort(effort, cx));
        menu_card(cx)
            .when(is_open, |menu| {
                menu.on_mouse_up_out(MouseButton::Left, move |_, _, cx| {
                    close_later(&menu_app, Overlay::Effort, cx);
                })
            })
            .children(effort_slider(self.app.read(cx).model(), use_effort, cx))
    }

    /// Opens downwards on Home, where the room is, and upwards in a session. It gets no higher than the
    /// room there, so that it does not cover its pill. `t` is how far it is open.
    fn menu(&self, is_home: bool, content: impl IntoElement, is_open: bool, t: f32, window: &Window) -> Div {
        let (anchor, top, room) = match is_home {
            true => (Anchor::TopLeft, 38.0, window.viewport_size().height - self.bar.bottom()),
            false => (Anchor::BottomLeft, -8.0, self.bar.top() - px(TITLE_BAR)),
        };
        let content = div()
            .flex()
            .flex_col()
            .max_h((room - px(6.0 + MARGIN)).max(px(LEAST_MENU_HEIGHT)))
            .child(content);
        let content = motion::surface(content, is_open, t);
        let place = anchored().anchor(anchor).snap_to_window_with_margin(px(MARGIN)).child(content);
        div().absolute().top(px(top)).left_0().child(deferred(place))
    }

    /// The arrow turns away and a square grows in its place, so Stop is already under the mouse.
    fn send_button(&self, is_home: bool, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let is_working = self.is_working(cx);
        let is_stopping = self.app.read(cx).session().is_some_and(SessionState::is_stopping);
        let (ink, on_ink) = (colors(cx).composer_text, colors(cx).on_ink);
        let tooltip = if is_working { "Stop (Esc)" } else { "Send (Enter)" };
        let stop = if is_working { 1.0 } else { 0.0 };
        let stop = motion::glide("stop", stop, motion::STANDARD, window, cx);
        // The button and its sign grow with the text, like every other icon.
        let k = self.app.read(cx).preferences.text_size / 16.0;
        let arrow = fixed_icon(IconName::ArrowUp, 17.0 * k, on_ink.opacity(1.0 - stop))
            .with_transformation(Transformation::rotate(percentage(0.25 * stop)));
        let side = 9.0 * k * stop;
        let middle = 8.5 * k - side / 2.0;
        let square = div()
            .absolute()
            .top(px(middle))
            .left(px(middle))
            .size(px(side))
            .rounded(px(2.0 * k))
            .bg(on_ink.opacity(stop));
        let symbol = div().relative().size(px(17.0 * k)).child(arrow).child(square);
        div()
            .id("send-or-stop")
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(if is_home { 36.0 } else { 34.0 } * k))
            .rounded_full()
            .bg(ink)
            .when(is_stopping, |button| button.opacity(0.45))
            // Nothing to send yet.
            .when(!is_working && self.has_nothing_to_send(cx), |button| button.opacity(0.3))
            .cursor_pointer()
            // GPUI cannot scale a button, so a press changes its colour instead.
            .hover(move |button| button.bg(ink.opacity(0.88)))
            .active(move |button| button.bg(ink.opacity(0.76)))
            .tooltip(ui::tooltip(tooltip))
            .on_click(cx.listener(|composer, _, window, cx| composer.send_or_stop(window, cx)))
            .child(symbol)
    }
}

/// Closes a menu after the click itself: a click on its pill closes the menu too, and must not find it
/// closed already and open it again.
pub fn close_later(app: &Entity<AppState>, overlay: Overlay, cx: &mut App) {
    let app = app.clone();
    cx.defer(move |cx| {
        app.update(cx, |app, cx| {
            if app.overlay == Some(overlay) {
                app.close_overlay(cx);
            }
        });
    });
}

/// Points down, and turns up while the menu is open.
pub fn chevron(size: f32, color: Hsla, open: Option<f32>) -> impl IntoElement {
    let turn = percentage(0.5 * open.unwrap_or_default());
    icon(IconName::ChevronDown, size, color).with_transformation(Transformation::rotate(turn))
}

/// Opens and closes the menu of the pill. It is filled while the menu is `open`. The fill sticks out on
/// the left by `bleed`.
fn pill(
    id: &'static str,
    overlay: Overlay,
    open: Option<f32>,
    is_home: bool,
    bleed: f32,
    cx: &mut Context<Composer>,
) -> Stateful<Div> {
    let hovered = colors(cx).secondary;
    let (filled, pressed) = (colors(cx).fill, colors(cx).line);
    let fill = div()
        .id("fill")
        .absolute()
        .inset_0()
        .left(px(-bleed))
        .rounded(radius::PILL)
        .bg(filled.opacity(open.unwrap_or_default()))
        .group_hover(id, move |fill| fill.bg(filled))
        .group_active(id, move |fill| fill.bg(pressed));
    let size = if is_home { text_size::UI } else { text_size::BODY };
    div()
        .id(id)
        .group(id)
        .relative()
        .flex()
        .items_center()
        .gap(px(if is_home { 7.0 } else { 8.0 }))
        .h(px(32.0))
        .px(px(10.0))
        .text_size(scaled(size))
        .cursor_pointer()
        .hover(move |pill| pill.text_color(hovered))
        .on_click(cx.listener(move |composer, _, _, cx| {
            composer.app.update(cx, |app, cx| app.toggle_overlay(overlay, cx));
        }))
        .child(fill)
}

/// The card of the model menu and of the effort menu.
pub fn menu_card(cx: &App) -> Div {
    let colors = colors(cx);
    div()
        .relative()
        .flex()
        .flex_col()
        .min_h_0()
        .w(px(272.0))
        .p(px(6.0))
        .rounded(radius::GROUP)
        .border_1()
        .border_color(colors.line)
        .bg(colors.card)
        .text_color(colors.ink)
        .text_body()
        .shadow(high_shadow())
        .occlude()
}

/// How much the model thinks, from its default to the most it can. `None` for a model without levels.
pub fn effort_slider(
    model: &str,
    on_change: impl Fn(Option<Effort>, &mut App) + 'static,
    cx: &App,
) -> Option<Div> {
    let (name, current) = models::split_effort(model);
    let levels = models::efforts(name);
    let step = current.and_then(|current| levels.iter().position(|level| *level == current));
    let step = step.map_or(0, |place| place + 1);
    let select = move |step: usize, _: &mut Window, cx: &mut App| {
        on_change(step.checked_sub(1).and_then(|place| levels.get(place)).copied(), cx);
    };
    let label = div().flex_none().w(px(64.0)).text_right().text_size(scaled(13.0));
    let label = label.font_weight(FontWeight::MEDIUM).child(models::effort_label(current));
    let row = div().flex().flex_none().items_center().gap(px(10.0)).h(px(40.0)).px(px(10.0));
    (!levels.is_empty()).then(|| row.child(step_slider(step, levels.len(), select, cx)).child(label))
}
