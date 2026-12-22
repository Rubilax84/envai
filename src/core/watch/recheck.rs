//! What a run found, looked at again right before it is moved. A run can
//! judge for minutes, and a person may repair, trust or delete a file
//! meanwhile. A file changed since is not simply left: one byte more would
//! then keep a danger in place, so the rules read it again.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use super::quarantine::Noted;
use super::sweep::{JUDGED, Moving, is_judges};
use crate::core::scan::{self, Bases, Place, Trusted, sha256_of_file};

/// How a unit found dangerous is now.
#[derive(Debug, PartialEq, Eq)]
pub enum Now {
    /// A rule finds a danger in it: what is found in it now.
    Dangerous(Vec<Noted>),
    /// Not to be moved, and not known to be harmless, and why.
    Unsure(String),
    /// Gone, trusted since, or changed and with no danger left.
    Harmless,
}

const WAITS: &str = "it changed since the judge found it dangerous: the next run judges it again";
const UNREAD: &str = "it changed since it was found dangerous, and cannot be read now";

/// How `unit` is now, by the files something was found in; only where one
/// of them is not as it was then are the rules run on it again.
pub fn again(config_dir: &Path, home: &Path, unit: &Path, moving: &Moving) -> Now {
    let trusted = Trusted::load(config_dir);
    let as_found = |file: &PathBuf| {
        let then = moving.hashes.get(file);
        let now = sha256_of_file(file).ok();
        now.is_some() && then == now.as_ref() && !trusted.trusts(file, now.as_deref())
    };
    if moving.found.iter().all(|noted| as_found(&noted.file)) {
        return Now::Dangerous(moving.found.clone());
    }
    let bases = Bases {
        home: home.to_path_buf(),
        project: None,
        dirs: vec![moving.profile.clone()],
    };
    let report = scan::scan(&[Place::Tree(unit.into())], &bases, config_dir).untrusted(&trusted);
    let real = unit.canonicalize().unwrap_or_else(|_| unit.into());
    // What it leads to elsewhere is no part of what would be moved.
    let mut found: Vec<Noted> = report
        .dangers()
        .filter(|found| found.file.starts_with(&real))
        .map(Noted::from)
        .collect();
    let ruled = !found.is_empty();
    let judged = moving.found.iter().filter(|noted| is_judges(noted));
    let (stands, changed): (Vec<_>, Vec<_>) = judged.partition(|noted| as_found(&noted.file));
    let sha256 = |file: &Path| sha256_of_file(file).ok();
    let waits = |noted: &&Noted| {
        !gone(&noted.file) && !trusted.trusts(&noted.file, sha256(&noted.file).as_deref())
    };
    // The file itself, or a folder it lies in.
    let was_found = |shut: &Path| {
        moving
            .found
            .iter()
            .any(|noted| noted.file.starts_with(shut))
    };
    found.extend(stands.iter().map(|noted| (*noted).clone()));
    if ruled {
        Now::Dangerous(found)
    } else if !stands.is_empty() {
        Now::Unsure(JUDGED.into())
    } else if report.unread().any(|unread| was_found(&unread.file)) {
        Now::Unsure(UNREAD.into())
    } else if changed.iter().any(waits) {
        Now::Unsure(WAITS.into())
    } else {
        Now::Harmless
    }
}

/// Nothing is there, not even a link.
fn gone(path: &Path) -> bool {
    fs::symlink_metadata(path).is_err_and(|error| error.kind() == ErrorKind::NotFound)
}
