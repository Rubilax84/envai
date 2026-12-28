//! A folder of envai's own, made empty for a program it asks something and
//! gone after it, also where envai ends first (`caretaker`): only its owner
//! can enter it. It is among the places nobody works in
//! (`sessions::passing_places`).

use std::fs::DirBuilder;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use super::caretaker::{self, Kept};
use super::scan::judge::nonce;

pub struct Scratch {
    path: PathBuf,
    /// Let go of once the folder is gone.
    _kept: Kept,
}

impl Scratch {
    /// `what` says in the folder's name what it was made for.
    pub fn new(what: &str) -> Result<Self> {
        // Its real path: a program started in it may resolve it so.
        let place = std::env::temp_dir();
        let place = place.canonicalize().unwrap_or(place);
        let path = place.join(format!("envai-{what}-{}", nonce()));
        let kept = caretaker::folder(&path);
        DirBuilder::new()
            .mode(0o700)
            .create(&path)
            .with_context(|| format!("cannot make {}", path.display()))?;
        Ok(Self { path, _kept: kept })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    #[test]
    fn it_is_private_empty_and_gone_after() {
        let scratch = Scratch::new("test").unwrap();
        let path = scratch.path().to_path_buf();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
        assert_eq!(std::fs::read_dir(&path).unwrap().count(), 0);
        std::fs::write(path.join("x"), "y").unwrap();
        assert_ne!(Scratch::new("test").unwrap().path(), path);
        drop(scratch);
        assert!(!path.exists());
    }
}
