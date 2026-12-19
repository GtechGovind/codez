//! Copy SVG, Copy PNG and Save… of a diagram. The PNG is drawn with resvg on a background thread, and
//! written here, so that it needs no other crate.

use std::path::{Path, PathBuf};

use gpui_kit::{App, AppContext, ClipboardItem, Image, ImageFormat, SvgRenderer};

use super::drawing::Diagram;

/// The longest side of a copied or saved PNG, in pixels.
const LARGEST_PNG: f32 = 4096.0;

pub fn copy_svg(diagram: &Diagram, is_dark: bool, cx: &mut App) {
    let svg = String::from_utf8_lossy(diagram.of_theme(is_dark).bytes()).into_owned();
    cx.write_to_clipboard(ClipboardItem::new_string(svg));
}

pub fn copy_png(diagram: &Diagram, is_dark: bool, cx: &mut App) {
    let (svg, renderer) = (diagram.of_theme(is_dark).bytes().to_vec(), cx.svg_renderer());
    let size = diagram.width.max(diagram.height);
    let drawing = cx.background_spawn(async move { png_of(&svg, size, &renderer) });
    cx.spawn(async move |cx| {
        let Some(png) = drawing.await else { return };
        cx.update(|cx| {
            cx.write_to_clipboard(ClipboardItem::new_image(&Image::from_bytes(ImageFormat::Png, png)))
        });
    })
    .detach();
}

/// Asks where, then writes an SVG, or a PNG if the name ends with `.png`.
pub fn save(diagram: &Diagram, is_dark: bool, cx: &mut App) {
    let (svg, renderer) = (diagram.of_theme(is_dark).bytes().to_vec(), cx.svg_renderer());
    let size = diagram.width.max(diagram.height);
    let name = format!("diagram.{}", if is_svg_text(&svg) { "svg" } else { "png" });
    let place = cx.prompt_for_new_path(&start_folder(), Some(&name));
    cx.spawn(async move |cx| {
        let Ok(Ok(Some(path))) = place.await else { return };
        let writing = cx.background_spawn(async move {
            let bytes = if is_png(&path) { png_of(&svg, size, &renderer)? } else { svg };
            std::fs::write(&path, bytes).ok()
        });
        if writing.await.is_none() {
            eprintln!("codez: the diagram could not be saved");
        }
    })
    .detach();
}

fn is_svg_text(bytes: &[u8]) -> bool {
    bytes.trim_ascii_start().starts_with(b"<")
}

fn is_png(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
}

fn start_folder() -> PathBuf {
    let home = std::env::home_dir().unwrap_or_default();
    let downloads = home.join("Downloads");
    if downloads.is_dir() { downloads } else { home }
}

/// The SVG drawn sharp, as a PNG. `size` is its longest side.
fn png_of(svg: &[u8], size: f32, renderer: &SvgRenderer) -> Option<Vec<u8>> {
    // GPUI draws twice as sharp as asked, which is right for a screen of today.
    let scale = (LARGEST_PNG / 2.0 / size.max(1.0)).min(1.0);
    let image = renderer.render_single_frame(svg, scale).ok()?;
    let size = image.size(0);
    let mut pixels = image.as_bytes(0)?.to_vec();
    // GPUI keeps BGRA.
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Some(png(size.width.0 as u32, size.height.0 as u32, &pixels))
}

/// A PNG of RGBA pixels.
pub fn png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let row = width as usize * 4;
    let mut raw = Vec::with_capacity((row + 1) * height as usize);
    for line in rgba.chunks_exact(row.max(1)).take(height as usize) {
        raw.push(0);
        raw.extend_from_slice(line);
    }
    let mut header = Vec::with_capacity(13);
    header.extend_from_slice(&width.to_be_bytes());
    header.extend_from_slice(&height.to_be_bytes());
    // 8 bits, RGBA, deflate, no filter, not interlaced.
    header.extend_from_slice(&[8, 6, 0, 0, 0]);
    let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut file, b"IHDR", &header);
    chunk(&mut file, b"IDAT", &zlib(&raw));
    chunk(&mut file, b"IEND", &[]);
    file
}

fn chunk(file: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    file.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = file.len();
    file.extend_from_slice(kind);
    file.extend_from_slice(data);
    let crc = crc32(&file[start..]);
    file.extend_from_slice(&crc.to_be_bytes());
}

/// zlib around [`deflate`].
fn zlib(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    out.extend_from_slice(&deflate(data));
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

/// How far back a repeat is looked for, and how many places are tried. Diagrams are mostly plain
/// colours, which repeat close by.
const WINDOW: usize = 32 * 1024;
const TRIES: usize = 16;
const HASH_BITS: u32 = 15;
const LENGTH_BASES: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195,
    227, 258,
];
const LENGTH_EXTRA: [u8; 29] =
    [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const DISTANCE_BASES: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073,
    4097, 6145, 8193, 12289, 16385, 24577,
];
const DISTANCE_EXTRA: [u8; 30] =
    [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];

