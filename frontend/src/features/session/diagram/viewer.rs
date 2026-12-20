//! A diagram in the chat that can be zoomed and moved, and the large view over the whole window, which
//! diagrams, pictures in replies and attached pictures share.
//!
//! Zoom with a pinch on the trackpad, with Cmd (Ctrl) and the wheel, with a double click, or with the
//! buttons. Drag or scroll to move a zoomed diagram. In the large view, + − and 0 zoom too, the arrows
//! move, and Esc closes it.

use std::{collections::HashMap, path::PathBuf, sync::Arc, time::Duration};

use gpui_kit::{
    AnchoredPositionMode, AnyElement, App, CursorStyle, Div, ElementId, Entity, FocusHandle, ImageSource,
    IntoElement, KeyDownEvent, MouseButton, Pixels, Point, RenderImage, ScrollHandle, SharedString, Stateful,
    Window, anchored, black, deferred, div, img, point, prelude::*, px, white,
};

use super::{SMALLEST_SCALE, drawing::Diagram, export, zoom};
use crate::{
    actions::{Run, UserAction},
    features::session::message::CodeActions,
    theme::{
        TextStyles, Theme, colors, radius,
        tokens::{high_shadow, scaled},
    },
    ui::{self, IconName},
};

/// Room around the diagram inside its frame.
const PADDING: f32 = 16.0;
/// Room around the large view, and the height of its header.
const MARGIN: f32 = 32.0;
const HEADER: f32 = 44.0;
/// How far an arrow key moves the large view.
const ARROW_STEP: f32 = 48.0;
const GROUP: &str = "diagram";
/// How long a button says "Copied".
const COPIED_TIME: Duration = Duration::from_millis(1400);

/// What the large view shows: a drawn diagram, or a picture.
#[derive(Clone)]
pub struct Shown {
    pub look: Look,
    /// The size at a zoom of 1 and the normal text size.
    pub width: f32,
    pub height: f32,
    /// Above the large view.
    pub title: SharedString,
    /// A file that the large view can open in its own app.
    pub file: Option<PathBuf>,
}

#[derive(Clone)]
pub enum Look {
    /// Drawn sharper for a large zoom.
    Drawing(Diagram),
    Picture(ImageSource),
}

impl Shown {
    pub fn of_diagram(diagram: &Diagram, title: &'static str) -> Self {
        let (width, height) = (diagram.width, diagram.height);
        Self { look: Look::Drawing(diagram.clone()), width, height, title: title.into(), file: None }
    }

    fn natural(&self, window: &Window) -> Natural {
        let unit = f32::from(window.rem_size()) / 16.0;
        Natural { width: self.width * unit, height: self.height * unit }
    }
}

/// Where a diagram is shown.
#[derive(Clone, Copy, PartialEq)]
enum Place {
    Chat,
    Window,
}

impl Place {
    fn name(self) -> &'static str {
        match self {
            Place::Chat => "chat",
            Place::Window => "window",
        }
    }
}

/// How one place shows the diagram.
#[derive(Default)]
struct Frame {
    /// `None` while the diagram fits.
    zoom: Option<f32>,
    scroll: ScrollHandle,
    /// Where a drag began: the pointer and the scroll offset.
    drag: Option<(Point<Pixels>, Point<Pixels>)>,
}

/// What is kept of each diagram between frames.
pub struct DiagramState {
    chat: Frame,
    /// The height of the frame in the chat when zooming began, so that the row keeps its height.
    height: Option<Pixels>,
    /// The large view, while it is open.
    window: Option<Frame>,
    /// Room for the diagram in the large view, from the last time it was drawn.
    room: (f32, f32),
    focus: FocusHandle,
    /// Sharper pictures for a large zoom, by theme and sharpness. `None` while one is drawn. Only the last
    /// one that was drawn is kept: each can take hundreds of megabytes.
    sharp: HashMap<(bool, u32), Option<Arc<RenderImage>>>,
    /// The chat shows the source instead of the drawing.
    shows_code: bool,
    /// The button that copied last, for a moment.
    copied: Option<&'static str>,
}

