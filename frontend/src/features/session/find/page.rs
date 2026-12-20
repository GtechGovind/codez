//! Finding in the chat: what the page does with its find bar.

use std::{collections::HashMap, ops::Range};

use gpui_kit::{
    App, Context, Entity, EntityId, Window, base::text::RangeHighlight, component::text::TextViewState,
    prelude::*,
};

use super::{
    FindBar, FindEvent, in_code,
    state::{Found, Match, Matches},
};
use crate::{
    app::AppEvent,
    features::session::{chat::Chat, state::Row, view::SessionPage},
    theme::colors,
};

pub struct Find {
    pub bar: Entity<FindBar>,
    matches: Matches,
    found: Found,
    /// The texts with marks, and the marks: where, and whether it is the current match.
    marked: HashMap<EntityId, (Entity<TextViewState>, Marks)>,
    /// Texts have changed since the last search.
    pub is_stale: bool,
}

type Marks = Vec<(Range<usize>, bool)>;

impl SessionPage {
    pub fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.find.is_none() {
            let bar = cx.new(|cx| FindBar::new(window, cx));
            cx.subscribe(&bar, |page, _, event, cx| page.on_find_event(event, cx)).detach();
            self.find_bar = Some(bar.clone());
            self.find = Some(Find {
                bar,
                matches: Matches::default(),
                found: Found::default(),
                marked: HashMap::new(),
                is_stale: false,
            });
        }
        if let Some(find) = &self.find {
            find.bar.update(cx, |bar, cx| bar.focus(window, cx));
        }
        cx.notify();
    }

    fn on_find_event(&mut self, event: &FindEvent, cx: &mut Context<Self>) {
        match event {
            FindEvent::Search => {
                let all = self.search(cx);
                let on_screen = self.first_entry_on_screen();
                let Some(find) = &mut self.find else { return };
                // While more letters are typed, the place stays.
                let first = find.matches.current().map_or(on_screen, |found| found.entry);
                find.matches = Matches::start(all, first);
                self.show_matches(cx);
                self.go_to_match(cx);
            }
            FindEvent::Step { is_back } => {
                let Some(find) = &mut self.find else { return };
                find.matches.step(*is_back);
                self.show_matches(cx);
                self.go_to_match(cx);
            }
            FindEvent::Close => {
                self.close_find(cx);
                self.app.update(cx, |_, cx| cx.emit(AppEvent::FocusComposer));
            }
        }
        cx.notify();
    }

    pub fn close_find(&mut self, cx: &mut Context<Self>) {
        let Some(find) = self.find.take() else { return };
        for (text, _) in find.marked.into_values() {
            text.update(cx, |text, cx| text.clear_range_highlights(cx));
        }
        in_code::clear(cx);
    }

    /// Searches again after the chat changed, without moving it.
    pub fn renew_matches(&mut self, cx: &mut Context<Self>) {
        if !self.find.as_ref().is_some_and(|find| find.is_stale) {
            return;
        }
        let all = self.search(cx);
        let Some(find) = &mut self.find else { return };
        find.is_stale = false;
        // Marking a text also counts as a change of it, so this must come to an end.
        if find.matches.all() != all {
            find.matches.renew(all);
            self.show_matches(cx);
        }
    }

    /// Reads only the texts that changed since the last search.
    fn search(&mut self, cx: &mut Context<Self>) -> Vec<Match> {
        // The texts that were not on the screen yet are parsed now.
        let rows = self.chat().map_or(0, |chat| chat.rows.len());
        for row in 0..rows {
            self.make_text(row, cx);
        }
        let chat = self.session.as_ref().and_then(|id| self.chats.get(id));
        let (Some(find), Some(chat)) = (&mut self.find, chat) else { return Vec::new() };
        find.found.set_query(&find.bar.read(cx).query(cx));
        search_in(chat, &mut find.found, cx)
    }

    fn first_entry_on_screen(&self) -> usize {
        let Some(chat) = self.chat() else { return 0 };
        match chat.rows.get(chat.list.logical_scroll_top().item_ix) {
            Some(Row::Entry(entry)) => *entry,
            Some(Row::Commands(range)) => range.start,
            _ => 0,
        }
    }

    /// Marks the matches in the texts, and tells the bar how many there are. Only texts whose marks
    /// change are told, because each of them is drawn again.
    fn show_matches(&mut self, cx: &mut Context<Self>) {
        let chat = self.session.as_ref().and_then(|id| self.chats.get(id));
        let (Some(find), Some(chat)) = (&mut self.find, chat) else { return };
        let wanted = marks_of(chat, &find.matches);
        let working = colors(cx).working;
        let current = find.matches.current().and_then(|found| {
            let text = chat.text(chat.row_of(found.entry)?)?;
            Some((text.read(cx).rendered_text(), found.range.clone()))
        });
        // Before the texts are told, because that draws them again.
        in_code::set(find.bar.read(cx).query(cx), current, cx);
        let gone: Vec<_> = find.marked.keys().filter(|id| !wanted.contains_key(id)).copied().collect();
        for id in gone {
            if let Some((text, _)) = find.marked.remove(&id) {
                text.update(cx, |text, cx| text.clear_range_highlights(cx));
            }
        }
        for (id, (text, marks)) in wanted {
            if find.marked.get(&id).is_some_and(|(_, known)| *known == marks) {
                continue;
            }
            let highlights = marks.iter().map(|(range, is_current)| {
                RangeHighlight::new(range.clone(), working.opacity(in_code::strength(*is_current)))
            });
            // It fails only if the text has changed, and then a new search follows.
            let highlights: Vec<_> = highlights.collect();
            text.update(cx, |text, cx| text.set_range_highlights(highlights, cx).ok());
            find.marked.insert(id, (text, marks));
        }
        let query = find.bar.read(cx).query(cx);
        let count = if query.is_empty() { String::new() } else { find.matches.count() };
        find.bar.update(cx, |bar, cx| bar.show_count(count, cx));
    }

    fn go_to_match(&mut self, cx: &mut Context<Self>) {
        let Some(Match { entry, range }) =
            self.find.as_ref().and_then(|find| find.matches.current().cloned())
        else {
            return;
        };
        let Some(row) = self.reveal_entry(entry) else { return };
        let Some(chat) = self.chat() else { return };
        in_code::reveal(cx);
        // In a long text the match may still be outside the screen.
        if let Some(text) = chat.text(row) {
            let _ = text.update(cx, |text, cx| text.reveal_range(range, cx));
        }
    }
}

/// The matches in the texts of the chat, in the order of the rows.
fn search_in(chat: &Chat, found: &mut Found, cx: &App) -> Vec<Match> {
    let mut all = Vec::new();
    for (index, row) in chat.rows.iter().enumerate() {
        let (Row::Entry(entry), Some(text)) = (row, chat.text(index)) else { continue };
        let rendered = text.read(cx).rendered_text();
        all.extend(found.in_text(*entry, rendered.as_str(), rendered.clone()));
    }
    all
}

/// The marks that each text should have.
fn marks_of(chat: &Chat, matches: &Matches) -> HashMap<EntityId, (Entity<TextViewState>, Marks)> {
    let current = matches.current();
    let mut wanted: HashMap<EntityId, (Entity<TextViewState>, Marks)> = HashMap::new();
    for found in matches.all() {
        let Some(text) = chat.row_of(found.entry).and_then(|row| chat.text(row)) else { continue };
        let mark = (found.range.clone(), current == Some(found));
        wanted.entry(text.entity_id()).or_insert_with(|| (text, Vec::new())).1.push(mark);
    }
    wanted
}
