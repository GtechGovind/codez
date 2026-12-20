//! Stories F4, F6 and F7: the session on screen, or Home.

mod attach_box;
pub mod attachments;
mod chat;
mod check;
mod code_block;
mod command_rows;
mod composer;
pub mod context;
pub mod controls;
mod diagram;
mod diff;
mod endings;
mod find;
pub mod follow_ups;
pub mod hints;
pub mod home;
mod links;
mod math;
mod message;
mod pictures;
pub mod pipeline;
pub mod plain_words;
mod plan_card;
mod question_card;
pub mod recall;
mod shell;
pub mod state;
mod thinking;
mod tiles;
pub mod view;
pub mod words;

use std::path::PathBuf;

use gpui_kit::{AnyView, App, Context, Entity, Window, div, prelude::*};

use crate::app::AppState;
use composer::Composer;
use home::Home;
use view::SessionPage;

pub struct SessionView {
    app: Entity<AppState>,
    home: Entity<Home>,
    pub page: Entity<SessionPage>,
    composer: Entity<Composer>,
}

impl SessionView {
    /// `model_picker` is shown above the model pill while it is open.
    pub fn new(
        app: Entity<AppState>,
        model_picker: AnyView,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&app, |_, _, cx| cx.notify()).detach();
        // One composer for both, so that the first message of a session is not lost on the way.
        let composer = cx.new(|cx| Composer::new(app.clone(), model_picker, window, cx));
        Self {
            home: cx.new(|cx| Home::new(app.clone(), composer.clone(), window, cx)),
            page: cx.new(|cx| SessionPage::new(app.clone(), composer.clone(), window, cx)),
            composer,
            app,
        }
    }

    /// Files dropped anywhere on the window, also on the sidebar, go to the message box.
    pub fn add_dropped(view: &Entity<Self>, paths: Vec<PathBuf>, window: &mut Window, cx: &mut App) {
        let composer = view.read(cx).composer.clone();
        composer.update(cx, |composer, cx| composer.add_paths(paths, window, cx));
    }
}

impl Render for SessionView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = div().size_full();
        match self.app.read(cx).current {
            None => page.child(self.home.clone()),
            Some(_) => page.child(self.page.clone()),
        }
    }
}
