//! Stories 11, 12 and 13 in the composer: pictures, files, `@`, pages, and the messages that wait.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use codez_backend::{attachments::MAX_PICTURES, domain::Attachment};
use gpui_kit::{
    AnchoredPositionMode, App, ClipboardEntry, ClipboardItem, Context, Div, Entity, ExternalPaths,
    FontWeight, KeyDownEvent, ObjectFit, PathPromptOptions, PromptLevel, Stateful, Window, anchored, black,
    deferred, div, img, point, prelude::*, px, relative,
};

use super::{
    attachments::{Item, ItemState, Kind, LONG_PASTE, WARN_SHARE, find_files, link_in, mention_at},
    composer::{Composer, Mention},
    context::state::tokens_text,
    recall::Arrow,
    tiles::{chip, kind_icon, picture_tile},
};
use crate::{
    actions::{Run, UserAction},
    models,
    theme::{TextStyles, colors, radius, tokens::scaled},
    ui::{self, IconName, icon},
};

/// The most files the `@` list shows.
const MENTION_ROWS: usize = 8;
/// How many waiting messages show before their list scrolls. A little of the next one shows, so it is
/// clear that there are more.
const WAITING_ROWS: f32 = 3.5;

impl Composer {
    // ---- Adding ----

    /// Pictures and files are added, a long text becomes a chip, and a link alone can become a page.
    /// True if the paste was used here, so the text field does not paste it too.
    pub(super) fn on_paste(
        &mut self,
        item: &ClipboardItem,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let entries = item.entries();
        // A file copied in Finder or Explorer also has its name as text.
        if let Some(paths) = entries.iter().find_map(|entry| match entry {
            ClipboardEntry::ExternalPaths(paths) => Some(paths.paths().to_vec()),
            _ => None,
        }) {
            self.add_paths(paths, window, cx);
            return true;
        }
        let text = entries.iter().find_map(|entry| match entry {
            ClipboardEntry::String(text) if !text.text().trim().is_empty() => Some(text.text().clone()),
            _ => None,
        });
        if let Some(text) = text {
            if text.lines().count() > LONG_PASTE {
                self.add_item(Item::paste(text), cx);
                return true;
            }
            self.offered_page = link_in(&text).map(str::to_owned);
            cx.notify();
            return false;
        }
        let pictures: Vec<Vec<u8>> = entries
            .iter()
            .filter_map(|entry| match entry {
                ClipboardEntry::Image(image) => Some(image.bytes().to_vec()),
                _ => None,
            })
            .collect();
        if pictures.is_empty() {
            return false;
        }
        for bytes in pictures {
            self.add_picture(bytes, cx);
        }
        true
    }

    fn add_picture(&mut self, bytes: Vec<u8>, cx: &mut Context<Self>) {
        let Some(id) = self.add_item(Item::loading(Kind::Picture, "Picture"), cx) else { return };
        let checked = self.app.read(cx).bridge().run(cx, move |backend| backend.read_picture(&bytes));
        cx.spawn(async move |composer, cx| {
            let checked = checked.await;
            let _ = composer.update(cx, |composer, cx| {
                let checked = checked
                    .map(Item::picture)
                    .map_err(|error| Some(format!("This picture cannot be added: {error:#}.")));
                composer.finish_item(id, checked, cx);
            });
        })
        .detach();
    }

