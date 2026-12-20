//! Where the user writes: the text field, what to send next, and the bar with the controls.

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::Arc,
};

use codez_backend::attachments::MAX_PICTURES;

use gpui_kit::{
    AnyView, App, Bounds, ClickEvent, Context, Div, Entity, Focusable, Pixels, SharedString, Window,
    component::input::{Backspace, IndentInline, InputEvent, MoveDown, MoveUp, Textarea, TextareaState},
    div,
    prelude::*,
    px,
};

use super::{
    attach_box::append_within,
    attachments::{Draft, Item, mention_at},
    context::{ContextMeter, ContextWarning},
    controls::Fit,
    recall::{Arrow, recall},
};
use crate::{
    actions::{Run, UserAction},
    app::{AppEvent, AppState, Route, SessionState},
    theme::{
        TextStyles, colors, mix, motion, radius,
        tokens::{TEXTAREA_PADDING, hex, low_shadow, ring, scaled, shadow, text_size, tile},
    },
};

const MOST_LINES: usize = 12;

/// The `@` word being written, and the file picked in its list.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Mention {
    /// Where the `@` is in the text.
    pub start: usize,
    pub query: String,
    pub selected: usize,
    /// The files that fit the query, found again only when the query or the files change.
    pub matches: Vec<String>,
}
/// The height of a line on Home.
const HOME_LINE: f32 = 24.0;

pub struct Composer {
    pub(super) app: Entity<AppState>,
    pub(super) input: Entity<TextareaState>,
    placeholder: &'static str,
    /// The session the text is for. `None` on Home.
    session: Option<String>,
    /// What was added to the text: pictures, files, pages.
    pub(super) items: Vec<Item>,
    /// The messages that are not sent yet, of the other sessions and Home.
    pub(super) drafts: HashMap<Option<String>, Draft>,
    /// The sent message that an arrow key brought back, counted from the last one.
    recalled: Option<usize>,
    /// What went wrong with the last thing the user did, until they do something else.
    pub(super) problem: Option<SharedString>,
    /// The text when a message came back with its problem. Putting it back in the box is no change by the user,
    /// so the problem stays until the text is changed.
    problem_text: Option<String>,
    /// A link that was pasted alone, which can be added as a page.
    pub(super) offered_page: Option<String>,
    /// The list of files that `@` opened.
    pub(super) mention: Option<Mention>,
    /// The files of a folder for `@`, once they were read.
    pub(super) project_files: Option<(PathBuf, Arc<Vec<String>>)>,
    /// While the files of the folder are read.
    pub(super) files_loading: bool,
    /// Counts the times the files were asked for, so that an older answer cannot replace a newer one.
    pub(super) files_asked: u64,
    /// The file each dropped, pasted or picked item came from, by item id, so a picture is not added twice.
    pub(super) sources: HashMap<u64, PathBuf>,
    /// The id of the picture that is shown large, and the focus that Esc closes it from.
    pub(super) model_picker: AnyView,
    pub(super) meter: Entity<ContextMeter>,
    warning: Entity<ContextWarning>,
    /// Where the controls are in the window, as of the last time they were drawn.
    pub(super) bar: Bounds<Pixels>,
    pub(super) fit: Fit,
}

