//! Resolves which Antigravity homes and transcripts a recall may read.
//!
//! Account boundary: Antigravity keeps one Google login for the whole Mac,
//! which envai cannot tie to a Claude account, so its one home is searched
//! as the usual Codex home is (`codex_scope`): only when the Claude profile
//! the call speaks for is the usual `~/.claude`. A call from a folder bound
//! to another Claude profile (a work account, say), or one whose terminal
//! names another, reads no Antigravity transcript at all.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::antigravity_brain::{BRAIN_DIR, TRANSCRIPT, session_cwd};
use super::codex_scope::same_dir;
use super::cwd_book::ANTIGRAVITY_BOOK;
use super::format::Format;
use super::listed::Sessions;
use super::scope::TranscriptRef;
use crate::core::{antigravity, claude};

/// The newest this many conversations of the home are looked at.
pub const CONVERSATIONS_WALKED: usize = 500;
/// How long slow and failing databases are waited for in one call, all
/// together: the one that uses it up may take its own limit past it.
const DATABASES_WAIT: Duration = Duration::from_secs(4);

/// The Antigravity homes in scope: at most the usual one (see the module doc).
pub fn antigravity_homes_in_scope(home: &Path, claude_caller: &Path) -> Vec<PathBuf> {
    let usual = antigravity::usual_profile(home);
    let usual_caller = same_dir(claude_caller, &claude::usual_profile(home));
    match usual_caller && usual.is_dir() {
        true => vec![usual],
        false => Vec::new(),
    }
}

/// Transcripts of `homes` run in this folder (or anywhere), newest first.
pub fn conversations_in_scope(
    homes: &[PathBuf],
    cwd: &Path,
    everywhere: bool,
    cache_dir: &Path,
) -> Vec<TranscriptRef> {
    CONVERSATIONS.in_scope(homes, cwd, everywhere, cache_dir)
}

const CONVERSATIONS: Sessions = Sessions {
    format: Format::Antigravity,
    book: ANTIGRAVITY_BOOK,
    files: transcript_files,
    cwd_of: session_cwd,
    patience: Some(DATABASES_WAIT),
};

/// The transcripts of the newest `CONVERSATIONS_WALKED` conversations, by
/// when their folders last changed. A link is never followed: it could
/// point out of the home.
pub(crate) fn transcript_files(home: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(home.join(BRAIN_DIR)) else {
        return Vec::new();
    };
    let mut folders: Vec<(std::time::SystemTime, PathBuf)> = entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
        .collect();
    folders.sort_unstable_by(|a, b| b.cmp(a));
    folders
        .into_iter()
        .take(CONVERSATIONS_WALKED)
        .map(|(_, folder)| TRANSCRIPT.iter().fold(folder, |path, name| path.join(name)))
        .filter(|path| fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file()))
        .collect()
}
