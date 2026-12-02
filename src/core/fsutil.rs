use std::fs;
use std::io::{self, ErrorKind, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result, bail};

use super::text::printable;

pub const PRIVATE_DIR: u32 = 0o700;
pub const PRIVATE_FILE: u32 = 0o600;

/// A directory only its owner can enter: it holds sessions and credentials.
pub fn private_dir(path: &Path) -> Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(PRIVATE_DIR)
        .create(path)
        .with_context(|| format!("cannot create {}", path.display()))
}

/// The same in a place anyone may write to, where somebody could have made
/// it first and be reading along.
pub fn own_dir(path: &Path, user: u32) -> Result<()> {
    match fs::DirBuilder::new().mode(PRIVATE_DIR).create(path) {
        Err(error) if error.kind() != ErrorKind::AlreadyExists => {
            Err(error).with_context(|| format!("cannot create {}", path.display()))
        }
        _ => {
            let found = fs::symlink_metadata(path)
                .with_context(|| format!("cannot read {}", path.display()))?;
            let private = found.mode() & 0o777 == PRIVATE_DIR;
            if !(found.is_dir() && found.uid() == user && private) {
                bail!(
                    "{} is not a folder of yours alone. Delete it and start again",
                    path.display()
                )
            }
            Ok(())
        }
    }
}

/// Writes through a temporary file, so a reader never sees half of it.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let tmp = temp_sibling(path);
    let written = (|| -> std::io::Result<()> {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(PRIVATE_FILE)
            .open(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(&tmp, path)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    written.with_context(|| format!("cannot write {}", path.display()))
}

/// A name beside `path` that no other process is using.
pub fn temp_sibling(path: &Path) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    path.with_file_name(format!(".{name}.{}-{nanos}.tmp", std::process::id()))
}

/// `~/x` and `~` as a shell would read them; anything else as it is.
pub fn expand_home(raw: &str, home: &Path) -> PathBuf {
    match raw.strip_prefix('~') {
        Some("") => home.to_path_buf(),
        Some(rest) if rest.starts_with('/') => home.join(&rest[1..]),
        _ => PathBuf::from(raw),
    }
}

/// The path as it can be pasted into a shell. A name with a space or a quote
/// in it is quoted whole, and `~` is spelled out: quotes would stop it.
pub fn pasteable(path: &Path, home: &Path) -> String {
    let short = tilde(path, home);
    let plain = |c: char| c.is_alphanumeric() || "/._-~+,".contains(c);
    if short.chars().all(plain) && !short.chars().skip(1).any(|c| c == '~') {
        return short;
    }
    let whole = printable(&path.display().to_string());
    format!("'{}'", whole.replace('\'', "'\\''"))
}

/// The way a person would write the path.
pub fn tilde(path: &Path, home: &Path) -> String {
    match path.strip_prefix(home) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".into(),
        Ok(rest) => format!("~/{}", printable(&rest.display().to_string())),
        Err(_) => printable(&path.display().to_string()),
    }
}

/// How long to wait each time a program written a moment ago is still busy.
const BUSY_WAITS_MS: [u64; 5] = [10, 20, 40, 80, 160];

/// Starts a program that was written a moment ago, waiting while it is still
/// busy. On Linux another thread's fork keeps a copy of the handle the file
/// was written through until that child starts its own program, and until
/// then starting this one fails as busy. Any other answer is given at once.
pub fn when_not_busy<T>(mut start: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    for wait in BUSY_WAITS_MS {
        match start() {
            Err(error) if error.kind() == ErrorKind::ExecutableFileBusy => {
                thread::sleep(Duration::from_millis(wait))
            }
            answer => return answer,
        }
    }
    start()
}
