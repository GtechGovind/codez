//! What the side panel shows: the terminal as one long text, and the files that Codez wrote.

use std::{ops::Range, path::PathBuf, time::Instant};

use crate::{
    app::{Command, CommandResult, SessionState},
    features::session::{
        hints::{Deed, deed, seconds_text},
        words::clock,
    },
    paths::short_path,
};

/// Stands in the output where the backend cut out the middle.
pub const LEFT_OUT: &str = "··· rows left out, click this command in the chat to read them ···";
pub const PROMPT: &str = "❯ ";
/// Characters of the folder in the first line.
const LONGEST_PATH: usize = 44;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Terminal,
    Files,
}

/// All commands of a session with their output, as a terminal shows them.
#[derive(Default)]
pub struct Log {
    pub text: String,
    pub blocks: Vec<Block>,
    session: Option<String>,
}

/// One command in the log.
pub struct Block {
    source: Source,
    /// In the text.
    range: Range<usize>,
    /// The lines of the text, counted from 0.
    pub rows: Range<usize>,
    marks: Vec<(Range<usize>, Mark)>,
}

/// What the block was made from. If it changes, the block is made again.
#[derive(Debug, Clone, PartialEq)]
struct Source {
    call_id: String,
    bytes: usize,
    has_lost_start: bool,
    has_full_output: bool,
    is_running: bool,
}

impl Source {
    fn of(command: &Command) -> Self {
        Self {
            call_id: command.call_id.clone(),
            bytes: command.shown_output().len(),
            has_lost_start: command.has_lost_start,
            has_full_output: command.full_output.is_some(),
            is_running: command.result.is_none(),
        }
    }
}

/// A part of the log with its own colour. Everything else is quiet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Prompt,
    Command,
    Path,
    Good,
    Bad,
}

impl Log {
    pub fn is_of(&self, session: &str) -> bool {
        self.session.as_deref() == Some(session)
    }

    /// Takes over what is new, and tells if something was. Blocks that did not change stay as they are.
    pub fn update(&mut self, session: &SessionState) -> bool {
        let is_other = self.session.as_ref() != Some(&session.info.id);
        if is_other {
            let text = short_path(&session.info.folder, LONGEST_PATH);
            *self = Self { session: Some(session.info.id.clone()), text, blocks: Vec::new() };
        }
        let pairs = self.blocks.iter().zip(session.commands());
        let same = pairs.take_while(|(block, command)| block.source == Source::of(command)).count();
        if !is_other && same == self.blocks.len() && same == session.commands().count() {
            return false;
        }
        self.blocks.truncate(same);
        let end = self.blocks.last().map_or_else(|| self.text.find('\n'), |block| Some(block.range.end));
        self.text.truncate(end.unwrap_or(self.text.len()));
        for command in session.commands().skip(same) {
            self.add(command);
        }
        true
    }

    fn add(&mut self, command: &Command) {
        self.text.push_str(if self.blocks.is_empty() { "\n" } else { "\n\n" });
        let start = self.text.len();
        let first_row = self.blocks.last().map_or(1, |block| block.rows.end + 1);
        let mut marks = vec![(start..start + PROMPT.len(), Mark::Prompt)];
        let (shown, left_out) = shown_command(command);
        self.text.push_str(PROMPT);
        self.text.push_str(&shown);
        marks.push((start + PROMPT.len()..self.text.len(), Mark::Command));
        if let Some(left_out) = left_out {
            self.text.push('\n');
            self.text.push_str(&left_out);
        }
        let output = text_of(command);
        if !output.is_empty() {
            self.text.push('\n');
            let at = self.text.len();
            marks.extend(marks_in(&output).map(|(range, mark)| (at + range.start..at + range.end, mark)));
            self.text.push_str(&output);
        }
        if command.result.is_none() {
            // The cursor stands here.
            self.text.push('\n');
        }
        let lines = self.text[start..].matches('\n').count() + 1;
        self.blocks.push(Block {
            source: Source::of(command),
            range: start..self.text.len(),
            rows: first_row..first_row + lines,
            marks,
        });
    }

    pub fn marks(&self) -> impl Iterator<Item = &(Range<usize>, Mark)> {
        self.blocks.iter().flat_map(|block| &block.marks)
    }
}

/// The command as it was typed. The text of a file that it writes is left out: the Files tab has it.
fn shown_command(command: &Command) -> (String, Option<String>) {
    let text = command.text.trim().replace('\t', "    ");
    let content = deed(command).and_then(|words| words.content);
    let lines = content.and_then(|content| command.text.get(content)).map(|content| content.lines().count());
    match lines {
        Some(lines) if lines > 1 => {
            let first = text.lines().next().unwrap_or_default().to_owned();
            (first, Some(format!("… {}", lines_text(lines))))
        }
        _ => (text, None),
    }
}

