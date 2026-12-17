//! The arrow keys in the composer bring back earlier messages, as in a terminal.

use super::state::SessionState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arrow {
    Up,
    Down,
}

/// What the composer shows after an arrow key: the number of a sent message, counted from the last one,
/// or `Some(None)` for nothing. `None` if the key only moves the cursor, because the user wrote or
/// changed the text.
pub fn recall(
    session: &SessionState,
    shown: Option<usize>,
    text: &str,
    arrow: Arrow,
) -> Option<Option<usize>> {
    let shown = match shown {
        Some(back) if session.sent_message(back) == Some(text) => Some(back),
        _ if text.is_empty() => None,
        _ => return None,
    };
    match arrow {
        Arrow::Up => {
            let older = shown.map_or(0, |back| back + 1);
            let next = session.sent_message(older).map(|_| older).or(shown);
            next.map(Some)
        }
        Arrow::Down => shown.map(|back| back.checked_sub(1)),
    }
}
