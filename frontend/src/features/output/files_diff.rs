//! The change of a file in the Files tab: a line diff, its + and − counts, and the list that shows it.

use gpui_kit::{
    AnyElement, App, IntoElement, ListAlignment, ListOffset, ListState, Pixels, SharedString,
    component::scroll::ScrollableElement, div, list, prelude::*, px,
};

use super::super::text::{FILE_TEXT, OVERDRAW, chunk_text};
use crate::theme::tokens::Colors;

/// The lines of a run of the same kind in one row of the list, at most.
const CHUNK_LINES: usize = 100;
/// Of a line of text, before the text size setting, as in the text of the side panel.
const LINE_HEIGHT: f32 = 20.0;
/// Above this many pairs of lines to compare, the changed middle counts as removed and added whole.
const MOST_PAIRS: usize = 2_000_000;

/// What happened to a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Same,
    Added,
    Removed,
}

/// How many lines a change added and removed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    pub added: usize,
    pub removed: usize,
}

/// The lines of `old` and `new`, in the order of `new`, with what happened to each. Removed lines come before
/// the added ones that replace them.
pub fn line_diff<'a>(old: &'a str, new: &'a str) -> Vec<(Kind, &'a str)> {
    let (old, new): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
    let start = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let end = old[start..].iter().rev().zip(new[start..].iter().rev()).take_while(|(a, b)| a == b).count();
    let (a, b) = (&old[start..old.len() - end], &new[start..new.len() - end]);
    let mut rows: Vec<_> = old[..start].iter().map(|line| (Kind::Same, *line)).collect();
    match a.len().saturating_mul(b.len()) > MOST_PAIRS {
        true => {
            rows.extend(a.iter().map(|line| (Kind::Removed, *line)));
            rows.extend(b.iter().map(|line| (Kind::Added, *line)));
        }
        false => rows.extend(common(a, b)),
    }
    rows.extend(old[old.len() - end..].iter().map(|line| (Kind::Same, *line)));
    rows
}

/// The diff by the longest common lines of `a` and `b`.
fn common<'a>(a: &[&'a str], b: &[&'a str]) -> Vec<(Kind, &'a str)> {
    let width = b.len() + 1;
    // How many lines the rest of `a` from `i` and of `b` from `j` have in common, at `i * width + j`.
    let mut longest = vec![0u32; (a.len() + 1) * width];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            longest[i * width + j] = match a[i] == b[j] {
                true => longest[(i + 1) * width + j + 1] + 1,
                false => longest[(i + 1) * width + j].max(longest[i * width + j + 1]),
            };
        }
    }
    let (mut i, mut j, mut rows) = (0, 0, Vec::with_capacity(a.len() + b.len()));
    while i < a.len() || j < b.len() {
        if i < a.len() && j < b.len() && a[i] == b[j] {
            rows.push((Kind::Same, a[i]));
            (i, j) = (i + 1, j + 1);
        } else if j == b.len() || (i < a.len() && longest[(i + 1) * width + j] >= longest[i * width + j + 1])
        {
            rows.push((Kind::Removed, a[i]));
            i += 1;
        } else {
            rows.push((Kind::Added, b[j]));
            j += 1;
        }
    }
    rows
}

pub fn counts(rows: &[(Kind, &str)]) -> Counts {
    let count = |kind| rows.iter().filter(|(of, _)| *of == kind).count();
    Counts { added: count(Kind::Added), removed: count(Kind::Removed) }
}

/// Lines of the same kind, shown together.
#[derive(Debug, Clone, PartialEq)]
pub struct DiffChunk {
    pub kind: Kind,
    /// Each line with its sign: `+ `, `− ` or two spaces.
    pub text: SharedString,
    /// The place of its first line among all the rows.
    pub first_row: usize,
}

/// A diff made ready to show. It can be made away from the main thread.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DiffRows {
    pub chunks: Vec<DiffChunk>,
    /// The row of each line of the new text.
    pub new_rows: Vec<usize>,
    pub first_change: Option<usize>,
    pub counts: Counts,
}

impl DiffRows {
    pub fn of(rows: &[(Kind, &str)]) -> Self {
        let mut chunks: Vec<DiffChunk> = Vec::new();
        let mut lines_in_last = 0;
        for (row, (kind, line)) in rows.iter().enumerate() {
            let sign = match kind {
                Kind::Same => "  ",
                Kind::Added => "+ ",
                Kind::Removed => "− ",
            };
            match chunks.last_mut() {
                Some(last) if last.kind == *kind && lines_in_last < CHUNK_LINES => {
                    last.text = format!("{}\n{sign}{line}", last.text).into();
                    lines_in_last += 1;
                }
                _ => {
                    chunks.push(DiffChunk {
                        kind: *kind,
                        text: format!("{sign}{line}").into(),
                        first_row: row,
                    });
                    lines_in_last = 1;
                }
            }
        }
        let new_rows = rows.iter().enumerate().filter(|(_, (kind, _))| *kind != Kind::Removed);
        Self {
            chunks,
            new_rows: new_rows.map(|(row, _)| row).collect(),
            first_change: rows.iter().position(|(kind, _)| *kind != Kind::Same),
            counts: counts(rows),
        }
    }

