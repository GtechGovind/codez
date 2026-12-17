//! Story F7: how full the context is, and what the session costs.

pub mod state;

use gpui_kit::{
    Anchor, AnimationExt, AnyElement, App, Context, Div, Entity, FontWeight, Hsla, IntoElement, Window,
    base::Selectable, component::popover::Popover, div, prelude::*, px,
};

use crate::{
    app::{AppState, Route, SessionState},
    models,
    theme::{
        TextStyles, colors, motion, radius,
        tokens::{high_shadow, scaled},
    },
    ui::{self, Button, ButtonStyle, IconName, Part, coming_soon},
};
use state::{
    ContextFill, Kind, Warnings, cost_text, is_high, percent_text, split_by_kind, summary, tokens_text,
    totals, window_text,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeterPlace {
    /// "Context ▬▬ 48.2k / 200k"
    Header,
    /// "◔ 24% · $0.21"
    Composer,
}

/// Shows how full the context is. A click opens the details.
pub struct ContextMeter {
    app: Entity<AppState>,
    place: MeterPlace,
    ring: RingMove,
}

/// The ring moves from one share to the next. Each move has a number, so that it plays once.
#[derive(Clone, Copy, Default)]
struct RingMove {
    number: usize,
    from: f32,
    to: f32,
}

impl ContextMeter {
    pub fn new(app: Entity<AppState>, place: MeterPlace, _: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&app, |_, _, cx| cx.notify()).detach();
        Self { app, place, ring: RingMove::default() }
    }

    fn move_ring(&mut self, share: f32) {
        if share != self.ring.to {
            self.ring = RingMove { number: self.ring.number + 1, from: self.ring.to, to: share };
        }
    }
}

impl Render for ContextMeter {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let app = self.app.clone();
        let state = app.read(cx);
        let Some(session) = state.session() else { return div().into_any_element() };
        let fill = ContextFill::new(&session.info.usage, &state.settings.model);
        self.move_ring(fill.share().unwrap_or_default());
        let (content, anchor) = match self.place {
            MeterPlace::Header => (header_meter(session, fill, cx), Anchor::TopRight),
            MeterPlace::Composer => (composer_meter(session, fill, self.ring, cx), Anchor::BottomRight),
        };
        Popover::new("context")
            .anchor(anchor)
            .offset(px(8.0))
            .appearance(false)
            .trigger(MeterButton { content, is_open: false })
            .content(move |_, _, cx| details(&app, cx))
            .into_any_element()
    }
}

/// A click on it opens the details.
#[derive(IntoElement)]
struct MeterButton {
    content: Div,
    is_open: bool,
}

impl Selectable for MeterButton {
    fn selected(mut self, selected: bool) -> Self {
        self.is_open = selected;
        self
    }

    fn is_selected(&self) -> bool {
        self.is_open
    }
}

impl RenderOnce for MeterButton {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = colors(cx);
        let hovered = colors.line;
        self.content
            .id("meter")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .h(px(32.0))
            .px(px(10.0))
            .rounded(radius::PILL)
            .bg(if self.is_open { colors.line } else { colors.fill })
            .text_caption()
            .whitespace_nowrap()
            .cursor_pointer()
            .hover(move |button| button.bg(hovered))
    }
}

fn header_meter(session: &SessionState, fill: ContextFill, cx: &App) -> Div {
    let colors = colors(cx);
    let used = div()
        .font_weight(FontWeight::SEMIBOLD)
        .when(fill.share().is_some_and(is_high), |used| used.text_color(colors.working_text))
        .child(tokens_text(fill.tokens));
    let window = fill
        .window
        .map(|window| div().text_color(colors.secondary).child(format!("/ {}", window_text(window))));
    let split = split_by_kind(&session.entries, fill.tokens);
    let bar = fill.window.map(|window| div().w(px(64.0)).child(bar(&split, window, 6.0, cx)));
    let numbers = div().flex().gap(px(5.0)).child(used).children(window);
    div().child("Context").children(bar).child(numbers)
}

