//! Story F9: what the AI sees, message by message. It can only be read: the backend cannot save
//! edits yet.

pub mod state;

use std::collections::HashSet;

use gpui_kit::{
    AnyElement, App, ClickEvent, Context, Div, Entity, FontWeight, ListAlignment, ListState, SharedString,
    Stateful, Window,
    component::{
        input::{Input, InputEvent, InputState},
        scroll::ScrollableElement,
        tooltip::Tooltip,
    },
    div, list,
    prelude::*,
    px,
};

use crate::{
    app::{AppState, Route},
    theme::{TextStyles, colors, radius, tokens::scaled},
    ui::{self, ButtonStyle, IconName, coming_soon},
};
use state::{Filter, Fold, Item, Output, Row, Speaker, TranscriptState, thousands};

const PAGE_WIDTH: f32 = 720.0;
/// A folded row shows two lines, so it needs no more text than this.
const PREVIEW_CHARS: usize = 400;
const FILTERS: [Filter; 3] = [Filter::All, Filter::Edited, Filter::BigOutput];

pub struct TranscriptView {
    app: Entity<AppState>,
    state: TranscriptState,
    rows: Vec<Row>,
    list: ListState,
    search: Entity<InputState>,
    /// Items that show their whole text.
    expanded: HashSet<usize>,
    /// The session on this screen, as of the last change of the app.
    shown: Option<Shown>,
}

#[derive(Clone, PartialEq)]
struct Shown {
    session: String,
    is_working: bool,
    is_loading: bool,
}

