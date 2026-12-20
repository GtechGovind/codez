//! What the whole window knows: the sessions, the settings, and which screen is shown.
//!
//! Every feature reads this and calls its methods. Features never call each other.

mod background;
mod providers;
mod session_actions;

use std::{
    collections::{HashMap, HashSet},
    env,
    ops::Range,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use anyhow::Result;
use codez_backend::domain::{
    Balance, Event, ModelList, SearchHit, SessionDetails, SessionInfo, Settings, TaskEnd,
};
use gpui_kit::{
    App, Context, Entity, EventEmitter, Global, PathPromptOptions, SharedString, Task, prelude::*,
};
use tokio::sync::mpsc::UnboundedReceiver;

pub use crate::features::session::state::{
    Command, CommandResult, Ending, Entry, Failure, Row, SessionState, Status, Waiting,
};
use crate::features::session::{attachments::Draft, words};
pub use crate::features::sidebar::folders::{FolderGroup, folder_name, group_by_folder, title_of};
pub use crate::features::sidebar::selection::Selection;
use crate::features::sidebar::subchats::{Folded, next_shown_session};
pub use session_actions::{MenuPlaces, Pick, SessionPopup, chats};

use background::BackgroundList;

use crate::{
    actions::{Run, UserAction},
    bridge::{Bridge, next_events},
    models::{self, Effort, Provider},
    ollama,
    preferences::Preferences,
    theme,
};

/// Which screen is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    Onboarding,
    /// The current session, or Home if there is none.
    Session,
    Transcript,
    Settings,
    Usage,
}

/// What is open above the screen. Only one at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overlay {
    Palette,
    ModelPicker,
    /// The levels of the effort pill.
    Effort,
    /// How full the context of the session is.
    Context,
}

/// Something a view has to do once.
#[derive(Debug, Clone, PartialEq)]
pub enum AppEvent {
    /// Put this text in the composer, without sending it.
    FillComposer(String),
    /// Messages that were not sent, back into the composer of this session (`None` is Home).
    GiveBack(Option<String>, Draft),
    /// A message that could not be sent, back into the composer of its session, with why.
    NotSent(Option<String>, Draft, String),
    FocusComposer,
    /// Show the commands at these places among the commands, in the side panel.
    ShowCommands(Range<usize>),
    /// Show this file in the side panel. The name is the one in the command.
    ShowFile(String),
    /// Show the file at this full path in the side panel, at this line (from 1), from a link in a reply.
    ShowFileAt(PathBuf, Option<usize>),
    /// Run this command in the terminal of the side panel. The user said yes to it.
    RunInTerminal(String),
    /// Scroll the chat to this entry of the session on screen, from the side panel.
    ShowInChat(usize),
    /// Open the find bar over the chat.
    FindInSession,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Toast {
    pub id: usize,
    pub text: SharedString,
    /// Shows a check.
    pub is_success: bool,
    /// It stays as long as the mouse is on it.
    pub is_hovered: bool,
    /// Shows Undo, which brings back this session from the archive.
    pub archived: Option<String>,
    /// More sessions that were archived with it, which Undo brings back too.
    pub archived_too: Vec<String>,
}

const TOAST_TIME: Duration = Duration::from_secs(4);

pub struct AppState {
    home: PathBuf,
    bridge: Bridge,
    pub route: Route,
    pub overlay: Option<Overlay>,
    /// The menu of a session, or what it opened.
    pub popup: Option<SessionPopup>,
    /// Where the menu of a session opens from the keyboard.
    pub menu_places: MenuPlaces,
    /// The chats picked in the sidebar, while the user picks some.
    pub selection: Option<Selection>,
    pub preferences: Preferences,
    pub settings: Settings,
    /// The last used first.
    pub sessions: Vec<SessionInfo>,
    /// The id of the session that is shown. `None` shows Home.
    pub current: Option<String>,
    /// Sessions that were opened since the app started.
    open: HashMap<String, SessionState>,
    /// Set while a session is read from disk.
    pub loading_since: Option<Instant>,
    /// Ids of the providers that have a key. `None` until we know.
    pub connected: Option<HashSet<&'static str>>,
    /// Ids of the providers that refused our key.
    pub rejected: HashSet<&'static str>,
    /// The models of Ollama. `None` if it is not running.
    pub ollama_models: Option<Vec<String>>,
    /// Where Ollama answered the last time, such as a custom address.
    pub ollama_address: Option<String>,
    /// The models of each provider, by its id, as they were last loaded.
    pub loaded_models: HashMap<String, ModelList>,
    /// The providers whose models are being loaded.
    pub loading_models: HashSet<&'static str>,
    /// Why the models of a provider could not be loaded.
    pub model_problems: HashMap<&'static str, String>,
    /// What is left to use, for the providers that tell it.
    pub balances: HashMap<&'static str, Balance>,
    /// Goes up when a key is saved or removed, so that an older check of the keys does not undo it.
    key_generation: u64,
    /// The provider whose key field the settings open when they show next.
    pub key_wanted: Option<Provider>,
    /// How many checks of the providers have answered, so that a view can wait for the next one.
    pub checks_done: u64,
    pub toasts: Vec<Toast>,
    next_toast: usize,
    background: BackgroundList,
    /// The key of the last message sent while a task ran.
    last_waiting: u64,
    /// Sessions whose task the backend has not started yet, with the keys of the messages that wait for it.
    /// The backend refuses them until the task is there.
    starting: HashMap<String, Vec<u64>>,
    /// Goes up when the list is changed here, so that an older read of the list does not undo it.
    list_generation: u64,
}

impl EventEmitter<AppEvent> for AppState {}

struct GlobalApp(Entity<AppState>);

impl Global for GlobalApp {}

impl AppState {
    /// Reads everything the first screen needs.
    pub fn new(home: PathBuf, bridge: Bridge) -> Self {
        let preferences = Preferences::load(&home);
        let backend = bridge.backend();
        // A damaged file must not stop the app: it then starts with the defaults.
        let settings = backend.settings().unwrap_or_default();
        let sessions = backend.list_sessions().unwrap_or_default();
        let loaded_models = backend.models();
        models::set_groups(&settings, &loaded_models, None);
        Self {
            route: if preferences.onboarded { Route::Session } else { Route::Onboarding },
            home,
            bridge,
            overlay: None,
            popup: None,
            menu_places: MenuPlaces::default(),
            selection: None,
            preferences,
            settings,
            sessions,
            current: None,
            open: HashMap::new(),
            loading_since: None,
            connected: None,
            rejected: HashSet::new(),
            loaded_models,
            loading_models: HashSet::new(),
            model_problems: HashMap::new(),
            balances: HashMap::new(),
            key_generation: 0,
            checks_done: 0,
            key_wanted: None,
            ollama_models: None,
            ollama_address: None,
            toasts: Vec::new(),
            next_toast: 0,
            background: BackgroundList::default(),
            last_waiting: 0,
            starting: HashMap::new(),
            list_generation: 0,
        }
    }

