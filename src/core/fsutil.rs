use std::fs;
use std::io::{self, ErrorKind};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result, bail};

use super::plain_file;
use super::staged::Staged;
use super::text::{printable, single_quoted};

pub const PRIVATE_DIR: u32 = 0o700;
pub const PRIVATE_FILE: u32 = 0o600;
/// A file anyone on the machine may read: one agents and other tools load.
pub const READABLE_FILE: u32 = 0o644;
/// A program anyone on the machine may run, as a package manager leaves one.
pub const PROGRAM_FILE: u32 = 0o755;
/// A program only its owner may read and run.
pub const OWN_PROGRAM_FILE: u32 = 0o700;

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

/// A file lock held for as long as the value lives, however the run ends.
pub struct Locked(fs::File);

impl Locked {
    /// Waits for as long as somebody else holds it.
    pub fn wait_for(file: fs::File) -> io::Result<Self> {
        file.lock()?;
        Ok(Self(file))
    }

    /// None while somebody else holds it.
    pub fn if_free(file: &fs::File) -> io::Result<Option<Self>> {
        match file.try_lock() {
            Ok(()) => Ok(Some(Self(file.try_clone()?))),
            Err(fs::TryLockError::WouldBlock) => Ok(None),
            Err(fs::TryLockError::Error(error)) => Err(error),
        }
    }
}

