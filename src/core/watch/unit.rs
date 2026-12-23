//! The smallest thing a danger is dealt with as: a skill's folder, a
//! plugin's version, one command, agent or rule file, moved away; a file an
//! agent's setup rests on (its CLAUDE.md, its settings) only told of. A unit
//! is never moved through a link, nor where its real path lies outside the
//! folder it belongs in: that would move what lies elsewhere.

use std::fs;
use std::path::{Path, PathBuf};

use crate::core::scan::{Place, escaped};

/// How deep a folder is looked into.
const DEPTH: usize = 8;

/// Why a unit may not be moved; the second after the folder that is a link.
pub(super) const OUTSIDE: &str = "its real path lies outside the profile";
pub(super) const ABOVE_IS_LINK: &str = "above it is a link";

/// Where a danger was found, as it is dealt with.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Unit {
    /// Moved away, by the name it has in its place (a link is a link); it
    /// must stay inside `within` (see `movable`).
    Move { unit: PathBuf, within: PathBuf },
    /// Told of only.
    Tell(PathBuf),
    /// Would be moved, but cannot be safely, and why: told of only.
    Held(PathBuf, String),
}

/// A unit of a folder, as found: its real path, its name, whether its
/// folder holds skills, and the folder it must stay inside.
struct Candidate {
    real: PathBuf,
    path: PathBuf,
    skills: bool,
    within: PathBuf,
}

/// What each place holds, by real path, to find the unit of a file in.
pub struct Units {
    files: Vec<(PathBuf, PathBuf)>,
    moved: Vec<Candidate>,
}

impl Units {
    /// The places of `profile`; one that lies outside it (a home folder's
    /// own skills) must stay inside `home`.
    pub fn of(places: &[Place], profile: &Path, home: &Path) -> Self {
        let mut files = Vec::new();
        let mut moved = Vec::new();
        for place in places {
            match place {
                Place::File(path) => files.extend(real(path).map(|real| (real, path.clone()))),
                Place::Tree(tree) => {
                    let depth = depth_of(tree);
                    let skills = depth == Some(1);
                    let within = match tree.starts_with(profile) {
                        true => profile,
                        false => home,
                    };
                    let found = candidates(tree, depth, 1).into_iter();
                    moved.extend(found.filter_map(|path| {
                        Some(Candidate {
                            real: real(&path)?,
                            path,
                            skills,
                            within: within.to_path_buf(),
                        })
                    }));
                }
            }
        }
        Self { files, moved }
    }

    /// The unit of `file`, by its real path.
    pub fn unit(&self, file: &Path) -> Unit {
        if let Some((_, path)) = self.files.iter().find(|(real, _)| real == file) {
            return Unit::Tell(path.clone());
        }
        let holds = |found: &&Candidate| file == found.real || file.starts_with(&found.real);
        let Some(found) = self.moved.iter().find(holds) else {
            return Unit::Tell(file.into());
        };
        let unit = match found.skills {
            true => skill(file, &found.real, &found.path),
            false => found.path.clone(),
        };
        match movable(&found.within, &unit) {
            Ok(()) => Unit::Move {
                unit,
                within: found.within.clone(),
            },
            Err(why) => Unit::Held(unit, why),
        }
    }
}

/// Whether `unit` may be moved: it lies inside `within` by name, no folder
/// between the two is a link, and its real path lies inside `within`'s.
/// Checked again just before it is moved.
pub fn movable(within: &Path, unit: &Path) -> Result<(), String> {
    let Ok(below) = unit.strip_prefix(within) else {
        return Err(OUTSIDE.into());
    };
    let parts: Vec<_> = below.components().collect();
    if parts.is_empty() {
        return Err(OUTSIDE.into());
    }
    let mut dir = within.to_path_buf();
    for part in &parts[..parts.len() - 1] {
        dir.push(part);
        let linked =
            fs::symlink_metadata(&dir).map_or(true, |found| found.file_type().is_symlink());
        if linked {
            let name = escaped(&part.as_os_str().to_string_lossy());
            return Err(format!("the folder {name} {ABOVE_IS_LINK}"));
        }
    }
    match real(within).zip(real(unit)) {
        Some((within, unit)) if unit.starts_with(&within) => Ok(()),
        _ => Err(OUTSIDE.into()),
    }
}

/// In a folder of the skills, the skill `file` is part of: the nearest
/// folder above it with a SKILL.md, where one lies inside `unit` (a folder
/// may hold several, as one synced from elsewhere does); else `unit`.
fn skill(file: &Path, real: &Path, unit: &Path) -> PathBuf {
    let inside = file
        .ancestors()
        .skip(1)
        .take_while(|dir| *dir != real && dir.starts_with(real));
    let found = inside
        .into_iter()
        .find(|dir| dir.join("SKILL.md").is_file());
    match found.and_then(|dir| dir.strip_prefix(real).ok()) {
        Some(below) => unit.join(below),
        None => unit.to_path_buf(),
    }
}

/// How deep a unit lies in `tree`: a skill is a folder of the skills, a
/// plugin a version of `<marketplace>/<plugin>`; elsewhere each file is one.
fn depth_of(tree: &Path) -> Option<usize> {
    match tree {
        _ if tree.ends_with("plugins/cache") => Some(3),
        _ if tree.file_name().is_some_and(|name| name == "skills") => Some(1),
        _ => None,
    }
}

/// The units in `dir`, at `level`: a folder above their depth is looked
/// into, never through a link; whatever else is there is a unit.
fn candidates(dir: &Path, depth: Option<usize>, level: usize) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
        match (folder, depth) {
            (true, Some(depth)) if level < depth => {
                found.extend(candidates(&path, Some(depth), level + 1))
            }
            (true, None) if level <= DEPTH => found.extend(candidates(&path, None, level + 1)),
            (true, None) => {}
            _ => found.push(path),
        }
    }
    found
}

fn real(path: &Path) -> Option<PathBuf> {
    fs::canonicalize(path).ok()
}
