//! What the menu of a session does: rename, pin, duplicate, copy, archive and delete.

use codez_backend::domain::SessionInfo;
use gpui_kit::{ClipboardItem, Context, Pixels, Point};

use super::{AppEvent, AppState, Route, Status};

/// What is open for one session. Only one at a time.
#[derive(Debug, Clone, PartialEq)]
pub enum SessionPopup {
    /// The menu, with its top left corner at `place`.
    Menu { id: String, place: Point<Pixels> },
    /// The name field, in the sidebar.
    Rename { id: String },
    /// The question before it is deleted.
    Delete { id: String },
}

impl AppState {
    pub fn session_info(&self, id: &str) -> Option<&SessionInfo> {
        self.sessions.iter().find(|session| session.id == id)
    }

    pub fn is_working(&self, id: &str) -> bool {
        matches!(self.status(id), Status::Working { .. })
    }

    // ---- What is open ----

    pub fn open_popup(&mut self, popup: SessionPopup, cx: &mut Context<Self>) {
        self.popup = Some(popup);
        cx.notify();
    }

    pub fn close_popup(&mut self, cx: &mut Context<Self>) {
        if self.popup.take().is_some() {
            cx.emit(AppEvent::FocusComposer);
            cx.notify();
        }
    }

    /// Opens the name field of the session on screen.
    pub(super) fn rename_current(&mut self, cx: &mut Context<Self>) {
        if self.route != Route::Settings
            && let Some(id) = self.current.clone()
        {
            self.open_popup(SessionPopup::Rename { id }, cx);
        }
    }

    pub fn ask_to_delete(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.refuse_while_working(id, cx) {
            self.open_popup(SessionPopup::Delete { id: id.into() }, cx);
        }
    }

    // ---- What it does ----

    /// An empty title keeps the old one.
    pub fn rename_session(&mut self, id: &str, title: &str, cx: &mut Context<Self>) {
        let title = title.trim();
        if title.is_empty() || self.session_info(id).is_none_or(|session| session.title == title) {
            return;
        }
        match self.bridge.backend().rename_session(id, title) {
            Ok(()) => self.edit_info(id, |info| info.title = title.into()),
            Err(error) => self.toast(format!("The session could not be renamed: {error:#}"), cx),
        }
        cx.notify();
    }

    pub fn pin_session(&mut self, id: &str, is_pinned: bool, cx: &mut Context<Self>) {
        match self.bridge.backend().pin_session(id, is_pinned) {
            Ok(()) => self.edit_info(id, |info| info.is_pinned = is_pinned),
            Err(error) => self.toast(format!("The session could not be pinned: {error:#}"), cx),
        }
        cx.notify();
    }

    /// Moves a session out of the list. Nothing is lost.
    pub fn archive_session(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.refuse_while_working(id, cx) {
            return;
        }
        match self.bridge.backend().archive_session(id, true) {
            Ok(()) => {
                self.leave_session(id, cx);
                self.edit_info(id, |info| info.is_archived = true);
                self.add_toast("Session archived".into(), false, Some(id.into()), cx);
            }
            Err(error) => self.toast(format!("The session could not be archived: {error:#}"), cx),
        }
    }

    pub fn bring_back_session(&mut self, id: &str, cx: &mut Context<Self>) {
        match self.bridge.backend().archive_session(id, false) {
            Ok(()) => self.edit_info(id, |info| info.is_archived = false),
            Err(error) => self.toast(format!("The session could not be brought back: {error:#}"), cx),
        }
        cx.notify();
    }

    /// Makes a copy and opens it.
    pub fn duplicate_session(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.refuse_while_working(id, cx) {
            return;
        }
        let id = id.to_owned();
        let copied = self.bridge.run(cx, move |backend| backend.duplicate_session(&id));
        cx.spawn(async move |app, cx| {
            let copied = copied.await;
            let _ = app.update(cx, |app, cx| match copied {
                Ok(copy) => {
                    let id = copy.id.clone();
                    app.sessions.insert(0, copy);
                    app.open_session(&id, cx);
                }
                Err(error) => app.toast(format!("The session could not be duplicated: {error:#}"), cx),
            });
        })
        .detach();
    }

    pub fn copy_transcript(&mut self, id: &str, cx: &mut Context<Self>) {
        let id = id.to_owned();
        let text = self.bridge.run(cx, move |backend| backend.session_as_markdown(&id));
        cx.spawn(async move |app, cx| {
            let text = text.await;
            let _ = app.update(cx, |app, cx| match text {
                Ok(text) => {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                    app.toast_success("Transcript copied", cx);
                }
                Err(error) => app.toast(format!("The transcript could not be copied: {error:#}"), cx),
            });
        })
        .detach();
    }

    pub fn show_session_folder(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(folder) = self.session_info(id).map(|session| session.folder.clone()) else { return };
        match folder.is_dir() {
            true => cx.open_with_system(&folder),
            false => self.toast(format!("{} is gone", folder.display()), cx),
        }
    }

    /// Opens the file that holds what the AI sees, in the user's editor. The backend takes in what
    /// is changed there.
    pub fn open_transcript_file(&mut self, cx: &mut Context<Self>) {
        let Some(id) = &self.current else { return };
        let file = self.home.join("sessions").join(id).join("transcript.json");
        match file.is_file() {
            true => cx.open_with_system(&file),
            false => self.toast("This session has no transcript yet", cx),
        }
    }

    pub fn delete_session(&mut self, id: &str, cx: &mut Context<Self>) {
        self.close_popup(cx);
        if self.refuse_while_working(id, cx) {
            return;
        }
        let id = id.to_owned();
        let deleted = self.bridge.run(cx, {
            let id = id.clone();
            move |backend| backend.delete_session(&id)
        });
        cx.spawn(async move |app, cx| {
            let deleted = deleted.await;
            let _ = app.update(cx, |app, cx| match deleted {
                Ok(()) => {
                    app.leave_session(&id, cx);
                    app.sessions.retain(|session| session.id != id);
                    app.open.remove(&id);
                    app.toast("Session deleted", cx);
                }
                Err(error) => app.toast(format!("The session could not be deleted: {error:#}"), cx),
            });
        })
        .detach();
    }

    /// Shows Home if this session is on screen. Home keeps its folder.
    pub(super) fn leave_session(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.current.as_deref() != Some(id) {
            return;
        }
        match self.route {
            Route::Session | Route::Transcript => self.new_session(cx),
            _ => self.current = None,
        }
    }

    fn refuse_while_working(&mut self, id: &str, cx: &mut Context<Self>) -> bool {
        let is_working = self.is_working(id);
        if is_working {
            self.toast("This session is working. Stop it first.", cx);
        }
        is_working
    }
}
