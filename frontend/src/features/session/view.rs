//! An open session: its header, its messages, and the composer.

use std::{
    collections::HashMap,
    mem,
    ops::Range,
    time::{Duration, Instant},
};

use gpui_kit::{
    AnimationExt, AnyElement, App, Context, Div, Entity, FontWeight, ListOffset, SharedString, Window,
    component::{scroll::ScrollableElement, text::TextViewState},
    div, linear_color_stop, linear_gradient, list,
    prelude::*,
    px,
};

use super::{
    attach_box::{drop_zone, takes_drops},
    chat::Chat,
    command_rows::{command_row, group_row, last_glow},
    composer::Composer,
    endings::ending_row,
    find::{Find, FindBar},
    message::{reply, user_bubble},
    state::{Ending, Entry, Row},
    thinking::thinking_row,
    tiles::sent_row,
};
use crate::{
    actions::{ScrollChat, UserAction},
    app::{AppEvent, AppState, Route, SessionPopup, folder_name},
    features::sidebar::folders_by_age,
    platform::{KEY_GAP, MAIN_KEY},
    theme::{TextStyles, colors, motion, radius, tokens::shadow},
    title_bar::{self, HEADER_HEIGHT},
    ui::{self, IconName, icon, icon_button, letter_tile},
};

/// Of the composer. The messages are a little narrower.
/// The message box's text starts this far in from its edge, so the box is that much wider than the chat on each
/// side, and the two texts line up at any width.
const COMPOSER_INSET: f32 = 15.0;
const COMPOSER_WIDTH: f32 = CHAT_WIDTH + 2.0 * COMPOSER_INSET;
const CHAT_WIDTH: f32 = 680.0;
/// At both sides of the page.
const PADDING: f32 = 24.0;
/// Between two rows of the chat.
const ROW_GAP: f32 = 13.0;
/// The find bar lies over the start of the chat.
const BELOW_FIND_BAR: f32 = 58.0;
/// Text fades out over this height at the top and the bottom of the chat. The list has the same space
/// at its ends, so that nothing at rest is faded.
pub const FADE: f32 = 24.0;
/// A new row comes up this far.
const RISE: f32 = 6.0;
/// The AI may go on at once, and then "Thinking" would only flash. Its row is there from the start, so
/// nothing moves when the word comes.
const THINKING_DELAY: Duration = Duration::from_millis(150);

pub struct SessionPage {
    pub app: Entity<AppState>,
    composer: Entity<Composer>,
    /// The session on screen.
    session: Option<String>,
    /// Another page was on screen since this one was drawn, so what came meanwhile is not shown as new.
    was_away: bool,
    /// Every session that was on screen, by its id.
    chats: HashMap<String, Chat>,
    pub(super) find: Option<Find>,
    /// The bar of the last find. It is still shown while it closes.
    pub(super) find_bar: Option<Entity<FindBar>>,
}

impl SessionPage {
    pub fn new(
        app: Entity<AppState>,
        composer: Entity<Composer>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&app, |page, app, cx| {
            let app = app.read(cx);
            page.was_away |= app.route != Route::Session || app.current.is_none();
            cx.notify();
        })
        .detach();
        cx.subscribe_in(&app, window, |page, _, event, window, cx| {
            if *event == AppEvent::FindInSession {
                page.open_find(window, cx);
            }
        })
        .detach();
        Self {
            app,
            composer,
            session: None,
            was_away: false,
            chats: HashMap::new(),
            find: None,
            find_bar: None,
        }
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
        let is_same = current == self.session;
        let was_shown = is_same && !mem::take(&mut self.was_away);
        if !is_same {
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
        chat.measure_pictures();
        self.renew_matches(cx);
    }

    /// A text was parsed, so its height and the matches in it may be others.
    pub(super) fn on_text_change(&mut self, _: Entity<TextViewState>, cx: &mut Context<Self>) {
        if let Some(find) = &mut self.find {
            find.is_stale = true;
        }
        cx.notify();
    }

    /// Whether the side panel shows the commands that start at this entry.
    /// The command is the one in the side panel, while that is open.
    pub fn is_shown(&self, entry: usize, cx: &App) -> bool {
        self.app.read(cx).preferences.output_pane_open
            && self.chat().is_some_and(|chat| chat.shown == Some(entry))
    }

