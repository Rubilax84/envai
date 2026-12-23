//! What the quarantine held before a move: whether what is moved now is the
//! same as something moved from the same place already. Told by the notes
//! alone, so nothing is read or hashed for it.

use std::collections::BTreeMap;
use std::path::Path;

use super::{Manifest, list};

/// The notes there were before a run moved anything, read once for it.
#[derive(Debug, Default)]
pub struct Earlier(Vec<Manifest>);

impl Earlier {
    pub fn read(config_dir: &Path) -> Self {
        let notes = list(config_dir).into_iter();
        Self(notes.map(|(_, manifest)| manifest).collect())
    }

    /// How many times what is at `original` was moved before with the same
    /// `files`. A note tells of those before it too, so one deleted since
    /// still counts. None of a unit with no file of its own (a link): there
    /// is nothing to know it by.
    pub(super) fn times(&self, original: &Path, files: &BTreeMap<String, String>) -> usize {
        let same = |it: &&Manifest| it.original == original && it.files == *files;
        let same = self.0.iter().filter(same).filter(|_| !files.is_empty());
        let told = same.clone().map(|it| it.repeats + 1).max();
        told.unwrap_or_default().max(same.count())
    }
}