/// The size of the diagram on the screen at a zoom of 1, which grows with the text size.
#[derive(Clone, Copy)]
struct Natural {
    width: f32,
    height: f32,
}

impl DiagramState {
    fn new(cx: &mut gpui_kit::Context<Self>) -> Self {
        Self {
            chat: Frame::default(),
            height: None,
            window: None,
            room: (0.0, 0.0),
            focus: cx.focus_handle(),
            sharp: HashMap::new(),
            shows_code: false,
            copied: None,
        }
    }

    fn frame(&self, place: Place) -> Option<&Frame> {
        match place {
            Place::Chat => Some(&self.chat),
            Place::Window => self.window.as_ref(),
        }
    }

    fn frame_mut(&mut self, place: Place) -> Option<&mut Frame> {
        match place {
            Place::Chat => Some(&mut self.chat),
            Place::Window => self.window.as_mut(),
        }
    }

    /// The zoom at which the diagram fits its place.
    fn fit(&self, place: Place, natural: Natural) -> f32 {
        match place {
            Place::Chat => {
                let room = f32::from(self.chat.scroll.bounds().size.width) - 2.0 * PADDING;
                zoom::fit_width(natural.width, room, SMALLEST_SCALE)
            }
            Place::Window => zoom::fit_into((natural.width, natural.height), self.room),
        }
    }

    fn zoom_of(&self, place: Place, natural: Natural) -> f32 {
        self.frame(place).and_then(|frame| frame.zoom).unwrap_or_else(|| self.fit(place, natural))
    }

    /// Zooms by `factor`, keeping the point `at` of the window in place, or the middle of the frame.
    fn zoom_by(&mut self, place: Place, factor: f32, at: Option<Point<Pixels>>, natural: Natural) {
        let old = self.zoom_of(place, natural);
        let Some(frame) = self.frame_mut(place) else { return };
        let new = zoom::clamp(old * factor);
        if new == old {
            return;
        }
        let bounds = frame.scroll.bounds();
        if place == Place::Chat && frame.zoom.is_none() {
            self.height = Some(bounds.size.height);
        }
        let Some(frame) = self.frame_mut(place) else { return };
        let pointer = at.unwrap_or_else(|| bounds.center()) - bounds.origin;
        let offset = frame.scroll.offset();
        let along =
            |offset: Pixels, pointer: Pixels| px(zoom::anchored(offset.into(), pointer.into(), new / old));
        frame.scroll.set_offset(point(along(offset.x, pointer.x), along(offset.y, pointer.y)));
        frame.zoom = Some(new);
    }

    /// Back to the zoom that fits, from the start.
    fn fit_again(&mut self, place: Place) {
        if place == Place::Chat {
            self.height = None;
        }
        if let Some(frame) = self.frame_mut(place) {
            frame.zoom = None;
            frame.scroll.set_offset(point(px(0.0), px(0.0)));
        }
    }

    /// A double click: in when it fits, and back when it is zoomed.
    fn toggle(&mut self, place: Place, at: Point<Pixels>, natural: Natural) {
        match self.frame(place).and_then(|frame| frame.zoom) {
            Some(_) => self.fit_again(place),
            None => self.zoom_by(place, zoom::DOUBLE_CLICK, Some(at), natural),
        }
    }

    /// Moves a zoomed diagram by `delta`. GPUI keeps the offset within the picture.
    fn move_by(&mut self, place: Place, delta: Point<Pixels>) {
        if let Some(frame) = self.frame_mut(place) {
            frame.scroll.set_offset(frame.scroll.offset() + delta);
        }
    }

    fn can_drag(&self, place: Place) -> bool {
        place == Place::Window || self.chat.zoom.is_some()
    }
}

/// The views of a picture, kept by `id` from one frame to the next.
pub fn state_of(id: impl Into<ElementId>, window: &mut Window, cx: &mut App) -> Entity<DiagramState> {
    window.use_keyed_state((id.into(), "zoom"), cx, |_, cx| DiagramState::new(cx))
}

