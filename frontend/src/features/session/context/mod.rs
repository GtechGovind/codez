//! Story F7: how full the context is, and what the session costs.

pub mod state;

use codez_backend::domain::Usage;
use gpui_kit::{
    Anchor, App, Context, Div, Entity, FontWeight, Hsla, IntoElement, MouseButton, Stateful, Window,
    anchored, base::motion::MotionReveal, deferred, div, prelude::*, px,
};

use crate::{
    app::{AppState, Overlay, Route},
    features::session::controls::close_later,
    theme::{
        TextStyles, Theme, colors, mix, motion, radius,
        tokens::{hex, high_shadow, scaled},
    },
    ui::{self, Button, ButtonStyle, IconName, Part, icon, title},
};
use state::{
    ContextFill, Kind, Warnings, cached_share, cost_text, is_high, percent_text, split_by_kind, summary,
    tokens_text, window_text,
};

/// Shows how full the context is, such as "◔ 24% · $0.21". A click opens the details.
pub struct ContextMeter {
    app: Entity<AppState>,
    /// Leaves out what the ring tells already.
    is_short: bool,
}

impl ContextMeter {
    pub fn new(app: Entity<AppState>, _: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&app, |_, _, cx| cx.notify()).detach();
        Self { app, is_short: false }
    }

    /// For a narrow composer.
    pub fn set_short(&mut self, is_short: bool, cx: &mut Context<Self>) {
        self.is_short = is_short;
        cx.notify();
    }

    /// The ring with the share, and the text beside it. `open` is how far the details are open.
    fn button(&self, fill: ContextFill, share: f32, open: f32, cx: &mut Context<Self>) -> Stateful<Div> {
        let cost = self.app.read(cx).session().and_then(|session| session.info.usage.reported_cost_usd);
        let text = match (self.is_short, fill.window) {
            // Nothing was sent yet, such as in a new or a copied session.
            _ if fill.tokens == 0 => None,
            // The details still have the numbers.
            (true, Some(_)) => None,
            (true, None) => Some(summary(&fill, None)),
            (false, _) => Some(summary(&fill, cost)),
        };
        let toggle = cx.listener(|meter, _, _, cx| {
            meter.app.update(cx, |app, cx| app.toggle_overlay(Overlay::Context, cx));
        });
        let colors = colors(cx);
        let (hovered, pressed) = (colors.line, colors.off);
        let (slice, edge) = match is_high(share) {
            true => (colors.working, colors.working),
            false => (colors.ink, colors.secondary),
        };
        div()
            .id("meter")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .h(px(32.0))
            .px(px(11.0))
            .rounded(radius::PILL)
            .bg(mix(colors.fill, colors.line, open))
            .text_size(scaled(13.0))
            .text_color(mix(colors.secondary, colors.ink.opacity(0.85), open))
            .whitespace_nowrap()
            .cursor_pointer()
            .hover(move |button| button.bg(hovered))
            .active(move |button| button.bg(pressed))
            .on_click(toggle)
            .children(fill.window.map(|_| ui::context_meter(share, slice, edge)))
            .children(text)
    }
}

