//! Shows a path in little room.

use std::{env, path::Path};

/// `/Users/govind/Work/clients/acme/api` -> `~/…/acme/api`. The home folder is `~`, and the middle gives
/// way first. The last part is always whole, even if the text then has more than `longest` characters.
pub fn short_path(path: &Path, longest: usize) -> String {
    let separator = std::path::MAIN_SEPARATOR;
    let in_home = env::home_dir().and_then(|home| path.strip_prefix(home).ok());
    let text = match in_home {
        Some(rest) if rest.as_os_str().is_empty() => "~".into(),
        Some(rest) => format!("~{separator}{}", rest.display()),
        None => path.display().to_string(),
    };
    if text.chars().count() <= longest {
        return text;
    }
    let parts: Vec<&str> = text.split(separator).collect();
    let Some((start, rest)) = parts.split_first() else { return text };
    let shorten = |skipped: usize| {
        let end = rest[skipped..].join(&separator.to_string());
        format!("{start}{separator}…{separator}{end}")
    };
    // The first one that fits has the most parts.
    let shorter: Vec<String> = (1..rest.len()).map(shorten).collect();
    let fitting = shorter.iter().find(|text| text.chars().count() <= longest);
    fitting.or(shorter.last()).cloned().unwrap_or(text)
}
