//! What a session says about commands and endings, as text.

use serde_json::Value;

use super::{
    plain_words::useful_line,
    state::{Command, CommandResult, Failure},
};

/// The message that goes on with a task after it was stopped or failed.
pub const CONTINUE: &str = "Continue";

/// A running timer: `0:41`, `1:02:03`.
pub fn clock(seconds: f64) -> String {
    let seconds = seconds as u64;
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    match hours {
        0 => format!("{minutes}:{seconds:02}"),
        _ => format!("{hours}:{minutes:02}:{seconds:02}"),
    }
}

/// How long a task took: `41s`, `2m 14s`, `1h 2m`.
pub fn task_time(seconds: f64) -> String {
    let seconds = seconds.round() as u64;
    match seconds {
        0..60 => format!("{seconds}s"),
        60..3600 => format!("{}m {}s", seconds / 60, seconds % 60),
        _ => format!("{}h {}m", seconds / 3600, seconds / 60 % 60),
    }
}

/// How long a command took: `9.8 s`, `2m 14s`.
pub fn command_time(seconds: f64) -> String {
    if seconds < 60.0 { format!("{seconds:.1} s") } else { task_time(seconds) }
}

/// `90 s`, `2 min`.
fn time_limit(seconds: f64) -> String {
    let seconds = seconds.round() as u64;
    if seconds >= 60 && seconds.is_multiple_of(60) {
        format!("{} min", seconds / 60)
    } else {
        format!("{seconds} s")
    }
}

fn money(dollars: f64) -> String {
    if dollars > 0.0 && dollars < 0.01 { "<$0.01".into() } else { format!("${dollars:.2}") }
}

/// While the AI writes a command: `Writing a command, 2.1k characters`.
pub fn writing_command(characters: usize) -> String {
    let count = match characters {
        0..1_000 => characters.to_string(),
        _ => format!("{:.1}k", characters as f64 / 1e3),
    };
    format!("Writing a command, {count} characters")
}

pub fn commands(count: usize) -> String {
    format!("{count} command{}", if count == 1 { "" } else { "s" })
}

/// The first word of a finished command's row.
pub fn verb(result: &CommandResult) -> &'static str {
    match result {
        CommandResult::Exit { .. } => "Ran",
        CommandResult::TimedOut { .. } | CommandResult::Stopped => "Stopped",
        CommandResult::Failed => "Could not run",
    }
}

/// What follows the command in its row: `after 2 min. The agent was told.`, `9.8 s`.
pub fn time_note(result: &CommandResult) -> Option<String> {
    match result {
        CommandResult::Exit { seconds, .. } => Some(command_time(*seconds)),
        CommandResult::TimedOut { seconds } => {
            Some(format!("after {}. The agent was told.", time_limit(*seconds)))
        }
        CommandResult::Stopped | CommandResult::Failed => None,
    }
}

/// `failed with exit code 1`, or nothing if the command went well.
pub fn exit_note(result: &CommandResult) -> Option<String> {
    match result {
        CommandResult::Exit { code, .. } if *code != 0 => Some(format!("failed with exit code {code}")),
        _ => None,
    }
}

/// `1 failed`, or nothing if all of them went well.
pub fn failed_count(commands: &[&Command]) -> Option<String> {
    let went_well = |command: &&&Command| matches!(command.result, Some(CommandResult::Exit { code: 0, .. }));
    let failed = commands.len() - commands.iter().filter(went_well).count();
    (failed > 0).then(|| format!("{failed} failed"))
}

/// What a finished command did: `Wrote` and `src/llm/retry.rs`, or `Ran` and the command itself.
pub fn deed(command: &Command) -> (&'static str, String) {
    match (&command.plain_words, &command.result) {
        (Some(words), _) => (words.verb, words.what.clone()),
        (None, result) => (result.as_ref().map_or("Running", verb), useful_line(&command.text)),
    }
}