fn composer_meter(session: &SessionState, fill: ContextFill, ring: RingMove, cx: &App) -> Div {
    let colors = colors(cx);
    let (ink, amber, track) = (colors.ink, colors.working, colors.line);
    let RingMove { number, from, to } = ring;
    let ring = div().with_animation(("ring", number), motion::gentle(), move |ring, t| {
        let share = from + (to - from) * t;
        ring.child(ui::context_ring(share, if is_high(share) { amber } else { ink }, track))
    });
    div()
        .text_color(colors.secondary)
        .children(fill.window.map(|_| ring))
        .child(summary(&fill, session.info.usage.cost_usd))
}

fn bar(split: &[(Kind, u64)], window: u64, height: f32, cx: &App) -> impl IntoElement + use<> {
    let part = |(kind, tokens): &(Kind, u64)| Part {
        share: *tokens as f32 / window as f32,
        color: kind_color(*kind, cx),
    };
    let parts: Vec<Part> = split.iter().map(part).collect();
    div().child(ui::context_bar(&parts, colors(cx).line, px(height)))
}

fn kind_color(kind: Kind, cx: &App) -> Hsla {
    let colors = colors(cx);
    match kind {
        Kind::SystemPrompt => colors.secondary,
        Kind::UserMessages => colors.accent,
        Kind::Replies => colors.purple,
        Kind::CommandOutput => colors.working,
    }
}

/// The card that a click opens.
fn details(app: &Entity<AppState>, cx: &App) -> AnyElement {
    let state = app.read(cx);
    let Some(session) = state.session() else { return div().into_any_element() };
    let usage = &session.info.usage;
    let fill = ContextFill::new(usage, &state.settings.model);
    let split = split_by_kind(&session.entries, fill.tokens);
    let colors = colors(cx);
    let cost = div()
        .flex()
        .justify_between()
        .child("This session")
        .children(usage.cost_usd.map(|cost| value(cost_text(cost))));
    let summarize = div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .text_color(colors.secondary)
        .child(ui::later_badge(cx))
        .child("Auto-summarize old turns at 90%");

    div()
        .relative()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .w(px(342.0))
        .p(px(16.0))
        .rounded(radius::GROUP)
        .border_1()
        .border_color(colors.line)
        .bg(colors.sheet)
        .text_color(colors.ink)
        .text_caption()
        .shadow(high_shadow())
        .child(used_tokens(fill, &state.settings.model, cx))
        .children(fill.window.map(|window| bar(&split, window, 8.0, cx)))
        .child(legend(&split, cx))
        .child(div().h(px(1.0)).bg(colors.line))
        .child(div().flex().flex_col().gap(px(4.0)).child(cost).child(totals(usage)))
        .child(detail_actions(app))
        .child(coming_soon("summarize-later", summarize))
        .with_animation("context-details", motion::standard(), |card, t| {
            card.opacity(t).top(px(4.0 * (1.0 - t)))
        })
        .into_any_element()
}

fn used_tokens(fill: ContextFill, model: &str, cx: &App) -> Div {
    let secondary = colors(cx).secondary;
    let model = match fill.window {
        Some(window) => format!("{} · {} window", models::label(model), window_text(window)),
        None => models::label(model).to_owned(),
    };
    let used = match fill.percent() {
        Some(percent) => format!("tokens used · {percent}"),
        None => "tokens used".to_owned(),
    };
    let title = div().flex_none().text_ui().font_weight(FontWeight::SEMIBOLD).child("Context");
    let tokens = div().text_size(scaled(24.0)).font_weight(FontWeight::BOLD).child(tokens_text(fill.tokens));
    let line = |start: Div, end: String| {
        let end = div().min_w_0().truncate().text_color(secondary).child(end);
        div().flex().items_baseline().gap(px(7.0)).child(start).child(end)
    };
    div().flex().flex_col().gap(px(4.0)).child(line(title, model)).child(line(tokens, used))
}

