//! A tour of the window for watching it, started with `CODEZ_DEMO=1`. It plays the app's own shortcuts and
//! keys from inside, one step every two seconds, with a caption at the bottom that names the step.
//!
//! It is safe on real data: no step deletes, archives, renames, edits a transcript, removes a key or sends
//! a message. What it opens it closes with Esc, and what it changes (text size, theme, window size) it puts
//! back. Only `CODEZ_DEMO_SEND=1` adds a step that sends one message to the model, in a new session.

use std::{env, time::Duration};

use gpui_kit::{
    AnyElement, AnyWindowHandle, App, AsyncApp, Entity, Global, Keystroke, Modifiers, Pixels, PlatformInput,
    ScrollDelta, ScrollEvent, SharedString, Size, Window, div, point, prelude::*, px, size,
};

use crate::{
    actions::{Run, ScrollChat, UserAction},
    app::{AppEvent, AppState, Pick, Route, SessionPopup},
    features::{
        settings::state::TEXT_SIZES,
        sidebar::subchats::{Folded, subchat_count},
    },
    preferences::ThemeChoice,
    theme::{TextStyles, colors, radius},
};

pub const DEMO_VAR: &str = "CODEZ_DEMO";
pub const SEND_VAR: &str = "CODEZ_DEMO_SEND";
/// Between two moves of the tour.
const PAUSE: Duration = Duration::from_millis(1900);
/// Between two typed letters.
const TYPING: Duration = Duration::from_millis(90);
/// The window is this wide in the narrow step.
const NARROW_WIDTH: f32 = 800.0;
const SENT_TEXT: &str = "Explain the project in 3 lines";

