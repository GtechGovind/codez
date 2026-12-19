//! Where the user writes: the text field, what to send next, and the bar with the controls.

use std::collections::HashMap;

use gpui_kit::{
    AnyView, App, Bounds, ClickEvent, Context, Div, Entity, Focusable, Pixels, SharedString, Window,
    component::input::{InputEvent, MoveDown, MoveUp, Textarea, TextareaState},
    div,
    prelude::*,
    px,
};

use super::{
    context::{ContextMeter, ContextWarning},
    controls::Fit,
    recall::{Arrow, recall},
};
use crate::{
    app::{AppEvent, AppState, Route, SessionState},
    theme::{
        TextStyles, colors, mix, motion, radius,
        tokens::{TEXTAREA_PADDING, hex, low_shadow, ring, scaled, shadow, text_size, tile},
    },
};

const MOST_LINES: usize = 12;
/// The height of a line on Home.
const HOME_LINE: f32 = 24.0;

pub struct Composer {
    pub(super) app: Entity<AppState>,
    input: Entity<TextareaState>,
    placeholder: &'static str,
    /// The session the text is for. `None` on Home.
    session: Option<String>,
    /// The texts that are not sent yet, of the other sessions and Home.
    drafts: HashMap<Option<String>, String>,
    /// The sent message that an arrow key brought back, counted from the last one.
    recalled: Option<usize>,
    /// Enter was pressed while the task runs.
    is_too_early: bool,
    pub(super) model_picker: AnyView,
    pub(super) meter: Entity<ContextMeter>,
    warning: Entity<ContextWarning>,
    /// Where the controls are in the window, as of the last time they were drawn.
    pub(super) bar: Bounds<Pixels>,
    pub(super) fit: Fit,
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
            meter: cx.new(|cx| ContextMeter::new(app.clone(), window, cx)),
            warning: cx.new(|cx| ContextWarning::new(app.clone(), window, cx)),
            session: app.read(cx).current.clone(),
            app,
            input,
            placeholder,
            drafts: HashMap::new(),
            recalled: None,
            is_too_early: false,
            model_picker,
            bar: Bounds::default(),
            // Until the bar is measured, right after it is drawn the first time.
            fit: Fit { effort_text: true, meter_text: true },
        }
    }

    fn on_input(
        &mut self,
        _: &Entity<TextareaState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::PressEnter { shift: false, .. } => self.send(window, cx),
            // The border shows it.
            InputEvent::Focus | InputEvent::Blur => cx.notify(),
            _ => {}
        }
    }

    fn on_app_event(
        &mut self,
        _: &Entity<AppState>,
        event: &AppEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if *event == AppEvent::FindInSession {
            return;
        }
        // The event can come before the news that another session is shown.
        self.follow_session(window, cx);
        if let AppEvent::FillComposer(text) = event {
            self.set_text(text, window, cx);
        }
        self.input.update(cx, |input, cx| input.focus(window, cx));
    }

    fn follow_app(&mut self, _: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) {
        self.follow_session(window, cx);
        self.is_too_early &= self.is_working(cx);
        self.update_placeholder(window, cx);
        cx.notify();
    }

    /// Each session keeps its own text, and so does Home.
    fn follow_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let session = self.app.read(cx).current.clone();
        if session == self.session {
            return;
        }
        let draft = self.drafts.remove(&session).unwrap_or_default();
        let left = std::mem::replace(&mut self.session, session);
        let text = self.input.read(cx).value();
        if !text.is_empty() {
            self.drafts.insert(left, text.to_string());
        }
        self.is_too_early = false;
        self.set_text(&draft, window, cx);
    }

    fn set_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.recalled = None;
        self.input.update(cx, |input, cx| {
            input.set_value("", window, cx);
            // Unlike `set_value`, this leaves the cursor behind the text.
            input.insert(text.to_owned(), window, cx);
        });
    }

    fn update_placeholder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let placeholder = placeholder(self.app.read(cx));
        if placeholder != self.placeholder {
            self.placeholder = placeholder;
            self.input.update(cx, |input, cx| input.set_placeholder(placeholder, window, cx));
        }
    }

    pub(super) fn set_bar(&mut self, bar: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        if bar == self.bar {
            return;
        }
        self.bar = bar;
        self.fit = Fit::of(bar.size.width.into(), self.app.read(cx).preferences.text_size);
        let is_short = !self.fit.meter_text;
        self.meter.update(cx, |meter, cx| meter.set_short(is_short, cx));
        self.update_placeholder(window, cx);
        cx.notify();
    }

    /// Up and down go through the sent messages, as long as the user has not written anything.
    fn on_arrow(&mut self, arrow: Arrow, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.input.read(cx).value();
        let Some(session) = self.app.read(cx).session() else { return };
        let Some(next) = recall(session, self.recalled, &text, arrow) else { return };
        let text = next.and_then(|back| session.sent_message(back)).unwrap_or_default().to_owned();
        self.set_text(&text, window, cx);
        self.recalled = next;
        cx.stop_propagation();
    }

    pub fn text(&self, cx: &App) -> SharedString {
        self.input.read(cx).value()
    }

    pub(super) fn is_working(&self, cx: &App) -> bool {
        self.app.read(cx).session().is_some_and(SessionState::is_working)
    }

    /// The text stays if it could not be sent, for example because a task still runs.
    fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.input.read(cx).value();
        if self.is_working(cx) {
            self.is_too_early = !text.trim().is_empty();
            cx.notify();
            return;
        }
        self.app.update(cx, |app, cx| app.send(&text, cx));
        if self.is_working(cx) {
            self.set_text("", window, cx);
        }
    }

    pub(super) fn send_or_stop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_working(cx) { self.app.update(cx, AppState::stop) } else { self.send(window, cx) }
    }

    /// Texts to send next. A click only fills the composer.
    fn follow_ups(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let session = self.app.read(cx).session();
        let texts = session.map(|session| session.follow_ups().to_vec()).unwrap_or_default();
        let shown = if texts.is_empty() { 0.0 } else { 1.0 };
        let shown = motion::glide("follow-ups", shown, motion::GENTLE, window, cx);
        if texts.is_empty() {
            return None;
        }
        let (text_color, ink) = (colors(cx).secondary, colors(cx).ink);
        let (hovered, pressed) = (colors(cx).fill, colors(cx).line);
        let chips = texts.into_iter().map(|text| {
            div()
                .id(text)
                .flex()
                .items_center()
                .h(px(26.0))
                .px(px(10.0))
                .rounded(radius::PILL)
                .text_size(scaled(13.0))
                .text_color(text_color)
                .cursor_pointer()
                .hover(move |chip| chip.bg(hovered).text_color(ink))
                .active(move |chip| chip.bg(pressed))
                .child(text)
                .on_click(cx.listener(move |composer, _, _, cx| {
                    let fill = AppEvent::FillComposer(text.into());
                    composer.app.update(cx, |_, cx| cx.emit(fill));
                }))
        });
        let chips = div().flex().flex_wrap().gap(px(4.0)).ml(px(5.0)).pb(px(8.0)).children(chips);
        Some(motion::rise(chips, shown))
    }

    fn card(&self, is_home: bool, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let is_focused = self.input.read(cx).focus_handle(cx).is_focused(window);
        let focused = if is_focused { 1.0 } else { 0.0 };
        let focused = motion::glide("focused", focused, motion::STANDARD, window, cx);
        let colors = colors(cx).clone();
        let field = Textarea::new(&self.input).appearance(false);
        let field = match is_home {
            true => field.text_size(scaled(16.0)).line_height(scaled(HOME_LINE)),
            false => field.text_size(scaled(text_size::READING)).line_height(scaled(22.5)),
        };
        let padding = TEXTAREA_PADDING;
        let focus = cx.listener(|composer, _: &ClickEvent, window, cx| {
            composer.input.update(cx, |input, cx| input.focus(window, cx));
        });
        let text = div()
            .id("text")
            .cursor_text()
            .on_click(focus)
            // Captured, because the field uses these keys too.
            .capture_action(cx.listener(|composer, _: &MoveUp, window, cx| {
                composer.on_arrow(Arrow::Up, window, cx);
            }))
            .capture_action(cx.listener(|composer, _: &MoveDown, window, cx| {
                composer.on_arrow(Arrow::Down, window, cx);
            }))
            .child(div().mx(px(-padding.0)).my(px(-padding.1)).child(field));
        let card = div().flex().flex_col().w_full().bg(colors.card).border_1();
        let controls = self.controls(is_home, window, cx);
        if !is_home {
            return card
                .gap(px(12.0))
                // The send button is as far from the right edge as from the bottom, and the text starts where
                // the chat's text does.
                .pt(px(15.0))
                .pr(px(11.0))
                .pb(px(11.0))
                .pl(px(14.0))
                .rounded(radius::COMPOSER)
                .border_color(mix(colors.hairline, colors.line, focused))
                .shadow(low_shadow())
                .child(text.py(px(2.0)))
                .child(controls);
        }
        // The box to write in is the main thing on Home, so it shows that it has the cursor.
        let accent = hex(tile::BLUE);
        card.gap(px(8.0))
            .pt(px(17.0))
            .pr(px(11.0))
            .pb(px(11.0))
            .pl(px(19.0))
            .rounded(px(24.0))
            .border_color(mix(colors.line, accent.opacity(0.6), focused))
            .shadow(vec![ring(accent.opacity(0.1 * focused), 4.0), shadow(0.05, 8.0, 24.0)])
            .child(text.min_h(scaled(3.0 * HOME_LINE)))
            .child(div().ml(px(-10.0)).child(controls))
    }

    fn notice(&self, window: &mut Window, cx: &mut App) -> Div {
        const CARE: &str = "AI can make mistakes. Please review carefully.";
        let notice = div().flex().items_center().justify_center().h(px(28.0));
        let notice = notice.text_caption().text_color(colors(cx).secondary);
        let (number, text) = match (self.is_working(cx), self.is_too_early) {
            (false, _) => (0.0, CARE.into()),
            (true, false) => (1.0, format!("Esc stops  ·  {CARE}")),
            (true, true) => (2.0, "You can send this when the task is done. Esc stops it.".into()),
        };
        // A new text fades in while the number moves to its own.
        let moved = motion::glide("notice", number, motion::STANDARD, window, cx);
        notice.opacity(1.0 - (number - moved).abs().min(1.0)).child(text)
    }
}

/// Empty while a task runs: nothing can be sent then.
fn placeholder(app: &AppState) -> &'static str {
    match app.session() {
        Some(session) if session.is_working() => "",
        _ if app.current.is_some() => "Ask a follow-up",
        _ => "What should Codez do in this folder?",
    }
}

impl Render for Composer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_home = self.app.read(cx).current.is_none();
        let composer = div().flex().flex_col().w_full();
        if is_home {
            return composer.child(self.card(true, window, cx));
        }
        composer
            .child(self.warning.clone())
            .children(self.follow_ups(window, cx))
            .child(self.card(false, window, cx))
            .child(self.notice(window, cx))
    }
}
