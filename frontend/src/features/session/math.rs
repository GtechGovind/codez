//! TeX formulas in replies: `$…$` in a line, `$$…$$`, and ` ```math ` blocks, drawn as pictures in the
//! colour of the text. Prices such as "$5 and $10" stay text, and a formula that cannot be drawn shows
//! its TeX as code.

use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex, PoisonError},
};

use gpui_kit::{
    App, ElementId, Hsla, Image, ImageFormat, InteractiveElement, IntoElement, ParentElement, Pixels, Rgba,
    SharedString, StatefulInteractiveElement, Styled, Window,
    component::text::{
        InlineElement, InlineRenderContext, MarkdownNode, MarkdownParseContext, MarkdownPlugin,
        markdown_ast::Node,
    },
    div, img, px,
};
use latex_rust::{
    Color, Dim, MathFont, MathStyle, SvgOptions, layout_with_em_size_pt, parse, render_svg_with_metrics,
};

use crate::theme::{Colors, Theme, colors, tokens::CODE_FONT};

const INLINE: &str = "math";
const BLOCK: &str = "math-block";
/// Pixels per em of the picture. Enough to stay sharp on a Retina screen up to large text.
const SHARPNESS: f32 = 48.0;
/// A formula of its own line is a little larger than the text around it.
const BLOCK_SCALE: f32 = 1.2;

/// How many drawn formulas are kept, so that a reply that is still written does not draw them again
/// with each word.
const KEPT: usize = 512;
/// By formula and whether it stands on its own line. `None`: it cannot be drawn.
type DrawnCache = Mutex<HashMap<(String, bool), Option<Formula>>>;
static DRAWN: LazyLock<DrawnCache> = LazyLock::new(Mutex::default);
static FONT: LazyLock<Option<MathFont>> = LazyLock::new(|| MathFont::stix_two_math().ok());

/// One formula, drawn for both themes. Sizes are in ems of the text. Cheap to clone.
#[derive(Clone)]
struct Formula {
    light: Arc<Image>,
    dark: Arc<Image>,
    width: f32,
    height: f32,
    /// From the top down to the line the text stands on.
    baseline: f32,
}

/// What an inline node shows.
enum Shown {
    Formula(Formula),
    /// The TeX, when it cannot be drawn.
    Code(SharedString),
}

/// Formulas within a line: `$x^2$`, and `$$…$$` written inside a paragraph.
pub struct Formulas;

/// Formulas of their own: `$$` on a line before and after, or a ` ```math ` block.
pub struct FormulaBlocks;

impl Formulas {}

impl MarkdownPlugin for Formulas {
    fn name(&self) -> &str {
        INLINE
    }

    fn parse(&self, node: &Node, cx: &MarkdownParseContext<'_>) -> Option<MarkdownNode> {
        let Node::InlineMath(math) = node else { return None };
        let source = cx.node_source(node)?;
        let after = node.position().and_then(|place| cx.source().get(place.end.offset..));
        if !is_formula(source, after.unwrap_or_default()) {
            return None;
        }
        let tex = math.value.trim();
        let shown = drawn(tex, source.starts_with("$$"))
            .map_or_else(|| Shown::Code(tex.to_owned().into()), Shown::Formula);
        Some(
            MarkdownNode::new(INLINE, shown)
                .text(source.to_owned())
                .markdown(source.to_owned())
                .accessibility_label(tex.to_owned()),
        )
    }

    fn render_inline(
        &self,
        node: &MarkdownNode,
        context: &InlineRenderContext,
        _: &mut Window,
        cx: &mut App,
    ) -> Option<InlineElement> {
        let em = context.font_size();
        match node.data::<Shown>()? {
            Shown::Formula(formula) => {
                Some(InlineElement::new(picture(formula, em, cx)).with_baseline(em * formula.baseline))
            }
            Shown::Code(tex) => Some(InlineElement::new(
                div()
                    .px(px(2.0))
                    .rounded(px(4.0))
                    .bg(colors(cx).fill)
                    .font_family(CODE_FONT)
                    .text_size(em * 0.9)
                    .debug_selector(|| "math-code".into())
                    .child(tex.clone()),
            )),
        }
    }
}

impl MarkdownPlugin for FormulaBlocks {
    fn is_block(&self) -> bool {
        true
    }

    fn name(&self) -> &str {
        BLOCK
    }

    /// A block that cannot be drawn, or is still written, stays a block of code.
    fn parse(&self, node: &Node, cx: &MarkdownParseContext<'_>) -> Option<MarkdownNode> {
        let markdown = cx.node_source(node)?;
        let tex = match node {
            Node::Math(math) if markdown.trim_end().ends_with("$$") && markdown.trim().len() > 2 => {
                &math.value
            }
            Node::Code(code) if is_math(code.lang.as_deref()?) && is_closed(markdown) => &code.value,
            _ => return None,
        };
        let formula = drawn(tex.trim(), true)?;
        Some(
            MarkdownNode::new(BLOCK, formula)
                .text(tex.clone())
                .markdown(markdown.to_owned())
                .accessibility_label(tex.clone()),
        )
    }

