//! Whether the Claude in a copy is kept from the project the copy is of:
//! asked before a sealed copy is made, and of the copy before every start in
//! it. Only files are asked about. A program of the person's that serves the
//! project, or another clone of it, is nothing envai could see here.

use std::path::{Path, PathBuf};

use crate::core::config::{Key, NestConfig};
use crate::core::confine::guarantees::{self, Walls};
use crate::core::confine::{Loose, outside, readable};
use crate::core::doors::Doors;
use crate::core::fsutil::real;
use crate::core::git;
use crate::core::nest::Nest;
use crate::core::paths::Paths;

const PROJECT: &str = "your project";

/// What is asked about: a start in the copy, before it or the copy is made.
pub struct Sealing<'a> {
    /// The project the copy is of.
    pub project: &'a Path,
    /// Its nest is on the copy, which need not be there yet.
    pub start: outside::Start<'a>,
    pub doors: &'a Doors,
    pub paths: &'a Paths,
}

/// What leaves the project within reach.
#[derive(Debug, Default)]
pub struct Unsealed {
    pub loose: Vec<Loose>,
    /// The settings of the profile that open it.
    pub by: Vec<Key>,
}

impl Sealing<'_> {
    /// All that a wholly strict start asks, whether or not the profile is
    /// strict, and that no folder the walls leave open touches the project.
    pub fn unsealed(&self) -> Unsealed {
        let start = &self.start;
        let walls = Walls::around(start.nest, start.config, start.project, start.args);
        let mut loose = guarantees::loose(walls.as_ref(), self.doors);
        loose.extend(outside::loose(start));
        let of_project = |why| Loose { what: PROJECT, why };
        loose.extend(elsewhere(self.project).map(of_project));
        let given = given(start.config).into_iter();
        let opened: Vec<_> = given
            .filter_map(|(key, dir)| Some((key, dir, touching(&real(dir), self.project)?)))
            .collect();
        loose.extend(opened.iter().map(|(key, dir, lies)| {
            let (key, dir) = (key.name(), dir.display());
            of_project(format!("{key} opens {dir}, which {lies}"))
        }));
        let always = always_open(start.nest, start.config, self.paths).into_iter();
        let inside = always.filter(|dir| real(dir).starts_with(self.project));
        loose.extend(inside.map(|dir| {
            let dir = dir.display();
            of_project(format!("the walls leave {dir} open, which lies in it"))
        }));
        let mut by: Vec<Key> = opened.into_iter().map(|(key, ..)| key).collect();
        by.dedup();
        Unsealed { loose, by }
    }
}

/// The folders the profile's settings give Claude. That the project in one
/// stays shut would rest on a single rule for Claude's own tools, so a sealed
/// copy has none that holds the project either.
fn given(config: &NestConfig) -> Vec<(Key, &Path)> {
    let named = |key, dirs| {
        let dirs: &[PathBuf] = dirs;
        dirs.iter().map(move |dir| (key, dir.as_path()))
    };
    let base = named(Key::Base, config.base.as_slice());
    let read = named(Key::AllowRead, &config.allow_read);
    let edit = named(Key::AllowEdit, &config.allow_edit);
    base.chain(read).chain(edit).collect()
}

/// What is open besides, whatever is set: the copy itself, what builds read,
/// and the profile, where Claude itself reads and writes. Of these what is
/// shut by its own path stays shut, as the logins among the toolchains do; so
/// only one that lies in the project opens some of it.
fn always_open(nest: &Nest, config: &NestConfig, paths: &Paths) -> Vec<PathBuf> {
    let mut open = readable(nest, config, paths);
    open.push(nest.profile());
    open.retain(|dir| given(config).iter().all(|(_, given)| given != dir));
    open
}

/// How the open `dir` lies to the project, where one is in the other.
fn touching(dir: &Path, project: &Path) -> Option<&'static str> {
    match (project.starts_with(dir), dir.starts_with(project)) {
        (true, _) => Some("holds it"),
        (_, true) => Some("lies in it"),
        _ => None,
    }
}

/// Why what is shut by the project's path is not all of it.
fn elsewhere(project: &Path) -> Option<String> {
    let at = project.display();
    if real(project) != project || !project.is_dir() {
        return Some(format!("it is no longer at {at}"));
    }
    git::is_kept_elsewhere(project).then(|| {
        format!("{at} is a linked worktree or a submodule: its commits are kept in another folder")
    })
}

#[cfg(test)]
mod tests;
