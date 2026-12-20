//! The pictures in replies: files of the project, pictures from the web, and those written into the text
//! as a `data:` address.

use std::{
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant, SystemTime},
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
/// The widest picture that stands alone: the width of the chat column.
const BLOCK_WIDEST: f32 = 680.0;
/// An SVG picture is drawn with this many pixels for each of its points, whatever the screen.
const SVG_SCALE: f32 = 2.0;
/// How often a file of a picture is looked at again, to see whether it was drawn again. A missing one is
/// looked for with each frame, to show it as soon as it is there.
const RECHECK: Duration = Duration::from_secs(1);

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
    Data(Data),
    /// A web address that is not loaded, see [`is_safe_to_load`], or a file on another computer, see
    /// [`is_remote`]. Its alt text shows instead.
    Refused,
}

/// A `data:` address, known by a hash of it made once: the asset cache hashes its source with each frame.
#[derive(Debug, Clone)]
struct Data {
    address: Arc<str>,
    hash: u64,
}

impl Data {
    fn new(address: &str) -> Self {
        let mut hasher = DefaultHasher::new();
        address.hash(&mut hasher);
        Self { address: address.into(), hash: hasher.finish() }
    }
}

impl Hash for Data {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.hash.hash(state);
    }
}

impl PartialEq for Data {
    fn eq(&self, other: &Self) -> bool {
        self.hash == other.hash
            && (Arc::ptr_eq(&self.address, &other.address) || self.address == other.address)
    }
}

impl Eq for Data {}

/// Finds the picture that a reply names. `folder` is the one of the session.
pub fn source(address: &SharedUri, folder: &Path) -> ImageSource {
    let picture = Picture::at(address.as_ref(), folder);
    ImageSource::from(move |window: &mut gpui_kit::Window, cx: &mut App| {
        window.use_asset::<Loader>(&picture, cx)
    })
}

/// A quick check of the Markdown of a reply.
pub fn are_in(markdown: &str) -> bool {
    markdown.contains("![") || markdown.contains("<img") || markdown.lines().any(starts_a_diagram)
}

/// Whether a line opens a block of a diagram, which also has its size only once it is drawn.
fn starts_a_diagram(line: &str) -> bool {
    let fence = line.trim_start_matches([' ', '>', '\t']);
    let info = fence.trim_start_matches('`');
    let info = if info.len() == fence.len() { fence.trim_start_matches('~') } else { info };
    let language = info.split_whitespace().next().unwrap_or_default();
    fence.len() - info.len() >= 3 && ["mermaid", "svg"].iter().any(|kind| language.eq_ignore_ascii_case(kind))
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
    /// Found when the text is parsed, not with each frame.
    found: Arc<Mutex<Found>>,
}

/// Where a picture is, when that was looked at, and its size in pixels if its file tells it.
struct Found {
    picture: Picture,
    at: Instant,
    size: Option<(u32, u32)>,
}

impl Found {
    fn new(address: &str, folder: &Path) -> Self {
        let picture = Picture::at(address, folder);
        let size = match &picture {
            Picture::File(path, Some(_)) => codez_backend::attachments::picture_size(path),
            _ => None,
        };
        Self { picture, at: Instant::now(), size }
    }
}

impl ReplyPicture {
    pub fn at(address: &str, alt: &str, folder: &Path) -> Self {
        let found = Arc::new(Mutex::new(Found::new(address, folder)));
        Self {
            address: address.to_owned().into(),
            alt: alt.to_owned().into(),
            folder: folder.to_owned(),
            found,
        }
    }

