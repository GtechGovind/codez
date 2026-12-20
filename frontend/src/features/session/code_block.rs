//! Code blocks in replies: line numbers past 5 lines, folded past 30, Wrap, Copy, and ▶ Run in terminal for
//! shell code, which asks first. A patch shows only its changed parts, see [`diff`](super::diff).
//!
//! [`CodeBlocks`] is a plugin of the reply text. What it reads from a block, its colours too, is kept in the
//! parsed text, so that drawing a block again does not read it again. The text is parsed away from the
//! window, so a long block that is still written does not hold up the window. [`PAINTED`] keeps the colours
//! for a text that is parsed again.

use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    ops::Range,
    path::PathBuf,
    sync::{Arc, LazyLock, Mutex, PoisonError},
    time::Duration,
};

use gpui_kit::{
    AnyElement, App, ClipboardItem, Div, ElementId, Entity, FontWeight, HighlightStyle, Hsla, IntoElement,
    SharedString, Stateful, StyledText, Window,
    base::SelectableText,
    canvas, combine_highlights,
    component::text::{MarkdownNode, MarkdownParseContext, MarkdownPlugin, markdown_ast::Node},
    div,
    prelude::*,
    px,
};

use super::{
    check::drawn_check,
    diff::{self, FilePatch, Kind, Pair, Part},
    find::in_code::{self, CodeMarks},
    links,
};
use crate::{
    app::AppState,
    theme::{
        Theme,
        code::{self, Highlights},
        colors, motion, radius,
        tokens::{self, scaled},
    },
    ui::{self, Button, ButtonStyle, IconName, icon},
};

const NAME: &str = "code-block";
/// A block with more lines has line numbers.
const NUMBERED_PAST: usize = 5;
/// A block with more lines is folded, and shows this many of them.
const FOLDED_PAST: usize = 30;
const SHOWN_FOLDED: usize = 12;
/// A file of a patch with more rows shows this many, until all are asked for.
const DIFF_SHOWN: usize = 200;
/// How many coloured blocks are kept, so that a block that is parsed again is not coloured again.
const KEPT: usize = 128;
/// The height of a line.
const CODE_LINE: f32 = 20.0;
const COPIED_TIME: Duration = Duration::from_millis(1500);
/// By the hash of the language and the code.
type PaintedCache = Mutex<HashMap<u64, Arc<Painted>>>;
static PAINTED: LazyLock<PaintedCache> = LazyLock::new(Mutex::default);

/// Finds the code blocks of a reply and draws them. `folder` is where the files of a patch are.
pub struct CodeBlocks {
    folder: PathBuf,
}

impl CodeBlocks {
    pub fn new(folder: PathBuf) -> Self {
        Self { folder }
    }
}

/// One block, as it is read when the text is parsed. Cheap to clone.
#[derive(Clone)]
struct Block {
    language: SharedString,
    code: SharedString,
    line_count: usize,
    /// The end of the block is there: the reply is not still writing it.
    is_closed: bool,
    /// Of the language and the code, to keep the state of the block and its colours.
    key: u64,
    patch: Option<Arc<Vec<FilePatch>>>,
    /// Empty for a patch, which is drawn in its own way.
    painted: Arc<Painted>,
}

/// The colours of a block in the light and the dark theme, and where its lines end.
#[derive(Default)]
struct Painted {
    marks: [Highlights; 2],
    /// After the last letter of each line.
    line_ends: Vec<usize>,
}

impl Painted {
    fn marks(&self, is_dark: bool) -> &Highlights {
        &self.marks[usize::from(is_dark)]
    }
}

/// What the user changed on a block.
#[derive(Default)]
struct Shown {
    wraps: bool,
    is_whole: bool,
    /// The question before ▶ runs the code.
    is_asking: bool,
    is_copied: bool,
    side_by_side: bool,
    /// The folds of a patch that were opened: the file and the place of the fold.
    opened: Vec<(usize, usize)>,
}

impl MarkdownPlugin for CodeBlocks {
    fn is_block(&self) -> bool {
        true
    }

    fn name(&self) -> &str {
        NAME
    }