/// Opens the large view of the picture of `state`.
pub fn open_large(state: &Entity<DiagramState>, window: &mut Window, cx: &mut App) {
    state.update(cx, |state, cx| {
        state.window = Some(Frame::default());
        state.focus.focus(window, cx);
        cx.notify();
    });
}

/// The large view, while it is open. It is a child of the element that opened it, drawn over the window.
pub fn large_view_if_open(
    state: &Entity<DiagramState>,
    shown: &Shown,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    let is_open = state.read(cx).window.is_some();
    is_open.then(|| large_view(state, shown, window, cx).into_any_element())
}

/// The ⤢ button, which opens the large view.
pub fn open_button(state: &Entity<DiagramState>, cx: &App) -> Stateful<Div> {
    let state = state.clone();
    tool_button("open-large", cx)
        .debug_selector(|| "diagram-open-large".into())
        .tooltip(ui::tooltip("Open large"))
        .child(ui::icon(IconName::Maximize, 13.0, colors(cx).secondary))
        .on_click(move |_, window, cx| open_large(&state, window, cx))
}

/// One diagram of a reply.
#[derive(IntoElement)]
pub struct DiagramBlock {
    id: ElementId,
    diagram: Diagram,
    /// Its reply is still written: this is the last version that could be drawn.
    is_drawing: bool,
    title: &'static str,
}

impl DiagramBlock {
    pub fn new(id: ElementId, diagram: Diagram, title: &'static str) -> Self {
        Self { id, diagram, is_drawing: false, title }
    }

    pub fn drawing(mut self, is_drawing: bool) -> Self {
        self.is_drawing = is_drawing;
        self
    }
}

impl RenderOnce for DiagramBlock {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = state_of(self.id.clone(), window, cx);
        let shown = Shown::of_diagram(&self.diagram, self.title);
        let natural = shown.natural(window);
        let (is_zoomed, shows_code, copied) = {
            let st = state.read(cx);
            (st.chat.zoom.is_some(), st.shows_code, st.copied.is_some())
        };
        let body = match shows_code {
            true => code_view(&self.diagram.source, cx).into_any_element(),
            false => frame(&state, Place::Chat, &shown, natural, window, cx).into_any_element(),
        };
        let tools = chat_toolbar(&state, &self.diagram, natural, cx).when(!is_zoomed && !copied, |tools| {
            tools.invisible().group_hover(GROUP, |tools| tools.visible())
        });
        let actions = div()
            .absolute()
            .top(px(8.0))
            .right(px(8.0))
            .flex()
            .gap(px(6.0))
            .child(tools)
            .when(shows_code, |actions| actions.child(CodeActions::of_diagram(self.diagram.source.clone())));
        let large = large_view_if_open(&state, &shown, window, cx);
        div()
            .id(self.id)
            .group(GROUP)
            .relative()
            .w_full()
            .rounded(radius::GROUP)
            .border_1()
            .border_color(colors(cx).line)
            .overflow_hidden()
            .child(body)
            .child(actions)
            .when(self.is_drawing, |block| block.child(drawing_badge(cx)))
            .children(large)
    }
}

/// "Drawing…" in a corner, while a newer version of the diagram is written.
fn drawing_badge(cx: &App) -> Div {
    div()
        .absolute()
        .left(px(10.0))
        .bottom(px(8.0))
        .flex()
        .items_center()
        .gap(px(5.0))
        .px(px(7.0))
        .h(px(20.0))
        .rounded(radius::PILL)
        .bg(colors(cx).fill)
        .text_size(scaled(11.5))
        .text_color(colors(cx).secondary)
        .child(ui::spinner("diagram-drawing", 10.0, colors(cx).secondary))
        .child("Drawing…")
}

/// The source instead of the drawing. Long lines wrap.
fn code_view(source: &SharedString, cx: &App) -> Div {
    div()
        .w_full()
        .p(px(PADDING))
        // Room for the toolbar above the first line.
        .pt(px(PADDING + 22.0))
        .text_code()
        .text_color(colors(cx).ink)
        .whitespace_normal()
        .children(source.lines().map(|line| {
            let line: SharedString = if line.is_empty() { " ".into() } else { line.to_owned().into() };
            div().w_full().child(line)
        }))
}

