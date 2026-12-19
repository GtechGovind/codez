//! The matches of the find bar, and which one is marked.

use std::{any::Any, collections::HashMap, ops::Range};

#[derive(Debug, Clone, PartialEq)]
pub struct Match {
    pub entry: usize,
    /// Where it is in the text as it is shown.
    pub range: Range<usize>,
}

/// Where the query is in each text, kept while the query and the text stay the same. So searching again
/// after a change reads only the texts that changed.
#[derive(Default)]
pub struct Found {
    query: String,
    /// By entry: a key of the text as it was searched, what keeps that text in memory, and where the query
    /// is in it.
    texts: HashMap<usize, Searched>,
}

/// A text as it was searched: its key, what keeps it in memory, and where the query is in it.
type Searched = (TextKey, Box<dyn Any>, Vec<Range<usize>>);

/// Tells a text from another without comparing them: where it is in memory, and its length. The text is
/// kept while its key is, so that no other text can take its place in memory and seem the same.
pub type TextKey = (usize, usize);

impl Found {
    pub fn key_of(text: &str) -> TextKey {
        (text.as_ptr() as usize, text.len())
    }

    /// Forgets everything if the query is another one.
    pub fn set_query(&mut self, query: &str) {
        if self.query != query {
            self.query = query.to_owned();
            self.texts.clear();
        }
    }

    /// The matches in the text of this entry. `text` is read only if it changed. `owner` holds `text`, such
    /// as a cheap copy of what the view renders, and is kept for that.
    pub fn in_text(&mut self, entry: usize, text: &str, owner: impl Any) -> Vec<Match> {
        let key = Self::key_of(text);
        let known = self.texts.get(&entry).filter(|(known, _, _)| *known == key);
        let ranges = match known {
            Some((_, _, ranges)) => ranges.clone(),
            None => {
                let ranges = ranges_of(&self.query, text);
                self.texts.insert(entry, (key, Box::new(owner), ranges.clone()));
                ranges
            }
        };
        ranges.into_iter().map(|range| Match { entry, range }).collect()
    }
}

#[derive(Default)]
pub struct Matches {
    all: Vec<Match>,
    current: usize,
}

impl Matches {
    /// Starts at the first match from this entry on, so that the chat does not jump far away.
    pub fn start(all: Vec<Match>, entry: usize) -> Self {
        let next = all.iter().position(|found| found.entry >= entry);
        let current = next.unwrap_or(all.len().saturating_sub(1));
        Self { all, current }
    }

    /// The same search again, after new text came. The marked match stays, found by where it is, not by
    /// its number: matches before it may have come or gone. If it is gone, the next one is marked.
    pub fn renew(&mut self, all: Vec<Match>) {
        let place = |found: &Match| (found.entry, found.range.start);
        let marked = self.current().map(place);
        let next = marked.and_then(|marked| all.iter().position(|found| place(found) >= marked));
        self.current = next.unwrap_or(all.len().saturating_sub(1));
        self.all = all;
    }

    /// Goes to the next match, or to the one before. After the last comes the first.
    pub fn step(&mut self, is_back: bool) {
        let count = self.all.len().max(1);
        self.current = (self.current + if is_back { count - 1 } else { 1 }) % count;
    }

    pub fn all(&self) -> &[Match] {
        &self.all
    }

    pub fn current(&self) -> Option<&Match> {
        self.all.get(self.current)
    }

    /// `3 of 12`.
    pub fn count(&self) -> String {
        match self.all.len() {
            0 => "No results".into(),
            count => format!("{} of {count}", self.current + 1),
        }
    }
}

/// Where the query is in the text, whether the letters are large or small.
pub fn ranges_of(query: &str, text: &str) -> Vec<Range<usize>> {
    let query: Vec<char> = query.chars().flat_map(char::to_lowercase).collect();
    let Some(&first) = query.first() else { return Vec::new() };
    let mut ranges = Vec::new();
    let mut end = 0;
    for (start, letter) in text.char_indices() {
        // Matches do not overlap.
        if start >= end
            && letter.to_lowercase().next() == Some(first)
            && let Some(length) = length_of_match(&query, &text[start..])
        {
            end = start + length;
            ranges.push(start..end);
        }
    }
    ranges
}

