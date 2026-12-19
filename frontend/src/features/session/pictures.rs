//! The pictures in replies: files of the project, pictures from the web, and those written into the text
//! as a `data:` address.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::SystemTime,
};

use data_url::DataUrl;
use gpui_kit::{
    App, Asset, ElementId, Image, ImageAssetLoader, ImageCacheError, ImageFormat, ImageSource, IntoElement,
    MouseButton, RenderImage, Resource, SharedString, SharedUri, SvgRenderer, Window, div, http_client::Url,
    img, prelude::*, px,
};
use percent_encoding::percent_decode_str;

use gpui_kit::component::text::{MarkdownNode, MarkdownParseContext, MarkdownPlugin, markdown_ast::Node};

use super::diagram::{self, Look, Shown};
use crate::theme::colors;

const PICTURE: &str = "reply-picture";
/// The widest picture in a line of text.
const INLINE_WIDEST: f32 = 480.0;

/// Pictures in a line of text, which open in the large view too. Those that stand alone in a paragraph
/// are blocks of [`super::diagram::Diagrams`].
pub struct InlinePictures {
    folder: PathBuf,
}

impl InlinePictures {
    pub fn new(folder: PathBuf) -> Self {
        Self { folder }
    }
}

impl MarkdownPlugin for InlinePictures {
    fn name(&self) -> &str {
        PICTURE
    }

    fn parse(&self, node: &Node, _: &MarkdownParseContext<'_>) -> Option<MarkdownNode> {
        let Node::Image(image) = node else { return None };
        let picture = ReplyPicture::at(&image.url, &image.alt, &self.folder);
        Some(MarkdownNode::new(PICTURE, picture).text(image.alt.clone()).accessibility_label("Picture"))
    }

    fn render(&self, node: &MarkdownNode, _: &mut Window, _: &mut App) -> impl IntoElement {
        let Some(picture) = node.data::<ReplyPicture>() else { return div().into_any_element() };
        let id = ElementId::from(("inline-picture", node.source_range().map_or(0, |range| range.start)));
        ReplyPictureView { id, picture: picture.clone(), is_inline: true }.into_any_element()
    }
}

/// How many pictures were loaded, see [`loaded`].
static LOADED: AtomicUsize = AtomicUsize::new(0);

/// Where a picture comes from.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Picture {
    /// With the time of its last change, so that a file that was drawn again is also loaded again, and a
    /// missing one shows as soon as it is there.
    File(PathBuf, Option<SystemTime>),
    Web(SharedString),
    Data(SharedString),
    /// A web address that is not loaded, see [`is_safe_to_load`], or a file on another computer, see
    /// [`is_remote`]. Its alt text shows instead.
    Refused,
}

/// Finds the picture that a reply names. `folder` is the one of the session.
pub fn source(address: &SharedUri, folder: &Path) -> ImageSource {
    let picture = Picture::at(address.as_ref(), folder);
    ImageSource::from(move |window: &mut gpui_kit::Window, cx: &mut App| {
        window.use_asset::<Loader>(&picture, cx)
    })
}

/// A quick check of the Markdown of a reply.
pub fn are_in(markdown: &str) -> bool {
    markdown.contains("![") || markdown.contains("<img")
}

/// Goes up with every picture that was loaded, and every diagram that was drawn. Its row has another
/// height then.
pub fn loaded() -> usize {
    LOADED.load(Ordering::Relaxed)
}

/// Something in a reply has its size now, see [`loaded`].
pub fn note_loaded() {
    LOADED.fetch_add(1, Ordering::Relaxed);
}

/// A picture that stands alone in a paragraph of a reply, or in a line of its text. It opens in the large
/// view, like diagrams.
#[derive(Clone)]
pub struct ReplyPicture {
    address: SharedString,
    alt: SharedString,
    folder: PathBuf,
}

impl ReplyPicture {
    pub fn at(address: &str, alt: &str, folder: &Path) -> Self {
        Self { address: address.to_owned().into(), alt: alt.to_owned().into(), folder: folder.to_owned() }
    }

    pub fn element(self, id: ElementId) -> ReplyPictureView {
        ReplyPictureView { id, picture: self, is_inline: false }
    }
}

/// A file of the project that the large view may open in its app: a picture, not a program.
fn file_of(picture: &Picture) -> Option<PathBuf> {
    match picture {
        Picture::File(path, _) if !crate::features::output::opens_as_program(path) => Some(path.clone()),
        _ => None,
    }
}

#[derive(IntoElement)]
pub struct ReplyPictureView {
    id: ElementId,
    picture: ReplyPicture,
    /// In a line of text, where it cannot know the width of the reply.
    is_inline: bool,
}