/// The scrolled frame with the picture, and the gestures on it.
fn frame(
    state: &Entity<DiagramState>,
    place: Place,
    shown: &Shown,
    natural: Natural,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let chosen = state.read(cx).frame(place).and_then(|frame| frame.zoom);
    let zoom = state.read(cx).zoom_of(place, natural);
    let pixels = zoom * f32::from(window.rem_size()) / 16.0;
    let on_paper =
        matches!(&shown.look, Look::Drawing(diagram) if diagram.on_paper) && cx.global::<Theme>().is_dark;
    let picture = img(picture(state, shown, pixels, window, cx))
        .debug_selector(move || format!("diagram-picture-{}", place.name()))
        .when(on_paper, |picture| picture.bg(white()).rounded(px(4.0)));
    let content = match (place, chosen) {
        // As wide as the chat, but not wider than the diagram, and not so narrow that its text is unreadable.
        // The box keeps the shape of the diagram: an image without a height of its own would be as tall as
        // its bitmap, which is sharper and so larger than the diagram.
        (Place::Chat, None) => div().id("content").w_full().p(px(PADDING)).child(
            div()
                .relative()
                .w_full()
                .min_w(px(natural.width * SMALLEST_SCALE))
                .max_w(px(natural.width))
                .aspect_ratio(natural.width / natural.height)
                .mx_auto()
                .child(picture.absolute().inset_0().size_full()),
        ),
        _ => div()
            .id("content")
            .min_w_full()
            .min_h_full()
            .flex()
            .items_center()
            .justify_center()
            .p(px(PADDING))
            .child(picture.flex_none().w(px(natural.width * zoom)).h(px(natural.height * zoom))),
    };
    let st = state.read(cx);
    let scroll = st.frame(place).map(|frame| frame.scroll.clone()).unwrap_or_default();
    let cursor = match (st.can_drag(place), st.frame(place).is_some_and(|frame| frame.drag.is_some())) {
        (true, true) => CursorStyle::ClosedHand,
        (true, false) => CursorStyle::OpenHand,
        (false, _) => CursorStyle::Arrow,
    };
    let height = st.height;
    let content = gestures(content, state, place, natural).cursor(cursor);
    let frame = div()
        .id(("frame", place as usize))
        .debug_selector(move || format!("diagram-frame-{}", place.name()))
        .w_full()
        .track_scroll(&scroll);
    let frame = match (place, chosen, height) {
        // A wheel that turns down scrolls the chat, not the diagram sideways.
        (Place::Chat, None, _) => frame.overflow_x_scroll().restrict_scroll_to_axis(),
        (Place::Chat, Some(_), Some(height)) => frame.h(height).overflow_scroll(),
        (Place::Chat, Some(_), None) => frame.overflow_scroll(),
        (Place::Window, _, _) => frame.flex_1().min_h_0().overflow_scroll(),
    };
    frame.child(content)
}

