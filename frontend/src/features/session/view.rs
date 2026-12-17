//! An open session: its header, its messages, and the composer.

use std::{cell::RefCell, collections::HashSet, mem, rc::Rc, time::Instant};

use gpui_kit::{
    AnyElement, Context, Div, Entity, FollowMode, FontWeight, ListAlignment, ListState, SharedString, Window,
    component::{
        scroll::ScrollableElement,
        text::{TextView, TextViewState},
        tooltip::Tooltip,
    },
    div, list,
    prelude::*,
    px,
};

use super::{
    command_rows::{command_row, group_row, thinking_row},
    composer::Composer,
    endings::ending_row,
    state::{Entry, Row},
};
use crate::{
    actions::UserAction,
    app::{AppState, SessionPopup},
    paths::short_path,
    platform::MAIN_KEY,
    theme::{
        TextStyles, colors,
        tokens::{scaled, text_size},
    },
    title_bar,
    ui::{self, IconName, round_button},
};

/// Of the composer. The messages are a little narrower, so that their text is in line with its text.
const WIDTH: f32 = 710.0;
const INSET: f32 = 15.0;
/// Rows this far outside the screen are measured already, so that scrolling is smooth.
const OVERDRAW: f32 = 600.0;
/// Characters of the folder in the header.
const LONGEST_PATH: usize = 44;

/// A row the user can open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Fold {
    /// The command at this entry, with its output.
    Output(usize),
    /// All lines of the code of that command.
    Code(usize),
    /// The commands from this entry on.
    Group(usize),
}

/// The parsed Markdown of every row that is a reply, `None` for the other rows. It is kept for the whole
/// session, because the list has to know the height of replies outside the screen too.
type Replies = Rc<RefCell<Vec<Option<Entity<TextViewState>>>>>;

pub struct SessionPage {
    pub app: Entity<AppState>,
    composer: Entity<Composer>,
    pub list: ListState,
    /// The session and the rows the list knows.
    session: Option<String>,
    rows: Vec<Row>,
    replies: Replies,
    is_working: bool,
    open: HashSet<Fold>,
    /// The entry of an ending that happened while the user was looking.
    pub new_ending: Option<usize>,
}

