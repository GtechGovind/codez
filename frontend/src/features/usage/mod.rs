//! Story F12: see my usage.

pub mod state;

use std::time::{SystemTime, UNIX_EPOCH};

use gpui_kit::{
    AnyElement, App, Context, Div, ElementId, Entity, FontWeight, SharedString, Window, div, prelude::*, px,
    relative,
};

use crate::{
    app::{AppState, Route},
    models::{known_providers, label, provider_of},
    numbers::thousands,
    platform::utc_offset_s,
    theme::{
        TextStyles, colors, mix, motion, radius,
        tokens::{scaled, text_size},
    },
    ui,
};
use state::{Day, Range, Summary, about_balance, money, tokens};

const WIDTH: f32 = 920.0;
const BAR_HEIGHT: f32 = 112.0;
const BAR_WIDTH: f32 = 118.0;

pub struct UsageView {
    app: Entity<AppState>,
    range: Range,
    /// The user chose another range. Until then nothing has to fade in.
    has_changed: bool,
    is_shown: bool,
}

impl UsageView {
    pub fn new(app: Entity<AppState>, _: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&app, |view: &mut Self, app, cx| {
            let was_shown = view.is_shown;
            view.is_shown = app.read(cx).route == Route::Usage;
            if view.is_shown && !was_shown {
                app.update(cx, |app, cx| app.load_balances(cx));
            }
            cx.notify();
        })
        .detach();
        let is_shown = app.read(cx).route == Route::Usage;
        Self { app, range: Range::Week, has_changed: false, is_shown }
    }

    fn header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let note = "Tokens are counted by Codez. Money comes from the provider.";
        let title = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(px(12.0))
            .child(ui::title("Usage", text_size::TITLE, FontWeight::BOLD, -0.01))
            .child(div().text_ui().text_color(colors(cx).secondary).child(note));
        let view = cx.entity();
        let select = move |index: usize, _: &mut Window, cx: &mut App| {
            view.update(cx, |view, cx| {
                view.range = Range::EACH[index];
                view.has_changed = true;
                cx.notify();
            });
        };
        let labels = Range::EACH.map(|range| range.label().into()).to_vec();
        let ranges = ui::segmented("usage-range", labels, self.range as usize, select, cx);
        div().flex().items_end().gap(px(16.0)).child(title).child(ranges)
    }

    /// Fades in the numbers of a range that was just chosen.
    fn fade_in(&self, id: &'static str, numbers: impl IntoElement) -> AnyElement {
        let numbers = div().child(numbers);
        if !self.has_changed {
            return numbers.into_any_element();
        }
        let id = (id, self.range as usize);
        motion::fade_in(numbers, id, motion::STANDARD).into_any_element()
    }
}

fn tiles(summary: &Summary, cx: &App) -> impl IntoElement {
    let mut tiles = vec![
        tile("Tokens in", tokens(summary.input_tokens), None, cx),
        tile("Tokens out", tokens(summary.output_tokens), None, cx),
        tile("From cache", summary.cached_share(), None, cx),
    ];
    if !summary.models.is_empty() {
        tiles.push(tile("Commands run", thousands(summary.commands), None, cx));
    }
    in_a_row(tiles)
}

/// What is left to use, for the providers that tell it. Nothing for the others.
fn left_to_use(app: &AppState, cx: &App) -> Option<Div> {
    let told = known_providers().filter_map(|provider| Some((provider, app.balances.get(provider.id)?)));
    let tiles = told.map(|(provider, balance)| {
        let about = div().text_caption().text_color(colors(cx).secondary).child(about_balance(balance));
        tile(provider.name, money(balance), Some(about), cx)
    });
    let tiles: Vec<_> = tiles.collect();
    let row = (!tiles.is_empty()).then(|| in_a_row(tiles))?;
    Some(div().flex().flex_col().gap(px(14.0)).child(section_title("Left to use")).child(row))
}

