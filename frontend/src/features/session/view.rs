//! An open session: its header, its messages, and the composer.

use std::{
    collections::{HashMap, HashSet},
    mem,
    ops::Range,
    time::{Duration, Instant},
};

use gpui_kit::{
    AnyElement, App, Context, Div, Entity, FontWeight, ListOffset, Pixels, SharedString, Window, canvas,
    component::{scroll::ScrollableElement, text::TextViewState},
    div, linear_color_stop, linear_gradient, list,
    prelude::*,
    px,
};

use super::{
    attach_box::drop_zone,
    chat::Chat,
    command_rows::{command_row, group_row},
    composer::Composer,
    endings::ending_row,
    find::{Find, FindBar},
    message::{self, reply, user_bubble},
    pictures,
    plan_card::plan_row,
    question_card::{QuestionUi, question_row},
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
    workspace::SHEET_CORNER,
};

/// Of the composer. The messages are a little narrower.
/// The message box's text starts this far in from its edge, so the box is that much wider than the chat on each
/// side, and the two texts line up at any width.
const COMPOSER_INSET: f32 = 15.0;
const COMPOSER_WIDTH: f32 = CHAT_WIDTH + 2.0 * COMPOSER_INSET;
/// The composer's corner: the same as the sheet's around it.
pub(super) const COMPOSER_CORNER: f32 = SHEET_CORNER;
const CHAT_WIDTH: f32 = 680.0;
/// At both sides of the page.
const PADDING: f32 = 24.0;
/// Between two rows of the chat.
const ROW_GAP: f32 = 12.0;
/// Below the user's message it is a little more, so that the answer stands apart from it.
const BELOW_BUBBLE: f32 = 8.0;
/// The find bar lies over the start of the chat.
const BELOW_FIND_BAR: f32 = 58.0;
/// Text fades out over this height at the top and the bottom of the chat. The list has the same space
/// at its ends, so that nothing at rest is faded.
pub const FADE: f32 = 24.0;
/// For a row that was not on the screen yet: about this many letters fit in a line of the chat.
const GUESSED_LINE_LENGTH: usize = 90;
const GUESSED_LINE_HEIGHT: f32 = 22.0;
/// A new row comes up this far.
const RISE: f32 = 6.0;
/// The AI may go on at once, and then "Thinking" would only flash. Its row is there from the start, so
/// nothing moves when the word comes.
const THINKING_DELAY: Duration = Duration::from_millis(150);

