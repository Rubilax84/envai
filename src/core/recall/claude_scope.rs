//! Lists the Claude transcripts a recall may read: every transcript and
//! subagent transcript of the profiles in scope, run in this folder (see
//! `folder`) or anywhere.

use std::cmp::Reverse;
use std::fs;
use std::path::{Path, PathBuf};

use super::cache::Stamp;
use super::cwd_book::{CLAUDE_BOOK, CwdBook};
use super::folder::ThisFolder;
use super::format::Format;
use super::head_cwd::recorded_cwd;
use super::scope::{TranscriptRef, address_of};
use crate::core::talks;

/// Lists transcripts (including subagents) across `profiles` run in this
/// folder (see [`ThisFolder`]) or anywhere, newest first. The folder each
/// ran in comes from the book in `cache_dir` while its stamp holds.
pub fn transcripts_in_scope(
    profiles: &[PathBuf],
    cwd: &Path,
    everywhere: bool,
    cache_dir: &Path,
) -> Vec<TranscriptRef> {
    let here = (!everywhere).then(|| ThisFolder::new(cwd));
    transcripts_of(profiles, here, cache_dir)
}

/// The same of `dir` and what is under it alone: no worktree elsewhere.
pub fn transcripts_inside(
    profiles: &[PathBuf],
    dir: &Path,
    cache_dir: &Path,
) -> Vec<TranscriptRef> {
    transcripts_of(profiles, Some(ThisFolder::alone(dir)), cache_dir)
}

/// Those run in `here`, or anywhere where it is not said.
fn transcripts_of(
    profiles: &[PathBuf],
    here: Option<ThisFolder>,
    cache_dir: &Path,
) -> Vec<TranscriptRef> {
    let mut here = here.map(|folder| (folder, CwdBook::open(cache_dir, CLAUDE_BOOK)));
    let mut found = Vec::new();
    for profile in profiles {
        let Ok(projects) = fs::read_dir(profile.join(talks::KEPT_IN)) else {
            continue;
        };
        for entry in projects.flatten() {
            if !entry.file_type().is_ok_and(|k| k.is_dir()) {
                continue;
            }
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            if here
                .as_ref()
                .is_some_and(|(folder, _)| !folder.may_hold(name))
            {
                continue;
            }
            for (path, modified) in talks::project_files(&entry.path(), true) {
                if let Some((folder, book)) = &mut here
                    && !ran_here(folder, book, &path)
                {
                    continue;
                }
                if let Some(address) = address_of(&path) {
                    found.push(TranscriptRef {
                        path,
                        profile: profile.clone(),
                        modified,
                        address,
                        format: Format::Claude,
                    });
                }
            }
        }
    }
    if let Some((_, book)) = here {
        book.save();
    }
    found.sort_by_key(|t| (Reverse(t.modified), t.path.clone()));
    found
}

/// The transcript at `path` ran in `folder`: by the folder it recorded
/// (remembered in `book`); one that records none ran in no folder.
fn ran_here(folder: &ThisFolder, book: &mut CwdBook, path: &Path) -> bool {
    let Some(stamp) = Stamp::of(path) else {
        return false;
    };
    let ran_in = book.cwd(path, stamp, recorded_cwd);
    folder.holds_transcript(ran_in.as_deref())
}