    /// Checks dropped, pasted or picked files and folders. A name that looks like a secret asks first. Each
    /// shows as loading until it is checked, so it cannot be sent without it.
    pub fn add_paths(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let project = self.app.read(cx).folder().map(Path::to_path_buf);
        for path in paths {
            // The same file twice would only cost twice.
            if self.items.iter().any(|item| item.file() == Some(path.as_path())) {
                continue;
            }
            let name = path
                .file_name()
                .map_or_else(|| path.display().to_string(), |name| name.to_string_lossy().into_owned());
            let kind = if is_picture_name(&path) { Kind::Picture } else { Kind::File };
            let Some(id) = self.add_item(Item::loading(kind, name.clone()), cx) else { continue };
            let opened = self.app.read(cx).bridge().run(cx, {
                let path = path.clone();
                move |backend| {
                    let size = std::fs::metadata(&path).map_or(0, |metadata| metadata.len());
                    backend.open_attachment(&path).map(|opened| (opened, size))
                }
            });
            let project = project.clone();
            cx.spawn_in(window, async move |composer, cx| {
                let (opened, size) = match opened.await {
                    Ok(opened) => opened,
                    Err(error) => {
                        let _ = composer.update(cx, |composer, cx| {
                            composer.finish_item(id, Err(Some(format!("{error:#}."))), cx)
                        });
                        return;
                    }
                };
                if opened.is_secret {
                    let asked = composer.update_in(cx, |_, window, cx| {
                        let detail = "Its name looks like it holds keys or passwords. The AI and its provider will \
                                      see what is in it.";
                        // Cancel comes first, so Return and Esc both keep the file out.
                        let answers = ["Cancel", "Add"];
                        window.prompt(PromptLevel::Warning, &format!("Add {name}?"), Some(detail), &answers, cx)
                    });
                    let added = match asked {
                        Ok(asked) => asked.await == Ok(1),
                        Err(_) => false,
                    };
                    if !added {
                        let _ = composer.update(cx, |composer, cx| composer.finish_item(id, Err(None), cx));
                        return;
                    }
                }
                let _ = composer.update(cx, |composer, cx| {
                    let item = match opened.attachment {
                        Attachment::Picture(picture) => Item::picture(picture),
                        _ => Item::path(&path, project.as_deref(), size),
                    };
                    // Said now, not when the message is sent.
                    let model = composer.app.read(cx).model().to_owned();
                    let checked = match item.kind == Kind::Pdf && !models::reads_pdf(&model) {
                        true => Err(Some(format!("{} cannot read PDFs. Switch the model to send {name}.", models::label(&model)))),
                        false => Ok(item),
                    };
                    composer.finish_item(id, checked, cx);
                });
            })
            .detach();
        }
    }

    /// The system's file picker, for files and folders.
    pub(super) fn browse(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let options = PathPromptOptions { files: true, directories: true, multiple: true, prompt: None };
        let picked = cx.prompt_for_paths(options);
        cx.spawn_in(window, async move |composer, cx| {
            let Ok(Ok(Some(paths))) = picked.await else { return };
            let _ = composer.update_in(cx, |composer, window, cx| composer.add_paths(paths, window, cx));
        })
        .detach();
    }

    /// The id of the item, or `None` if it does not fit.
    fn add_item(&mut self, item: Item, cx: &mut Context<Self>) -> Option<u64> {
        let is_picture = item.kind == Kind::Picture;
        let pictures = self.items.iter().filter(|item| item.kind == Kind::Picture).count();
        if is_picture && pictures >= MAX_PICTURES {
            self.show_problem(format!("At most {MAX_PICTURES} pictures fit in one message."), cx);
            return None;
        }
        let id = item.id;
        self.items.push(item);
        self.problem = None;
        cx.notify();
        Some(id)
    }

    /// Puts what was checked in the place of its loading item, in the box or in the draft of the session it
    /// was added to. `Err(None)` takes it out without a word, such as a secret the user did not add.
    fn finish_item(&mut self, id: u64, checked: Result<Item, Option<String>>, cx: &mut Context<Self>) {
        let is_here = self.items.iter().any(|item| item.id == id);
        let items = match is_here {
            true => &mut self.items,
            false => {
                match self.drafts.values_mut().find(|draft| draft.items.iter().any(|item| item.id == id)) {
                    Some(draft) => &mut draft.items,
                    // Taken out while it was checked.
                    None => return,
                }
            }
        };
        let Some(index) = items.iter().position(|item| item.id == id) else { return };
        let mut problem = None;
        match checked {
            Ok(item) if item.file().is_some() && items.iter().any(|other| other.file() == item.file()) => {
                items.remove(index);
            }
            Ok(item) => items[index] = Item { id, ..item },
            Err(error) => {
                items.remove(index);
                problem = error;
            }
        }
        if is_here {
            self.zoomed = None;
            // Several files dropped at once can each have a reason; all show, up to a few.
            if let Some(problem) = problem {
                self.problem = Some(match self.problem.take() {
                    Some(earlier) if earlier.matches(". ").count() < 2 && earlier != problem => {
                        format!("{earlier} {problem}").into()
                    }
                    _ => problem.into(),
                });
            }
        }
        cx.notify();
    }

