//! What the window keeps of one session while the app runs: its rows, its parsed texts, and the place
//! where the user reads. So a session looks the same when the user comes back to it.
//!
//! The list measures every row, so that the scroll bar is right. But only the rows near the place where
//! the user reads are drawn whole for that. The others stand in with an empty box as tall as they were
//! last time, or as tall as their text guesses. They are drawn whole as soon as the user comes near them.
//! So a long chat costs little when the window changes its width or a session opens.

use std::{
    cell::RefCell,
    mem,
    ops::Range,
    rc::Rc,
    time::{Duration, Instant},
};

use gpui_kit::{
    Context, Entity, FollowMode, ListAlignment, ListState, Pixels, component::text::TextViewState,
    prelude::*, px,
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
/// No row is lower. A row that was not seen yet counts as this tall, to know which rows are near.
const LOWEST_ROW: f32 = 30.0;
/// Rows within this many screens above or below the place where the user reads are drawn whole.
const NEAR_SCREENS: f32 = 2.0;

/// A message or a reply as it is shown.
struct Text {
    /// Made when the row is drawn whole or searched, because parsing every text of a long chat takes long.
    view: Option<Entity<TextViewState>>,
    /// Of the text in the session. A reply only grows, so this tells if it changed.
    length: usize,
    has_pictures: bool,
}

/// One for each row, `None` if the row is not a text. They are kept for the whole session, because the
/// list has to know the height of texts outside the screen too.
type Texts = Rc<RefCell<Vec<Option<Text>>>>;

/// How a row was drawn when the list measured it the last time.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
enum Drawn {
    #[default]
    Not,
    Whole,
    /// An empty box of its height.
    StandIn,
}

/// What the chat knows about the height of a row.
#[derive(Debug, Clone, Copy, Default)]
struct Size {
    drawn: Drawn,
    /// How tall it was on the screen the last time, maybe at another width.
    seen: Option<Pixels>,
    /// How tall its text makes it, for a row that was not seen yet.
    guess: Option<Pixels>,
}

/// One for each row, shared with the list and with the rows on screen.
type Sizes = Rc<RefCell<Vec<Size>>>;

pub struct Chat {
    pub list: ListState,
    /// The rows the list knows.
    pub rows: Vec<Row>,
    texts: Texts,
    sizes: Sizes,
    /// The rows that are drawn whole.
    near: Range<usize>,
    /// Of the session, when the rows were taken over. `None` before that.
    revision: Option<u64>,
    /// Of the session, when the rows were taken over.
    progress: Progress,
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

    /// What the user has missed since then, in two words. `now` is the progress of `entries`.
    pub fn news(self, now: Self, entries: &[Entry]) -> Option<&'static str> {
        if now.endings > self.endings {
            let place = entries.iter().rposition(|entry| matches!(entry, Entry::Ending(_)))?;
            let Entry::Ending(last) = &entries[place] else { return None };
            let asks = matches!(entries[..place].last(), Some(Entry::Question(_)));
            return Some(match last {
                Ending::Done { .. } if asks => "Question for you",
                Ending::Done { .. } => "Answer ready",
                Ending::Stopped { .. } => "Stopped",
                Ending::Failed { .. } => "Something went wrong",
            });
        }
        (now.reply_length > self.reply_length).then_some("New text")
    }
}

/// What a text of a row became.
enum TextChange {
    /// Its Markdown and the length of its source. `None` for a row that is not a text.
    Whole(Option<(String, usize)>),
    /// A reply that grew by this Markdown, with the length of its source now and its last lines: those
    /// that the new words are in.
    Grew { added: String, length: usize, last_lines: String },
}

/// What [`Chat::changes`] found. Plain data, because the session cannot be read while the chat changes.
pub struct Changes {
    revision: u64,
    /// `None` if they are the same as before.
    rows: Option<Vec<Row>>,
    /// How many rows at the start are the same.
    same: usize,
    /// The texts that are new or changed.
    texts: Vec<(usize, TextChange)>,
    progress: Progress,
    news: Option<&'static str>,
    is_working: bool,
}

impl Changes {
    /// Whether the rows and their texts are as before.
    pub fn is_empty(&self) -> bool {
        self.texts.is_empty() && self.rows.is_none()
    }
}

impl Chat {
    /// Starts at the bottom, where the newest message is.
    pub fn new() -> Self {
        let texts = Texts::default();
        let sizes = Sizes::default();
        Self {
            list: empty_list(&texts, &sizes),
            rows: Vec::new(),
            texts,
            sizes,
            near: 0..0,
            revision: None,
            progress: Progress::default(),
            shown: None,
            is_working: false,
            arrivals: Vec::new(),
            thinking_since: None,
            shown_news: None,
            seen: Progress::default(),
            pictures: 0,
        }
    }

