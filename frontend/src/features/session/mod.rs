//! Stories F4, F6 and F7: the session on screen, or Home.

mod attach_box;
pub mod attachments;
mod chat;
mod check;
mod command_rows;
mod composer;
pub mod context;
pub mod controls;
mod diagram;
mod endings;
mod find;
pub mod follow_ups;
pub mod hints;
pub mod home;
mod message;
mod pictures;
pub mod plain_words;
pub mod recall;
mod shell;
pub mod state;
mod thinking;
mod tiles;
pub mod view;
pub mod words;

use gpui_kit::{AnyView, Context, Entity, Window, div, prelude::*};

use crate::app::AppState;
use composer::Composer;
use home::Home;
use view::SessionPage;

pub struct SessionView {
    app: Entity<AppState>,
    home: Entity<Home>,
    pub page: Entity<SessionPage>,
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
            page: cx.new(|cx| SessionPage::new(app.clone(), composer, window, cx)),
            app,
        }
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