    /// The fetched page, or why it could not be fetched, in its chip wherever that is now.
    fn finish_page(&mut self, id: u64, fetched: Result<Attachment, String>, cx: &mut Context<Self>) {
        let drafts = self.drafts.values_mut().flat_map(|draft| draft.items.iter_mut());
        if let Some(item) = self.items.iter_mut().chain(drafts).find(|item| item.id == id) {
            item.set_page(fetched);
            cx.notify();
        }
    }

    fn show_problem(&mut self, problem: String, cx: &mut Context<Self>) {
        self.problem = Some(problem.into());
        cx.notify();
    }

    fn remove_item(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.items.len() {
            self.items.remove(index);
        }
        self.zoomed = None;
        self.problem = None;
        cx.notify();
    }

    /// A pasted text chip becomes plain text again, where the cursor is.
    fn unfold_paste(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(text) = self.items.get(index).and_then(Item::pasted_text).map(str::to_owned) else { return };
        self.items.remove(index);
        self.input.update(cx, |input, cx| input.insert(text, window, cx));
        cx.notify();
    }

    // ---- Pages ----

    /// The offer to add a pasted link goes away when the link is no longer in the text.
    pub(super) fn follow_offered_page(&mut self, cx: &App) {
        if let Some(url) = &self.offered_page
            && !self.input.read(cx).value().contains(url.as_str())
        {
            self.offered_page = None;
        }
    }

    fn add_page(&mut self, cx: &mut Context<Self>) {
        let Some(url) = self.offered_page.take() else { return };
        let Some(id) = self.add_item(Item::loading_page(&url), cx) else { return };
        let fetched = self.app.read(cx).bridge().run_async(cx, {
            let url = url.clone();
            move |backend| async move { backend.fetch_page(&url).await.map_err(|error| format!("{error:#}")) }
        });
        cx.spawn(async move |composer, cx| {
            let fetched = fetched.await.unwrap_or_else(|| Err("the page could not be loaded".into()));
            let _ = composer.update(cx, |composer, cx| composer.finish_page(id, fetched, cx));
        })
        .detach();
    }

    // ---- @ ----

    /// Opens, narrows or closes the list of files while the user writes an `@` word.
    pub(super) fn follow_mention(&mut self, cx: &mut Context<Self>) {
        let input = self.input.read(cx);
        let (text, cursor) = (input.value(), input.cursor());
        let Some((start, query)) = mention_at(&text, cursor) else {
            self.mention = None;
            return;
        };
        let selected = match &self.mention {
            Some(mention) if mention.start == start && mention.query == query => mention.selected,
            _ => 0,
        };
        // Each new `@` reads the folder again, so files made since show up.
        let is_new = self.mention.as_ref().is_none_or(|mention| mention.start != start);
        self.mention = Some(Mention { start, query: query.to_owned(), selected });
        if is_new {
            self.load_project_files(cx);
        }
    }