    fn parse(&self, node: &Node, cx: &MarkdownParseContext<'_>) -> Option<MarkdownNode> {
        let Node::Code(code) = node else { return None };
        let language = code.lang.clone().unwrap_or_default();
        // A diagram that could not be drawn stays what the diagrams make of it.
        if language.eq_ignore_ascii_case("mermaid") {
            return None;
        }
        let markdown = cx.node_source(node).unwrap_or_default();
        let mut hasher = DefaultHasher::new();
        (&language, &code.value).hash(&mut hasher);
        let patch = diff::is_diff(&language, &code.value).then(|| Arc::new(diff::parse(&code.value)));
        let patch = patch.filter(|files| !files.is_empty());
        let painted = match patch {
            Some(_) => Arc::default(),
            None => painted(hasher.finish(), &language, &code.value),
        };
        let block = Block {
            language: language.into(),
            code: code.value.clone().into(),
            line_count: code.value.lines().count().max(1),
            is_closed: is_closed(markdown),
            key: hasher.finish(),
            patch,
            painted,
        };
        Some(MarkdownNode::new(NAME, block).text(code.value.clone()).markdown(markdown.to_owned()))
    }

    fn render(&self, node: &MarkdownNode, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Some(block) = node.data::<Block>().cloned() else { return div().into_any_element() };
        let start = node.source_range().map_or(0, |range| range.start) as u64;
        let id = block.key ^ start.rotate_left(32);
        let shown = window.use_keyed_state(ElementId::from(("code-state", id)), cx, |_, _| Shown::default());
        match &block.patch {
            Some(files) => diff_view(&block, files, &shown, &self.folder, cx).into_any_element(),
            None => code_view(&block, &shown, cx).into_any_element(),
        }
    }
}

/// Whether the end of the block is there already. The reply may still be on its way.
fn is_closed(markdown: &str) -> bool {
    let last = markdown.trim_end().lines().skip(1).last().unwrap_or_default();
    let fence = last.trim_start_matches([' ', '>', '\t']);
    fence.len() >= 3
        && (fence.chars().all(|letter| letter == '`') || fence.chars().all(|letter| letter == '~'))
}

/// Code that ▶ can run in the terminal.
pub fn is_shell(language: &str) -> bool {
    matches!(language.to_lowercase().as_str(), "bash" | "sh" | "shell" | "zsh" | "console" | "shellsession")
}

/// The code to run: a `$ ` in front of a command, as in a terminal, is left out.
pub fn runnable(code: &str) -> String {
    let lines: Vec<&str> = code.lines().collect();
    let all_prompted = lines.iter().filter(|line| !line.trim().is_empty()).all(|line| line.starts_with("$ "));
    match all_prompted && !lines.is_empty() {
        true => {
            lines.iter().map(|line| line.strip_prefix("$ ").unwrap_or(line)).collect::<Vec<_>>().join("\n")
        }
        false => code.trim_end().to_owned(),
    }
}

/// How many lines are shown, of how many.
pub fn shown_lines(line_count: usize, is_whole: bool) -> usize {
    if line_count > FOLDED_PAST && !is_whole { SHOWN_FOLDED } else { line_count }
}

/// The colours of a block, for both themes. Slow for a long block: it is called while the text is parsed,
/// which is not on the thread of the window. `key` is the hash of the language and the code.
fn painted(key: u64, language: &str, code: &str) -> Arc<Painted> {
    let lock = || PAINTED.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(painted) = lock().get(&key) {
        return painted.clone();
    }
    let mut line_ends: Vec<usize> = code.match_indices('\n').map(|(at, _)| at).collect();
    line_ends.push(code.len());
    let painted = Arc::new(Painted { marks: code::highlights_of_both(language, code), line_ends });
    let mut kept = lock();
    if kept.len() >= KEPT {
        kept.clear();
    }
    kept.insert(key, painted.clone());
    painted
}

/// The marks of `range` of the code, in that range.
fn marks_in(marks: &Highlights, range: Range<usize>) -> Vec<(Range<usize>, HighlightStyle)> {
    let first = marks.partition_point(|(mark, _)| mark.end <= range.start);
    marks[first..]
        .iter()
        .take_while(|(mark, _)| mark.start < range.end)
        .map(|(mark, style)| {
            (mark.start.max(range.start) - range.start..mark.end.min(range.end) - range.start, *style)
        })
        .filter(|(mark, _)| !mark.is_empty())
        .collect()
}

