//! What the whole window knows: the sessions, the settings, and which screen is shown.
//!
//! Every feature reads this and calls its methods. Features never call each other.

mod background;
mod session_actions;

use std::{
    collections::{HashMap, HashSet},
    env,
    ops::Range,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use anyhow::Result;
use codez_backend::domain::{Event, SearchHit, SessionDetails, SessionInfo, Settings, TaskEnd};
use gpui_kit::{
    App, Context, Entity, EventEmitter, Global, PathPromptOptions, SharedString, Task, prelude::*,
};

pub use crate::features::session::state::{
    Command, CommandResult, Ending, Entry, Failure, Row, SessionState, Status,
};
use crate::features::session::words;
pub use crate::features::sidebar::folders::{FolderGroup, folder_name, group_by_folder};
pub use session_actions::SessionPopup;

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
    FocusComposer,
    /// Show the commands at these places among the commands, in the side panel.
    ShowCommands(Range<usize>),
    /// Show this file in the side panel. The name is the one in the command.
    ShowFile(String),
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
}

const TOAST_TIME: Duration = Duration::from_secs(4);

pub struct AppState {
    home: PathBuf,
    bridge: Bridge,
    pub route: Route,
    pub overlay: Option<Overlay>,
    /// The menu of a session, or what it opened.
    pub popup: Option<SessionPopup>,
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
    /// Goes up when a key is saved, so that an older check of the keys does not undo it.
    key_generation: u64,
    pub toasts: Vec<Toast>,
    next_toast: usize,
    background: BackgroundList,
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
        Self {
            route: if preferences.onboarded { Route::Session } else { Route::Onboarding },
            home,
            bridge,
            overlay: None,
            popup: None,
            preferences,
            settings,
            sessions,
            current: None,
            open: HashMap::new(),
            loading_since: None,
            connected: None,
            rejected: HashSet::new(),
            key_generation: 0,
            ollama_models: None,
            ollama_address: None,
            toasts: Vec::new(),
            next_toast: 0,
            background: BackgroundList::default(),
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
        if self.route == Route::Onboarding {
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
            UserAction::OpenSettings => self.show(Route::Settings, cx),
            UserAction::FindInSession if self.route == Route::Session && self.session().is_some() => {
                self.overlay = None;
                cx.emit(AppEvent::FindInSession);
                cx.notify();
            }
            UserAction::FindInSession => {}
            UserAction::Stop if self.overlay.is_some() => self.close_overlay(cx),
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
        match info.and_then(|info| info.last_task.as_ref()) {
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
                        Some(session) => session.messages = details.messages,
                        None => drop(app.open.insert(id, SessionState::new(details))),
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

    /// Opens the session `step` places further in the list.
    fn step_session(&mut self, step: isize, cx: &mut Context<Self>) {
        if let Some(id) = next_session(&self.sessions, self.current.as_deref(), step) {
            let id = id.to_owned();
            self.open_session(&id, cx);
        }
    }

    // ---- Tasks ----

    /// Sends a message to the current session, or to a new one in the current folder.
    pub fn send(&mut self, text: &str, cx: &mut Context<Self>) {
        if text.trim().is_empty() || self.session().is_some_and(SessionState::is_working) {
            return;
        }
        let Some(id) = self.current.clone().or_else(|| self.create_session(cx)) else { return };
        let Some(session) = self.open.get_mut(&id) else { return };
        session.start(text, Instant::now());
        self.route = Route::Session;
        cx.notify();

        let started = self.bridge.run(cx, {
            let (id, text) = (id.clone(), text.to_owned());
            move |backend| backend.send(&id, &text)
        });
        cx.spawn(async move |app, cx| {
            let mut events = match started.await {
                Ok(events) => events,
                Err(error) => {
                    let failed = Event::Failed { message: format!("{error:#}") };
                    let _ = app.update(cx, |app, cx| app.take_events(&id, vec![failed], cx));
                    return;
                }
            };
            while let Some(batch) = next_events(&mut events).await {
                if app.update(cx, |app, cx| app.take_events(&id, batch, cx)).is_err() {
                    return;
                }
            }
        })
        .detach();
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
                self.open.insert(id.clone(), SessionState::new(details));
                self.current = Some(id.clone());
                Some(id)
            }
            Err(error) => {
                self.toast(format!("{error:#}"), cx);
                None
            }
        }
    }

    /// The events of a task of session `id`, which also carry those of its subchats.
    fn take_events(&mut self, id: &str, events: Vec<Event>, cx: &mut Context<Self>) {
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
                None => self.sessions.insert(0, info),
            }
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
        session.apply(event, Instant::now());
    }

