//! Finding in the chat: what the page does with its find bar.

use gpui_kit::{Context, Div, Entity, ListOffset, Window, base::text::RangeHighlight, prelude::*, px};

use super::{
    FindBar, FindEvent,
    state::{Match, Matches},
};
use crate::{
    app::AppEvent,
    features::session::{
        state::Row,
        view::{FADE, Fold, SessionPage},
    },
    theme::{colors, radius},
};

pub struct Find {
    pub bar: Entity<FindBar>,
    matches: Matches,
    /// Texts have changed since the last search.
    pub is_stale: bool,
}

impl SessionPage {
    pub fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.find.is_none() {
            let bar = cx.new(|cx| FindBar::new(window, cx));
            cx.subscribe(&bar, |page, _, event, cx| page.on_find_event(event, cx)).detach();
            self.find = Some(Find { bar, matches: Matches::default(), is_stale: false });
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
        if self.find.take().is_some() {
            self.show_matches(cx);
        }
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

    fn search(&self, cx: &Context<Self>) -> Vec<Match> {
        let (Some(find), Some(chat)) = (&self.find, self.chat()) else { return Vec::new() };
        let Some(session) = self.app.read(cx).session() else { return Vec::new() };
        let query = find.bar.read(cx).query(cx);
        Matches::find(&query, &session.entries, |entry| {
            let text = chat.text(chat.row_of(entry)?)?;
            Some(text.read(cx).rendered_text().as_str().to_owned())
        })
    }

    fn first_entry_on_screen(&self) -> usize {
        let Some(chat) = self.chat() else { return 0 };
        match chat.rows.get(chat.list.logical_scroll_top().item_ix) {
            Some(Row::Entry(entry)) => *entry,
            Some(Row::Commands(range)) => range.start,
            _ => 0,
        }
    }

    /// Marks the matches in the texts, and tells the bar how many there are.
    fn show_matches(&self, cx: &mut Context<Self>) {
        let Some(chat) = self.chat() else { return };
        let matches = self.find.as_ref().map(|find| &find.matches);
        let working = colors(cx).working;
        let all = matches.map(Matches::all).unwrap_or_default();
        let current = matches.and_then(Matches::current);
        for (index, row) in chat.rows.iter().enumerate() {
            let (Row::Entry(entry), Some(text)) = (row, chat.text(index)) else { continue };
            let marks: Vec<_> = all
                .iter()
                .filter(|found| found.entry == *entry)
                .map(|found| {
                    let strength = if current == Some(found) { 0.75 } else { 0.3 };
                    RangeHighlight::new(found.range.clone(), working.opacity(strength))
                })
                .collect();
            text.update(cx, |text, cx| match marks.is_empty() {
                true => text.clear_range_highlights(cx),
                // It fails only if the text has changed, and then a new search follows.
                false => drop(text.set_range_highlights(marks, cx)),
            });
        }
        if let Some(find) = &self.find {
            let query = find.bar.read(cx).query(cx);
            let count = if query.is_empty() { String::new() } else { find.matches.count() };
            find.bar.update(cx, |bar, cx| bar.show_count(count, cx));
        }
    }

    fn go_to_match(&mut self, cx: &mut Context<Self>) {
        let Some(Match { entry, range }) =
            self.find.as_ref().and_then(|find| find.matches.current().cloned())
        else {
            return;
        };
        let Some(chat) = self.chat_mut() else { return };
        let Some(row) = chat.row_of(entry) else { return };
        if let Some(Row::Commands(commands)) = chat.rows.get(row) {
            let fold = Fold::Group(commands.start);
            chat.open.insert(fold);
        }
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
        // In a long text the match may still be outside the screen.
        if let Some(text) = chat.text(row) {
            let _ = text.update(cx, |text, cx| text.reveal_range(range, cx));
        }
    }

    /// Marks a command if it is the current match. Texts mark the words themselves.
    pub fn marked(&self, entry: usize, row: Div, cx: &Context<Self>) -> Div {
        let current = self.find.as_ref().and_then(|find| find.matches.current());
        let is_current = current.is_some_and(|found| found.entry == entry);
        row.when(is_current, |row| row.rounded(radius::ROW).bg(colors(cx).working.opacity(0.3)))
    }
}
