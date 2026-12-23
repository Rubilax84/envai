//! What the last step leads to: no step is taken to it, so it is told of.

use std::path::PathBuf;

use super::super::places::Place;
use super::super::rules::TOO_DEEP;
use super::super::{HITS, sha256_of_file, whole};
use super::{Bases, Changed, HOPS, Hashes, Steps};

/// Why a file is told of that was read, and not by all that is known of it.
const BEHIND: &str =
    "is found by another name, or given to a shell, too many steps away, and was not read so";

impl Steps {
    /// The files in `places`, and all else that is led to and was not read,
    /// told of: as many of them as of a rule in one file, since what is
    /// past those is told of once they are not there. What the files read
    /// already import is followed to its end first, as nothing more is
    /// read for it.
    pub fn left(&mut self, mut places: Vec<Place>, bases: &Bases, hashes: &Hashes) {
        // A file read again may have others read so too: as far as steps go.
        let mut again = HOPS;
        while self.known.imports.any_late() || again > 0 && self.is_behind() {
            let mut leads = self.imported_late(bases);
            if again > 0 {
                again -= 1;
                leads.extend(self.read_again(bases, hashes));
            }
            places.extend(self.next_places(leads));
        }
        let Changed { files, lost } = self.kept.changed(&mut self.known);
        let behind = files.into_iter().map(|file| file.path).chain(lost);
        self.tell_too_deep(behind.collect(), BEHIND);
        let files = places.into_iter().filter_map(|place| match place {
            Place::File(file) => Some(file),
            Place::Tree(_) => None,
        });
        let why = format!("is more than {HOPS} steps away, and was not read");
        let files = files.filter(|file| self.taken.insert(file.clone()));
        let files = files.take(HITS).collect();
        self.tell_too_deep(files, &why);
        let mut plugins = self.known.parts.unwalked.take();
        plugins.dedup_by(|a, b| a.0 == b.0);
        for (plugin, _) in plugins {
            let told = whole(plugin, &TOO_DEEP, &why, None);
            self.report.findings.push(told);
        }
    }

    fn tell_too_deep(&mut self, files: Vec<PathBuf>, why: &str) {
        for file in files.into_iter().take(HITS) {
            let sha256 = sha256_of_file(&file).ok();
            let told = whole(file, &TOO_DEEP, why, sha256);
            self.report.findings.push(told);
        }
    }
}