impl TranscriptView {
    pub fn new(app: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx));
        cx.observe_in(&app, window, |view, _, window, cx| view.follow_app(window, cx)).detach();
        cx.subscribe(&search, |view, search, event, cx| {
            if matches!(event, InputEvent::Change) {
                view.state.search = search.read(cx).value().into();
                view.update_rows(cx);
            }
        })
        .detach();
        Self {
            app,
            state: TranscriptState::default(),
            rows: Vec::new(),
            list: ListState::new(0, ListAlignment::Top, px(600.0)),
            search,
            expanded: HashSet::new(),
            shown: None,
        }
    }

    /// The app has the messages as of the last time it read the session, so they are read again when
    /// this screen opens, and when a task ends while it is open.
    fn follow_app(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shown = self.shown_now(cx);
        if shown == self.shown {
            return;
        }
        let before = std::mem::replace(&mut self.shown, shown.clone());
        let Some(shown) = shown else {
            self.state = TranscriptState::default();
            return self.update_rows(cx);
        };
        let is_opened = before.as_ref().is_none_or(|before| before.session != shown.session);
        if is_opened {
            self.state = TranscriptState::default();
            self.search.update(cx, |search, cx| search.set_value("", window, cx));
        }
        self.read_messages(window, cx);
        let was_working = before.is_some_and(|before| before.is_working);
        if (is_opened || was_working) && !shown.is_working && !shown.is_loading {
            self.app.update(cx, |app, cx| {
                app.load_session(&shown.session, cx);
                // So that this view sees when the loading ends.
                cx.notify();
            });
        }
    }

    fn shown_now(&self, cx: &App) -> Option<Shown> {
        let app = self.app.read(cx);
        let session = app.session().filter(|_| app.route == Route::Transcript)?;
        Some(Shown {
            session: session.info.id.clone(),
            is_working: session.is_working(),
            is_loading: app.loading_since.is_some(),
        })
    }

    fn read_messages(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(session) = self.app.read(cx).session() {
            self.state.read(&session.messages);
        }
        let placeholder = format!("Search {}", messages_text(self.state.messages));
        self.search.update(cx, |search, cx| search.set_placeholder(placeholder, window, cx));
        self.update_rows(cx);
    }

    fn update_rows(&mut self, cx: &mut Context<Self>) {
        self.rows = self.state.rows();
        self.expanded.clear();
        self.list.reset(self.rows.len());
        cx.notify();
    }

    fn set_filter(&mut self, filter: Filter, cx: &mut Context<Self>) {
        self.state.filter = filter;
        self.update_rows(cx);
    }

    fn toggle_fold(&mut self, cx: &mut Context<Self>) {
        self.state.is_unfolded ^= true;
        self.update_rows(cx);
    }

    fn toggle_text(&mut self, row: usize, item: usize, cx: &mut Context<Self>) {
        if !self.expanded.remove(&item) {
            self.expanded.insert(item);
        }
        self.list.remeasure_items(row..row + 1);
        cx.notify();
    }

    fn header(&self, cx: &Context<Self>) -> Div {
        let is_working = self.shown.as_ref().is_some_and(|shown| shown.is_working);
        let line = match is_working {
            true => "Codez is working. New messages show here when it is done",
            false => "The model sees exactly this on its next turn",
        };
        let close = ui::round_button("close-transcript", IconName::X, cx)
            .tooltip(|window, cx| Tooltip::new("Back to the session (Esc)").build(window, cx))
            .on_click(cx.listener(|view, _: &ClickEvent, _, cx| {
                view.app.update(cx, |app, cx| app.show(Route::Session, cx));
            }));
        let title = div().text_size(scaled(15.0)).font_weight(FontWeight::SEMIBOLD).child("Edit transcript");
        let text = div().flex_1().min_w_0().child(title).child(caption(line, cx).truncate());
        let discard = ui::Button::new("discard", "Discard", ButtonStyle::Secondary);
        let save = ui::Button::new("save", "Save", ButtonStyle::Primary);
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(12.0))
            .min_h(px(60.0))
            .px(px(16.0))
            .pl(px(20.0))
            .border_b_1()
            .border_color(colors(cx).line)
            .child(text)
            .child(coming_soon("discard-soon", discard))
            .child(coming_soon("save-soon", save))
            .child(close)
    }

    fn tools(&self, cx: &Context<Self>) -> Div {
        let view = cx.entity();
        let selected = FILTERS.iter().position(|filter| *filter == self.state.filter).unwrap_or_default();
        let big_output = format!("Big output · {}", thousands(self.state.big_outputs));
        let labels = vec!["All".into(), "Edited · 0".into(), big_output.into()];
        let select = move |index: usize, _: &mut Window, cx: &mut App| {
            view.update(cx, |view, cx| view.set_filter(FILTERS[index], cx));
        };
        let search = div()
            .flex()
            .flex_1()
            .min_w(px(200.0))
            .items_center()
            .h(px(34.0))
            .pl(px(12.0))
            .rounded(radius::PILL)
            .bg(colors(cx).fill)
            .child(ui::icon(IconName::Search, 14.0, colors(cx).secondary))
            .child(Input::new(&self.search).appearance(false).cleanable(true));
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.0))
            .child(search)
            .child(ui::segmented("transcript-filter", labels, selected, select, cx))
            .child(soon("select", "Select"))
    }

    fn row(&self, index: usize, cx: &Context<Self>) -> AnyElement {
        match self.rows[index] {
            Row::Fold(fold) => self.fold(fold, cx).into_any_element(),
            Row::Item(item) => self.item(index, item, cx).into_any_element(),
            Row::End => end(cx).into_any_element(),
        }
    }

    fn fold(&self, fold: Fold, cx: &Context<Self>) -> Div {
        let (chevron, state) = match self.state.is_unfolded {
            true => (IconName::ChevronDown, ""),
            false => (IconName::ChevronRight, ", collapsed"),
        };
        let secondary = colors(cx).secondary;
        let turns =
            div().font_weight(FontWeight::MEDIUM).child(format!("Turns 1 to {}", thousands(fold.turns)));
        let messages = format!("· {}{state}", messages_text(fold.messages));
        let title = div()
            .flex()
            .flex_wrap()
            .gap_x(px(4.0))
            .child(turns)
            .child(div().text_color(secondary).child(messages));
        let hint = "Only the rows on screen are drawn, so scrolling stays smooth at any length.";
        let toggle = div()
            .id("fold")
            .flex()
            .flex_1()
            .min_w(px(300.0))
            .items_center()
            .gap(px(12.0))
            .cursor_pointer()
            .on_click(cx.listener(|view, _: &ClickEvent, _, cx| view.toggle_fold(cx)))
            .child(ui::icon(chevron, 14.0, secondary))
            .child(div().flex_1().min_w_0().child(title).child(caption(hint, cx)));
        let summarize = ui::Button::new("summarize", "Summarize into one note", ButtonStyle::Secondary)
            .small()
            .suffix(ui::later_badge(cx));
        let row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(10.0))
            .p(px(14.0))
            .rounded(radius::GROUP)
            .border_1()
            .border_color(colors(cx).line)
            .bg(colors(cx).group)
            .child(toggle)
            .child(soon("trim-all", "Trim all output"))
            .child(coming_soon("summarize-soon", summarize));
        div().pb(px(24.0)).child(row)
    }

    /// One row of the group. The first and the last one round its corners.
    fn item(&self, row: usize, index: usize, cx: &Context<Self>) -> Stateful<Div> {
        let item = &self.state.items[index];
        let is_first = row == 0 || !matches!(self.rows[row - 1], Row::Item(_));
        let is_last = !matches!(self.rows.get(row + 1), Some(Row::Item(_)));
        let is_expanded = self.expanded.contains(&index);
        let speaker = match item.speaker {
            Speaker::You => "You",
            Speaker::Codez => "Codez",
            Speaker::Command => "Command",
        };
        let speaker = caption(speaker, cx).flex_none().w(px(74.0)).font_weight(FontWeight::MEDIUM);
        div()
            .id(("message", index))
            .flex()
            .items_start()
            .gap(px(12.0))
            .p(px(14.0))
            .bg(colors(cx).group)
            .cursor_pointer()
            .when(!is_first, |row| row.border_t_1().border_color(colors(cx).line))
            .when(is_first, |row| row.rounded_t(radius::GROUP))
            .when(is_last, |row| row.rounded_b(radius::GROUP))
            .on_click(cx.listener(move |view, _: &ClickEvent, _, cx| view.toggle_text(row, index, cx)))
            .child(speaker)
            .child(text_of(item, is_expanded, cx))
            .child(controls(item, index, cx))
    }
}