    /// The picture, and its size in pixels if known before it loads. A file is looked at again now and
    /// then: one that the agent writes later shows as soon as it is there.
    fn found(&self) -> (Picture, Option<(u32, u32)>) {
        let mut found = self.found.lock().unwrap_or_else(|error| error.into_inner());
        let is_due = match found.picture {
            Picture::File(_, None) => true,
            Picture::File(_, Some(_)) => found.at.elapsed() >= RECHECK,
            _ => false,
        };
        if is_due {
            let again = Picture::at(&self.address, &self.folder);
            if again != found.picture {
                *found = Found::new(&self.address, &self.folder);
            }
            found.at = Instant::now();
        }
        (found.picture.clone(), found.size)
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
        let (picture, known) = self.picture.found();
        let image = match window.use_asset::<Loader>(&picture, cx) {
            Some(Ok(image)) => image,
            // Its alt text instead, as the text would show it.
            Some(Err(_)) => {
                return div().text_color(colors.secondary).child(self.picture.alt).into_any_element();
            }
            // The place of the picture, if its file tells its size.
            None => {
                return match known {
                    Some((width, height)) => {
                        let (width, height) = (width as f32, height as f32);
                        let scale = window.scale_factor();
                        self.outer(width, scale).child(frame(width, height)).into_any_element()
                    }
                    None => div().h(px(if self.is_inline { 16.0 } else { 24.0 })).into_any_element(),
                };
            }
        };
        let size = image.size(0);
        let (width, height) = (size.width.0.max(1) as f32, size.height.0.max(1) as f32);
        let scale = if picture.is_svg() { SVG_SCALE } else { window.scale_factor() };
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
        let frame = frame(width, height).child(
            img(ImageSource::from(image))
                .absolute()
                .inset_0()
                .size_full()
                .rounded(px(8.0))
                .debug_selector(|| "reply-picture".into()),
        );
        self.outer(width, scale)
            .id(self.id)
            .group(PICTURE)
            .child(frame)
            .child(button)
            .children(large)
            .cursor_pointer()
            // Not the start of a text selection.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(move |_, window, cx| diagram::open_large(&opener, window, cx))
            .into_any_element()
    }
}

impl ReplyPictureView {
    /// The box of a picture of `width` pixels, `scale` of them for each point, as wide as it shows.
    fn outer(&self, width: f32, scale: f32) -> gpui_kit::Div {
        div()
            .relative()
            .w(px(shown_width(width, scale, self.is_inline)))
            .when(!self.is_inline, |picture| picture.max_w_full())
    }
}

/// A box of the shape of a picture of `width` × `height` pixels, as wide as the one it is in. Its height
/// comes from its width: an image without a height of its own would be as tall as the file, with the
/// picture in its middle and empty space around it.
fn frame(width: f32, height: f32) -> gpui_kit::Div {
    div().relative().w_full().aspect_ratio(width.max(1.0) / height.max(1.0))
}

/// How wide a picture of `width` pixels shows at most: as large as on the screen it was made for, and not
/// wider than the chat or than a line of text allows.
fn shown_width(width: f32, scale: f32, is_inline: bool) -> f32 {
    let widest = if is_inline { INLINE_WIDEST } else { BLOCK_WIDEST };
    (width.max(1.0) / scale.max(1.0)).min(widest)
}

impl Picture {
    /// Whether it is drawn from an SVG text, which has its size in points.
    fn is_svg(&self) -> bool {
        let ends_svg = |text: &str| text.to_ascii_lowercase().ends_with(".svg");
        match self {
            Self::File(path, _) => path.extension().is_some_and(|end| end.eq_ignore_ascii_case("svg")),
            Self::Web(address) => Url::parse(address).is_ok_and(|url| ends_svg(url.path())),
            Self::Data(data) => data
                .address
                .split([';', ','])
                .next()
                .is_some_and(|kind| ends_svg(kind) || kind.to_ascii_lowercase().ends_with("svg+xml")),
            Self::Refused => false,
        }
    }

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
            return Self::Data(Data::new(address));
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
                (None, Picture::Data(data)) => decode(&data.address, svg),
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
    fn a_diagram_has_its_size_later_too() {
        assert!(are_in("Here:\n\n```mermaid\ngraph TD\n```\n"));
        assert!(are_in("> ~~~ SVG\n<svg/>\n~~~"));
        assert!(!are_in("```rust\nlet svg = 1;\n```"));
        assert!(!are_in("A mermaid is not a diagram."));
    }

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

