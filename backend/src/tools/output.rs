//! Reads what a command printed, from the file its output goes to.

use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

use anyhow::Result;

use super::bash::bash_path;

/// The most that one piece of live output holds.
const LONGEST_PIECE: u64 = 8 * 1024;
/// The most live output of one command. Its whole output still comes when it ends.
const MOST_LIVE: usize = 1024 * 1024;
/// The most of a full output that is loaded.
const LONGEST_FULL_OUTPUT: usize = 4 * 1024 * 1024;

/// Follows the output of a running command.
///
/// Both a command that prints fast and one that prints for hours stay cheap: if more than 8 KB came since
/// the last piece, only the newest 8 KB are read, and after 1 MB nothing more is. A line in the text says
/// what was left out.
pub struct LiveOutput {
    file: File,
    offset: u64,
    sent: usize,
}

impl LiveOutput {
    pub fn open(path: &Path) -> Result<Self> {
        Ok(Self { file: File::open(path)?, offset: 0, sent: 0 })
    }

    /// What was printed since the last call. `None` if there is nothing new.
    pub fn read_new(&mut self) -> Option<String> {
        if self.sent >= MOST_LIVE {
            return None;
        }
        let new = self.file.metadata().ok()?.len().saturating_sub(self.offset);
        let skipped = new.saturating_sub(LONGEST_PIECE);
        self.offset += skipped;
        self.file.seek(SeekFrom::Start(self.offset)).ok()?;
        let mut bytes = Vec::new();
        (&self.file).take(LONGEST_PIECE).read_to_end(&mut bytes).ok()?;

        // The rest of a character that is only half written comes with the next piece.
        bytes.truncate(bytes.len() - half_character(&bytes));
        if bytes.is_empty() {
            return None;
        }
        self.offset += bytes.len() as u64;

        let mut text = String::new();
        if skipped > 0 {
            // The skipped part may end inside a character.
            let rest = bytes.iter().take(3).take_while(|byte| is_continuation(**byte)).count();
            bytes.drain(..rest);
            text = format!("\n[{skipped} bytes are not shown while the command runs]\n");
        }
        text.push_str(&String::from_utf8_lossy(&bytes));
        self.sent += text.len();
        if self.sent >= MOST_LIVE {
            text.push_str("\n[the rest is shown when the command ends]\n");
        }
        Some(text)
    }
}

/// How many bytes at the end belong to a UTF-8 character that is not complete.
fn half_character(bytes: &[u8]) -> usize {
    for (count, byte) in bytes.iter().rev().take(3).enumerate() {
        let length = match byte {
            0b1100_0000..=0b1101_1111 => 2,
            0b1110_0000..=0b1110_1111 => 3,
            0b1111_0000..=0b1111_0111 => 4,
            byte if is_continuation(*byte) => continue,
            _ => return 0,
        };
        return if count + 1 < length { count + 1 } else { 0 };
    }
    0
}

fn is_continuation(byte: u8) -> bool {
    byte & 0b1100_0000 == 0b1000_0000
}

/// Reads a file, keeping only its start and end if it is longer than `limit` bytes. The middle is
/// never loaded, so a command that prints gigabytes is safe.
pub fn read_trimmed(path: &Path, limit: usize) -> Result<String> {
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    let limit = limit as u64;

    if size <= limit {
        return read_text(&mut file, size);
    }
    let half = limit / 2;
    let start = read_text(&mut file, half)?;
    file.seek(SeekFrom::Start(size - half))?;
    let end = read_text(&mut file, half)?;
    let removed = size - 2 * half;
    let path = bash_path(path);
    Ok(format!("{start}\n...[{removed} bytes cut; full output: {path}]...\n{end}"))
}

/// The last `bytes` bytes of a file, from the start of a line if there is one in them.
pub fn read_end(path: &Path, bytes: u64) -> Result<String> {
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    if size <= bytes {
        return read_text(&mut file, size);
    }
    file.seek(SeekFrom::Start(size - bytes))?;
    let text = read_text(&mut file, bytes)?;
    Ok(text.split_once('\n').map_or(text.clone(), |(_, rest)| rest.to_owned()))
}

