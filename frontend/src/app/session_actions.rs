//! What the menu of a session does: rename, pin, duplicate, copy, archive and delete.

use codez_backend::{domain::SessionInfo, run::BeforeRun};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gpui_kit::{Bounds, ClipboardItem, Context, Pixels, Point, point, px};

use super::{AppEvent, AppState, Route, Status, title_of};
use crate::features::sidebar::selection::Selection;

/// What is open for one session. Only one at a time.
#[derive(Debug, Clone, PartialEq)]
pub enum SessionPopup {
    /// The menu, with its top left corner at `place`.
    Menu { id: String, place: Point<Pixels> },
    /// The name field, in the sidebar.
    Rename { id: String },
    /// The question before it is deleted.
    Delete { id: String },
    /// The question before the chats picked in the sidebar are deleted.
    DeleteSelected,
}

/// A session's id, and where its row was drawn.
pub type NotedRow = (String, Bounds<Pixels>);

/// Where the menu opens from the keyboard. The views note where they drew what it opens at.
#[derive(Clone, Default)]
pub struct MenuPlaces {
    /// The row of the open session in the sidebar, while it is on screen.
    pub row: Rc<RefCell<Option<NotedRow>>>,
    /// The title in the header of the session page.
    pub title: Rc<Cell<Option<Bounds<Pixels>>>>,
}

