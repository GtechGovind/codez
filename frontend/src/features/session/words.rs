//! What a session says about commands and endings, as text.

use serde_json::Value;

use super::state::{Command, CommandResult, Failure};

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

/// How long a command took: `<0.1s`, `9.8s`, `2m 14s`. The chat and the side panel both write it so.
pub fn command_time(seconds: f64) -> String {
    match seconds {
        _ if seconds < 0.05 => "<0.1s".into(),
        _ if seconds < 60.0 => format!("{seconds:.1}s"),
        _ => task_time(seconds),
    }
}

/// `90 s`, `2 min`.
pub fn time_limit(seconds: f64) -> String {
    let seconds = seconds.round() as u64;
    if seconds >= 60 && seconds.is_multiple_of(60) {
        format!("{} min", seconds / 60)
    } else {
        format!("{seconds} s")
    }
}

fn money(dollars: f64) -> String {
    crate::features::usage::state::dollars(dollars)
}

/// While the AI writes a command: `Writing a command, 2.1k characters`.
pub fn writing_command(characters: usize) -> String {
    let count = match characters {
        0..1_000 => characters.to_string(),
        _ => format!("{:.1}k", characters as f64 / 1e3),
    };
    format!("Writing a command, {count} characters")
}

/// `1 command`, `2 files`.
pub fn plural(count: usize, thing: &str) -> String {
    format!("{count} {thing}{}", if count == 1 { "" } else { "s" })
}

/// How long a finished command took: `9.8 s`. Nothing if it was stopped.
pub fn time_note(result: &CommandResult) -> Option<String> {
    match result {
        CommandResult::Exit { seconds, .. } => Some(command_time(*seconds)),
        _ => None,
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

/// The Done pill, after its first word: `in 2m 14s · 6 commands · $0.34`.
pub fn done_summary(seconds: f64, command_count: usize, cost_usd: Option<f64>) -> String {
    let mut parts = vec![format!("in {}", task_time(seconds))];
    if command_count > 0 {
        parts.push(plural(command_count, "command"));
    }
    parts.extend(cost_usd.map(money));
    parts.join(" · ")
}

/// `No answer from the model yet · 0:45 · Asking again at 2:00`.
pub fn silent_line(seconds: f64, limit_s: u64) -> String {
    format!("No answer from the model yet · {} · Asking again at {}", clock(seconds), clock(limit_s as f64))
}

/// Not "you stopped it": a task can also be stopped from outside, for example when the app quits.
pub fn stopped_line(seconds: f64, ended_a_command: bool) -> String {
    let command = if ended_a_command { " The running command was ended." } else { "" };
    format!("Stopped after {}.{command}", clock(seconds))
}

/// `provider` is `None` if we do not know which one it was.
pub fn failure_title(failure: Failure, provider: Option<&str>) -> String {
    let provider = provider.unwrap_or("The AI provider");
    match failure {
        Failure::NoKey => format!("{provider} has no API key"),
        Failure::KeyRejected => format!("{provider} rejected the API key"),
        Failure::NoCredit => format!("{provider} has too little credit"),
        Failure::DayLimit => format!("{provider} allows no more free requests today"),
        Failure::Busy => "This model is busy right now".into(),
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
    format!("{}.", capitalized(&reason))
}

/// An error as a short sentence for a toast: its first line, starting with a capital, and long paths only by
/// their last part.
pub fn error_sentence(error: &str) -> String {
    let line = error.lines().next().unwrap_or_default().trim().trim_end_matches('.');
    let words: Vec<String> = line
        .split(' ')
        .map(|word| {
            let is_path = word.matches(['/', '\\']).count() >= 2;
            match is_path {
                true => {
                    let end = word.trim_end_matches([',', ':', ')', '"', '\'']);
                    let name = end.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or(end);
                    format!("{name}{}", &word[end.len()..])
                }
                false => word.to_owned(),
            }
        })
        .collect();
    format!("{}.", capitalized(&words.join(" ")))
}

pub fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

fn http_reason(message: &str) -> Option<String> {
    let (status, body) = message.strip_prefix("HTTP ")?.split_once(": ")?;
    let code = status.split(' ').next()?;
    // Providers say why in different places: OpenAI style, Ollama style, or as plain text.
    let text = match serde_json::from_str::<Value>(body) {
        Ok(json) => ["/error/message", "/error", "/message", "/detail"]
            .iter()
            .find_map(|place| json.pointer(place)?.as_str().map(str::to_owned)),
        Err(_) => Some(body.trim().to_owned()).filter(|text| !text.is_empty() && !text.starts_with('<')),
    };
    Some(text.map_or_else(|| format!("Error {code}"), |text| format!("Error {code}: {text}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_read_as_sentences() {
        let error = "could not open /Users/me/.codez/sessions/abc/info.json: denied";
        assert_eq!(error_sentence(error), "Could not open info.json: denied.");
        assert_eq!(error_sentence("the folder is gone.\nCaused by: x"), "The folder is gone.");
        assert_eq!(failure_reason("the provider refused"), "The provider refused.");
        let ollama = r#"HTTP 400 Bad Request: {"error":"model 'qwen3' does not support tools"}"#;
        assert_eq!(failure_reason(ollama), "Error 400: model 'qwen3' does not support tools.");
        assert_eq!(failure_reason("HTTP 502 Bad Gateway: <html>"), "Error 502.");
    }
}
