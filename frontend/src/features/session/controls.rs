//! The bar below the text: the model, the effort, the context meter, and Send, which turns into Stop.

use gpui_kit::{
    Anchor, AnimationExt, AnyElement, App, Bounds, Context, Div, FontWeight, IntoElement, MouseButton,
    Pixels, Stateful, Transformation, Window, anchored, canvas, component::tooltip::Tooltip, deferred, div,
    percentage, prelude::*, px,
};

use super::composer::Composer;
use crate::{
    app::Overlay,
    models,
    platform::MAIN_KEY,
    theme::{
        TextStyles, colors, motion, radius,
        tokens::{self, high_shadow},
    },
    ui::{IconName, icon},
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
    /// "Runs commands without asking", on Home.
    pub note: bool,
    pub effort_text: bool,
    pub meter_text: bool,
}

impl Fit {
    /// `text_size` is the one of the preferences: larger text needs more room.
    pub fn of(width: f32, text_size: f32) -> Self {
        let width = width * tokens::NORMAL_TEXT_SIZE / text_size;
        Self { note: width >= 570.0, effort_text: width >= 490.0, meter_text: width >= 400.0 }
    }
}

impl Composer {
    pub(super) fn controls(&self, is_home: bool, window: &Window, cx: &mut Context<Self>) -> Div {
        let note: Option<AnyElement> = match is_home {
            true => self.fit.note.then(|| {
                let note = div().flex_none().text_caption().text_color(colors(cx).secondary);
                note.child("Runs commands without asking").into_any_element()
            }),
            false => Some(div().flex_none().child(self.meter.clone()).into_any_element()),
        };
        div()
            .relative()
            .flex()
            .items_center()
            .gap(px(6.0))
            .pr(px(4.0))
            .child(self.measure(cx))
            .child(self.model_pill(is_home, window, cx))
            .children(self.effort_pill(is_home, window, cx))
            .child(div().flex_1())
            .children(note)
            .child(self.send_button(cx))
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

    fn model_pill(&self, is_home: bool, window: &Window, cx: &mut Context<Self>) -> Div {
        let app = self.app.read(cx);
        let label = models::label(app.model()).to_owned();
        let is_open = app.overlay == Some(Overlay::ModelPicker);
        let pill = pill("model", Overlay::ModelPicker, cx)
            .font_weight(FontWeight::MEDIUM)
            .child(div().min_w_0().max_w(px(220.0)).truncate().child(label))
            .child(icon(IconName::ChevronDown, 12.0, colors(cx).ink))
            .tooltip(|window, cx| Tooltip::new(format!("Switch model ({MAIN_KEY} M)")).build(window, cx));
        let picker = is_open.then(|| self.menu(is_home, self.model_picker.clone(), window));
        div().relative().min_w_0().child(pill).children(picker)
    }

    /// `None` for a model without levels.
    fn effort_pill(&self, is_home: bool, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        let app = self.app.read(cx);
        if models::efforts(app.model()).is_empty() {
            return None;
        }
        let level = models::split_effort(app.model()).1;
        let label = level.map_or("Default effort", |level| models::effort_label(Some(level)));
        let is_open = app.overlay == Some(Overlay::Effort);
        let pill = pill("effort", Overlay::Effort, cx)
            .child(icon(IconName::SignalMedium, 14.0, colors(cx).ink))
            .when(self.fit.effort_text, |pill| pill.child(label))
            .tooltip(move |window, cx| {
                Tooltip::new(format!("Effort: {label}. How much the AI thinks")).build(window, cx)
            });
        let menu = is_open.then(|| {
            let levels = self.effort_menu(cx);
            self.menu(is_home, levels, window)
        });
        Some(div().relative().flex_none().child(pill).children(menu))
    }

    fn effort_menu(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = colors(cx).clone();
        let (model, current) = models::split_effort(self.app.read(cx).model());
        let levels = [None].into_iter().chain(models::efforts(model).iter().copied().map(Some));
        let rows: Vec<_> = levels
            .map(|level| {
                div()
                    .id(models::effort_label(level))
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_between()
                    .h(px(32.0))
                    .px(px(10.0))
                    .rounded(radius::ROW)
                    .cursor_pointer()
                    .hover(move |row| row.bg(colors.fill))
                    .child(models::effort_label(level))
                    .when(level == current, |row| row.child(icon(IconName::Check, 14.0, colors.ink)))
                    .on_click(cx.listener(move |composer, _, _, cx| {
                        composer.app.update(cx, |app, cx| app.use_effort(level, cx));
                    }))
            })
            .collect();
        let note = div().px(px(10.0)).pt(px(4.0)).pb(px(6.0)).text_caption().text_color(colors.secondary);
        div()
            .relative()
            .flex()
            .flex_col()
            .w(px(220.0))
            .p(px(6.0))
            .rounded(radius::GROUP)
            .border_1()
            .border_color(colors.line)
            .bg(colors.sheet)
            .text_color(colors.ink)
            .text_ui()
            .shadow(high_shadow())
            .occlude()
            .on_mouse_up_out(MouseButton::Left, cx.listener(|composer, _, _, cx| composer.close_effort(cx)))
            .children(rows)
            .child(note.child("Higher effort thinks longer and costs more."))
            .with_animation("effort-menu", motion::standard(), |menu, t| {
                menu.opacity(t).top(px(4.0 * (1.0 - t)))
            })
    }

    fn close_effort(&self, cx: &mut Context<Self>) {
        // After the click itself, because a click on the pill closes the menu too.
        let app = self.app.clone();
        cx.defer(move |cx| {
            app.update(cx, |app, cx| {
                if app.overlay == Some(Overlay::Effort) {
                    app.close_overlay(cx);
                }
            });
        });
    }

    /// Opens downwards on Home, where the room is, and upwards in a session. It gets no higher than the
    /// room there, so that it does not cover its pill.
    fn menu(&self, is_home: bool, content: impl IntoElement, window: &Window) -> Div {
        let (anchor, top, room) = match is_home {
            true => (Anchor::TopLeft, 38.0, window.viewport_size().height - self.bar.bottom()),
            false => (Anchor::BottomLeft, -6.0, self.bar.top() - px(TITLE_BAR)),
        };
        let content = div()
            .flex()
            .flex_col()
            .max_h((room - px(6.0 + MARGIN)).max(px(LEAST_MENU_HEIGHT)))
            .child(content);
        let place = anchored().anchor(anchor).snap_to_window_with_margin(px(MARGIN)).child(content);
        div().absolute().top(px(top)).left_0().child(deferred(place))
    }

    /// The arrow turns away and a square grows in its place, so Stop is already under the mouse.
    fn send_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let is_working = self.is_working(cx);
        let (ink, on_ink) = (colors(cx).ink, colors(cx).on_ink);
        let (id, tooltip) = if is_working { ("stop", "Stop (Esc)") } else { ("send", "Send (Enter)") };
        let symbol = div().relative().size(px(16.0));
        let symbol = symbol.with_animation(id, motion::standard(), move |symbol, t| {
            let stop = if is_working { t } else { 1.0 - t };
            let arrow = icon(IconName::ArrowUp, 16.0, on_ink.opacity(1.0 - stop))
                .with_transformation(Transformation::rotate(percentage(0.25 * stop)));
            let side = 10.0 * stop;
            let square = div()
                .absolute()
                .top(px(8.0 - side / 2.0))
                .left(px(8.0 - side / 2.0))
                .size(px(side))
                .rounded(px(2.0))
                .bg(on_ink.opacity(stop));
            symbol.child(arrow).child(square)
        });
        div()
            .id("send-or-stop")
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(34.0))
            .rounded_full()
            .bg(ink)
            .cursor_pointer()
            // GPUI cannot scale a button, so a press changes its colour instead.
            .hover(move |button| button.bg(ink.opacity(0.88)))
            .active(move |button| button.bg(ink.opacity(0.76)))
            .tooltip(move |window, cx| Tooltip::new(tooltip).build(window, cx))
            .on_click(cx.listener(|composer, _, window, cx| composer.send_or_stop(window, cx)))
            .child(symbol)
    }
}

/// Opens and closes the menu of the pill.
fn pill(id: &'static str, overlay: Overlay, cx: &mut Context<Composer>) -> Stateful<Div> {
    let hovered = colors(cx).fill;
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(6.0))
        .h(px(32.0))
        .px(px(10.0))
        .rounded(radius::PILL)
        .cursor_pointer()
        .hover(move |pill| pill.bg(hovered))
        .on_click(cx.listener(move |composer, _, _, cx| {
            composer.app.update(cx, |app, cx| app.toggle_overlay(overlay, cx));
        }))
}