    /// What is new in the session since the last time. Little work if the session did not change, so it
    /// can run on every frame.
    pub fn changes(&self, session: &SessionState) -> Changes {
        let revision = session.revision();
        let is_known = self.revision == Some(revision);
        let is_working = session.is_working();
        let progress = if is_known { self.progress } else { Progress::of(&session.entries) };
        let news = self.seen.news(progress, &session.entries);
        let mut changes = Changes {
            revision,
            rows: None,
            same: self.rows.len(),
            texts: Vec::new(),
            progress,
            news,
            is_working,
        };
        if is_known && !is_working {
            return changes;
        }
        // While a task runs its rows change with time alone, but only the last one. So only the rows from
        // there are made again.
        let last = self.rows.iter().rposition(|row| *row != Row::Thinking);
        let first = last.filter(|_| is_known).unwrap_or(0);
        let mut rows = session.rows_from(first.checked_sub(1).map_or(0, |before| end_of(&self.rows[before])));
        let same = self.rows[first..].iter().zip(&rows).take_while(|(old, new)| old == new).count();
        let new = rows.split_off(same);
        let same = first + same;
        // Unless the session changed, the texts of the rows that stayed are the same.
        changes.texts = self.text_changes(session, &new, if is_known { same } else { 0 }, same);
        if same < self.rows.len() || !new.is_empty() {
            changes.rows = Some(new);
        }
        changes.same = same;
        changes
    }

    /// The texts that are not the ones that the chat has, of the rows from `from` on. The rows before `same`
    /// stay, and `new` come after them.
    fn text_changes(
        &self,
        session: &SessionState,
        new: &[Row],
        from: usize,
        same: usize,
    ) -> Vec<(usize, TextChange)> {
        let known = self.texts.borrow();
        let change = |index: usize, row: &Row| {
            let entry = match row {
                Row::Entry(entry) => session.entries.get(*entry),
                _ => None,
            };
            let source = entry.and_then(message::source);
            let length = source.map(str::len);
            let known = known.get(index).and_then(Option::as_ref).filter(|_| index < same);
            if index < same && known.map(|text| text.length) == length {
                return None;
            }
            // New words of a reply only come at its end.
            let is_reply = matches!(entry, Some(Entry::Reply(_)));
            let grown = known.zip(source).filter(|(text, source)| {
                is_reply && text.length < source.len() && source.is_char_boundary(text.length)
            });
            Some(match grown {
                Some((text, source)) => {
                    let line_start = source[..text.length].rfind('\n').map_or(0, |end| end + 1);
                    TextChange::Grew {
                        added: source[text.length..].to_owned(),
                        length: source.len(),
                        last_lines: source[line_start..].to_owned(),
                    }
                }
                None => TextChange::Whole(entry.and_then(message::markdown).zip(length)),
            })
        };
        let rows = self.rows[..same].iter().chain(new).enumerate().skip(from);
        rows.filter_map(|(index, row)| Some((index, change(index, row)?))).collect()
    }

    /// Takes the changes over, and tells the list. `was_shown`: the user saw the chat until now, so
    /// what comes is new to him.
    pub fn take(&mut self, changes: Changes, was_shown: bool, cx: &mut Context<SessionPage>) {
        let Changes { revision, rows, same, texts, progress, news, is_working } = changes;
        self.revision = Some(revision);
        self.progress = progress;
        // After the transcript was made shorter, what comes again is new too.
        self.seen = Progress {
            reply_length: self.seen.reply_length.min(progress.reply_length),
            endings: self.seen.endings.min(progress.endings),
        };
        // Asked first, because the list does not know the height of rows that are about to come.
        if self.is_at_end() {
            self.seen = progress;
        } else {
            self.shown_news = news;
        }
        self.note_arrivals(rows.as_deref(), same, was_shown);
        if let Some(new) = rows {
            self.list.splice(same..self.rows.len(), new.len());
            // Without this, the list measures new rows only when they come near the screen.
            self.list.remeasure_items(same..same + new.len());
            self.rows.truncate(same);
            self.rows.extend(new);
            let mut sizes = self.sizes.borrow_mut();
            sizes.truncate(same);
            sizes.resize(self.rows.len(), Size::default());
            self.texts.borrow_mut().truncate(same);
        }
        for (row, text) in texts {
            self.take_text(row, text, was_shown, cx);
        }
        let was_working = mem::replace(&mut self.is_working, is_working);
        // The user sent a message and wants to see the answer, also after scrolling up.
        if is_working && !was_working {
            self.shown = None;
            self.go_to_end();
        }
    }

