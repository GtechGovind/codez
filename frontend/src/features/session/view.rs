//! An open session: its header, its messages, and the composer.

use std::{collections::HashMap, time::Instant};

use gpui_kit::{
    AnyElement, App, Context, Div, Entity, FontWeight, ListOffset, SharedString, Window,
    component::{scroll::ScrollableElement, text::TextViewState, tooltip::Tooltip},
    div, linear_color_stop, linear_gradient, list,
    prelude::*,
    px,
};

use super::{
    chat::Chat,
    command_rows::{command_row, group_row, thinking_row},
    composer::Composer,
    endings::ending_row,
    find::Find,
    message::{reply, user_bubble},
    state::{Entry, Row},
};
use crate::{
    actions::{ScrollChat, UserAction},
    app::{AppEvent, AppState, SessionPopup},
    paths::short_path,
    platform::MAIN_KEY,
    theme::{
        TextStyles, colors, radius,
        tokens::{low_shadow, scaled, text_size},
    },
    title_bar,
    ui::{self, IconName, icon, round_button},
};

/// Of the composer. The messages are a little narrower, so that their text is in line with its text.
const WIDTH: f32 = 710.0;
const INSET: f32 = 15.0;
/// Characters of the folder in the header.
const LONGEST_PATH: usize = 44;
/// Text fades out over this height at the top and the bottom of the chat. The list has the same space
/// at its ends, so that nothing at rest is faded.
pub const FADE: f32 = 24.0;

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

pub struct SessionPage {
    pub app: Entity<AppState>,
    composer: Entity<Composer>,
    /// The session on screen.
    session: Option<String>,
    /// Every session that was on screen, by its id.
    chats: HashMap<String, Chat>,
    pub(super) find: Option<Find>,
}