    /// Creates the state and makes the keyboard shortcuts work.
    pub fn start(home: PathBuf, bridge: Bridge, cx: &mut App) -> Entity<Self> {
        let app = cx.new(|cx| {
            let app = Self::new(home, bridge);
            app.check_providers(cx);
            app.keep_time(cx);
            app
        });
        cx.set_global(GlobalApp(app.clone()));
        cx.on_action(|Run(action): &Run, cx| {
            let app = cx.global::<GlobalApp>().0.clone();
            app.update(cx, |app, cx| app.run(*action, cx));
        });
        app
    }

    /// Redraws once a second while something runs, for the timers on screen, and looks at the background
    /// processes.
    fn keep_time(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |app, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let updated = app.update(cx, |app, cx| {
                    if app.open.values().any(SessionState::is_working) {
                        cx.notify();
                    }
                    app.refresh_background(cx);
                });
                if updated.is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    // ---- Actions and screens ----

    pub fn run(&mut self, action: UserAction, cx: &mut Context<Self>) {
        // The setup asks for what the settings would, and no other screen can show yet. Settings, also from
        // the menu of a Mac, says why it does not open.
        if self.route == Route::Onboarding {
            if action == UserAction::OpenSettings {
                self.toast("The settings open once the setup is done", cx);
            }
            return;
        }
        match action {
            UserAction::OpenPalette => self.toggle_overlay(Overlay::Palette, cx),
            UserAction::SwitchModel => self.toggle_overlay(Overlay::ModelPicker, cx),
            UserAction::NewSession => self.new_session(cx),
            UserAction::OpenFolder => self.choose_folder(cx),
            UserAction::ToggleOutputPane => {
                self.save_preferences(|preferences| preferences.output_pane_open ^= true, cx);
            }
            UserAction::ToggleSidebar => {
                self.save_preferences(|preferences| preferences.sidebar_open ^= true, cx);
            }
            UserAction::EditTranscript if self.current.is_some() => self.show(Route::Transcript, cx),
            UserAction::EditTranscript => {}
            UserAction::NextSession => self.step_session(1, cx),
            UserAction::PreviousSession => self.step_session(-1, cx),
            UserAction::RenameSession => self.rename_current(cx),
            UserAction::SessionMenu => self.open_current_menu(cx),
            UserAction::OpenSettings => self.show(Route::Settings, cx),
            UserAction::FindInSession if self.route == Route::Session && self.session().is_some() => {
                self.overlay = None;
                cx.emit(AppEvent::FindInSession);
                cx.notify();
            }
            UserAction::FindInSession => {}
            UserAction::Stop if self.overlay.is_some() => self.close_overlay(cx),
            UserAction::Stop if self.selection.is_some() => self.end_selection(cx),
            UserAction::Stop if self.route != Route::Session => self.show(Route::Session, cx),
            UserAction::Stop => self.stop(cx),
        }
    }

    pub fn show(&mut self, route: Route, cx: &mut Context<Self>) {
        self.route = route;
        self.overlay = None;
        cx.notify();
    }

    pub fn toggle_overlay(&mut self, overlay: Overlay, cx: &mut Context<Self>) {
        // These hang on the composer, so the composer must be on screen.
        if matches!(overlay, Overlay::ModelPicker | Overlay::Effort) {
            self.route = Route::Session;
        }
        if self.overlay == Some(overlay) {
            return self.close_overlay(cx);
        }
        self.overlay = Some(overlay);
        cx.notify();
    }

    pub fn close_overlay(&mut self, cx: &mut Context<Self>) {
        if self.overlay.take().is_some() {
            cx.emit(AppEvent::FocusComposer);
            cx.notify();
        }
    }

    // ---- Sessions ----

    /// The session on screen. `None` on Home, and while it is read from disk.
    pub fn session(&self) -> Option<&SessionState> {
        self.open.get(self.current.as_ref()?)
    }

    /// For tests, which play the part of the AI.
    pub fn session_mut(&mut self) -> Option<&mut SessionState> {
        self.open.get_mut(self.current.as_ref()?)
    }

    /// A session that is not open yet shows how its last task ended, so a failed one is red from the start.
    pub fn status(&self, id: &str) -> Status {
        if let Some(session) = self.open.get(id) {
            return session.status();
        }
        let info = self.sessions.iter().find(|session| session.id == id);
        Self::listed_status(info)
    }

    /// As [`Self::status`], for a session at hand: the list does not look for it, so that a row of the
    /// sidebar does not go through all the others.
    pub fn status_of(&self, info: &SessionInfo) -> Status {
        match self.open.get(&info.id) {
            Some(session) => session.status(),
            None => Self::listed_status(Some(info)),
        }
    }

    fn listed_status(info: Option<&SessionInfo>) -> Status {
        match info.and_then(|info| info.last_task.as_ref()) {
            Some(TaskEnd::Done { asks: true, .. }) => Status::Asks,
            Some(TaskEnd::Done { .. }) => Status::Done,
            Some(TaskEnd::Failed { .. }) => Status::Failed,
            _ => Status::Idle,
        }
    }

    /// The folder of the current session, or the one the next session will use.
    pub fn folder(&self) -> Option<&Path> {
        let current = self.current.as_ref();
        let info = self.sessions.iter().find(|session| Some(&session.id) == current);
        let last = || self.sessions.first().map(|session| session.folder.as_path());
        info.map(|info| info.folder.as_path()).or(self.preferences.folder.as_deref()).or_else(last)
    }

    /// Shows Home. The session itself is created with its first message.
    pub fn new_session(&mut self, cx: &mut Context<Self>) {
        let folder = self.folder().map(Path::to_path_buf);
        self.new_session_in(folder, cx);
    }

    pub fn new_session_in(&mut self, folder: Option<PathBuf>, cx: &mut Context<Self>) {
        self.current = None;
        self.loading_since = None;
        self.save_preferences(|preferences| preferences.folder = folder, cx);
        self.show(Route::Session, cx);
        cx.emit(AppEvent::FocusComposer);
    }

    /// Lets the user pick a folder, then shows Home for it.
    pub fn choose_folder(&mut self, cx: &mut Context<Self>) {
        let options = PathPromptOptions { files: false, directories: true, multiple: false, prompt: None };
        let picked = cx.prompt_for_paths(options);
        cx.spawn(async move |app, cx| {
            let Ok(Ok(Some(folders))) = picked.await else { return };
            let _ = app.update(cx, |app, cx| app.new_session_in(folders.into_iter().next(), cx));
        })
        .detach();
    }

    pub fn open_session(&mut self, id: &str, cx: &mut Context<Self>) {
        self.current = Some(id.into());
        self.loading_since = None;
        self.show(Route::Session, cx);
        cx.emit(AppEvent::FocusComposer);
        if !self.open.contains_key(id) {
            self.load_session(id, cx);
        }
    }

    /// Reads a session from disk. If it is open already, only its messages are new after that.
    pub fn load_session(&mut self, id: &str, cx: &mut Context<Self>) {
        self.loading_since = Some(Instant::now());
        cx.notify();
        let id = id.to_owned();
        let opened = self.bridge.run(cx, {
            let id = id.clone();
            move |backend| backend.open_session(&id)
        });
        cx.spawn(async move |app, cx| {
            let opened = opened.await;
            let _ = app.update(cx, |app, cx| {
                if app.current.as_ref() == Some(&id) {
                    app.loading_since = None;
                }
                match opened {
                    Ok(details) => match app.open.get_mut(&id) {
                        // A task that started after the read has newer messages than these.
                        Some(session) if session.is_working() => {}
                        Some(session) => session.messages = details.messages,
                        None => {
                            let attachments = app.attachments_of(&id);
                            app.open.insert(id, SessionState::new(details, attachments));
                        }
                    },
                    Err(error) => {
                        if app.session().is_none() && app.current.as_ref() == Some(&id) {
                            app.current = None;
                        }
                        app.toast(format!("The session could not be opened: {error:#}"), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Finds the sessions that have this text in their messages. None if the search does not work.
    pub fn search_sessions(&self, text: &str, cx: &App) -> Task<Vec<SearchHit>> {
        let text = text.to_owned();
        self.bridge.run(cx, move |backend| backend.search_sessions(&text).unwrap_or_default())
    }

    /// Opens the session `step` places further in the list. Folded subchats are passed by.
    fn step_session(&mut self, step: isize, cx: &mut Context<Self>) {
        let folded = cx.try_global::<Folded>();
        if let Some(id) = next_shown_session(&self.sessions, folded, self.current.as_deref(), step) {
            let id = id.to_owned();
            self.open_session(&id, cx);
        }
    }

    // ---- Tasks ----

    /// Sends a message to the current session, or to a new one in the current folder. While a task runs,
    /// the message waits, and the AI reads it at its next step.
    /// False if it could not be sent, such as without a folder.
    pub fn send(&mut self, draft: Draft, cx: &mut Context<Self>) -> bool {
        if draft.is_empty() || draft.problem().is_some() {
            return false;
        }
        let Some(id) = self.current.clone().or_else(|| self.create_session(cx)) else { return false };
        self.route = Route::Session;
        self.send_to(&id, draft, cx)
    }

    /// False if the session is still read from disk, so the message stays in the composer.
    fn send_to(&mut self, id: &str, draft: Draft, cx: &mut Context<Self>) -> bool {
        match self.open.get(id) {
            Some(session) if session.is_working() => self.add_to_task(id, draft, cx),
            Some(_) => self.start_task(id, draft, cx),
            None => {
                self.toast("The session is still loading", cx);
                return false;
            }
        }
        true
    }

    /// "Try again" after a failed or stopped task: the AI goes on from the transcript, with no new message.
    pub fn retry(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.current.clone() else { return };
        let Some(session) = self.open.get_mut(&id) else { return };
        if session.is_working() {
            return;
        }
        session.start(&Draft::default(), Instant::now());
        self.starting.insert(id.clone(), Vec::new());
        cx.notify();
        let started = self.bridge.run(cx, {
            let id = id.clone();
            move |backend| backend.retry(&id)
        });
        self.follow_task(id, started, |app, error, cx| app.toast(format!("{error:#}"), cx), cx);
    }

    fn start_task(&mut self, id: &str, draft: Draft, cx: &mut Context<Self>) {
        let Some(session) = self.open.get_mut(id) else { return };
        session.start(&draft, Instant::now());
        // The sidebar shows the new title at once, like the header.
        let title = session.info.title.clone();
        if let Some(listed) = self.sessions.iter_mut().find(|listed| listed.id == id) {
            listed.title = title;
        }
        self.starting.insert(id.to_owned(), Vec::new());
        cx.notify();

        let started = self.bridge.run(cx, {
            let (id, prompt) = (id.to_owned(), draft.prompt());
            move |backend| backend.send(&id, prompt)
        });
        // Such as a file that is gone: nothing was sent, so the message goes back to the composer, to fix
        // it, and the chat looks as before.
        let (id, failed) = (id.to_owned(), id.to_owned());
        let on_error = move |app: &mut Self, error: anyhow::Error, cx: &mut Context<Self>| {
            let id = failed;
            let Some(session) = app.open.get(&id) else { return };
            let problem = format!("Not sent: {}", words::failure_reason(&format!("{error:#}")));
            // A session made for this message only goes away again, and the message goes back to Home.
            let back_to = match session.entries.is_empty() && session.waiting.is_empty() {
                true => {
                    app.forget_new_session(&id);
                    None
                }
                false => Some(id),
            };
            cx.emit(AppEvent::NotSent(back_to, draft, problem));
        };
        self.follow_task(id, started, on_error, cx);
    }

    /// Waits for the backend to start a task, and then shows its events. If it did not start, what it
    /// showed is taken out, and `on_error` says why.
    fn follow_task(
        &self,
        id: String,
        started: Task<Result<UnboundedReceiver<Event>>>,
        on_error: impl FnOnce(&mut Self, anyhow::Error, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |app, cx| {
            let mut events = match started.await {
                Ok(events) => events,
                Err(error) => {
                    let _ = app.update(cx, |app, cx| {
                        app.has_started(&id, false, cx);
                        app.undo_start(&id);
                        on_error(app, error, cx);
                        app.after_task(&id, cx);
                        cx.notify();
                    });
                    return;
                }
            };
            if app.update(cx, |app, cx| app.has_started(&id, true, cx)).is_err() {
                return;
            }
            while let Some(batch) = next_events(&mut events).await {
                if app.update(cx, |app, cx| app.take_events(&id, batch, cx)).is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    /// Takes out what a task that could not start showed, also its title in the list.
    fn undo_start(&mut self, id: &str) {
        let Some(session) = self.open.get_mut(id) else { return };
        session.undo_start();
        let title = session.info.title.clone();
        if let Some(listed) = self.sessions.iter_mut().find(|listed| listed.id == id) {
            listed.title = title;
        }
    }

    /// The backend has answered the start of a task. The messages that waited for it go to the task now, or
    /// wait for the next one if it did not start.
    fn has_started(&mut self, id: &str, is_running: bool, cx: &mut Context<Self>) {
        let held = self.starting.remove(id).unwrap_or_default();
        for key in held {
            let Some(session) = self.open.get_mut(id) else { return };
            // Taken back meanwhile.
            let Some(waiting) = session.waiting.iter_mut().find(|waiting| waiting.key == key) else {
                continue;
            };
            match is_running {
                true => {
                    let draft = waiting.draft.clone();
                    self.send_waiting(id, key, draft, cx);
                }
                false => waiting.is_pending = false,
            }
        }
    }

    /// Deletes a session that never got a message, and shows Home in its place.
    fn forget_new_session(&mut self, id: &str) {
        if self.bridge.backend().delete_session(id).is_err() {
            return;
        }
        if self.current.as_deref() == Some(id) {
            self.current = None;
        }
        self.sessions.retain(|session| session.id != id);
        self.changed_list();
        self.open.remove(id);
    }

    /// The message waits above the composer until the AI reads it.
    fn add_to_task(&mut self, id: &str, draft: Draft, cx: &mut Context<Self>) {
        let Some(session) = self.open.get_mut(id) else { return };
        self.last_waiting += 1;
        let key = self.last_waiting;
        session.waiting.push(Waiting { key, id: None, is_pending: true, draft: draft.clone() });
        cx.notify();
        // The backend would refuse it before its task is there.
        if let Some(held) = self.starting.get_mut(id) {
            held.push(key);
            return;
        }
        self.send_waiting(id, key, draft, cx);
    }

    /// Gives a message that waits to the running task.
    fn send_waiting(&mut self, id: &str, key: u64, draft: Draft, cx: &mut Context<Self>) {
        let added = self.bridge.run(cx, {
            let (id, prompt) = (id.to_owned(), draft.prompt());
            move |backend| (backend.add_to_task(&id, prompt), backend.is_working(&id))
        });
        let id = id.to_owned();
        cx.spawn(async move |app, cx| {
            let (added, is_working) = added.await;
            let _ = app.update(cx, |app, cx| app.took_waiting(&id, key, added, is_working, cx));
        })
        .detach();
    }

    /// The backend answered a message that waits.
    fn took_waiting(
        &mut self,
        id: &str,
        key: u64,
        added: Result<u64>,
        is_working: bool,
        cx: &mut Context<Self>,
    ) {
        let backend = self.bridge.backend().clone();
        let Some(session) = self.open.get_mut(id) else { return };
        let index = session.waiting.iter().position(|waiting| waiting.key == key);
        match (added, index) {
            (Ok(taken), Some(_)) => session.set_waiting_id(key, taken),
            // Taken back while the backend took it.
            (Ok(taken), None) => drop(backend.take_back(id, taken)),
            // The task was just ending. It is sent as a new task once the end is here.
            (Err(_), Some(index)) if !is_working => session.waiting[index].is_pending = false,
            (Err(error), Some(index)) => {
                let waiting = session.waiting.remove(index);
                cx.emit(AppEvent::GiveBack(Some(id.to_owned()), waiting.draft));
                self.toast(format!("{error:#}"), cx);
            }
            (Err(_), None) => {}
        }
        self.after_task(id, cx);
        cx.notify();
    }

    /// Takes back a message that waits, to change it or not send it. `None` if the AI has read it already.
    pub fn take_back(&mut self, key: u64) -> Option<Draft> {
        let id = self.current.clone()?;
        let session = self.open.get_mut(&id)?;
        let index = session.waiting.iter().position(|waiting| waiting.key == key)?;
        if let Some(taken) = session.waiting[index].id
            && !self.bridge.backend().take_back(&id, taken)
        {
            return None;
        }
        Some(session.waiting.remove(index).draft)
    }

    /// After a task: messages that still wait start the next task if it went well. If it was stopped or
    /// failed, they go back to the composer, so the user decides.
    fn after_task(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(session) = self.open.get_mut(id) else { return };
        if session.is_working() || session.waiting.is_empty() {
            return;
        }
        let is_done = matches!(session.entries.last(), Some(Entry::Ending(Ending::Done { .. })));
        if !is_done {
            let mut draft = Draft::default();
            for waiting in session.waiting.drain(..) {
                draft.append(waiting.draft);
            }
            cx.emit(AppEvent::GiveBack(Some(id.to_owned()), draft));
            return;
        }
        // One that the backend has not answered yet is sent when it does.
        let (ready, pending): (Vec<_>, Vec<_>) =
            session.waiting.drain(..).partition(|waiting| !waiting.is_pending);
        session.waiting = pending;
        let mut ready = ready.into_iter().map(|waiting| waiting.draft);
        if let Some(first) = ready.next() {
            self.start_task(id, first, cx);
            for draft in ready {
                self.add_to_task(id, draft, cx);
            }
        }
    }

    fn create_session(&mut self, cx: &mut Context<Self>) -> Option<String> {
        let Some(folder) = self.folder().map(Path::to_path_buf) else {
            self.toast("Choose a folder first", cx);
            return None;
        };
        let backend = self.bridge.backend();
        let created = backend.create_session(&folder).and_then(|info| backend.open_session(&info.id));
        match created {
            Ok(details) => {
                let id = details.info.id.clone();
                self.sessions.insert(0, details.info.clone());
                self.changed_list();
                let attachments = self.attachments_of(&id);
                self.open.insert(id.clone(), SessionState::new(details, attachments));
                self.current = Some(id.clone());
                Some(id)
            }
            Err(error) => {
                self.toast(format!("{error:#}"), cx);
                None
            }
        }
    }

    /// The events of a task of session `id`, which also carry those of its subchats. Public for tests.
    pub fn take_events(&mut self, id: &str, events: Vec<Event>, cx: &mut Context<Self>) {
        let mut changed: Vec<String> = Vec::new();
        for event in events {
            let (id, event) = match event {
                Event::SubchatStarted { details, text } => (self.start_subchat(*details, &text), None),
                Event::Subchat { session_id, event } => (session_id, Some(*event)),
                event => (id.to_owned(), Some(event)),
            };
            if let Some(event) = event {
                self.apply_event(&id, event);
            }
            if !changed.contains(&id) {
                changed.push(id);
            }
        }
        let mut has_ended = false;
        for id in &changed {
            let Some(session) = self.open.get(id) else { continue };
            has_ended |= !session.is_working();
            let info = session.info.clone();
            match self.sessions.iter_mut().find(|listed| listed.id == *id) {
                Some(listed) => *listed = info,
                None => {
                    self.sessions.insert(0, info);
                    self.changed_list();
                }
            }
        }
        for id in &changed {
            self.after_task(id, cx);
        }
        if has_ended {
            self.refresh_sessions(cx);
        }
        cx.notify();
    }

    fn apply_event(&mut self, id: &str, event: Event) {
        let provider = models::provider_of(self.model_of(id));
        let Some(session) = self.open.get_mut(id) else { return };
        if let Event::Failed { message } = &event
            && Failure::of(message) == Failure::KeyRejected
            && let Some(provider) = provider
        {
            self.rejected.insert(provider.id);
        }
        // A task that worked shows that the provider takes the key again.
        if matches!(event, Event::Done { .. })
            && let Some(provider) = provider
        {
            self.rejected.remove(provider.id);
        }
        session.apply(event, Instant::now());
    }

    /// The agent of a session started a subchat, or sent one a follow-up. Returns its id.
    fn start_subchat(&mut self, details: SessionDetails, text: &str) -> String {
        let id = details.info.id.clone();
        let draft = Draft { text: text.into(), items: Vec::new() };
        // A follow-up goes on in the subchat as it is open, with what it shows.
        if let Some(session) = self.open.get_mut(&id) {
            if !session.is_working() {
                session.messages = details.messages;
            }
            session.start(&draft, Instant::now());
            return id;
        }
        let attachments = self.attachments_of(&id);
        let mut session = SessionState::new(details, attachments);
        session.start(&draft, Instant::now());
        self.open.insert(id.clone(), session);
        id
    }

    /// For views that call the backend themselves, such as to check a picture.
    pub fn bridge(&self) -> &Bridge {
        &self.bridge
    }

    /// Where the pictures of a session are. Only a path, no file is read.
    fn attachments_of(&self, id: &str) -> PathBuf {
        self.bridge.backend().attachments_folder(id).unwrap_or_default()
    }

    /// Reads the list again, for the new dates and order.
    /// Off the window's thread: it reads a file for each session.
    fn refresh_sessions(&mut self, cx: &mut Context<Self>) {
        let generation = self.list_generation;
        let listed = self.bridge.run(cx, |backend| backend.list_sessions());
        cx.spawn(async move |app, cx| {
            if let Ok(sessions) = listed.await {
                let _ = app.update(cx, |app, cx| {
                    // A change to the list during the read, such as a rename or a delete, is newer than what
                    // the read found, so read again.
                    if app.list_generation != generation {
                        return app.refresh_sessions(cx);
                    }
                    app.sessions = sessions;
                    app.keep_working_infos();
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// A task that runs changes its session faster than the list on disk does, such as a subchat that is
    /// not saved yet, or a new title: what the open session shows is newer than a read of the list.
    fn keep_working_infos(&mut self) {
        let working = self.open.values().filter(|session| session.is_working());
        for info in working.map(|session| &session.info) {
            match self.sessions.iter_mut().find(|listed| listed.id == info.id) {
                Some(listed) => *listed = info.clone(),
                None => self.sessions.insert(0, info.clone()),
            }
        }
    }

    /// Stops the running task and its background processes. Without a task it does nothing, so a stray Esc
    /// never ends a server the user started on purpose; each has its own Stop button.
    pub fn stop(&mut self, cx: &mut Context<Self>) {
        let Some(id) = &self.current else { return };
        if !self.open.get(id).is_some_and(SessionState::is_working) {
            return;
        }
        self.bridge.backend().stop(id);
        if let Some(task) = self.open.get_mut(id).and_then(|session| session.task.as_mut()) {
            task.is_stopping = true;
        }
        self.refresh_background(cx);
        cx.notify();
    }

    /// Shows commands in the side panel, with all of their output.
    pub fn show_commands(&mut self, commands: Range<usize>, cx: &mut Context<Self>) {
        self.open_side_panel(cx);
        cx.emit(AppEvent::ShowCommands(commands.clone()));
        for command in commands {
            self.load_full_output(command, cx);
        }
    }

    pub fn show_file(&mut self, name: String, cx: &mut Context<Self>) {
        self.open_side_panel(cx);
        cx.emit(AppEvent::ShowFile(name));
    }

    /// For a link in a reply: shows a file of the folder, at a line.
    pub fn show_file_at(&mut self, path: PathBuf, line: Option<usize>, cx: &mut Context<Self>) {
        self.open_side_panel(cx);
        cx.emit(AppEvent::ShowFileAt(path, line));
    }

    /// Scrolls the chat to an entry of the session on screen, such as the message that started a turn.
    pub fn show_in_chat(&mut self, entry: usize, cx: &mut Context<Self>) {
        cx.emit(AppEvent::ShowInChat(entry));
    }

    /// For the ▶ of a shell block in a reply, after the user said yes.
    pub fn run_in_terminal(&mut self, command: String, cx: &mut Context<Self>) {
        self.open_side_panel(cx);
        cx.emit(AppEvent::RunInTerminal(command));
    }

    /// The state of the window, for parts drawn where only `App` is at hand, such as a code block in a
    /// reply. `None` before [`Self::start`].
    pub fn global(cx: &App) -> Option<Entity<Self>> {
        cx.try_global::<GlobalApp>().map(|app| app.0.clone())
    }

    fn open_side_panel(&mut self, cx: &mut Context<Self>) {
        if !self.preferences.output_pane_open {
            self.save_preferences(|preferences| preferences.output_pane_open = true, cx);
        }
    }

    /// Reads what is missing in the middle of a command's output, if something is.
    pub fn load_full_output(&mut self, command: usize, cx: &mut Context<Self>) {
        let Some(id) = self.current.clone() else { return };
        let shown = self.session().and_then(|session| session.commands().nth(command));
        let Some(output) = shown.filter(|shown| shown.cut().is_some()).map(|shown| shown.output.clone())
        else {
            return;
        };
        let loaded = self.bridge.run(cx, {
            let (id, output) = (id.clone(), output.clone());
            move |backend| backend.full_output(&id, &output)
        });
        cx.spawn(async move |app, cx| {
            let loaded = loaded.await;
            let _ = app.update(cx, |app, cx| {
                let command = app.open.get_mut(&id).and_then(|session| session.command_mut(command));
                match (loaded, command.filter(|command| command.output == output)) {
                    (Ok(Some(full)), Some(command)) => command.full_output = Some(full.into()),
                    (Ok(Some(_)), None) => {}
                    (Ok(None), _) => app.toast("The full output is not saved any more", cx),
                    (Err(error), _) => app.toast(format!("The output could not be read: {error:#}"), cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    // ---- Settings and keys ----

    /// Saves a change of the agent's settings. A wrong value is refused, and nothing changes.
    pub fn save_settings(&mut self, edit: impl FnOnce(&mut Settings), cx: &mut Context<Self>) -> Result<()> {
        let mut settings = self.settings.clone();
        edit(&mut settings);
        self.bridge.backend().save_settings(&settings)?;
        self.settings = settings;
        self.update_groups();
        cx.notify();
        Ok(())
    }

    /// The model of the session on screen, or the one the next session will use.
    pub fn model(&self) -> &str {
        self.current.as_deref().map_or(&self.settings.model, |id| self.model_of(id))
    }

    fn model_of(&self, id: &str) -> &str {
        let listed = || self.sessions.iter().find(|session| session.id == id);
        let info = self.open.get(id).map(|session| &session.info).or_else(listed);
        info.and_then(|info| info.model.as_deref()).unwrap_or(&self.settings.model)
    }

    /// Changes the model of the session on screen, from the next message on. On Home it is the model for
    /// new sessions.
    pub fn use_model(&mut self, name: &str, cx: &mut Context<Self>) {
        self.change_model(name, cx);
        self.close_overlay(cx);
    }

    fn change_model(&mut self, name: &str, cx: &mut Context<Self>) {
        let name = name.trim();
        let changed = match self.current.clone() {
            Some(id) => self.bridge.backend().set_session_model(&id, name).map(|()| {
                self.edit_info(&id, |info| info.model = Some(name.into()));
            }),
            None => self.save_settings(|settings| settings.model = name.into(), cx),
        };
        if let Err(error) = changed {
            self.toast(format!("{error:#}"), cx);
        }
        cx.notify();
    }

    /// Changes how much the model thinks, for the same sessions as [`Self::use_model`]. `None` is the
    /// provider's own default. The menu stays open, because its slider can still be moved.
    pub fn use_effort(&mut self, effort: Option<Effort>, cx: &mut Context<Self>) {
        let name = models::with_effort(self.model(), effort);
        self.change_model(&name, cx);
    }

    /// The model for new sessions, from the settings page.
    pub fn use_default_model(&mut self, name: &str, cx: &mut Context<Self>) {
        if let Err(error) = self.save_settings(|settings| settings.model = name.trim().into(), cx) {
            self.toast(format!("{error:#}"), cx);
        }
    }

    /// Shows a change the backend has saved, in the list and in the open session.
    fn edit_info(&mut self, id: &str, edit: impl Fn(&mut SessionInfo)) {
        self.changed_list();
        self.sessions.iter_mut().filter(|session| session.id == id).for_each(&edit);
        if let Some(session) = self.open.get_mut(id) {
            edit(&mut session.info);
        }
    }

    /// Call after each change to `sessions`: a list that was read before it is older, and is read again.
    fn changed_list(&mut self) {
        self.list_generation += 1;
    }

    pub fn save_preferences(&mut self, edit: impl FnOnce(&mut Preferences), cx: &mut Context<Self>) {
        self.preview_preferences(edit, cx);
        if let Err(error) = self.preferences.save(&self.home) {
            self.toast(format!("The change could not be saved: {error:#}"), cx);
        }
    }

    /// Shows a change at once without saving it, as while a slider is dragged. Saving later keeps it.
    pub fn preview_preferences(&mut self, edit: impl FnOnce(&mut Preferences), cx: &mut Context<Self>) {
        let look = |p: &Preferences| {
            let glass = (p.glass, p.glass_transparency, p.glass_blur, p.glass_tint);
            (p.theme, p.text_size, glass, p.animations)
        };
        let before = look(&self.preferences);
        edit(&mut self.preferences);
        if before != look(&self.preferences) {
            let preferences = self.preferences.clone();
            cx.defer(move |cx| theme::apply(&preferences, cx));
        }
        cx.notify();
    }

    pub fn save_key(&mut self, provider: Provider, key: &str, cx: &mut Context<Self>) -> Result<()> {
        self.bridge.backend().set_api_key(provider.key_model, key)?;
        self.rejected.remove(provider.id);
        self.connected.get_or_insert_default().insert(provider.id);
        self.key_generation += 1;
        self.balances.remove(provider.id);
        self.load_models(provider, cx);
        cx.notify();
        Ok(())
    }

    /// Shows the settings with the key field of this provider open.
    pub fn fix_provider(&mut self, provider: Option<Provider>, cx: &mut Context<Self>) {
        self.key_wanted = provider;
        self.show(Route::Settings, cx);
    }

    /// Deletes the saved key of a provider. A key in its environment variable still works after that.
    pub fn remove_key(&mut self, provider: Provider, cx: &mut Context<Self>) {
        if let Err(error) = self.bridge.backend().delete_api_key(provider.key_model) {
            return self.toast(format!("The key could not be removed: {error:#}"), cx);
        }
        self.rejected.remove(provider.id);
        if let Some(connected) = self.connected.as_mut() {
            connected.remove(provider.id);
        }
        self.balances.remove(provider.id);
        self.key_generation += 1;
        self.check_providers(cx);
        match env::var_os(provider.key_variable).is_some_and(|key| !key.is_empty()) {
            true => self.toast_success(format!("Key removed. {} still has one.", provider.key_variable), cx),
            false => self.toast_success("Key removed", cx),
        }
    }

    /// Where settings and sessions are.
    pub fn home(&self) -> &Path {
        &self.home
    }

    pub fn is_connected(&self, provider: Provider) -> bool {
        match provider.id {
            id if id == models::OLLAMA.id => self.ollama_models.is_some(),
            _ if provider.is_custom() => true,
            id => self.connected.as_ref().is_some_and(|connected| connected.contains(id)),
        }
    }

    /// Finds out which providers have a key, and whether Ollama runs.
    pub fn check_providers(&self, cx: &mut Context<Self>) {
        let generation = self.key_generation;
        let checked = self.bridge.run(cx, |backend| {
            let settings = backend.settings().ok();
            // The endpoint is for Ollama only when Ollama runs the model.
            let endpoint = settings
                .filter(|settings| models::provider_of(&settings.model) == Some(models::OLLAMA))
                .and_then(|settings| settings.endpoint);
            let has_key = |provider: &Provider| {
                let saved = backend.has_api_key(provider.key_model).unwrap_or(false);
                saved || env::var_os(provider.key_variable).is_some_and(|key| !key.is_empty())
            };
            let with_key =
                models::known_providers().filter(|provider| *provider != models::OLLAMA).filter(has_key);
            let ollama = ollama::installed_models(endpoint.as_deref()).ok();
            (with_key.map(|provider| provider.id).collect(), ollama)
        });
        cx.spawn(async move |app, cx| {
            let (connected, ollama) = checked.await;
            let _ = app.update(cx, |app, cx| {
                // A key saved or deleted during the check is newer than what the check read.
                if app.key_generation == generation {
                    app.connected = Some(connected);
                } else {
                    // Such as keys given as environment variables, which only the check finds.
                    app.check_providers(cx);
                }
                app.checks_done += 1;
                let (address, models) = ollama.unzip();
                app.ollama_models = models;
                app.update_groups();
                app.ollama_address = address.or(app.ollama_address.take());
                cx.notify();
            });
        })
        .detach();
    }

    // ---- Toasts ----

    /// A problem, in plain words: one sentence, with paths shortened to the file's name.
    pub fn toast(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        let text = words::error_sentence(&text.into());
        self.add_toast(text.into(), false, None, cx);
    }

    pub fn toast_success(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.add_toast(text.into(), true, None, cx);
    }

    fn add_toast(
        &mut self,
        text: SharedString,
        is_success: bool,
        archived: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.next_toast += 1;
        let id = self.next_toast;
        self.toasts.push(Toast {
            id,
            text,
            is_success,
            is_hovered: false,
            archived,
            archived_too: Vec::new(),
        });
        cx.notify();
        cx.spawn(async move |app, cx| {
            loop {
                cx.background_executor().timer(TOAST_TIME).await;
                let is_closed = app.update(cx, |app, cx| app.close_toast(id, cx));
                if is_closed.unwrap_or(true) {
                    return;
                }
            }
        })
        .detach();
    }

    /// Removes a toast, unless the mouse is on it.
    fn close_toast(&mut self, id: usize, cx: &mut Context<Self>) -> bool {
        self.toasts.retain(|toast| toast.id != id || toast.is_hovered);
        cx.notify();
        self.toasts.iter().all(|toast| toast.id != id)
    }

    /// Brings back the session that this toast says is archived.
    pub fn undo_archive(&mut self, toast: usize, cx: &mut Context<Self>) {
        let Some(place) = self.toasts.iter().position(|shown| shown.id == toast) else { return };
        let toast = self.toasts.remove(place);
        for session in toast.archived.iter().chain(&toast.archived_too) {
            self.bring_back_session(session, cx);
        }
    }

    pub fn hover_toast(&mut self, id: usize, is_hovered: bool) {
        if let Some(toast) = self.toasts.iter_mut().find(|toast| toast.id == id) {
            toast.is_hovered = is_hovered;
        }
    }
}

/// The session `step` places from the current one, in the order of the sidebar. From Home, the first going
/// down, and the last going up.
pub fn next_session<'a>(sessions: &'a [SessionInfo], current: Option<&str>, step: isize) -> Option<&'a str> {
    let groups = group_by_folder(sessions);
    let ids: Vec<&str> =
        groups.iter().flat_map(|group| &group.sessions).map(|session| session.id.as_str()).collect();
    let next = match ids.iter().position(|id| Some(*id) == current) {
        Some(place) => place.checked_add_signed(step)?,
        None if step < 0 => ids.len().checked_sub(1)?,
        None => 0,
    };
    ids.get(next).copied()
}