/// Pinch, Cmd (Ctrl) and the wheel, double click and drag.
fn gestures(
    content: Stateful<Div>,
    state: &Entity<DiagramState>,
    place: Place,
    natural: Natural,
) -> Stateful<Div> {
    let (pinch, wheel, down, moved, up, up_out) =
        (state.clone(), state.clone(), state.clone(), state.clone(), state.clone(), state.clone());
    content
        .on_pinch(move |event, _, cx| {
            cx.stop_propagation();
            let factor = zoom::pinch_factor(event.delta);
            pinch.update(cx, |state, cx| {
                state.zoom_by(place, factor, Some(event.position), natural);
                cx.notify();
            });
        })
        .on_scroll(move |event, window, cx| {
            if !(event.modifiers.secondary(cx) || event.modifiers.control) {
                return;
            }
            cx.stop_propagation();
            let factor = zoom::wheel_factor(event.delta.pixel_delta(window.line_height()).y.into());
            wheel.update(cx, |state, cx| {
                state.zoom_by(place, factor, Some(event.position), natural);
                cx.notify();
            });
        })
        .on_mouse_down(MouseButton::Left, move |event, _, cx| {
            // Not the start of a text selection in the reply.
            cx.stop_propagation();
            down.update(cx, |state, cx| {
                if event.click_count == 2 {
                    state.toggle(place, event.position, natural);
                } else if state.can_drag(place)
                    && let Some(frame) = state.frame_mut(place)
                {
                    frame.drag = Some((event.position, frame.scroll.offset()));
                }
                cx.notify();
            });
        })
        .on_mouse_move(move |event, _, cx| {
            let Some(frame) = moved.read(cx).frame(place) else { return };
            let Some((start, offset)) = frame.drag else { return };
            if event.pressed_button != Some(MouseButton::Left) {
                return;
            }
            let scroll = frame.scroll.clone();
            scroll.set_offset(offset + (event.position - start));
            moved.update(cx, |_, cx| cx.notify());
        })
        .on_mouse_up(MouseButton::Left, move |_, _, cx| end_drag(&up, place, cx))
        .on_mouse_up_out(MouseButton::Left, move |_, _, cx| end_drag(&up_out, place, cx))
}

fn end_drag(state: &Entity<DiagramState>, place: Place, cx: &mut App) {
    state.update(cx, |state, cx| {
        if let Some(frame) = state.frame_mut(place)
            && frame.drag.take().is_some()
        {
            cx.notify();
        }
    });
}

/// The picture to draw at `pixels` screen pixels for each pixel of the diagram. A large zoom gets a picture
/// drawn sharper, in the background; until it is there, the one before is shown.
fn picture(
    state: &Entity<DiagramState>,
    shown: &Shown,
    pixels: f32,
    window: &Window,
    cx: &mut App,
) -> ImageSource {
    let diagram = match &shown.look {
        Look::Drawing(diagram) => diagram,
        Look::Picture(source) => return source.clone(),
    };
    let is_dark = cx.global::<Theme>().is_dark;
    let base = diagram.of_theme(is_dark).clone();
    let wanted = zoom::sharpness(pixels * window.scale_factor(), diagram.width.max(diagram.height));
    let mut sharpness = wanted;
    while sharpness > 1 {
        if let Some(Some(image)) = state.read(cx).sharp.get(&(is_dark, sharpness)) {
            return ImageSource::from(image.clone());
        }
        sharpness /= 2;
    }
    if wanted > 1 && !state.read(cx).sharp.contains_key(&(is_dark, wanted)) {
        draw_sharper(state, base.bytes().to_vec(), (is_dark, wanted), cx);
    }
    ImageSource::from(base)
}

fn draw_sharper(state: &Entity<DiagramState>, svg: Vec<u8>, key: (bool, u32), cx: &mut App) {
    let renderer = cx.svg_renderer();
    state.update(cx, |state, cx| {
        state.sharp.insert(key, None);
        cx.spawn(async move |state, cx| {
            let drawing = cx
                .background_executor()
                .spawn(async move { renderer.render_single_frame(&svg, key.1 as f32).ok() });
            let Some(image) = drawing.await else { return };
            let _ = state.update(cx, |state, cx| {
                state.sharp.retain(|_, image| image.is_none());
                state.sharp.insert(key, Some(image));
                cx.notify();
            });
        })
        .detach();
    });
}