impl Composer {
    pub fn new(
        app: Entity<AppState>,
        model_picker: AnyView,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let placeholder = placeholder(app.read(cx));
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(1, MOST_LINES)
                .submit_on_enter(true)
                .placeholder(placeholder)
        });
        if app.read(cx).route == Route::Session {
            input.update(cx, |input, cx| input.focus(window, cx));
        }
        cx.subscribe_in(&input, window, Self::on_input).detach();
        // A click can take the cursor out of the `@` word without a change of the text, and then the list of
        // files closes at once. Only the start of the word is compared, because this can come before the news
        // of a change of the text, which narrows the list.
        cx.observe(&input, |composer: &mut Self, input, cx| {
            let Some(start) = composer.mention.as_ref().map(|mention| mention.start) else { return };
            let input = input.read(cx);
            if mention_at(&input.value(), input.cursor()).is_none_or(|(at, _)| at != start) {
                composer.mention = None;
                cx.notify();
            }
        })
        .detach();
        cx.subscribe_in(&app, window, Self::on_app_event).detach();
        cx.observe_in(&app, window, Self::follow_app).detach();
        Self {
            meter: cx.new(|cx| ContextMeter::new(app.clone(), window, cx)),
            warning: cx.new(|cx| ContextWarning::new(app.clone(), window, cx)),
            session: app.read(cx).current.clone(),
            app,
            input,
            placeholder,
            items: Vec::new(),
            drafts: HashMap::new(),
            recalled: None,
            problem: None,
            problem_text: None,
            offered_page: None,
            mention: None,
            project_files: None,
            files_loading: false,
            files_asked: 0,
            sources: HashMap::new(),
            model_picker,
            bar: Bounds::default(),
            // Until the bar is measured, right after it is drawn the first time.
            fit: Fit { effort_text: true, meter_text: true },
        }
    }

    fn on_input(
        &mut self,
        _: &Entity<TextareaState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            // With no file that fits, the `@` word is only a word, and Enter sends.
            InputEvent::PressEnter { shift: false, .. } => {
                self.drop_moved_mention(cx);
                if self.mention_matches().is_empty() {
                    self.mention = None;
                    self.send(window, cx)
                } else {
                    self.pick_mention(None, window, cx)
                }
            }
            InputEvent::Change => {
                let text = self.input.read(cx).value();
                if self.problem_text.as_deref() != Some(text.as_ref()) {
                    self.problem = None;
                    self.problem_text = None;
                }
                self.follow_mention(cx);
                self.follow_offered_page(cx);
                cx.notify();
            }
            // The border shows it.
            InputEvent::Focus | InputEvent::Blur => cx.notify(),
            _ => {}
        }
    }

    fn on_app_event(
        &mut self,
        _: &Entity<AppState>,
        event: &AppEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if *event == AppEvent::FindInSession {
            return;
        }
        // The event can come before the news that another session is shown.
        self.follow_session(window, cx);
        // Not for what another session gets back, nor for the side panel.
        let focus = match event {
            AppEvent::FocusComposer | AppEvent::FillComposer(_) => true,
            AppEvent::GiveBack(session, _) | AppEvent::NotSent(session, _, _) => *session == self.session,
            _ => false,
        };
        match event {
            // What the user typed already stays.
            AppEvent::FillComposer(text) => {
                let typed = self.input.read(cx).value().trim_end().to_owned();
                let text = if typed.is_empty() { text.clone() } else { format!("{typed}\n\n{text}") };
                self.set_text(&text, window, cx)
            }
            AppEvent::GiveBack(session, draft) if *session == self.session => {
                self.give_back(draft.clone(), window, cx);
            }
            AppEvent::NotSent(session, draft, problem) if *session == self.session => {
                self.give_back(draft.clone(), window, cx);
                let problem = match self.problem.take() {
                    Some(left_out) => format!("{problem} {left_out}"),
                    None => problem.clone(),
                };
                self.problem = Some(problem.into());
                self.problem_text = Some(self.input.read(cx).value().to_string());
            }
            AppEvent::GiveBack(session, draft) | AppEvent::NotSent(session, draft, _) => {
                let other = self.drafts.entry(session.clone()).or_default();
                if append_within(other, draft.clone()) {
                    self.app.update(cx, |app, cx| app.toast(pictures_left_out(), cx));
                }
            }
            _ => {}
        }
        if focus {
            self.input.update(cx, |input, cx| input.focus(window, cx));
        }
    }

    /// Puts a draft behind the one in the box. Pictures beyond the most that fit in one message are left
    /// out, and the problem says so.
    pub(super) fn give_back(&mut self, draft: Draft, window: &mut Window, cx: &mut Context<Self>) {
        let mut current = self.draft(cx);
        let is_cut = append_within(&mut current, draft);
        self.set_draft(current, window, cx);
        if is_cut {
            self.problem = Some(pictures_left_out().into());
        }
    }

    fn follow_app(&mut self, _: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) {
        self.follow_session(window, cx);
        self.update_placeholder(window, cx);
        cx.notify();
    }

    /// Each session keeps its own text, and so does Home.
    fn follow_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let session = self.app.read(cx).current.clone();
        if session == self.session {
            return;
        }
        let draft = self.drafts.remove(&session).unwrap_or_default();
        let left = std::mem::replace(&mut self.session, session);
        let current = self.draft(cx);
        if !current.is_empty() {
            self.drafts.insert(left, current);
        }
        self.set_draft(draft, window, cx);
    }

    /// The text and what was added to it.
    pub(super) fn draft(&self, cx: &App) -> Draft {
        Draft { text: self.input.read(cx).value().to_string(), items: self.items.clone() }
    }

    /// The same as an empty [`Self::draft`], without copying it. It runs on every frame, so the text is read
    /// where it is kept.
    pub(super) fn has_nothing_to_send(&self, cx: &App) -> bool {
        self.items.is_empty() && self.input.read(cx).text().chars().all(char::is_whitespace)
    }

    fn set_draft(&mut self, draft: Draft, window: &mut Window, cx: &mut Context<Self>) {
        self.items = draft.items;
        // Only items that are still in a box need their source, so the map does not grow for the whole run.
        let drafts = self.drafts.values().flat_map(|draft| &draft.items);
        let kept: HashSet<u64> = self.items.iter().chain(drafts).map(|item| item.id).collect();
        self.sources.retain(|id, _| kept.contains(id));
        self.problem = None;
        self.offered_page = None;
        self.mention = None;
        self.set_text(&draft.text, window, cx);
        cx.notify();
    }

    pub(super) fn set_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.recalled = None;
        self.input.update(cx, |input, cx| {
            input.set_value("", window, cx);
            // Unlike `set_value`, this leaves the cursor behind the text.
            input.insert(text.to_owned(), window, cx);
        });
    }

    fn update_placeholder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let placeholder = placeholder(self.app.read(cx));
        if placeholder != self.placeholder {
            self.placeholder = placeholder;
            self.input.update(cx, |input, cx| input.set_placeholder(placeholder, window, cx));
        }
    }

    pub(super) fn set_bar(&mut self, bar: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        if bar == self.bar {
            return;
        }
        self.bar = bar;
        self.fit = Fit::of(bar.size.width.into(), self.app.read(cx).preferences.text_size);
        let is_short = !self.fit.meter_text;
        self.meter.update(cx, |meter, cx| meter.set_short(is_short, cx));
        self.update_placeholder(window, cx);
        cx.notify();
    }

    /// Up and down go through the sent messages, as long as the user has not written anything. With the
    /// list of `@` open, they go through its files.
    fn on_arrow(&mut self, arrow: Arrow, window: &mut Window, cx: &mut Context<Self>) {
        self.drop_moved_mention(cx);
        if !self.mention_matches().is_empty() {
            self.move_mention(arrow, cx);
            cx.stop_propagation();
            return;
        }
        if !self.items.is_empty() {
            return;
        }
        let text = self.input.read(cx).value();
        let Some(session) = self.app.read(cx).session() else { return };
        let Some(next) = recall(session, self.recalled, &text, arrow) else { return };
        let text = next.and_then(|back| session.sent_message(back)).unwrap_or_default().to_owned();
        self.set_text(&text, window, cx);
        self.recalled = next;
        cx.stop_propagation();
    }

    pub fn text(&self, cx: &App) -> SharedString {
        self.input.read(cx).value()
    }

    pub(super) fn is_working(&self, cx: &App) -> bool {
        self.app.read(cx).session().is_some_and(SessionState::is_working)
    }

    /// While a task runs, the message waits for the AI's next step. It stays in the box if it could not be
    /// sent, for example because there is no folder.
    fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut draft = self.draft(cx);
        draft.text = draft.text.trim().to_owned();
        if draft.is_empty() {
            return;
        }
        if let Some(problem) = draft.problem().map(String::from).or_else(|| self.pdf_problem(&draft, cx)) {
            self.problem = Some(problem.into());
            cx.notify();
            return;
        }
        if self.app.update(cx, |app, cx| app.send(draft, cx)) {
            self.set_draft(Draft::default(), window, cx);
        }
    }

    pub(super) fn send_or_stop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_working(cx) { self.app.update(cx, AppState::stop) } else { self.send(window, cx) }
    }

    pub(super) fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| input.focus(window, cx));
    }

    /// Texts to send next. A click only fills the composer.
    fn follow_ups(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let session = self.app.read(cx).session();
        let texts = session.map(|session| session.follow_ups().to_vec()).unwrap_or_default();
        let shown = if texts.is_empty() { 0.0 } else { 1.0 };
        let shown = motion::glide("follow-ups", shown, motion::GENTLE, window, cx);
        if texts.is_empty() {
            return None;
        }
        let (text_color, ink) = (colors(cx).secondary, colors(cx).ink);
        let (hovered, pressed) = (colors(cx).fill, colors(cx).line);
        let chips = texts.into_iter().map(|text| {
            div()
                .id(text)
                .flex()
                .items_center()
                .h(px(26.0))
                .px(px(10.0))
                .rounded(radius::PILL)
                .text_size(scaled(13.0))
                .text_color(text_color)
                .cursor_pointer()
                .hover(move |chip| chip.bg(hovered).text_color(ink))
                .active(move |chip| chip.bg(pressed))
                .child(text)
                .on_click(cx.listener(move |composer, _, _, cx| {
                    let fill = AppEvent::FillComposer(text.into());
                    composer.app.update(cx, |_, cx| cx.emit(fill));
                }))
        });
        let chips = div().flex().flex_wrap().gap(px(4.0)).ml(px(5.0)).pb(px(8.0)).children(chips);
        Some(motion::rise(chips, shown))
    }

    fn card(&self, is_home: bool, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let is_focused = self.input.read(cx).focus_handle(cx).is_focused(window);
        let focused = if is_focused { 1.0 } else { 0.0 };
        let focused = motion::glide("focused", focused, motion::STANDARD, window, cx);
        let colors = colors(cx).clone();
        let composer = cx.entity().downgrade();
        let field = Textarea::new(&self.input).appearance(false).on_paste(move |item, window, cx| {
            composer.update(cx, |composer, cx| composer.on_paste(item, window, cx)).unwrap_or(false)
        });
        let field = match is_home {
            true => field.text_size(scaled(16.0)).line_height(scaled(HOME_LINE)),
            false => field.text_size(scaled(text_size::COMPOSER)).line_height(scaled(22.5)),
        };
        let padding = TEXTAREA_PADDING;
        let focus = cx.listener(|composer, _: &ClickEvent, window, cx| {
            composer.input.update(cx, |input, cx| input.focus(window, cx));
        });
        let text = div()
            .id("text")
            .cursor_text()
            .on_click(focus)
            // Captured, because the field uses these keys too.
            .capture_action(cx.listener(|composer, _: &MoveUp, window, cx| {
                composer.on_arrow(Arrow::Up, window, cx);
            }))
            .capture_action(cx.listener(|composer, _: &MoveDown, window, cx| {
                composer.on_arrow(Arrow::Down, window, cx);
            }))
            .capture_action(cx.listener(|composer, _: &IndentInline, window, cx| {
                composer.drop_moved_mention(cx);
                if !composer.mention_matches().is_empty() {
                    composer.pick_mention(None, window, cx);
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|composer, _: &Backspace, _, cx| {
                // At the start of the text, Backspace takes out the last thing that was added.
                let input = composer.input.read(cx);
                if input.selected_range().is_empty() && input.cursor() == 0 && composer.items.pop().is_some()
                {
                    composer.problem = None;
                    cx.notify();
                    cx.stop_propagation();
                }
            }))
            .child(div().mx(px(-padding.0)).my(px(-padding.1)).child(field));
        let card =
            div().flex().flex_col().w_full().bg(colors.composer).text_color(colors.composer_text).border_1();
        let controls = self.controls(is_home, window, cx);
        let items = self.items_row(cx);
        if !is_home {
            return card
                .gap(px(12.0))
                // The send button is as far from the right edge as from the bottom, and the text starts where
                // the chat's text does.
                .pt(px(15.0))
                .pr(px(11.0))
                .pb(px(11.0))
                .pl(px(14.0))
                .rounded(px(super::view::COMPOSER_CORNER))
                .border_color(mix(colors.composer_hairline, colors.composer_edge, focused))
                .shadow(low_shadow())
                .children(items)
                .child(text.py(px(2.0)))
                .child(controls);
        }
        // The box to write in is the main thing on Home, so it shows that it has the cursor.
        let accent = hex(tile::BLUE);
        card.gap(px(8.0))
            .pt(px(17.0))
            .pr(px(11.0))
            .pb(px(11.0))
            .pl(px(19.0))
            .rounded(px(24.0))
            .border_color(mix(colors.composer_edge, accent.opacity(0.6), focused))
            .shadow(vec![ring(accent.opacity(0.1 * focused), 4.0), shadow(0.05, 8.0, 24.0)])
            .children(items)
            .child(text.min_h(scaled(3.0 * HOME_LINE)))
            .child(div().ml(px(-10.0)).child(controls))
    }

    fn notice(&self, window: &mut Window, cx: &mut App) -> Div {
        const CARE: &str = "AI can make mistakes. Please review carefully.";
        let notice = div().flex().items_center().justify_center().h(px(28.0));
        let notice = notice.text_caption().text_color(colors(cx).secondary);
        if let Some(problem) = &self.problem {
            return notice.text_color(colors(cx).stop_text).child(problem.clone());
        }
        let (number, text) = match self.is_working(cx) {
            false => (0.0, CARE),
            true => (1.0, "Enter adds it to the task. Esc stops."),
        };
        // A new text fades in while the number moves to its own.
        let moved = motion::glide("notice", number, motion::STANDARD, window, cx);
        notice.opacity(1.0 - (number - moved).abs().min(1.0)).child(text)
    }
}

/// Why some pictures of a draft that came back are not in the box.
fn pictures_left_out() -> String {
    format!("At most {MAX_PICTURES} pictures fit in one message; the others were left out.")
}

fn placeholder(app: &AppState) -> &'static str {
    match app.session() {
        Some(session) if session.is_working() => "Add to the task",
        Some(session) if session.open_question().is_some() => "Pick an answer above, or write your own",
        _ if app.current.is_some() => "Ask a follow-up",
        _ => "What should Codez do in this folder?",
    }
}

impl Render for Composer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_home = self.app.read(cx).current.is_none();
        // The cursor may have left the `@` word without a change of the text.
        self.drop_moved_mention(cx);
        // Esc is the Stop shortcut. It closes the list of files or a problem first. The large view of a picture
        // handles Esc itself.
        let escape = cx.listener(|composer, action: &Run, _window, cx| {
            if action.0 != UserAction::Stop {
                return;
            }
            if composer.mention.take().is_some() {
                cx.notify();
                cx.stop_propagation();
            } else if !composer.is_working(cx) && composer.problem.take().is_some() {
                // A problem was read; Esc puts it away.
                composer.problem_text = None;
                cx.notify();
                cx.stop_propagation();
            }
        });
        let composer = div().flex().flex_col().w_full().capture_action(escape);
        let card = div()
            .relative()
            .w_full()
            .child(self.card(is_home, window, cx))
            .children(self.mention_list(is_home, cx));
        if is_home {
            return composer.child(card).children(self.home_problem(cx));
        }
        composer
            .child(self.warning.clone())
            .children(self.follow_ups(window, cx))
            .children(self.waiting_rows(cx))
            .child(card)
            .child(self.notice(window, cx))
    }
}
