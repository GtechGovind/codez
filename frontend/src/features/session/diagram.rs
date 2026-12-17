//! Mermaid diagrams in replies. A ` ```mermaid ` block is drawn as a picture in the colours of the app.
//! It stays a block of code while it is still being written, and if it has a mistake.

use std::sync::Arc;

use gpui_kit::{
    App, ElementId, Image, ImageFormat, IntoElement, SharedString, SvgRenderer, SvgTextFont, Window,
    component::text::{MarkdownNode, MarkdownParseContext, MarkdownPlugin, markdown_ast::Node},
    div, img,
    prelude::*,
    px,
};
use merman::{MermaidConfig, Renderer, svg::SvgPipeline};

use super::message::CodeActions;
use crate::theme::{
    Colors, Theme, colors, mermaid, radius,
    tokens::{FONT, scaled},
};

const LANGUAGE: &str = "mermaid";
/// A wide diagram shrinks to the width of the chat, but only so far that its text can still be read.
/// After that it scrolls.
const SMALLEST_SCALE: f32 = 0.6;

/// Finds the diagrams in a reply and shows them.
pub struct Diagrams {
    renderer: SvgRenderer,
}

/// One diagram, drawn for both themes, so that a change of the theme needs no new drawing.
struct Diagram {
    source: SharedString,
    light: Arc<Image>,
    dark: Arc<Image>,
    width: f32,
    height: f32,
}

impl Diagrams {
    pub fn new(cx: &App) -> Self {
        Self { renderer: cx.svg_renderer() }
    }

    /// A quick check of the Markdown of a reply.
    pub fn are_in(markdown: &str) -> bool {
        markdown.lines().any(|line| {
            let fence = line.trim_start_matches([' ', '>', '\t']);
            let info = fence.trim_start_matches(['`', '~']);
            fence.len() - info.len() >= 3 && is_mermaid(info)
        })
    }

    /// `None` if the source has a mistake.
    fn draw(&self, source: &str) -> Option<Diagram> {
        let light = self.svg(source, &Colors::light(), false)?;
        let dark = self.svg(source, &Colors::dark(), true)?;
        let (width, height) = size_of(&light)?;
        let image = |svg: String| Arc::new(Image::from_bytes(ImageFormat::Svg, svg.into_bytes()));
        let source = source.to_owned().into();
        Some(Diagram { source, light: image(light), dark: image(dark), width, height })
    }

    fn svg(&self, source: &str, colors: &Colors, is_dark: bool) -> Option<String> {
        let renderer = self.renderer.clone();
        let drawer = Renderer::builder()
            .with_site_config(MermaidConfig::from_value(mermaid::config(colors, is_dark)))
            .with_svg_pipeline(SvgPipeline::resvg_safe())
            // Measured by what draws it, so that the text fits into its boxes.
            .with_line_width_measurer(move |text, style| {
                let font = SvgTextFont {
                    family: style.font_family.as_deref().unwrap_or(FONT),
                    size: style.font_size as f32,
                    weight: style.font_weight.as_deref().unwrap_or("normal"),
                    style: style.font_style.as_deref().unwrap_or("normal"),
                };
                renderer.measure_text_width(text, &font).ok().map(f64::from)
            })
            .build()
            .ok()?;
        let svg = drawer.render_svg(&mermaid::with_readable_text(source, colors, is_dark)).ok()?;
        Some(svg.svg().to_owned())
    }
}

impl MarkdownPlugin for Diagrams {
    fn is_block(&self) -> bool {
        true
    }

    fn name(&self) -> &str {
        LANGUAGE
    }

    fn parse(&self, node: &Node, cx: &MarkdownParseContext<'_>) -> Option<MarkdownNode> {
        let Node::Code(code) = node else { return None };
        let markdown = cx.node_source(node)?;
        if !is_mermaid(code.lang.as_deref()?) || !is_closed(markdown) {
            return None;
        }
        let diagram = self.draw(&code.value)?;
        Some(
            MarkdownNode::new(LANGUAGE, diagram)
                .text(code.value.clone())
                .markdown(markdown.to_owned())
                .accessibility_label("Diagram"),
        )
    }

    fn render(&self, node: &MarkdownNode, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let Some(diagram) = node.data::<Diagram>() else { return div().into_any_element() };
        let image = if cx.global::<Theme>().is_dark { &diagram.dark } else { &diagram.light };
        let picture = img(image.clone())
            .w_full()
            .min_w(scaled(diagram.width * SMALLEST_SCALE))
            .max_w(scaled(diagram.width))
            .aspect_ratio(diagram.width / diagram.height)
            .mx_auto();
        let id = ElementId::from(("diagram", node.source_range().map_or(0, |range| range.start)));
        let scrolled = div().id("picture").w_full().p(px(16.0)).overflow_x_scroll().child(picture);
        let copy = div()
            .absolute()
            .top(px(8.0))
            .right(px(8.0))
            .child(CodeActions::of_diagram(diagram.source.clone()));
        div()
            .id(id)
            .relative()
            .w_full()
            .rounded(radius::GROUP)
            .border_1()
            .border_color(colors(cx).line)
            .overflow_hidden()
            .child(scrolled)
            .child(copy)
            .into_any_element()
    }
}

fn is_mermaid(info: &str) -> bool {
    info.split_whitespace().next().is_some_and(|language| language.eq_ignore_ascii_case(LANGUAGE))
}

/// Whether the end of the block is there already. The reply may still be on its way.
fn is_closed(markdown: &str) -> bool {
    let last = markdown.trim_end().lines().skip(1).last().unwrap_or_default();
    let fence = last.trim_start_matches([' ', '>', '\t']);
    fence.len() >= 3
        && (fence.chars().all(|letter| letter == '`') || fence.chars().all(|letter| letter == '~'))
}

/// Width and height of a drawing, from its `viewBox`.
fn size_of(svg: &str) -> Option<(f32, f32)> {
    let numbers = svg.split_once("viewBox=\"")?.1.split_once('"')?.0;
    let mut numbers = numbers.split_whitespace().skip(2).map(str::parse::<f32>);
    let size = (numbers.next()?.ok()?, numbers.next()?.ok()?);
    (size.0 > 0.0 && size.1 > 0.0).then_some(size)
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;

    use super::*;

    #[test]
    fn only_a_finished_mermaid_block_is_a_diagram() {
        assert!(Diagrams::are_in("Look:\n\n```mermaid\nflowchart LR\n```"));
        assert!(!Diagrams::are_in("```rust\nfn main() {}\n```"));
        assert!(!Diagrams::are_in("I can draw with mermaid."));
    }

    #[test]
    fn a_block_that_is_still_written_is_not_closed() {
        assert!(is_closed("```mermaid\nflowchart LR\n```"));
        assert!(is_closed("~~~mermaid\nflowchart LR\n~~~\n"));
        assert!(!is_closed("```mermaid\nflowchart LR\n``"));
        assert!(!is_closed("```mermaid"));
    }

    #[gpui_kit::test]
    fn a_mistake_leaves_the_code(cx: &mut TestAppContext) {
        let diagrams = cx.update(|cx| Diagrams::new(cx));
        let diagram = diagrams.draw("flowchart LR\n  a[Ask] --> b[Answer]").unwrap();
        assert!(diagram.width > diagram.height);
        assert!(diagrams.draw("flowchart LR\n  a[Ask --> ").is_none());
        assert!(diagrams.draw("this is no diagram").is_none());
    }
}
