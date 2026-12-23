//! The parts of plugins a walk does not come to by itself. However many
//! there are, and whichever plugins name them, they count together against
//! what is taken from one place, over every step of a scan.

use std::path::{Path, PathBuf};

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Together {
    /// Those not walked yet: the plugin's folder, which is told of, and the
    /// part.
    left: Vec<(PathBuf, PathBuf)>,
    /// Files and folders taken from those walked.
    pub taken: usize,
}

impl Together {
    /// Adds `part` of the plugin at `root`, once.
    pub fn add(&mut self, root: &Path, part: &Path) {
        if !self.left.iter().any(|(_, have)| have == part) {
            self.left.push((root.to_path_buf(), part.to_path_buf()));
        }
    }

    pub fn append(&mut self, other: Self) {
        self.left.extend(other.left);
    }

    pub fn is_empty(&self) -> bool {
        self.left.is_empty()
    }

    /// Those not walked yet, given out once.
    pub fn take(&mut self) -> Vec<(PathBuf, PathBuf)> {
        std::mem::take(&mut self.left)
    }
}
