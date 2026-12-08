//! Resolves which Codex homes and rollouts a recall may read.
//!
//! Account boundary: envai never reads a Codex login, so no Codex home can
//! be tied to an account. One is searched only when nothing can put it on
//! another account than the caller's: it is the usual `~/.codex`, the folder
//! (or the terminal's `CODEX_HOME`) uses that usual home, and the Claude
//! profile the call speaks for is the usual `~/.claude`. Any other Codex
//! home, and any call from a folder bound to another Claude profile (a work
//! account, say), searches no Codex rollout at all.

use std::cmp::Reverse;
use std::fs;
use std::path::{Path, PathBuf};

use super::cache::Stamp;
use super::codex_rollout::{address_of, session_cwd};
use super::cwd_book::{CODEX_BOOK, CwdBook};
use super::folder::ThisFolder;
use super::format::Format;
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
    let mut here =
        (!everywhere).then(|| (ThisFolder::new(cwd), CwdBook::open(cache_dir, CODEX_BOOK)));
    let mut found = Vec::new();
    for home in homes {
        for path in rollout_files(home) {
            let Some(address) = address_of(&path) else {
                continue;
            };
            let Ok(meta) = fs::metadata(&path) else {
                continue;
            };
            let (Ok(modified), Some(stamp)) = (meta.modified(), Stamp::of_meta(&meta)) else {
                continue;
            };
            if let Some((folder, book)) = &mut here
                && !book
                    .cwd(&path, stamp, session_cwd)
                    .is_some_and(|dir| folder.holds(&dir))
            {
                continue;
            }
            found.push(TranscriptRef {
                path,
                profile: home.clone(),
                modified,
                address,
                format: Format::Codex,
            });
        }
    }
    if let Some((_, book)) = here {
        book.save();
    }
    found.sort_by_key(|t| (Reverse(t.modified), t.path.clone()));
    found
}

/// The newest `ROLLOUTS_WALKED` rollouts of the Codex home `home`, by
/// their names only: nothing is opened.
pub(super) fn rollout_files(home: &Path) -> Vec<PathBuf> {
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

fn same_dir(a: &Path, b: &Path) -> bool {
    a == b || matches!((fs::canonicalize(a), fs::canonicalize(b)), (Ok(x), Ok(y)) if x == y)
}