impl RenderOnce for ReplyPictureView {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = colors(cx).clone();
        // Found again with each frame, like the pictures of the text: a file that the agent writes later
        // shows as soon as it is there.
        let picture = Picture::at(&self.picture.address, &self.picture.folder);
        let image = match window.use_asset::<Loader>(&picture, cx) {
            Some(Ok(image)) => image,
            // Its alt text instead, as the text would show it.
            Some(Err(_)) => {
                return div().text_color(colors.secondary).child(self.picture.alt).into_any_element();
            }
            None => return div().h(px(if self.is_inline { 16.0 } else { 24.0 })).into_any_element(),
        };
        let size = image.size(0);
        let (width, height) = (size.width.0.max(1) as f32, size.height.0.max(1) as f32);
        let state = diagram::state_of(self.id.clone(), window, cx);
        let title = if self.picture.alt.is_empty() { "Picture".into() } else { self.picture.alt.clone() };
        let file = file_of(&picture);
        let shown =
            Shown { look: Look::Picture(ImageSource::from(image.clone())), width, height, title, file };
        let large = diagram::large_view_if_open(&state, &shown, window, cx);
        let opener = state.clone();
        let button = diagram::open_button(&state, cx)
            .absolute()
            .top(px(8.0))
            .right(px(8.0))
            .bg(colors.fill)
            .invisible()
            .group_hover(PICTURE, |button| button.visible());
        div()
            .id(self.id)
            .group(PICTURE)
            .relative()
            .w(px(if self.is_inline { width.min(INLINE_WIDEST) } else { width }))
            .when(!self.is_inline, |picture| picture.max_w_full())
            .child(
                img(ImageSource::from(image))
                    .w_full()
                    .aspect_ratio(width / height)
                    .rounded(px(8.0))
                    .debug_selector(|| "reply-picture".into()),
            )
            .child(button)
            .children(large)
            .cursor_pointer()
            // Not the start of a text selection.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(move |_, window, cx| diagram::open_large(&opener, window, cx))
            .into_any_element()
    }
}

impl Picture {
    fn at(address: &str, folder: &Path) -> Self {
        let starts_with =
            |start: &str| address.get(..start.len()).is_some_and(|text| text.eq_ignore_ascii_case(start));
        if starts_with("http://") || starts_with("https://") {
            return if is_safe_to_load(address) {
                Self::Web(address.to_owned().into())
            } else {
                Self::Refused
            };
        }
        if starts_with("data:") {
            return Self::Data(address.to_owned().into());
        }
        let Some(path) = path_of(address, folder) else { return Self::Refused };
        let modified = fs::metadata(&path).and_then(|file| file.modified()).ok();
        Self::File(path, modified)
    }
}

/// Pictures load as soon as a reply shows, without a click. Text that the agent read can make it write any
/// address, so an address must not be able to carry data out (a query such as `?key=…`) or reach this
/// computer and its network (`localhost`, `192.168.1.1`, `router.local`).
fn is_safe_to_load(address: &str) -> bool {
    let Ok(url) = Url::parse(address) else { return false };
    let Some(host) = url.host_str() else { return false };
    // An IP address is most often one of the local network.
    if host.starts_with('[') || host.parse::<std::net::IpAddr>().is_ok() {
        return false;
    }
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    let is_local = host == "localhost"
        || !host.contains('.')
        || [".localhost", ".local", ".lan", ".home", ".internal", ".intranet", ".corp", ".home.arpa"]
            .iter()
            .any(|end| host.ends_with(end));
    url.query().is_none()
        && url.fragment().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && !is_local
}

/// `docs/my%20plan.png`, `~/plan.png`, `/tmp/plan.png` or `file:///tmp/plan.png`. `None` for a file on
/// another computer.
fn path_of(address: &str, folder: &Path) -> Option<PathBuf> {
    if address.starts_with("file:") {
        let url = Url::parse(address).ok()?;
        // `file://server/share/a.png` is on another computer.
        if url.host_str().is_some_and(|host| !host.is_empty() && host != "localhost") {
            return None;
        }
        return url.to_file_path().ok().filter(|path| !is_remote(path));
    }
    let full = |address: &str| match (address.strip_prefix("~/"), std::env::home_dir()) {
        (Some(rest), Some(home)) => home.join(rest),
        // A full path replaces the folder.
        _ => folder.join(address),
    };
    let decoded = percent_decode_str(address).decode_utf8_lossy();
    // Checked before the disk is asked: only to look, Windows would connect to a server and send it a hash
    // of the password, and macOS would mount a network folder, while the window waits.
    let paths = [PathBuf::from(address), PathBuf::from(decoded.as_ref()), full(address), full(&decoded)];
    if paths.iter().any(|path| is_remote(path)) {
        return None;
    }
    let [_, _, as_written, decoded] = paths;
    Some(if as_written.exists() { as_written } else { decoded })
}