fn in_a_row(tiles: Vec<Div>) -> Div {
    const LEAST_WIDTH: f32 = 170.0;
    const GAP: f32 = 12.0;
    let mut tiles =
        tiles.into_iter().map(|tile| div().flex_1().min_w(px(LEAST_WIDTH)).child(tile)).peekable();
    // In pairs, so that four of them become two rows of two in a narrow window, not three and one.
    let mut pairs = Vec::new();
    while tiles.peek().is_some() {
        let pair: Vec<_> = tiles.by_ref().take(2).collect();
        let count = pair.len() as f32;
        let width = LEAST_WIDTH * count + GAP * (count - 1.0);
        pairs.push(
            div().flex().flex_grow(count).flex_basis(px(width)).min_w(px(width)).gap(px(GAP)).children(pair),
        );
    }
    div().flex().flex_wrap().gap(px(GAP)).children(pairs)
}

/// A label with a large value below it.
fn tile(label: &'static str, value: impl Into<SharedString>, below: Option<Div>, cx: &App) -> Div {
    let label = div().text_size(scaled(13.0)).text_color(colors(cx).secondary).child(label);
    let value = ui::title(value, 26.0, FontWeight::SEMIBOLD, -0.01);
    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .px(px(18.0))
        .pt(px(13.0))
        .pb(px(15.0))
        .rounded(radius::GROUP)
        .bg(colors(cx).group)
        .child(label)
        .child(value)
        .children(below)
}

fn chart(summary: &Summary, range: Range, window: &mut Window, cx: &mut App) -> impl IntoElement {
    let title = match range {
        Range::All => "Tokens per day, last 30 days",
        _ => "Tokens per day",
    };
    let is_dense = summary.days.len() > 7;
    // Thin bars have room for one label per week. The tooltips have the others.
    let has_label = |day: &Day| !is_dense || day.days_ago % 7 == 0;
    let highest = summary.highest_day();
    let bars = summary.days.iter().map(|day| bar(day, highest, has_label(day), window, cx));
    let bars: Vec<_> = bars.collect();
    let dates = summary.days.iter().map(|day| date(day, has_label(day), cx));
    let row = || div().flex().gap(px(if is_dense { 4.0 } else { 16.0 }));
    div()
        .flex()
        .flex_col()
        .child(section_title(title))
        .child(row().mt(px(18.0)).border_b_1().border_color(colors(cx).line).children(bars))
        .child(row().mt(px(14.0)).children(dates))
}

/// It grows from the line when its day comes into view, and then glides when the highest day changes.
fn bar(
    day: &Day,
    highest: u64,
    has_label: bool,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let height = match day.tokens {
        0 => 0.0,
        tokens => (BAR_HEIGHT * (tokens as f64 / highest as f64) as f32).max(2.0),
    };
    let place = day.days_ago as usize;
    let (growth, size) = (ElementId::from(("bar-growth", place)), ElementId::from(("bar-height", place)));
    let grown = motion::presence(growth, true, motion::GENTLE, window, cx).map_or(1.0, motion::moving);
    let height = grown * motion::glide(size, height, motion::GENTLE, window, cx);
    let colors = colors(cx);
    let color = if day.days_ago == 0 { colors.ink } else { colors.off };
    let hovered = mix(color, colors.secondary, 0.35);
    let group = SharedString::from(format!("usage-day-{place}"));
    let detail = SharedString::from(format!("{} · {}", day.label, tokens(day.tokens)));
    cell(day, cx)
        .id(("usage-day", place))
        .group(group.clone())
        .justify_end()
        .h(px(BAR_HEIGHT + 30.0))
        .gap(px(8.0))
        .when(has_label, |cell| cell.child(tokens(day.tokens)))
        .child(
            div()
                .flex_none()
                .w_full()
                .h(px(height))
                .rounded_t(px(6.0))
                .bg(color)
                .group_hover(group, move |bar| bar.bg(hovered)),
        )
        .tooltip(ui::tooltip(detail))
}

