//! What runs or is read in as text, and was not read as text, across the
//! whole scan: a file may be found in a folder before something is found to
//! run it.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::super::imports::Imports;
use super::super::inspected::{NotText, Unread};
use super::super::rules::{RUNS_UNREAD, STATE_AS_TEXT};
use super::super::{Finding, sha256_of_file, whole};

/// Why a file is told of: that runs, and how a state comes to be read.
const NOT_TEXT: &str = "is run, and is not text envai could read";
const RUN: &str = "is run";
const IMPORTED: &str = "is imported";
const LINKED: &str = "is linked to as a file an agent may read all of";

#[derive(Default)]
pub struct Ran {
    /// The files something runs.
    pub running: HashSet<PathBuf>,
    /// The files no rule read as text.
    pub not_text: HashMap<PathBuf, NotText>,
}

impl Ran {
    /// What was not read as text and runs, or of a state comes to be read in
    /// any way, each once, in the order of its path.
    pub fn unread(self, imported: &Imports) -> Vec<Finding> {
        let Self { running, not_text } = self;
        let mut not_text: Vec<(PathBuf, NotText)> = not_text.into_iter().collect();
        not_text.sort();
        let found = not_text.into_iter().filter_map(|(file, it)| {
            let runs = running.contains(&file);
            let (rule, why) = match it.what {
                Unread::Binary if runs => (&RUNS_UNREAD, NOT_TEXT),
                Unread::Binary => return None,
                _ if runs => (&STATE_AS_TEXT, RUN),
                Unread::LinkedState => (&STATE_AS_TEXT, LINKED),
                Unread::State if imported.is_importing(&file) => (&STATE_AS_TEXT, IMPORTED),
                Unread::State => return None,
            };
            let sha256 = it.sha256.or_else(|| hashed(&file));
            Some(whole(file, rule, why, sha256))
        });
        found.collect()
    }
}

/// What only shows was not hashed as it was read; a pipe is never opened.
fn hashed(file: &Path) -> Option<String> {
    file.is_file().then(|| sha256_of_file(file).ok()).flatten()
}
