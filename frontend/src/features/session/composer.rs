//! Where the user writes: the text field, the model, and Send, which turns into Stop.

use gpui_kit::{
    Anchor, AnimationExt, AnyElement, AnyView, App, ClickEvent, Context, Div, Entity, FontWeight, Stateful,
    Transformation, Window, anchored,
    component::{
        input::{InputEvent, Textarea, TextareaState},
        tooltip::Tooltip,
    },
    deferred, div, percentage,
    prelude::*,
    px,
};

use super::context::{ContextMeter, ContextWarning, MeterPlace};
use crate::{
    app::{AppEvent, AppState, Overlay, Route, SessionState},
    models,
    platform::MAIN_KEY,
    theme::{
        TextStyles, colors, motion, radius,
        tokens::{low_shadow, scaled},
    },
    ui::{IconName, coming_soon, icon, later_badge},
};

const MOST_LINES: usize = 12;

pub struct Composer {
    app: Entity<AppState>,
    input: Entity<TextareaState>,
    placeholder: &'static str,
    model_picker: AnyView,
    meter: Entity<ContextMeter>,
    warning: Entity<ContextWarning>,
}

impl Composer {
    pub fn new(
        app: Entity<AppState>,
        model_picker: AnyView,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let placeholder = placeholder(app.read(cx));
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(1, MOST_LINES)
                .submit_on_enter(true)
                .placeholder(placeholder)
        });
        if app.read(cx).route == Route::Session {
            input.update(cx, |input, cx| input.focus(window, cx));
        }
        cx.subscribe_in(&input, window, Self::on_input).detach();
        cx.subscribe_in(&app, window, Self::on_app_event).detach();
        cx.observe_in(&app, window, Self::follow_app).detach();
        Self {
            meter: cx.new(|cx| ContextMeter::new(app.clone(), MeterPlace::Composer, window, cx)),
            warning: cx.new(|cx| ContextWarning::new(app.clone(), window, cx)),
            app,
            input,
            placeholder,
            model_picker,
        }
    }

    fn on_input(
        &mut self,
        _: &Entity<TextareaState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(event, InputEvent::PressEnter { shift: false, .. }) {
            self.send(window, cx);
        }
    }

    fn on_app_event(
        &mut self,
        _: &Entity<AppState>,
        event: &AppEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.input.update(cx, |input, cx| {
            if let AppEvent::FillComposer(text) = event {
                input.set_value("", window, cx);
                // Unlike `set_value`, this leaves the cursor behind the text.
                input.insert(text.clone(), window, cx);
            }
            input.focus(window, cx);
        });
    }

    fn follow_app(&mut self, app: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) {
        let placeholder = placeholder(app.read(cx));
        if placeholder != self.placeholder {
            self.placeholder = placeholder;
            self.input.update(cx, |input, cx| input.set_placeholder(placeholder, window, cx));
        }
        cx.notify();
    }

    fn is_working(&self, cx: &App) -> bool {
        self.app.read(cx).session().is_some_and(SessionState::is_working)
    }

    /// The text stays if it could not be sent, for example because a task still runs.
    fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_working(cx) {
            return;
        }
        let text = self.input.read(cx).value();
        self.app.update(cx, |app, cx| app.send(&text, cx));
        if self.is_working(cx) {
            self.input.update(cx, |input, cx| input.set_value("", window, cx));
        }
    }

    fn send_or_stop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_working(cx) { self.app.read(cx).stop() } else { self.send(window, cx) }
    }

    /// Texts to send next. A click only fills the composer.
    fn follow_ups(&self, cx: &mut Context<Self>) -> Option<Div> {
        let texts = self.app.read(cx).session()?.follow_ups();
        if texts.is_empty() {
            return None;
        }
        let (fill, hovered) = (colors(cx).fill, colors(cx).line);
        let chips = texts.iter().map(|text| {
            div()
                .id(*text)
                .flex()
                .items_center()
                .h(px(32.0))
                .px(px(14.0))
                .rounded(radius::PILL)
                .bg(fill)
                .cursor_pointer()
                .hover(move |chip| chip.bg(hovered))
                .child(*text)
                .on_click(cx.listener(move |composer, _, _, cx| {
                    let fill = AppEvent::FillComposer((*text).into());
                    composer.app.update(cx, |_, cx| cx.emit(fill));
                }))
        });
        Some(div().flex().flex_wrap().gap(px(8.0)).pb(px(10.0)).children(chips))
    }

    fn card(&self, is_home: bool, cx: &mut Context<Self>) -> Div {
        let colors = colors(cx).clone();
        let field = Textarea::new(&self.input).appearance(false).text_reading();
        let focus = cx.listener(|composer, _: &ClickEvent, window, cx| {
            composer.input.update(cx, |input, cx| input.focus(window, cx));
        });
        let text = div().id("text").cursor_text().on_click(focus).child(field);
        div()
            .flex()
            .flex_col()
            .w_full()
            .p(px(10.0))
            .rounded(radius::COMPOSER)
            .border_1()
            .border_color(colors.line)
            .bg(colors.sheet)
            .shadow(low_shadow())
            .child(text.when(is_home, |text| text.min_h(px(69.0))))
            .child(self.controls(is_home, cx))
    }

    fn controls(&self, is_home: bool, cx: &mut Context<Self>) -> Div {
        let secondary = colors(cx).secondary;
        let note: AnyElement = match is_home {
            true => {
                let note = div().min_w_0().truncate().text_caption().text_color(secondary);
                note.child("Runs commands without asking").into_any_element()
            }
            false => self.meter.clone().into_any_element(),
        };
        div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .pl(px(5.0))
            .pr(px(4.0))
            .child(coming_soon("attach", attach_button(cx)))
            .child(self.model_pill(cx))
            // In a narrow session this one gives way, not Send.
            .child(div().min_w_0().overflow_hidden().child(coming_soon("effort", effort_pill(cx))))
            .child(div().flex_1())
            .child(note)
            .child(self.send_button(cx))
    }

    fn model_pill(&self, cx: &mut Context<Self>) -> Div {
        let app = self.app.read(cx);
        let (ink, hovered) = (colors(cx).ink, colors(cx).fill);
        let pill = pill()
            .id("model")
            .cursor_pointer()
            .hover(move |pill| pill.bg(hovered))
            .font_weight(FontWeight::MEDIUM)
            .child(div().max_w(px(220.0)).truncate().child(models::label(&app.settings.model).to_owned()))
            .child(icon(IconName::ChevronDown, 12.0, ink))
            .tooltip(|window, cx| Tooltip::new(format!("Switch model ({MAIN_KEY} M)")).build(window, cx))
            .on_click(cx.listener(|composer, _, _, cx| {
                composer.app.update(cx, |app, cx| app.toggle_overlay(Overlay::ModelPicker, cx));
            }));
        let picker = (app.overlay == Some(Overlay::ModelPicker)).then(|| {
            let place = anchored().anchor(Anchor::BottomLeft).snap_to_window_with_margin(px(8.0));
            let picker = deferred(place.child(self.model_picker.clone()));
            div().absolute().top(px(-8.0)).left_0().child(picker)
        });
        div().relative().flex_none().child(pill).children(picker)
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

    /// Its place is always there, so that Send does not move when a task starts.
    fn hint(&self, cx: &App) -> Div {
        let hint = div().flex().items_center().justify_center().h(px(28.0));
        let hint = hint.text_size(scaled(12.0)).text_color(colors(cx).secondary);
        hint.when(self.is_working(cx), |hint| hint.child("Esc stops"))
    }
}

fn placeholder(app: &AppState) -> &'static str {
    match app.current {
        None => "Describe a task, ask a question, or paste an error",
        Some(_) => "Ask a follow-up",
    }
}

fn pill() -> Div {
    div().flex().flex_none().items_center().gap(px(6.0)).h(px(32.0)).px(px(10.0)).rounded(radius::PILL)
}

fn attach_button(cx: &App) -> Div {
    let button = div().flex().items_center().justify_center().size(px(32.0)).rounded_full();
    button.bg(colors(cx).fill).child(icon(IconName::Plus, 16.0, colors(cx).secondary))
}

fn effort_pill(cx: &App) -> Div {
    let signal = icon(IconName::SignalMedium, 14.0, colors(cx).ink);
    pill().child(signal).child("Medium").child(later_badge(cx))
}

impl Render for Composer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_home = self.app.read(cx).current.is_none();
        let composer = div().flex().flex_col().w_full();
        if is_home {
            return composer.child(self.card(true, cx));
        }
        composer
            .child(self.warning.clone())
            .children(self.follow_ups(cx))
            .child(self.card(false, cx))
            .child(self.hint(cx))
    }
}
