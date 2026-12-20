//! Step 3: a folder and a first task.

use std::path::{Path, PathBuf};

use gpui_kit::{Context, Div, ExternalPaths, FontWeight, PathPromptOptions, Stateful, div, prelude::*, px};

use super::{
    Onboarding, Step, heading, label, next_button,
    state::{FIRST_TASKS, PickedFolder},
};
use crate::{
    app::{Route, folder_name, group_by_folder},
    theme::{TextStyles, colors, tokens::scaled},
    ui::{self, Button, ButtonStyle, IconName},
};

const MAX_RECENT: usize = 3;

impl Onboarding {
    pub(super) fn pick_folder(&self, cx: &mut Context<Self>) -> Div {
        let is_ready = self.state.folder.is_some();
        // Without a folder a click does nothing, see `finish`.
        let start = next_button("start", "Start first session", is_ready, cx)
            .on_click(cx.listener(|onboarding, _, _, cx| onboarding.finish(cx)));
        let next = div().flex().items_center().gap(px(20.0)).child(self.skip(cx)).child(start);
        let suggested = FIRST_TASKS.map(|task| self.task_row(task.text, task.note, Some(task.text), cx));
        let own_task = self.task_row("Write my own task", "", None, cx);
        let text = "Codez can run any command inside this folder. Drop a folder here or browse.";
        div()
            .child(heading("Step 3 of 3", "Pick a folder to work in", text, cx))
            .child(self.folder_card(cx))
            .children(self.recent_folders(cx))
            .child(label("Try a first task"))
            .child(div().flex().flex_col().gap(px(10.0)).children(suggested).child(own_task))
            .child(self.footer(Step::ConnectModel, next, cx))
    }

    fn folder_card(&self, cx: &mut Context<Self>) -> Div {
        let (name, detail, action) = match &self.state.folder {
            Some(folder) => (folder_name(&folder.path), folder.detail.clone(), "Change"),
            None => ("No folder yet".into(), "Drop one here".into(), "Browse"),
        };
        let browse = cx.listener(|onboarding, _, _, cx| onboarding.browse(cx));
        let drop = cx.listener(|onboarding, dropped: &ExternalPaths, _, cx| {
            if let Some(path) = dropped.paths().first() {
                onboarding.pick(path, cx);
            }
        });
        let colors = colors(cx);
        let accent = colors.accent;
        let tile = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(46.0))
            .rounded(px(12.0))
            .border_1()
            .border_color(colors.line)
            .bg(colors.card)
            .child(ui::icon(IconName::Folder, 20.0, colors.ink));
        let words = div()
            .flex_1()
            .min_w_0()
            .child(div().text_body().font_weight(FontWeight::SEMIBOLD).truncate().child(name))
            .child(
                div().text_code().text_color(colors.secondary).truncate().text_ellipsis_start().child(detail),
            );
        div()
            .flex()
            .items_center()
            .gap(px(14.0))
            .mt(px(24.0))
            .p(px(22.0))
            .rounded(px(16.0))
            .border_1()
            .border_dashed()
            .border_color(colors.off)
            .bg(colors.group)
            .drag_over::<ExternalPaths>(move |card, _, _, _| card.border_color(accent))
            .on_drop(drop)
            .child(tile)
            .child(words)
            .child(Button::new("browse", action, ButtonStyle::Secondary).on_click(browse))
    }

    /// Folders of earlier sessions, without the one that is picked.
    fn recent_folders(&self, cx: &mut Context<Self>) -> Option<Div> {
        let picked = self.state.folder.as_ref().map(|folder| folder.path.as_path());
        let groups = group_by_folder(&self.app.read(cx).sessions);
        let folders = groups.iter().map(|group| group.path).filter(|path| Some(*path) != picked);
        let folders: Vec<PathBuf> = folders.take(MAX_RECENT).map(Path::to_path_buf).collect();
        if folders.is_empty() {
            return None;
        }
        let title = div().text_caption().text_color(colors(cx).secondary).child("Recent");
        let row = div().flex().flex_wrap().items_center().gap(px(8.0)).mt(px(10.0)).child(title);
        Some(row.children(folders.into_iter().enumerate().map(|(index, path)| {
            Button::new(("recent", index), folder_name(&path), ButtonStyle::Secondary)
                .small()
                .on_click(cx.listener(move |onboarding, _, _, cx| onboarding.pick(&path, cx)))
        })))
    }

    fn task_row(
        &self,
        text: &'static str,
        note: &'static str,
        task: Option<&'static str>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let choose = cx.listener(move |onboarding, _, _, cx| {
            onboarding.state.task = task;
            cx.notify();
        });
        let colors = colors(cx);
        let (hovered, pressed) = (colors.group, colors.fill);
        let border = if self.state.task == task { colors.ink } else { colors.line };
        div()
            .id(text)
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .min_h(px(43.0))
            .px(px(14.0))
            .rounded(px(12.0))
            .border_1()
            .border_color(border)
            .text_size(scaled(14.0))
            .cursor_pointer()
            .hover(move |row| row.bg(hovered))
            .active(move |row| row.bg(pressed))
            .on_click(choose)
            .child(text)
            .child(div().text_size(scaled(12.0)).text_color(colors.secondary).child(note))
    }

    fn browse(&self, cx: &mut Context<Self>) {
        let options = PathPromptOptions { files: false, directories: true, multiple: false, prompt: None };
        let picked = cx.prompt_for_paths(options);
        cx.spawn(async move |onboarding, cx| {
            let Ok(Ok(Some(folders))) = picked.await else { return };
            let Some(folder) = folders.first() else { return };
            let _ = onboarding.update(cx, |onboarding, cx| onboarding.pick(folder, cx));
        })
        .detach();
    }

    fn pick(&mut self, path: &Path, cx: &mut Context<Self>) {
        match PickedFolder::new(path) {
            Some(folder) => self.state.folder = Some(folder),
            None => self.app.update(cx, |app, cx| {
                app.toast(format!("{} is not a folder", path.display()), cx);
            }),
        }
        cx.notify();
    }

    /// Shows Home without a new folder. One can be picked there.
    pub(super) fn leave(&self, cx: &mut Context<Self>) {
        self.app.update(cx, |app, cx| {
            app.save_preferences(|preferences| preferences.onboarded = true, cx);
            app.show(Route::Session, cx);
        });
    }

    /// Shows Home in the folder, and starts the suggested task if one was chosen.
    fn finish(&self, cx: &mut Context<Self>) {
        let Some(folder) = self.state.folder.as_ref().map(|folder| folder.path.clone()) else { return };
        let task = self.state.task;
        self.app.update(cx, |app, cx| {
            app.save_preferences(|preferences| preferences.onboarded = true, cx);
            app.new_session_in(Some(folder), cx);
            if let Some(task) = task {
                app.send(task.into(), cx);
            }
        });
    }
}
