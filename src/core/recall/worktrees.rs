//! The git worktrees of a repository that lie elsewhere. The list of them is
//! in the repository's `.git`, which came with the project or was written by
//! an agent there, and may name any folder of the person's. The folder's own
//! word counts: a worktree's `.git` is a file that names the listing.

use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use crate::core::plain_file;

const GIT_DIR: &str = ".git";
pub(in crate::core) const WORKTREES: &str = "worktrees";
const GITDIR_FILE: &str = "gitdir";
/// What a worktree's `.git` says before the path of its listing.
const GITDIR: &[u8] = b"gitdir:";
/// Longer than any path and what is said before it.
const MOST_BYTES: u64 = 64 * 1024;

/// The folders `<repository>/.git/worktrees/*/gitdir` names whose `.git`
/// names that very listing back; a relative path in either
/// (`worktree.useRelativePaths`) is resolved from where it stands. One whose
/// folder is gone cannot say so and is left out.
pub(super) fn of(repository: &Path) -> Vec<PathBuf> {
    // By its real path, and by the names under it as they are: where one of
    // them is a link, the listing is another repository's.
    let Ok(repository) = fs::canonicalize(repository) else {
        return Vec::new();
    };
    let Ok(listed) = fs::read_dir(repository.join(GIT_DIR).join(WORKTREES)) else {
        return Vec::new();
    };
    listed
        .flatten()
        .filter_map(|entry| listed_at(&entry.path()))
        .collect()
}

/// The folder of the worktree the listing at the real path `listing` is of,
/// where that folder's `.git` names it back.
pub(in crate::core) fn listed_at(listing: &Path) -> Option<PathBuf> {
    let git = path_in(&listing.join(GITDIR_FILE), b"")?;
    if !git.ends_with(GIT_DIR) {
        return None;
    }
    let git = match git.is_absolute() {
        true => git,
        false => fs::canonicalize(listing.join(git)).ok()?,
    };
    let folder = git.parent()?;
    let back = folder.join(path_in(&git, GITDIR)?);
    let is_back = fs::canonicalize(back).is_ok_and(|back| back == listing);
    is_back.then(|| folder.to_path_buf())
}

/// The path the file at `file` holds after `before`.
fn path_in(file: &Path, before: &[u8]) -> Option<PathBuf> {
    let said = plain_file::bytes_up_to(file, MOST_BYTES).ok()?;
    let path = said.strip_prefix(before)?.trim_ascii();
    Some(PathBuf::from(OsStr::from_bytes(path)))
}
