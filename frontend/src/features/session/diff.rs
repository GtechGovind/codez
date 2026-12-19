//! A patch in a reply, read into its files and changed parts. Long runs of unchanged lines are folded, so
//! that a reply shows what changed. Plain data: `code_block` draws it.

use gpui_kit::SharedString;

/// Unchanged lines kept beside a change. A longer run is folded in its middle.
const CONTEXT: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Same,
    Added,
    Removed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub kind: Kind,
    /// Without the `+`, `-` or space in front. Cheap to clone, as the rows are made again on each frame.
    pub text: SharedString,
    /// From 1, in the old and the new file. `None` in a patch without `@@` lines.
    pub old: Option<usize>,
    pub new: Option<usize>,
}

/// What a file of a patch shows, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    Line(Line),
    /// This many unchanged lines are left out here. `place` tells it from the other folds of the file; it is
    /// `None` for lines that the patch does not have, which cannot be opened.
    Folded {
        count: usize,
        place: Option<usize>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FilePatch {
    /// The path of the new file, without `b/`. `None` if the patch does not say.
    pub path: Option<String>,
    pub added: usize,
    pub removed: usize,
    /// Every line, for unfolding.
    pub lines: Vec<Line>,
}

/// Whether a code block is a patch. The AI does not always name the language of one.
pub fn is_diff(language: &str, code: &str) -> bool {
    match language.to_lowercase().as_str() {
        "diff" | "patch" | "udiff" => true,
        "" => code.starts_with("diff --git ") || (code.starts_with("--- ") && code.contains("\n+++ ")),
        _ => false,
    }
}

/// Reads a patch into its files.
pub fn parse(code: &str) -> Vec<FilePatch> {
    let mut files = vec![FilePatch::default()];
    // Before the first `@@` of a file there are its names, also with `+++` and `---`.
    let mut is_inside = !code.lines().any(|line| line.starts_with("@@"));
    let (mut old, mut new) = (None::<usize>, None::<usize>);
    let lines: Vec<&str> = code.lines().collect();
    for (index, line) in lines.iter().copied().enumerate() {
        // `--- a` followed by `+++ b` starts the next file, also without a `diff --git` line.
        let next = lines.get(index + 1).copied().unwrap_or_default();
        if line.starts_with("--- ") && next.starts_with("+++ ") && is_inside {
            is_inside = false;
            if !files.last().is_some_and(|file| file.lines.is_empty()) {
                files.push(FilePatch::default());
            }
        }
        let file = files.last_mut().expect("there is always a file");
        if line.starts_with("diff --git ") {
            if !file.lines.is_empty() || file.path.is_some() {
                files.push(FilePatch::default());
            }
            let file = files.last_mut().expect("just added");
            file.path = line.rsplit(' ').next().map(without_side);
            is_inside = false;
            continue;
        }
        if line.starts_with("@@") {
            (old, new) = places(line);
            is_inside = true;
            continue;
        }
        if !is_inside {
            if let Some(path) = line.strip_prefix("+++ ") {
                if !file.lines.is_empty() {
                    files.push(FilePatch::default());
                }
                let path = path.split('\t').next().unwrap_or(path);
                files.last_mut().expect("there is a file").path =
                    (path != "/dev/null").then(|| without_side(path));
            } else if let Some(path) = line.strip_prefix("--- ")
                && file.path.is_none()
                && path != "/dev/null"
            {
                file.path = Some(without_side(path.split('\t').next().unwrap_or(path)));
            }
            continue;
        }
        let (kind, text) = match line.as_bytes().first() {
            Some(b'+') => (Kind::Added, &line[1..]),
            Some(b'-') => (Kind::Removed, &line[1..]),
            Some(b' ') => (Kind::Same, &line[1..]),
            Some(b'\\') => continue,
            _ => (Kind::Same, line),
        };
        let file = files.last_mut().expect("there is a file");
        let line = Line {
            kind,
            text: text.to_owned().into(),
            old: old.filter(|_| kind != Kind::Added),
            new: new.filter(|_| kind != Kind::Removed),
        };
        match kind {
            Kind::Added => file.added += 1,
            Kind::Removed => file.removed += 1,
            Kind::Same => {}
        }
        // A patch may say any number, even the largest.
        old = old.map(|old| old.saturating_add(usize::from(kind != Kind::Added)));
        new = new.map(|new| new.saturating_add(usize::from(kind != Kind::Removed)));
        file.lines.push(line);
    }
    files.retain(|file| !file.lines.is_empty() || file.path.is_some());
    files
}

/// `a/src/x.rs` is `src/x.rs`.
fn without_side(path: &str) -> String {
    path.strip_prefix("a/").or_else(|| path.strip_prefix("b/")).unwrap_or(path).to_owned()
}

/// The first old and new line of `@@ -12,5 +12,6 @@`.
fn places(line: &str) -> (Option<usize>, Option<usize>) {
    let mut words = line.split_whitespace().skip(1);
    let mut first = |sign: char| {
        let word = words.next()?.strip_prefix(sign)?;
        word.split(',').next()?.parse().ok()
    };
    let old = first('-');
    (old, first('+'))
}

/// The lines of a file with the long runs of unchanged lines folded, except those in `opened`, the places
/// of folds that the user opened. Lines that are not next to each other in the file are folded as well.
pub fn folded(lines: &[Line], opened: &[usize]) -> Vec<Part> {
    let mut parts = Vec::new();
    let mut place = 0;
    let mut last: Option<&Line> = None;
    for hunk in hunks(lines) {
        if let Some(count) = last.zip(hunk.first()).and_then(|(before, after)| gap(before, after)) {
            parts.push(Part::Folded { count, place: None });
        }
        last = hunk.last();
        let mut start = 0;
        while start < hunk.len() {
            if hunk[start].kind != Kind::Same {
                parts.push(Part::Line(hunk[start].clone()));
                start += 1;
                continue;
            }
            let end = (start..hunk.len()).find(|&at| hunk[at].kind != Kind::Same).unwrap_or(hunk.len());
            let keep_before = if start == 0 { 0 } else { CONTEXT };
            let keep_after = if end == hunk.len() { 0 } else { CONTEXT };
            let count = end - start;
            if count > keep_before + keep_after + 1 && !opened.contains(&place) {
                parts.extend(hunk[start..start + keep_before].iter().cloned().map(Part::Line));
                parts.push(Part::Folded { count: count - keep_before - keep_after, place: Some(place) });
                parts.extend(hunk[end - keep_after..end].iter().cloned().map(Part::Line));
            } else {
                parts.extend(hunk[start..end].iter().cloned().map(Part::Line));
            }
            place += 1;
            start = end;
        }
    }
    parts
}

/// The parts of the file that the patch shows, each without gaps.
fn hunks(lines: &[Line]) -> Vec<&[Line]> {
    let mut hunks = Vec::new();
    let mut start = 0;
    for at in 1..=lines.len() {
        if at == lines.len() || gap(&lines[at - 1], &lines[at]).is_some() {
            hunks.push(&lines[start..at]);
            start = at;
        }
    }
    hunks
}

/// How many lines of the old file lie between two lines of the patch, if they are not next to each other.
fn gap(before: &Line, after: &Line) -> Option<usize> {
    let (before, after) = match (before.old, after.old) {
        (Some(before), Some(after)) => (before, after),
        _ => (before.new?, after.new?),
    };
    let count = after.checked_sub(before.checked_add(1)?)?;
    (count > 0).then_some(count)
}

/// One row of the side-by-side view: the old line on the left, the new one on the right.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pair {
    Lines(Option<Line>, Option<Line>),
    Folded { count: usize, place: Option<usize> },
}

