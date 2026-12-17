//! What the window keeps of one session while the app runs: its rows, its parsed texts, and the place
//! where the user reads. So a session looks the same when the user comes back to it.

use std::{
    cell::RefCell,
    mem,
    rc::Rc,
    time::{Duration, Instant},
};

use gpui_kit::{
    Context, Entity, FollowMode, ListAlignment, ListState, component::text::TextViewState, prelude::*, px,
};

use super::{
    message, pictures,
    state::{Ending, Entry, Row, SessionState},
    view::SessionPage,
};

/// Rows this far outside the screen are measured already, so that scrolling is smooth.
const OVERDRAW: f32 = 600.0;
/// Longer than any row needs to come in.
const ARRIVAL_KEPT: Duration = Duration::from_secs(1);

/// A message or a reply as it is shown.
struct Text {
    view: Entity<TextViewState>,
    /// Of the text in the session. A reply only grows, so this tells if it changed.
    length: usize,
    has_pictures: bool,
}

/// One for each row, `None` if the row is not a text. They are kept for the whole session, because the
/// list has to know the height of texts outside the screen too.
type Texts = Rc<RefCell<Vec<Option<Text>>>>;

pub struct Chat {
    pub list: ListState,
    /// The rows the list knows.
    pub rows: Vec<Row>,
    texts: Texts,
    /// The first entry of the commands that the user clicked, to see them in the side panel.
    pub shown: Option<usize>,
    is_working: bool,
    /// The entries that came while the user was looking, and when. Kept here, because a row that scrolls
    /// out and back must not come again.
    arrivals: Vec<(usize, Instant)>,
    /// Since when the last row says that the AI is thinking.
    pub thinking_since: Option<Instant>,
    /// What the button to the latest message says. It keeps its text while it goes away.
    pub shown_news: Option<&'static str>,
    /// What there was the last time the user was at the end.
    seen: Progress,
    /// How many pictures were loaded when the rows were measured.
    pictures: usize,
}

/// How far a session got, to know what came since.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Progress {
    reply_length: usize,
    endings: usize,
}

impl Progress {
    pub fn of(entries: &[Entry]) -> Self {
        entries.iter().fold(Self::default(), |progress, entry| match entry {
            Entry::Reply(text) => Self { reply_length: progress.reply_length + text.len(), ..progress },
            Entry::Ending(_) => Self { endings: progress.endings + 1, ..progress },
            _ => progress,
        })
    }

    /// What the user has missed since then, in two words.
    pub fn news(self, entries: &[Entry]) -> Option<&'static str> {
        let now = Self::of(entries);
        if now.endings > self.endings {
            let last = entries.iter().rev().find_map(|entry| match entry {
                Entry::Ending(ending) => Some(ending),
                _ => None,
            })?;
            return Some(match last {
                Ending::Done { .. } => "Answer ready",
                Ending::Stopped { .. } => "Stopped",
                Ending::Failed { .. } => "Something went wrong",
            });
        }
        (now.reply_length > self.reply_length).then_some("New text")
    }
}

/// What [`Chat::changes`] found. Plain data, because the session cannot be read while the chat changes.
pub struct Changes {
    rows: Vec<Row>,
    /// How many rows at the start are the same.
    same: usize,
    /// The texts that are new or grew, as Markdown and with the length of their source.
    texts: Vec<(usize, Option<(String, usize)>)>,
    progress: Progress,
    news: Option<&'static str>,
    is_working: bool,
}

impl Changes {
    pub fn is_empty(&self) -> bool {
        self.texts.is_empty() && self.same == self.rows.len()
    }
}

impl Chat {
    /// Starts at the bottom, where the newest message is.
    pub fn new() -> Self {
        let texts = Texts::default();
        Self {
            list: empty_list(&texts),
            rows: Vec::new(),
            texts,
            shown: None,
            is_working: false,
            arrivals: Vec::new(),
            thinking_since: None,
            shown_news: None,
            seen: Progress::default(),
            pictures: 0,
        }
    }

    /// What is new in the session since the last time.
    pub fn changes(&self, session: &SessionState) -> Changes {
        let rows = session.rows();
        let same = self.rows.iter().zip(&rows).take_while(|(old, new)| old == new).count();
        let known = self.texts.borrow();
        let texts = rows.iter().enumerate().filter_map(|(index, row)| {
            let entry = match row {
                Row::Entry(entry) => session.entries.get(*entry),
                _ => None,
            };
            let length = entry.and_then(message::source).map(str::len);
            let is_known = index < same && known[index].as_ref().map(|text| text.length) == length;
            let markdown = || entry.and_then(message::markdown).zip(length);
            (!is_known).then(|| (index, markdown()))
        });
        Changes {
            texts: texts.collect(),
            rows,
            same,
            progress: Progress::of(&session.entries),
            news: self.news(session),
            is_working: session.is_working(),
        }
    }