    fn render(&self, node: &MarkdownNode, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Some(formula) = node.data::<Formula>() else { return div().into_any_element() };
        let em = window.text_style().font_size.to_pixels(window.rem_size()) * BLOCK_SCALE;
        let id = ElementId::from(("formula", node.source_range().map_or(0, |range| range.start)));
        div()
            .id(id)
            .w_full()
            .py(px(4.0))
            .flex()
            .justify_center()
            .overflow_x_scroll()
            .debug_selector(|| "math-block".into())
            .child(picture(formula, em, cx))
            .into_any_element()
    }
}

/// The picture in the colours of the theme, `em` pixels per em.
fn picture(formula: &Formula, em: Pixels, cx: &App) -> impl IntoElement {
    let image = if cx.global::<Theme>().is_dark { &formula.dark } else { &formula.light };
    img(image.clone())
        .flex_none()
        .w(em * formula.width)
        .h(em * formula.height)
        .debug_selector(|| "math-formula".into())
}

/// Whether `$…$` is a formula, by the usual rules: not "$5 and $10". `source` has the dollars, `after`
/// is the text behind it. Between `$$` and `$$`, spaces are fine.
fn is_formula(source: &str, after: &str) -> bool {
    let dollars = source.len() - source.trim_start_matches('$').len();
    let Some(inner) = source.get(dollars..source.len().saturating_sub(dollars)) else { return false };
    let spaced = inner.starts_with(char::is_whitespace) || inner.ends_with(char::is_whitespace);
    !inner.trim().is_empty()
        && (dollars > 1 || !spaced)
        && !after.starts_with(|letter: char| letter.is_ascii_digit())
}

fn is_math(info: &str) -> bool {
    info.split_whitespace().next().is_some_and(|language| language.eq_ignore_ascii_case("math"))
}

/// Whether the end of the block is there already. The reply may still be on its way.
fn is_closed(markdown: &str) -> bool {
    let last = markdown.trim_end().lines().skip(1).last().unwrap_or_default();
    let fence = last.trim_start_matches([' ', '>', '\t']);
    fence.len() >= 3
        && (fence.chars().all(|letter| letter == '`') || fence.chars().all(|letter| letter == '~'))
}

/// `None` if the TeX cannot be drawn. A formula drawn before is taken from [`DRAWN`].
fn drawn(tex: &str, is_display: bool) -> Option<Formula> {
    let lock = || DRAWN.lock().unwrap_or_else(PoisonError::into_inner);
    let key = (tex.to_owned(), is_display);
    if let Some(formula) = lock().get(&key) {
        return formula.clone();
    }
    let formula = draw(tex, is_display);
    let mut drawn = lock();
    if drawn.len() >= KEPT {
        drawn.clear();
    }
    drawn.insert(key, formula.clone());
    formula
}

/// `None` if the TeX has a mistake, or uses what cannot be drawn.
fn draw(tex: &str, is_display: bool) -> Option<Formula> {
    if tex.is_empty() {
        return None;
    }
    let font = FONT.as_ref()?;
    let style = if is_display { MathStyle::Display } else { MathStyle::Text };
    let tree = layout_with_em_size_pt(&parse(tex).ok()?, font, style, &Dim::one()).ok()?;
    let svg = |ink: Hsla| {
        let options = SvgOptions { font_size_pt: Dim::one(), color: color_of(ink), display: is_display };
        render_svg_with_metrics(&tree, font, &options).ok()
    };
    let light = svg(Colors::light().ink)?;
    let dark = svg(Colors::dark().ink)?;
    let (width, height) = (number(&light.width_pt), number(&light.height_pt));
    if !(width > 0.0 && height > 0.0) {
        return None;
    }
    let image = |svg: &str| {
        let svg = with_size(svg, width * SHARPNESS, height * SHARPNESS);
        Arc::new(Image::from_bytes(ImageFormat::Svg, svg.into_bytes()))
    };
    let baseline = number(&light.baseline_pt);
    Some(Formula { light: image(&light.svg), dark: image(&dark.svg), width, height, baseline })
}

