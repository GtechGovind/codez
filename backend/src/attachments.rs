//! What the user adds to a message: pictures, files, folders, long pastes and web pages.
//!
//! An attachment is checked when it is added, so the app can say at once what is wrong. A file is read
//! when the message is sent, so the AI sees it as it is then.

use std::{
    collections::hash_map::DefaultHasher,
    fs,
    hash::{Hash, Hasher},
    io::{Cursor, Read},
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use anyhow::{Context, Result, bail, ensure};
use image::{
    DynamicImage, ImageDecoder, ImageFormat, ImageReader, imageops::FilterType, metadata::Orientation,
};

use crate::{
    domain::{Attached, Attachment, Picture},
    files::write_bytes,
    project::SKIPPED_FOLDERS,
};

/// The most pictures in one message.
pub const MAX_PICTURES: usize = 10;
/// A larger picture is made smaller, which providers would do anyway, at our cost.
pub const MAX_SIDE: u32 = 2000;
/// Over this, a picture is stored again as a JPEG, because providers refuse large ones.
const MAX_PICTURE_BYTES: usize = 4_000_000;
/// The most that is read of a dropped picture or PDF.
const MAX_FILE_BYTES: u64 = 30_000_000;
/// The start of a longer text file is sent, and the AI reads the rest with its tools.
const MAX_LINES: usize = 2000;
const MAX_TEXT_BYTES: usize = 200_000;
/// How deep and how long the tree of a folder is.
const TREE_DEPTH: usize = 2;
const TREE_ENTRIES: usize = 400;
/// The most files that `@` lists.
const MAX_PROJECT_FILES: usize = 20_000;
const PAGE_TIMEOUT: Duration = Duration::from_secs(20);
const MAX_PAGE_BYTES: usize = 5_000_000;
const MAX_PAGE_CHARS: usize = 100_000;

/// A file or folder that was checked, and whether its name looks like a secret, so the app asks first.
#[derive(Debug, Clone, PartialEq)]
pub struct Opened {
    pub attachment: Attachment,
    pub is_secret: bool,
}

// ---- When it is added ----

/// Checks a picture, and makes it smaller if it is larger than [`MAX_SIDE`].
pub fn picture(bytes: &[u8]) -> Result<Picture> {
    let format = image::guess_format(bytes).ok().context("this is not a picture")?;
    let mime = match format {
        ImageFormat::Png => "image/png",
        ImageFormat::Jpeg => "image/jpeg",
        ImageFormat::Gif => "image/gif",
        ImageFormat::WebP => "image/webp",
        other => bail!("{} pictures cannot be sent; use PNG, JPEG, GIF or WebP", other.extensions_str()[0]),
    };
    let mut decoder = ImageReader::with_format(Cursor::new(bytes), format)
        .into_decoder()
        .context("this picture is damaged")?;
    // A phone stores a photo as its sensor saw it, and notes how to turn it. The note is lost when the photo is
    // stored again, and not every provider reads it.
    let turn = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut image = DynamicImage::from_decoder(decoder).context("this picture is damaged")?;
    image.apply_orientation(turn);
    let (width, height) = (image.width(), image.height());
    let is_upright = turn == Orientation::NoTransforms;
    if is_upright && width.max(height) <= MAX_SIDE && bytes.len() <= MAX_PICTURE_BYTES {
        return Ok(Picture { mime, bytes: Arc::from(bytes), width, height });
    }
    let image = match width.max(height) > MAX_SIDE {
        true => image.resize(MAX_SIDE, MAX_SIDE, FilterType::Lanczos3),
        false => image,
    };
    fitting(image)
}

/// The width and height of a stored picture, read from its header.
pub fn picture_size(path: &Path) -> Option<(u32, u32)> {
    image::image_dimensions(path).ok()
}

/// A picture file, such as a dropped one.
pub fn picture_file(path: &Path) -> Result<Picture> {
    if is_foreign_picture(path) {
        return picture(&as_jpeg(path)?).with_context(|| name_of(path));
    }
    picture(&read_at_most(path, MAX_FILE_BYTES)?).with_context(|| name_of(path))
}

/// Pictures that providers do not take, such as the photos of an iPhone.
fn is_foreign_picture(path: &Path) -> bool {
    let extension = path.extension().map(|extension| extension.to_string_lossy().to_lowercase());
    matches!(extension.as_deref(), Some("heic" | "heif" | "tif" | "tiff" | "bmp"))
}

/// The picture as a JPEG, made by the tool that every Mac has.
#[cfg(target_os = "macos")]
fn as_jpeg(path: &Path) -> Result<Vec<u8>> {
    let folder = tempfile::tempdir()?;
    let made = folder.path().join("picture.jpg");
    let path = std::path::absolute(path)?;
    let mut sips = std::process::Command::new("/usr/bin/sips");
    sips.args(["-s", "format", "jpeg"]).arg(&path).arg("--out").arg(&made);
    let output = sips.output().context("this picture could not be turned into a JPEG")?;
    ensure!(output.status.success() && made.is_file(), "{} could not be turned into a JPEG", name_of(&path));
    read_at_most(&made, MAX_FILE_BYTES)
}

#[cfg(not(target_os = "macos"))]
fn as_jpeg(path: &Path) -> Result<Vec<u8>> {
    bail!("{} cannot be sent like this. Save it as a JPEG or PNG first", name_of(path))
}

/// Checks a dropped or picked file or folder. A picture becomes a [`Attachment::Picture`].
pub fn open(path: &Path) -> Result<Opened> {
    let is_secret = looks_secret(path);
    let metadata = fs::metadata(path).with_context(|| format!("{} cannot be read", name_of(path)))?;
    if metadata.is_dir() {
        return Ok(Opened { attachment: Attachment::Path(path.into()), is_secret });
    }
    if is_picture(path) {
        return Ok(Opened { attachment: Attachment::Picture(picture_file(path)?), is_secret });
    }
    let start = read_start(path, 8000)?;
    ensure!(is_pdf(&start) || is_text(&start), "{} is not a text file, a picture or a PDF", name_of(path));
    Ok(Opened { attachment: Attachment::Path(path.into()), is_secret })
}

/// Names that often hold keys or passwords.
pub fn looks_secret(path: &Path) -> bool {
    let name = path.file_name().map(|name| name.to_string_lossy().to_lowercase()).unwrap_or_default();
    let ends = [".pem", ".key", ".p12", ".pfx", ".keystore", ".jks"];
    let starts = ["id_rsa", "id_dsa", "id_ecdsa", "id_ed25519"];
    name == ".env"
        || name.starts_with(".env.")
        || name == ".netrc"
        || name == ".npmrc"
        || name == ".pypirc"
        || name.starts_with("credentials")
        || ends.iter().any(|end| name.ends_with(end))
        || starts.iter().any(|start| name.starts_with(start))
}

/// Fetches a web page as text.
pub async fn fetch_page(url: &str) -> Result<Attachment> {
    let url = url.trim();
    ensure!(
        url.starts_with("http://") || url.starts_with("https://"),
        "only http and https pages can be added"
    );
    let client = reqwest::Client::builder().timeout(PAGE_TIMEOUT).build()?;
    let mut response = client.get(url).send().await.with_context(|| format!("{url} could not be reached"))?;
    let status = response.status();
    ensure!(status.is_success(), "{url} answered {status}");
    let kind = response.headers().get("content-type").and_then(|kind| kind.to_str().ok()).unwrap_or("");
    let kind = kind.to_lowercase();
    let is_html = kind.contains("html") || kind.is_empty();
    let is_text = kind.starts_with("text/") || kind.contains("json") || kind.contains("xml");
    ensure!(is_html || is_text, "{url} is not a web page ({kind})");
    if response.content_length().is_some_and(|length| length > MAX_PAGE_BYTES as u64) {
        bail!("{url} is too large");
    }
    // Read in pieces, because a page without a length could be endless.
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.with_context(|| format!("{url} could not be read"))? {
        bytes.extend_from_slice(&chunk);
        ensure!(bytes.len() <= MAX_PAGE_BYTES, "{url} is too large");
    }
    let body = String::from_utf8_lossy(&bytes);
    let text = if is_html { page_text(&body) } else { body.trim().to_owned() };
    ensure!(!text.is_empty(), "{url} has no text");
    let text = match text.char_indices().nth(MAX_PAGE_CHARS) {
        Some((end, _)) => format!("{}\n[codez] The page was cut here, it is longer.", &text[..end]),
        None => text,
    };
    Ok(Attachment::Page { url: url.into(), text })
}

/// The files and folders of a project for `@`, as paths from its folder with `/`. Folders end with `/`.
/// Ignored files are left out, like git does.
pub fn project_files(folder: &Path) -> Vec<String> {
    let walker = ignore::WalkBuilder::new(folder)
        .hidden(false)
        .require_git(false)
        .filter_entry(|entry| {
            let is_folder = entry.file_type().is_some_and(|kind| kind.is_dir());
            !(is_folder && SKIPPED_FOLDERS.iter().any(|name| entry.file_name() == *name))
        })
        .build();
    let mut files: Vec<String> = walker
        .flatten()
        .filter(|entry| entry.depth() > 0)
        .take(MAX_PROJECT_FILES)
        .map(|entry| {
            let is_folder = entry.file_type().is_some_and(|kind| kind.is_dir());
            let path = shown_path(entry.path(), folder);
            if is_folder { format!("{path}/") } else { path }
        })
        .collect();
    files.sort();
    files
}

// ---- When it is sent ----

/// Turns an attachment into what the transcript keeps. Pictures and PDFs are stored in `store`, the
/// session's `attachments` folder. `reads_pdf` is false for models that cannot read PDFs.
pub(crate) fn attach(
    attachment: &Attachment,
    project: &Path,
    store: &Path,
    reads_pdf: bool,
) -> Result<Attached> {
    Ok(match attachment {
        Attachment::Picture(picture) => {
            Attached::Picture { file: store_file(store, &picture.bytes, picture.extension())? }
        }
        Attachment::Paste(text) => Attached::Paste { text: text.clone() },
        Attachment::Page { url, text } => Attached::Page { url: url.clone(), text: text.clone() },
        Attachment::Path(path) => {
            let path = &absolute(path, project);
            let shown = shown_path(path, project);
            let metadata = fs::metadata(path).with_context(|| format!("{shown} is gone"))?;
            if metadata.is_dir() {
                return Ok(Attached::Folder { tree: tree(path), path: format!("{shown}/") });
            }
            if is_picture(path) {
                let picture = picture_file(path)?;
                return Ok(Attached::Picture {
                    file: store_file(store, &picture.bytes, picture.extension())?,
                });
            }
            // A text file sends at most `MAX_TEXT_BYTES`, so only a little more is read.
            let bytes = read_start(path, MAX_TEXT_BYTES as u64 + 1)?;
            if is_pdf(&bytes) {
                ensure!(reads_pdf, "this model cannot read PDFs, so {} cannot be sent", name_of(path));
                let bytes = read_at_most(path, MAX_FILE_BYTES)?;
                return Ok(Attached::Pdf { name: name_of(path), file: store_file(store, &bytes, "pdf")? });
            }
            ensure!(is_text(&bytes), "{shown} is not a text file");
            let is_whole = bytes.len() as u64 >= metadata.len();
            Attached::File { text: cut(&String::from_utf8_lossy(&bytes), is_whole, &shown), path: shown }
        }
    })
}

/// Stores the bytes under a name made from them, so the same picture is stored once.
fn store_file(store: &Path, bytes: &[u8], extension: &str) -> Result<String> {
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    let name = format!("{:016x}-{}.{extension}", hasher.finish(), bytes.len());
    let file = store.join(&name);
    if !file.exists() {
        fs::create_dir_all(store)?;
        write_bytes(&file, bytes).context("could not store the file")?;
    }
    Ok(name)
}

/// The start of a long text, with a note on how to read the rest. `is_whole` is false when `text` is only
/// the start of the file, so that its lines are not all counted.
fn cut(text: &str, is_whole: bool, path: &str) -> String {
    let lines = text.lines().count();
    if is_whole && lines <= MAX_LINES && text.len() <= MAX_TEXT_BYTES {
        return text.to_owned();
    }
    let mut end = text.match_indices('\n').nth(MAX_LINES - 1).map_or(text.len(), |(end, _)| end);
    end = end.min(MAX_TEXT_BYTES);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let count = if is_whole { format!("{lines}") } else { format!("more than {lines}") };
    format!(
        "{}\n[codez] This is the start of {path}, which has {count} lines. Read the rest with your tools.",
        &text[..end]
    )
}

/// The folder and what is in it, two levels deep, the way git sees it.
fn tree(folder: &Path) -> String {
    let walker = ignore::WalkBuilder::new(folder)
        .hidden(false)
        .require_git(false)
        .max_depth(Some(TREE_DEPTH))
        .sort_by_file_name(|a, b| a.cmp(b))
        .filter_entry(|entry| !SKIPPED_FOLDERS.iter().any(|name| entry.file_name() == *name))
        .build();
    let entries: Vec<_> = walker.flatten().filter(|entry| entry.depth() > 0).collect();
    let mut lines: Vec<String> = entries
        .iter()
        .take(TREE_ENTRIES)
        .map(|entry| {
            let name = entry.file_name().to_string_lossy();
            let slash = if entry.file_type().is_some_and(|kind| kind.is_dir()) { "/" } else { "" };
            format!("{}{name}{slash}", "  ".repeat(entry.depth() - 1))
        })
        .collect();
    if entries.len() > TREE_ENTRIES {
        lines.push(format!("… and {} more", entries.len() - TREE_ENTRIES));
    }
    if lines.is_empty() {
        lines.push("(empty)".into());
    }
    lines.join("\n")
}

/// The text of a web page, without its code and tags.
fn page_text(html: &str) -> String {
    let mut text = String::new();
    let mut rest = html;
    let title = between(html, "<title", "</title>").map(|title| title.split_once('>').map_or(title, |t| t.1));
    if let Some(title) = title.map(|title| decode(title.trim())).filter(|title| !title.is_empty()) {
        text.push_str(&format!("# {title}\n\n"));
    }
    while let Some(start) = rest.find('<') {
        text.push_str(&decode(&rest[..start]));
        rest = &rest[start..];
        let lower: String = rest.chars().take(12).collect::<String>().to_ascii_lowercase();
        // Skip what is not text, with all it holds.
        let skipped = ["script", "style", "noscript", "svg", "head", "template"].into_iter().find(|tag| {
            lower.starts_with(&format!("<{tag}"))
                && !lower[1 + tag.len()..].starts_with(char::is_alphanumeric)
        });
        if let Some(tag) = skipped {
            let close = format!("</{tag}");
            rest = match find_ignoring_case(rest, &close) {
                Some(end) => rest[end..].find('>').map_or("", |gt| &rest[end + gt + 1..]),
                None => "",
            };
            continue;
        }
        if lower.starts_with("<!--") {
            rest = rest.find("-->").map_or("", |end| &rest[end + 3..]);
            continue;
        }
        let Some(end) = rest.find('>') else { break };
        let tag = lower.trim_start_matches(['<', '/']);
        let breaks =
            ["p", "div", "br", "li", "tr", "h1", "h2", "h3", "h4", "h5", "h6", "pre", "section", "article"];
        if breaks
            .iter()
            .any(|name| tag.starts_with(name) && !tag[name.len()..].starts_with(char::is_alphanumeric))
        {
            text.push('\n');
        }
        rest = &rest[end + 1..];
    }
    text.push_str(&decode(rest));
    // One space between words, at most one empty line between paragraphs.
    let mut lines: Vec<String> = Vec::new();
    for line in text.lines() {
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if !line.is_empty() || lines.last().is_some_and(|last| !last.is_empty()) {
            lines.push(line);
        }
    }
    lines.join("\n").trim().to_owned()
}

/// Where `needle`, which is ASCII, first is in `text`, in any case. The place is a char boundary, because
/// `needle` starts with an ASCII byte.
fn find_ignoring_case(text: &str, needle: &str) -> Option<usize> {
    let needle = needle.as_bytes();
    text.as_bytes().windows(needle.len()).position(|window| window.eq_ignore_ascii_case(needle))
}

fn between<'a>(text: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let lower = text.to_ascii_lowercase();
    let from = lower.find(start)?;
    let to = from + lower[from..].find(end)?;
    text.get(from + start.len()..to)
}