fn code_view(block: &Block, shown: &Entity<Shown>, cx: &mut App) -> Div {
    let state = shown.read(cx);
    let (wraps, is_asking) = (state.wraps, state.is_asking);
    let finds = in_code::marks(&block.code, cx);
    let found_line = line_of_match(block, &finds);
    // A match in the lines that are folded away opens the block while it is the current one.
    let is_whole =
        state.is_whole || found_line.is_some_and(|line| line >= shown_lines(block.line_count, false));
    let colors = colors(cx).clone();
    let count = shown_lines(block.line_count, is_whole);
    let is_dark = cx.global::<Theme>().is_dark;
    let numbered = block.line_count > NUMBERED_PAST;
    let language = if block.language.is_empty() { "code".into() } else { block.language.to_string() };
    let label = match block.line_count > FOLDED_PAST {
        true => format!("{language} · {} lines", block.line_count),
        false => language,
    };
    let can_run = is_shell(&block.language) && block.is_closed;
    let tools = div()
        .flex()
        .items_center()
        .gap(px(2.0))
        .child(tool("wrap", IconName::Wrap, if wraps { "Wrap ✓" } else { "Wrap" }, cx).on_click({
            let shown = shown.clone();
            move |_, _, cx| change(&shown, cx, |shown| shown.wraps = !shown.wraps)
        }))
        .child(copy_tool(block.code.clone(), shown, cx))
        .when(can_run, |tools| {
            tools.child(
                tool("run", IconName::Prompt, "▶ Run in terminal", cx)
                    .debug_selector(|| "code-run".into())
                    .on_click({
                        let shown = shown.clone();
                        move |_, _, cx| change(&shown, cx, |shown| shown.is_asking = true)
                    }),
            )
        });
    let header = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .pl(px(12.0))
        .pr(px(6.0))
        .pt(px(6.0))
        .font_family(tokens::CODE_FONT)
        .text_size(scaled(12.0))
        .text_color(colors.secondary)
        .child(label)
        .child(tools);
    let painted = &block.painted;
    let body = code_body(block, painted.marks(is_dark), &finds, count, numbered, wraps, &colors);
    let more = (block.line_count > FOLDED_PAST).then(|| {
        let text = match is_whole {
            false => format!("⋯ show all {} lines ⋯", block.line_count),
            true => "⋯ show fewer lines ⋯".to_owned(),
        };
        let shown = shown.clone();
        quiet_row(("show-all", block.key), text, &colors)
            .debug_selector(|| "code-show-all".into())
            .on_click(move |_, _, cx| change(&shown, cx, |shown| shown.is_whole = !shown.is_whole))
    });
    frame(&colors)
        .debug_selector(|| "code-block".into())
        .child(header)
        .when(is_asking, |block_view| block_view.child(question(block, shown, &colors)))
        .child(body)
        .children(more)
}

/// The colours of the code in `range`, and over them what the find bar found.
fn with_finds(
    marks: &Highlights,
    finds: &CodeMarks,
    range: Range<usize>,
) -> Vec<(Range<usize>, HighlightStyle)> {
    let marks = marks_in(marks, range.clone());
    match finds.all.is_empty() {
        true => marks,
        false => combine_highlights(marks, marks_in(&finds.all, range)).collect(),
    }
}

/// The line that the current match of the find bar starts in.
fn line_of_match(block: &Block, finds: &CodeMarks) -> Option<usize> {
    let at = finds.current?;
    Some(block.painted.line_ends.partition_point(|end| *end < at))
}

/// Scrolls the chat to the line of the current match, once. It lies over the code and shows nothing.
fn reveal_line(line: usize) -> Div {
    let scroll = canvas(
        |bounds, window, cx| {
            if in_code::take_reveal(cx) {
                window.request_autoscroll(bounds.dilate(in_code::ROOM));
            }
        },
        |_, _, _, _| {},
    );
    let top = scaled(CODE_LINE * line as f32);
    div().absolute().left_0().top(top).w(px(1.0)).h(scaled(CODE_LINE)).child(scroll.size_full())
}

