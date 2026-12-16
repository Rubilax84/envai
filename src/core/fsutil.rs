use std::fs;
use std::io::{self, ErrorKind, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result, bail};

use super::text::{printable, single_quoted};

pub const PRIVATE_DIR: u32 = 0o700;
pub const PRIVATE_FILE: u32 = 0o600;
/// A file anyone on the machine may read: one agents and other tools load.
pub const READABLE_FILE: u32 = 0o644;
/// A program anyone on the machine may run, as a package manager leaves one.
pub const PROGRAM_FILE: u32 = 0o755;

/// A directory only its owner can enter: it holds sessions and credentials.
/// One made earlier with a wider mode is narrowed; a symlink is left as it
/// is, its folder is somebody's own choice.
pub fn private_dir(path: &Path) -> Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(PRIVATE_DIR)
        .create(path)
        .with_context(|| format!("cannot create {}", path.display()))?;
    let found =
        fs::symlink_metadata(path).with_context(|| format!("cannot read {}", path.display()))?;
    if found.is_dir() && found.mode() & 0o077 != 0 {
        fs::set_permissions(path, fs::Permissions::from_mode(PRIVATE_DIR))
            .with_context(|| format!("cannot make {} private", path.display()))?;
    }
    Ok(())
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

/// A lock file, opened to be locked: only its owner may open it. One made
/// wider by an older envai is narrowed, not only a new one made narrow.
pub fn lock_file(path: &Path) -> io::Result<fs::File> {
    let file = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(PRIVATE_FILE)
        .open(path)?;
    if file.metadata()?.mode() & 0o077 != 0 {
        file.set_permissions(fs::Permissions::from_mode(PRIVATE_FILE))?;
    }
    Ok(file)
}

/// Writes through a temporary file, so a reader never sees half of it.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    write_with_mode(path, bytes, PRIVATE_FILE)
}

/// The same, for a file that is no secret: its mode is 0644, as an editor
/// would leave it.
pub fn write_readable(path: &Path, bytes: &[u8]) -> Result<()> {
    write_with_mode(path, bytes, READABLE_FILE)
}

/// The same for a program anyone may run: its mode is 0755.
pub fn write_program(path: &Path, bytes: &[u8]) -> Result<()> {
    write_with_mode(path, bytes, PROGRAM_FILE)
}

/// A file a person keeps and may edit by hand (an agent's or an editor's
/// settings), changed by `how`, through a link to it, keeping its
/// permissions. One not there yet starts empty. One that cannot be read is
/// not written over, and neither is one that changed while `how` ran (the
/// agent itself writes there), nor a link to a file that is not there:
/// writing would put a file in the link's place. Whether it was written.
pub fn rewrite(path: &Path, how: impl FnOnce(&str) -> Result<String>) -> Result<bool> {
    let file = fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let before = read_or_empty(&file)?;
    let after = how(&before)?;
    if after == before {
        return Ok(false);
    }
    refuse_dangling(path)?;
    let mode = fs::metadata(&file).map_or(PRIVATE_FILE, |found| found.mode() & 0o7777);
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    if read_or_empty(&file)? != before {
        bail!(
            "{} changed while envai was changing it; nothing was written, try again",
            file.display()
        );
    }
    write_with_mode(&file, after.as_bytes(), mode)?;
    Ok(true)
}

/// An error where `path` is a link to a file that is not there.
pub fn refuse_dangling(path: &Path) -> Result<()> {
    if is_dangling(path) {
        bail!(
            "{} links to a file that is not there; envai left it as it is",
            path.display()
        );
    }
    Ok(())
}

/// A link whose file is not there.
pub fn is_dangling(path: &Path) -> bool {
    path.is_symlink() && fs::canonicalize(path).is_err()
}

/// A file not there yet says nothing; one that cannot be read is an error,
/// not an empty file to write over.
pub fn read_or_empty(path: &Path) -> Result<String> {
    match fs::read_to_string(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(String::new()),
        read => read.with_context(|| format!("cannot read {}", path.display())),
    }
}

fn write_with_mode(path: &Path, bytes: &[u8], mode: u32) -> Result<()> {
    let tmp = temp_sibling(path);
    let written = (|| -> std::io::Result<()> {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(PRIVATE_FILE)
            .open(&tmp)?;
        // Set, not asked for: the umask would take bits off.
        file.set_permissions(fs::Permissions::from_mode(mode))?;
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
    single_quoted(&whole)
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
