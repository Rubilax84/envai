//! One `--tune` run at a time: a second one would delete the first one's
//! scratch folders and race it for the model it installs. The lock is the
//! kernel's (`flock`), so a run that dies, however it dies, releases it.

use std::fs::{File, OpenOptions, TryLockError};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use anyhow::{Context, Result, bail};

const LOCK_FILE: &str = "lock";
const OWNER_ONLY: u32 = 0o600;

/// Held for as long as the value lives.
pub struct RunLock {
    _file: File,
}

impl RunLock {
    /// Takes the lock in `dir` (the run's own 0700 folder) without waiting;
    /// refuses when another run holds it.
    pub fn take(dir: &Path) -> Result<Self> {
        match Self::try_take(dir)? {
            Some(lock) => Ok(lock),
            None => bail!(
                "another envai recall --tune is running: wait for it to finish, then try again"
            ),
        }
    }

    /// The lock, or `None` when another run holds it.
    pub fn try_take(dir: &Path) -> Result<Option<Self>> {
        let path = dir.join(LOCK_FILE);
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .mode(OWNER_ONLY)
            .open(&path)
            .with_context(|| format!("opening {}", path.display()))?;
        match file.try_lock() {
            Ok(()) => Ok(Some(Self { _file: file })),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(error)) => {
                Err(error).with_context(|| format!("locking {}", path.display()))
            }
        }
    }
}

/// Retakes a lock a test just released. Sibling tests in the same process
/// spawn children; one forked while the lock was held keeps it until its
/// `exec` closes the (close-on-exec) descriptor, microseconds later. A real
/// run is not affected: its children are exec'd while it holds the lock.
#[cfg(test)]
pub(super) fn retake<T>(take: impl Fn() -> Result<T>) -> T {
    const ATTEMPTS: u32 = 200;
    const PAUSE: std::time::Duration = std::time::Duration::from_millis(10);
    for _ in 1..ATTEMPTS {
        if let Ok(taken) = take() {
            return taken;
        }
        std::thread::sleep(PAUSE);
    }
    take().unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_free_lock_is_taken_and_a_held_one_refuses_until_released() {
        let dir = tempfile::tempdir().unwrap();
        let first = RunLock::take(dir.path()).unwrap();
        let refused = RunLock::take(dir.path()).err().unwrap().to_string();
        assert!(
            refused.contains("another envai recall --tune is running"),
            "{refused}"
        );
        drop(first);
        retake(|| RunLock::take(dir.path()));
    }

    #[test]
    fn a_folder_that_is_not_there_is_an_error_not_a_free_lock() {
        let dir = tempfile::tempdir().unwrap();
        let err = RunLock::take(&dir.path().join("missing")).err().unwrap();
        assert!(err.to_string().starts_with("opening "), "{err}");
    }

    #[test]
    fn the_lock_file_is_the_owners_only() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let _lock = RunLock::take(dir.path()).unwrap();
        let mode = std::fs::metadata(dir.path().join(LOCK_FILE))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, OWNER_ONLY);
    }
}