/// What several commands did: `wrote src/llm/retry.rs, read client.rs`.
pub fn deeds(commands: &[&Command]) -> String {
    const MOST: usize = 4;
    let deed = |command: &&Command| {
        let (verb, what) = deed(command);
        format!("{} {what}", verb.to_lowercase())
    };
    let mut deeds: Vec<String> = commands.iter().take(MOST).map(deed).collect();
    if commands.len() > MOST {
        deeds.push(format!("and {} more", commands.len() - MOST));
    }
    deeds.join(", ")
}

/// The command in full, or the content of the file if writing it was all the command did.
pub fn code_of(command: &Command) -> &str {
    let content = command.plain_words.as_ref().and_then(|words| words.content.clone());
    content.and_then(|content| command.text.get(content)).unwrap_or(&command.text).trim_end()
}

/// The start of a long text, and how many lines it has in total.
pub fn first_lines(text: &str, most: usize) -> (&str, usize) {
    let end = text.match_indices('\n').nth(most - 1).map_or(text.len(), |(end, _)| end);
    (&text[..end], text.lines().count())
}

/// The end of a long output, and how many lines it has in total.
pub fn last_lines(output: &str, most: usize) -> (&str, usize) {
    let total = output.lines().count();
    let mut starts = output.match_indices('\n').map(|(end, _)| end + 1);
    let start = total.checked_sub(most + 1).and_then(|skipped| starts.nth(skipped));
    (&output[start.unwrap_or(0)..], total)
}

/// The Done pill, after its first word: `in 2m 14s · 6 commands · $0.34`.
pub fn done_summary(seconds: f64, command_count: usize, cost_usd: Option<f64>) -> String {
    let mut parts = vec![format!("in {}", task_time(seconds))];
    if command_count > 0 {
        parts.push(commands(command_count));
    }
    parts.extend(cost_usd.map(money));
    parts.join(" · ")
}

pub fn stopped_line(seconds: f64, ended_a_command: bool) -> String {
    let command = if ended_a_command { " The running command was ended." } else { "" };
    format!("You stopped it at {}.{command}", clock(seconds))
}

/// `provider` is `None` if we do not know which one it was.
pub fn failure_title(failure: Failure, provider: Option<&str>) -> String {
    let provider = provider.unwrap_or("The AI provider");
    match failure {
        Failure::NoKey => format!("{provider} has no API key"),
        Failure::KeyRejected => format!("{provider} rejected the API key"),
        Failure::NoSuchModel => "This model does not exist".into(),
        Failure::Unreachable => format!("{provider} does not answer"),
        Failure::Other => "Something went wrong".into(),
    }
}

/// `HTTP 401 Unauthorized: {"error": {"message": "bad key"}}` -> `Error 401: bad key.`
pub fn failure_reason(message: &str) -> String {
    const MOST_CHARS: usize = 300;
    let reason = http_reason(message).unwrap_or_else(|| message.lines().next().unwrap_or_default().into());
    let reason: String = reason.trim_end_matches('.').chars().take(MOST_CHARS).collect();
    format!("{reason}.")
}

fn http_reason(message: &str) -> Option<String> {
    let (status, body) = message.strip_prefix("HTTP ")?.split_once(": ")?;
    let code = status.split(' ').next()?;
    let body: Option<Value> = serde_json::from_str(body).ok();
    let text = body.as_ref().and_then(|body| body.pointer("/error/message")?.as_str());
    Some(text.map_or_else(|| format!("Error {code}"), |text| format!("Error {code}: {text}")))
}

/// What the line above an output says about how much of it is shown. `None` if it is all there.
pub fn output_note(command: &Command, shown_lines: usize, total: usize) -> Option<String> {
    let is_long = total > shown_lines;
    if command.cut().is_some() {
        let shown = if is_long { format!("The last {shown_lines} lines. ") } else { String::new() };
        return Some(format!("{shown}Rows in the middle are left out."));
    }
    match (total, &command.result) {
        (0, None) => Some("Nothing printed yet".into()),
        (0, Some(_)) => Some("No output".into()),
        _ if command.has_lost_start => Some(format!("The last {} lines", total.min(shown_lines))),
        _ if is_long => Some(format!("The last {shown_lines} of {total} lines")),
        _ => None,
    }
}
