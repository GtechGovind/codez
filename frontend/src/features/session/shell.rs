//! Reads a bash command into its steps, as far as `plain_words` needs it.
//!
//! This is not a full shell. What it does not know gives `None`, and then the command is shown as it is.

use std::ops::Range;

/// One program with its arguments.
#[derive(Debug, Default)]
pub struct Step {
    /// Where it stands in the command.
    pub source: Range<usize>,
    /// Without the quotes around them.
    pub words: Vec<String>,
    pub redirects: Vec<Redirect>,
    pub here_document: Option<HereDocument>,
    /// It reads what the step before prints.
    pub is_piped: bool,
    /// `2>/dev/null`, `&>/dev/null` or `>/dev/null 2>&1`: nobody sees if it failed.
    pub hides_errors: bool,
    /// `>/dev/null`.
    pub output_to_null: bool,
}

/// `> file`. Those to `/dev/null` and `2>&1` are left out, because they change nothing.
#[derive(Debug, PartialEq)]
pub struct Redirect {
    pub kind: RedirectKind,
    pub file: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RedirectKind {
    Write,
    Append,
    Read,
    /// Only the errors go to the file.
    Errors,
}

/// The lines between `<<EOF` and `EOF`.
#[derive(Debug)]
pub struct HereDocument {
    pub lines: Range<usize>,
    /// The program gets the lines as they are written here, with nothing filled in.
    pub is_literal: bool,
}

/// A `<<EOF` whose lines start after this line.
struct Awaited {
    step: usize,
    end: String,
    is_quoted: bool,
    strips_tabs: bool,
}

struct Reader<'a> {
    text: &'a str,
    at: usize,
    steps: Vec<Step>,
    /// The last of `steps` is not finished.
    is_in_step: bool,
    is_piped: bool,
    awaited: Vec<Awaited>,
}

pub fn steps(command: &str) -> Option<Vec<Step>> {
    let mut reader = Reader {
        text: command,
        at: 0,
        steps: Vec::new(),
        is_in_step: false,
        is_piped: false,
        awaited: Vec::new(),
    };
    while reader.next_part()? {}
    let is_complete = reader.awaited.is_empty() && !reader.is_piped;
    is_complete.then_some(reader.steps)
}

