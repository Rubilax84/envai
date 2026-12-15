//! One session's folder of what is kept after its compaction: the pool of
//! its earlier entries and what was put back since (`pool`, `seen`). It
//! lies in envai's recall cache, owner-only, and is emptied when the
//! session compacts again; a folder no prompt touched for [`MAX_AGE`] is
//! deleted the next time any session compacts. A link where a folder or a
//! file should be is removed, never followed.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::core::fsutil;
use crate::core::recall::handoff::{older_than, sanitize};

pub(crate) const DIR_NAME: &str = "after-compaction";
/// A session no prompt reached for a week is over; its earlier entries are
/// still in its transcript for an asked recall.
const MAX_AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);

pub(super) struct SessionDir {
    root: PathBuf,
    dir: PathBuf,
}

impl SessionDir {
    /// `None` when `cache_dir` is relative or `session` is empty.
    pub(super) fn at(cache_dir: &Path, session: &str) -> Option<Self> {
        if !cache_dir.is_absolute() {
            return None;
        }
        let clean = sanitize(session);
        if clean.is_empty() {
            return None;
        }
        let root = cache_dir.join(DIR_NAME);
        Some(Self {
            dir: root.join(clean),
            root,
        })
    }

    pub(super) fn path(&self) -> &Path {
        &self.dir
    }

    pub(super) fn file(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    /// Writes the file `name` here, owner-only, replacing it whole; nothing
    /// when the folder is a link or missing.
    pub(super) fn write(&self, name: &str, bytes: &[u8]) -> bool {
        let real = fs::symlink_metadata(&self.dir).is_ok_and(|found| found.is_dir());
        real && fsutil::write_atomic(&self.file(name), bytes).is_ok()
    }

    /// The text of the file `name` here; none when the folder or the file
    /// is a link, or missing.
    pub(super) fn read(&self, name: &str) -> Option<String> {
        let real = |path: &Path, dir: bool| {
            fs::symlink_metadata(path).is_ok_and(|found| match dir {
                true => found.is_dir(),
                false => found.is_file(),
            })
        };
        let file = self.file(name);
        (real(&self.dir, true) && real(&file, false)).then(|| fs::read_to_string(file).ok())?
    }

    /// An empty private folder for a new compaction; other sessions' folders
    /// left longer than [`MAX_AGE`] go. `false` when it cannot be made.
    pub(super) fn renew(&self) -> bool {
        forget_expired(&self.root, SystemTime::now());
        remove(&self.dir);
        fsutil::private_dir(&self.root).is_ok() && fsutil::private_dir(&self.dir).is_ok()
    }
}

fn forget_expired(root: &Path, now: SystemTime) {
    if !fs::symlink_metadata(root).is_ok_and(|found| found.is_dir()) {
        return;
    }
    for entry in fs::read_dir(root).into_iter().flatten().flatten() {
        if older_than(&entry.path(), now, MAX_AGE) {
            remove(&entry.path());
        }
    }
}

fn remove(path: &Path) {
    match fs::symlink_metadata(path) {
        Ok(found) if found.is_dir() => {
            let _ = fs::remove_dir_all(path);
        }
        Ok(_) => {
            let _ = fs::remove_file(path);
        }
        Err(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn aged(path: &Path, days: u64) {
        let ago = SystemTime::now() - Duration::from_secs(days * 24 * 60 * 60);
        fs::File::open(path).unwrap().set_modified(ago).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn renew_empties_its_own_folder_and_forgets_old_ones_only() {
        use std::os::unix::fs::PermissionsExt;
        let cache = tempfile::tempdir().unwrap();
        let mine = SessionDir::at(cache.path(), "mine").unwrap();
        let old = SessionDir::at(cache.path(), "old").unwrap();
        let recent = SessionDir::at(cache.path(), "recent").unwrap();
        for dir in [&mine, &old, &recent] {
            assert!(dir.renew());
            fs::write(dir.file("x"), "x").unwrap();
        }
        aged(old.path(), 8);
        aged(recent.path(), 6);
        assert!(mine.renew());
        assert!(!mine.file("x").exists());
        assert!(!old.path().exists());
        assert!(recent.file("x").exists());
        let mode = fs::metadata(mine.path()).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_neither_read_nor_followed() {
        let cache = tempfile::tempdir().unwrap();
        let elsewhere = cache.path().join("elsewhere");
        fs::create_dir(&elsewhere).unwrap();
        fs::write(elsewhere.join("theirs"), "theirs").unwrap();
        let dir = SessionDir::at(cache.path(), "s").unwrap();
        fs::create_dir_all(cache.path().join(DIR_NAME)).unwrap();
        std::os::unix::fs::symlink(&elsewhere, dir.path()).unwrap();
        assert_eq!(dir.read("theirs"), None);
        assert!(dir.renew());
        assert!(elsewhere.join("theirs").exists());
        assert!(!fs::symlink_metadata(dir.path()).unwrap().is_symlink());
    }

    #[test]
    fn relative_cache_or_empty_session_is_none() {
        assert!(SessionDir::at(Path::new("rel"), "s").is_none());
        assert!(SessionDir::at(Path::new("/abs"), "").is_none());
        let dir = SessionDir::at(Path::new("/abs"), "../x").unwrap();
        assert!(dir.path().starts_with("/abs/after-compaction"));
    }
}
