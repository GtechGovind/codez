//! Drawing diagrams away from the window. A ` ```mermaid ` or ` ```svg ` source becomes a picture on a
//! background thread, and is kept by its text, so that a reply that is still written, a scroll or a change
//! of the theme draws nothing again.

use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex, PoisonError},
};

use gpui_kit::{
    AnyWindowHandle, App, AppContext, Global, Image, ImageFormat, SharedString, SvgRenderer, SvgTextFont,
    Window,
};
use merman::{MermaidConfig, RenderError, Renderer, svg::SvgPipeline};

use super::svg_text;
use crate::{
    features::session::pictures,
    theme::{Colors, mermaid, tokens::FONT},
};

/// How many sources are kept. Those that no reply shows any more go first.
const KEPT: usize = 96;
/// The largest side of an SVG of a reply. A larger one would make the chat as wide, as it shrinks only
/// so far.
const LARGEST_SVG: f32 = 20_000.0;
static SLOTS: LazyLock<Mutex<Slots>> = LazyLock::new(Mutex::default);
type Slots = HashMap<(Kind, SharedString), Arc<Slot>>;
/// Held while a source is drawn, so that one is drawn at a time. A long diagram that is still written makes
/// a new source with each line; those that no reply shows any more by their turn are not drawn.
static TURN: Mutex<()> = Mutex::new(());

/// What a source is written in.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Kind {
    Mermaid,
    Svg,
}

impl Kind {
    pub fn language(self) -> &'static str {
        match self {
            Kind::Mermaid => "mermaid",
            Kind::Svg => "svg",
        }
    }
}

/// One drawn diagram, for both themes, so that a change of the theme needs no new drawing. Cheap to clone.
#[derive(Clone)]
pub struct Diagram {
    pub source: SharedString,
    /// The SVG of each theme. Its bytes are what Copy SVG copies.
    pub light: Arc<Image>,
    pub dark: Arc<Image>,
    pub width: f32,
    pub height: f32,
    /// Drawn on white in the dark theme: an SVG of a reply is most often made for a white page, with
    /// black lines and no background of its own.
    pub on_paper: bool,
}

impl Diagram {
    pub fn of_theme(&self, is_dark: bool) -> &Arc<Image> {
        if is_dark { &self.dark } else { &self.light }
    }
}

/// Why a source could not be drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct Mistake {
    pub message: SharedString,
    /// Counted from 1.
    pub line: Option<usize>,
}

impl Mistake {
    /// `Line 3: incomplete flowchart edge operator`
    pub fn text(&self) -> String {
        match self.line {
            Some(line) => format!("Line {line}: {}", self.message),
            None => self.message.to_string(),
        }
    }
}

#[derive(Clone)]
pub enum Drawing {
    Waiting,
    Drawn(Diagram),
    Failed(Mistake),
}

/// The drawing of one source, shared by all the replies that show it.
pub struct Slot {
    kind: Kind,
    source: SharedString,
    drawing: Mutex<Drawing>,
}

/// The sources that this app draws now, by their slot, with the windows that wait for them.
#[derive(Default)]
struct Drawn(HashMap<usize, Vec<AnyWindowHandle>>);

impl Global for Drawn {}

impl Slot {
    pub fn kind(&self) -> Kind {
        self.kind
    }

    pub fn source(&self) -> &SharedString {
        &self.source
    }

