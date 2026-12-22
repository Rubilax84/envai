//! Resolves which Codex homes and rollouts a recall may read.
//!
//! Account boundary: envai never reads a Codex login, so no Codex home can
//! be tied to an account. One is searched only when nothing can put it on
//! another account than the caller's: it is the usual `~/.codex`, the folder
//! (or the terminal's `CODEX_HOME`) uses that usual home, and the Claude
//! profile the call speaks for is the usual `~/.claude`. Any other Codex
//! home, and any call from a folder bound to another Claude profile (a work
//! account, say), searches no Codex rollout at all.

use std::fs::{self, File};
use std::path::{Path, PathBuf};

use super::codex_rollout::session_cwd;
use super::cwd_book::CODEX_BOOK;
use super::format::Format;
use super::listed::Sessions;
use super::scope::TranscriptRef;
use crate::core::agent::AgentKind;
use crate::core::paths::Paths;
use crate::core::registry::Registry;
use crate::core::{claude, codex};

const SESSIONS_DIR: &str = "sessions";
/// The newest this many rollouts of a home are looked at, by their date
/// folders, so a long history costs no more than a recent one.
pub const ROLLOUTS_WALKED: usize = 500;

/// The Codex homes in scope: at most the usual one (see the module doc).
pub fn codex_homes_in_scope(
    registry: &Registry,
    paths: &Paths,
    cwd: &Path,
    claude_caller: &Path,
    codex_named: Option<&Path>,
) -> Vec<PathBuf> {
    let usual = codex::usual_profile(&paths.home);
    if !same_dir(claude_caller, &claude::usual_profile(&paths.home)) {
        return Vec::new();
    }
    let folder_codex = match codex_named {
        Some(named) => named.to_path_buf(),
        None => registry
            .place(AgentKind::Codex, cwd, paths)
            .map_or_else(|| usual.clone(), |place| place.profile),
    };
    if !same_dir(&folder_codex, &usual) || !usual.is_dir() {
        return Vec::new();
    }
    vec![usual]
}

/// Rollouts of `homes` run in this folder (or anywhere), newest first. The
/// folder of each comes from the book in `cache_dir` while its stamp holds.
pub fn rollouts_in_scope(
    homes: &[PathBuf],
    cwd: &Path,
    everywhere: bool,
    cache_dir: &Path,
) -> Vec<TranscriptRef> {
    ROLLOUTS.in_scope(homes, cwd, everywhere, cache_dir)
}

const ROLLOUTS: Sessions = Sessions {
    format: Format::Codex,
    book: CODEX_BOOK,
    files: rollout_files,
    cwd_of: session_cwd,
    patience: None,
};

/// The rollouts of a Codex home, the most recently written first.
pub(crate) fn rollouts(home: &Path) -> Option<Vec<PathBuf>> {
    let sessions = home.join(SESSIONS_DIR);
    match sessions.symlink_metadata() {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Some(Vec::new()),
        Ok(meta) if meta.is_dir() => {
            fs::read_dir(&sessions).ok()?;
        }
        _ => return None,
    }
    let mut files = rollout_files(home);
    files.retain(|file| {
        file.file_name()
            .is_some_and(|s| s.as_encoded_bytes().starts_with(b"rollout-"))
    });
    files.sort_by_cached_key(|p| {
        std::cmp::Reverse(p.symlink_metadata().and_then(|m| m.modified()).ok())
    });
    Some(files)
}

/// Open only regular files below this profile, refusing links at every step.
pub(crate) fn open_in(home: &Path, path: &Path) -> Option<File> {
    use rustix::fs::{Mode, OFlags, openat};
    let mut file = File::open(home).ok()?;
    for part in path.strip_prefix(home).ok()?.components() {
        let std::path::Component::Normal(name) = part else {
            return None;
        };
        file = openat(
            &file,
            name,
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .ok()?
        .into();
    }
    file.metadata().ok()?.is_file().then_some(file)
}

/// The newest `ROLLOUTS_WALKED` rollouts of the Codex home `home`, by
/// their names only: nothing is opened.
pub(crate) fn rollout_files(home: &Path) -> Vec<PathBuf> {
    newest_rollouts(&home.join(SESSIONS_DIR), ROLLOUTS_WALKED)
}

/// `sessions/YYYY/MM/DD/rollout-*.jsonl`, walked newest folder first, at most `most`.
fn newest_rollouts(sessions: &Path, most: usize) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for year in children_newest_first(sessions, true) {
        for month in children_newest_first(&year, true) {
            for day in children_newest_first(&month, true) {
                for file in children_newest_first(&day, false) {
                    if found.len() >= most {
                        return found;
                    }
                    if file.extension().is_some_and(|ending| ending == "jsonl") {
                        found.push(file);
                    }
                }
            }
        }
    }
    found
}

/// Folders (or files) under `dir`, by name descending: dates and rollout
/// names both sort by time. A link is neither, so it is never followed (as
/// a Claude transcript's is not): it could point out of the Codex home.
fn children_newest_first(dir: &Path, folders: bool) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let wanted = |kind: fs::FileType| match folders {
        true => kind.is_dir(),
        false => kind.is_file(),
    };
    let mut found: Vec<PathBuf> = entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(wanted))
        .map(|entry| entry.path())
        .collect();
    found.sort_unstable_by(|a, b| b.cmp(a));
    found
}

pub(super) fn same_dir(a: &Path, b: &Path) -> bool {
    a == b || matches!((fs::canonicalize(a), fs::canonicalize(b)), (Ok(x), Ok(y)) if x == y)
}
