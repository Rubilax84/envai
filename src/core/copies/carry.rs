//! The files of a project put into a new copy of it, as they are now.

use std::collections::HashSet;
use std::fs;
use std::os::unix::fs::{MetadataExt, symlink};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use super::place;
use crate::core::text::printable;

/// What could not go into a copy.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Left {
    /// Repositories of their own inside the project.
    pub repositories: Vec<PathBuf>,
}

/// Copies `files` of `project` into `work`: which went, and what was left.
/// One deleted since its commit, or no longer there in any other way, is not
/// copied: the copy is the project as it is now. The disk of the copy may
/// take for one name what the project's tells apart (`a` and `A`, two ways
/// to write `é`): nothing is written through or over what went before.
pub(super) fn carried(
    project: &Path,
    work: &Path,
    files: &[PathBuf],
) -> Result<(Vec<PathBuf>, Left)> {
    let mut went = Vec::new();
    let mut left = Left::default();
    let mut carried = HashSet::new();
    for file in files {
        if place::is_led_out(project, file) {
            continue;
        }
        let from = project.join(file);
        let Ok(found) = from.symlink_metadata() else {
            continue;
        };
        if found.is_dir() {
            left.repositories.push(file.clone());
            continue;
        }
        if !found.is_symlink() && !found.is_file() {
            continue;
        }
        let to = work.join(file);
        let cannot = || format!("cannot copy {}", from.display());
        let is_new = carried.insert((found.dev(), found.ino()));
        let is_there = to.symlink_metadata().is_ok();
        if place::is_led_out(work, file) || (is_there && is_new) {
            bail!(
                "{} goes by the name of another file of the project on the disk the copies are on",
                printable(&file.to_string_lossy())
            )
        }
        // Two names of one file in the project too: it went already.
        if !is_there {
            if let Some(dir) = to.parent() {
                fs::create_dir_all(dir).with_context(cannot)?;
            }
            if found.is_symlink() {
                let leads = fs::read_link(&from).with_context(cannot)?;
                symlink(leads, &to).with_context(cannot)?;
            } else {
                // On a Mac's disk the bytes are shared until one side is
                // written.
                fs::copy(&from, &to).with_context(cannot)?;
            }
        }
        went.push(file.clone());
    }
    Ok((went, left))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A project and a copy, each with room, and a file of the person's.
    fn places() -> (tempfile::TempDir, [PathBuf; 3]) {
        let dir = tempfile::tempdir().unwrap();
        let places = ["project", "work", "elsewhere"].map(|name| dir.path().join(name));
        places.iter().for_each(|dir| fs::create_dir(dir).unwrap());
        fs::write(places[2].join("kept"), "the person's").unwrap();
        (dir, places)
    }

    /// Made in the copy beforehand as an earlier file of the list would have
    /// been, under what its disk takes for the same name.
    #[test]
    fn nothing_goes_through_or_over_what_went_before() {
        let (_dir, [project, work, elsewhere]) = places();
        fs::create_dir(project.join("a")).unwrap();
        for file in ["a/new", "b", "c"] {
            fs::write(project.join(file), "of the project").unwrap();
        }
        symlink("b", project.join("d")).unwrap();
        symlink(&elsewhere, work.join("a")).unwrap();
        symlink(elsewhere.join("kept"), work.join("b")).unwrap();
        fs::write(work.join("c"), "went before").unwrap();
        fs::write(work.join("d"), "went before").unwrap();
        for file in ["a/new", "b", "c", "d"] {
            let error = carried(&project, &work, &[file.into()]).unwrap_err();
            let error = error.to_string();
            assert!(
                error.starts_with(file) && error.contains("another"),
                "{error}"
            );
        }
        assert!(!elsewhere.join("new").exists());
        let kept = fs::read_to_string(elsewhere.join("kept")).unwrap();
        assert_eq!(kept, "the person's");
        for file in ["c", "d"] {
            let kept = fs::read_to_string(work.join(file)).unwrap();
            assert_eq!(kept, "went before", "{file}");
        }
    }

    #[test]
    fn two_names_of_one_file_of_the_project_both_go() {
        let (_dir, [project, work, _]) = places();
        fs::write(project.join("a"), "one").unwrap();
        fs::hard_link(project.join("a"), project.join("hard")).unwrap();
        symlink("a", project.join("link")).unwrap();
        let files: Vec<PathBuf> = ["a", "a", "hard", "link", "link"].map(Into::into).into();
        let (went, left) = carried(&project, &work, &files).unwrap();
        assert_eq!((went, left), (files, Left::default()));
        for file in ["a", "hard", "link"] {
            assert_eq!(fs::read_to_string(work.join(file)).unwrap(), "one");
        }
        assert!(work.join("link").is_symlink());
    }

    #[test]
    fn what_is_no_file_is_not_copied() {
        let (_dir, [project, work, _]) = places();
        fs::create_dir(project.join("own")).unwrap();
        let _socket = std::os::unix::net::UnixListener::bind(project.join("s")).unwrap();
        let files: Vec<PathBuf> = ["own", "s", "gone"].map(Into::into).into();
        let (went, left) = carried(&project, &work, &files).unwrap();
        assert_eq!(went, Vec::<PathBuf>::new());
        assert_eq!(left.repositories, [PathBuf::from("own")]);
        assert_eq!(fs::read_dir(&work).unwrap().count(), 0);
    }
}