fn date(day: &Day, has_label: bool, cx: &App) -> Div {
    cell(day, cx).h(px(20.0)).when(has_label, |cell| cell.child(day.label.clone()))
}

/// One day's place in a row. A label may be wider than it.
fn cell(day: &Day, cx: &App) -> Div {
    let cell = div()
        .flex()
        .flex_col()
        .flex_1()
        .items_center()
        .min_w_0()
        .max_w(px(BAR_WIDTH))
        .whitespace_nowrap()
        .text_size(scaled(13.0));
    match day.days_ago {
        0 => cell.text_color(colors(cx).ink).font_weight(FontWeight::SEMIBOLD),
        _ => cell.text_color(colors(cx).secondary),
    }
}

/// Nothing if no session has the numbers.
fn models(summary: &Summary, cx: &App) -> Option<impl IntoElement + use<>> {
    if summary.models.is_empty() {
        return None;
    }
    let secondary = colors(cx).secondary;
    let head = ["Tokens in", "Tokens out", "Cached", "Cost"].map(|name| div().child(name));
    let head = model_row(div().child("Model"), "Provider", head);
    let rows = summary.models.iter().map(|row| {
        let provider = provider_of(&row.name).map_or("–", |provider| provider.name);
        let (used, cost) = (&row.usage, row.cost());
        let numbers = [tokens(used.input_tokens), tokens(used.output_tokens), row.cached_share()];
        let [input, output, cached] = numbers.map(|number| div().child(number));
        let cost = match cost.as_str() {
            "–" => div().text_color(secondary).child(cost),
            _ => div().font_weight(FontWeight::MEDIUM).child(cost),
        };
        let name = div().font_weight(FontWeight::MEDIUM).child(label(&row.name).to_owned());
        model_row(name, provider, [input, output, cached, cost])
    });
    let table = ui::table(head, rows, cx);
    let about_cost = "Cost shows only where the provider reports it with each reply.".into();
    let notes = [Some(about_cost), summary.not_counted_note()].into_iter().flatten();
    let notes = notes.map(|note: String| div().text_caption().text_color(secondary).child(note));
    Some(div().flex().flex_col().gap(px(14.0)).child(section_title("By model")).child(table).children(notes))
}

fn model_row(name: Div, provider: &'static str, numbers: [Div; 4]) -> Vec<Div> {
    let name = name.w(relative(0.3)).truncate();
    let provider = div().w(relative(0.26)).truncate().child(provider);
    [name, provider].into_iter().chain(numbers.map(|number| number.flex_1().text_right())).collect()
}

fn section_title(title: &'static str) -> Div {
    div().text_reading().font_weight(FontWeight::SEMIBOLD).child(title)
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_millis() as u64)
}

impl Render for UsageView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let summary = Summary::new(&self.app.read(cx).sessions, self.range, now_ms(), utc_offset_s());
        let note = "Each session counts on the day it was last used.";
        let note = div().text_size(scaled(13.0)).text_color(colors(cx).secondary).child(note);
        let left = left_to_use(self.app.read(cx), cx);
        let table = models(&summary, cx);
        let page = div()
            .flex()
            .flex_col()
            .w_full()
            .max_w(px(WIDTH))
            .mx_auto()
            .child(self.header(cx))
            .children(left.map(|left| div().mt(px(24.0)).child(left)))
            .child(div().mt(px(24.0)).mb(px(14.0)).child(self.fade_in("tiles", tiles(&summary, cx))))
            .child(note)
            .child(div().mt(px(28.0)).child(chart(&summary, self.range, window, cx)))
            .children(table.map(|table| div().mt(px(34.0)).child(self.fade_in("models", table))));
        let screen = div().id("usage").size_full().overflow_y_scroll();
        screen.px(px(24.0)).pt(px(36.0)).pb(px(32.0)).child(page)
    }
}