    /// Shows these commands in the side panel, or the file that they wrote.
    pub fn show_commands(&mut self, entries: Range<usize>, file: Option<String>, cx: &mut Context<Self>) {
        let first = entries.start;
        let place = self.app.read(cx).session().and_then(|session| session.place_of_command(first));
        let (Some(place), Some(chat)) = (place, self.chat_mut()) else { return };
        chat.shown = Some(first);
        self.app.update(cx, |app, cx| match file {
            Some(file) => app.show_file(file, cx),
            None => app.show_commands(place..place + entries.len(), cx),
        });
        cx.notify();
    }

    /// When this entry came, if the user just saw it come.
    pub fn arrival(&self, entry: usize) -> Option<Instant> {
        self.chat()?.arrival(entry)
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
        let tile = app.folder().map(|folder| {
            let name = folder_name(folder);
            let groups = folders_by_age(&app.sessions);
            let order = groups.iter().position(|group| *group == folder).unwrap_or(groups.len());
            let path = SharedString::from(folder.display().to_string());
            letter_tile(&name, order, 20.0).id("folder").tooltip(ui::tooltip(path.clone()))
        });
        let is_menu_open = matches!(app.popup, Some(SessionPopup::Menu { .. }));
        let menu = app.current.clone().map(|id| {
            let app = self.app.clone();
            let width = Some(crate::features::session_menu::MENU_WIDTH);
            ui::menu_button("session-menu", colors(cx).secondary, width, cx, move |place, _, cx| {
                app.update(cx, |app, cx| app.open_popup(SessionPopup::Menu { id: id.clone(), place }, cx));
            })
            .ml(px(-5.0))
            // Not over its own open menu.
            .when(!is_menu_open, |button| button.tooltip(ui::tooltip("Rename, pin, archive and more")))
        });
        let inset = title_bar::header_inset(app.preferences.sidebar_open, window);
        let title =
            div().flex_1().min_w_0().truncate().text_body().font_weight(FontWeight::SEMIBOLD).children(title);
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(9.0))
            .h(px(HEADER_HEIGHT))
            .pl(px(16.0) + inset)
            .pr(px(10.0))
            .border_b_1()
            .border_color(colors(cx).hairline)
            .children(tile)
            .child(title)
            .child(self.pane_button(cx))
            .children(menu)
    }

    fn pane_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let is_open = self.app.read(cx).preferences.output_pane_open;
        let (name, color) = match is_open {
            true => (IconName::PanelRightOpen, colors(cx).ink),
            false => (IconName::PanelRight, colors(cx).secondary),
        };
        icon_button("output-pane", icon(name, 17.0, color), cx)
            .tooltip(ui::tooltip(format!("Terminal and files ({MAIN_KEY}{KEY_GAP}J)")))
            .on_click(cx.listener(|page, _, _, cx| {
                page.app.update(cx, |app, cx| app.run(UserAction::ToggleOutputPane, cx));
            }))
    }

    fn messages(&self, chat: &Chat, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let rows = list(chat.list.clone(), cx.processor(Self::row)).size_full();
        let top = if self.find.is_some() { BELOW_FIND_BAR } else { FADE };
        let top = motion::glide("top", top, motion::STANDARD, window, cx);
        let rows = rows.pt(px(top - ROW_GAP / 2.0)).pb(px(FADE - ROW_GAP / 2.0));
        // The id keeps what belongs to a row, such as parsed Markdown, apart between sessions.
        let id = SharedString::from(self.session.clone().unwrap_or_default());
        let messages = div().id(id).size_full().child(rows);
        // Another chat fades in, as soon as it is read from disk.
        let is_read = self.app.read(cx).session().is_some();
        let messages =
            messages.with_animation(("messages", usize::from(is_read)), motion::quick(), |rows, t| {
                rows.opacity(t)
            });
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(messages)
            .child(fade(180.0, cx).top_0())
            .child(fade(0.0, cx).bottom_0())
            .children(self.jump_button(chat, window, cx))
            .vertical_scrollbar(&chat.list)
    }

    /// Goes to the latest message. It says what came while the user was reading further up.
    fn jump_button(&self, chat: &Chat, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let is_needed = !chat.is_at_end();
        let id = ("jump", self.session.clone().unwrap_or_default());
        let shown = motion::presence(id, is_needed, motion::STANDARD, window, cx)?;
        let news = chat.shown_news;
        let colors = colors(cx);
        let (hovered, pressed) = (colors.group, colors.fill);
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
            .bg(colors.card)
            .shadow(vec![shadow(0.1, 6.0, 18.0)])
            .text_ui()
            .font_weight(FontWeight::MEDIUM)
            .when(is_needed, |button| {
                let button = button.occlude().cursor_pointer();
                button.hover(move |button| button.bg(hovered)).active(move |button| button.bg(pressed))
            })
            .when(news.is_some(), |button| button.px(px(12.0)))
            .child(icon(IconName::ArrowDown, 16.0, colors.ink))
            .children(news)
            .tooltip(ui::tooltip("Jump to latest"))
            .on_click(cx.listener(|page, _, _, cx| {
                if let Some(chat) = page.chat() {
                    chat.go_to_end();
                }
                cx.notify();
            }));
        // Centred also when it says what came. The row has no hitbox, so the mouse still reaches the text beside
        // the button.
        let button = motion::rise(button, shown);
        Some(div().absolute().bottom(px(10.0)).left_0().right_0().flex().justify_center().child(button))
    }

    fn find_bar(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let is_open = self.find.is_some();
        let t = motion::presence("find-bar", is_open, motion::STANDARD, window, cx)?;
        let bar = motion::surface(div().child(self.find_bar.clone()?), is_open, t);
        Some(div().absolute().top(px(56.0)).right(px(16.0)).child(bar))
    }

    fn row(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let content = self.row_content(index, window, cx);
        let column = div().w_full().max_w(px(CHAT_WIDTH)).children(content);
        div()
            .flex()
            .justify_center()
            .w_full()
            .px(px(PADDING))
            .py(px(ROW_GAP / 2.0))
            .child(column)
            .into_any_element()
    }

    fn row_content(&self, index: usize, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let chat = self.chat()?;
        let row = chat.rows.get(index)?.clone();
        let session = self.app.read(cx).session()?;
        Some(match row {
            Row::Thinking => {
                let glow = last_glow(session, chat.rows.get(index.wrapping_sub(1)), window, cx);
                let start = chat.thinking_since? + THINKING_DELAY;
                let t = motion::ease(motion::passed(start, motion::STANDARD, window, cx));
                let thinking = thinking_row(session.task.as_ref()?, Instant::now(), cx);
                div().relative().children(glow).child(div().opacity(t).child(thinking)).into_any_element()
            }
            Row::Commands(range) => {
                let commands = session.entries.get(range.clone())?.to_vec();
                group_row(self, range, &commands, window, cx).into_any_element()
            }
            Row::Entry(entry) => {
                let shown = session.entries.get(entry)?.clone();
                // New words of a reply fade in by themselves, and the Done pill pops.
                let moves = !matches!(shown, Entry::Reply(_) | Entry::Ending(Ending::Done { .. }));
                let content = match shown {
                    Entry::User(_) => user_bubble(&chat.text(index)?, cx).into_any_element(),
                    Entry::Attached(shown) => {
                        // The file as it is now, in its own app. A program is shown in its folder instead,
                        // so that a click never runs it.
                        let folder = session.info.folder.clone();
                        let on_file = move |path: String, cx: &mut App| {
                            let path = folder.join(path);
                            match crate::features::output::opens_as_program(&path) || path.is_dir() {
                                true => cx.reveal_path(&path),
                                false => cx.open_with_system(&path),
                            }
                        };
                        sent_row(entry, &shown, on_file, cx).into_any_element()
                    }
                    Entry::Reply(source) => {
                        let folder = session.info.folder.clone();
                        reply(&chat.text(index)?, &source, folder, cx).into_any_element()
                    }
                    Entry::Command(command) => {
                        command_row(self, entry, &command, window, cx).into_any_element()
                    }
                    Entry::Ending(ending) => ending_row(self, entry, &ending, window, cx).into_any_element(),
                };
                match chat.arrival(entry).filter(|_| moves) {
                    Some(at) => come_in(content, motion::passed(at, motion::GENTLE, window, cx)),
                    None => content,
                }
            }
        })
    }
}

/// Fades a new row in while it comes up. Its height does not change.
fn come_in(row: AnyElement, passed: f32) -> AnyElement {
    let t = motion::ease(passed);
    div().relative().w_full().top(px(RISE * (1.0 - t))).opacity(t).child(row).into_any_element()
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
        let composer = div().w_full().max_w(px(COMPOSER_WIDTH)).child(self.composer.clone());
        let messages = self.chat().map(|chat| self.messages(chat, window, cx));
        takes_drops(div(), &self.composer)
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .on_action(cx.listener(Self::scroll))
            .child(self.header(window, cx))
            .children(messages)
            .child(div().flex().flex_none().justify_center().px(px(PADDING - COMPOSER_INSET)).child(composer))
            .children(self.find_bar(window, cx))
            .children(drop_zone(&self.composer, cx))
    }
}
