//! What of the disk an agent in a room may read: what one member reads, the
//! others' providers are told of as soon as it quotes it.

use std::path::{Path, PathBuf};

use crate::core::confine::can_hold;

/// Where a room's agents work, for an agent to be kept to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reach {
    /// The folder the room was started in.
    pub folder: PathBuf,
    /// The repository it is in, or the folder itself outside one.
    pub project: PathBuf,
    pub home: PathBuf,
}

/// What an agent can be kept to reading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reads {
    /// This folder and what is in it.
    Within(PathBuf),
    /// This folder, and what lies outside the person's home.
    WithinAtHome(PathBuf),
    /// Whatever the person can read.
    Anything,
}

impl Reach {
    pub fn of(folder: &Path, home: &Path) -> Self {
        let real = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.into());
        let folder = real(folder);
        let project = folder.ancestors().find(|dir| dir.join(".git").exists());
        Self {
            project: project.unwrap_or(&folder).into(),
            home: real(home),
            folder,
        }
    }

    /// Whether the home can be shut around the project: not where the home
    /// is itself in it.
    pub fn shuts_home(&self) -> bool {
        can_hold(&self.project, &self.home)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn the_project_is_the_repository_around_the_folder_or_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().canonicalize().unwrap();
        let sub = home.join("repo/sub");
        fs::create_dir_all(&sub).unwrap();
        let alone = Reach::of(&sub, &home);
        assert_eq!((&alone.folder, &alone.project), (&sub, &sub));
        // A worktree's `.git` is a file.
        fs::write(home.join("repo/.git"), "gitdir: x").unwrap();
        let reach = Reach::of(&sub, &home);
        assert_eq!((&reach.folder, &reach.project), (&sub, &home.join("repo")));
    }

    #[test]
    fn the_home_is_shut_only_where_it_is_not_in_the_project() {
        let reach = |project: &str| Reach {
            folder: project.into(),
            project: project.into(),
            home: "/home/me".into(),
        };
        assert!(reach("/home/me/work").shuts_home());
        assert!(reach("/srv/x").shuts_home());
        assert!(!reach("/home/me").shuts_home());
        assert!(!reach("/home").shuts_home());
    }
}
