//! The files of a project that run by themselves once somebody runs its
//! tests, a build or an install, or only enters the folder: so a text that
//! turned an agent, or a commit of a stranger's, can leave a command there
//! for the person to run later. envai does not judge them. It keeps what
//! each held at the last start and tells which are new or changed since:
//! "seen before" is all that is kept, never that a file is safe.
//!
//! A file is known by its project, its path there and the SHA-256 of the
//! part that runs, so the same bytes under another name are new. Nothing of
//! it leaves the computer.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::Result;

use super::trust::{path_key, path_of};
use super::{read, store};
use crate::core::git::{Listed, Short};
use crate::core::plain_file;

mod part;

/// Far more than a lockfile has.
const LARGEST: u64 = 32 * 1024 * 1024;
/// What each file held when a start last told of it: project, then path.
const FILE: &str = "autorun.json";
/// Kept for a file that cannot be read: not a SHA-256, so it is told when
/// it can be again.
const UNREAD: &str = "unread";

/// What starts the commands of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Role {
    Tests,
    Builds,
    Installs,
    Commits,
    EnteringFolder,
    Pipelines,
    /// Holds no command: where the packages that run come from.
    Sources,
}

/// The files told, as git is asked for them; of a path with folders the
/// last part may be `*` and an ending.
const FILES: [(&str, Role); 37] = [
    ("conftest.py", Role::Tests),
    ("pytest.ini", Role::Tests),
    ("tox.ini", Role::Tests),
    ("noxfile.py", Role::Tests),
    ("jest.config.*", Role::Tests),
    ("vitest.config.*", Role::Tests),
    ("playwright.config.*", Role::Tests),
    ("Makefile", Role::Builds),
    ("GNUmakefile", Role::Builds),
    ("justfile", Role::Builds),
    ("Taskfile.yml", Role::Builds),
    ("Rakefile", Role::Builds),
    ("build.rs", Role::Builds),
    ("vite.config.*", Role::Builds),
    ("build.gradle", Role::Builds),
    ("build.gradle.kts", Role::Builds),
    (".cargo/config.toml", Role::Builds),
    (".cargo/config", Role::Builds),
    ("package.json", Role::Installs),
    ("pyproject.toml", Role::Installs),
    ("setup.py", Role::Installs),
    ("setup.cfg", Role::Installs),
    (".npmrc", Role::Installs),
    (".pre-commit-config.yaml", Role::Commits),
    ("lefthook.yml", Role::Commits),
    (".husky/*", Role::Commits),
    (".envrc", Role::EnteringFolder),
    ("mise.toml", Role::EnteringFolder),
    (".github/workflows/*", Role::Pipelines),
    (".gitlab-ci.yml", Role::Pipelines),
    ("package-lock.json", Role::Sources),
    ("yarn.lock", Role::Sources),
    ("pnpm-lock.yaml", Role::Sources),
    ("Cargo.lock", Role::Sources),
    ("poetry.lock", Role::Sources),
    ("uv.lock", Role::Sources),
    ("Gemfile.lock", Role::Sources),
];

/// What starts the commands of the file at `path`, if it is one told. Case
/// is let go: on a Mac `Package.json` is what npm reads.
pub fn role_of(path: &Path) -> Option<Role> {
    let path = path.to_string_lossy().to_lowercase();
    let is = |pattern: &str| {
        let pattern = pattern.to_lowercase();
        let Some((before, after)) = pattern.split_once('*') else {
            return path == pattern || path.ends_with(&format!("/{pattern}"));
        };
        let starts = path.rfind(&format!("/{before}")).map(|at| at + 1);
        let starts = starts.or_else(|| path.starts_with(before).then_some(0));
        // As git's `*`, it stands for no `/`.
        starts.is_some_and(|at| {
            let rest = &path[at + before.len()..];
            rest.ends_with(after) && !rest.contains('/')
        })
    };
    FILES
        .iter()
        .find(|(pattern, _)| is(pattern))
        .map(|(_, role)| *role)
}

type Digests = BTreeMap<String, String>;

/// The files of one project as they are now.
#[derive(Debug)]
pub struct Now {
    project: String,
    files: Digests,
    /// Why not all of them were found.
    pub short: Option<Short>,
}

/// A file told: where it is in the project and what starts it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Told {
    pub file: PathBuf,
    pub role: Role,
    /// Not there at the last start, or not told then.
    pub is_new: bool,
}

/// How they stand to what was kept.
#[derive(Debug, PartialEq, Eq)]
pub enum Since {
    /// Nothing was kept of this project, so nothing is known of them.
    Unknown {
        files: usize,
    },
    Changed(Vec<Told>),
}

/// The files of `project` that run by themselves, as `listed` names those
/// git knows, and those of the folder itself that git ignores.
pub fn now(project: &Path, listed: impl FnOnce(&[&str]) -> Listed) -> Now {
    let names: Vec<&str> = FILES.iter().map(|(name, _)| *name).collect();
    let listed = listed(&names);
    let plain = names.iter().filter(|name| !name.contains('*'));
    let ignored = plain.map(|name| project.join(name));
    let ignored = ignored.filter(|file| file.symlink_metadata().is_ok());
    let mut files = Digests::new();
    for file in listed.paths.into_iter().chain(ignored) {
        let Ok(inside) = file.strip_prefix(project) else {
            continue;
        };
        let Some(role) = role_of(inside) else {
            continue;
        };
        let key = path_key(inside).into_owned();
        files.entry(key).or_insert_with(|| digest(&file, role));
    }
    Now {
        project: path_key(project).into_owned(),
        files,
        short: listed.short,
    }
}

fn digest(file: &Path, role: Role) -> String {
    match plain_file::bytes_up_to(file, LARGEST) {
        Ok(bytes) => read::sha256(&part::that_runs(file, role, &bytes)),
        Err(_) => UNREAD.into(),
    }
}

impl Now {
    pub fn since(&self, config_dir: &Path) -> Since {
        let mut kept: BTreeMap<String, Digests> = store::load(config_dir, FILE);
        let Some(kept) = kept.remove(&self.project) else {
            let files = self.files.len();
            return Since::Unknown { files };
        };
        let changed = self.files.iter().filter(|(file, is)| {
            let was = kept.get(*file);
            was != Some(is)
        });
        let told = changed.filter_map(|(file, _)| {
            let is_new = !kept.contains_key(file);
            let file = path_of(file)?;
            let role = role_of(&file)?;
            Some(Told { file, role, is_new })
        });
        Since::Changed(told.collect())
    }

    /// Kept as told now. What was not listed this time is kept as it was;
    /// what is gone is forgotten, and so are projects that are gone.
    pub fn keep(self, config_dir: &Path) -> Result<()> {
        let mut all: BTreeMap<String, Digests> = store::load(config_dir, FILE);
        let was = all.get(&self.project);
        let mut files = match (&self.short, was) {
            (Some(_), Some(was)) => was.clone(),
            _ => Digests::new(),
        };
        files.extend(self.files);
        if was == Some(&files) {
            return Ok(());
        }
        all.retain(|project, _| path_of(project).is_some_and(|dir| dir.is_dir()));
        all.insert(self.project, files);
        store::save(config_dir, FILE, &all)
    }
}

#[cfg(test)]
mod tests;