/// One thing the tour does, as the user would.
#[derive(Debug, Clone, PartialEq)]
pub enum Move {
    /// The shortcut of this action.
    Press(UserAction),
    /// Esc: closes what is open. Checked after, and closed for sure if Esc did not reach it.
    Close,
    /// Types this text in what has the keyboard, letter by letter.
    Type(&'static str),
    Scroll(ScrollChat),
    /// The mouse wheel over the page, down or up.
    Wheel {
        down: bool,
    },
    /// The last used chat of the current folder.
    OpenRecent,
    /// The Files tab of the side panel.
    FilesTab,
    /// Folds or unfolds the subchats of a chat that has some.
    ToggleSubchats,
    /// The menu of the session on screen.
    SessionMenu,
    /// The question before the session on screen is deleted. Only [`Move::Close`] answers it: Cancel.
    AskDelete,
    /// Picks two chats in the sidebar.
    PickTwo,
    /// The usage page, as the cost in the sidebar opens it.
    Usage,
    Look(Look),
    /// The window this wide, or back to its width before.
    Narrow,
    Widen,
    /// Types [`SENT_TEXT`] in the message box and sends it. Only with [`SEND_VAR`].
    Send,
    /// Back to the session that was on screen when the tour started.
    BackToStart,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Look {
    Larger,
    Light,
    Dark,
    /// The text size and theme from before the tour.
    Back,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub title: &'static str,
    /// Shown after the title. One letter is a shortcut with ⌘ (Ctrl elsewhere): `K` reads `⌘K`.
    pub keys: Option<&'static str>,
    pub moves: Vec<Move>,
}

fn step(title: &'static str, keys: Option<&'static str>, moves: &[Move]) -> Step {
    Step { title, keys, moves: moves.to_vec() }
}

/// The tour, in order. `send`: the one step that talks to the model.
pub fn steps(send: bool) -> Vec<Step> {
    use Move::*;
    use UserAction::*;
    let key = Some;
    let mut steps = vec![
        step("Home screen", key("N"), &[Press(NewSession)]),
        step("Open the last chat of this folder", None, &[OpenRecent]),
        step(
            "Scroll the chat",
            Some("PageDown / PageUp"),
            &[Scroll(ScrollChat::Top), Scroll(ScrollChat::PageDown), Scroll(ScrollChat::Bottom)],
        ),
        step("Command palette", key("K"), &[Press(OpenPalette), Type("set"), Close]),
        step("Model picker", key("M"), &[Press(SwitchModel), Close]),
        step("Find in the chat", key("F"), &[Press(FindInSession), Type("the"), Close]),
        step(
            "Side panel: terminal, then files",
            key("J"),
            &[Press(ToggleOutputPane), FilesTab, Press(ToggleOutputPane)],
        ),
        step("Sidebar off and on", key("B"), &[Press(ToggleSidebar), Press(ToggleSidebar)]),
        step("Fold and unfold subchats", None, &[ToggleSubchats, ToggleSubchats]),
        step("Session menu", None, &[Move::SessionMenu, Close]),
        step("Delete dialog, then Cancel", None, &[AskDelete, Close]),
        step("Pick two chats, then stop picking", None, &[PickTwo, Close]),
        step(
            "Settings and their pages",
            key(","),
            &[Press(OpenSettings), Wheel { down: true }, Wheel { down: true }, Wheel { down: false }, Close],
        ),
        step("Usage", None, &[Usage, Close]),
        step("Transcript", key("E"), &[Press(EditTranscript), Close]),
        step("Larger text, then back", None, &[Look(self::Look::Larger), Look(self::Look::Back)]),
        step(
            "Light and dark theme, then back",
            None,
            &[Look(self::Look::Light), Look(self::Look::Dark), Look(self::Look::Back)],
        ),
        step("Narrow window, then back", None, &[Narrow, Widen]),
    ];
    if send {
        steps.push(step("Send a message in a new session", key("N"), &[Press(NewSession), Send]));
    } else {
        steps.push(step("Back to the first chat", None, &[BackToStart]));
    }
    steps.push(step("Demo done", None, &[]));
    steps
}

/// `Demo 3/14: Command palette (⌘K)`
pub fn caption_of(step: &Step, index: usize, count: usize) -> String {
    let keys = step.keys.map(|keys| match keys.chars().count() {
        1 if crate::platform::MAIN_KEY == "⌘" => format!(" (⌘{keys})"),
        1 => format!(" ({} {keys})", crate::platform::MAIN_KEY),
        _ => format!(" ({keys})"),
    });
    let keys = keys.unwrap_or_default();
    format!("Demo {}/{count}: {}{keys}", index + 1, step.title)
}

pub fn is_wanted() -> bool {
    env::var(DEMO_VAR).is_ok_and(|value| value == "1")
}

/// The caption at the bottom of the window.
#[derive(Default)]
struct Caption(Option<SharedString>);

impl Global for Caption {}

/// The caption over the window, while the tour plays.
pub fn caption(cx: &App) -> Option<AnyElement> {
    let text = cx.try_global::<Caption>()?.0.clone()?;
    let colors = colors(cx);
    let pill = div()
        .px(px(12.0))
        .py(px(4.0))
        .rounded(radius::GROUP)
        .border_1()
        .border_color(colors.line)
        .bg(colors.card)
        .text_color(colors.ink)
        .text_caption()
        .child(text);
    Some(
        div()
            .absolute()
            .bottom(px(2.0))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(pill)
            .into_any_element(),
    )
}

/// Plays the tour once the window is there. Nothing happens without [`DEMO_VAR`].
pub fn start(app: Entity<AppState>, cx: &mut App) {
    if !is_wanted() {
        return;
    }
    let send = env::var(SEND_VAR).is_ok_and(|value| value == "1");
    cx.spawn(async move |cx: &mut AsyncApp| {
        // The window opens after `open_window` returns, and the sessions are read.
        cx.background_executor().timer(Duration::from_millis(1500)).await;
        let Some(window) = cx.update(|cx| cx.windows().first().copied()) else {
            eprintln!("[demo] no window, no tour");
            return;
        };
        let _ = window.update(cx, |_, window, cx| {
            cx.activate(true);
            window.activate_window();
        });
        let mut tour = Tour::new(app, send);
        tour.play(window, cx).await;
    })
    .detach();
}

/// What the tour changed, to put it back.
struct Tour {
    app: Entity<AppState>,
    send: bool,
    start_session: Option<String>,
    text_size: f32,
    theme: ThemeChoice,
    window_size: Option<Size<Pixels>>,
    /// The chat whose subchats are folded and unfolded.
    parent: Option<String>,
}

impl Tour {
    fn new(app: Entity<AppState>, send: bool) -> Self {
        Self {
            app,
            send,
            start_session: None,
            text_size: 14.0,
            theme: ThemeChoice::System,
            window_size: None,
            parent: None,
        }
    }

    async fn play(&mut self, window: AnyWindowHandle, cx: &mut AsyncApp) {
        let _ = window.update(cx, |_, _, cx| {
            let app = self.app.read(cx);
            self.start_session = app.current.clone();
            self.text_size = app.preferences.text_size;
            self.theme = app.preferences.theme;
        });
        let steps = steps(self.send);
        let count = steps.len();
        let (mut ran, mut skipped) = (0, 0);
        for (index, step) in steps.iter().enumerate() {
            let caption = caption_of(step, index, count);
            eprintln!("[demo] {caption}");
            let _ = window.update(cx, |_, window, cx| {
                cx.set_global(Caption(Some(caption.into())));
                window.refresh();
            });
            cx.background_executor().timer(PAUSE / 2).await;
            let mut skip = None;
            for one in &step.moves {
                if let Err(why) = self.play_move(one.clone(), window, cx).await {
                    skip = Some(why);
                    break;
                }
                cx.background_executor().timer(PAUSE).await;
            }
            match skip {
                Some(why) => {
                    skipped += 1;
                    eprintln!("[demo]   skipped: {why}");
                    // Whatever the step opened before it stopped.
                    let _ = window.update(cx, |_, window, cx| self.close_all(window, cx));
                }
                None => {
                    ran += 1;
                    eprintln!("[demo]   done");
                }
            }
        }
        eprintln!("[demo] finished: {ran} steps ran, {skipped} skipped");
        cx.background_executor().timer(PAUSE * 2).await;
        let _ = window.update(cx, |_, window, cx| {
            cx.set_global(Caption(None));
            window.refresh();
        });
    }

    /// `Err`: why it could not be done.
    async fn play_move(
        &mut self,
        one: Move,
        window: AnyWindowHandle,
        cx: &mut AsyncApp,
    ) -> Result<(), String> {
        match one {
            Move::Type(text) => {
                for letter in text.chars() {
                    window
                        .update(cx, |_, window, cx| window.dispatch_keystroke(keystroke(letter), cx))
                        .map_err(|error| error.to_string())?;
                    cx.background_executor().timer(TYPING).await;
                }
                Ok(())
            }
            Move::Close => {
                let pressed = window
                    .update(cx, |_, window, cx| self.press_escape(window, cx))
                    .map_err(|error| error.to_string())??;
                if pressed {
                    cx.background_executor().timer(Duration::from_millis(400)).await;
                    let _ = window.update(cx, |_, window, cx| {
                        if self.close_all(window, cx) {
                            eprintln!("[demo]   Esc did not close it: closed it as Cancel would");
                        }
                    });
                }
                Ok(())
            }
            Move::Send => {
                for letter in SENT_TEXT.chars() {
                    window
                        .update(cx, |_, window, cx| window.dispatch_keystroke(keystroke(letter), cx))
                        .map_err(|error| error.to_string())?;
                    cx.background_executor().timer(TYPING).await;
                }
                cx.background_executor().timer(PAUSE / 2).await;
                window
                    .update(cx, |_, window, cx| window.dispatch_keystroke(named_key("enter"), cx))
                    .map_err(|error| error.to_string())?;
                // Time to watch the answer come.
                cx.background_executor().timer(Duration::from_secs(12)).await;
                Ok(())
            }
            _ => window
                .update(cx, |_, window, cx| self.do_move(one.clone(), window, cx))
                .map_err(|e| e.to_string())?,
        }
    }

    fn do_move(&mut self, one: Move, window: &mut Window, cx: &mut App) -> Result<(), String> {
        let app = self.app.clone();
        let has_session = app.read(cx).session().is_some();
        let needs_session = || if has_session { Ok(()) } else { Err("no chat is open".to_string()) };
        match one {
            Move::Press(action) => {
                match action {
                    UserAction::FindInSession => {
                        needs_session()?;
                        let current = app.read(cx).current.clone().unwrap_or_default();
                        if app.read(cx).is_working(&current) {
                            // Its Esc would stop the agent if the find bar lost the keyboard.
                            return Err("the open chat is working".into());
                        }
                    }
                    UserAction::ToggleOutputPane | UserAction::EditTranscript => needs_session()?,
                    _ => {}
                }
                window.dispatch_action(Box::new(Run(action)), cx);
                Ok(())
            }
            Move::Scroll(to) => {
                needs_session()?;
                window.dispatch_action(Box::new(to), cx);
                Ok(())
            }
            Move::Wheel { down } => {
                let viewport = window.viewport_size();
                let position = point(viewport.width * 0.65, viewport.height * 0.5);
                let lines = if down { -12.0 } else { 12.0 };
                let event = ScrollEvent {
                    position,
                    delta: ScrollDelta::Lines(point(0.0, lines)),
                    ..Default::default()
                };
                window.dispatch_event(PlatformInput::Scroll(event), cx);
                Ok(())
            }
            Move::OpenRecent => {
                let state = app.read(cx);
                let folder = state.folder().map(ToOwned::to_owned);
                let recent = state
                    .sessions
                    .iter()
                    .filter(|session| !session.is_archived && session.parent.is_none())
                    .find(|session| folder.as_ref().is_none_or(|folder| &session.folder == folder))
                    .map(|session| session.id.clone())
                    .ok_or("this folder has no chat")?;
                app.update(cx, |app, cx| app.open_session(&recent, cx));
                Ok(())
            }
            Move::FilesTab => {
                needs_session()?;
                // The last file it wrote: an empty name picks none, so the list shows the last.
                app.update(cx, |_, cx| cx.emit(AppEvent::ShowFile(String::new())));
                Ok(())
            }
            Move::ToggleSubchats => {
                if self.parent.is_none() {
                    let sessions = &app.read(cx).sessions;
                    self.parent = sessions
                        .iter()
                        .filter(|session| !session.is_archived && session.parent.is_none())
                        .find(|session| subchat_count(session, sessions) > 0)
                        .map(|session| session.id.clone());
                }
                let parent = self.parent.clone().ok_or("no chat has subchats")?;
                cx.update_default_global::<Folded, _>(|folded, _| folded.toggle(&parent));
                app.update(cx, |_, cx| cx.notify());
                window.refresh();
                Ok(())
            }
            Move::SessionMenu => {
                needs_session()?;
                let id = app.read(cx).current.clone().unwrap_or_default();
                let place = point(px(150.0), px(140.0));
                app.update(cx, |app, cx| app.open_popup(SessionPopup::Menu { id, place }, cx));
                Ok(())
            }
            Move::AskDelete => {
                needs_session()?;
                let id = app.read(cx).current.clone().unwrap_or_default();
                if app.read(cx).is_working(&id) {
                    return Err("the open chat is working".into());
                }
                app.update(cx, |app, cx| app.ask_to_delete(&id, cx));
                Ok(())
            }
            Move::PickTwo => {
                let state = app.read(cx);
                let two: Vec<String> = state
                    .sessions
                    .iter()
                    .filter(|session| !session.is_archived && session.parent.is_none())
                    .filter(|session| !state.is_working(&session.id))
                    .take(2)
                    .map(|session| session.id.clone())
                    .collect();
                let [first, second] = two.as_slice() else { return Err("fewer than two chats".into()) };
                let (first, second) = (first.clone(), second.clone());
                app.update(cx, |app, cx| {
                    app.start_selection(&first, cx);
                    app.select_session(&second, Pick::Toggle, cx);
                });
                Ok(())
            }
            Move::Usage => {
                app.update(cx, |app, cx| app.show(Route::Usage, cx));
                Ok(())
            }
            Move::Look(look) => {
                let (text_size, theme) = (self.text_size, self.theme);
                app.update(cx, |app, cx| {
                    app.save_preferences(
                        |preferences| match look {
                            Look::Larger => {
                                preferences.text_size = (text_size + 3.0).min(*TEXT_SIZES.end());
                            }
                            Look::Light => preferences.theme = ThemeChoice::Light,
                            Look::Dark => preferences.theme = ThemeChoice::Dark,
                            Look::Back => {
                                preferences.text_size = text_size;
                                preferences.theme = theme;
                            }
                        },
                        cx,
                    )
                });
                Ok(())
            }
            Move::Narrow => {
                if window.is_fullscreen() || window.is_maximized() {
                    return Err("the window is full screen or maximized".into());
                }
                let shown = window.viewport_size();
                if f32::from(shown.width) <= NARROW_WIDTH {
                    return Err("the window is narrow already".into());
                }
                self.window_size = Some(shown);
                window.resize(size(px(NARROW_WIDTH), shown.height));
                Ok(())
            }
            Move::Widen => {
                let shown = self.window_size.take().ok_or("the window was not made narrow")?;
                window.resize(shown);
                Ok(())
            }
            Move::BackToStart => {
                let id = self.start_session.clone().ok_or("no chat was open at the start")?;
                if app.read(cx).session_info(&id).is_none() {
                    return Err("the first chat is gone".into());
                }
                app.update(cx, |app, cx| app.open_session(&id, cx));
                Ok(())
            }
            Move::Type(_) | Move::Close | Move::Send => unreachable!("played in play_move"),
        }
    }

    /// Esc, unless it could stop the agent: with nothing open, Esc stops the chat on screen.
    /// `Ok(false)`: nothing to close.
    fn press_escape(&self, window: &mut Window, cx: &mut App) -> Result<bool, String> {
        let app = self.app.read(cx);
        let is_open = app.overlay.is_some()
            || app.popup.is_some()
            || app.selection.is_some()
            || app.route != Route::Session;
        let current = app.current.clone().unwrap_or_default();
        if !is_open && app.is_working(&current) {
            return Err("the open chat is working, and Esc would stop it".into());
        }
        window.dispatch_keystroke(named_key("escape"), cx);
        Ok(is_open)
    }

    /// Closes what the app still has open, as Cancel and Back do. `true` if something was open.
    fn close_all(&self, window: &mut Window, cx: &mut App) -> bool {
        let app = self.app.read(cx);
        let was_open = app.overlay.is_some()
            || app.popup.is_some()
            || app.selection.is_some()
            || app.route != Route::Session;
        self.app.update(cx, |app, cx| {
            if app.overlay.is_some() {
                app.close_overlay(cx);
            }
            if app.popup.is_some() {
                // Never the button that deletes: only closing the question.
                app.close_popup(cx);
            }
            app.end_selection(cx);
            if app.route != Route::Session {
                app.show(Route::Session, cx);
            }
        });
        window.refresh();
        was_open
    }
}

fn keystroke(letter: char) -> Keystroke {
    let key = match letter {
        ' ' => "space".to_string(),
        letter => letter.to_lowercase().to_string(),
    };
    let modifiers = Modifiers { shift: letter.is_uppercase(), ..Modifiers::default() };
    Keystroke { modifiers, key, key_char: Some(letter.to_string()) }
}

fn named_key(key: &str) -> Keystroke {
    Keystroke { modifiers: Modifiers::default(), key: key.into(), key_char: None }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Actions that change or lose the user's data, or wait for a system dialog.
    const UNSAFE: [UserAction; 3] = [UserAction::RenameSession, UserAction::OpenFolder, UserAction::Stop];

    fn all_moves(send: bool) -> Vec<Move> {
        steps(send).into_iter().flat_map(|step| step.moves).collect()
    }

    #[test]
    fn nothing_is_sent_without_the_send_flag() {
        assert!(!all_moves(false).contains(&Move::Send));
        assert_eq!(all_moves(true).iter().filter(|one| **one == Move::Send).count(), 1);
    }

    #[test]
    fn no_step_renames_stops_or_asks_for_a_folder() {
        for send in [false, true] {
            for one in all_moves(send) {
                if let Move::Press(action) = one {
                    assert!(!UNSAFE.contains(&action), "{action:?} is not for a tour");
                }
            }
        }
    }

    #[test]
    fn what_a_step_opens_it_closes() {
        let opens = |one: &Move| {
            matches!(
                one,
                Move::Press(
                    UserAction::OpenPalette
                        | UserAction::SwitchModel
                        | UserAction::FindInSession
                        | UserAction::OpenSettings
                        | UserAction::EditTranscript
                ) | Move::SessionMenu
                    | Move::AskDelete
                    | Move::PickTwo
                    | Move::Usage
            )
        };
        for step in steps(false) {
            if step.moves.iter().any(opens) {
                assert_eq!(step.moves.last(), Some(&Move::Close), "{} leaves it open", step.title);
            }
        }
    }

    #[test]
    fn the_delete_question_is_only_ever_cancelled() {
        for step in steps(true) {
            if let Some(at) = step.moves.iter().position(|one| *one == Move::AskDelete) {
                assert_eq!(step.moves.get(at + 1), Some(&Move::Close), "{}", step.title);
            }
        }
    }

    #[test]
    fn toggles_and_looks_end_as_they_started() {
        for step in steps(false) {
            let count = |wanted: Move| step.moves.iter().filter(|one| **one == wanted).count();
            for action in [UserAction::ToggleOutputPane, UserAction::ToggleSidebar] {
                assert_eq!(count(Move::Press(action)) % 2, 0, "{}", step.title);
            }
            assert_eq!(count(Move::ToggleSubchats) % 2, 0, "{}", step.title);
            assert_eq!(count(Move::Narrow), count(Move::Widen), "{}", step.title);
            let changes_look =
                step.moves.iter().any(|one| matches!(one, Move::Look(look) if *look != Look::Back));
            if changes_look {
                assert_eq!(step.moves.last(), Some(&Move::Look(Look::Back)), "{}", step.title);
            }
        }
    }

    #[test]
    fn the_tour_starts_home_and_ends_done() {
        let steps = steps(false);
        assert_eq!(steps.first().map(|step| step.title), Some("Home screen"));
        assert_eq!(steps.last().map(|step| step.title), Some("Demo done"));
        assert_eq!(
            caption_of(&steps[3], 3, 20),
            format!(
                "Demo 4/20: Command palette ({}K)",
                if crate::platform::MAIN_KEY == "⌘" { "⌘" } else { "Ctrl " }
            )
        );
    }
}
