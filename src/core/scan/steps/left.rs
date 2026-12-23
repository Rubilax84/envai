//! What the last step leads to: no step is taken to it, so it is told of.

use super::super::places::Place;
use super::super::rules::TOO_DEEP;
use super::super::{HITS, sha256_of_file, whole};
use super::{Bases, HOPS, Steps};

impl Steps {
    /// The files in `places`, and all else that is led to and was not read,
    /// told of: as many of them as of a rule in one file, since what is
    /// past those is told of once they are not there. What the files read
    /// already import is followed to its end first, as nothing more is
    /// read for it.
    pub fn left(&mut self, mut places: Vec<Place>, bases: &Bases) {
        while self.imports.any_late() {
            let leads = self.imported_late(bases);
            places.extend(self.next_places(leads));
        }
        let files = places.into_iter().filter_map(|place| match place {
            Place::File(file) => Some(file),
            Place::Tree(_) => None,
        });
        let why = format!("is more than {HOPS} steps away, and was not read");
        let files = files.filter(|file| self.taken.insert(file.clone()));
        for file in files.take(HITS) {
            let sha256 = sha256_of_file(&file).ok();
            self.report
                .findings
                .push(whole(file, &TOO_DEEP, &why, sha256));
        }
        let mut plugins = self.parts.unwalked.take();
        plugins.dedup_by(|a, b| a.0 == b.0);
        for (plugin, _) in plugins {
            let told = whole(plugin, &TOO_DEEP, &why, None);
            self.report.findings.push(told);
        }
    }
}