/// The lines of the code. Without wrapping, all lines are one text that can be selected at once.
fn code_body(
    block: &Block,
    marks: &Highlights,
    finds: &CodeMarks,
    count: usize,
    numbered: bool,
    wraps: bool,
    colors: &tokens::Colors,
) -> Stateful<Div> {
    let number = |line: usize| {
        div()
            .flex_none()
            .w(px(30.0))
            .pr(px(10.0))
            .flex()
            .justify_end()
            .text_color(colors.quiet)
            .child(SharedString::from(line.to_string()))
    };
    let body = div()
        .id(("code-body", block.key))
        .px(px(12.0))
        .pt(px(4.0))
        .pb(px(10.0))
        .font_family(tokens::CODE_FONT)
        .text_size(scaled(13.0))
        .line_height(scaled(CODE_LINE))
        .text_color(colors.ink);
    let found_line = line_of_match(block, finds);
    if wraps {
        let rows = (0..count).map(|line| {
            let line_ends = &block.painted.line_ends;
            let start = if line == 0 { 0 } else { line_ends[line - 1] + 1 };
            let range = start..line_ends[line];
            let text = SharedString::from(block.code[range.clone()].to_owned());
            let marks = with_finds(marks, finds, range);
            let text = SelectableText::new(("line", line), text).highlights(marks);
            let is_found = found_line == Some(line);
            div()
                .flex()
                .relative()
                .when(numbered, |row| row.child(number(line + 1)))
                .child(div().flex_1().min_w_0().child(text))
                .when(is_found, |row| row.child(reveal_line(0)))
        });
        return body.flex().flex_col().children(rows);
    }
    let end = block.painted.line_ends.get(count.saturating_sub(1)).copied().unwrap_or(block.code.len());
    // Not copied on each frame when all of it shows.
    let text = match end == block.code.len() {
        true => block.code.clone(),
        false => SharedString::from(block.code[..end].to_owned()),
    };
    let numbers = numbered.then(|| div().flex().flex_col().children((1..=count).map(number)));
    let code = div()
        .id(("code-text", block.key))
        .flex_1()
        .min_w_0()
        .overflow_x_scroll()
        .restrict_scroll_to_axis()
        .whitespace_nowrap()
        .child(SelectableText::new("code", text).highlights(with_finds(marks, finds, 0..end)));
    let lines = div().flex().flex_1().min_w_0().relative().children(numbers).child(code);
    body.flex().child(lines.children(found_line.map(reveal_line)))
}

/// "Run this in the terminal?" under the header, before ▶ runs anything.
fn question(block: &Block, shown: &Entity<Shown>, colors: &tokens::Colors) -> Div {
    let command = runnable(&block.code);
    let cancel = Button::new(("run-cancel", block.key), "Cancel", ButtonStyle::Quiet).small().on_click({
        let shown = shown.clone();
        move |_, _, cx| change(&shown, cx, |shown| shown.is_asking = false)
    });
    let run = Button::new(("run-yes", block.key), "Run", ButtonStyle::Primary).small().on_click({
        let shown = shown.clone();
        move |_, _, cx| {
            change(&shown, cx, |shown| shown.is_asking = false);
            if let Some(app) = AppState::global(cx) {
                let command = command.clone();
                app.update(cx, |app, cx| app.run_in_terminal(command, cx));
            }
        }
    });
    div()
        .debug_selector(|| "run-question".into())
        .flex()
        .items_center()
        .gap(px(8.0))
        .mx(px(8.0))
        .mt(px(6.0))
        .px(px(10.0))
        .py(px(6.0))
        .rounded(radius::ROW)
        .bg(colors.working_fill)
        .text_size(scaled(13.0))
        .text_color(colors.ink)
        .child(div().flex_1().min_w_0().child("Run this in the terminal of the session, in its folder?"))
        .child(cancel)
        .child(run)
}