/// The entities that pages use most.
fn decode(text: &str) -> String {
    if !text.contains('&') {
        return text.to_owned();
    }
    let mut decoded = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        decoded.push_str(&rest[..start]);
        rest = &rest[start..];
        let entity = rest.find(';').filter(|end| *end <= 10).map(|end| &rest[1..end]);
        let letter = entity.and_then(|entity| match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" | "#39" => Some('\''),
            "nbsp" => Some(' '),
            number => {
                let code = match number.strip_prefix("#x").or_else(|| number.strip_prefix("#X")) {
                    Some(hex) => u32::from_str_radix(hex, 16).ok(),
                    None => number.strip_prefix('#').and_then(|decimal| decimal.parse().ok()),
                };
                code.and_then(char::from_u32)
            }
        });
        match (letter, entity) {
            (Some(letter), Some(entity)) => {
                decoded.push(letter);
                rest = &rest[entity.len() + 2..];
            }
            _ => {
                decoded.push('&');
                rest = &rest[1..];
            }
        }
    }
    decoded.push_str(rest);
    decoded
}

/// The picture, stored again until it is at most [`MAX_PICTURE_BYTES`]: first as it is, then as a JPEG,
/// which has no transparency but is much smaller, and then smaller and smaller.
fn fitting(image: DynamicImage) -> Result<Picture> {
    let picture = encode(&image)?;
    if picture.bytes.len() <= MAX_PICTURE_BYTES {
        return Ok(picture);
    }
    let mut image = DynamicImage::ImageRgb8(image.to_rgb8());
    loop {
        let picture = encode(&image)?;
        if picture.bytes.len() <= MAX_PICTURE_BYTES {
            return Ok(picture);
        }
        let (width, height) = (image.width() * 3 / 4, image.height() * 3 / 4);
        ensure!(width.max(height) >= 100, "this picture is too large");
        image = image.resize(width, height, FilterType::Triangle);
    }
}

