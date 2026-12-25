//! A file someone else may have put there or put something in the place of
//! (a project, an agent, a profile), read whole: only a regular file, never
//! waiting on a pipe nobody writes to, and never more than the reader has
//! use for.

use std::fs::{File, OpenOptions};
use std::io::{self, ErrorKind, Read};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use rustix::fs::OFlags;

/// More than any settings, list or note a person or an agent keeps, by far:
/// for a reader that knows no closer bound.
const LARGEST: u64 = 64 * 1024 * 1024;

/// Opened to read, never waiting on a pipe. What it is, is still to be
/// asked: of the open file, whose place nothing can take any more.
pub fn open(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .custom_flags(OFlags::NONBLOCK.bits() as i32)
        .open(path)
}

/// The regular file at `path`, also through a link, to be read in parts;
/// `InvalidData` where something else is there.
pub fn regular(path: &Path) -> io::Result<File> {
    let file = open(path)?;
    match file.metadata()?.is_file() {
        true => Ok(file),
        false => Err(invalid("it is not a file".into())),
    }
}

fn invalid(why: String) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, why)
}

/// [`bytes_up_to`] the most a person or an agent keeps in one.
pub fn bytes(path: &Path) -> io::Result<Vec<u8>> {
    bytes_up_to(path, LARGEST)
}

/// The same as text; `InvalidData` where it is none.
pub fn text(path: &Path) -> io::Result<String> {
    text_up_to(path, LARGEST)
}

/// The regular file at `path`, also through a link, read whole. One over
/// `most` bytes, and what is no file, is `InvalidData`; one that is not
/// there stays `NotFound`.
pub fn bytes_up_to(path: &Path, most: u64) -> io::Result<Vec<u8>> {
    let file = regular(path)?;
    // Told by what comes, not by the length it says it has.
    let mut bytes = Vec::new();
    file.take(most.saturating_add(1)).read_to_end(&mut bytes)?;
    match bytes.len() as u64 > most {
        true => Err(invalid(format!("it is too long: more than {most} bytes"))),
        false => Ok(bytes),
    }
}

/// The same as text; `InvalidData` where it is none.
pub fn text_up_to(path: &Path, most: u64) -> io::Result<String> {
    let bytes = bytes_up_to(path, most)?;
    String::from_utf8(bytes).map_err(|_| invalid("it is not text".into()))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::symlink;
    use std::sync::mpsc;
    use std::time::Duration;

    use super::*;

    /// What `text_up_to` says of `path`, asked aside: it must not wait.
    fn said(path: &Path, most: u64) -> Result<String, (ErrorKind, String)> {
        let (told, asked) = mpsc::channel();
        let path = path.to_path_buf();
        std::thread::spawn(move || told.send(text_up_to(&path, most)));
        let said = asked.recv_timeout(Duration::from_secs(10));
        said.expect("it waited")
            .map_err(|error| (error.kind(), error.to_string()))
    }

    #[test]
    fn a_file_is_read_whole_up_to_the_most_also_through_a_link() {
        let dir = tempfile::tempdir().unwrap();
        let (file, link) = (dir.path().join("a"), dir.path().join("b"));
        fs::write(&file, "1234").unwrap();
        symlink(&file, &link).unwrap();
        assert_eq!(said(&file, 4), Ok("1234".into()));
        assert_eq!(said(&link, u64::MAX), Ok("1234".into()));
        let (kind, why) = said(&file, 3).unwrap_err();
        assert_eq!(kind, ErrorKind::InvalidData);
        assert!(why.contains("more than 3 bytes"), "{why}");
    }

    #[test]
    fn a_reader_that_knows_no_bound_has_one() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a");
        fs::write(&file, "1").unwrap();
        assert_eq!(text(&file).unwrap(), "1");
        // Holes, no bytes on the disk.
        let long = fs::OpenOptions::new().write(true).open(&file).unwrap();
        long.set_len(LARGEST + 1).unwrap();
        assert_eq!(bytes(&file).unwrap_err().kind(), ErrorKind::InvalidData);
    }

    #[test]
    fn what_is_no_file_no_text_or_not_there_is_told_apart() {
        let dir = tempfile::tempdir().unwrap();
        let (pipe, binary) = (dir.path().join("pipe"), dir.path().join("binary"));
        let made = std::process::Command::new("mkfifo").arg(&pipe).status();
        assert!(made.unwrap().success());
        fs::write(&binary, [0xff, 0xfe]).unwrap();
        for path in [dir.path(), &pipe, Path::new("/dev/zero")] {
            let (kind, why) = said(path, 9).unwrap_err();
            assert_eq!(kind, ErrorKind::InvalidData, "{path:?}");
            assert!(why.contains("not a file"), "{path:?}: {why}");
        }
        let (kind, why) = said(&binary, 9).unwrap_err();
        assert_eq!(kind, ErrorKind::InvalidData);
        assert!(why.contains("not text"), "{why}");
        let (kind, _) = said(&dir.path().join("gone"), 9).unwrap_err();
        assert_eq!(kind, ErrorKind::NotFound);
    }
}
