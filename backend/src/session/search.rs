//! Finds a text in the messages of a session.

use std::ops::Range;

use crate::domain::{Message, ToolCall, without_notes};

/// How many characters a snippet has before the match, and from its start on.
const BEFORE: usize = 30;
const AFTER: usize = 90;

/// The text to look for, in lower case and with single spaces.
pub struct Search(String);

impl Search {
    /// `None` if there is nothing to look for.
    pub fn new(text: &str) -> Option<Self> {
        let text = one_line(text).chars().flat_map(char::to_lowercase).collect::<String>();
        (!text.is_empty()).then_some(Self(text))
    }

    /// The words around the first match in what the user and the AI wrote.
    pub fn in_messages(&self, messages: &[Message]) -> Option<String> {
        messages.iter().find_map(|message| match message {
            Message::User { text, .. } => self.snippet(without_notes(text)),
            Message::Assistant(reply) => {
                let command = |call: &ToolCall| self.snippet(call.input["command"].as_str()?);
                self.snippet(&reply.text).or_else(|| reply.tool_calls.iter().find_map(command))
            }
            Message::Output { .. } => None,
        })
    }

    /// The words around the first match, on one line.
    pub fn snippet(&self, text: &str) -> Option<String> {
        let text = one_line(text);
        let found = self.find(&text)?;
        let start = text[..found.start].char_indices().rev().nth(BEFORE - 1).map_or(0, |(start, _)| start);
        let end =
            text[found.start..].char_indices().nth(AFTER).map_or(text.len(), |(end, _)| found.start + end);
        let end = end.max(found.end);

        // Leave out the words that were cut.
        let mut before = &text[start..found.start];
        if start > 0 && !text[..start].ends_with(' ') {
            before = before.split_once(' ').map_or(before, |(_, words)| words);
        }
        let mut after = &text[found.end..end];
        if end < text.len() && !text[end..].starts_with(' ') {
            after = after.rsplit_once(' ').map_or(after, |(words, _)| words);
        }
        let dots = |is_cut| if is_cut { "…" } else { "" };
        Some(format!("{}{before}{}{after}{}", dots(start > 0), &text[found.clone()], dots(end < text.len())))
    }

    /// Compares letter by letter, because a letter can have another length in lower case.
    fn find(&self, text: &str) -> Option<Range<usize>> {
        let match_at = |start: usize| {
            let mut wanted = self.0.chars().peekable();
            for (index, letter) in text[start..].char_indices() {
                for letter in letter.to_lowercase() {
                    wanted.next_if_eq(&letter)?;
                    if wanted.peek().is_none() {
                        break;
                    }
                }
                if wanted.peek().is_none() {
                    return Some(start..start + index + letter.len_utf8());
                }
            }
            None
        };
        text.char_indices().find_map(|(start, _)| match_at(start))
    }
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snippet(text: &str, search: &str) -> Option<String> {
        Search::new(search).unwrap().snippet(text)
    }

    #[test]
    fn finds_any_case_and_spacing() {
        assert_eq!(snippet("Fix the\n  BÜG now", "the büg").unwrap(), "Fix the BÜG now");
        assert_eq!(snippet("Fix the bug", "bag"), None);
        assert!(Search::new(" \n").is_none());
    }

    #[test]
    fn a_snippet_has_whole_words_around_the_match() {
        let text = format!("{}the needle is here {}", "before ".repeat(20), "after ".repeat(40));
        let snippet = snippet(&text, "NEEDLE").unwrap();
        assert!(snippet.starts_with("…before ") && snippet.ends_with(" after…"), "{snippet}");
        assert!(snippet.contains("the needle is here after"));
    }
}
