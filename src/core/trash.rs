//! Where what envai takes away goes, so that it can be found again: the Trash
//! of macOS, or the one freedesktop.org describes, which the file managers
//! of Linux share and can put things back from.

use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::SystemTime;

use anyhow::{Context, Result};

use super::fsutil::private_dir;
use super::utc;

/// What tells the local time, the zone of the person included.
pub const DATE: &str = "date";
const FILES: &str = "files";
const INFO: &str = "info";
const INFO_ENDING: &str = ".trashinfo";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trash {
    /// `~/.Trash`: a thing moved there is all it takes.
    Mac(PathBuf),
    /// `$XDG_DATA_HOME/Trash`: the thing in `files`, and beside it in `info`
    /// where it came from and when, which is how it is put back.
    Freedesktop(PathBuf),
}

impl Trash {
    /// Moves `from` in as `name`, or `name 2` and on where that is taken;
    /// the place it got.
    pub fn put(&self, from: &Path, name: &str) -> Result<PathBuf> {
        match self {
            Trash::Mac(dir) => into_mac(dir, from, name),
            Trash::Freedesktop(dir) => put_dated(dir, from, name, &local_now(Path::new(DATE))),
        }
    }
}

fn into_mac(trash: &Path, from: &Path, name: &str) -> Result<PathBuf> {
    fs::create_dir_all(trash).with_context(|| format!("cannot open {}", trash.display()))?;
    let target = names(name)
        .map(|name| trash.join(name))
        .find(|path| !path.exists())
        .expect("an unused name exists");
    moved(from, &target)?;
    Ok(target)
}

/// Into a freedesktop.org Trash at `trash`, said to be deleted at `when`
/// (`YYYY-MM-DDThh:mm:ss`). The note is written first and claims the name,
/// as the specification asks, so two at once never take the same one; a
/// thing that could not be moved leaves no note behind.
pub fn put_dated(trash: &Path, from: &Path, name: &str, when: &str) -> Result<PathBuf> {
    let (files, info) = (trash.join(FILES), trash.join(INFO));
    private_dir(&files)?;
    private_dir(&info)?;
    let whole = std::path::absolute(from)?;
    let note = format!(
        "[Trash Info]\nPath={}\nDeletionDate={when}\n",
        escaped(&whole)
    );
    for name in names(name) {
        let target = files.join(&name);
        if target.symlink_metadata().is_ok() {
            continue;
        }
        let noted = info.join(format!("{name}{INFO_ENDING}"));
        let claimed = fs::File::options()
            .write(true)
            .create_new(true)
            .open(&noted);
        let mut file = match claimed {
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            claimed => claimed.with_context(|| format!("cannot write {}", noted.display()))?,
        };
        let placed = file
            .write_all(note.as_bytes())
            .map_err(anyhow::Error::from)
            .and_then(|()| moved(from, &target));
        if placed.is_err() {
            let _ = fs::remove_file(&noted);
        }
        return placed.map(|()| target);
    }
    unreachable!("the names never run out")
}

fn moved(from: &Path, to: &Path) -> Result<()> {
    fs::rename(from, to).with_context(|| format!("cannot move {} to the Trash", from.display()))
}

/// `name`, `name 2`, `name 3` and on.
fn names(name: &str) -> impl Iterator<Item = String> + '_ {
    (1..).map(move |n| match n {
        1 => name.to_owned(),
        _ => format!("{name} {n}"),
    })
}

/// A path as a URL writes it: anything but letters, digits, `-_.~` and `/`
/// is a `%` and two hex digits, byte by byte.
pub fn escaped(path: &Path) -> String {
    let bytes = path.as_os_str().as_encoded_bytes().iter();
    bytes
        .map(|&byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                char::from(byte).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

/// Now as the person's clock shows it, which the specification asks for.
/// Only `date` knows the zone without a database of zones; where it cannot
/// say, the universal time stands in, a few hours off at most.
pub fn local_now(date: &Path) -> String {
    let said = Command::new(date)
        .arg("+%Y-%m-%dT%H:%M:%S")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    let said = said.ok().filter(|said| said.status.success());
    let said = said.and_then(|said| String::from_utf8(said.stdout).ok());
    said.map(|said| said.trim().to_owned())
        .filter(|said| is_moment(said))
        .unwrap_or_else(|| utc::written(SystemTime::now()))
}

/// `YYYY-MM-DDThh:mm:ss`, digits where digits go.
fn is_moment(text: &str) -> bool {
    const SHAPE: &str = "dddd-dd-ddTdd:dd:dd";
    text.len() == SHAPE.len()
        && text
            .chars()
            .zip(SHAPE.chars())
            .all(|(c, shape)| match shape {
                'd' => c.is_ascii_digit(),
                _ => c == shape,
            })
}