fn diff_view(
    block: &Block,
    files: &Arc<Vec<FilePatch>>,
    shown: &Entity<Shown>,
    folder: &std::path::Path,
    cx: &mut App,
) -> Div {
    let state = shown.read(cx);
    let (side_by_side, is_whole, opened) = (state.side_by_side, state.is_whole, state.opened.clone());
    let colors = colors(cx).clone();
    let switch = {
        let label = if side_by_side { "Side by side ⇄ Unified" } else { "Unified ⇄ Side by side" };
        let shown = shown.clone();
        tool("diff-mode", IconName::Lines, label, cx)
            .debug_selector(|| "diff-mode".into())
            .on_click(move |_, _, cx| change(&shown, cx, |shown| shown.side_by_side = !shown.side_by_side))
    };
    let tools = div().flex().items_center().gap(px(2.0)).child(switch).child(copy_tool(
        block.code.clone(),
        shown,
        cx,
    ));
    let files = files.iter().enumerate().map(|(index, file)| {
        let opened: Vec<usize> =
            opened.iter().filter(|(file, _)| *file == index).map(|(_, place)| *place).collect();
        let parts = diff::folded(&file.lines, &opened);
        // A long patch draws only its first rows on each frame, until all are asked for.
        let limit = if is_whole { usize::MAX } else { DIFF_SHOWN };
        let (mut rows, count): (Vec<AnyElement>, usize) = match side_by_side {
            false => (
                parts
                    .iter()
                    .take(limit)
                    .enumerate()
                    .map(|(row, part)| unified_row(block, index, row, part, shown, cx))
                    .collect(),
                parts.len(),
            ),
            true => {
                let pairs = diff::side_by_side(&parts);
                let rows = pairs
                    .iter()
                    .take(limit)
                    .enumerate()
                    .map(|(row, pair)| pair_row(block, index, row, pair, shown, cx))
                    .collect();
                (rows, pairs.len())
            }
        };
        if count > DIFF_SHOWN {
            let text = match is_whole {
                false => format!("⋯ show all {count} lines ⋯"),
                true => "⋯ show fewer lines ⋯".to_owned(),
            };
            let shown = shown.clone();
            let more = quiet_row(("diff-show-all", block.key ^ index as u64), text, &colors)
                .debug_selector(|| "diff-show-all".into())
                .on_click(move |_, _, cx| change(&shown, cx, |shown| shown.is_whole = !shown.is_whole));
            rows.push(more.into_any_element());
        }
        let body = div()
            .id(("diff-body", block.key ^ index as u64))
            .flex()
            .flex_col()
            .pb(px(6.0))
            .font_family(tokens::CODE_FONT)
            .text_size(scaled(12.5))
            .line_height(scaled(19.0))
            .overflow_x_scroll()
            .restrict_scroll_to_axis()
            .children(rows);
        div().flex().flex_col().child(file_head(index, file, folder, &colors)).child(body)
    });
    let header = div().flex().items_center().justify_end().pr(px(6.0)).pt(px(6.0)).child(tools);
    frame(&colors).debug_selector(|| "diff-block".into()).child(header).children(files)
}

/// The name of a file of a patch, its counts, and "Open ↗" if it is in the folder.
fn file_head(index: usize, file: &FilePatch, folder: &std::path::Path, colors: &tokens::Colors) -> Div {
    let name = file.path.as_deref().map_or("patch", |path| path.rsplit('/').next().unwrap_or(path));
    let first_line =
        file.lines.iter().find(|line| line.kind != Kind::Same).and_then(|line| line.new.or(line.old));
    let reference = file.path.as_deref().and_then(links::reference);
    let target = reference.and_then(|reference| links::find(&reference, folder)).map(|mut target| {
        target.line = first_line;
        target
    });
    let open = target.map(|target| {
        // Read from the file only when the tooltip shows, not on each frame.
        let tooltip = {
            let target = target.clone();
            move |window: &mut Window, cx: &mut App| ui::tooltip(links::preview(&target))(window, cx)
        };
        div()
            .id(("open-file", index))
            .px(px(6.0))
            .rounded(radius::ROW)
            .text_size(scaled(12.0))
            .text_color(colors.secondary)
            .cursor_pointer()
            .hover({
                let fill = colors.fill;
                move |open| open.bg(fill)
            })
            .tooltip(tooltip)
            .on_click(move |event, _, cx| links::open(&target, event.modifiers(), cx))
            .child("Open ↗")
    });
    div()
        .flex()
        .items_center()
        .gap(px(10.0))
        .px(px(12.0))
        .py(px(4.0))
        .font_family(tokens::CODE_FONT)
        .text_size(scaled(12.5))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.ink)
                .id(("file-name", index))
                .tooltip(ui::tooltip(file.path.clone().unwrap_or_default()))
                .child(SharedString::from(name.to_owned())),
        )
        .child(div().text_color(colors.done_text).child(format!("+{}", file.added)))
        .child(div().text_color(colors.stop_text).child(format!("−{}", file.removed)))
        .children(open)
}