fn text_of(item: &Item, is_expanded: bool, cx: &App) -> Div {
    let text = div().flex_1().min_w_0();
    if item.speaker != Speaker::Command {
        return text.line_height(scaled(22.0)).child(body(&item.text, is_expanded));
    }
    let summary = item.output.as_ref().map_or("no output yet".into(), Output::summary);
    let output = item.output.as_ref().filter(|_| is_expanded).map(|output| {
        div().mt(px(8.0)).text_code().text_color(colors(cx).secondary).child(output.text.clone())
    });
    text.child(body(&item.text, is_expanded).text_code()).child(caption(summary, cx)).children(output)
}

/// The whole text, or its first two lines.
fn body(text: &str, is_expanded: bool) -> Div {
    if is_expanded {
        return div().child(text.to_owned());
    }
    let start: String = text.chars().take(PREVIEW_CHARS).collect();
    let preview = start.split_whitespace().collect::<Vec<_>>().join(" ");
    div().line_clamp(2).text_ellipsis().child(preview)
}

fn controls(item: &Item, index: usize, cx: &App) -> Div {
    let controls = div().flex().flex_none().gap(px(12.0));
    if item.speaker != Speaker::Command {
        return controls.child(soon(("edit", index), "Edit"));
    }
    let delete = pill("Delete", cx).text_color(colors(cx).stop_text);
    controls.child(soon(("trim", index), "Trim")).child(coming_soon(("delete", index), delete))
}

/// A small button that the backend cannot serve yet.
fn soon(id: impl Into<gpui_kit::ElementId>, label: &'static str) -> Stateful<Div> {
    coming_soon(id, ui::Button::new(label, label, ButtonStyle::Secondary).small())
}

fn pill(label: &'static str, cx: &App) -> Div {
    div()
        .flex()
        .items_center()
        .h(px(28.0))
        .px(px(12.0))
        .rounded(radius::PILL)
        .border_1()
        .border_color(colors(cx).line)
        .bg(colors(cx).sheet)
        .text_caption()
        .font_weight(FontWeight::MEDIUM)
        .child(label)
}

fn end(cx: &App) -> Div {
    let remove = pill("Remove everything after this point", cx)
        .h(px(32.0))
        .border_dashed()
        .text_color(colors(cx).secondary);
    div().flex().justify_center().py(px(24.0)).child(coming_soon("remove-after", remove))
}

fn caption(text: impl Into<SharedString>, cx: &App) -> Div {
    div().text_caption().text_color(colors(cx).secondary).child(text.into())
}

fn messages_text(count: usize) -> String {
    let unit = if count == 1 { "message" } else { "messages" };
    format!("{} {unit}", thousands(count))
}

/// Keeps its content in the middle of the sheet.
fn page() -> Div {
    div().w_full().max_w(px(PAGE_WIDTH)).mx_auto().px(px(16.0))
}

impl Render for TranscriptView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let draw = cx.processor(|view, index, _, cx| {
            // A row of a list has no `mx_auto`.
            div().flex().justify_center().w_full().child(page().child(view.row(index, cx))).into_any_element()
        });
        let rows = match self.rows.is_empty() {
            true => page().child(caption("No messages to show", cx)).into_any_element(),
            false => list(self.list.clone(), draw).size_full().into_any_element(),
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(self.header(cx))
            .child(page().flex_none().pt(px(20.0)).pb(px(24.0)).child(self.tools(cx)))
            .child(div().relative().flex_1().min_h_0().child(rows).vertical_scrollbar(&self.list))
    }
}