/// A path that leads to another computer: `//server/share`, `\\server\share`, `\\?\UNC\…`, or the
/// network folders that macOS mounts by themselves, `/net/…` and `/Network/…`.
pub(super) fn is_remote(path: &Path) -> bool {
    let text = path.to_string_lossy();
    if text.starts_with(['/', '\\']) && text[1..].starts_with(['/', '\\']) {
        return true;
    }
    // `/tmp/../net/server` is `/net/server`.
    let mut parts: Vec<_> = Vec::new();
    for part in path.components() {
        match part {
            std::path::Component::Normal(name) => parts.push(name),
            std::path::Component::ParentDir => drop(parts.pop()),
            _ => {}
        }
    }
    path.has_root() && parts.first().is_some_and(|first| *first == "net" || *first == "Network")
}

enum Loader {}

impl Asset for Loader {
    type Source = Picture;
    type Output = Result<Arc<RenderImage>, ImageCacheError>;

    fn load(picture: Picture, cx: &mut App) -> impl Future<Output = Self::Output> + Send + 'static {
        let svg = cx.svg_renderer();
        let resource = match &picture {
            Picture::File(path, _) => Some(Resource::Path(path.as_path().into())),
            Picture::Web(address) => Some(Resource::Uri(address.clone().into())),
            Picture::Data(_) | Picture::Refused => None,
        };
        let resource = resource.map(|resource| ImageAssetLoader::load(resource, cx));
        async move {
            let image = match (resource, picture) {
                (Some(resource), _) => resource.await,
                (None, Picture::Data(address)) => decode(&address, svg),
                (None, Picture::Refused) => {
                    Err(ImageCacheError::Asset("not loaded, to keep data private".into()))
                }
                (None, _) => unreachable!("only data is not a resource"),
            };
            note_loaded();
            image
        }
    }
}

fn decode(address: &str, svg: SvgRenderer) -> Result<Arc<RenderImage>, ImageCacheError> {
    let image = image_in(address).ok_or(ImageCacheError::Asset("not a picture".into()))?;
    image.to_image_data(svg).map_err(|error| Arc::new(error).into())
}

fn image_in(address: &str) -> Option<Image> {
    let data = DataUrl::process(address).ok()?;
    let kind = data.mime_type();
    let format = ImageFormat::from_mime_type(&format!("{}/{}", kind.type_, kind.subtype))?;
    let (bytes, _) = data.decode_to_vec().ok()?;
    Some(Image::from_bytes(format, bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_found_in_the_folder_of_the_session() {
        let folder = tempfile::tempdir().unwrap();
        let plan = folder.path().join("my plan.png");
        assert_eq!(Picture::at("my%20plan.png", folder.path()), Picture::File(plan.clone(), None));
        fs::write(&plan, "first").unwrap();
        for address in ["my%20plan.png", "my plan.png", plan.to_str().unwrap()] {
            let Picture::File(path, modified) = Picture::at(address, folder.path()) else { panic!() };
            assert_eq!(path, plan);
            assert!(modified.is_some(), "a file that came later is another picture");
        }
        let address = Url::from_file_path(&plan).unwrap();
        assert!(
            matches!(Picture::at(address.as_str(), folder.path()), Picture::File(path, _) if path == plan)
        );
    }

    #[test]
    fn other_addresses_are_not_files() {
        let folder = Path::new("/project");
        assert!(matches!(Picture::at("HTTPS://example.com/a.png", folder), Picture::Web(_)));
        for refused in [
            "https://example.com/a.png?key=secret",
            "https://example.com/a.png#secret",
            "https://user:pass@example.com/a.png",
            "http://localhost:8080/admin.png",
            "http://127.0.0.1/a.png",
            "http://192.168.1.1/a.png",
            "http://[::1]/a.png",
            "http://router.local/a.png",
            "http://nas/a.png",
            "https://",
        ] {
            assert_eq!(Picture::at(refused, folder), Picture::Refused, "{refused}");
        }
        for remote in [
            "//server/share/a.png",
            "\\\\server\\share\\a.png",
            "%2F%2Fserver/share/a.png",
            "file://server/share/a.png",
            "/net/server/a.png",
            "/tmp/../net/server/a.png",
            "/Network/Servers/a.png",
        ] {
            assert_eq!(Picture::at(remote, folder), Picture::Refused, "{remote}");
        }
        assert!(matches!(Picture::at("data:image/png;base64,aGk=", folder), Picture::Data(_)));
        assert_eq!(image_in("data:image/png;base64,aGk=").unwrap().bytes(), b"hi");
        assert!(image_in("data:text/plain,hi").is_none());
    }
}