/// − 100 % +
fn zoom_tools(state: &Entity<DiagramState>, place: Place, natural: Natural, cx: &App) -> Div {
    let st = state.read(cx);
    let zoom = st.frame(place).and_then(|frame| frame.zoom);
    let label: SharedString = match (place, zoom) {
        (_, Some(zoom)) => zoom::percent(zoom).into(),
        (Place::Chat, None) => "Fit".into(),
        (Place::Window, None) => zoom::percent(st.fit(place, natural)).into(),
    };
    let step = |id: &'static str, icon: IconName, factor: f32, tip: &'static str| {
        let state = state.clone();
        tool_button(id, cx)
            .tooltip(ui::tooltip(tip))
            .child(ui::icon(icon, 13.0, colors(cx).secondary))
            .on_click(move |_, _, cx| {
                state.update(cx, |state, cx| {
                    state.zoom_by(place, factor, None, natural);
                    cx.notify();
                })
            })
    };
    let fit = {
        let state = state.clone();
        tool_button("fit", cx)
            .min_w(px(44.0))
            .text_size(crate::theme::tokens::scaled(12.0))
            .font_family(crate::theme::tokens::FONT)
            .text_color(colors(cx).secondary)
            .tooltip(ui::tooltip("Fit"))
            .child(label)
            .on_click(move |_, _, cx| {
                state.update(cx, |state, cx| {
                    state.fit_again(place);
                    cx.notify();
                })
            })
    };
    tool_bar(cx)
        .child(step("zoom-out", IconName::Minus, 1.0 / zoom::STEP, "Zoom out"))
        .child(fit)
        .child(step("zoom-in", IconName::Plus, zoom::STEP, "Zoom in · pinch or ⌘ scroll"))
}

fn tool_button(id: &'static str, cx: &App) -> Stateful<Div> {
    let (hovered, pressed) = (colors(cx).line, colors(cx).off);
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(18.0))
        .min_w(px(18.0))
        .px(px(3.0))
        .rounded(px(5.0))
        .cursor_pointer()
        .hover(move |button| button.bg(hovered))
        .active(move |button| button.bg(pressed))
        // Not the start of a drag or a text selection.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

/// The diagram over the whole window, to look at it closely.
fn large_view(
    state: &Entity<DiagramState>,
    shown: &Shown,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let natural = shown.natural(window);
    let size = window.viewport_size();
    let room = (
        f32::from(size.width) - 2.0 * (MARGIN + PADDING),
        f32::from(size.height) - 2.0 * (MARGIN + PADDING) - HEADER,
    );
    state.update(cx, |state, _| state.room = room);
    let colors = colors(cx).clone();
    let frame = frame(state, Place::Window, shown, natural, window, cx);
    let close = {
        let state = state.clone();
        tool_button("close-large", cx)
            .tooltip(ui::tooltip("Close (Esc)"))
            .child(ui::icon(IconName::Close, 13.0, colors.secondary))
            .on_click(move |_, _, cx| close_large(&state, cx))
    };
    let header = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_between()
        .h(px(HEADER))
        .px(px(12.0))
        .border_b_1()
        .border_color(colors.line)
        .child(div().text_ui().text_color(colors.soft).child(shown.title.clone()))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .children(shown.file.clone().map(|file| open_in_app(file, cx)))
                .child(zoom_tools(state, Place::Window, natural, cx))
                .child(close),
        );
    let (escape, keys, outside) = (state.clone(), state.clone(), state.clone());
    let card = div()
        .id("large-diagram")
        .track_focus(&state.read(cx).focus)
        .flex()
        .flex_col()
        .size_full()
        .rounded(radius::GROUP)
        .border_1()
        .border_color(colors.line)
        .bg(colors.sheet)
        .shadow(high_shadow())
        .overflow_hidden()
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        // Esc is the Stop shortcut. Here it only closes the view.
        .on_action(move |action: &Run, _, cx| match action.0 {
            UserAction::Stop => close_large(&escape, cx),
            _ => cx.propagate(),
        })
        .on_key_down(move |event: &KeyDownEvent, _, cx| on_key(&keys, event, natural, cx))
        .child(header)
        .child(frame);
    let scrim = div()
        .id("large-diagram-scrim")
        .w(size.width)
        .h(size.height)
        .p(px(MARGIN))
        .bg(black().opacity(0.45))
        .occlude()
        .on_mouse_down(MouseButton::Left, move |_, _, cx| close_large(&outside, cx))
        .child(card);
    let place = anchored().position_mode(AnchoredPositionMode::Window).position(point(px(0.0), px(0.0)));
    deferred(place.child(scrim)).with_priority(2)
}