/// Puts removed lines beside the added lines that replace them.
pub fn side_by_side(parts: &[Part]) -> Vec<Pair> {
    let mut pairs = Vec::new();
    let (mut removed, mut added) = (Vec::new(), Vec::new());
    let flush = |pairs: &mut Vec<Pair>, removed: &mut Vec<Line>, added: &mut Vec<Line>| {
        let count = removed.len().max(added.len());
        let (mut left, mut right) = (removed.drain(..), added.drain(..));
        pairs.extend((0..count).map(|_| Pair::Lines(left.next(), right.next())));
    };
    for part in parts {
        match part {
            Part::Line(line) if line.kind == Kind::Removed => {
                if !added.is_empty() {
                    flush(&mut pairs, &mut removed, &mut added);
                }
                removed.push(line.clone());
            }
            Part::Line(line) if line.kind == Kind::Added => added.push(line.clone()),
            Part::Line(line) => {
                flush(&mut pairs, &mut removed, &mut added);
                pairs.push(Pair::Lines(Some(line.clone()), Some(line.clone())));
            }
            Part::Folded { count, place } => {
                flush(&mut pairs, &mut removed, &mut added);
                pairs.push(Pair::Folded { count: *count, place: *place });
            }
        }
    }
    flush(&mut pairs, &mut removed, &mut added);
    pairs
}