    /// The chunk of a row, and how many lines into it the row is.
    pub fn place_of(&self, row: usize) -> (usize, usize) {
        let chunk = self.chunks.partition_point(|chunk| chunk.first_row <= row).saturating_sub(1);
        (chunk, row - self.chunks.get(chunk).map_or(row, |chunk| chunk.first_row))
    }
}

/// A diff in the side panel, as a list that draws only the rows on screen.
pub struct DiffText {
    pub rows: DiffRows,
    list: ListState,
}

impl DiffText {
    pub fn new(rows: DiffRows) -> Self {
        let list = ListState::new(rows.chunks.len(), ListAlignment::Top, px(OVERDRAW)).measure_all();
        Self { rows, list }
    }

    /// Scrolls to a line of the new text, from 1, or without one to the first change, with two lines above
    /// it. `rem` is the size of a rem in the window.
    pub fn scroll_to(&mut self, line: Option<usize>, rem: Pixels) {
        let rows = &self.rows.new_rows;
        let row = match line {
            Some(line) => rows.get(line.saturating_sub(1).min(rows.len().saturating_sub(1))).copied(),
            None => self.rows.first_change,
        };
        let Some(row) = row else { return };
        let (item_ix, inside) = self.rows.place_of(row.saturating_sub(2));
        let line_height = rem * (LINE_HEIGHT / 16.0);
        self.list.scroll_to(ListOffset { item_ix, offset_in_item: line_height * inside as f32 });
    }

    pub fn element(&self, colors: &Colors) -> impl IntoElement + use<> {
        let chunks = self.rows.chunks.clone();
        let colors = colors.clone();
        let row = move |place: usize, _: &mut gpui_kit::Window, _: &mut App| -> AnyElement {
            let DiffChunk { kind, text, .. } = chunks[place].clone();
            let (fill, color) = match kind {
                Kind::Same => (None, colors.secondary),
                Kind::Added => (Some(colors.done_fill), colors.done_text),
                Kind::Removed => (Some(colors.stop_fill), colors.stop_text),
            };
            div()
                .w_full()
                .px(px(8.0))
                .when_some(fill, |row, fill| row.bg(fill))
                .text_color(color)
                .child(chunk_text(("diff", place), text, Vec::new(), true, FILE_TEXT))
                .into_any_element()
        };
        div().size_full().child(list(self.list.clone(), row).size_full()).vertical_scrollbar(&self.list)
    }
}

#[cfg(test)]
mod tests {
    use super::{Counts, DiffRows, Kind, counts, line_diff};

    #[test]
    fn an_edit_counts_its_added_and_removed_lines() {
        let old = "fn a() {}\nconst W: f32 = 255.0;\nfn b() {}\n";
        let new = "fn a() {}\npub const MIN: f32 = 200.0;\npub const MAX: f32 = 400.0;\nfn b() {}\n";
        let rows = line_diff(old, new);
        assert_eq!(counts(&rows), Counts { added: 2, removed: 1 });
        let kinds: Vec<_> = rows.iter().map(|(kind, _)| *kind).collect();
        assert_eq!(kinds, [Kind::Same, Kind::Removed, Kind::Added, Kind::Added, Kind::Same]);
    }

    #[test]
    fn a_new_file_is_all_added() {
        assert_eq!(counts(&line_diff("", "a\nb\nc")), Counts { added: 3, removed: 0 });
        assert_eq!(counts(&line_diff("a\nb\n", "a\nb")), Counts::default());
    }

    #[test]
    fn moved_and_scattered_lines_count_once() {
        let rows = line_diff("a\nb\nc\nd\ne", "b\nc\nX\nd\na");
        assert_eq!(counts(&rows), Counts { added: 2, removed: 2 });
    }

    #[test]
    fn line_ends_and_empty_texts_change_nothing() {
        assert_eq!(counts(&line_diff("a\r\nb\r\n", "a\nb")), Counts::default());
        assert!(line_diff("", "").is_empty());
        assert_eq!(DiffRows::of(&[]).place_of(0), (0, 0));
    }

    #[test]
    fn a_huge_change_is_all_removed_and_added() {
        let (old, new) = ("a\n".repeat(2_000), "b\n".repeat(2_000));
        assert_eq!(counts(&line_diff(&old, &new)), Counts { added: 2_000, removed: 2_000 });
    }

    #[test]
    fn rows_know_their_chunk_and_the_lines_of_the_new_text() {
        let rows = DiffRows::of(&line_diff("a\nb\nc", "a\nB\nc"));
        let texts: Vec<_> = rows.chunks.iter().map(|chunk| chunk.text.to_string()).collect();
        assert_eq!(texts, ["  a", "− b", "+ B", "  c"]);
        assert_eq!((rows.new_rows.clone(), rows.first_change), (vec![0, 2, 3], Some(1)));
        assert_eq!(rows.place_of(3), (3, 0));
    }
}
