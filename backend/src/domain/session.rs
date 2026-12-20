use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::{Message, Usage};

/// What a list of sessions shows. Dates are in milliseconds since 1970.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionInfo {
    pub id: String,
    /// The project folder the AI works in.
    pub folder: PathBuf,
    /// The start of the first message, or the name the user gave. Empty until there is one.
    pub title: String,
    /// The model of this session. `None` in a session from before this was kept: an open one then has the
    /// model of its last reply, and without a reply it uses the one in the settings.
    #[serde(default)]
    pub model: Option<String>,
    /// How the last task ended. `None` before the first one, and while one runs.
    #[serde(default)]
    pub last_task: Option<TaskEnd>,
    #[serde(default)]
    pub is_pinned: bool,
    #[serde(default)]
    pub is_archived: bool,
    /// The session whose agent started this one as a subchat. `None` for a session of the user.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    pub created_at: u64,
    pub updated_at: u64,
    pub usage: Usage,
}

/// The title a session gets from its first message: its first line with text, without Markdown signs, and
/// cut at a word if it is long.
pub fn title_of(message: &str) -> String {
    const LONGEST: usize = 60;
    let is_text = |line: &&str| !line.is_empty() && !line.starts_with("```");
    let line = message.lines().map(without_markdown).find(is_text).unwrap_or(message.trim());
    let words: Vec<&str> = line.split_whitespace().collect();
    let title = words.join(" ");
    if title.chars().count() <= LONGEST {
        return title;
    }
    let start: String = title.chars().take(LONGEST - 1).collect();
    // A cut in the middle of a word goes back to the word before it, unless there is none.
    let cut_at_word = title[start.len()..].starts_with(' ');
    let start = match start.rsplit_once(' ') {
        Some((words, _)) if !cut_at_word => words,
        _ => &start,
    };
    format!("{}…", start.trim_end_matches([' ', ',', ';', ':', '.', '-']))
}

/// A line without the signs that start a heading, a list item or a quote.
fn without_markdown(line: &str) -> &str {
    let mut line = line.trim();
    while let Some((sign, rest)) = line.split_once(char::is_whitespace) {
        if !sign.chars().all(|sign| "#>-*+".contains(sign)) {
            break;
        }
        line = rest.trim_start();
    }
    // A heading or a list item without text.
    if line.chars().all(|sign| "#>-*+".contains(sign)) { "" } else { line }
}

/// How a task ended, and what it took.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TaskEnd {
    Done {
        seconds: f64,
        commands: usize,
        tokens: u64,
        /// What the provider said it cost, if it said it.
        #[serde(default)]
        reported_cost_usd: Option<f64>,
        /// It ended with a [`Question`](super::Question) that waits for the user.
        #[serde(default)]
        asks: bool,
    },
    Stopped {
        seconds: f64,
    },
    Failed {
        message: String,
    },
}

/// A session that has the text the user searched for.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SearchHit {
    pub session_id: String,
    /// The words around the match, on one line. Empty if only the title matches.
    pub snippet: String,
}

/// Everything needed to show one session.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionDetails {
    pub info: SessionInfo,
    pub messages: Vec<Message>,
}

#[cfg(test)]
mod tests {
    use super::title_of;

    #[test]
    fn a_title_is_the_first_line_with_text() {
        assert_eq!(title_of("Fix the bug\nin main.rs"), "Fix the bug");
        assert_eq!(title_of("\n\n  ##  Fix   the\tbug \nmore"), "Fix the bug");
        assert_eq!(title_of("> - Fix the bug"), "Fix the bug");
        assert_eq!(title_of("---\n```rust\nfn main() {}\n```"), "fn main() {}");
        assert_eq!(title_of("--help does not work"), "--help does not work");
        assert_eq!(title_of("#123 is back"), "#123 is back");
        assert_eq!(title_of("---"), "---");
        assert_eq!(title_of("  \n "), "");
    }

    #[test]
    fn a_long_title_is_cut_at_a_word() {
        let long = "Please look at the configuration of the server, and tell me why it is so slow today";
        assert_eq!(title_of(long), "Please look at the configuration of the server, and tell me…");
        assert_eq!(title_of(&"ü".repeat(100)), "ü".repeat(59) + "…");
        assert_eq!(title_of(&"a".repeat(60)), "a".repeat(60));
    }
}
