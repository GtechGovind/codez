use std::rc::Rc;

use gpui_kit::{
    AnyElement, App, ClickEvent, Div, ElementId, FocusHandle, FontWeight, IntoElement, MouseButton,
    MouseDownEvent, SharedString, Stateful, Window, div, prelude::*, px, transparent_black, white,
};

use super::{IconName, icon};
use crate::theme::{TextStyles, colors, mix, motion, radius, tokens::ring};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonStyle {
    /// The one main action of a screen.
    Primary,
    Secondary,
    Link,
    /// Deletes or stops something.
    Danger,
    /// No border, filled when hovered.
    Quiet,
}

type OnClick = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// A pill-shaped button.
#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: SharedString,
    style: ButtonStyle,
    icon: Option<IconName>,
    is_small: bool,
    is_disabled: bool,
    suffix: Option<AnyElement>,
    focus: Option<FocusHandle>,
    on_click: Option<OnClick>,
}

impl Button {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, style: ButtonStyle) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            style,
            icon: None,
            is_small: false,
            is_disabled: false,
            suffix: None,
            focus: None,
            on_click: None,
        }
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// For dense rows.
    pub fn small(mut self) -> Self {
        self.is_small = true;
        self
    }

    pub fn disabled(mut self, is_disabled: bool) -> Self {
        self.is_disabled = is_disabled;
        self
    }

    /// Something behind the label.
    pub fn suffix(mut self, suffix: impl IntoElement) -> Self {
        self.suffix = Some(suffix.into_any_element());
        self
    }

    /// For a dialog: Tab goes to this button, and Enter presses it.
    pub fn focus(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }

    pub fn on_click(mut self, on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(on_click));
        self
    }
}

impl RenderOnce for Button {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let is_hovered = window.use_keyed_state((self.id.clone(), "hover"), cx, |_, _| false);
        let hover = if *is_hovered.read(cx) && !self.is_disabled { 1.0 } else { 0.0 };
        let hover = motion::glide((self.id.clone(), "fill"), hover, motion::QUICK, window, cx);
        let colors = colors(cx);
        let none = transparent_black();
        let (background, text, border) = match self.style {
            ButtonStyle::Primary => (colors.ink, colors.on_ink, none),
            ButtonStyle::Secondary => (colors.card, colors.ink, colors.line),
            ButtonStyle::Danger => (colors.stop, white(), none),
            ButtonStyle::Link => (none, colors.accent, none),
            ButtonStyle::Quiet => (none, colors.ink, none),
        };
        // GPUI cannot scale a button, so a press changes its colour instead.
        let (hovered, pressed) = match self.style {
            ButtonStyle::Primary | ButtonStyle::Danger => {
                (background.opacity(0.88), background.opacity(0.76))
            }
            ButtonStyle::Secondary | ButtonStyle::Quiet => (colors.fill, colors.line),
            ButtonStyle::Link => (none, none),
        };
        let is_link = self.style == ButtonStyle::Link;
        // Black that fades in would make a button without a fill darker on the way.
        let resting = if background == none { hovered.opacity(0.0) } else { background };
        let background = mix(resting, hovered, hover);
        let (height, padding) = match (self.style, self.is_small) {
            (ButtonStyle::Link, _) => (px(28.0), px(2.0)),
            (_, true) => (px(30.0), px(13.0)),
            (_, false) => (px(34.0), px(16.0)),
        };
        div()
            .id(self.id)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .gap(px(6.0))
            .h(height)
            .px(padding)
            .rounded(radius::PILL)
            .border_1()
            .border_color(border)
            .bg(background)
            .text_color(text)
            .font_weight(FontWeight::MEDIUM)
            .whitespace_nowrap()
            .map(|button| if self.is_small { button.text_caption() } else { button.text_ui() })
            .children(self.icon.map(|name| icon(name, 14.0, text)))
            .child(self.label)
            .children(self.suffix)
            .when(is_link, |button| button.opacity(1.0 - 0.2 * hover))
            .when_some(self.focus, |button, focus| {
                let around = ring(colors.accent.opacity(0.3), 3.0);
                button
                    .track_focus(&focus)
                    .tab_index(0)
                    .focus(|button| button.border_color(colors.accent))
                    .focus_visible(move |button| button.shadow(vec![around]))
            })
            .map(|button| match self.on_click {
                _ if self.is_disabled => button.opacity(0.45),
                Some(on_click) => button
                    .cursor_pointer()
                    .on_hover(move |is_over, _, cx| {
                        is_hovered.update(cx, |is_hovered, cx| {
                            *is_hovered = *is_over;
                            cx.notify();
                        });
                    })
                    .active(move |button| if is_link { button.opacity(0.6) } else { button.bg(pressed) })
                    .on_mouse_down(MouseButton::Left, take_press)
                    .on_click(move |event, window, cx| on_click(event, window, cx)),
                None => button,
            })
    }
}

/// For what can be clicked near the top of the window: a press on it does not move the window, and a
/// double click does not zoom it. See [`crate::title_bar::drag_area`].
pub fn take_press(_: &MouseDownEvent, window: &mut Window, _: &mut App) {
    window.prevent_default();
}

/// A button with only an icon. Add `on_click` and a tooltip to it.
pub fn round_button(id: impl Into<ElementId>, name: IconName, cx: &App) -> Stateful<Div> {
    icon_button(id, icon(name, 16.0, colors(cx).ink), cx)
}

/// The same with an icon of another size or colour.
pub fn icon_button(id: impl Into<ElementId>, icon: impl IntoElement, cx: &App) -> Stateful<Div> {
    let (hovered, pressed) = (colors(cx).fill, colors(cx).line);
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(32.0))
        .rounded(radius::ROW)
        .cursor_pointer()
        .hover(move |button| button.bg(hovered))
        .active(move |button| button.bg(pressed))
        .on_mouse_down(MouseButton::Left, take_press)
        .child(icon)
}