fn encode(image: &DynamicImage) -> Result<Picture> {
    let mut bytes = Vec::new();
    let (format, mime) = match image.color().has_alpha() {
        true => (ImageFormat::Png, "image/png"),
        false => (ImageFormat::Jpeg, "image/jpeg"),
    };
    let image =
        if format == ImageFormat::Jpeg { DynamicImage::ImageRgb8(image.to_rgb8()) } else { image.clone() };
    image.write_to(&mut Cursor::new(&mut bytes), format).context("the picture could not be made smaller")?;
    Ok(Picture { mime, bytes: bytes.into(), width: image.width(), height: image.height() })
}

/// The whole file, if it is not larger than `limit`.
fn read_at_most(path: &Path, limit: u64) -> Result<Vec<u8>> {
    let bytes = read_start(path, limit + 1)?;
    ensure!(bytes.len() as u64 <= limit, "{} is too large", name_of(path));
    Ok(bytes)
}

/// The first `limit` bytes of the file, or all of it if it is shorter.
fn read_start(path: &Path, limit: u64) -> Result<Vec<u8>> {
    let file = fs::File::open(path).with_context(|| format!("{} cannot be read", name_of(path)))?;
    let mut bytes = Vec::new();
    file.take(limit).read_to_end(&mut bytes).with_context(|| format!("{} cannot be read", name_of(path)))?;
    Ok(bytes)
}