    /// Notes what is new: the rows that come after the first `same` ones, if they changed. Nothing is new
    /// in a chat that was just opened.
    fn note_arrivals(&mut self, new: Option<&[Row]>, same: usize, was_shown: bool) {
        let now = Instant::now();
        let last = match new {
            Some(new) => new.last().or(self.rows[..same].last()),
            None => self.rows.last(),
        };
        self.thinking_since = (last == Some(&Row::Thinking)).then(|| self.thinking_since.unwrap_or(now));
        self.arrivals.retain(|(_, at)| at.elapsed() < ARRIVAL_KEPT);
        let Some(new) = new.filter(|_| was_shown && !self.rows.is_empty()) else { return };
        // Only "Thinking" can come after the last entry.
        let known = self.rows.iter().rev().take(2).map(end_of).max().unwrap_or_default();
        let new = new.iter().filter_map(|row| match row {
            Row::Entry(entry) if *entry >= known => Some((*entry, now)),
            _ => None,
        });
        self.arrivals.extend(new);
    }

    /// When this entry came, if that was a moment ago.
    pub fn arrival(&self, entry: usize) -> Option<Instant> {
        self.arrivals.iter().rev().find(|(new, _)| *new == entry).map(|(_, at)| *at)
    }

    /// `was_shown`: the chat saw every change. Otherwise a reply that seems to have grown may be another one,
    /// such as after a retry while the user was away, so it is parsed again.
    fn take_text(&self, row: usize, text: TextChange, was_shown: bool, cx: &mut Context<SessionPage>) {
        let mut texts = self.texts.borrow_mut();
        if let Some(size) = self.sizes.borrow_mut().get_mut(row) {
            size.guess = None;
        }
        // Keeps what is parsed already, and lets only the new words fade in.
        if let Some(Some(known)) = texts.get_mut(row) {
            match &text {
                TextChange::Grew { length, .. } if !was_shown => {
                    known.length = *length;
                    // Made again from the session when it is drawn, which also looks for pictures.
                    known.view = None;
                    known.has_pictures = true;
                }
                TextChange::Grew { added, length, last_lines } => {
                    known.length = *length;
                    known.has_pictures |= pictures::are_in(last_lines);
                    if let Some(view) = &known.view {
                        view.update(cx, |view, cx| view.push_str(added, cx));
                    }
                }
                TextChange::Whole(Some((markdown, length))) => {
                    known.length = *length;
                    known.has_pictures = pictures::are_in(markdown);
                    if let Some(view) = &known.view {
                        view.update(cx, |view, cx| view.set_text(markdown, cx));
                    }
                }
                TextChange::Whole(None) => {}
            }
            self.list.remeasure_items(row..row + 1);
            return;
        }
        let TextChange::Whole(text) = text else { return };
        let text = text.map(|(markdown, length)| Text {
            view: None,
            length,
            has_pictures: pictures::are_in(&markdown),
        });
        match texts.get_mut(row) {
            Some(known) => *known = text,
            None => texts.push(text),
        }
    }

    /// A picture has its size only once it is loaded. Pictures load only in rows drawn whole, so only
    /// those with pictures are measured again: a box that stands in keeps its height.
    pub fn measure_pictures(&mut self) {
        let loaded = pictures::loaded();
        if mem::replace(&mut self.pictures, loaded) == loaded {
            return;
        }
        let (texts, sizes) = (self.texts.borrow(), self.sizes.borrow());
        for row in self.near.clone() {
            let has_pictures = texts.get(row).and_then(Option::as_ref).is_some_and(|text| text.has_pictures);
            let is_whole = sizes.get(row).is_some_and(|size| size.drawn == Drawn::Whole);
            if has_pictures && is_whole {
                self.list.remeasure_items(row..row + 1);
            }
        }
    }

    /// The parsed text of a row.
    pub fn text(&self, row: usize) -> Option<Entity<TextViewState>> {
        self.texts.borrow().get(row)?.as_ref()?.view.clone()
    }

    /// Whether the row is a text that is not parsed yet. See [`Self::make_text`].
    pub fn lacks_text(&self, row: usize) -> bool {
        self.texts.borrow().get(row).and_then(Option::as_ref).is_some_and(|text| text.view.is_none())
    }