impl Render for ContextMeter {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let app = self.app.read(cx);
        let Some(session) = app.session() else { return div() };
        let fill = ContextFill::new(&session.info.usage, app.model());
        // Nothing was sent yet and the window is unknown: the pill would have nothing to say.
        if fill.tokens == 0 && fill.window.is_none() {
            return div();
        }
        let is_open = app.overlay == Some(Overlay::Context);
        // Of this session: the details of another one do not fade out with these numbers.
        let details_id = ("details", session.info.id.clone());
        let share = motion::glide("ring", fill.share().unwrap_or_default(), motion::GENTLE, window, cx);
        let open = motion::presence(details_id, is_open, motion::STANDARD, window, cx);
        let details = open.and_then(|t| Some(motion::surface(details(&self.app, is_open, cx)?, is_open, t)));
        let details = details.map(|details| {
            let place = anchored().anchor(Anchor::BottomRight).snap_to_window_with_margin(px(4.0));
            div().absolute().top(px(-10.0)).right_0().child(deferred(place.child(details)))
        });
        let button = self.button(fill, share, open.unwrap_or_default(), cx);
        div().relative().child(button).children(details)
    }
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
fn details(app: &Entity<AppState>, is_open: bool, cx: &App) -> Option<Div> {
    let state = app.read(cx);
    let session = state.session()?;
    let usage = &session.info.usage;
    let fill = ContextFill::new(usage, state.model());
    let split = split_by_kind(&session.entries, fill.tokens);
    let colors = colors(cx);
    let menu_app = app.clone();
    let card = div()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .w(px(300.0))
        .px(px(15.0))
        .py(px(13.0))
        .rounded(px(16.0))
        .border_1()
        .border_color(colors.line)
        .bg(colors.card)
        .text_color(colors.ink)
        .text_size(scaled(13.0))
        .shadow(high_shadow())
        .occlude()
        .when(is_open, |card| {
            card.on_mouse_up_out(MouseButton::Left, move |_, _, cx| {
                close_later(&menu_app, Overlay::Context, cx);
            })
        })
        .child(used_tokens(app, fill, cx))
        .children(fill.window.map(|window| bar(&split, window, 6.0, cx)))
        .child(div().flex().children(split.iter().map(|(kind, tokens)| kind_tile(*kind, *tokens, cx))))
        .child(div().h(px(1.0)).bg(colors.line))
        .child(totals_row(usage, cx));
    Some(card)
}

/// `48.2k / 1M`, and the button that opens the transcript to make it shorter.
fn used_tokens(app: &Entity<AppState>, fill: ContextFill, cx: &App) -> Div {
    let used = title(tokens_text(fill.tokens), 24.0, FontWeight::SEMIBOLD, -0.01);
    let window = fill.window.map(|tokens| {
        let window = div().text_body().text_color(colors(cx).secondary);
        window.child(format!("/ {}", window_text(tokens)))
    });
    let app = app.clone();
    let edit = ui::round_button("edit-transcript", IconName::Edit, cx)
        .mr(px(-6.0))
        .tooltip(ui::tooltip("Edit transcript"))
        .on_click(move |_, _, cx| app.update(cx, |app, cx| app.show(Route::Transcript, cx)));
    div().flex().items_center().gap(px(7.0)).child(used).children(window).child(div().flex_1()).child(edit)
}

/// What each colour of the bar means, with its tokens. The name is in the tooltip.
fn kind_tile(kind: Kind, tokens: u64, cx: &App) -> impl IntoElement {
    let name = match kind {
        Kind::SystemPrompt => IconName::Sliders,
        Kind::UserMessages => IconName::Person,
        Kind::Replies => IconName::Sparkle,
        Kind::CommandOutput => IconName::Prompt,
    };
    let (fill, color) = kind_colors(kind, cx.global::<Theme>().is_dark);
    let tile = div()
        .flex()
        .items_center()
        .justify_center()
        .size(px(34.0))
        .rounded(px(10.0))
        .bg(hex(fill))
        .child(icon(name, 17.0, hex(color)));
    div()
        .id(kind.label())
        .flex()
        .flex_col()
        .flex_1()
        .items_center()
        .gap(px(6.0))
        .tooltip(ui::tooltip(format!("{}, an estimate", kind.label())))
        .child(tile)
        .child(div().font_weight(FontWeight::MEDIUM).child(tokens_text(tokens)))
}

