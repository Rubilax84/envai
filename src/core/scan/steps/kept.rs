//! What was read of each file, kept so that no file is read twice: a link
//! to it, or a manifest that names it, may be met only after it was read.
//! No more is kept than `MOST` in all; a file past that is told of, where
//! it would have to be read in another way.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::super::known::{Known, Reads};
use super::super::read::Raw;
use super::super::walk::Taken;

/// The most bytes kept of all files together.
const MOST: usize = 64 * 1024 * 1024;

#[derive(Default)]
pub struct Kept {
    files: HashMap<PathBuf, File>,
    bytes: usize,
    /// How much was known when the files were last looked over.
    count: usize,
    /// A file read as found by itself was since found in a folder.
    in_folder: HashSet<PathBuf>,
}

/// A file as it was read last.
struct File {
    taken: Taken,
    reads: Reads,
    /// None where there was no room for it.
    raw: Option<Raw>,
}

/// The files that would be read in another way now.
#[derive(Default)]
pub struct Changed {
    pub files: Vec<Taken>,
    /// Those of which nothing was kept.
    pub lost: Vec<PathBuf>,
}

impl Kept {
    pub fn keep(&mut self, taken: Taken, reads: Reads, raw: Raw) {
        if let Some(file) = self.files.get_mut(&taken.path) {
            (file.taken, file.reads) = (taken, reads);
            return;
        }
        let bytes = self.bytes + raw.len();
        let raw = (bytes <= MOST).then_some(raw);
        if raw.is_some() {
            self.bytes = bytes;
        }
        let path = taken.path.clone();
        self.files.insert(path, File { taken, reads, raw });
    }

    /// What was read of the file at the real path `path`.
    pub fn raw(&self, path: &Path) -> Option<Raw> {
        self.files.get(path)?.raw.clone()
    }

    /// Every file read, and what was read of it where there was room.
    pub fn files(&self) -> impl Iterator<Item = (&Taken, Option<&Raw>)> {
        let files = self.files.values();
        files.map(|file| (&file.taken, file.raw.as_ref()))
    }

    pub fn taken(&self, path: &Path) -> Option<&Taken> {
        Some(&self.files.get(path)?.taken)
    }

    /// Notes that `file`, found once more, is in a folder.
    pub fn found_again(&mut self, file: &Taken) {
        let was = self.files.get(&file.path);
        if file.in_tree && was.is_some_and(|was| !was.taken.in_tree) {
            self.in_folder.insert(file.path.clone());
        }
    }

    /// Whether more is `known` than the files were looked over by.
    pub fn is_behind(&self, known: &Known) -> bool {
        known.names.any_new() || known.count() != self.count || !self.in_folder.is_empty()
    }

    /// The files that would be read in another way by what is `known` now,
    /// in the order of their paths, each given out once for one change.
    pub fn changed(&mut self, known: &mut Known) -> Changed {
        let mut changed = Changed::default();
        if !self.is_behind(known) {
            return changed;
        }
        let new = known.names.take_new();
        self.count = known.count();
        let in_folder = std::mem::take(&mut self.in_folder);
        for file in self.files.values_mut() {
            let mut taken = file.taken.clone();
            taken.in_tree |= in_folder.contains(&taken.path);
            let by_link = |name: &Path| name.ancestors().any(|above| new.contains(above));
            if !new.is_empty() && taken.names().any(by_link) {
                taken.named = known.names.of(&taken.path, taken.named.names.len());
            }
            let reads = known.of(&taken);
            if taken == file.taken && reads == file.reads {
                continue;
            }
            match file.raw {
                Some(_) => changed.files.push(taken.clone()),
                None => changed.lost.push(taken.path.clone()),
            }
            (file.taken, file.reads) = (taken, reads);
        }
        changed.files.sort_by(|a, b| a.path.cmp(&b.path));
        changed.lost.sort();
        changed
    }
}

#[cfg(test)]
mod tests;