/// The output as the panel shows it and copies it.
pub fn text_of(command: &Command) -> String {
    let output = command.shown_output();
    let text = match command.cut() {
        Some(cut) => format!("{}{LEFT_OUT}{}", &output[..cut.start], &output[cut.end..]),
        None => output.to_owned(),
    };
    // A progress bar goes back to the start of its line. Here each step gets its own.
    let text = if text.contains('\r') { text.replace("\r\n", "\n").replace('\r', "\n") } else { text };
    text.trim_end().to_owned()
}

/// `64 lines`, `1,284 lines`.
pub fn lines_text(lines: usize) -> String {
    match lines {
        1 => "1 line".into(),
        lines => format!("{} lines", thousands(lines)),
    }
}

/// `1,284`
fn thousands(number: usize) -> String {
    let digits = number.to_string();
    let parts: Vec<&str> =
        digits.as_bytes().rchunks(3).rev().filter_map(|part| str::from_utf8(part).ok()).collect();
    parts.join(",")
}

/// What stands at the end of a command's line: `0.2s`, `exit 1 · 0.3s`, or `0:14` while it runs.
pub fn result_text(command: &Command) -> String {
    match &command.result {
        None => clock(command.started.map_or(0.0, |started| (Instant::now() - started).as_secs_f64())),
        Some(CommandResult::Exit { code: 0, seconds }) => seconds_text(*seconds),
        Some(CommandResult::Exit { code, seconds }) => format!("exit {code} · {}", seconds_text(*seconds)),
        Some(CommandResult::TimedOut { seconds }) => format!("timed out · {}", seconds_text(*seconds)),
        Some(CommandResult::Stopped) => "stopped".into(),
        Some(CommandResult::Failed) => "did not run".into(),
    }
}

/// Every verdict and every place in a file, such as `src/a.rs:12`.
fn marks_in(text: &str) -> impl Iterator<Item = (Range<usize>, Mark)> {
    let mut start = 0;
    text.split_inclusive('\n').flat_map(move |line| {
        let line_start = start;
        start += line.len();
        let line = line.trim_end_matches('\n');
        let marks = verdict(line).map_or_else(|| place(line), |mark| vec![mark]);
        marks.into_iter().map(move |(word, mark)| (line_start + word.start..line_start + word.end, mark))
    })
}

/// Finds `... ok` and `... FAILED` at the end of a line, and `error` at its start.
pub fn verdict(line: &str) -> Option<(Range<usize>, Mark)> {
    let end = line.len();
    if line.ends_with(" ok") {
        Some((end - "ok".len()..end, Mark::Good))
    } else if line.ends_with(" FAILED") {
        Some((end - "FAILED".len()..end, Mark::Bad))
    } else {
        line.starts_with("error").then_some((0.."error".len(), Mark::Bad))
    }
}

/// The file name and the line number at the start of `src/a.rs:12: text`.
fn place(line: &str) -> Vec<(Range<usize>, Mark)> {
    let Some((file, rest)) = line.split_once(':') else { return Vec::new() };
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let is_file = file.contains('.') && !file.contains(char::is_whitespace);
    if digits == 0 || !is_file {
        return Vec::new();
    }
    let number = file.len() + 1;
    vec![(0..file.len(), Mark::Path), (number..number + digits, Mark::Good)]
}

/// A file that Codez wrote or changed in this session.
#[derive(Debug, Clone, PartialEq)]
pub struct WrittenFile {
    /// As it is in the command.
    pub name: String,
    pub path: PathBuf,
    /// Codez wrote all of it.
    pub is_new: bool,
    /// The place of the last command that changed it.
    pub command: usize,
    /// What that command wrote, for a file that cannot be read.
    pub content: Option<String>,
}

/// The files of a session. The one that changed last is the last.
pub fn written_files(session: &SessionState) -> Vec<WrittenFile> {
    let mut files: Vec<WrittenFile> = Vec::new();
    for (place, command) in session.commands().enumerate() {
        let Some(words) = deed(command).filter(|words| Deed::of(words).is_file()) else { continue };
        let content = words.content.clone().and_then(|content| command.text.get(content));
        for name in &words.what {
            let path = session.info.folder.join(name);
            let known = files.iter().position(|file| file.path == path).map(|known| files.remove(known));
            let is_new = known.map_or(Deed::of(&words) == Deed::Created, |known| known.is_new);
            let content = content.map(str::to_owned);
            files.push(WrittenFile { name: name.clone(), path, is_new, command: place, content });
        }
    }
    files
}
