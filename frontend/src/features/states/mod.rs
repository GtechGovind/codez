//! Story F13: say what to do when something is missing or wrong.

pub mod state;

use std::{path::Path, time::Instant};

use gpui_kit::{
    AnimationExt, AnyElement, App, Context, Div, Entity, HighlightStyle, Hsla, SharedString, StyledText,
    Window, div, prelude::*, px,
};

use crate::{
    app::{AppState, Overlay, Route},
    ollama,
    theme::{
        TextStyles, colors, motion, radius,
        tokens::{CODE_FONT, scaled},
    },
    ui::{self, Button, ButtonStyle, IconName},
};
use state::{Problem, SKELETON_DELAY};

pub struct StateView {
    app: Entity<AppState>,
    /// "Try again" was pressed, and there is no answer yet: how many checks had answered then.
    is_checking: Option<u64>,
}

impl StateView {
    pub fn new(app: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&app, |view, _, cx| {
            // Any other change, such as a toast, is not the answer.
            let checks_done = view.app.read(cx).checks_done;
            view.is_checking = view.is_checking.filter(|before| *before == checks_done);
            view.redraw_for_skeleton(cx);
            cx.notify();
        })
        .detach();
        // The user may have moved the folder elsewhere, or back.
        cx.observe_window_activation(window, |view, _, cx| view.redraw_window(cx)).detach();
        Self { app, is_checking: None }
    }

    /// Whether this is shown in the place of the session.
    pub fn is_needed(app: &AppState) -> bool {
        Problem::of(app, Instant::now()).is_some()
    }

    /// The workspace decides whether this view is shown, so it has to draw again too.
    fn redraw_window(&self, cx: &mut Context<Self>) {
        self.app.update(cx, |_, cx| cx.notify());
    }

    /// Nothing else happens at the moment the skeleton has to appear.
    fn redraw_for_skeleton(&self, cx: &mut Context<Self>) {
        let since = self.app.read(cx).loading_since;
        let Some(wait) = since.and_then(|since| SKELETON_DELAY.checked_sub(since.elapsed())) else { return };
        cx.spawn(async move |view, cx| {
            cx.background_executor().timer(wait).await;
            let _ = view.update(cx, |view, cx| view.redraw_window(cx));
        })
        .detach();
    }

    fn no_model(&self, cx: &App) -> Div {
        let app = self.app.clone();
        let add_key = Button::new("add-key", "Add a key", ButtonStyle::Primary)
            .on_click(move |_, _, cx| app.update(cx, |app, cx| app.show(Route::Settings, cx)));
        let tile = tile(IconName::Key, colors(cx).working, colors(cx).working_fill);
        let text = "Add a key for Claude, GPT or Gemini, or use Ollama for free on this computer.";
        card(tile, "Connect a model to begin", text, vec![add_key.into_any_element()], cx)
    }

    fn ollama_down(&self, cx: &mut Context<Self>) -> Div {
        let label = if self.is_checking.is_some() { "Checking…" } else { "Try again" };
        let try_again = Button::new("try-again", label, ButtonStyle::Secondary)
            .disabled(self.is_checking.is_some())
            .on_click(cx.listener(|view, _, _, cx| {
                view.is_checking = Some(view.app.read(cx).checks_done);
                view.app.update(cx, |app, cx| app.check_providers(cx));
                cx.notify();
            }));
        let app = self.app.clone();
        let other_model =
            Button::new("other-model", "Use another model", ButtonStyle::Link).on_click(move |_, _, cx| {
                app.update(cx, |app, cx| app.toggle_overlay(Overlay::ModelPicker, cx));
            });
        let tile = tile(IconName::Server, colors(cx).ink, colors(cx).fill);
        let actions = vec![try_again.into_any_element(), other_model.into_any_element()];
        let address = self.app.read(cx).ollama_address.clone();
        let text = ollama_text(address.as_deref().unwrap_or(ollama::ADDRESS));
        card(tile, "Ollama isn't answering", text, actions, cx)
    }

    fn folder_gone(&self, folder: &Path, cx: &App) -> Div {
        let app = self.app.clone();
        let choose = Button::new("choose-folder", "Choose another folder", ButtonStyle::Secondary)
            .on_click(move |_, _, cx| app.update(cx, |app, cx| app.choose_folder(cx)));
        let tile = tile(IconName::FolderX, colors(cx).ink, colors(cx).fill);
        let text = "You can still read its sessions. To start a new one, choose a folder that is there.";
        let actions = vec![choose.into_any_element()];
        card(tile, format!("{} is gone", folder.display()), text, actions, cx)
    }
}

/// `address` is where Ollama answered the last time.
fn ollama_text(address: &str) -> StyledText {
    let before = "Nothing at ";
    let place = before.len()..before.len() + address.len();
    // Only a part with its own highlight can have its own font.
    StyledText::new(format!("{before}{address}. Start Ollama, then try again."))
        .with_highlights([(place.clone(), HighlightStyle::default())])
        .with_font_family_overrides([(place, CODE_FONT.into())])
}

fn tile(icon: IconName, color: Hsla, background: Hsla) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(48.0))
        .rounded(radius::GROUP)
        .bg(background)
        .child(ui::icon(icon, 22.0, color))
}

/// What happened, and the way on.
fn card(
    tile: Div,
    title: impl Into<SharedString>,
    text: impl IntoElement,
    actions: Vec<AnyElement>,
    cx: &App,
) -> Div {
    let title = div().mt(px(14.0)).max_w(px(480.0)).text_heading().text_center().child(title.into());
    let text = div()
        .mt(px(10.0))
        .max_w(px(340.0))
        .text_size(scaled(14.0))
        .line_height(scaled(21.0))
        .text_center()
        .text_color(colors(cx).soft)
        .child(text);
    div()
        .flex()
        .flex_col()
        .size_full()
        .items_center()
        .justify_center()
        .p(px(24.0))
        .child(tile)
        .child(title)
        .child(text)
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_center()
                .gap(px(12.0))
                .mt(px(18.0))
                .children(actions),
        )
}

/// A message and its reply, in the places where the session shows them.
fn skeleton(cx: &App) -> Div {
    let line = |index: usize, width: f32| ui::skeleton_line(("skeleton", index), px(width), cx);
    let reply = [(1, 460.0), (2, 520.0), (3, 380.0), (4, 240.0)];
    let column = div()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .w_full()
        .max_w(px(680.0))
        .child(div().flex().justify_end().mb(px(18.0)).child(line(0, 260.0)))
        .children(reply.map(|(index, width)| line(index, width)));
    div().flex().justify_center().size_full().px(px(24.0)).pt(px(72.0)).child(column)
}

impl Render for StateView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (id, page) = match Problem::of(self.app.read(cx), Instant::now()) {
            Some(Problem::Loading) => ("loading", skeleton(cx)),
            Some(Problem::NoModel) => ("no-model", self.no_model(cx)),
            Some(Problem::OllamaDown) => ("ollama-down", self.ollama_down(cx)),
            Some(Problem::FolderGone(folder)) => ("folder-gone", self.folder_gone(&folder, cx)),
            None => ("nothing", div()),
        };
        page.with_animation(id, motion::standard(), |page, t| page.opacity(t))
    }
}
