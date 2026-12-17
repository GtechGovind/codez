//! The matches of the find bar, and which one is marked.

use std::ops::Range;

use crate::features::session::state::Entry;

#[derive(Debug, Clone, PartialEq)]
pub struct Match {
    pub entry: usize,
    /// Where it is in the text as it is shown.
    pub range: Range<usize>,
}

#[derive(Default)]
pub struct Matches {
    all: Vec<Match>,
    current: usize,
}

impl Matches {
    /// `shown_text` gives the text of a message as the user sees it, without Markdown signs.
    pub fn find<T: AsRef<str>>(
        query: &str,
        entries: &[Entry],
        shown_text: impl Fn(usize) -> Option<T>,
    ) -> Vec<Match> {
        let find = |(entry, shown): (usize, &Entry)| {
            let ranges = match shown {
                Entry::User(_) | Entry::Reply(_) => {
                    shown_text(entry).map(|text| ranges_of(query, text.as_ref())).unwrap_or_default()
                }
                Entry::Command(command) => ranges_of(query, &command.text),
                Entry::Ending(_) => Vec::new(),
            };
            ranges.into_iter().map(move |range| Match { entry, range })
        };
        entries.iter().enumerate().flat_map(find).collect()
    }

    /// Starts at the first match from this entry on, so that the chat does not jump far away.
    pub fn start(all: Vec<Match>, entry: usize) -> Self {
        let next = all.iter().position(|found| found.entry >= entry);
        let current = next.unwrap_or(all.len().saturating_sub(1));
        Self { all, current }
    }

    /// The same search again, after new text came. The marked match stays.
    pub fn renew(&mut self, all: Vec<Match>) {
        self.current = self.current.min(all.len().saturating_sub(1));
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
        let entries = [
            Entry::User("Fix the test".into()),
            Entry::Reply("**Test** one, test two".into()),
            Entry::User("thanks".into()),
        ];
        let shown = ["Fix the test", "Test one, test two", "thanks"];
        let all = Matches::find("test", &entries, |entry| Some(shown[entry]));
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
}
