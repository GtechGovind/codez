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
    App, Asset, Image, ImageAssetLoader, ImageCacheError, ImageFormat, ImageSource, RenderImage, Resource,
    SharedString, SharedUri, SvgRenderer, http_client::Url,
};
use percent_encoding::percent_decode_str;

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

/// Goes up with every picture that was loaded. Its row has another height then.
pub fn loaded() -> usize {
    LOADED.load(Ordering::Relaxed)
}

impl Picture {
    fn at(address: &str, folder: &Path) -> Self {
        let starts_with =
            |start: &str| address.get(..start.len()).is_some_and(|text| text.eq_ignore_ascii_case(start));
        if starts_with("http://") || starts_with("https://") {
            return Self::Web(address.to_owned().into());
        }
        if starts_with("data:") {
            return Self::Data(address.to_owned().into());
        }
        let path = path_of(address, folder);
        let modified = fs::metadata(&path).and_then(|file| file.modified()).ok();
        Self::File(path, modified)
    }
}

/// `docs/my%20plan.png`, `~/plan.png`, `/tmp/plan.png` or `file:///tmp/plan.png`.
fn path_of(address: &str, folder: &Path) -> PathBuf {
    if address.starts_with("file:")
        && let Some(path) = Url::parse(address).ok().and_then(|url| url.to_file_path().ok())
    {
        return path;
    }
    let full = |address: &str| match (address.strip_prefix("~/"), std::env::home_dir()) {
        (Some(rest), Some(home)) => home.join(rest),
        // A full path replaces the folder.
        _ => folder.join(address),
    };
    let as_written = full(address);
    if as_written.exists() {
        return as_written;
    }
    full(&percent_decode_str(address).decode_utf8_lossy())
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
            Picture::Data(_) => None,
        };
        let resource = resource.map(|resource| ImageAssetLoader::load(resource, cx));
        async move {
            let image = match (resource, picture) {
                (Some(resource), _) => resource.await,
                (None, Picture::Data(address)) => decode(&address, svg),
                (None, _) => unreachable!("only data is not a resource"),
            };
            LOADED.fetch_add(1, Ordering::Relaxed);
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
        assert!(matches!(Picture::at("data:image/png;base64,aGk=", folder), Picture::Data(_)));
        assert_eq!(image_in("data:image/png;base64,aGk=").unwrap().bytes(), b"hi");
        assert!(image_in("data:text/plain,hi").is_none());
    }
}