    pub fn drawing(&self) -> Drawing {
        self.drawing.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Draws the source on a background thread, if it is not drawn yet, once for the app. The windows
    /// that show it are drawn again when it is done.
    pub fn start(self: &Arc<Self>, window: &Window, cx: &mut App) {
        if !matches!(self.drawing(), Drawing::Waiting) {
            return;
        }
        let key = Arc::as_ptr(self) as usize;
        let handle = window.window_handle();
        let waiting = cx.default_global::<Drawn>().0.entry(key).or_default();
        let is_started = !waiting.is_empty();
        if !waiting.contains(&handle) {
            waiting.push(handle);
        }
        if is_started {
            return;
        }
        let (slot, renderer) = (self.clone(), cx.svg_renderer());
        let drawing = cx.background_spawn(async move {
            let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
            // This clone, the one of the task below, and the one in `SLOTS`: no reply has it.
            slot.is_shown(2).then(|| draw(slot.kind, &slot.source, &renderer))
        });
        let slot = self.clone();
        cx.spawn(async move |cx| {
            // Not drawn: still `Waiting`, so that a reply that shows it again starts it again.
            if let Some(drawing) = drawing.await {
                *slot.drawing.lock().unwrap_or_else(PoisonError::into_inner) = drawing;
                // The row of the reply has another height now.
                pictures::note_loaded();
            }
            cx.update(|cx| {
                let windows = cx.default_global::<Drawn>().0.remove(&key).unwrap_or_default();
                for window in windows {
                    let _ = cx.update_window(window, |_, window, _| window.refresh());
                }
            });
        })
        .detach();
    }
}

impl Slot {
    /// Whether something holds it besides `own` clones of the caller and [`SLOTS`].
    fn is_shown(self: &Arc<Self>, own: usize) -> bool {
        let key = (self.kind, self.source.clone());
        let slots = SLOTS.lock().unwrap_or_else(PoisonError::into_inner);
        let is_kept = slots.get(&key).is_some_and(|kept| Arc::ptr_eq(kept, self));
        Arc::strong_count(self) > own + usize::from(is_kept)
    }
}

/// The drawing of `source`, the same for every reply that shows it.
pub fn slot(kind: Kind, source: &str) -> Arc<Slot> {
    let mut slots = SLOTS.lock().unwrap_or_else(PoisonError::into_inner);
    let key = (kind, SharedString::from(source.to_owned()));
    if let Some(slot) = slots.get(&key) {
        return slot.clone();
    }
    if slots.len() >= KEPT {
        slots.retain(|_, slot| Arc::strong_count(slot) > 1);
    }
    if slots.len() >= KEPT {
        slots.clear();
    }
    let slot = Arc::new(Slot { kind, source: key.1.clone(), drawing: Mutex::new(Drawing::Waiting) });
    slots.insert(key, slot.clone());
    slot
}

/// Draws a source now. Slow: call it on a background thread.
pub fn draw(kind: Kind, source: &str, renderer: &SvgRenderer) -> Drawing {
    let drawn = match kind {
        Kind::Mermaid => draw_mermaid(source, renderer),
        Kind::Svg => draw_svg(source, renderer),
    };
    match drawn {
        Ok(diagram) => Drawing::Drawn(diagram),
        Err(mistake) => Drawing::Failed(mistake),
    }
}

fn draw_mermaid(source: &str, renderer: &SvgRenderer) -> Result<Diagram, Mistake> {
    let light = mermaid_svg(source, renderer, &Colors::light(), false)?;
    let dark = mermaid_svg(source, renderer, &Colors::dark(), true)?;
    let (width, height) =
        svg_text::size_of(&light).ok_or_else(|| Mistake::plain("The drawing has no size."))?;
    let image = |svg: String| Arc::new(Image::from_bytes(ImageFormat::Svg, svg.into_bytes()));
    Ok(Diagram {
        source: source.to_owned().into(),
        light: image(light),
        dark: image(dark),
        width,
        height,
        on_paper: false,
    })
}

fn mermaid_svg(
    source: &str,
    renderer: &SvgRenderer,
    colors: &Colors,
    is_dark: bool,
) -> Result<String, Mistake> {
    let renderer = renderer.clone();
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
        .map_err(|error| Mistake::plain(&error.to_string()))?;
    // It has the same lines as the source, so that the line of a mistake is the same.
    let readable = mermaid::with_readable_text(source, colors, is_dark);
    let svg = drawer.render_svg(&readable).map_err(|error| Mistake::of_mermaid(&error, &readable))?;
    Ok(svg.svg().to_owned())
}

fn draw_svg(source: &str, renderer: &SvgRenderer) -> Result<Diagram, Mistake> {
    let svg = svg_text::sanitized(source);
    renderer.parse_svg(svg.as_bytes()).map_err(|error| Mistake::plain(&error.to_string()))?;
    // A browser gives an SVG without a size this one.
    let (width, height) = svg_text::size_of(&svg).unwrap_or((300.0, 150.0));
    if width <= 0.0 || height <= 0.0 {
        return Err(Mistake::plain("The picture has no size."));
    }
    if width.max(height) > LARGEST_SVG {
        return Err(Mistake::plain(&format!("The picture is {width} × {height} pixels, too large to show.")));
    }
    let image = Arc::new(Image::from_bytes(ImageFormat::Svg, svg.into_bytes()));
    Ok(Diagram {
        source: source.to_owned().into(),
        light: image.clone(),
        dark: image,
        width,
        height,
        on_paper: true,
    })
}

impl Mistake {
    fn plain(message: &str) -> Self {
        Self { message: capitalized(message).into(), line: None }
    }

