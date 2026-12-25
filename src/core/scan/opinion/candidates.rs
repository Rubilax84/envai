//! Which files a judge is asked about: those nobody trusts and it has not
//! judged in their present bytes, those that run first where only a few
//! may be asked, and at a start only those new or changed since the
//! initial backlog.

use std::path::{Path, PathBuf};

use super::super::judge::Sample;
use super::super::memo::Verdicts;
use super::super::seen::Seen;
use super::super::{Finding, Hashes, Trusted, read, whole};
use super::JUDGE_TOO_LARGE;
use super::verdicts::finding;

/// A file `id` has not judged in its present bytes, its text not read.
pub(super) struct Unread {
    pub(super) file: PathBuf,
    pub(super) sha256: String,
}

/// What `id` said before of `files`, and those it has not judged in their
/// present bytes, their text not read; a trusted file is neither.
pub(super) fn sorted(
    files: &[PathBuf],
    trusted: &Trusted,
    verdicts: &Verdicts,
    id: &str,
    hashes: &Hashes,
) -> (Vec<Finding>, Vec<Unread>) {
    let mut found = Vec::new();
    let mut unread = Vec::new();
    for file in files {
        // One that cannot be read the rules already told of.
        let Some((sha256, size)) = read::judge_sha256(file, hashes) else {
            continue;
        };
        if let Some(sha256) = placed(file, sha256, size, trusted, verdicts, id, &mut found) {
            unread.push(Unread {
                file: file.clone(),
                sha256,
            });
        }
    }
    (found, unread)
}

/// Where `file`, hashed to `sha256`, stands with `id`: what is told of
/// one too large or judged before is added to `found`; one trusted is left
/// out; only one to judge gives back its SHA-256.
pub(super) fn placed(
    file: &Path,
    sha256: String,
    size: Result<(), u64>,
    trusted: &Trusted,
    verdicts: &Verdicts,
    id: &str,
    found: &mut Vec<Finding>,
) -> Option<String> {
    if trusted.trusts_bytes(file, Some(&sha256)) {
        return None;
    }
    if let Err(size) = size {
        let why = format!("{} KB", size / 1024);
        found.push(whole(file.into(), &JUDGE_TOO_LARGE, &why, Some(sha256)));
        return None;
    }
    match verdicts.of(&sha256, id) {
        Some(verdict) => {
            found.extend(finding(file, &sha256, verdict));
            None
        }
        None => Some(sha256),
    }
}

/// The `most` of `unread` judged first, each read by `load`: those that
/// run before the rest, each in the order found. No more of the rest are
/// kept than could be chosen, and once `most` that run are read nothing
/// more is.
pub(super) fn chosen(
    unread: Vec<Unread>,
    most: usize,
    load: &mut dyn FnMut(&Unread) -> Option<Sample>,
) -> Vec<Sample> {
    let mut running = Vec::new();
    let mut rest = Vec::new();
    for file in unread {
        if running.len() >= most {
            break;
        }
        let Some(sample) = load(&file) else {
            continue;
        };
        if runs(&sample) {
            running.push(sample);
        } else if rest.len() < most {
            rest.push(sample);
        }
    }
    running.extend(rest);
    running.truncate(most);
    running
}

pub(super) fn runs(sample: &Sample) -> bool {
    let file = &sample.file;
    let scripts = [
        "sh", "bash", "zsh", "fish", "py", "js", "mjs", "cjs", "ts", "rb", "pl", "ps1",
    ];
    super::super::servers::is_config(file)
        || super::super::follow::settings(file)
        || file.ends_with("config.toml")
        || sample.text.starts_with("#!")
        || file
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|ext| scripts.contains(&ext))
        || super::super::frontmatter::of(&sample.text).is_some_and(|(header, _)| {
            header
                .lines()
                .any(|line| line.trim_start().starts_with("hooks:"))
        })
}

/// `pending` with only the files new or changed since a start found them
/// unjudged in the initial backlog; how many were left out. What of `files`
/// is not pending no longer waits.
pub(super) fn only_new(pending: &mut Vec<Unread>, files: &[PathBuf], config_dir: &Path) -> usize {
    let mut seen = Seen::load(config_dir);
    for file in files {
        seen.done(file);
    }
    let before = pending.len();
    pending.retain(|sample| seen.is_new(&sample.file, &sample.sha256));
    let _ = seen.save(config_dir);
    before - pending.len()
}