fn is_picture(path: &Path) -> bool {
    let extension = path.extension().map(|extension| extension.to_string_lossy().to_lowercase());
    matches!(extension.as_deref(), Some("png" | "jpg" | "jpeg" | "gif" | "webp")) || is_foreign_picture(path)
}

fn is_pdf(bytes: &[u8]) -> bool {
    bytes.starts_with(b"%PDF")
}

/// Text has no zero bytes. UTF-16 files are rare in projects.
fn is_text(bytes: &[u8]) -> bool {
    !bytes.iter().take(8000).any(|byte| *byte == 0)
}

fn absolute(path: &Path, project: &Path) -> PathBuf {
    if path.is_absolute() { path.into() } else { project.join(path) }
}

/// From the project folder with `/`, or the full path for a file outside it.
fn shown_path(path: &Path, project: &Path) -> String {
    match path.strip_prefix(project) {
        Ok(relative) => {
            relative.components().map(|part| part.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/")
        }
        Err(_) => path.display().to_string(),
    }
}

fn name_of(path: &Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |name| name.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_large_transparent_picture_is_made_to_fit() {
        // Noise does not compress, so as a PNG it is far over the limit.
        let mut seed = 1u32;
        let image = image::RgbaImage::from_fn(1500, 1500, |_, _| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            image::Rgba(seed.to_le_bytes())
        });
        let picture = fitting(DynamicImage::ImageRgba8(image)).unwrap();
        assert!(picture.bytes.len() <= MAX_PICTURE_BYTES);
        assert_eq!(picture.mime, "image/jpeg");
    }

    #[test]
    fn skipped_tags_are_found_in_any_case() {
        let html = "<p>a</p><SCRIPT>x</Script><p>ü</p><Style>y</STYLE><p>b</p>";
        assert_eq!(page_text(html), "a\n\nü\n\nb");
        assert_eq!(find_ignoring_case("éa</SVG>", "</svg"), Some(3));
    }

    fn png(width: u32, height: u32) -> Vec<u8> {
        let image = DynamicImage::new_rgb8(width, height);
        let mut bytes = Vec::new();
        image.write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png).unwrap();
        bytes
    }

    #[test]
    fn a_small_picture_is_kept_as_it_is() {
        let bytes = png(40, 30);
        let picture = picture(&bytes).unwrap();
        assert_eq!((picture.mime, picture.width, picture.height), ("image/png", 40, 30));
        assert_eq!(&*picture.bytes, &bytes[..]);
    }

    #[test]
    fn a_photo_is_turned_the_right_way_up() {
        let mut bytes = Vec::new();
        let image = DynamicImage::new_rgb8(40, 30);
        image.write_to(&mut Cursor::new(&mut bytes), ImageFormat::Jpeg).unwrap();
        // The note of a phone that was held upright: orientation 6, turn by 90°.
        let note =
            b"\xff\xe1\x00\x22Exif\0\0MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0";
        bytes.splice(2..2, note.iter().copied());
        let picture = picture(&bytes).unwrap();
        assert_eq!((picture.width, picture.height), (30, 40));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_picture_that_providers_do_not_take_becomes_a_jpeg() {
        let folder = tempfile::tempdir().unwrap();
        let (png_file, tiff) = (folder.path().join("a.png"), folder.path().join("a.tiff"));
        fs::write(&png_file, png(40, 30)).unwrap();
        let mut sips = std::process::Command::new("/usr/bin/sips");
        sips.args(["-s", "format", "tiff"]).arg(&png_file).arg("--out").arg(&tiff);
        assert!(sips.output().unwrap().status.success());
        let opened = open(&tiff).unwrap();
        let Attachment::Picture(picture) = opened.attachment else { panic!("it is a picture") };
        assert_eq!((picture.mime, picture.width, picture.height), ("image/jpeg", 40, 30));
    }

    #[test]
    fn a_large_picture_is_made_smaller() {
        let picture = picture(&png(4000, 3000)).unwrap();
        assert_eq!((picture.width, picture.height), (2000, 1500));
        assert_eq!(picture.mime, "image/jpeg");
    }

    #[test]
    fn only_pictures_are_added() {
        let folder = tempfile::tempdir().unwrap();
        assert!(picture(b"PK\x03\x04 not a picture").is_err());
        assert!(picture(&png(10, 10)[..40]).is_err(), "a broken PNG");
        let zip = folder.path().join("a.zip");
        fs::write(&zip, b"PK\x03\x04\0\0\0").unwrap();
        assert!(open(&zip).unwrap_err().to_string().contains("not a text file"));
        let broken = folder.path().join("b.png");
        fs::write(&broken, b"\x89PNG broken").unwrap();
        assert!(open(&broken).is_err());
    }

    #[test]
    fn a_secret_asks_first() {
        let folder = tempfile::tempdir().unwrap();
        for name in [".env", ".env.local", "server.pem", "id_ed25519"] {
            let file = folder.path().join(name);
            fs::write(&file, "x").unwrap();
            assert!(open(&file).unwrap().is_secret, "{name}");
        }
        let file = folder.path().join("main.rs");
        fs::write(&file, "fn main() {}").unwrap();
        assert!(!open(&file).unwrap().is_secret);
    }

    #[test]
    fn a_long_file_is_cut_with_a_note() {
        let folder = tempfile::tempdir().unwrap();
        let text: String = (1..=5000).map(|line| format!("line {line}\n")).collect();
        fs::write(folder.path().join("long.txt"), &text).unwrap();
        assert!(open(&folder.path().join("long.txt")).is_ok(), "a long file can be added");
        let mut pdf = b"%PDF-1.4\n".to_vec();
        pdf.resize(20_000, b' ');
        fs::write(folder.path().join("big.pdf"), &pdf).unwrap();
        assert!(open(&folder.path().join("big.pdf")).is_ok(), "a PDF over 8 KB can be added");
        let store = folder.path().join("store");
        let attached = attach(&Attachment::Path("long.txt".into()), folder.path(), &store, true).unwrap();
        let Attached::File { path, text } = attached else { panic!("{attached:?}") };
        assert_eq!(path, "long.txt");
        assert!(text.contains("line 2000\n[codez] This is the start of long.txt, which has 5000 lines"));
        assert!(!text.contains("line 2001"));
    }

    #[test]
    fn a_file_larger_than_what_is_read_has_more_lines() {
        let folder = tempfile::tempdir().unwrap();
        let text = "x\n".repeat(MAX_TEXT_BYTES);
        fs::write(folder.path().join("huge.txt"), &text).unwrap();
        let store = folder.path().join("store");
        let attached = attach(&Attachment::Path("huge.txt".into()), folder.path(), &store, true).unwrap();
        let Attached::File { text, .. } = attached else { panic!("{attached:?}") };
        assert!(text.contains("which has more than 100001 lines"), "{}", &text[text.len() - 200..]);
    }

    #[test]
    fn a_file_is_read_when_it_is_sent() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("src").join("main.rs");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, "old").unwrap();
        let attachment = open(&file).unwrap().attachment;
        fs::write(&file, "new").unwrap();
        let attached = attach(&attachment, folder.path(), &folder.path().join("store"), true).unwrap();
        assert_eq!(attached, Attached::File { path: "src/main.rs".into(), text: "new".into() });
    }

    #[test]
    fn a_folder_is_sent_as_its_tree() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        fs::create_dir_all(root.join("app/src/deep")).unwrap();
        fs::write(root.join("app/src/deep/far.rs"), "").unwrap();
        fs::write(root.join("app/src/lib.rs"), "").unwrap();
        fs::write(root.join("app/Cargo.toml"), "").unwrap();
        let attached = attach(&Attachment::Path(root.join("app")), root, &root.join("store"), true).unwrap();
        let Attached::Folder { path, tree } = attached else { panic!() };
        assert_eq!(path, "app/");
        assert_eq!(tree, "Cargo.toml\nsrc/\n  deep/\n  lib.rs");
    }

    #[test]
    fn a_pdf_goes_to_models_that_read_it() {
        let folder = tempfile::tempdir().unwrap();
        let (root, store) = (folder.path(), folder.path().join("store"));
        fs::write(root.join("spec.pdf"), b"%PDF-1.7 \0 binary").unwrap();
        let pdf = Attachment::Path("spec.pdf".into());
        let Attached::Pdf { name, file } = attach(&pdf, root, &store, true).unwrap() else { panic!() };
        assert_eq!(name, "spec.pdf");
        assert!(store.join(file).exists());
        assert!(attach(&pdf, root, &store, false).unwrap_err().to_string().contains("cannot read PDFs"));
    }

    #[test]
    fn the_same_picture_is_stored_once() {
        let folder = tempfile::tempdir().unwrap();
        let picture = Attachment::Picture(picture(&png(8, 8)).unwrap());
        let first = attach(&picture, folder.path(), folder.path(), true).unwrap();
        let second = attach(&picture, folder.path(), folder.path(), true).unwrap();
        assert_eq!(first, second);
        let Attached::Picture { file } = first else { panic!() };
        assert!(file.ends_with(".png"));
    }

    #[test]
    fn at_lists_project_files() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        fs::create_dir_all(root.join("src")).unwrap();
        fs::create_dir_all(root.join("target/debug")).unwrap();
        fs::write(root.join("src/main.rs"), "").unwrap();
        fs::write(root.join("target/debug/app"), "").unwrap();
        fs::write(root.join(".gitignore"), "target/\n").unwrap();
        assert_eq!(project_files(root), [".gitignore", "src/", "src/main.rs"]);
    }

    #[test]
    fn a_page_becomes_text() {
        let html = "<html><head><title>Docs &amp; more</title><style>p{}</style></head><body>\
            <script>alert(1)</script><h1>Hello</h1><p>One&nbsp;two   <b>three</b></p><!-- no --><div>4 &lt; 5</div></body>";
        assert_eq!(page_text(html), "# Docs & more\n\nHello\n\nOne two three\n\n4 < 5");
    }
}
