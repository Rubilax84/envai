//! Which profiles lose something when it is moved: every one whose agent
//! read it by itself, also through a link, though a run reads what several
//! share in one of them only.

use std::fs;
use std::path::{Path, PathBuf};

use super::sweep::Watched;
use crate::core::scan::Place;

/// Each profile with the real paths its agent reads, as they are before
/// anything is moved.
#[derive(Debug, Default)]
pub struct Readers(Vec<(PathBuf, Vec<PathBuf>)>);

impl Readers {
    pub fn of(watched: &[Watched], home: &Path) -> Self {
        let each = watched.iter().map(|each| {
            let instructions = each.agent.instructions();
            let places = instructions.instructions(&each.profile, home, home);
            (
                each.profile.clone(),
                places.iter().flat_map(reached).collect(),
            )
        });
        Self(each.collect())
    }

    /// The profiles that read `unit`, whether it is still there or not: it
    /// lies in a place of theirs, or a place of theirs leads into it.
    pub fn profiles(&self, unit: &Path) -> Vec<&Path> {
        let named = unit.parent().zip(unit.file_name());
        let real = named.and_then(|(dir, name)| Some(dir.canonicalize().ok()?.join(name)));
        let unit = real.as_deref().unwrap_or(unit);
        let reads = |paths: &[PathBuf]| {
            let mut paths = paths.iter();
            paths.any(|path| unit.starts_with(path) || path.starts_with(unit))
        };
        let each = self.0.iter().filter(|(_, paths)| reads(paths));
        each.map(|(profile, _)| profile.as_path()).collect()
    }
}

/// The real path of `place`, and in a folder of what each link in it leads
/// to: a skill shared by several agents is often a link in the others.
fn reached(place: &Place) -> Vec<PathBuf> {
    let (path, linked) = match place {
        Place::File(path) => (path, Vec::new()),
        Place::Tree(path) => (path, links_in(path)),
    };
    let real = path.canonicalize().ok();
    real.into_iter().chain(linked).collect()
}

fn links_in(dir: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(dir).into_iter().flatten().flatten();
    let links = entries.filter(|it| it.file_type().is_ok_and(|kind| kind.is_symlink()));
    links
        .filter_map(|it| it.path().canonicalize().ok())
        .collect()
}

#[cfg(test)]
mod tests;