/// Given up by word: a program just being started holds the same open file
/// for a moment, and closing this one alone would leave it locked.
impl Drop for Locked {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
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

/// The same for a program only its owner may read and run: its mode is 0700.
pub fn write_own_program(path: &Path, bytes: &[u8]) -> Result<()> {
    write_with_mode(path, bytes, OWN_PROGRAM_FILE)
}

/// A file a person keeps and may edit by hand (an agent's or an editor's
/// settings), changed by `how`, through a link to it, keeping its
/// permissions. One not there yet starts empty. One that cannot be read is
/// not written over, and neither is one that changed while `how` ran (the
/// agent itself writes there), nor a link to a file that is not there:
/// writing would put a file in the link's place. Whether it was written.
pub fn rewrite(path: &Path, how: impl FnOnce(&str) -> Result<String>) -> Result<bool> {
    rewrite_noting(path, how, || {})
}

/// `rewrite`, with `staged` run once the new text is on the disk beside the
/// file and the check that it did not change is still to come.
fn rewrite_noting(
    path: &Path,
    how: impl FnOnce(&str) -> Result<String>,
    staged: impl FnOnce(),
) -> Result<bool> {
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
    // Looked at last, once the new text is on the disk beside it: an agent
    // that saves in the milliseconds the write takes is not written over.
    let unchanged = || {
        if read_or_empty(&file)? != before {
            bail!(
                "{} changed while envai was changing it; nothing was written, try again",
                file.display()
            );
        }
        Ok(())
    };
    write_checked(&file, after.as_bytes(), mode, staged, unchanged)?;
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
    match plain_file::text(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(String::new()),
        read => read.with_context(|| format!("cannot read {}", path.display())),
    }
}

/// The same with the mode the caller knows the file had or is to have.
pub fn write_with_mode(path: &Path, bytes: &[u8], mode: u32) -> Result<()> {
    write_checked(path, bytes, mode, || {}, || Ok(()))
}

/// `write_with_mode`, with `ready` asked right before the new file takes the
/// old one's place; an error from it leaves the old file as it is. `staged`
/// runs once the new file is written, for a test to act in that moment.
fn write_checked(
    path: &Path,
    bytes: &[u8],
    mode: u32,
    staged: impl FnOnce(),
    ready: impl FnOnce() -> Result<()>,
) -> Result<()> {
    let cannot = || format!("cannot write {}", path.display());
    let new = Staged::file(path, bytes, mode).with_context(cannot)?;
    staged();
    ready()?;
    new.replace(path).with_context(cannot)
}

/// The longest name a disk takes, in bytes.
const MOST_NAME: usize = 255;

/// A name beside `path` that nothing else is using: no other process, and no
/// other thread of this one within the same tick of the clock. Of a name too
/// long for what is added to it, the end is kept.
pub fn temp_sibling(path: &Path) -> PathBuf {
    static MADE: AtomicU64 = AtomicU64::new(0);
    let made = MADE.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let ending = format!(".{}-{nanos}-{made}.tmp", std::process::id());
    let name = end_of(&name, MOST_NAME - 1 - ending.len());
    path.with_file_name(format!(".{name}{ending}"))
}

/// The end of `text`, at most `most` bytes of it and only whole characters.
fn end_of(text: &str, most: usize) -> &str {
    let cut = text.len().saturating_sub(most);
    let whole = (cut..=text.len()).find(|&at| text.is_char_boundary(at));
    &text[whole.unwrap_or(text.len())..]
}

/// By its real name. What is not there yet lies in a folder that is.
pub fn real(path: &Path) -> PathBuf {
    match (path.canonicalize(), path.parent(), path.file_name()) {
        (Ok(real), ..) => real,
        (Err(_), Some(dir), Some(name)) => real(dir).join(name),
        _ => path.into(),
    }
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

/// A path as a URL writes it: anything but letters, digits, `-_.~` and `/`
/// is a `%` and two hex digits, byte by byte.
pub fn url_path(path: &Path) -> String {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_not_there_is_named_after_the_real_folder_it_would_be_in() {
        let dir = tempfile::tempdir().unwrap();
        let there = dir.path().canonicalize().unwrap().join("there");
        fs::create_dir(&there).unwrap();
        let alias = dir.path().join("alias");
        std::os::unix::fs::symlink(&there, &alias).unwrap();
        assert_eq!(real(&alias), there);
        assert_eq!(real(&alias.join("a/b")), there.join("a/b"));
    }

    #[test]
    fn a_lock_given_up_is_free_though_a_program_being_started_has_its_file() {
        let dir = tempfile::tempdir().unwrap();
        let open = || lock_file(&dir.path().join("lock")).unwrap();
        for waited in [false, true] {
            let file = open();
            let held_by_a_child = file.try_clone().unwrap();
            let locked = match waited {
                true => Locked::wait_for(file).unwrap(),
                false => Locked::if_free(&file).unwrap().unwrap(),
            };
            assert!(Locked::if_free(&open()).unwrap().is_none(), "held");
            drop(locked);
            assert!(Locked::if_free(&open()).unwrap().is_some(), "given up");
            drop(held_by_a_child);
        }
    }

    /// An agent that saves in the milliseconds between envai's write of the
    /// new text and its replacing the file is not written over.
    #[test]
    fn a_name_beside_is_new_each_time_and_never_too_long() {
        let dir = tempfile::tempdir().unwrap();
        let names = [
            "a.json".to_owned(),
            "b".repeat(255),
            format!("{}.erc", "\u{436}".repeat(125)),
            format!("x{}.erc", "\u{436}".repeat(125)),
        ];
        for name in names {
            let beside = |_| temp_sibling(&dir.path().join(&name));
            let made: std::collections::BTreeSet<_> = (0..200).map(beside).collect();
            assert_eq!(made.len(), 200);
            for path in made.iter().take(3) {
                let own = path.file_name().unwrap().to_str().unwrap();
                assert!(own.len() <= MOST_NAME, "{}", own.len());
                assert!(own.starts_with('.') && own.ends_with(".tmp"));
                let end = &name[name.len() - 4..];
                assert!(own.contains(&format!("{end}.")), "{own}");
                fs::write(path, "x").unwrap();
            }
            write_atomic(&dir.path().join(&name), b"whole").unwrap();
        }
        assert!(
            temp_sibling(Path::new("/d/a.json"))
                .to_str()
                .unwrap()
                .starts_with("/d/.a.json.")
        );
    }

    #[test]
    fn the_end_of_a_text_is_whole_characters() {
        let text = "a\u{436}\u{436}b";
        let cut: Vec<&str> = (0..=7).map(|most| end_of(text, most)).collect();
        let want = [
            "",
            "b",
            "b",
            "\u{436}b",
            "\u{436}b",
            "\u{436}\u{436}b",
            text,
            text,
        ];
        assert_eq!(cut, want);
    }

    #[test]
    fn a_save_while_the_new_text_is_being_written_is_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        fs::write(&file, "{}").unwrap();
        let saved = || fs::write(&file, "{\"agent\": 1}").unwrap();
        let error = rewrite_noting(&file, |_| Ok("{\"envai\": 1}".into()), saved).unwrap_err();
        assert!(error.to_string().contains("changed while"), "{error}");
        assert_eq!(fs::read_to_string(&file).unwrap(), "{\"agent\": 1}");
        let left: Vec<_> = fs::read_dir(dir.path()).unwrap().collect();
        assert_eq!(left.len(), 1, "no temporary file left");
    }

    #[test]
    fn a_file_left_alone_meanwhile_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        fs::write(&file, "{}").unwrap();
        assert!(rewrite_noting(&file, |_| Ok("{\"envai\": 1}".into()), || {}).unwrap());
        assert_eq!(fs::read_to_string(&file).unwrap(), "{\"envai\": 1}");
    }
}