impl SessionPage {
    pub fn new(
        app: Entity<AppState>,
        composer: Entity<Composer>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&app, |_, _, cx| cx.notify()).detach();
        cx.subscribe_in(&app, window, |page, _, event, window, cx| {
            if *event == AppEvent::FindInSession {
                page.open_find(window, cx);
            }
        })
        .detach();
        Self { app, composer, session: None, chats: HashMap::new(), find: None }
    }

    /// What the find bar says, such as `2 of 5`. `None` if it is closed.
    pub fn find_count(&self, cx: &App) -> Option<String> {
        Some(self.find.as_ref()?.bar.read(cx).count().to_owned())
    }

    pub fn chat(&self) -> Option<&Chat> {
        self.chats.get(self.session.as_ref()?)
    }

    pub(super) fn chat_mut(&mut self) -> Option<&mut Chat> {
        self.chats.get_mut(self.session.as_ref()?)
    }

    /// Takes over what is new in the session on screen.
    fn follow_session(&mut self, cx: &mut Context<Self>) {
        let current = self.app.read(cx).current.clone();
        let was_shown = current == self.session;
        if !was_shown {
            self.close_find(cx);
            self.session = current;
        }
        let Some(id) = &self.session else { return };
        let chat = self.chats.entry(id.clone()).or_insert_with(Chat::new);
        let Some(changes) = self.app.read(cx).session().map(|session| chat.changes(session)) else { return };
        if let Some(find) = &mut self.find {
            find.is_stale |= !changes.is_empty();
        }
        chat.take(changes, was_shown, cx);
        self.renew_matches(cx);
    }

    /// A text was parsed, so its height and the matches in it may be others.
    pub(super) fn on_text_change(&mut self, _: Entity<TextViewState>, cx: &mut Context<Self>) {
        if let Some(find) = &mut self.find {
            find.is_stale = true;
        }
        cx.notify();
    }

    pub fn is_open(&self, fold: Fold) -> bool {
        self.chat().is_some_and(|chat| chat.open.contains(&fold))
    }

    pub fn toggle(&mut self, fold: Fold, cx: &mut Context<Self>) {
        let Some(chat) = self.chat_mut() else { return };
        // The row under the mouse must stay there, not move up by what it opens.
        chat.list.pause_following_tail();
        if !chat.open.remove(&fold) {
            chat.open.insert(fold);
        }
        cx.notify();
    }

    /// Whether this ending happened while the user was looking.
    pub fn is_new_ending(&self, entry: usize) -> bool {
        self.chat().is_some_and(|chat| chat.new_ending == Some(entry))
    }

    fn scroll(&mut self, to: &ScrollChat, window: &mut Window, cx: &mut Context<Self>) {
        if self.text_field_needs(to, window, cx) {
            return cx.propagate();
        }
        let Some(chat) = self.chat() else { return };
        // One line of the last page stays, to go on reading there.
        let page = (chat.list.viewport_bounds().size.height - px(2.0 * FADE)).max(px(0.0));
        match to {
            ScrollChat::PageUp => chat.list.scroll_by(-page),
            ScrollChat::PageDown => chat.list.scroll_by(page),
            ScrollChat::Top => chat.list.scroll_to(ListOffset::default()),
            ScrollChat::Bottom => chat.go_to_end(),
        }
        cx.notify();
    }

    /// In a text with several lines these keys move the cursor. Home and End do so in one line too,
    /// but not on a Mac.
    fn text_field_needs(&self, key: &ScrollChat, window: &Window, cx: &Context<Self>) -> bool {
        let find = self.find.as_ref().filter(|find| find.bar.read(cx).is_focused(window, cx));
        let text = match find {
            Some(find) => find.bar.read(cx).query(cx),
            None => self.composer.read(cx).text(cx).to_string(),
        };
        let is_in_line = matches!(key, ScrollChat::Top | ScrollChat::Bottom);
        text.contains('\n') || (is_in_line && !cfg!(target_os = "macos") && !text.is_empty())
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

    fn messages(&self, chat: &Chat, cx: &mut Context<Self>) -> Div {
        let rows = list(chat.list.clone(), cx.processor(Self::row)).size_full().py(px(FADE));
        // The id keeps what belongs to a row, such as parsed Markdown, apart between sessions.
        let id = SharedString::from(self.session.clone().unwrap_or_default());
        let messages = div().id(id).size_full().child(rows);
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(messages)
            .child(fade(180.0, cx).top_0())
            .child(fade(0.0, cx).bottom_0())
            .children(self.jump_button(chat, cx))
            .vertical_scrollbar(&chat.list)
    }

    /// Goes to the latest message. It says what came while the user was reading further up.
    fn jump_button(&self, chat: &Chat, cx: &mut Context<Self>) -> Option<Div> {
        if chat.is_at_end() {
            return None;
        }
        let news = self.app.read(cx).session().and_then(|session| chat.news(session));
        let colors = colors(cx);
        let hovered = colors.group;
        let button = div()
            .id("jump-to-latest")
            .flex()
            .items_center()
            .justify_center()
            .gap(px(6.0))
            .h(px(34.0))
            .min_w(px(34.0))
            .rounded(radius::PILL)
            .border_1()
            .border_color(colors.line)
            .bg(colors.sheet)
            .shadow(low_shadow())
            .text_caption()
            .font_weight(FontWeight::MEDIUM)
            .occlude()
            .cursor_pointer()
            .hover(move |button| button.bg(hovered))
            .when(news.is_some(), |button| button.px(px(12.0)))
            .child(icon(IconName::ArrowDown, 15.0, colors.ink))
            .children(news)
            .tooltip(|window, cx| Tooltip::new("Jump to latest").build(window, cx))
            .on_click(cx.listener(|page, _, _, cx| {
                if let Some(chat) = page.chat() {
                    chat.go_to_end();
                }
                cx.notify();
            }));
        // A bar over the whole width would keep the mouse from the text beside the button.
        Some(div().absolute().bottom(px(10.0)).left_1_2().ml(px(-17.0)).child(button))
    }

    fn find_bar(&self) -> Option<Div> {
        let bar = self.find.as_ref()?.bar.clone();
        Some(div().flex().flex_none().justify_end().px(px(16.0)).pb(px(4.0)).child(bar))
    }

    fn row(&mut self, index: usize, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let content = self.row_content(index, cx);
        let column = div().w_full().max_w(px(WIDTH)).px(px(INSET)).children(content);
        div().flex().justify_center().w_full().px(px(16.0)).py(px(6.0)).child(column).into_any_element()
    }

    fn row_content(&self, index: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let chat = self.chat()?;
        let row = chat.rows.get(index)?.clone();
        let session = self.app.read(cx).session()?;
        Some(match row {
            Row::Thinking => thinking_row(session.task.as_ref()?, Instant::now(), cx).into_any_element(),
            Row::Commands(range) => {
                let commands = session.entries.get(range.clone())?.to_vec();
                group_row(self, range.start, &commands, cx).into_any_element()
            }
            Row::Entry(entry) => match session.entries.get(entry)?.clone() {
                Entry::User(_) => user_bubble(&chat.text(index)?, cx).into_any_element(),
                Entry::Reply(_) => reply(&chat.text(index)?).into_any_element(),
                Entry::Command(command) => {
                    let row = command_row(self, entry, &command, cx);
                    self.marked(entry, row, cx).into_any_element()
                }
                Entry::Ending(ending) => ending_row(self, entry, &ending, cx).into_any_element(),
            },
        })
    }
}

/// Covers the text at one edge more and more. It has no id, so the mouse goes through.
fn fade(angle: f32, cx: &Context<SessionPage>) -> Div {
    let sheet = colors(cx).sheet;
    let gradient =
        linear_gradient(angle, linear_color_stop(sheet, 0.0), linear_color_stop(sheet.opacity(0.0), 1.0));
    div().absolute().left_0().right_0().h(px(FADE)).bg(gradient)
}

impl Render for SessionPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.follow_session(cx);
        let composer = div().w_full().max_w(px(WIDTH)).child(self.composer.clone());
        let messages = self.chat().map(|chat| self.messages(chat, cx));
        div()
            .flex()
            .flex_col()
            .size_full()
            .on_action(cx.listener(Self::scroll))
            .child(self.header(window, cx))
            .children(self.find_bar())
            .children(messages)
            .child(div().flex().flex_none().justify_center().px(px(16.0)).child(composer))
    }
}
