//! A folder only its owner can enter that lives as long as one `--tune` run:
//! made empty, deleted when the run ends, whether it succeeded or failed.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::core::fsutil::private_dir;

pub struct Scratch {
    dir: PathBuf,
}

impl Scratch {
    /// What an earlier run left behind (one killed before it could clean up)
    /// is deleted first: a link is removed, never followed.
    pub fn create(dir: &Path) -> Result<Self> {
        remove(dir)?;
        private_dir(dir)?;
        Ok(Self {
            dir: dir.to_path_buf(),
        })
    }

    pub fn path(&self) -> &Path {
        &self.dir
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = remove(&self.dir);
    }
}

/// Deletes `dir` whole, or the link or file in its place; none is fine.
pub(super) fn remove(dir: &Path) -> Result<()> {
    let found = match fs::symlink_metadata(dir) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        found => found.with_context(|| format!("cannot read {}", dir.display()))?,
    };
    let removed = if found.is_dir() {
        fs::remove_dir_all(dir)
    } else {
        fs::remove_file(dir)
    };
    removed.with_context(|| format!("cannot delete {}", dir.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    #[test]
    fn starts_empty_and_private_and_is_deleted_when_dropped() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("pairs");
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("left-over.jsonl"), "old").unwrap();
        let scratch = Scratch::create(&dir).unwrap();
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        let mode = fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700);
        fs::write(scratch.path().join("train.jsonl"), "x").unwrap();
        drop(scratch);
        assert!(!dir.exists());
    }

    #[test]
    fn a_link_left_in_its_place_is_removed_not_followed() {
        let root = tempfile::tempdir().unwrap();
        let elsewhere = root.path().join("elsewhere");
        fs::create_dir(&elsewhere).unwrap();
        fs::write(elsewhere.join("keep"), "mine").unwrap();
        let dir = root.path().join("pairs");
        symlink(&elsewhere, &dir).unwrap();
        let scratch = Scratch::create(&dir).unwrap();
        assert!(!fs::symlink_metadata(&dir).unwrap().file_type().is_symlink());
        drop(scratch);
        assert!(elsewhere.join("keep").exists());
    }
}