/// + − 0 and the arrows in the large view.
fn on_key(state: &Entity<DiagramState>, event: &KeyDownEvent, natural: Natural, cx: &mut App) {
    let step = px(ARROW_STEP);
    let mut handled = true;
    state.update(cx, |state, cx| {
        let place = Place::Window;
        match event.keystroke.key.as_str() {
            "=" | "+" => state.zoom_by(place, zoom::STEP, None, natural),
            "-" => state.zoom_by(place, 1.0 / zoom::STEP, None, natural),
            "0" => state.fit_again(place),
            "left" => state.move_by(place, point(step, px(0.0))),
            "right" => state.move_by(place, point(-step, px(0.0))),
            "up" => state.move_by(place, point(px(0.0), step)),
            "down" => state.move_by(place, point(px(0.0), -step)),
            _ => handled = false,
        }
        cx.notify();
    });
    if handled {
        cx.stop_propagation();
    }
}

fn close_large(state: &Entity<DiagramState>, cx: &mut App) {
    state.update(cx, |state, cx| {
        state.window = None;
        // The chat needs no sharper picture while it fits.
        if state.chat.zoom.is_none() {
            state.sharp.clear();
        }
        cx.notify();
    });
}

/// Opens a file of the large view in the app of the system.
fn open_in_app(file: PathBuf, cx: &App) -> Stateful<Div> {
    text_button("open-in-app", "Open in app", cx).on_click(move |_, _, cx| cx.open_with_system(&file))
}

/// The pill that holds the buttons.
fn tool_bar(cx: &App) -> Div {
    div().flex().items_center().gap(px(2.0)).p(px(2.0)).rounded(px(7.0)).bg(colors(cx).fill)
}

/// Code ⇄, Copy SVG, Copy PNG, Save… and ⤢, and while the diagram is zoomed, − 100 % +.
fn chat_toolbar(state: &Entity<DiagramState>, diagram: &Diagram, natural: Natural, cx: &App) -> Div {
    let st = state.read(cx);
    let flip = if st.shows_code { "Drawing ⇄" } else { "Code ⇄" };
    let toggle = {
        let state = state.clone();
        text_button("code", flip, cx)
            .debug_selector(|| "diagram-code".into())
            .tooltip(ui::tooltip("Show the source or the drawing"))
            .on_click(move |_, _, cx| {
                state.update(cx, |state, cx| {
                    state.shows_code = !state.shows_code;
                    state.fit_again(Place::Chat);
                    cx.notify();
                })
            })
    };
    let action = |id: &'static str, label: &'static str, run: fn(&Diagram, bool, &mut App)| {
        let (state, diagram) = (state.clone(), diagram.clone());
        let label = if st.copied == Some(id) { "Copied" } else { label };
        text_button(id, label, cx).on_click(move |_, _, cx| {
            run(&diagram, cx.global::<Theme>().is_dark, cx);
            if id != "save" {
                show_copied(&state, id, cx);
            }
        })
    };
    let zoom_tools = st.chat.zoom.is_some().then(|| zoom_tools(state, Place::Chat, natural, cx));
    let tools = tool_bar(cx)
        .child(toggle)
        .child(action("copy-svg", "Copy SVG", export::copy_svg))
        .child(action("copy-png", "Copy PNG", export::copy_png))
        .child(action("save", "Save…", export::save))
        .child(open_button(state, cx));
    div().flex().items_center().gap(px(6.0)).children(zoom_tools).child(tools)
}

fn show_copied(state: &Entity<DiagramState>, id: &'static str, cx: &mut App) {
    state.update(cx, |state, cx| {
        state.copied = Some(id);
        cx.notify();
        cx.spawn(async move |state, cx| {
            cx.background_executor().timer(COPIED_TIME).await;
            let _ = state.update(cx, |state, cx| {
                if state.copied == Some(id) {
                    state.copied = None;
                    cx.notify();
                }
            });
        })
        .detach();
    });
}

fn text_button(id: &'static str, label: &'static str, cx: &App) -> Stateful<Div> {
    tool_button(id, cx)
        .h(px(20.0))
        .px(px(6.0))
        .text_size(scaled(12.0))
        .text_color(colors(cx).secondary)
        .child(label)
}