#[cfg(test)]
mod tests {
    use super::*;

    const PATCH: &str = "diff --git a/src/app.rs b/src/app.rs\nindex 1..2 100644\n--- a/src/app.rs\n+++ b/src/app.rs\n\
@@ -10,9 +10,9 @@ fn send()\n one\n two\n three\n four\n-    Some(_) => self.start(),\n+    Some(_) => return self.start(),\n five\n six\n seven\n@@ -40,2 +40,3 @@\n x\n+y\n z\n";

    #[test]
    fn a_patch_is_found() {
        assert!(is_diff("diff", ""));
        assert!(is_diff("", PATCH));
        assert!(is_diff("", "--- a\n+++ b\n"));
        assert!(!is_diff("", "- one\n- two"));
        assert!(!is_diff("rust", PATCH));
    }

    #[test]
    fn files_lines_and_counts_are_read() {
        let files = parse(PATCH);
        assert_eq!(files.len(), 1);
        let file = &files[0];
        assert_eq!(file.path.as_deref(), Some("src/app.rs"));
        assert_eq!((file.added, file.removed), (2, 1));
        let added = file.lines.iter().find(|line| line.kind == Kind::Added).unwrap();
        assert_eq!(
            (added.old, added.new, added.text.as_ref()),
            (None, Some(14), "    Some(_) => return self.start(),")
        );
        assert_eq!(file.lines.last().unwrap().old, Some(41));
    }

    #[test]
    fn two_files_without_git_lines() {
        let files = parse(
            "--- a/x.rs\n+++ b/x.rs\n@@ -1 +1 @@\n-a\n+b\n--- a/y.rs\n+++ b/y.rs\n@@ -1 +1 @@\n-c\n+d\n",
        );
        let paths: Vec<_> = files.iter().map(|file| file.path.clone().unwrap()).collect();
        assert_eq!(paths, ["x.rs", "y.rs"]);
    }

    #[test]
    fn a_block_of_only_changes_has_no_numbers() {
        let files = parse("-old\n+new\n same");
        assert_eq!(files[0].lines.len(), 3);
        assert_eq!(files[0].lines[0].old, None);
    }

    #[test]
    fn the_largest_line_numbers_do_not_overflow() {
        let files = parse(&format!("@@ -{max} +{max} @@\n a\n b\n-c\n+d\n", max = usize::MAX));
        assert_eq!(files[0].lines.last().unwrap().new, Some(usize::MAX));
        assert!(!folded(&files[0].lines, &[]).is_empty());
    }

    #[test]
    fn unchanged_runs_and_gaps_are_folded() {
        let file = &parse(PATCH)[0];
        let parts = folded(&file.lines, &[]);
        let folds: Vec<_> = parts
            .iter()
            .filter_map(|part| match part {
                Part::Folded { count, .. } => Some(*count),
                _ => None,
            })
            .collect();
        // Two of the four lines before the change, then the lines 18 to 39 between the two parts.
        assert_eq!(folds, [2, 22]);
        let opened = folded(&file.lines, &[0]);
        assert_eq!(opened.iter().filter(|part| matches!(part, Part::Folded { .. })).count(), 1);
    }

    #[test]
    fn removed_and_added_lines_stand_side_by_side() {
        let parts = folded(&parse("@@ -1,3 +1,3 @@\n a\n-b\n-c\n+B\n d\n")[0].lines, &[]);
        let pairs = side_by_side(&parts);
        let text = |line: &Option<Line>| line.as_ref().map(|line| line.text.to_string());
        let rows: Vec<_> = pairs
            .iter()
            .map(|pair| match pair {
                Pair::Lines(left, right) => (text(left), text(right)),
                Pair::Folded { .. } => (None, None),
            })
            .collect();
        let some = |text: &str| Some(text.to_owned());
        assert_eq!(
            rows,
            [(some("a"), some("a")), (some("b"), some("B")), (some("c"), None), (some("d"), some("d"))]
        );
    }
}