    /// The agent of a session started a subchat, or sent one a follow-up. Returns its id.
    fn start_subchat(&mut self, details: SessionDetails, text: &str) -> String {
        let id = details.info.id.clone();
        let mut session = SessionState::new(details);
        session.start(text, Instant::now());
        self.open.insert(id.clone(), session);
        id
    }

    /// Reads the list again, for the new dates and order.
    /// Off the window's thread: it reads a file for each session.
    fn refresh_sessions(&mut self, cx: &mut Context<Self>) {
        let listed = self.bridge.run(cx, |backend| backend.list_sessions());
        cx.spawn(async move |app, cx| {
            if let Ok(sessions) = listed.await {
                let _ = app.update(cx, |app, cx| {
                    app.sessions = sessions;
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// Stops the task of the current session. Its last event then says so.
    pub fn stop(&mut self, cx: &mut Context<Self>) {
        let Some(id) = &self.current else { return };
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
        self.sessions.iter_mut().filter(|session| session.id == id).for_each(&edit);
        if let Some(session) = self.open.get_mut(id) {
            edit(&mut session.info);
        }
    }

    pub fn save_preferences(&mut self, edit: impl FnOnce(&mut Preferences), cx: &mut Context<Self>) {
        let look = (self.preferences.theme, self.preferences.text_size);
        edit(&mut self.preferences);
        if let Err(error) = self.preferences.save(&self.home) {
            self.toast(format!("The change could not be saved: {error:#}"), cx);
        }
        if look != (self.preferences.theme, self.preferences.text_size) {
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
        cx.notify();
        Ok(())
    }

    /// Where settings and sessions are.
    pub fn home(&self) -> &Path {
        &self.home
    }

    pub fn is_connected(&self, provider: Provider) -> bool {
        match provider.id {
            id if id == models::OLLAMA.id => self.ollama_models.is_some(),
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
            let with_key = models::providers().filter(|provider| *provider != models::OLLAMA).filter(has_key);
            let ollama = ollama::installed_models(endpoint.as_deref()).ok();
            (with_key.map(|provider| provider.id).collect(), ollama)
        });
        cx.spawn(async move |app, cx| {
            let (connected, ollama) = checked.await;
            let _ = app.update(cx, |app, cx| {
                // A key saved or deleted during the check is newer than what the check read.
                if app.key_generation == generation {
                    app.connected = Some(connected);
                }
                let (address, models) = ollama.unzip();
                app.ollama_models = models;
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
        self.toasts.push(Toast { id, text, is_success, is_hovered: false, archived });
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
        if let Some(session) = self.toasts.remove(place).archived {
            self.bring_back_session(&session, cx);
        }
    }

    pub fn hover_toast(&mut self, id: usize, is_hovered: bool) {
        if let Some(toast) = self.toasts.iter_mut().find(|toast| toast.id == id) {
            toast.is_hovered = is_hovered;
        }
    }
}

/// The session `step` places from the current one, in the order of the sidebar. From Home, the first.
pub fn next_session<'a>(sessions: &'a [SessionInfo], current: Option<&str>, step: isize) -> Option<&'a str> {
    let groups = group_by_folder(sessions);
    let ids: Vec<&str> =
        groups.iter().flat_map(|group| &group.sessions).map(|session| session.id.as_str()).collect();
    let next = match ids.iter().position(|id| Some(*id) == current) {
        Some(place) => place.checked_add_signed(step)?,
        None => 0,
    };
    ids.get(next).copied()
}