    /// A black PNG of this size, made without a library: one bit for each pixel, not compressed.
    fn png(width: u32, height: u32) -> Vec<u8> {
        let row = 1 + width.div_ceil(8) as usize;
        let raw = vec![0; row * height as usize];
        let mut zlib = vec![0x78, 0x01];
        let blocks: Vec<_> = raw.chunks(65_535).collect();
        for (index, block) in blocks.iter().enumerate() {
            let length = block.len() as u16;
            zlib.push(u8::from(index + 1 == blocks.len()));
            zlib.extend(length.to_le_bytes().into_iter().chain((!length).to_le_bytes()));
            zlib.extend_from_slice(block);
        }
        let (a, b) = raw.iter().fold((1u32, 0u32), |(a, b), byte| {
            let a = (a + u32::from(*byte)) % 65_521;
            (a, (b + a) % 65_521)
        });
        zlib.extend(((b << 16) | a).to_be_bytes());
        let mut header = [width.to_be_bytes(), height.to_be_bytes()].concat();
        header.extend([1, 0, 0, 0, 0]);
        let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
        for (kind, data) in [(b"IHDR", header), (b"IDAT", zlib), (b"IEND", Vec::new())] {
            let body = [kind.as_slice(), &data].concat();
            file.extend((data.len() as u32).to_be_bytes());
            file.extend(&body);
            file.extend(crc(&body).to_be_bytes());
        }
        file
    }

    fn crc(bytes: &[u8]) -> u32 {
        let mut crc = !0u32;
        for byte in bytes {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                crc = if crc & 1 == 1 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
            }
        }
        !crc
    }

    struct Column {
        picture: ReplyPicture,
        width: f32,
    }

    impl Render for Column {
        fn render(&mut self, _: &mut Window, _: &mut gpui_kit::Context<Self>) -> impl IntoElement {
            div().w(px(self.width)).child(self.picture.clone().element("picture".into()))
        }
    }

    /// The size that a picture shows in a column this wide, on a screen of two pixels for each point.
    fn shown_in(width: f32, cx: &mut gpui_kit::TestAppContext) -> gpui_kit::Size<gpui_kit::Pixels> {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("plan.png"), png(3040, 2180)).unwrap();
        let picture = ReplyPicture::at("plan.png", "Plan", folder.path());
        assert_eq!(picture.found().1, Some((3040, 2180)), "known before it loads");
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::apply(&crate::preferences::Preferences::default(), cx);
        });
        let (_, cx) = cx.add_window_view(move |_, _| Column { picture, width });
        for _ in 0..50 {
            cx.run_until_parked();
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
            if let Some(bounds) = cx.debug_bounds("reply-picture") {
                return bounds.size;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("the picture did not load")
    }

    #[gpui_kit::test]
    fn a_large_picture_is_as_tall_as_it_shows(cx: &mut gpui_kit::TestAppContext) {
        let size = shown_in(680.0, cx);
        assert_eq!(size.width, px(680.0));
        assert!((f32::from(size.height) - 680.0 * 2180.0 / 3040.0).abs() < 1.0, "{size:?}");
    }

    #[gpui_kit::test]
    fn a_picture_in_a_narrow_column_keeps_its_shape(cx: &mut gpui_kit::TestAppContext) {
        let size = shown_in(400.0, cx);
        assert_eq!(size.width, px(400.0));
        assert!((f32::from(size.height) - 400.0 * 2180.0 / 3040.0).abs() < 1.0, "{size:?}");
    }

    #[test]
    fn a_data_address_is_known_by_its_hash() {
        let address = "data:image/png;base64,aGk=";
        assert_eq!(Picture::at(address, Path::new("")), Picture::at(address, Path::new("")));
        assert_ne!(
            Picture::at(address, Path::new("")),
            Picture::at("data:image/png;base64,aGl=", Path::new(""))
        );
    }
}