    /// Parses the text of a row, if that was not done yet. `markdown` is its text in the session now.
    pub fn make_text(&self, row: usize, markdown: &str, length: usize, cx: &mut Context<SessionPage>) {
        let mut texts = self.texts.borrow_mut();
        let Some(Some(text)) = texts.get_mut(row) else { return };
        if text.view.is_none() {
            text.has_pictures = pictures::are_in(markdown);
            let view = cx.new(|cx| TextViewState::markdown(markdown, cx));
            cx.observe(&view, SessionPage::on_text_change).detach();
            text.view = Some(view);
            text.length = length;
        }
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
        self.seen.news(Progress::of(&session.entries), &session.entries)
    }

    /// The row that shows an entry. Several commands can share one.
    pub fn row_of(&self, entry: usize) -> Option<usize> {
        // The rows are in the order of their entries, and "Thinking" is last.
        let row = self.rows.partition_point(|row| row != &Row::Thinking && end_of(row) <= entry);
        match self.rows.get(row)? {
            Row::Entry(shown) => (*shown == entry).then_some(row),
            Row::Commands(range) => range.contains(&entry).then_some(row),
            Row::Thinking => None,
        }
    }

    /// Finds the rows near the place where the user reads, on a screen this tall, and has those of them
    /// that only stand in drawn whole. Call it before the list is drawn.
    pub fn measure_near(&mut self, screen: Pixels) {
        self.near = self.rows_near(screen);
        let sizes = self.sizes.borrow();
        let mut row = self.near.start;
        while row < self.near.end {
            let stands_in = |row: usize| sizes.get(row).is_some_and(|size| size.drawn == Drawn::StandIn);
            let start = row;
            while row < self.near.end && stands_in(row) {
                row += 1;
            }
            if row > start {
                self.list.remeasure_items(start..row);
            }
            row += 1;
        }
    }

    fn rows_near(&self, screen: Pixels) -> Range<usize> {
        let count = self.rows.len();
        let top = match self.list.is_following_tail() {
            true => count,
            false => self.list.logical_scroll_top().item_ix.min(count),
        };
        let reach = screen * NEAR_SCREENS + px(OVERDRAW);
        let sizes = self.sizes.borrow();
        let height = |row: usize| sizes.get(row).and_then(|size| size.seen).unwrap_or(px(LOWEST_ROW));
        let (mut start, mut above) = (top, px(0.0));
        while start > 0 && above < reach {
            start -= 1;
            above += height(start);
        }
        // The part of the top row that is above the screen does not count: a reply can be taller than the
        // reach, and the rows below its end would stay empty boxes.
        let scrolled = match self.list.is_following_tail() {
            true => px(0.0),
            false => self.list.logical_scroll_top().offset_in_item,
        };
        let (mut end, mut below) = (top, -scrolled);
        while end < count && below < reach {
            below += height(end);
            end += 1;
        }
        start..end
    }

    /// Whether this row is drawn whole. Otherwise an empty box of [`Self::stand_in_height`] stands in.
    /// It notes how the row is drawn.
    pub fn draws_whole(&self, row: usize) -> bool {
        let whole = self.near.contains(&row);
        if let Some(size) = self.sizes.borrow_mut().get_mut(row) {
            size.drawn = if whole { Drawn::Whole } else { Drawn::StandIn };
        }
        whole
    }

    /// How tall the box is that stands in for a row. `guess` tells it for a row that was not seen yet.
    pub fn stand_in_height(&self, row: usize, guess: impl FnOnce() -> Pixels) -> Pixels {
        let mut sizes = self.sizes.borrow_mut();
        let Some(size) = sizes.get_mut(row) else { return guess() };
        size.seen.or(size.guess).unwrap_or_else(|| *size.guess.insert(guess()))
    }

    /// Notes how tall a row is on the screen.
    pub fn note_height(&self, row: usize) -> impl Fn(Pixels) + 'static {
        let sizes = self.sizes.clone();
        move |height| {
            if let Some(size) = sizes.borrow_mut().get_mut(row) {
                size.seen = Some(height);
            }
        }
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
fn empty_list(texts: &Texts, sizes: &Sizes) -> ListState {
    let list = ListState::new(0, ListAlignment::Top, px(OVERDRAW)).measure_all();
    let (texts, sizes) = (texts.clone(), sizes.clone());
    // A long reply is parsed in the background. Until then its height is not final. A box that stands in
    // has its height at once.
    list.set_item_measurement_readiness(move |row, cx| {
        let is_whole = sizes.borrow().get(row).is_some_and(|size| size.drawn == Drawn::Whole);
        let texts = texts.borrow();
        let text = texts.get(row).and_then(Option::as_ref).filter(|_| is_whole);
        text.and_then(|text| text.view.as_ref()).is_none_or(|view| !view.read(cx).is_parsing())
    });
    list.set_follow_mode(FollowMode::Tail);
    list
}
