//! Which folder a handoff packet speaks of: the one the session ran in, as
//! its transcript records it, never merely the one `envai handoff` was run
//! from. A session named by its id may have run in another folder of the
//! account; its packet then shows that folder's git state and board, and
//! when the folder cannot be told or is gone it shows none, so the state of
//! the folder here is never passed off as the session's. A folder read
//! from a transcript is only ever a path to an existing directory, handed
//! to git and codeglance as their working folder, never put in a shell.

use std::path::{Path, PathBuf};

use crate::commands::coordination_repo::Repo;
use crate::core::fsutil::tilde;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum SessionFolder {
    /// It ran in this checkout (the same repository root, or this very
    /// folder outside any): the packet reads as it always has.
    Here,
    /// It ran in another folder that is still there.
    Elsewhere(PathBuf),
    /// It ran in a folder that is no longer one.
    Gone(PathBuf),
    /// Its transcript records no folder, or none that is a full path.
    Unknown,
}

impl SessionFolder {
    /// Where a session that recorded `ran_in` stands to a handoff run in `here`.
    pub(super) fn of(ran_in: Option<PathBuf>, here: &Path) -> Self {
        let Some(ran_in) = ran_in.filter(|dir| dir.is_absolute()) else {
            return Self::Unknown;
        };
        if !ran_in.is_dir() {
            return Self::Gone(ran_in);
        }
        match same_checkout(&ran_in, here) {
            true => Self::Here,
            false => Self::Elsewhere(ran_in),
        }
    }

    /// The folder whose git state, board and paths the packet shows; none
    /// when no folder can stand for the session's.
    pub(super) fn shown<'a>(&'a self, here: &'a Path) -> Option<&'a Path> {
        match self {
            Self::Here => Some(here),
            Self::Elsewhere(ran_in) => Some(ran_in),
            Self::Gone(_) | Self::Unknown => None,
        }
    }

    /// What the packet's heading says of the folder; nothing when the
    /// session ran here.
    pub(super) fn said(&self, here: &Path, home: &Path) -> Option<String> {
        let here = tilde(here, home);
        match self {
            Self::Here => None,
            Self::Elsewhere(ran_in) => {
                let ran_in = tilde(ran_in, home);
                Some(format!(
                    "It ran in `{ran_in}`, not in `{here}` where this handoff was made: \
                     the git state and board below are those of `{ran_in}`, and its files' \
                     paths are from there."
                ))
            }
            Self::Gone(ran_in) => Some(format!(
                "It ran in `{}`, which is no longer a folder, so no git state or board \
                 is shown: those of `{here}`, where this handoff was made, are not the session's.",
                tilde(ran_in, home)
            )),
            Self::Unknown => Some(format!(
                "Its transcript does not say which folder it ran in, so no git state or \
                 board is shown: those of `{here}`, where this handoff was made, may not be \
                 the session's."
            )),
        }
    }
}

/// Whether `a` and `b` lie in one checkout: each is inside the other's
/// repository root (`Repo::locate`), which holds only when the two roots
/// are the same. Two worktrees of a repository are two roots; outside any
/// repository a folder is its own root.
fn same_checkout(a: &Path, b: &Path) -> bool {
    Repo::locate(a).relative(b).is_some() && Repo::locate(b).relative(a).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn real(dir: &tempfile::TempDir) -> PathBuf {
        dir.path().canonicalize().unwrap()
    }

    #[test]
    fn a_folder_of_the_same_checkout_is_here_and_shows_this_folder() {
        let dir = tempfile::tempdir().unwrap();
        let repo = real(&dir).join("repo");
        fs::create_dir_all(repo.join(".git")).unwrap();
        fs::create_dir_all(repo.join("sub")).unwrap();
        for (ran_in, here) in [
            (repo.clone(), repo.clone()),
            (repo.clone(), repo.join("sub")),
            (repo.join("sub"), repo.clone()),
        ] {
            let folder = SessionFolder::of(Some(ran_in), &here);
            assert_eq!(folder, SessionFolder::Here);
            assert_eq!(folder.shown(&here), Some(here.as_path()));
            assert_eq!(folder.said(&here, Path::new("/nohome")), None);
        }
    }

    #[test]
    fn another_checkout_or_worktree_is_elsewhere_and_shows_its_own_folder() {
        let dir = tempfile::tempdir().unwrap();
        let root = real(&dir);
        let (apple, banana) = (root.join("apple"), root.join("banana"));
        fs::create_dir_all(apple.join(".git")).unwrap();
        fs::create_dir_all(banana.join(".git")).unwrap();
        // A worktree inside the main checkout has a `.git` file of its own.
        let tree = apple.join("trees/one");
        fs::create_dir_all(&tree).unwrap();
        fs::write(tree.join(".git"), "gitdir: ../../.git/worktrees/one\n").unwrap();
        // Outside every repository, a folder below is not the same one.
        let plain = root.join("plain");
        fs::create_dir_all(plain.join("below")).unwrap();
        for (ran_in, here) in [
            (&apple, &banana),
            (&tree, &apple),
            (&apple, &tree),
            (&plain, &plain.join("below")),
        ] {
            let folder = SessionFolder::of(Some(ran_in.clone()), here);
            assert_eq!(folder, SessionFolder::Elsewhere(ran_in.clone()));
            assert_eq!(folder.shown(here), Some(ran_in.as_path()));
        }
        let said = SessionFolder::Elsewhere(apple.clone())
            .said(&banana, &root)
            .unwrap();
        assert!(
            said.starts_with("It ran in `~/apple`, not in `~/banana` where"),
            "{said}"
        );
        assert!(said.contains("those of `~/apple`"), "{said}");
    }

    #[test]
    fn a_folder_gone_or_untold_shows_none_and_says_why() {
        let dir = tempfile::tempdir().unwrap();
        let here = real(&dir);
        let gone = here.join("gone");
        let file = here.join("a file");
        fs::write(&file, "").unwrap();
        for (ran_in, expected) in [
            (Some(gone.clone()), SessionFolder::Gone(gone.clone())),
            (Some(file.clone()), SessionFolder::Gone(file)),
            (None, SessionFolder::Unknown),
            (Some(PathBuf::from("relative/dir")), SessionFolder::Unknown),
        ] {
            let folder = SessionFolder::of(ran_in, &here);
            assert_eq!(folder, expected);
            assert_eq!(folder.shown(&here), None);
        }
        let said = SessionFolder::Gone(gone).said(&here, &here).unwrap();
        assert!(
            said.starts_with("It ran in `~/gone`, which is no longer a folder"),
            "{said}"
        );
        assert!(said.contains("those of `~`, where"), "{said}");
        let said = SessionFolder::Unknown.said(&here, &here).unwrap();
        assert!(
            said.starts_with("Its transcript does not say which folder it ran in"),
            "{said}"
        );
    }
}