fn color_of(ink: Hsla) -> Color {
    let rgba = Rgba::from(ink);
    let byte = |part: f32| (part.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color::rgb(byte(rgba.r), byte(rgba.g), byte(rgba.b))
}

fn number(dim: &Dim) -> f32 {
    f32::from_bits(dim.to_ieee32_bits())
}

/// The drawing with its size in pixels, so that it is drawn as sharp as [`SHARPNESS`].
fn with_size(svg: &str, width: f32, height: f32) -> String {
    let set = |svg: &str, name: &str, value: f32| {
        let start = format!(" {name}=\"");
        let Some(begin) = svg.find(&start).map(|at| at + start.len()) else { return svg.to_owned() };
        let Some(end) = svg[begin..].find('"').map(|at| begin + at) else { return svg.to_owned() };
        format!("{}{}{}", &svg[..begin], value.ceil(), &svg[end..])
    };
    set(&set(svg, "width", width), "height", height)
}

#[cfg(test)]
mod tests {
    use gpui_kit::{
        AppContext, Context, Entity, Render, TestAppContext, VisualTestContext,
        component::text::{MarkdownExtensions, TextView, TextViewState},
    };

    use super::*;
    use crate::preferences::Preferences;

    struct Reply(Entity<TextViewState>);

    impl Render for Reply {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let extensions = MarkdownExtensions::default().plugin(Formulas).plugin(FormulaBlocks);
            div().w(px(600.0)).child(TextView::new(&self.0).markdown_extensions(extensions))
        }
    }

    /// Which of `math-formula`, `math-code` and `math-block` a reply shows.
    fn shown(markdown: &str, cx: &mut TestAppContext) -> Vec<&'static str> {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::apply(&Preferences::default(), cx);
        });
        let text = cx.update(|cx| cx.new(|cx| TextViewState::markdown(markdown, cx)));
        let (_, cx) = cx.add_window_view(|_, _| Reply(text));
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        let cx: &mut VisualTestContext = cx;
        ["math-formula", "math-code", "math-block"]
            .into_iter()
            .filter(|selector| cx.debug_bounds(selector).is_some())
            .collect()
    }

    #[gpui_kit::test]
    fn prices_stay_text(cx: &mut TestAppContext) {
        assert!(shown("It costs $5 and $10, or $3.50 today.", cx).is_empty());
    }

    #[gpui_kit::test]
    fn an_inline_formula_is_a_picture(cx: &mut TestAppContext) {
        assert_eq!(shown("The search costs $O(n \\log n)$ per query.", cx), ["math-formula"]);
    }

    #[gpui_kit::test]
    fn a_formula_of_its_own_is_a_block(cx: &mut TestAppContext) {
        assert_eq!(shown("$$\nE[c] = \\frac{1}{n} \\sum_i c_i\n$$", cx), ["math-formula", "math-block"]);
    }

    #[gpui_kit::test]
    fn a_math_block_is_a_block(cx: &mut TestAppContext) {
        assert_eq!(shown("```math\nx^2 + y^2\n```", cx), ["math-formula", "math-block"]);
    }

    #[gpui_kit::test]
    fn a_mistake_shows_the_tex_as_code(cx: &mut TestAppContext) {
        assert_eq!(shown("See $\\frac{1}{$ here.", cx), ["math-code"]);
    }

    #[gpui_kit::test]
    fn formulas_in_code_stay_code(cx: &mut TestAppContext) {
        assert!(shown("Run `echo $x$` now.", cx).is_empty());
    }

    #[test]
    fn prices_are_no_formulas() {
        assert!(is_formula("$x^2$", " and more"));
        assert!(is_formula("$O(n \\log n)$", ""));
        assert!(is_formula("$$ \\sum_i c_i $$", ""));
        // "$5 and $10": the pair ends before a digit, and has a space inside.
        assert!(!is_formula("$5 and $", "10"));
        assert!(!is_formula("$ x$", ""));
        assert!(!is_formula("$x $", ""));
        assert!(!is_formula("$x$", "5"));
        assert!(!is_formula("$$", ""));
    }

    #[test]
    fn only_a_finished_math_block_is_drawn() {
        assert!(is_math("math"));
        assert!(is_math("MATH display"));
        assert!(!is_math("mathematica"));
        assert!(is_closed("```math\nx^2\n```"));
        assert!(!is_closed("```math\nx^2"));
    }

    #[test]
    fn a_formula_is_drawn_and_a_mistake_is_not() {
        let formula = draw(r"\frac{1}{n} \sum_i c_i", true).unwrap();
        assert!(formula.width > formula.height);
        assert!(formula.baseline > 0.0 && formula.baseline < formula.height);
        assert!(draw(r"\frac{1}{", false).is_none());
        assert!(draw(r"\nosuchcommand", false).is_none());
        assert!(draw("", false).is_none());
    }

    #[test]
    fn the_picture_gets_its_size_in_pixels() {
        let svg = r#"<svg xmlns="x" width="2.5pt" height="1pt" viewBox="0 0 2.5 1">"#;
        assert_eq!(
            with_size(svg, 120.0, 48.0),
            r#"<svg xmlns="x" width="120" height="48" viewBox="0 0 2.5 1">"#
        );
    }
}