impl SessionPage {
    pub fn new(
        app: Entity<AppState>,
        composer: Entity<Composer>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&app, |_, _, cx| cx.notify()).detach();
        let replies = Replies::default();
        Self {
            app,
            composer,
            list: empty_list(&replies),
            session: None,
            rows: Vec::new(),
            replies,
            is_working: false,
            open: HashSet::new(),
            new_ending: None,
        }
    }

    /// Tells the list which rows changed.
    fn follow_session(&mut self, cx: &mut Context<Self>) {
        let app = self.app.read(cx);
        if app.current != self.session {
            self.session = app.current.clone();
            self.replies = Replies::default();
            self.list = empty_list(&self.replies);
            self.rows.clear();
            self.open.clear();
            self.is_working = false;
            self.new_ending = None;
        }
        let Some(session) = app.session() else { return };

        let rows = session.rows();
        let same = self.rows.iter().zip(&rows).take_while(|(old, new)| old == new).count();
        // The last row can be a reply that still grows.
        let first_change = same.min(rows.len().saturating_sub(1));
        let texts: Vec<_> =
            rows[first_change..].iter().map(|row| reply_text(row, &session.entries)).collect();
        if same < self.rows.len().max(rows.len()) {
            self.list.splice(same..self.rows.len(), rows.len() - same);
            // Without this, the list measures new rows only when they come near the screen.
            self.list.remeasure_items(same..rows.len());
            self.rows = rows;
        }

        let was_working = mem::replace(&mut self.is_working, session.is_working());
        match (was_working, self.is_working) {
            // The user sent a message and wants to see the answer, also after scrolling up.
            (false, true) => self.list.set_follow_mode(FollowMode::Tail),
            (true, false) => self.new_ending = session.entries.len().checked_sub(1),
            _ => {}
        }
        self.parse_replies(same, first_change, texts, cx);
    }

    /// Takes in the reply texts of the rows from `first` on. The rows before `same` keep what is parsed.
    fn parse_replies(
        &mut self,
        same: usize,
        first: usize,
        texts: Vec<Option<String>>,
        cx: &mut Context<Self>,
    ) {
        let mut replies = self.replies.borrow_mut();
        replies.truncate(same);
        for (row, text) in (first..).zip(texts) {
            match (replies.get(row), text) {
                (Some(Some(reply)), Some(text)) => reply.update(cx, |reply, cx| reply.set_text(&text, cx)),
                (Some(_), _) => {}
                (None, text) => replies.push(text.map(|text| {
                    let reply = cx.new(|cx| TextViewState::markdown(&text, cx));
                    cx.observe(&reply, |_, _, cx| cx.notify()).detach();
                    reply
                })),
            }
        }
    }

    pub fn is_open(&self, fold: Fold) -> bool {
        self.open.contains(&fold)
    }

    pub fn toggle(&mut self, fold: Fold, cx: &mut Context<Self>) {
        // The row under the mouse must stay there, not move up by what it opens.
        self.list.pause_following_tail();
        if !self.open.remove(&fold) {
            self.open.insert(fold);
        }
        cx.notify();
    }

    fn header(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let app = self.app.read(cx);
        let title = app.session().map(|session| session.info.title.clone());
        let folder = app.folder().map(|folder| {
            let full = SharedString::from(folder.display().to_string());
            div()
                .id("folder")
                .flex_shrink(100.0)
                .min_w_0()
                // If there is still no room, the start goes, not the folder's own name.
                .truncate()
                .text_ellipsis_start()
                .text_code()
                .text_color(colors(cx).secondary)
                .child(short_path(folder, LONGEST_PATH))
                .tooltip(move |window, cx| Tooltip::new(full.clone()).build(window, cx))
        });
        let menu = app.current.clone().map(|id| {
            let app = self.app.clone();
            ui::menu_button("session-menu", cx, move |place, _, cx| {
                app.update(cx, |app, cx| app.open_popup(SessionPopup::Menu { id: id.clone(), place }, cx));
            })
            .tooltip(|window, cx| Tooltip::new("Rename, pin, archive and more").build(window, cx))
        });
        let inset = title_bar::header_inset(app.preferences.sidebar_open, window);
        let title = div()
            .min_w_0()
            .truncate()
            .text_size(scaled(text_size::READING))
            .font_weight(FontWeight::SEMIBOLD)
            .children(title);
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.0))
            .h(px(56.0))
            .pl(px(20.0) + inset)
            // In line with the window buttons beside it.
            .when(inset > px(0.0), |header| header.pb(px(12.0)))
            .pr(px(16.0))
            .child(title)
            // The folder gives way before the title.
            .children(folder)
            .child(div().flex_1())
            .child(self.pane_button(cx))
            .children(menu)
    }

    fn pane_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let fill = colors(cx).fill;
        let is_open = self.app.read(cx).preferences.output_pane_open;
        round_button("output-pane", IconName::PanelRight, cx)
            .when(is_open, |button| button.bg(fill))
            .tooltip(|window, cx| Tooltip::new(format!("Output ({MAIN_KEY} J)")).build(window, cx))
            .on_click(cx.listener(|page, _, _, cx| {
                page.app.update(cx, |app, cx| app.run(UserAction::ToggleOutputPane, cx));
            }))
    }

    fn messages(&self, cx: &mut Context<Self>) -> Div {
        let rows = list(self.list.clone(), cx.processor(Self::row)).size_full().py(px(8.0));
        // The id keeps what belongs to a row, such as parsed Markdown, apart between sessions.
        let id = SharedString::from(self.session.clone().unwrap_or_default());
        let messages = div().id(id).size_full().child(rows);
        div().relative().flex_1().min_h_0().child(messages).vertical_scrollbar(&self.list)
    }

    fn row(&mut self, index: usize, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let content = self.row_content(index, cx);
        let column = div().w_full().max_w(px(WIDTH)).px(px(INSET)).children(content);
        div().flex().justify_center().w_full().px(px(16.0)).py(px(6.0)).child(column).into_any_element()
    }

    fn row_content(&self, index: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let row = self.rows.get(index)?.clone();
        let session = self.app.read(cx).session()?;
        Some(match row {
            Row::Thinking => {
                let task = session.task.as_ref()?;
                thinking_row(task.waiting_since, task.retry.as_ref(), Instant::now(), cx).into_any_element()
            }
            Row::Commands(range) => {
                let commands = session.entries.get(range.clone())?.to_vec();
                group_row(self, range.start, &commands, cx).into_any_element()
            }
            Row::Entry(entry) => match session.entries.get(entry)?.clone() {
                Entry::User(text) => user_bubble(text, cx).into_any_element(),
                Entry::Reply(_) => reply(self.replies.borrow().get(index)?.as_ref()?).into_any_element(),
                Entry::Command(command) => command_row(self, entry, &command, cx).into_any_element(),
                Entry::Ending(ending) => ending_row(self, entry, &ending, cx).into_any_element(),
            },
        })
    }
}

/// Measures every row, not only those near the screen. A row it does not know counts as empty, and then
/// scrolling jumps and the scroll bar is wrong.
fn empty_list(replies: &Replies) -> ListState {
    let list = ListState::new(0, ListAlignment::Top, px(OVERDRAW)).measure_all();
    let replies = replies.clone();
    // A long reply is parsed in the background. Until then its height is not final.
    list.set_item_measurement_readiness(move |row, cx| {
        let replies = replies.borrow();
        replies.get(row).and_then(Option::as_ref).is_none_or(|reply| !reply.read(cx).is_parsing())
    });
    list.set_follow_mode(FollowMode::Tail);
    list
}

fn user_bubble(text: String, cx: &Context<SessionPage>) -> Div {
    let bubble = div()
        .min_w_0()
        .max_w(px(576.0))
        .px(px(16.0))
        .py(px(10.0))
        .rounded(px(18.0))
        .bg(colors(cx).fill)
        .text_size(scaled(14.0))
        .line_height(scaled(22.0))
        .child(text);
    div().flex().justify_end().w_full().child(bubble)
}

fn reply_text(row: &Row, entries: &[Entry]) -> Option<String> {
    match row {
        Row::Entry(entry) => match entries.get(*entry)? {
            Entry::Reply(text) => Some(text.clone()),
            _ => None,
        },
        _ => None,
    }
}

/// Markdown from the AI. New words fade in.
fn reply(markdown: &Entity<TextViewState>) -> Div {
    let markdown = TextView::new(markdown).selectable(true).stream_fade(true);
    div().w_full().text_reading().child(markdown)
}

impl Render for SessionPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.follow_session(cx);
        let composer = div().w_full().max_w(px(WIDTH)).child(self.composer.clone());
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(self.header(window, cx))
            .child(self.messages(cx))
            .child(div().flex().flex_none().justify_center().px(px(16.0)).pt(px(8.0)).child(composer))
    }
}
