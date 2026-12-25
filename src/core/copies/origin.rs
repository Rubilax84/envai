//! Whether the commits git takes for a project's are the project's. A folder's
//! `.git` can lead to any repository of the person's, and it came with the
//! folder or was written by an agent there: the other side has to say it too.
//! A worktree's listing does, and so do the settings of a submodule.

use std::ffi::OsString;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

use crate::core::git::{self, Kept};
use crate::core::plain_file;
use crate::core::recall::worktrees::{WORKTREES, listed_at};
use crate::core::text::printable;

const GIT_DIR: &str = ".git";

/// An error where a copy of `project` would hold commits of a repository
/// that does not know it, or objects borrowed from one.
pub(super) fn refuse_foreign(
    project: &Path,
    env: impl IntoIterator<Item = (OsString, OsString)> + Clone,
) -> Result<()> {
    let kept = git::kept_at(project, env.clone())?;
    let told = |path: &Path| printable(&path.to_string_lossy());
    if !is_known(&project.canonicalize()?, &kept, env) {
        bail!(
            "the .git of {} leads to another repository, {}, which does not name this folder \
             as its own: a copy would hold that repository's commits. If they are this \
             folder's (git init --separate-git-dir leaves no word of it, and a worktree moved \
             by hand needs git worktree repair), make a repository that stands alone with \
             git clone, and start in that",
            told(project),
            told(repository_of(&kept.common))
        )
    }
    if let Some(path) = borrowed(&kept.common) {
        bail!(
            "{} takes objects from outside this repository: a copy could hold another one's \
             commits. If they are this project's, bring them in with git repack -a -d, take \
             that file or link away, and start again",
            told(&path)
        )
    }
    Ok(())
}

/// Whether the repository `kept` is the one in `root`, or says itself that
/// `root` is a checkout of it.
fn is_known(root: &Path, kept: &Kept, env: impl IntoIterator<Item = (OsString, OsString)>) -> bool {
    let Kept { own, common } = kept;
    if own != common {
        // A listing speaks for the repository it lies in and for no other.
        return own.parent() == Some(&common.join(WORKTREES))
            && listed_at(own)
                .and_then(|folder| folder.canonicalize().ok())
                .as_deref()
                == Some(root);
    }
    *own == root.join(GIT_DIR) || git::checkout_of(own, env).as_deref() == Some(root)
}

/// The repository by the folder a person knows it by.
fn repository_of(common: &Path) -> &Path {
    match common.parent() {
        Some(folder) if common.ends_with(GIT_DIR) => folder,
        _ => common,
    }
}

/// What makes git look for the objects of the repository kept in `common`
/// outside it: its list of alternates, or a link in the place of them.
fn borrowed(common: &Path) -> Option<PathBuf> {
    let objects = common.join("objects");
    if objects.is_symlink() {
        return Some(objects);
    }
    let linked = [objects.clone(), objects.join("pack")]
        .iter()
        .filter_map(|dir| fs::read_dir(dir).ok())
        .flat_map(Iterator::flatten)
        .find(|item| item.file_type().is_ok_and(|kind| kind.is_symlink()));
    if let Some(linked) = linked {
        return Some(linked.path());
    }
    let list = objects.join("info/alternates");
    let names_one = match plain_file::bytes(&list) {
        Ok(said) => said
            .split(|&b| b == b'\n')
            .any(|line| !line.is_empty() && !line.starts_with(b"#")),
        Err(error) => error.kind() != ErrorKind::NotFound,
    };
    names_one.then_some(list)
}