impl Reader<'_> {
    fn rest(&self) -> &str {
        &self.text[self.at..]
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    /// Goes past `text` if it comes next.
    fn take(&mut self, text: &str) -> bool {
        let is_next = self.rest().starts_with(text);
        self.at += if is_next { text.len() } else { 0 };
        is_next
    }

    /// Reads one word or sign. False at the end.
    fn next_part(&mut self) -> Option<bool> {
        let Some(next) = self.peek() else { return Some(false) };
        let start = self.at;
        match next {
            ' ' | '\t' | '\r' => self.at += 1,
            '\\' if self.rest().starts_with("\\\n") => self.at += 2,
            '\n' => {
                self.at += 1;
                self.is_in_step = false;
                self.read_here_documents()?;
            }
            ';' if !self.rest().starts_with(";;") => {
                self.at += 1;
                self.is_in_step = false;
            }
            '#' => self.at += self.rest().find('\n').unwrap_or(self.rest().len()),
            '&' if self.take("&>") => {
                self.step(start);
                self.redirect(RedirectKind::Write)?;
                // Both outputs went there.
                let step = self.steps.last_mut()?;
                step.hides_errors |= step.output_to_null;
            }
            '&' if self.take("&&") => self.is_in_step = false,
            // `||` runs something only if the step before failed.
            '|' if !self.rest().starts_with("||") && !self.rest().starts_with("|&") && self.is_in_step => {
                self.at += 1;
                self.is_in_step = false;
                self.is_piped = true;
            }
            '>' => {
                self.step(start);
                self.output_redirect(RedirectKind::Write)?;
            }
            '<' => {
                self.step(start);
                self.input_redirect()?;
            }
            '&' | '|' | ';' | '(' | ')' => return None,
            _ => self.word_or_descriptor()?,
        }
        Some(true)
    }

    /// The step that is being read. Starts one if there is none.
    fn step(&mut self, start: usize) -> &mut Step {
        if !self.is_in_step {
            let is_piped = std::mem::take(&mut self.is_piped);
            self.steps.push(Step { source: start..start, is_piped, ..Step::default() });
            self.is_in_step = true;
        }
        let last = self.steps.len() - 1;
        &mut self.steps[last]
    }

    fn word_or_descriptor(&mut self) -> Option<()> {
        let start = self.at;
        if self.take("1>") || self.take("2>") {
            let is_errors = self.text[start..].starts_with('2');
            self.at -= 1;
            self.step(start);
            return self.output_redirect(if is_errors { RedirectKind::Errors } else { RedirectKind::Write });
        }
        let word = self.word()?.0;
        let end = self.at;
        let step = self.step(start);
        step.words.push(word);
        step.source.end = end;
        Some(())
    }

    fn output_redirect(&mut self, kind: RedirectKind) -> Option<()> {
        if self.take(">&") {
            // `2>&1`: both go to the same place. At the end of a step, this is not worth showing.
            let digits = self.rest().bytes().take_while(u8::is_ascii_digit).count();
            self.at += digits;
            // `>/dev/null 2>&1`: the errors follow the output.
            if kind == RedirectKind::Errors
                && self.is_in_step
                && let Some(step) = self.steps.last_mut()
            {
                step.hides_errors |= step.output_to_null;
            }
            return (digits > 0).then_some(());
        }
        let kind = match (self.take(">>"), kind) {
            (true, RedirectKind::Write) => RedirectKind::Append,
            (true, kind) => kind,
            (false, kind) => {
                self.at += 1;
                kind
            }
        };
        self.redirect(kind)
    }

    fn input_redirect(&mut self) -> Option<()> {
        if self.rest().starts_with("<<<") || self.rest().starts_with("<(") || self.rest().starts_with("<&") {
            return None;
        }
        if !self.take("<<") {
            self.at += 1;
            return self.redirect(RedirectKind::Read);
        }
        let strips_tabs = self.take("-");
        self.skip_spaces();
        let start = self.at;
        let (end, is_quoted) = self.word()?;
        let at = self.at;
        let step = self.step(start);
        step.source.end = at;
        let step = self.steps.len() - 1;
        self.awaited.push(Awaited { step, end, is_quoted, strips_tabs });
        Some(())
    }

    /// Reads the file of a redirect.
    fn redirect(&mut self, kind: RedirectKind) -> Option<()> {
        self.skip_spaces();
        let start = self.at;
        let file = self.word()?.0;
        let end = self.at;
        let step = self.step(start);
        step.source.end = end;
        if file != "/dev/null" {
            step.redirects.push(Redirect { kind, file });
        } else if kind == RedirectKind::Errors {
            step.hides_errors = true;
        } else if kind != RedirectKind::Read {
            step.output_to_null = true;
        }
        Some(())
    }

    fn skip_spaces(&mut self) {
        self.at += self.rest().len() - self.rest().trim_start_matches([' ', '\t']).len();
    }

    /// One word, and whether a part of it is quoted.
    fn word(&mut self) -> Option<(String, bool)> {
        let start = self.at;
        let (mut word, mut is_quoted) = (String::new(), false);
        while let Some(next) = self.peek() {
            match next {
                ' ' | '\t' | '\r' | '\n' | ';' | '&' | '|' | '<' | '>' | '(' | ')' => break,
                '\'' => {
                    let text = self.rest()[1..].split_once('\'')?.0.to_owned();
                    self.at += text.len() + 2;
                    word += &text;
                    is_quoted = true;
                }
                '"' => {
                    self.at += 1;
                    self.double_quoted(&mut word)?;
                    is_quoted = true;
                }
                '\\' => {
                    let escaped = self.rest().chars().nth(1)?;
                    self.at += 1 + escaped.len_utf8();
                    if escaped != '\n' {
                        word.push(escaped);
                    }
                    is_quoted = true;
                }
                // It runs another command, which could do anything.
                '`' => return None,
                '$' if self.rest().starts_with("$(") => return None,
                _ => {
                    self.at += next.len_utf8();
                    word.push(next);
                }
            }
        }
        (self.at > start).then_some((word, is_quoted))
    }

    fn double_quoted(&mut self, word: &mut String) -> Option<()> {
        loop {
            let next = self.peek()?;
            self.at += next.len_utf8();
            match next {
                '"' => return Some(()),
                '`' => return None,
                '$' if self.peek() == Some('(') => return None,
                '\\' => {
                    let escaped = self.peek()?;
                    self.at += escaped.len_utf8();
                    if !matches!(escaped, '"' | '\\' | '$' | '`') {
                        word.push('\\');
                    }
                    word.push(escaped);
                }
                _ => word.push(next),
            }
        }
    }

    fn read_here_documents(&mut self) -> Option<()> {
        for awaited in std::mem::take(&mut self.awaited) {
            let start = self.at;
            let end = loop {
                let rest = self.rest();
                if rest.is_empty() {
                    return None;
                }
                let line_start = self.at;
                let line = rest.lines().next().unwrap_or_default();
                let length = rest.find('\n').map_or(rest.len(), |end| end + 1);
                let line = if awaited.strips_tabs { line.trim_start_matches('\t') } else { line };
                let is_end = line == awaited.end;
                self.at += length;
                if is_end {
                    break line_start;
                }
            };
            let lines = &self.text[start..end];
            if !awaited.is_quoted && (lines.contains("$(") || lines.contains('`')) {
                return None;
            }
            let is_literal = !awaited.strips_tabs && (awaited.is_quoted || !lines.contains(['$', '\\']));
            self.steps[awaited.step].here_document = Some(HereDocument { lines: start..end, is_literal });
        }
        Some(())
    }
}