/// How a click picks chats in the sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    /// ⌘/Ctrl-click, or any click while picking: adds the chat or takes it out.
    Toggle,
    /// Shift-click: every chat from the last clicked one to this one.
    Range,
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

    /// Opens the menu of the session on screen, below its row in the sidebar, or else below its title.
    pub(super) fn open_current_menu(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.current.clone().filter(|_| self.route == Route::Session) else { return };
        if matches!(&self.popup, Some(SessionPopup::Menu { id: open, .. }) if *open == id) {
            return self.close_popup(cx);
        }
        let row =
            self.menu_places.row.borrow().as_ref().filter(|(row, _)| *row == id).map(|(_, bounds)| *bounds);
        let place = match (row, self.menu_places.title.get()) {
            (Some(row), _) => point(row.left() + px(8.0), row.bottom() + px(2.0)),
            (None, Some(title)) => point(title.left(), title.bottom() + px(4.0)),
            (None, None) => point(px(16.0), px(48.0)),
        };
        self.open_popup(SessionPopup::Menu { id, place }, cx);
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

    /// Moves a session out of the list, with its subchats, as a delete takes them too. Nothing is lost.
    pub fn archive_session(&mut self, id: &str, cx: &mut Context<Self>) {
        let ids = self.with_subchats(id);
        if ids.iter().any(|id| self.refuse_while_working(id, cx)) {
            return;
        }
        let archived = self.set_archived(&ids, true);
        // Also those archived before one failed: they are out of the list.
        for id in &ids {
            if self.session_info(id).is_some_and(|session| session.is_archived) {
                self.leave_session(id, cx);
            }
        }
        match archived {
            Ok(()) => self.add_toast("Session archived".into(), false, Some(id.into()), cx),
            Err(error) => self.toast(format!("The session could not be archived: {error:#}"), cx),
        }
    }

    /// Brings back a session from the archive, with its subchats.
    pub fn bring_back_session(&mut self, id: &str, cx: &mut Context<Self>) {
        let ids = self.with_subchats(id);
        if let Err(error) = self.set_archived(&ids, false) {
            self.toast(format!("The session could not be brought back: {error:#}"), cx);
        }
        cx.notify();
    }

    /// The session and the subchats it started.
    fn with_subchats(&self, id: &str) -> Vec<String> {
        let subchats = self.sessions.iter().filter(|session| session.parent.as_deref() == Some(id));
        std::iter::once(id.to_owned()).chain(subchats.map(|session| session.id.clone())).collect()
    }

    /// Archives or brings back each session, and shows those that the backend has changed.
    fn set_archived(&mut self, ids: &[String], is_archived: bool) -> anyhow::Result<()> {
        for id in ids {
            self.bridge.backend().archive_session(id, is_archived)?;
            self.edit_info(id, |info| info.is_archived = is_archived);
        }
        Ok(())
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
                    app.changed_list();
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
                    app.forget_deleted(&id, cx);
                    app.toast_success("Session deleted", cx);
                }
                Err(error) => app.toast(format!("The session could not be deleted: {error:#}"), cx),
            });
        })
        .detach();
    }

    /// Takes a deleted session out of the list, with its subchats, which are deleted with it.
    fn forget_deleted(&mut self, id: &str, cx: &mut Context<Self>) {
        let is_gone = |session: &SessionInfo| session.id == id || session.parent.as_deref() == Some(id);
        let gone: Vec<String> = self
            .sessions
            .iter()
            .filter(|session| is_gone(session))
            .map(|session| session.id.clone())
            .collect();
        for gone in &gone {
            self.leave_session(gone, cx);
            self.open.remove(gone);
        }
        self.sessions.retain(|session| !is_gone(session));
        self.changed_list();
        cx.notify();
    }

    // ---- Several chats at once ----

    /// Starts picking chats with this one, as the menu's "Select…" does.
    pub fn start_selection(&mut self, id: &str, cx: &mut Context<Self>) {
        self.selection = None;
        self.select_session(id, Pick::Toggle, cx);
    }

    /// Picks a chat, or takes it out. A chat of the other list, the folders or the archive, starts anew.
    pub fn select_session(&mut self, id: &str, pick: Pick, cx: &mut Context<Self>) {
        let Some(in_archive) = self.session_info(id).map(|session| session.is_archived) else { return };
        let mut selection = match self.selection.take() {
            Some(selection) if selection.in_archive == in_archive => selection,
            _ => Selection::new(in_archive),
        };
        let left_out = match pick {
            Pick::Toggle => {
                usize::from(selection.toggle(id, &self.sessions, |id| self.is_working(id)).is_err())
            }
            Pick::Range => selection.extend_to(id, &self.sessions, |id| self.is_working(id)),
        };
        self.keep_selection(selection, cx);
        self.say_left_out(left_out, cx);
    }

    /// ⌘A: every chat of the folder of the last clicked chat.
    pub fn select_all_in_folder(&mut self, cx: &mut Context<Self>) {
        let Some(mut selection) = self.selection.take() else { return };
        let left_out = selection.select_all(&self.sessions, |id| self.is_working(id));
        self.keep_selection(selection, cx);
        self.say_left_out(left_out, cx);
    }

    /// Picking ends once nothing is picked.
    fn keep_selection(&mut self, selection: Selection, cx: &mut Context<Self>) {
        let is_empty = selection.is_empty(&self.sessions);
        self.selection = (!is_empty).then_some(selection);
        if is_empty {
            cx.emit(AppEvent::FocusComposer);
        }
        cx.notify();
    }

    fn say_left_out(&mut self, left_out: usize, cx: &mut Context<Self>) {
        match left_out {
            0 => {}
            1 => self.toast("This chat is working. Stop it first to select it.", cx),
            count => self.toast(format!("{count} chats are working, so they were not selected."), cx),
        }
    }

    pub fn end_selection(&mut self, cx: &mut Context<Self>) {
        if self.selection.take().is_some() {
            if self.popup == Some(SessionPopup::DeleteSelected) {
                self.popup = None;
            }
            cx.emit(AppEvent::FocusComposer);
            cx.notify();
        }
    }

    /// Archives the picked chats at once, or brings them back in the Archived list. The toast can undo it.
    pub fn archive_selected(&mut self, cx: &mut Context<Self>) {
        let Some(selection) = self.selection.take() else { return };
        let is_archived = !selection.in_archive;
        let count = selection.picked(&self.sessions).len();
        let (mut done, mut failed) = (Vec::new(), Vec::new());
        for id in selection.ids(&self.sessions) {
            let result = match self.is_working(&id) {
                true => Err(anyhow::anyhow!("it is working")),
                false => self.set_archived(std::slice::from_ref(&id), is_archived),
            };
            match result {
                Ok(()) => done.push(id),
                Err(error) => failed.push((id, error)),
            }
        }
        if is_archived {
            for id in &done {
                self.leave_session(id, cx);
            }
        }
        match (failed.first(), is_archived) {
            (Some((_, error)), _) => {
                let what = if is_archived { "archived" } else { "brought back" };
                let names = self.names(failed.iter().map(|(id, _)| id.as_str()));
                self.toast(format!("{names} could not be {what}: {error:#}"), cx);
            }
            (None, true) => {
                let mut ids = done.into_iter();
                self.add_toast(chats(count, "archived").into(), false, ids.next(), cx);
                if let Some(toast) = self.toasts.last_mut() {
                    toast.archived_too = ids.collect();
                }
            }
            (None, false) => self.toast_success(chats(count, "brought back"), cx),
        }
        cx.emit(AppEvent::FocusComposer);
        cx.notify();
    }

    pub fn ask_to_delete_selected(&mut self, cx: &mut Context<Self>) {
        if self.selection.is_some() {
            self.open_popup(SessionPopup::DeleteSelected, cx);
        }
    }

    /// Deletes the picked chats with their subchats. If some fail, the rest still go, and one toast names
    /// those that stay.
    pub fn delete_selected(&mut self, cx: &mut Context<Self>) {
        self.close_popup(cx);
        let Some(selection) = self.selection.take() else { return };
        cx.notify();
        let (working, roots): (Vec<String>, Vec<String>) =
            selection.roots(&self.sessions).into_iter().partition(|id| self.is_working(id));
        let deleted = self.bridge.run(cx, move |backend| {
            roots.into_iter().map(|id| (backend.delete_session(&id), id)).collect::<Vec<_>>()
        });
        cx.spawn(async move |app, cx| {
            let deleted = deleted.await;
            let _ = app.update(cx, |app, cx| {
                let mut failed: Vec<String> = working;
                let mut error = None;
                let mut count = 0;
                for (result, id) in deleted {
                    match result {
                        Ok(()) => {
                            app.forget_deleted(&id, cx);
                            count += 1;
                        }
                        Err(problem) => {
                            error.get_or_insert(problem);
                            failed.push(id);
                        }
                    }
                }
                if failed.is_empty() {
                    return app.toast_success(chats(count, "deleted"), cx);
                }
                let names = app.names(failed.iter().map(String::as_str));
                let why = error.map_or("it is working".into(), |error| format!("{error:#}"));
                app.toast(format!("{names} could not be deleted: {why}"), cx);
            });
        })
        .detach();
    }

    /// The titles of these sessions, for a toast: `"A", "B"`.
    fn names<'a>(&self, ids: impl Iterator<Item = &'a str>) -> String {
        let name =
            |id: &str| self.session_info(id).map_or(id.to_owned(), |session| title_of(&session.title).into());
        ids.map(|id| format!("\"{}\"", name(id))).collect::<Vec<_>>().join(", ")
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

    // ---- The cards of the pipeline ----

    /// Reads the plan and the open questions of a session, which events keep up to date after that.
    pub(super) fn load_pipeline(&mut self, id: &str, cx: &mut Context<Self>) {
        let id = id.to_owned();
        self.load_run(&id, cx);
        let loaded = self.bridge.run(cx, {
            let id = id.clone();
            move |backend| (backend.plan(&id), backend.open_questions(&id))
        });
        cx.spawn(async move |app, cx| {
            let (plan, questions) = loaded.await;
            let _ = app.update(cx, |app, cx| {
                if let Some(session) = app.open.get_mut(&id) {
                    session.set_pipeline(plan.ok().flatten(), Some(questions));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Reads the run of a session, and whether one can start in its folder: for the plan card.
    pub(super) fn load_run(&mut self, id: &str, cx: &mut Context<Self>) {
        let id = id.to_owned();
        let loaded = self.bridge.run(cx, {
            let id = id.clone();
            move |backend| (backend.run(&id), backend.run_preflight(&id))
        });
        cx.spawn(async move |app, cx| {
            let (run, preflight) = loaded.await;
            let _ = app.update(cx, |app, cx| {
                if let Some(session) = app.open.get_mut(&id) {
                    session.set_run(run.ok().flatten(), preflight.ok());
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// The user answered a question on its card. If no agent waits for it any more, such as after a restart,
    /// the answer goes as a message.
    pub fn answer_question(&mut self, id: &str, call_id: &str, answer: &str, cx: &mut Context<Self>) {
        let answer = answer.trim().to_owned();
        let Some(session) = self.open.get_mut(id) else { return };
        let Some(message) = session.question_card(call_id).map(|card| card.answer_message(&answer)) else {
            return;
        };
        session.answer_card(call_id, &answer);
        cx.notify();
        let (id, call_id) = (id.to_owned(), call_id.to_owned());
        let answered = self.bridge.run(cx, {
            let id = id.clone();
            move |backend| backend.answer_question(&id, &call_id, &answer)
        });
        cx.spawn(async move |app, cx| {
            let answered = answered.await;
            let _ = app.update(cx, |app, cx| {
                if !matches!(answered, Ok(true)) {
                    app.send_to(&id, message.as_str().into(), cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The user approved a version of the plan on its card. If no task waits for it, the approval goes as a
    /// message, which starts one. Then the plan is read again, as no event says that it changed.
    pub fn approve_plan(&mut self, id: &str, version: u32, before: BeforeRun, cx: &mut Context<Self>) {
        let Some(session) = self.open.get_mut(id) else { return };
        let Some(message) = session.plan_card(version).map(|card| card.approve_message()) else { return };
        let id = id.to_owned();
        let approved = self.bridge.run(cx, {
            let id = id.clone();
            move |backend| {
                let approved = backend.approve_plan_with(&id, version, before);
                (approved, backend.plan(&id), backend.run(&id), backend.run_preflight(&id))
            }
        });
        cx.spawn(async move |app, cx| {
            let (approved, plan, run, preflight) = approved.await;
            let _ = app.update(cx, |app, cx| {
                let Some(session) = app.open.get_mut(&id) else { return };
                match approved {
                    Ok(has_waited) => {
                        session.approve_card(version);
                        session.set_pipeline(plan.ok().flatten(), None);
                        session.set_run(run.ok().flatten(), preflight.ok());
                        if !has_waited {
                            app.send_to(&id, message.as_str().into(), cx);
                        }
                    }
                    Err(error) => app.toast(format!("The plan could not be approved: {error:#}"), cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Change… on a plan card: the composer starts the change request.
    pub fn change_plan(&mut self, cx: &mut Context<Self>) {
        cx.emit(AppEvent::FillComposer("Change the plan: ".into()));
    }

    fn refuse_while_working(&mut self, id: &str, cx: &mut Context<Self>) -> bool {
        let is_working = self.is_working(id);
        if is_working {
            self.toast("This session is working. Stop it first.", cx);
        }
        is_working
    }
}

/// `3 chats deleted`
pub fn chats(count: usize, what: &str) -> String {
    match count {
        1 => format!("1 chat {what}"),
        count => format!("{count} chats {what}"),
    }
}
