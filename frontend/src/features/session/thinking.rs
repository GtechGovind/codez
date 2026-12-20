//! The line that says the AI is thinking: a small star that moves, and a word that now and then
//! scrambles into another one.

use std::time::{Duration, Instant};

use gpui_kit::{
    Animation, AnimationExt, App, Div, FontWeight, HighlightStyle, Hsla, StyledText, Transformation, div,
    percentage, prelude::*, px, size,
};

use super::{state::RunningTask, words};
use crate::{
    theme::{TextStyles, colors, motion},
    ui::{IconName, icon},
};

/// How long a word stays.
const WORD_TIME: Duration = Duration::from_secs(4);
/// How long its letters take to come into place.
const SCRAMBLE_TIME: Duration = Duration::from_millis(600);
/// How long a wrong letter stays.
const LETTER_TIME: Duration = Duration::from_millis(50);
/// About as wide as each other, so that the line does not shake.
const LETTERS: &[u8] = b"aceghknopqsuvxyz";

/// Every task starts with the first one.
const WORDS: &[&str] = &[
    "Thinking",
    "Pondering",
    "Exploring",
    "Connecting dots",
    "Sketching",
    "Untangling",
    "Brewing",
    "Puzzling",
    "Weighing options",
    "Tinkering",
    "Mulling it over",
    "Percolating",
];

/// The countdown to the next try. Once the time is up, the request is on its way, so no "0 s" stays.
fn retry_text(at: Instant, now: Instant) -> String {
    let seconds = at.saturating_duration_since(now).as_secs_f64().ceil();
    match seconds > 0.0 {
        true => format!("· Trying again in {seconds} s"),
        false => "· Trying again…".into(),
    }
}

/// Shows that we wait for the AI, that it writes a command, or when a failed request is sent again.
pub fn thinking_row(task: &RunningTask, now: Instant, cx: &App) -> Div {
    let secondary = colors(cx).secondary;
    let row = div().flex().items_center().gap(px(6.0)).h(px(25.0)).text_body().text_color(secondary);
    if let Some(retry) = &task.retry {
        let reason = words::failure_reason(&retry.reason).trim_end_matches('.').to_owned();
        let reason = div().min_w_0().truncate().child(reason);
        return row.child(reason).child(div().flex_none().child(retry_text(retry.at, now)));
    }
    if let Some(silence) = &task.silence {
        let seconds = now.saturating_duration_since(silence.since).as_secs_f64();
        return row.child(star(cx)).child(words::silent_line(seconds, silence.limit_s));
    }
    // It counts from the start of the task, because the AI also thinks between two commands.
    let text = match task.command_characters {
        0 if cx.reduce_motion() => WORDS[0].to_owned(),
        0 => word_at(now.saturating_duration_since(task.started)),
        characters => words::writing_command(characters),
    };
    let shimmer = Animation::new(motion::SHIMMER).repeat_synced();
    // The text changes all the time, so the animation must not depend on it.
    let word = div()
        .font_weight(FontWeight::MEDIUM)
        .with_animation("thinking", shimmer, move |word, t| word.child(shimmering(&text, t, secondary)));
    let seconds = now.saturating_duration_since(task.waiting_since).as_secs();
    let is_waiting = task.command_characters == 0 && seconds > 0;
    row.child(star(cx)).child(word).when(is_waiting, |row| row.child(format!("· {seconds} s")))
}

/// It turns by one point and breathes. A star with six points looks the same after a sixth of a turn.
fn star(cx: &App) -> impl IntoElement + use<> {
    let turn = Animation::new(motion::SHIMMER).repeat_synced();
    // As wide as the icons of the commands, so that the words stand below each other.
    let place = div().flex().flex_none().items_center().justify_center().w(px(14.0)).mr(px(3.0));
    place.child(icon(IconName::Star, 15.0, colors(cx).ember).with_animation("star", turn, |star, t| {
        let scale = 0.8 + 0.2 * (t * std::f32::consts::TAU).cos();
        star.with_transformation(Transformation::rotate(percentage(t / 6.0)).with_scaling(size(scale, scale)))
    }))
}

/// The word at this time of a task. At first its letters are wrong, and come into place from the left.
fn word_at(time: Duration) -> String {
    let turn = (time.as_millis() / WORD_TIME.as_millis()) as usize;
    let word = WORDS[turn % WORDS.len()];
    let in_word = time.as_millis() % WORD_TIME.as_millis();
    if turn == 0 || in_word >= SCRAMBLE_TIME.as_millis() {
        return word.to_owned();
    }
    let step = (time.as_millis() / LETTER_TIME.as_millis()) as usize;
    let right = word.len() * in_word as usize / SCRAMBLE_TIME.as_millis() as usize;
    let letter = |(place, letter): (usize, char)| match place < right || letter == ' ' {
        true => letter,
        // Any rule that looks like chance will do.
        false => LETTERS[(step * 7 + place * 5 + step * place) % LETTERS.len()].into(),
    };
    word.chars().enumerate().map(letter).collect()
}

/// A lighter band goes across the letters. At the start of the loop it is still outside.
fn shimmering(text: &str, t: f32, color: Hsla) -> StyledText {
    const BAND: f32 = 0.3;
    let middle = t * (1.0 + 2.0 * BAND) - BAND;
    let length = text.len();
    let letters = (0..length).map(move |letter| {
        let distance = ((letter as f32 + 0.5) / length as f32 - middle).abs();
        let strength = (1.0 - distance / BAND).max(0.0);
        let color = Some(color.opacity(1.0 - 0.65 * strength));
        (letter..letter + 1, HighlightStyle { color, ..HighlightStyle::default() })
    });
    StyledText::new(text.to_owned()).with_highlights(letters)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_scrambles_into_the_next_one() {
        let at = |millis| word_at(Duration::from_millis(millis));
        assert_eq!([at(0), at(3_999)], ["Thinking", "Thinking"], "the first one is there at once");
        let middle = at(4_300);
        assert!(middle.starts_with("Pond") && middle != "Pondering" && middle.len() == 9, "{middle}");
        assert_ne!(middle, at(4_350), "the wrong letters change");
        assert_eq!(at(4_600), "Pondering");
        assert!(at(12_000).chars().nth(10) == Some(' '), "a space stays");
        assert_eq!(at(4_000 * WORDS.len() as u64 + 700), "Thinking", "it starts again");
    }

    #[test]
    fn the_countdown_ends_without_zero() {
        let now = Instant::now();
        assert_eq!(retry_text(now + Duration::from_millis(1_200), now), "· Trying again in 2 s");
        assert_eq!(retry_text(now, now + Duration::from_secs(1)), "· Trying again…");
    }
}