/// The full text of an output that [`read_trimmed`] cut. `None` if it was not cut, or the file is gone.
///
/// Only the file's name is taken from the text, and the file must be in `folder`: a command can print
/// anything, also a line that looks like ours.
pub fn read_full(output: &str, folder: &Path) -> Result<Option<String>> {
    let Ok(folder) = folder.canonicalize() else { return Ok(None) };
    for (start, _) in output.match_indices("\n...[") {
        let Some((removed, name)) = parse_cut(&output[start..]) else { continue };
        let Ok(path) = folder.join(name).canonicalize() else { continue };
        if !path.starts_with(&folder) || !path.is_file() {
            continue;
        }
        // The right file starts with the same text.
        let mut file = File::open(&path)?;
        let half = file.metadata()?.len().saturating_sub(removed) / 2;
        if half <= output.len() as u64 && read_text(&mut file, half)? == output[..start] {
            return Ok(Some(read_trimmed(&path, LONGEST_FULL_OUTPUT)?.trim_end().to_owned()));
        }
    }
    Ok(None)
}

/// The number of bytes and the file name in the line that [`read_trimmed`] puts in the middle.
fn parse_cut(text: &str) -> Option<(u64, &str)> {
    let (removed, rest) = text.strip_prefix("\n...[")?.split_once(" bytes cut; full output: ")?;
    let (path, _) = rest.split_once("]...")?;
    Some((removed.parse().ok()?, path.rsplit('/').next()?))
}

/// Reads up to `bytes` bytes. Anything that is not valid UTF-8 becomes `�`.
fn read_text(file: &mut File, bytes: u64) -> Result<String> {
    let mut buffer = Vec::new();
    file.take(bytes).read_to_end(&mut buffer)?;
    Ok(String::from_utf8_lossy(&buffer).into_owned())
}

#[cfg(test)]
mod tests {
    use std::{fs, io::Write};

    use super::*;

    #[test]
    fn live_output_never_splits_a_character() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("output.txt");
        let mut file = File::create(&path).unwrap();
        let mut live = LiveOutput::open(&path).unwrap();
        let mut seen = String::new();
        for byte in "añ€🙂z".bytes() {
            file.write_all(&[byte]).unwrap();
            seen.extend(live.read_new());
        }
        assert_eq!(seen, "añ€🙂z");
        assert_eq!(live.read_new(), None);
    }

    #[test]
    fn live_output_skips_what_comes_too_fast() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("output.txt");
        fs::write(&path, "€".repeat(100_000)).unwrap();
        let mut live = LiveOutput::open(&path).unwrap();
        let text = live.read_new().unwrap();
        assert!(text.starts_with("\n[291808 bytes are not shown while the command runs]\n€"), "{:.80}", text);
        assert!(text.len() < 9_000 && !text.contains('\u{fffd}'));
        assert_eq!(live.read_new(), None);
    }

    #[test]
    fn live_output_ends_after_a_megabyte() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("output.txt");
        let mut file = File::create(&path).unwrap();
        let mut live = LiveOutput::open(&path).unwrap();
        let mut total = 0;
        for _ in 0..300 {
            file.write_all(&[b'x'; 8_000]).unwrap();
            total += live.read_new().map_or(0, |text| text.len());
        }
        assert!((MOST_LIVE..MOST_LIVE + 10_000).contains(&total), "{total}");
    }

    #[test]
    fn the_full_output_is_found_again() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("0001-1.txt");
        let full = "é".repeat(500) + "end";
        fs::write(&path, format!("{full}\n")).unwrap();
        let short = format!("{}\n[exit 0, 0.1s]", read_trimmed(&path, 101).unwrap());
        assert_eq!(read_full(&short, folder.path()).unwrap(), Some(full));
        assert_eq!(read_full("not cut\n[exit 0, 0.1s]", folder.path()).unwrap(), None);

        fs::remove_file(&path).unwrap();
        assert_eq!(read_full(&short, folder.path()).unwrap(), None);
    }

    #[test]
    fn a_file_outside_the_folder_is_never_read() {
        let home = tempfile::tempdir().unwrap();
        let folder = home.path().join("outputs");
        fs::create_dir(&folder).unwrap();
        fs::write(home.path().join("secret"), "secret").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(home.path().join("secret"), folder.join("link")).unwrap();
        for name in ["../secret", "..", "", "secret", "link"] {
            let output = format!("\n...[6 bytes cut; full output: {}/{name}]...\n", bash_path(&folder));
            assert_eq!(read_full(&output, &folder).unwrap(), None, "read {name:?}");
        }
    }

    #[test]
    fn a_very_long_output_says_where_it_was_cut() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("0001-1.txt");
        fs::write(&path, vec![b'x'; LONGEST_FULL_OUTPUT + 1000]).unwrap();
        let short = read_trimmed(&path, 100).unwrap();
        let full = read_full(&short, folder.path()).unwrap().unwrap();
        assert!(full.contains("\n...[1000 bytes cut; full output: "));
    }
}