/// The colours of a line of a patch: its text, and the tint of its row.
fn line_colors(kind: Kind, colors: &tokens::Colors) -> (Hsla, Option<Hsla>, &'static str) {
    match kind {
        Kind::Added => (colors.done_text, Some(colors.done.opacity(0.15)), "+ "),
        Kind::Removed => (colors.stop_text, Some(colors.stop.opacity(0.15)), "- "),
        Kind::Same => (colors.ink, None, "  "),
    }
}

/// A line of a patch, with what the find bar found in it.
fn with_marks(text: SharedString, cx: &App) -> StyledText {
    let marks = in_code::marks(&text, cx).all;
    StyledText::new(text).with_highlights(marks)
}

fn unified_row(
    block: &Block,
    file: usize,
    row: usize,
    part: &Part,
    shown: &Entity<Shown>,
    cx: &App,
) -> AnyElement {
    let colors = colors(cx);
    match part {
        Part::Line(line) => {
            let (text, tint, sign) = line_colors(line.kind, colors);
            div()
                .min_w_full()
                .px(px(12.0))
                .whitespace_nowrap()
                .text_color(text)
                .when_some(tint, |row, tint| row.bg(tint))
                .child(with_marks(format!("{sign}{}", line.text).into(), cx))
                .into_any_element()
        }
        Part::Folded { count, place } => {
            fold_row(block, file, row, *count, *place, shown, colors).into_any_element()
        }
    }
}

fn pair_row(
    block: &Block,
    file: usize,
    row: usize,
    pair: &Pair,
    shown: &Entity<Shown>,
    cx: &App,
) -> AnyElement {
    let colors = colors(cx);
    let side = |line: &Option<diff::Line>| {
        let half = div().flex_1().min_w_0().px(px(12.0)).overflow_hidden().whitespace_nowrap();
        match line {
            Some(line) => {
                let (text, tint, _) = line_colors(line.kind, colors);
                half.text_color(text)
                    .when_some(tint, |half, tint| half.bg(tint))
                    .child(with_marks(line.text.clone(), cx))
            }
            None => half.bg(colors.fill),
        }
    };
    match pair {
        Pair::Lines(left, right) => div()
            .flex()
            .w_full()
            .child(side(left))
            .child(div().flex_none().w(px(1.0)).bg(colors.hairline))
            .child(side(right))
            .into_any_element(),
        Pair::Folded { count, place } => {
            fold_row(block, file, row, *count, *place, shown, colors).into_any_element()
        }
    }
}

/// "⋯ 12 unchanged lines ⋯". A click shows them, if the patch has them.
fn fold_row(
    block: &Block,
    file: usize,
    row: usize,
    count: usize,
    place: Option<usize>,
    shown: &Entity<Shown>,
    colors: &tokens::Colors,
) -> Stateful<Div> {
    let text = match count {
        1 => "⋯ 1 unchanged line ⋯".to_owned(),
        count => format!("⋯ {count} unchanged lines ⋯"),
    };
    let row = quiet_row(("fold", block.key ^ ((file as u64) << 40) ^ row as u64), text, colors);
    match place {
        Some(place) => {
            let shown = shown.clone();
            row.debug_selector(|| "diff-fold".into())
                .on_click(move |_, _, cx| change(&shown, cx, |shown| shown.opened.push((file, place))))
        }
        None => row.cursor_default(),
    }
}

