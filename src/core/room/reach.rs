//! What of the disk an agent in a room may read: what one member reads, the
//! others' providers are told of as soon as it quotes it.

use std::path::{Path, PathBuf};

use crate::core::confine::{can_hold, forbidden_by_project};

/// Where a room's agents work, for an agent to be kept to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reach {
    /// The folder the room was started in.
    pub folder: PathBuf,
    /// The repository it is in, or the folder itself outside one.
    pub project: PathBuf,
    pub home: PathBuf,
    /// What the project's own settings for Claude forbid, as rules that mean
    /// the same wherever they are said. All else in them is left out of a
    /// room.
    pub shut: Vec<String>,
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
        let project = project.unwrap_or(&folder);
        Self {
            shut: forbidden_by_project(project, &folder),
            project: project.into(),
            home: real(home),
            folder,
        }
    }

    /// The folder and those above it, up to the project's own.
    pub fn folders(&self) -> impl Iterator<Item = &Path> {
        let above = self.folder.ancestors();
        above.take_while(|dir| dir.starts_with(&self.project))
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
            shut: Vec::new(),
        };
        assert!(reach("/home/me/work").shuts_home());
        assert!(reach("/srv/x").shuts_home());
        assert!(!reach("/home/me").shuts_home());
        assert!(!reach("/home").shuts_home());
    }

    #[test]
    fn what_the_projects_settings_forbid_is_known_by_whole_paths() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().canonicalize().unwrap().join("re[p]o");
        let sub = project.join("sub");
        fs::create_dir_all(project.join(".claude")).unwrap();
        fs::create_dir_all(sub.join(".claude")).unwrap();
        fs::create_dir(project.join(".git")).unwrap();
        let write = |at: &Path, text: &str| fs::write(at, text).unwrap();
        let shared = r#"{"permissions":{"deny":["Read(/keys/**)","Read(.env)","Grep"],
            "allow":["Read(~/**)"],"ask":["Read(//etc/**)","Read(~/x)",7]}}"#;
        write(&project.join(".claude/settings.json"), shared);
        write(&project.join(".claude/settings.local.json"), "{ not json");
        let own = r#"{"permissions":{"deny":["Read(/own)"]}}"#;
        write(&sub.join(".claude/settings.local.json"), own);
        let shut = Reach::of(&sub, dir.path()).shut;
        let at = project.to_str().unwrap().replace("re[p]o", r"re\[p\]o");
        let expected = [
            format!("Read(/{at}/sub/own)"),
            format!("Read(/{at}/keys/**)"),
            "Read(.env)".into(),
            "Grep".into(),
            "Read(//etc/**)".into(),
            "Read(~/x)".into(),
        ];
        assert_eq!(shut, expected);
        assert!(Reach::of(dir.path(), dir.path()).shut.is_empty());
    }
}