/// What each colour of the bar means, in two columns.
fn legend(split: &[(Kind, u64)], cx: &App) -> Div {
    let item = |(kind, tokens): &(Kind, u64)| {
        div()
            .flex()
            .flex_1()
            .items_center()
            .gap(px(6.0))
            .child(div().flex_none().size(px(8.0)).rounded(px(2.0)).bg(kind_color(*kind, cx)))
            .child(div().flex_1().min_w_0().child(kind.label()))
            .child(value(tokens_text(*tokens)))
    };
    let lines = split.chunks(2).map(|line| div().flex().gap(px(14.0)).children(line.iter().map(item)));
    let note = div().text_color(colors(cx).secondary).child("Split by kind is estimated");
    div().flex().flex_col().gap(px(8.0)).children(lines).child(note)
}

fn value(text: String) -> Div {
    div().flex_none().font_weight(FontWeight::MEDIUM).child(text)
}

fn detail_actions(app: &Entity<AppState>) -> Div {
    let app = app.clone();
    let trim = Button::new("trim-output", "Trim command output", ButtonStyle::Secondary).small();
    let edit = Button::new("edit-transcript", "Edit transcript", ButtonStyle::Secondary)
        .small()
        .on_click(move |_, _, cx| app.update(cx, |app, cx| app.show(Route::Transcript, cx)));
    div().flex().gap(px(6.0)).child(coming_soon("trim-output-later", trim)).child(edit)
}

/// The line above the composer when the context is nearly full. Empty otherwise.
pub struct ContextWarning {
    app: Entity<AppState>,
    warnings: Warnings,
}

impl ContextWarning {
    pub fn new(app: Entity<AppState>, _: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&app, |_, _, cx| cx.notify()).detach();
        Self { app, warnings: Warnings::default() }
    }

    /// The current session and its share, if the warning has to show.
    fn nearly_full(&mut self, cx: &App) -> Option<(String, f32)> {
        let app = self.app.read(cx);
        let info = &app.session()?.info;
        let share = ContextFill::new(&info.usage, &app.settings.model).share()?;
        self.warnings.is_shown(&info.id, share).then(|| (info.id.clone(), share))
    }
}

impl Render for ContextWarning {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some((session, share)) = self.nearly_full(cx) else { return div().into_any_element() };
        let text = format!(
            "{} of the context is used. Trim long command output or start a fresh session from here.",
            percent_text(share)
        );
        let trim = Button::new("trim", "Trim", ButtonStyle::Link);
        let new_session = Button::new("new-session", "New session", ButtonStyle::Link)
            .on_click(cx.listener(|warning, _, _, cx| warning.app.update(cx, |app, cx| app.new_session(cx))));
        let close = ui::round_button("close-warning", IconName::X, cx).size(px(28.0)).on_click(cx.listener(
            move |warning, _, _, cx| {
                warning.warnings.close(&session);
                cx.notify();
            },
        ));
        let colors = colors(cx);
        let ring = ui::context_ring(share, colors.working, colors.working.opacity(0.25));
        div()
            .flex()
            .flex_wrap()
            .items_start()
            .gap_x(px(10.0))
            .px(px(14.0))
            .py(px(8.0))
            .rounded(radius::GROUP)
            .bg(colors.working_fill)
            .text_color(colors.working_text)
            .text_ui()
            .child(div().flex().flex_none().items_center().h(px(28.0)).child(ring))
            .child(div().flex_1().min_w(px(200.0)).py(px(4.0)).child(text))
            .child(coming_soon("trim-later", trim).flex_none())
            .child(new_session)
            .child(close)
            .with_animation("context-warning", motion::gentle(), |warning, t| warning.opacity(t))
            .into_any_element()
    }
}
