//! Diagrams and pictures in replies. A ` ```mermaid ` block is drawn in the colours of the app, and a
//! ` ```svg ` block as its picture. They are drawn on a background thread and kept by their text. While a
//! reply is still written, the last version that could be drawn shows; a mistake shows a card that says
//! why. A paragraph that is only a picture shows it with the same large view as diagrams, and
//! [`super::pictures::InlinePictures`] does the same for a picture in a line of text.

mod block;
mod drawing;
mod export;
mod mistake;
mod svg_text;
mod viewer;
#[cfg(test)]
mod window_tests;
mod zoom;

use std::{
    path::PathBuf,
    sync::{Arc, OnceLock},
};

use gpui_kit::{
    App, ElementId, IntoElement, Window,
    component::text::{MarkdownNode, MarkdownParseContext, MarkdownPlugin, markdown_ast::Node},
    div,
};

use self::drawing::Kind;
pub use self::viewer::{Look, Shown, large_view_if_open, open_button, open_large, state_of};
use super::pictures::ReplyPicture;

/// The name of the nodes of this plugin.
const NAME: &str = "diagram";
/// A wide diagram shrinks to the width of the chat, but only so far that its text can still be read.
/// After that it scrolls.
const SMALLEST_SCALE: f32 = 0.6;

/// Finds the diagrams in a reply, and the pictures that stand alone, and shows them.
pub struct Diagrams {
    /// Where the pictures of the reply are. Without it, pictures are left to the text.
    folder: Option<PathBuf>,
    /// The reply is written to its end, so a block without its closing fence is whole too.
    is_finished: bool,
}

/// What a node of this plugin shows.
enum Block {
    Drawing {
        slot: Option<Arc<drawing::Slot>>,
        is_whole: bool,
        /// A block without its closing fence, all of it, for when the reply ends without one.
        unclosed: Option<Unclosed>,
    },
    Picture(ReplyPicture),
}

/// Taken from the cache only if the reply ends without the fence, see [`Diagrams::finished`].
struct Unclosed {
    kind: Kind,
    source: String,
    slot: OnceLock<Arc<drawing::Slot>>,
}

impl Diagrams {
    pub fn new(_: &App) -> Self {
        Self { folder: None, is_finished: false }
    }

    /// Whether the reply is written to its end. Then a block whose closing fence never came is drawn whole,
    /// and says why if it cannot be. Only the drawing depends on it, so the reply is not parsed again.
    pub fn finished(mut self, is_finished: bool) -> Self {
        self.is_finished = is_finished;
        self
    }

    /// Also shows the pictures that stand alone in a paragraph, from `folder`, with the large view.
    pub fn with_pictures_in(mut self, folder: PathBuf) -> Self {
        self.folder = Some(folder);
        self
    }
}

impl MarkdownPlugin for Diagrams {
    fn is_block(&self) -> bool {
        true
    }

    fn name(&self) -> &str {
        NAME
    }

    fn parse(&self, node: &Node, cx: &MarkdownParseContext<'_>) -> Option<MarkdownNode> {
        match node {
            Node::Code(code) => {
                let kind = kind_of(code.lang.as_deref()?)?;
                let markdown = cx.node_source(node)?;
                let is_whole = is_closed(markdown);
                let source = if is_whole { Some(code.value.as_str()) } else { written_lines(&code.value) };
                let slot = source.map(|source| drawing::slot(kind, source));
                let unclosed =
                    (!is_whole).then(|| Unclosed { kind, source: code.value.clone(), slot: OnceLock::new() });
                let block = Block::Drawing { slot, is_whole, unclosed };
                let label = if kind == Kind::Svg { "Picture" } else { "Diagram" };
                Some(
                    MarkdownNode::new(NAME, block)
                        .text(code.value.clone())
                        .markdown(markdown.to_owned())
                        .accessibility_label(label),
                )
            }
            Node::Paragraph(paragraph) => {
                let folder = self.folder.as_deref()?;
                let [Node::Image(image)] = paragraph.children.as_slice() else { return None };
                let markdown = cx.node_source(node)?;
                let picture = ReplyPicture::at(&image.url, &image.alt, folder);
                Some(
                    MarkdownNode::new(NAME, Block::Picture(picture))
                        .text(image.alt.clone())
                        .markdown(markdown.to_owned())
                        .accessibility_label("Picture"),
                )
            }
            _ => None,
        }
    }

    fn render(&self, node: &MarkdownNode, _: &mut Window, _: &mut App) -> impl IntoElement {
        let Some(block) = node.data::<Block>() else { return div().into_any_element() };
        let id = ElementId::from(("diagram", node.source_range().map_or(0, |range| range.start)));
        match block {
            Block::Drawing { unclosed: Some(unclosed), .. } if self.is_finished => {
                let slot = unclosed.slot.get_or_init(|| drawing::slot(unclosed.kind, &unclosed.source));
                block::DrawingBlock::new(id, Some(slot.clone()), true).into_any_element()
            }
            Block::Drawing { slot, is_whole, .. } => {
                block::DrawingBlock::new(id, slot.clone(), *is_whole).into_any_element()
            }
            Block::Picture(picture) => picture.clone().element(id).into_any_element(),
        }
    }
}

fn kind_of(info: &str) -> Option<Kind> {
    let language = info.split_whitespace().next()?;
    [Kind::Mermaid, Kind::Svg].into_iter().find(|kind| language.eq_ignore_ascii_case(kind.language()))
}

/// Whether the end of the block is there already. The reply may still be on its way.
fn is_closed(markdown: &str) -> bool {
    let last = markdown.trim_end().lines().skip(1).last().unwrap_or_default();
    let fence = last.trim_start_matches([' ', '>', '\t']);
    fence.len() >= 3
        && (fence.chars().all(|letter| letter == '`') || fence.chars().all(|letter| letter == '~'))
}

/// The lines of a block that is still written, without the one that is not finished. Drawn only at the
/// end of a line, so that a long reply does not draw its diagram again with each word.
fn written_lines(source: &str) -> Option<&str> {
    let (lines, _) = source.rsplit_once('\n')?;
    (!lines.trim().is_empty()).then_some(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mermaid_and_svg_blocks_are_drawn() {
        assert_eq!(kind_of("SVG"), Some(Kind::Svg));
        assert_eq!(kind_of("rust"), None);
        assert_eq!(kind_of("svg"), Some(Kind::Svg));
        assert_eq!(kind_of("mermaid title"), Some(Kind::Mermaid));
        assert_eq!(kind_of("svgx"), None);
    }

    #[test]
    fn a_block_that_is_still_written_is_not_closed() {
        assert!(is_closed("```mermaid\nflowchart LR\n```"));
        assert!(is_closed("~~~mermaid\nflowchart LR\n~~~\n"));
        assert!(!is_closed("```mermaid\nflowchart LR\n``"));
        assert!(!is_closed("```mermaid"));
    }

    #[test]
    fn only_finished_lines_are_drawn_while_written() {
        assert_eq!(written_lines("flowchart LR\n  a --> b\n  b -"), Some("flowchart LR\n  a --> b"));
        assert_eq!(written_lines("flowchart LR"), None);
        assert_eq!(written_lines("\n  "), None);
    }
}