/// Deflate with the fixed codes of the format and repeats found by a hash of three bytes.
pub fn deflate(data: &[u8]) -> Vec<u8> {
    let mut bits = Bits::default();
    // One block, the last, with the fixed codes.
    bits.put(0b011, 3);
    let mut head = vec![usize::MAX; 1 << HASH_BITS];
    let mut previous = vec![usize::MAX; WINDOW];
    let hash = |at: usize| {
        let key = u32::from(data[at]) | u32::from(data[at + 1]) << 8 | u32::from(data[at + 2]) << 16;
        (key.wrapping_mul(2_654_435_761) >> (32 - HASH_BITS)) as usize
    };
    let insert = |at: usize, head: &mut Vec<usize>, previous: &mut Vec<usize>| {
        if at + 2 < data.len() {
            let key = hash(at);
            previous[at % WINDOW] = head[key];
            head[key] = at;
        }
    };
    let mut at = 0;
    while at < data.len() {
        let (mut best, mut distance) = (0, 0);
        if at + 2 < data.len() {
            let mut candidate = head[hash(at)];
            let longest = (data.len() - at).min(258);
            for _ in 0..TRIES {
                if candidate == usize::MAX || at - candidate > WINDOW - 1 {
                    break;
                }
                let length =
                    data[candidate..].iter().zip(&data[at..at + longest]).take_while(|(a, b)| a == b).count();
                if length > best {
                    (best, distance) = (length, at - candidate);
                    if length == longest {
                        break;
                    }
                }
                let next = previous[candidate % WINDOW];
                if next == usize::MAX || next >= candidate {
                    break;
                }
                candidate = next;
            }
        }
        if best >= 3 {
            put_length(&mut bits, best);
            put_distance(&mut bits, distance);
            for step in at..at + best {
                insert(step, &mut head, &mut previous);
            }
            at += best;
        } else {
            put_symbol(&mut bits, u16::from(data[at]));
            insert(at, &mut head, &mut previous);
            at += 1;
        }
    }
    put_symbol(&mut bits, 256);
    bits.finish()
}

/// Bits from the lowest, as deflate writes them.
#[derive(Default)]
struct Bits {
    out: Vec<u8>,
    word: u64,
    count: u32,
}

impl Bits {
    fn put(&mut self, value: u32, count: u32) {
        self.word |= u64::from(value) << self.count;
        self.count += count;
        while self.count >= 8 {
            self.out.push(self.word as u8);
            self.word >>= 8;
            self.count -= 8;
        }
    }

    /// A Huffman code, which is written from its highest bit.
    fn put_code(&mut self, code: u32, count: u32) {
        self.put(code.reverse_bits() >> (32 - count), count);
    }

    fn finish(mut self) -> Vec<u8> {
        if self.count > 0 {
            self.out.push(self.word as u8);
        }
        self.out
    }
}

fn put_symbol(bits: &mut Bits, symbol: u16) {
    let symbol = u32::from(symbol);
    match symbol {
        0..=143 => bits.put_code(0x30 + symbol, 8),
        144..=255 => bits.put_code(0x190 + symbol - 144, 9),
        256..=279 => bits.put_code(symbol - 256, 7),
        _ => bits.put_code(0xC0 + symbol - 280, 8),
    }
}

fn put_length(bits: &mut Bits, length: usize) {
    let index = LENGTH_BASES.iter().rposition(|base| usize::from(*base) <= length).unwrap_or(0);
    put_symbol(bits, 257 + index as u16);
    bits.put((length - usize::from(LENGTH_BASES[index])) as u32, u32::from(LENGTH_EXTRA[index]));
}

fn put_distance(bits: &mut Bits, distance: usize) {
    let index = DISTANCE_BASES.iter().rposition(|base| usize::from(*base) <= distance).unwrap_or(0);
    bits.put_code(index as u32, 5);
    bits.put((distance - usize::from(DISTANCE_BASES[index])) as u32, u32::from(DISTANCE_EXTRA[index]));
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for byte in data {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for block in data.chunks(5552) {
        for byte in block {
            a += u32::from(*byte);
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    (b << 16) | a
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksums_are_those_of_png() {
        assert_eq!(crc32(b"IEND"), 0xAE42_6082);
        assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
    }

    #[test]
    fn a_plain_picture_is_small_and_reads_again() {
        let (width, height) = (300u32, 200u32);
        let mut pixels = Vec::new();
        for y in 0..height {
            for x in 0..width {
                let color = if (x / 40 + y / 40) % 2 == 0 { [20, 120, 220, 255] } else { [250, 250, 250, 0] };
                pixels.extend_from_slice(&color);
            }
        }
        let file = png(width, height, &pixels);
        assert!(file.len() < pixels.len() / 20, "{} bytes", file.len());
        let image = Image::from_bytes(ImageFormat::Png, file);
        let decoded = image.to_image_data(gpui_kit::SvgRenderer::new(std::sync::Arc::new(()))).unwrap();
        // GPUI keeps BGRA.
        let mut bgra = pixels.clone();
        for pixel in bgra.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        assert_eq!(decoded.as_bytes(0).unwrap(), bgra.as_slice());
    }

    #[test]
    fn a_noisy_picture_reads_again() {
        let (width, height) = (257u32, 129u32);
        let mut seed = 7u32;
        let pixels: Vec<u8> = (0..width * height * 4)
            .map(|index| {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
                // Some noise, some repeats far apart, and opaque.
                if index % 4 == 3 {
                    255
                } else if index % 3000 < 1500 {
                    (seed >> 24) as u8
                } else {
                    (index % 7) as u8
                }
            })
            .collect();
        let image = Image::from_bytes(ImageFormat::Png, png(width, height, &pixels));
        let decoded = image.to_image_data(gpui_kit::SvgRenderer::new(std::sync::Arc::new(()))).unwrap();
        let mut bgra = pixels.clone();
        for pixel in bgra.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        assert_eq!(decoded.as_bytes(0).unwrap(), bgra.as_slice());
    }

    #[test]
    fn a_png_can_be_read_again() {
        let pixels = [255, 0, 0, 255, 0, 255, 0, 128];
        let file = png(2, 1, &pixels);
        let image = Image::from_bytes(ImageFormat::Png, file);
        let decoded = image.to_image_data(gpui_kit::SvgRenderer::new(std::sync::Arc::new(()))).unwrap();
        assert_eq!(decoded.size(0).width.0, 2);
    }
}