    /// Until the new list is read, the last one of the same folder is shown.
    fn load_project_files(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = self.app.read(cx).folder().map(Path::to_path_buf) else { return };
        if self.project_files.as_ref().is_none_or(|(loaded, _)| *loaded != folder) {
            self.project_files = Some((folder.clone(), Arc::default()));
        }
        let listed = self.app.read(cx).bridge().run(cx, {
            let folder = folder.clone();
            move |backend| backend.project_files(&folder)
        });
        cx.spawn(async move |composer, cx| {
            let files = listed.await;
            let _ = composer.update(cx, |composer, cx| {
                if composer.project_files.as_ref().is_some_and(|(loaded, _)| *loaded == folder) {
                    composer.project_files = Some((folder, Arc::new(files)));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn mention_matches(&self) -> Vec<String> {
        let (Some(mention), Some((_, files))) = (&self.mention, &self.project_files) else {
            return Vec::new();
        };
        find_files(files, &mention.query, MENTION_ROWS).into_iter().map(str::to_owned).collect()
    }

    pub(super) fn move_mention(&mut self, arrow: Arrow, cx: &mut Context<Self>) {
        let count = self.mention_matches().len();
        let Some(mention) = &mut self.mention else { return };
        if count == 0 {
            return;
        }
        mention.selected = match arrow {
            Arrow::Up => (mention.selected + count - 1) % count,
            Arrow::Down => (mention.selected + 1) % count,
        };
        cx.notify();
    }

    /// Takes the `@` word out of the text and adds the file as a chip. `None` picks the selected one.
    pub(super) fn pick_mention(&mut self, file: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let matches = self.mention_matches();
        let Some(mention) = self.mention.take() else { return };
        let Some(file) = file.or_else(|| matches.get(mention.selected).cloned()) else {
            cx.notify();
            return;
        };
        let Some((folder, _)) = &self.project_files else { return };
        let path = folder.join(file.trim_end_matches('/'));
        // The name stays in the sentence, and the cursor goes behind it and a space.
        let mut end = mention.start + 1 + mention.query.len();
        if self.input.read(cx).value()[end..].starts_with(' ') {
            end += 1;
        }
        self.input.update(cx, |input, cx| {
            input.set_selected_range(mention.start..end, cx);
            input.replace(format!("@{file} "), window, cx);
        });
        self.mention = None;
        self.add_paths(vec![path], window, cx);
    }

    // ---- Drawing ----

    /// What was added, above the text, with how much of the context it takes.
    pub(super) fn items_row(&self, cx: &mut Context<Self>) -> Option<Div> {
        if self.items.is_empty() && self.offered_page.is_none() {
            return None;
        }
        let colors = colors(cx).clone();
        let tiles = self.items.iter().enumerate().map(|(index, item)| {
            let remove = cx.listener(move |composer, _, _, cx| {
                cx.stop_propagation();
                composer.remove_item(index, cx);
            });
            let close = div()
                .id(("remove", index))
                .flex()
                .items_center()
                .justify_center()
                .size(px(18.0))
                .rounded_full()
                .cursor_pointer()
                .hover(|close| close.bg(colors.line))
                .tooltip(ui::tooltip("Take out"))
                .on_click(remove)
                .child(icon(IconName::Close, 11.0, colors.secondary));
            match &item.picture {
                Some((picture, _)) => {
                    let zoom = cx.listener(move |composer, _, window, cx| {
                        composer.zoomed = Some(index);
                        composer.zoom_focus.focus(window, cx);
                        cx.notify();
                    });
                    let close = close.absolute().top(px(3.0)).right(px(3.0)).bg(colors.card).shadow_sm();
                    let is_zoomed = self.zoomed.is_some();
                    picture_tile(("tile", index), picture.clone().into(), cx)
                        .cursor_pointer()
                        // Not over the large picture.
                        .when(!is_zoomed, |tile| {
                            tile.tooltip(ui::tooltip(format!("Picture, {}", item.label)))
                        })
                        .on_click(zoom)
                        .child(close)
                        .into_any_element()
                }
                None => {
                    let failed = matches!(item.state, ItemState::Failed(_));
                    let label = match &item.state {
                        ItemState::Loading => format!("{} · loading", item.label).into(),
                        _ => item.label.clone(),
                    };
                    let mut chip =
                        chip(("chip", index), item.kind, label, failed, cx).pr(px(4.0)).child(close);
                    chip = match &item.state {
                        ItemState::Failed(error) => chip.tooltip(ui::tooltip(error.clone())),
                        _ if item.kind == Kind::Paste => {
                            let unfold = cx.listener(move |composer, _, window, cx| {
                                composer.unfold_paste(index, window, cx)
                            });
                            chip.cursor_pointer().tooltip(ui::tooltip("Show as text")).on_click(unfold)
                        }
                        _ => chip.tooltip(ui::tooltip(item.label.clone())),
                    };
                    chip.into_any_element()
                }
            }
        });
        let offer = self.offered_page.as_ref().map(|url| {
            let label = url.split_once("://").map_or(url.as_str(), |(_, rest)| rest).to_owned();
            chip("add-page", Kind::Page, format!("Add page · {label}").into(), false, cx)
                .border_dashed()
                .cursor_pointer()
                .hover(move |chip| chip.bg(colors.fill))
                .tooltip(ui::tooltip("Send the page's text with the message"))
                .on_click(cx.listener(|composer, _, _, cx| composer.add_page(cx)))
        });
        let row = div().flex().flex_wrap().items_center().gap(px(6.0)).children(tiles).children(offer);
        Some(div().flex().flex_col().gap(px(4.0)).child(row).children(self.context_line(cx)))
    }

    /// How much of the context the attachments take, and a warning if it is a lot.
    fn context_line(&self, cx: &App) -> Option<Div> {
        let model = self.app.read(cx).model();
        let has_pictures = self.items.iter().any(|item| item.kind == Kind::Picture);
        // The models in the list all see pictures. A local one may not.
        let pictures = (has_pictures && models::find(model).is_none()).then(|| {
            let text = format!(
                "{} may not see pictures. Its answer will say so if it cannot.",
                models::label(model)
            );
            div().text_caption().text_color(colors(cx).secondary).child(text)
        });
        let tokens: u64 = self.items.iter().map(|item| item.tokens).sum();
        let size = (tokens >= 1000).then(|| {
            let window = models::find(model).map(|model| model.context_window);
            let share = window.map_or(0.0, |window| tokens as f64 / window as f64);
            let (text, color) = match share > WARN_SHARE {
                true => (
                    format!(
                        "Adds about {} tokens, {:.0}% of the context. Older messages may be dropped sooner.",
                        tokens_text(tokens),
                        share * 100.0
                    ),
                    colors(cx).stop_text,
                ),
                false => (format!("Adds about {} tokens", tokens_text(tokens)), colors(cx).secondary),
            };
            div().text_caption().text_color(color).child(text)
        });
        (pictures.is_some() || size.is_some())
            .then(|| div().flex().flex_col().children(size).children(pictures))
    }

    /// The files that fit the `@` word, above the box.
    pub(super) fn mention_list(
        &self,
        is_home: bool,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let mention = self.mention.as_ref()?;
        let matches = self.mention_matches();
        let colors = colors(cx).clone();
        let is_loading = self.project_files.as_ref().is_none_or(|(_, files)| files.is_empty());
        let rows = matches.into_iter().enumerate().map(|(index, file)| {
            let is_selected = index == mention.selected;
            let kind = if file.ends_with('/') { Kind::Folder } else { Kind::File };
            let pick = cx.listener({
                let file = file.clone();
                move |composer, _, window, cx| composer.pick_mention(Some(file.clone()), window, cx)
            });
            div()
                .id(("mention", index))
                .flex()
                .items_center()
                .gap(px(8.0))
                .h(px(30.0))
                .px(px(10.0))
                .rounded(px(8.0))
                .text_size(scaled(13.0))
                .cursor_pointer()
                .when(is_selected, |row| row.bg(colors.fill))
                .hover(|row| row.bg(colors.fill))
                .on_click(pick)
                .child(icon(kind_icon(kind), 14.0, colors.secondary))
                .child(div().min_w_0().truncate().child(file))
        });
        let rows: Vec<_> = rows.collect();
        let empty = rows.is_empty().then(|| {
            let text = if is_loading { "Reading the folder…" } else { "No file fits" };
            div().px(px(10.0)).py(px(6.0)).text_caption().text_color(colors.secondary).child(text)
        });
        let card = div()
            .flex()
            .flex_col()
            .p(px(4.0))
            .w(px(420.0))
            .max_w_full()
            .rounded(px(12.0))
            .border_1()
            .border_color(colors.line)
            .bg(colors.card)
            .shadow_lg()
            .children(rows)
            .children(empty);
        let place = div().absolute().left_0();
        let place = match is_home {
            true => place.top(relative(1.0)).mt(px(6.0)).child(card),
            false => place.bottom(relative(1.0)).mb(px(6.0)).child(card),
        };
        // Drawn last, so the cards under the box on Home do not cover it.
        Some(deferred(place).with_priority(1))
    }

    /// The picture that was clicked, over the whole window. A click or Esc closes it.
    pub(super) fn zoom(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let (picture, _) = self.items.get(self.zoomed?)?.picture.clone()?;
        let size = window.viewport_size();
        let close = cx.listener(|composer, _, window, cx| composer.close_zoom(window, cx));
        // Esc is the Stop shortcut. Here it only closes the picture; other shortcuts still work.
        let escape = cx.listener(|composer, action: &Run, window, cx| match action.0 {
            UserAction::Stop => composer.close_zoom(window, cx),
            _ => cx.propagate(),
        });
        let enter = cx.listener(|composer, event: &KeyDownEvent, window, cx| {
            if event.keystroke.key == "enter" || event.keystroke.key == "space" {
                cx.stop_propagation();
                composer.close_zoom(window, cx);
            }
        });
        let picture = img(picture)
            .max_w(size.width * 0.9)
            .max_h(size.height * 0.9)
            .rounded(px(12.0))
            .object_fit(ObjectFit::Contain);
        let close_button = div()
            .id("close-zoom")
            .absolute()
            .top(px(16.0))
            .right(px(16.0))
            .flex()
            .items_center()
            .justify_center()
            .size(px(32.0))
            .rounded_full()
            .bg(black().opacity(0.5))
            .cursor_pointer()
            .hover(|button| button.bg(black().opacity(0.7)))
            .tooltip(ui::tooltip("Close (Esc)"))
            .on_click(cx.listener(|composer, _, window, cx| composer.close_zoom(window, cx)))
            .child(ui::fixed_icon(IconName::Close, 16.0, gpui_kit::white()));
        let scrim = div()
            .id("zoom")
            .track_focus(&self.zoom_focus)
            .size_full()
            .w(size.width)
            .h(size.height)
            .flex()
            .items_center()
            .justify_center()
            .bg(black().opacity(0.7))
            .occlude()
            .on_click(close)
            .on_action(escape)
            .on_key_down(enter)
            .child(picture)
            .child(close_button);
        let place = anchored().position_mode(AnchoredPositionMode::Window).position(point(px(0.0), px(0.0)));
        Some(deferred(place.child(scrim)).with_priority(2))
    }

    pub(super) fn close_zoom(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.zoomed = None;
        self.input.update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }

    /// Messages sent while the task runs. A click puts one back into the box, × takes it back.
    pub(super) fn waiting_rows(&self, cx: &mut Context<Self>) -> Option<Div> {
        let session = self.app.read(cx).session()?;
        if session.waiting.is_empty() {
            return None;
        }
        let colors = colors(cx).clone();
        let rows = session.waiting.iter().map(|waiting| {
            let key = waiting.key;
            let edit = cx.listener(move |composer, _, window, cx| {
                let Some(draft) = composer.app.update(cx, |app, _| app.take_back(key)) else { return };
                let mut current = composer.draft(cx);
                current.append(draft);
                composer.set_waiting_draft(current, window, cx);
            });
            let remove = cx.listener(move |composer, _, _, cx| {
                cx.stop_propagation();
                composer.app.update(cx, |app, cx| {
                    app.take_back(key);
                    cx.notify();
                });
            });
            let mut words = waiting.draft.text.split_whitespace().collect::<Vec<_>>().join(" ");
            let added = waiting.draft.items.len();
            if added > 0 {
                let things =
                    if added == 1 { "1 attachment".to_owned() } else { format!("{added} attachments") };
                words = if words.is_empty() { things } else { format!("{words}  ·  {things}") };
            }
            let pill = div()
                .flex_none()
                .px(px(7.0))
                .py(px(1.0))
                .rounded(radius::PILL)
                .bg(colors.working_fill)
                .text_color(colors.working_text)
                .text_size(scaled(11.5))
                .font_weight(FontWeight::MEDIUM)
                .child("Waiting");
            let close = div()
                .id(("take-back", key as usize))
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(22.0))
                .rounded_full()
                .cursor_pointer()
                .hover(|close| close.bg(colors.line))
                .tooltip(ui::tooltip("Take back"))
                .on_click(remove)
                .child(icon(IconName::Close, 12.0, colors.secondary));
            div()
                .id(("waiting", key as usize))
                .flex()
                // Rows keep their height; the list scrolls instead.
                .flex_none()
                .items_center()
                .gap(px(8.0))
                .h(px(34.0))
                .pl(px(12.0))
                .pr(px(6.0))
                .rounded(px(12.0))
                .border_1()
                .border_color(colors.line)
                .bg(colors.card)
                .text_size(scaled(13.0))
                .cursor_pointer()
                .hover(|row| row.bg(colors.fill))
                .tooltip(ui::tooltip("The AI reads it at its next step. Click to change it."))
                .on_click(edit)
                .child(pill)
                .child(div().flex_1().min_w_0().truncate().child(words))
                .child(close)
        });
        // After about three, the list scrolls, so the chat stays in sight.
        let list = div()
            .id("waiting-list")
            .flex()
            .flex_col()
            .gap(px(4.0))
            .max_h(px(WAITING_ROWS * 38.0 - 4.0))
            .overflow_y_scroll()
            .children(rows);
        Some(div().pb(px(8.0)).child(list))
    }

    fn set_waiting_draft(
        &mut self,
        draft: super::attachments::Draft,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.items = draft.items;
        self.set_text(&draft.text, window, cx);
        cx.notify();
    }

    /// On Home there is no line under the box, so what went wrong shows here.
    pub(super) fn home_problem(&self, cx: &App) -> Option<Div> {
        let problem = self.problem.clone()?;
        Some(div().pt(px(8.0)).px(px(19.0)).text_caption().text_color(colors(cx).stop_text).child(problem))
    }

    /// Opens the file picker.
    pub(super) fn add_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let colors = colors(cx).clone();
        div()
            .id("add-files")
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(30.0))
            .rounded_full()
            .cursor_pointer()
            .hover(|button| button.bg(colors.fill))
            .tooltip(ui::tooltip("Add files, folders or pictures (or drop them, or type @)"))
            .on_click(cx.listener(|composer, _, window, cx| composer.browse(window, cx)))
            .child(icon(IconName::Paperclip, 16.0, colors.secondary))
    }
}

fn is_picture_name(path: &Path) -> bool {
    let extension = path.extension().map(|extension| extension.to_string_lossy().to_lowercase());
    matches!(extension.as_deref(), Some("png" | "jpg" | "jpeg" | "gif" | "webp"))
}

/// Over a page that has the composer, while something is dragged: files dropped anywhere on it are added,
/// and a frame says so.
pub fn drop_zone(composer: &Entity<Composer>, cx: &App) -> Option<Stateful<Div>> {
    if !cx.has_active_drag() {
        return None;
    }
    let accent = colors(cx).accent;
    let composer = composer.clone();
    let label = div()
        .px(px(14.0))
        .py(px(8.0))
        .rounded(radius::PILL)
        .bg(accent)
        .text_color(colors(cx).on_accent)
        .text_size(scaled(14.0))
        .font_weight(FontWeight::MEDIUM)
        .child("Drop to add");
    let zone = div()
        .id("drop-zone")
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .opacity(0.0)
        .drag_over::<ExternalPaths>(move |zone, _, _, _| {
            zone.opacity(1.0).border_2().border_color(accent).rounded(px(16.0)).bg(accent.opacity(0.06))
        })
        .on_drop(move |dropped: &ExternalPaths, window, cx| {
            cx.stop_propagation();
            let paths = dropped.paths().to_vec();
            composer.update(cx, |composer, cx| composer.add_paths(paths, window, cx));
        })
        .child(label);
    Some(zone)
}

/// Takes files dropped on the page also when the frame of [`drop_zone`] is not drawn: GPUI may not draw again
/// when a drag comes in right after a key press.
pub fn takes_drops(page: Div, composer: &Entity<Composer>) -> Div {
    let composer = composer.clone();
    page.on_drop(move |dropped: &ExternalPaths, window, cx| {
        let paths = dropped.paths().to_vec();
        composer.update(cx, |composer, cx| composer.add_paths(paths, window, cx));
    })
}