/// How many bytes at the start of the text are the query.
fn length_of_match(query: &[char], text: &str) -> Option<usize> {
    let mut rest = query;
    for (start, letter) in text.char_indices() {
        if rest.is_empty() {
            return Some(start);
        }
        for small in letter.to_lowercase() {
            rest = rest.strip_prefix(&[small])?;
        }
    }
    rest.is_empty().then_some(text.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_and_small_letters_are_the_same() {
        assert_eq!(ranges_of("retry", "Retry the RETRY"), [0..5, 10..15]);
        assert_eq!(ranges_of("ÄB", "x äb äB"), [2..5, 6..9]);
        assert_eq!(ranges_of("aa", "aaaa"), [0..2, 2..4]);
        assert!(ranges_of("", "a").is_empty());
        assert!(ranges_of("abc", "ab").is_empty());
    }

    #[test]
    fn the_search_goes_around() {
        let shown = ["Fix the test", "Test one, test two", "thanks"];
        let mut found = Found::default();
        found.set_query("test");
        let all: Vec<_> =
            shown.iter().enumerate().flat_map(|(entry, text)| found.in_text(entry, text, ())).collect();
        assert_eq!(all.len(), 3);

        let mut matches = Matches::start(all.clone(), 1);
        assert_eq!(matches.count(), "2 of 3");
        assert_eq!(matches.current(), Some(&Match { entry: 1, range: 0..4 }));
        matches.step(false);
        matches.step(false);
        assert_eq!(matches.count(), "1 of 3");
        matches.step(true);
        assert_eq!(matches.count(), "3 of 3");

        assert_eq!(Matches::start(all, 2).count(), "3 of 3", "nothing further down: the last one");
        let mut none = Matches::default();
        none.step(true);
        assert_eq!(none.count(), "No results");
    }

    #[test]
    fn a_text_is_searched_again_only_if_it_changed() {
        let mut found = Found::default();
        found.set_query("a");
        let text = String::from("a b a");
        assert_eq!(found.in_text(0, &text, ()).len(), 2);
        let key = found.texts[&0].0;
        assert_eq!(found.in_text(0, &text, ()).len(), 2);
        assert_eq!(found.texts[&0].0, key);
        assert_eq!(found.in_text(0, "a b a a", ()).len(), 3, "it grew");
        found.set_query("b");
        assert_eq!(found.in_text(0, "a b a a", ()).len(), 1, "another query");
    }

    #[test]
    fn a_text_of_the_same_length_in_the_same_place_is_still_searched_while_the_old_one_is_kept() {
        let mut found = Found::default();
        found.set_query("a");
        let old = std::rc::Rc::<str>::from("a a");
        assert_eq!(found.in_text(0, &old, old.clone()).len(), 2);
        // The old text is kept, so a new one of the same length cannot take its place in memory.
        drop(old);
        let new = std::rc::Rc::<str>::from("b b");
        assert_eq!(found.in_text(0, &new, new.clone()).len(), 0);
    }

    #[test]
    fn the_marked_match_stays_when_others_come() {
        let found = |entry, start| Match { entry, range: start..start + 4 };
        let mut matches = Matches::start(vec![found(1, 0), found(2, 5)], 2);
        matches.renew(vec![found(0, 0), found(1, 0), found(2, 5), found(3, 0)]);
        assert_eq!(matches.current(), Some(&found(2, 5)));
        matches.renew(vec![found(0, 0), found(3, 0)]);
        assert_eq!(matches.current(), Some(&found(3, 0)), "gone: the next one");
        matches.renew(vec![found(0, 0)]);
        assert_eq!(matches.current(), Some(&found(0, 0)), "nothing after it: the last one");
    }
}