    /// merman's message, without the name of the diagram, and with its help.
    fn of_mermaid(error: &RenderError, source: &str) -> Self {
        let text = error.to_string();
        let message = match text.split_once("): ") {
            Some((start, rest)) if start.starts_with("Diagram parse error") => rest.to_owned(),
            _ => text,
        };
        let (help, span) = match error {
            RenderError::Parse(diagnostic) => {
                let details = diagnostic.terminal_diagnostic_details();
                (details.help, details.span)
            }
            _ => (None, None),
        };
        let message = match help {
            Some(help) => format!("{message}. {help}"),
            None => message,
        };
        let line = span.map(|span| line_at(source, span.start));
        Self { message: capitalized(&message).into(), line }
    }
}

/// The line of a byte of `text`, counted from 1.
pub fn line_at(text: &str, byte: usize) -> usize {
    let end = text.floor_char_boundary(byte.min(text.len()));
    text[..end].matches('\n').count() + 1
}

fn capitalized(text: &str) -> String {
    let mut letters = text.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;

    use super::*;

    #[gpui_kit::test]
    fn a_mistake_says_where_it_is(cx: &mut TestAppContext) {
        let renderer = cx.update(|cx| cx.svg_renderer());
        let Drawing::Drawn(diagram) = draw(Kind::Mermaid, "flowchart LR\n  a[Ask] --> b[Answer]", &renderer)
        else {
            panic!("a good diagram is drawn")
        };
        assert!(diagram.width > diagram.height);
        let Drawing::Failed(mistake) = draw(Kind::Mermaid, "flowchart LR\n  A --> B\n  B -> C", &renderer)
        else {
            panic!("a mistake is not drawn")
        };
        assert_eq!(mistake.line, Some(3));
        assert_eq!(mistake.text(), "Line 3: Incomplete flowchart edge operator");
        let Drawing::Failed(mistake) = draw(Kind::Mermaid, "this is no diagram", &renderer) else { panic!() };
        assert_eq!(mistake.line, None);
    }

    #[gpui_kit::test]
    fn an_svg_block_is_drawn(cx: &mut TestAppContext) {
        let renderer = cx.update(|cx| cx.svg_renderer());
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><rect width="40" height="20"/></svg>"#;
        let Drawing::Drawn(diagram) = draw(Kind::Svg, svg, &renderer) else { panic!("an svg is drawn") };
        assert_eq!((diagram.width, diagram.height), (40.0, 20.0));
        assert!(matches!(draw(Kind::Svg, "<svg", &renderer), Drawing::Failed(_)));
        let huge = r#"<svg xmlns="http://www.w3.org/2000/svg" width="1e9" height="20"/>"#;
        assert!(
            matches!(draw(Kind::Svg, huge, &renderer), Drawing::Failed(_)),
            "a huge picture is not shown"
        );
    }

    #[test]
    fn the_same_source_shares_its_drawing() {
        let first = slot(Kind::Mermaid, "flowchart LR\n  shared --> slot");
        let second = slot(Kind::Mermaid, "flowchart LR\n  shared --> slot");
        assert!(Arc::ptr_eq(&first, &second));
        assert!(!Arc::ptr_eq(&first, &slot(Kind::Svg, "flowchart LR\n  shared --> slot")));
        assert!(first.is_shown(1), "two replies hold it");
        drop(second);
        assert!(!first.is_shown(1), "only this one holds it now");
        assert_eq!(line_at("a\nb\nc", 2), 2);
        assert_eq!(line_at("a\nb", 99), 2);
    }
}
