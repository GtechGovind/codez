//! How attachments look: picture tiles and chips, in the composer and in a sent message.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui_kit::{
    AnyElement, App, Div, ElementId, Hsla, Image, ImageSource, IntoElement, ObjectFit, SharedString,
    Stateful, Window, div, img, prelude::*, px,
};

use super::{
    attachments::{Kind, PictureSource, Shown},
    diagram::{self, Look, Shown as LargeShown},
};
use crate::{
    theme::{colors, radius, tokens::scaled},
    ui::{self, IconName, icon},
};

/// The side of a picture tile in the composer.
pub const TILE: f32 = 56.0;
/// The longest side of a picture in the chat.
const SENT_PICTURE: f32 = 200.0;
/// The shortest side of a picture in the chat, so a tiny one can still be seen and clicked.
const SMALLEST_PICTURE: f32 = 40.0;

pub fn kind_icon(kind: Kind) -> IconName {
    match kind {
        Kind::Picture => IconName::Image,
        Kind::File => IconName::File,
        Kind::Folder => IconName::Folder,
        Kind::Pdf => IconName::File,
        Kind::Paste => IconName::Lines,
        Kind::Page => IconName::Globe,
    }
}

pub fn source(picture: &PictureSource) -> ImageSource {
    match picture {
        PictureSource::File(path) => ImageSource::from(path.clone()),
        PictureSource::Image(image) => ImageSource::from(Arc::clone(image)),
    }
}

/// A small picture, cut to a square.
pub fn picture_tile(id: impl Into<ElementId>, picture: ImageSource, cx: &App) -> Stateful<Div> {
    // The picture is rounded too: the frame's clip is square.
    let picture = img(picture).size_full().rounded(px(9.0)).object_fit(ObjectFit::Cover);
    div()
        .id(id)
        .relative()
        .flex_none()
        .size(px(TILE))
        .rounded(px(10.0))
        .overflow_hidden()
        .border_1()
        .border_color(colors(cx).line)
        .bg(colors(cx).fill)
        .child(picture)
}

/// A picture tile of the composer that opens in the large view that diagrams and pictures share.
#[derive(IntoElement)]
pub struct ZoomableTile {
    id: ElementId,
    picture: Arc<Image>,
    size: (u32, u32),
    tooltip: SharedString,
    /// The button that takes the picture out, in a corner.
    close: AnyElement,
}

impl ZoomableTile {
    pub fn new(
        id: impl Into<ElementId>,
        picture: Arc<Image>,
        size: (u32, u32),
        tooltip: impl Into<SharedString>,
        close: impl IntoElement,
    ) -> Self {
        let (id, tooltip, close) = (id.into(), tooltip.into(), close.into_any_element());
        Self { id, picture, size, tooltip, close }
    }
}

impl RenderOnce for ZoomableTile {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = diagram::state_of(self.id.clone(), window, cx);
        let shown = LargeShown {
            look: Look::Picture(ImageSource::from(self.picture.clone())),
            width: self.size.0.max(1) as f32,
            height: self.size.1.max(1) as f32,
            title: "Picture".into(),
            file: None,
        };
        let large = diagram::large_view_if_open(&state, &shown, window, cx);
        let is_open = large.is_some();
        picture_tile(self.id, ImageSource::from(self.picture), cx)
            .cursor_pointer()
            // Not over the large picture.
            .when(!is_open, |tile| tile.tooltip(ui::tooltip(self.tooltip.clone())))
            .on_click(move |_, window, cx| diagram::open_large(&state, window, cx))
            .child(self.close)
            .children(large)
    }
}

/// A file, folder, PDF, pasted text or page. `failed` draws it in red.
pub fn chip(
    id: impl Into<ElementId>,
    kind: Kind,
    label: SharedString,
    failed: bool,
    cx: &App,
) -> Stateful<Div> {
    let colors = colors(cx);
    let (text, line): (Hsla, Hsla) =
        if failed { (colors.stop_text, colors.stop) } else { (colors.ink, colors.line) };
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.0))
        .max_w(px(280.0))
        .h(px(28.0))
        .pl(px(9.0))
        .pr(px(10.0))
        .rounded(radius::PILL)
        .border_1()
        .border_color(line)
        .bg(colors.card)
        .text_size(scaled(12.5))
        .text_color(text)
        .child(icon(kind_icon(kind), 14.0, if failed { text } else { colors.secondary }))
        // The end of a path names the file, so the start is cut.
        .child(div().min_w_0().truncate().text_ellipsis_start().child(label))
}

