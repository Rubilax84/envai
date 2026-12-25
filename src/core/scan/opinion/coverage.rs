//! How far the judges' sight reached: what they said before of files as
//! they are now, and how many of them no judge has looked at, which only
//! the rules read.

use std::path::{Path, PathBuf};

use super::super::memo::Verdicts;
use super::super::seen::Seen;
use super::super::{Finding, Hashes, Trusted, read};
use super::verdicts::finding;

/// What judges said before of files as they are now, and how many of them
/// no judge has looked at: only the rules read those.
#[derive(Debug, Default)]
pub struct Kept {
    pub found: Vec<Finding>,
    pub unjudged: usize,
}

/// What is kept of `files`, those trusted left out.
pub fn kept(files: &[PathBuf], trusted: &Trusted, config_dir: &Path) -> Kept {
    counted(files, trusted, config_dir, None).0
}

/// Count missed files after an automatic launch, distinguishing the initial backlog.
pub fn missed(files: &[PathBuf], trusted: &Trusted, config_dir: &Path) -> (usize, usize) {
    let mut seen = Seen::load(config_dir);
    let (kept, new) = counted(files, trusted, config_dir, Some(&mut seen));
    if !seen.begun() {
        let _ = seen.save(config_dir);
    }
    (kept.unjudged, new)
}

fn counted(
    files: &[PathBuf],
    trusted: &Trusted,
    config_dir: &Path,
    mut seen: Option<&mut Seen>,
) -> (Kept, usize) {
    let mut new = 0;
    let verdicts = Verdicts::load(config_dir);
    let hashes = Hashes::load(config_dir);
    let mut kept = Kept::default();
    for file in files {
        let Some((sha256, _)) = read::judge_sha256(file, &hashes) else {
            continue;
        };
        if trusted.trusts_bytes(file, Some(&sha256)) {
            continue;
        }
        let said = verdicts.all_of(&sha256);
        if said.is_empty() {
            kept.unjudged += 1;
            if seen.as_mut().is_some_and(|s| s.is_new(file, &sha256)) {
                new += 1;
            }
        }
        let found = said
            .into_iter()
            .filter_map(|verdict| finding(file, &sha256, verdict));
        kept.found.extend(found);
    }
    (kept, new)
}