fn quiet_row(id: impl Into<ElementId>, text: String, colors: &tokens::Colors) -> Stateful<Div> {
    let fill = colors.fill;
    div()
        .id(id)
        .px(px(12.0))
        .py(px(3.0))
        .font_family(tokens::CODE_FONT)
        .text_size(scaled(12.5))
        .text_color(colors.secondary)
        .cursor_pointer()
        .hover(move |row| row.bg(fill))
        .child(text)
}

fn frame(colors: &tokens::Colors) -> Div {
    div()
        .w_full()
        .flex()
        .flex_col()
        .my(px(4.0))
        .rounded(px(10.0))
        .border_1()
        .border_color(colors.hairline)
        .bg(colors.group)
        .overflow_hidden()
}

/// A small text button in the corner of a block.
fn tool(id: &'static str, name: IconName, label: &'static str, cx: &App) -> Stateful<Div> {
    let colors = colors(cx);
    let (hovered, pressed) = (colors.line, colors.off);
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(5.0))
        .h(px(22.0))
        .px(px(6.0))
        .rounded(radius::ROW)
        .font_family(tokens::FONT)
        .text_size(scaled(12.0))
        .text_color(colors.secondary)
        .cursor_pointer()
        .hover(move |tool| tool.bg(hovered))
        .active(move |tool| tool.bg(pressed))
        .child(icon(name, 13.0, colors.secondary))
        .child(label)
}

fn copy_tool(code: SharedString, shown: &Entity<Shown>, cx: &App) -> Stateful<Div> {
    let is_copied = shown.read(cx).is_copied;
    let colors = colors(cx);
    let button = tool("copy", IconName::Copy, if is_copied { "Copied" } else { "Copy" }, cx);
    let button = match is_copied {
        true => div()
            .id("copied")
            .flex()
            .items_center()
            .gap(px(5.0))
            .h(px(22.0))
            .px(px(6.0))
            .font_family(tokens::FONT)
            .text_size(scaled(12.0))
            .text_color(colors.secondary)
            .child(drawn_check("copied", 13.0, colors.done, motion::standard()))
            .child("Copied"),
        false => button,
    };
    let shown = shown.clone();
    button.on_click(move |_, _, cx| {
        cx.write_to_clipboard(ClipboardItem::new_string(code.to_string()));
        change(&shown, cx, |shown| shown.is_copied = true);
        let shown = shown.downgrade();
        cx.spawn(async move |cx| {
            cx.background_executor().timer(COPIED_TIME).await;
            let _ = shown.update(cx, |shown, cx| {
                shown.is_copied = false;
                cx.notify();
            });
        })
        .detach();
    })
}

fn change(shown: &Entity<Shown>, cx: &mut App, change: impl FnOnce(&mut Shown)) {
    shown.update(cx, |shown, cx| {
        change(shown);
        cx.notify();
    });
}

#[cfg(test)]
mod window_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_blocks_can_run_without_their_prompts() {
        assert!(is_shell("Bash") && is_shell("sh") && is_shell("shell"));
        assert!(!is_shell("rust") && !is_shell(""));
        assert_eq!(runnable("$ cargo build\n$ ./run\n"), "cargo build\n./run");
        assert_eq!(runnable("echo $ a\n"), "echo $ a");
    }

    #[test]
    fn long_blocks_fold_until_opened() {
        assert_eq!(shown_lines(30, false), 30);
        assert_eq!(shown_lines(240, false), SHOWN_FOLDED);
        assert_eq!(shown_lines(240, true), 240);
    }

    #[test]
    fn marks_are_cut_to_a_line() {
        let style = HighlightStyle::default();
        let marks = vec![(0..3, style), (2..8, style), (9..12, style)];
        let cut: Vec<_> = marks_in(&marks, 4..9).into_iter().map(|(range, _)| range).collect();
        assert_eq!(cut, vec![0..4]);
    }

    #[test]
    fn a_block_that_is_still_written_is_not_closed() {
        assert!(is_closed("```sh\nls\n```"));
        assert!(!is_closed("```sh\nls"));
    }
}