pub struct SessionPage {
    pub app: Entity<AppState>,
    composer: Entity<Composer>,
    /// The session on screen.
    pub(super) session: Option<String>,
    /// Another page was on screen since this one was drawn, so what came meanwhile is not shown as new.
    was_away: bool,
    /// Every session that was on screen, by its id.
    pub(super) chats: HashMap<String, Chat>,
    pub(super) find: Option<Find>,
    /// The bar of the last find. It is still shown while it closes.
    pub(super) find_bar: Option<Entity<FindBar>>,
    /// The lines of commands that the user opened in place, by session and first entry.
    open_groups: HashSet<(String, usize)>,
    /// The first entry of the row under the mouse. Its turn shows its numbers.
    hovered_entry: Option<usize>,
    /// What the user picked and typed on the question cards that wait, by session and call.
    pub(super) questions: HashMap<(String, String), QuestionUi>,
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
        cx.subscribe_in(&app, window, |page, _, event, window, cx| match event {
            AppEvent::FindInSession => page.open_find(window, cx),
            AppEvent::ShowInChat(entry) => {
                page.reveal_entry(*entry);
                cx.notify();
            }
            _ => {}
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
            open_groups: HashSet::new(),
            hovered_entry: None,
            questions: HashMap::new(),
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

    /// Scrolls the chat to the row of an entry, with some of what is above it, unless the row is on
    /// screen. Gives the row.
    pub(super) fn reveal_entry(&mut self, entry: usize) -> Option<usize> {
        let chat = self.chat_mut()?;
        let row = chat.row_of(entry)?;
        chat.list.pause_following_tail();
        let is_on_screen = chat.list.bounds_for_item(row).is_some_and(|bounds| {
            let screen = chat.list.viewport_bounds();
            // The list leaves its own padding out of the bounds, and the end of the screen is faded.
            bounds.top() >= screen.top() && bounds.bottom() + px(2.0 * FADE) <= screen.bottom()
        });
        if !is_on_screen {
            chat.list.scroll_to(ListOffset { item_ix: row, offset_in_item: px(0.0) });
            // Some of what is above it, to know where one is.
            chat.list.scroll_by(px(-60.0));
        }
        Some(row)
    }

    /// Takes over what is new in the session on screen.
    fn follow_session(&mut self, window: &Window, cx: &mut Context<Self>) {
        let current = self.app.read(cx).current.clone();
        let is_same = current == self.session;
        let was_shown = is_same && !mem::take(&mut self.was_away);
        if !is_same {
            self.close_find(cx);
            self.session = current;
            // The row under the mouse was one of the other chat.
            self.hovered_entry = None;
            self.forget_deleted(cx);
        }
        let Some(id) = &self.session else { return };
        let chat = self.chats.entry(id.clone()).or_insert_with(Chat::new);
        let Some(changes) = self.app.read(cx).session().map(|session| chat.changes(session)) else { return };
        if let Some(find) = &mut self.find {
            find.is_stale |= !changes.is_empty();
        }
        chat.take(changes, was_shown, cx);
        chat.measure_pictures();
        chat.measure_near(window.viewport_size().height);
        self.renew_matches(cx);
    }

    /// Drops the rows of sessions that are gone, such as deleted ones. The rows of the others stay, so that
    /// going back to one is quick.
    fn forget_deleted(&mut self, cx: &App) {
        let app = self.app.read(cx);
        let current = self.session.as_ref();
        let is_kept =
            |id: &String| current == Some(id) || app.sessions.iter().any(|session| &session.id == id);
        self.chats.retain(|id, _| is_kept(id));
        self.open_groups.retain(|(id, _)| is_kept(id));
        self.questions.retain(|(id, _), _| is_kept(id));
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

    /// Whether the line of the commands from this entry on is open in place.
    pub fn is_open_group(&self, first: usize) -> bool {
        let Some(session) = &self.session else { return false };
        self.open_groups.contains(&(session.clone(), first))
    }

    /// Opens the line of the commands from this entry on in place, or closes it.
    pub fn toggle_group(&mut self, first: usize, cx: &mut Context<Self>) {
        let Some(session) = self.session.clone() else { return };
        let key = (session, first);
        if !self.open_groups.remove(&key) {
            self.open_groups.insert(key);
        }
        cx.notify();
    }

    /// Whether the mouse is over the turn that ends at this entry: from after the ending before it.
    pub fn is_turn_hovered(&self, ending: usize, cx: &App) -> bool {
        let Some(hovered) = self.hovered_entry.filter(|hovered| *hovered <= ending) else { return false };
        let session = self.app.read(cx).session();
        let between = session.and_then(|session| session.entries.get(hovered..ending));
        between.is_some_and(|between| !between.iter().any(|entry| matches!(entry, Entry::Ending(_))))
    }

    fn on_row_hover(&mut self, entry: Option<usize>, is_hovered: bool, cx: &mut Context<Self>) {
        let hovered = match is_hovered {
            true => entry,
            // The mouse may already be over the next row.
            false if self.hovered_entry == entry => None,
            false => return,
        };
        if self.hovered_entry != hovered {
            self.hovered_entry = hovered;
            cx.notify();
        }
    }

    /// Whether the message box is empty, so that a question that comes may take the keyboard.
    pub(super) fn composer_is_empty(&self, cx: &App) -> bool {
        self.composer.read(cx).text(cx).trim().is_empty()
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
        // The menu opens below the title from the keyboard, when the sidebar does not show the session's row.
        let places = app.menu_places.title.clone();
        let note = canvas(move |bounds, _, _| places.set(Some(bounds)), |_, _, _, _| {}).absolute().inset_0();
        let title = div()
            .relative()
            .flex_1()
            .min_w_0()
            .truncate()
            .text_body()
            .font_weight(FontWeight::SEMIBOLD)
            .child(note)
            .children(title);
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
        let messages = motion::fade_in(messages, ("messages", usize::from(is_read)), motion::QUICK);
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
        let Some(chat) = self.chat() else { return div().into_any_element() };
        if !chat.draws_whole(index) {
            let height = chat.stand_in_height(index, || self.guess_height(index, cx));
            return div().w_full().h(height).into_any_element();
        }
        let note_height = chat.note_height(index);
        let first_entry = match chat.rows.get(index) {
            Some(Row::Entry(entry)) => Some(*entry),
            Some(Row::Commands(range)) => Some(range.start),
            _ => None,
        };
        let session = self.app.read(cx).session();
        let is_bubble = first_entry
            .and_then(|entry| session?.entries.get(entry))
            .is_some_and(|entry| matches!(entry, Entry::User(_)));
        self.make_text(index, cx);
        if let Some(entry) = first_entry {
            self.prepare_question(entry, window, cx);
        }
        let content = self.row_content(index, window, cx);
        let column = div().w_full().max_w(px(CHAT_WIDTH)).children(content);
        // It notes its height, for the time when it only stands in.
        let measure = canvas(move |bounds, _, _| note_height(bounds.size.height), |_, _, _, _| {});
        div()
            .id(("row", index))
            .relative()
            .flex()
            .justify_center()
            .w_full()
            .px(px(PADDING))
            .py(px(ROW_GAP / 2.0))
            .when(is_bubble, |row| row.pb(px(ROW_GAP / 2.0 + BELOW_BUBBLE)))
            .on_hover(cx.listener(move |page, is_hovered: &bool, _, cx| {
                page.on_row_hover(first_entry, *is_hovered, cx)
            }))
            .child(column)
            .child(measure.absolute().top_0().left_0().size_full())
            .into_any_element()
    }

    /// Parses the text of a row, which is only done once it is needed.
    pub(super) fn make_text(&self, index: usize, cx: &mut Context<Self>) {
        let Some(chat) = self.chat().filter(|chat| chat.lacks_text(index)) else { return };
        let Some(Row::Entry(entry)) = chat.rows.get(index) else { return };
        let entry = self.app.read(cx).session().and_then(|session| session.entries.get(*entry));
        let Some((markdown, source)) =
            entry.and_then(|entry| message::markdown(entry).zip(message::source(entry)))
        else {
            return;
        };
        let length = source.len();
        chat.make_text(index, &markdown, length, cx);
    }

    /// About how tall a row is that was not on the screen yet, from the length of its text.
    fn guess_height(&self, index: usize, cx: &App) -> Pixels {
        let row = self.chat().and_then(|chat| chat.rows.get(index));
        let session = self.app.read(cx).session();
        let entry = match row {
            Some(Row::Entry(entry)) => session.and_then(|session| session.entries.get(*entry)),
            _ => None,
        };
        let lines = |text: &str| -> usize {
            text.lines().map(|line| line.chars().count().div_ceil(GUESSED_LINE_LENGTH).max(1)).sum()
        };
        let content = match entry {
            Some(Entry::Reply(text)) => GUESSED_LINE_HEIGHT * lines(text) as f32,
            Some(Entry::User(text)) => GUESSED_LINE_HEIGHT * lines(text) as f32 + 20.0 + BELOW_BUBBLE,
            Some(Entry::Question(card)) if card.is_waiting() => {
                180.0 + 46.0 * card.question.options.len() as f32
            }
            Some(Entry::Question(_)) => 64.0,
            Some(Entry::Plan(card)) if card.is_waiting() => {
                260.0 + 22.0 * card.plan.sees.len() as f32 + 44.0 * card.plan.tasks.len() as f32
            }
            Some(Entry::Plan(_)) => 70.0,
            _ => GUESSED_LINE_HEIGHT,
        };
        px(content + ROW_GAP)
    }

    fn row_content(&self, index: usize, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let chat = self.chat()?;
        let row = chat.rows.get(index)?.clone();
        let entry = match row {
            Row::Thinking => {
                let session = self.app.read(cx).session()?;
                let start = chat.thinking_since? + THINKING_DELAY;
                let t = motion::ease(motion::passed(start, motion::STANDARD, window, cx));
                let thinking = thinking_row(session.task.as_ref()?, Instant::now(), cx);
                let row = div().relative().child(div().opacity(t).child(thinking));
                return Some(row.into_any_element());
            }
            Row::Commands(range) => return Some(group_row(self, range, cx)?.into_any_element()),
            Row::Entry(entry) => entry,
        };
        // Read from the session, not copied, because this runs on every frame.
        let session = self.app.read(cx).session()?;
        let shown = session.entries.get(entry)?;
        // New words of a reply fade in by themselves, and the Done pill pops.
        let moves = !matches!(shown, Entry::Reply(_) | Entry::Ending(Ending::Done { .. }));
        let content = match shown {
            Entry::User(_) => user_bubble(&chat.text(index)?, cx).into_any_element(),
            Entry::Attached(shown) => {
                // The file as it is now, in its own app. A program is shown in its folder instead,
                // so that a click never runs it. The path comes from the transcript, which can be
                // edited, so one to another computer is not even looked at.
                let folder = session.info.folder.clone();
                let on_file = move |path: String, cx: &mut App| {
                    let path = folder.join(path);
                    if pictures::is_remote(&path) {
                        return;
                    }
                    match crate::features::output::opens_as_program(&path) || path.is_dir() {
                        true => cx.reveal_path(&path),
                        false => cx.open_with_system(&path),
                    }
                };
                let store = Some(session.attachments.clone());
                sent_row(entry, shown, store, on_file, cx).into_any_element()
            }
            Entry::Reply(_) => {
                let folder = session.info.folder.clone();
                // Only the reply that is being written can still get the end of a block.
                let is_finished = !session.is_working() || entry + 1 < session.entries.len();
                reply(&chat.text(index)?, folder, is_finished, cx).into_any_element()
            }
            Entry::Command(_) => command_row(self, entry, window, cx)?.into_any_element(),
            Entry::Question(_) => question_row(self, entry, cx)?,
            Entry::Plan(_) => plan_row(self, entry, cx)?,
            Entry::Ending(ending) => {
                let ending = ending.clone();
                ending_row(self, entry, &ending, window, cx).into_any_element()
            }
        };
        match chat.arrival(entry).filter(|_| moves) {
            Some(at) => Some(come_in(content, motion::passed(at, motion::GENTLE, window, cx))),
            None => Some(content),
        }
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
        self.follow_session(window, cx);
        let composer = div().w_full().max_w(px(COMPOSER_WIDTH)).child(self.composer.clone());
        let messages = self.chat().map(|chat| self.messages(chat, window, cx));
        div()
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