/// Behind the icon, and the icon itself.
fn kind_colors(kind: Kind, is_dark: bool) -> (u32, u32) {
    match (kind, is_dark) {
        (Kind::SystemPrompt, false) => (0xF2F1EE, 0x5F5F64),
        (Kind::UserMessages, false) => (0xE8F0FC, 0x0A58BD),
        (Kind::Replies, false) => (0xF0EBFB, 0x6B3FC4),
        (Kind::CommandOutput, false) => (0xFFF3DD, 0x8A5200),
        (Kind::SystemPrompt, true) => (0x2C2C2F, 0xC7C7CC),
        (Kind::UserMessages, true) => (0x16273D, 0x8AB8FF),
        (Kind::Replies, true) => (0x2A2140, 0xC3A9F7),
        (Kind::CommandOutput, true) => (0x3A2A10, 0xFFC867),
    }
}

/// What the session used until now.
fn totals_row(usage: &Usage, cx: &App) -> Div {
    let quiet = colors(cx).secondary;
    let total = |name: IconName, tooltip: &'static str, value: String| {
        div()
            .id(tooltip)
            .flex()
            .items_center()
            .gap(px(5.0))
            .tooltip(ui::tooltip(tooltip))
            .child(icon(name, 14.0, quiet))
            .child(value)
    };
    let cost = usage.reported_cost_usd.map(|cost| {
        total(IconName::Dollar, "Cost of this session, as the provider reports it", cost_text(cost))
    });
    div()
        .flex()
        .justify_between()
        .children(cost)
        .child(total(IconName::ArrowUp, "Tokens sent", tokens_text(usage.input_tokens)))
        .child(total(IconName::ArrowDown, "Tokens received", tokens_text(usage.output_tokens)))
        .children(cached_share(usage).map(|share| total(IconName::Bolt, "Read from the cache", share)))
}

/// The line above the composer when the context is nearly full. Empty otherwise.
pub struct ContextWarning {
    app: Entity<AppState>,
    warnings: Warnings,
    /// The session and its share when the warning was last needed. It still shows them while it closes.
    last: Option<(String, f32)>,
}

impl ContextWarning {
    pub fn new(app: Entity<AppState>, _: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&app, |_, _, cx| cx.notify()).detach();
        Self { app, warnings: Warnings::default(), last: None }
    }

    /// The current session and its share, if the warning has to show.
    fn nearly_full(&mut self, cx: &App) -> Option<(String, f32)> {
        let app = self.app.read(cx);
        let info = &app.session()?.info;
        let share = ContextFill::new(&info.usage, app.model()).share()?;
        self.warnings.is_shown(&info.id, share).then(|| (info.id.clone(), share))
    }
}

impl Render for ContextWarning {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = self.nearly_full(cx);
        let is_open = now.is_some();
        // Each session has its own, so that the warning of one does not fade out over another.
        let id = ("warning", self.app.read(cx).current.clone().unwrap_or_default());
        let open = motion::presence(id, is_open, motion::GENTLE, window, cx);
        self.last = now.or(self.last.take());
        let Some((t, (session, share))) = open.zip(self.last.clone()) else {
            return div().into_any_element();
        };
        let text = format!(
            "{} of the context is used. Start a new session soon, so that the AI has room to work.",
            percent_text(share)
        );
        let new_session = Button::new("new-session", "New session", ButtonStyle::Link)
            .on_click(cx.listener(|warning, _, _, cx| warning.app.update(cx, |app, cx| app.new_session(cx))));
        let close = ui::round_button("close-warning", IconName::Close, cx).size(px(28.0)).on_click(
            cx.listener(move |warning, _, _, cx| {
                warning.warnings.close(&session);
                cx.notify();
            }),
        );
        let colors = colors(cx);
        let ring = ui::context_meter(share, colors.working, colors.working);
        let warning = div()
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
            .child(div().flex_1().min_w(px(200.0)).py(px(4.0)).line_height(scaled(20.25)).child(text))
            .child(new_session)
            .child(close);
        let warning = div().w_full().pb(px(8.0)).child(motion::surface(warning, is_open, t));
        // The composer makes room for it, and takes the room back.
        MotionReveal::new("reveal", t, warning.into_any_element()).into_any_element()
    }
}
