//! The processes that the agent started in the background in the current session, such as a server.

use codez_backend::domain::BackgroundProcess;
use gpui_kit::Context;

use super::AppState;

/// The background processes of one session, as of the last look.
#[derive(Default)]
pub struct BackgroundList {
    session: Option<String>,
    processes: Vec<BackgroundProcess>,
}

impl AppState {
    /// Those of the current session.
    pub fn background(&self) -> &[BackgroundProcess] {
        match self.background.session == self.current {
            true => &self.background.processes,
            false => &[],
        }
    }

    /// Asks the backend again, off the window's thread, and redraws if something changed. Called once a
    /// second.
    pub(super) fn refresh_background(&self, cx: &mut Context<Self>) {
        let Some(session) = self.current.clone() else { return };
        let id = session.clone();
        let read = self.bridge.run(cx, move |backend| backend.background_processes(&id));
        cx.spawn(async move |app, cx| {
            let processes = read.await;
            let _ = app.update(cx, |app, cx| {
                let session = Some(session);
                let is_same = app.background.session == session && app.background.processes == processes;
                if app.current == session && !is_same {
                    app.background = BackgroundList { session, processes };
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn stop_background(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some(session) = &self.current else { return };
        if let Err(error) = self.bridge.backend().stop_background_process(session, id) {
            self.toast(format!("{error:#}"), cx);
        }
        self.refresh_background(cx);
    }
}