/// The attachments of a sent message, on the right like the message. `on_file` opens a file chip, and
/// `store` is the attachments folder of the session.
pub fn sent_row(
    entry: usize,
    shown: &[Shown],
    store: Option<PathBuf>,
    on_file: impl Fn(String, &mut App) + Clone + 'static,
    cx: &App,
) -> Div {
    let items = shown.iter().enumerate().map(|(index, shown)| match shown {
        Shown::Picture(picture, size) => SentPicture {
            id: ("sent-picture", entry * 100 + index).into(),
            picture: picture.clone(),
            size: *size,
            store: store.clone(),
        }
        .into_any_element(),
        Shown::Chip { kind, label, path, .. } => {
            let chip = chip(("sent-chip", entry * 100 + index), *kind, label.clone().into(), false, cx);
            match path.clone() {
                Some(path) => {
                    let on_file = on_file.clone();
                    let hovered = colors(cx).fill;
                    chip.cursor_pointer()
                        .hover(move |chip| chip.bg(hovered))
                        .on_click(move |_, _, cx| on_file(path.clone(), cx))
                        .into_any_element()
                }
                None => chip.into_any_element(),
            }
        }
    });
    let items = div()
        .flex()
        .flex_wrap()
        .items_end()
        .justify_end()
        .gap(px(6.0))
        .max_w(gpui_kit::relative(0.8))
        .children(items);
    div().flex().justify_end().w_full().child(items)
}

/// A picture of a sent message. A click opens it in the large view, which can open it in its app.
#[derive(IntoElement)]
struct SentPicture {
    id: ElementId,
    picture: PictureSource,
    size: Option<(u32, u32)>,
    /// The attachments folder of the session.
    store: Option<PathBuf>,
}

impl RenderOnce for SentPicture {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // Sized to the picture, so a wide or tall one shows whole, without empty bands.
        let (width, height) = match self.size {
            Some((width, height)) if width > 0 && height > 0 => {
                let scale = (SENT_PICTURE / width.max(height) as f32).min(1.0);
                let side = |side: u32| (side as f32 * scale).max(SMALLEST_PICTURE);
                (side(width), side(height))
            }
            _ => (SENT_PICTURE, SENT_PICTURE * 0.75),
        };
        let state = diagram::state_of(self.id.clone(), window, cx);
        // Asked of the disk once, when the large view opens.
        let openable_file = window.use_keyed_state((self.id.clone(), "file"), cx, |_, _| None::<PathBuf>);
        let natural = self.size.map_or((width, height), |(width, height)| (width as f32, height as f32));
        let shown = LargeShown {
            look: Look::Picture(source(&self.picture)),
            width: natural.0,
            height: natural.1,
            title: "Picture".into(),
            file: openable_file.read(cx).clone(),
        };
        let large = diagram::large_view_if_open(&state, &shown, window, cx);
        let file = match &self.picture {
            PictureSource::File(file) => self.store.map(|store| (file.clone(), store)),
            PictureSource::Image(_) => None,
        };
        let hovered = colors(cx).secondary;
        div()
            .id(self.id)
            .flex_none()
            .w(px(width))
            .h(px(height))
            .rounded(px(12.0))
            .border_1()
            .border_color(colors(cx).line)
            .bg(colors(cx).fill)
            .relative()
            // Out of the layout: in it, a very tall picture would be as high as its file, over the chat below.
            .child(
                img(source(&self.picture))
                    .absolute()
                    .inset_0()
                    .size_full()
                    .rounded(px(11.0))
                    .object_fit(ObjectFit::Contain)
                    .debug_selector(|| "sent-picture".into()),
            )
            .cursor_pointer()
            .hover(move |frame| frame.border_color(hovered))
            .tooltip(ui::tooltip("Open large"))
            .on_click(move |_, window, cx| {
                let openable = file.as_ref().and_then(|(file, store)| openable(file, store));
                openable_file.update(cx, |file, _| *file = openable);
                diagram::open_large(&state, window, cx);
            })
            .children(large)
    }
}

/// A sent picture opens in its app only if it is in the attachments folder and is no program. The name in
/// the transcript can be edited, so it could lead anywhere.
fn openable(file: &Path, store: &Path) -> Option<PathBuf> {
    // Checked before the disk is asked. An empty store would let any path through, and `shown_of` lets
    // only plain names in the store reach this, so a name of another computer is never reached.
    if store.as_os_str().is_empty() || !file.starts_with(store) {
        return None;
    }
    let file = file.canonicalize().ok()?;
    let is_inside = store.canonicalize().is_ok_and(|store| file.starts_with(store));
    (is_inside && !crate::features::output::opens_as_program(&file)).then_some(file)
}

#[cfg(test)]
mod tests {
    use super::openable;

    #[test]
    fn only_a_picture_in_the_attachments_folder_opens() {
        let folder = tempfile::tempdir().unwrap();
        let store = folder.path().join("attachments");
        std::fs::create_dir(&store).unwrap();
        for name in ["a.png", "b.command"] {
            std::fs::write(store.join(name), "").unwrap();
        }
        std::fs::write(folder.path().join("c.png"), "").unwrap();
        assert!(openable(&store.join("a.png"), &store).is_some());
        assert!(openable(&store.join("b.command"), &store).is_none());
        assert!(openable(&store.join("../c.png"), &store).is_none());
        assert!(openable(&folder.path().join("c.png"), &store).is_none());
        assert!(openable(&folder.path().join("c.png"), std::path::Path::new("")).is_none());
    }
}