    /// Takes the changes over, and tells the list. `was_shown`: the user saw the chat until now, so
    /// what comes is new to him.
    pub fn take(&mut self, changes: Changes, was_shown: bool, cx: &mut Context<SessionPage>) {
        let Changes { rows, same, texts, progress, news, is_working } = changes;
        // Asked first, because the list does not know the height of rows that are about to come.
        if self.is_at_end() {
            self.seen = progress;
        } else {
            self.shown_news = news;
        }
        self.note_arrivals(&rows, was_shown);
        if same < self.rows.len().max(rows.len()) {
            self.list.splice(same..self.rows.len(), rows.len() - same);
            // Without this, the list measures new rows only when they come near the screen.
            self.list.remeasure_items(same..rows.len());
            self.rows = rows;
        }
        self.texts.borrow_mut().truncate(same);
        for (row, text) in texts {
            self.take_text(row, text, cx);
        }
        let was_working = mem::replace(&mut self.is_working, is_working);
        // The user sent a message and wants to see the answer, also after scrolling up.
        if is_working && !was_working {
            self.shown = None;
            self.go_to_end();
        }
    }

    /// Notes what is new in these rows. Nothing is new in a chat that was just opened.
    fn note_arrivals(&mut self, rows: &[Row], was_shown: bool) {
        let now = Instant::now();
        let is_thinking = rows.last() == Some(&Row::Thinking);
        self.thinking_since = is_thinking.then(|| self.thinking_since.unwrap_or(now));
        self.arrivals.retain(|(_, at)| at.elapsed() < ARRIVAL_KEPT);
        if was_shown && !self.rows.is_empty() {
            let known = self.rows.iter().map(end_of).max().unwrap_or_default();
            let new = rows.iter().filter_map(|row| match row {
                Row::Entry(entry) if *entry >= known => Some((*entry, now)),
                _ => None,
            });
            self.arrivals.extend(new);
        }
    }

    /// When this entry came, if that was a moment ago.
    pub fn arrival(&self, entry: usize) -> Option<Instant> {
        self.arrivals.iter().rev().find(|(new, _)| *new == entry).map(|(_, at)| *at)
    }

    fn take_text(&self, row: usize, text: Option<(String, usize)>, cx: &mut Context<SessionPage>) {
        let mut texts = self.texts.borrow_mut();
        // Keeps what is parsed already, and lets only the new words fade in.
        if let (Some(Some(known)), Some((markdown, length))) = (texts.get_mut(row), &text) {
            known.length = *length;
            known.has_pictures = pictures::are_in(markdown);
            known.view.update(cx, |view, cx| view.set_text(markdown, cx));
            self.list.remeasure_items(row..row + 1);
            return;
        }
        let text = text.map(|(markdown, length)| {
            let view = cx.new(|cx| TextViewState::markdown(&markdown, cx));
            cx.observe(&view, SessionPage::on_text_change).detach();
            Text { view, length, has_pictures: pictures::are_in(&markdown) }
        });
        match texts.get_mut(row) {
            Some(known) => *known = text,
            None => texts.push(text),
        }
    }

    /// A picture has its size only once it is loaded.
    pub fn measure_pictures(&mut self) {
        let loaded = pictures::loaded();
        if mem::replace(&mut self.pictures, loaded) == loaded {
            return;
        }
        for (row, text) in self.texts.borrow().iter().enumerate() {
            if text.as_ref().is_some_and(|text| text.has_pictures) {
                self.list.remeasure_items(row..row + 1);
            }
        }
    }

    /// The parsed text of a row.
    pub fn text(&self, row: usize) -> Option<Entity<TextViewState>> {
        self.texts.borrow().get(row)?.as_ref().map(|text| text.view.clone())
    }

    /// Also if everything fits on the screen.
    pub fn is_at_end(&self) -> bool {
        let fits = || self.list.max_offset_for_scrollbar().y <= px(0.0);
        self.list.is_following_tail() || self.list.is_scrolled_to_end().unwrap_or_else(fits)
    }

    pub fn go_to_end(&self) {
        self.list.set_follow_mode(FollowMode::Tail);
    }

    pub fn news(&self, session: &SessionState) -> Option<&'static str> {
        self.seen.news(&session.entries)
    }

    /// The row that shows an entry. Several commands can share one.
    pub fn row_of(&self, entry: usize) -> Option<usize> {
        self.rows.iter().position(|row| match row {
            Row::Entry(shown) => *shown == entry,
            Row::Commands(range) => range.contains(&entry),
            Row::Thinking => false,
        })
    }
}

/// The first entry after a row.
fn end_of(row: &Row) -> usize {
    match row {
        Row::Entry(entry) => entry + 1,
        Row::Commands(range) => range.end,
        Row::Thinking => 0,
    }
}

/// Measures every row, not only those near the screen. A row it does not know counts as empty, and then
/// scrolling jumps and the scroll bar is wrong.
fn empty_list(texts: &Texts) -> ListState {
    let list = ListState::new(0, ListAlignment::Top, px(OVERDRAW)).measure_all();
    let texts = texts.clone();
    // A long reply is parsed in the background. Until then its height is not final.
    list.set_item_measurement_readiness(move |row, cx| {
        let texts = texts.borrow();
        texts.get(row).and_then(Option::as_ref).is_none_or(|text| !text.view.read(cx).is_parsing())
    });
    list.set_follow_mode(FollowMode::Tail);
    list
}
