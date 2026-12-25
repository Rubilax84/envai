//! Taking what changed in a copy into the project: each file only where the
//! project still holds what the copy was made from, so nothing the person
//! did meanwhile is written over.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use super::base::{Base, Blobs, Change, Held, Kind};
use super::place::{self, Content};
use crate::core::project_path::is_inside;

/// What is to be done with one change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// The project holds what the copy was made from.
    Ready,
    /// The project holds it already.
    There,
    /// The project changed there as well.
    Differs,
    Refused(Why),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// A repository inside the copy: its files are not known.
    Repository,
    /// A link that leads out of the project, or through another link, which
    /// may.
    LinkOut,
    /// Not a file of the project: a part of `.git`, or above it.
    Outside,
}

/// What changes are looked at against.
struct Ground<'a> {
    project: &'a Path,
    blobs: Blobs,
    /// Where the changes put a link. In small letters: on most Macs a name
    /// in others is the same file.
    links: HashSet<String>,
}

/// The verdicts on `changes` taken together: a file may stand where the
/// project has a folder, or under what is a file there, only if what is in
/// its way goes with it.
pub fn verdicts(project: &Path, base: &Base, changes: &[&Change]) -> Result<Vec<Verdict>> {
    let ground = Ground::of(project, base, changes)?;
    let each = changes.iter();
    let mut verdicts = each
        .map(|change| ground.verdict(change))
        .collect::<Result<Vec<_>>>()?;
    let goes: HashSet<&Path> = changes
        .iter()
        .zip(&verdicts)
        .filter(|(change, verdict)| change.after.is_none() && **verdict == Verdict::Ready)
        .map(|(change, _)| change.path.as_path())
        .collect();
    let goes = |path: &Path| goes.contains(path);
    for (change, verdict) in changes.iter().zip(&mut verdicts) {
        let path = &change.path;
        *verdict = match *verdict {
            Verdict::Ready if place::led_out_at(project, path).is_some_and(|at| !goes(at)) => {
                Verdict::Differs
            }
            Verdict::Differs if place::is_folder_of(project, path, &goes) => Verdict::Ready,
            held => held,
        }
    }
    Ok(verdicts)
}

impl<'a> Ground<'a> {
    fn of(project: &'a Path, base: &Base, changes: &[&Change]) -> Result<Self> {
        let is_link = |one: &&&Change| {
            let after = one.after.as_ref();
            after.is_some_and(|after| after.kind == Kind::Link)
        };
        let links = changes.iter().filter(is_link);
        Ok(Self {
            project,
            blobs: base.blobs(changes.iter().copied())?,
            links: links.map(|one| folded(&one.path)).collect(),
        })
    }

    fn verdict(&self, change: &Change) -> Result<Verdict> {
        let (project, blobs) = (self.project, &self.blobs);
        if !is_inside(&change.path) {
            return Ok(Verdict::Refused(Why::Outside));
        }
        let of_repository = |held: &Option<Held>| {
            held.as_ref()
                .is_some_and(|held| held.kind == Kind::Repository)
        };
        if of_repository(&change.before) || of_repository(&change.after) {
            return Ok(Verdict::Refused(Why::Repository));
        }
        if let Some(after) = &change.after
            && after.kind == Kind::Link
            && place::leads_out(
                &change.path,
                Path::new(OsStr::from_bytes(blobs.of(after)?)),
                |at| self.is_link(at),
            )
        {
            return Ok(Verdict::Refused(Why::LinkOut));
        }
        // A folder, where the copy has a file: the project went its own way.
        let Ok(here) = place::read(project, &change.path) else {
            return Ok(Verdict::Differs);
        };
        Ok(if is_as(here.as_ref(), change.after.as_ref(), blobs)? {
            Verdict::There
        } else if is_as(here.as_ref(), change.before.as_ref(), blobs)? {
            Verdict::Ready
        } else {
            Verdict::Differs
        })
    }

    /// Whether `at` is a link, in the project or once the changes are in it.
    fn is_link(&self, at: &Path) -> bool {
        self.links.contains(&folded(at)) || self.project.join(at).is_symlink()
    }
}

fn folded(path: &Path) -> String {
    path.to_string_lossy().to_lowercase()
}

fn is_as(here: Option<&Content>, held: Option<&Held>, blobs: &Blobs) -> Result<bool> {
    Ok(match (here, held) {
        (None, None) => true,
        (Some(here), Some(held)) => here.kind == held.kind && here.bytes == blobs.of(held)?,
        _ => false,
    })
}

/// Puts `changes` into the project: those that take a file away first, as a
/// folder may stand where a file was. Each is looked at again right before,
/// for a file the person saved since. An error names what was put before it.
pub fn take(project: &Path, base: &Base, changes: &[Change]) -> Result<()> {
    take_noting(project, base, changes, &|_| {})
}

/// `take`, with `looked` run for each change once it was looked at and is
/// not written yet, for a test to act in that moment.
fn take_noting(
    project: &Path,
    base: &Base,
    changes: &[Change],
    looked: &dyn Fn(&Path),
) -> Result<()> {
    let all: Vec<&Change> = changes.iter().collect();
    let ground = Ground::of(project, base, &all)?;
    let (gone, put): (Vec<_>, Vec<_>) = changes.iter().partition(|one| one.after.is_none());
    let mut done: Vec<PathBuf> = Vec::new();
    for change in gone.into_iter().chain(put) {
        if put_one(&ground, change, looked).with_context(|| stopped(&done))? {
            done.push(change.path.clone());
        }
    }
    Ok(())
}

/// Whether anything was written: the project may have held it already.
fn put_one(ground: &Ground, change: &Change, looked: &dyn Fn(&Path)) -> Result<bool> {
    let changed = || format!("{} changed in the project just now", change.path.display());
    match ground.verdict(change)? {
        Verdict::There => return Ok(false),
        Verdict::Ready => {}
        Verdict::Differs | Verdict::Refused(_) => bail!(changed()),
    }
    let content = |held: &Held| {
        Ok::<_, anyhow::Error>(Content {
            kind: held.kind,
            bytes: ground.blobs.of(held)?.to_vec(),
        })
    };
    let after = change.after.as_ref().map(content).transpose()?;
    let still_ready = || match ground.verdict(change)? {
        Verdict::Ready => Ok(()),
        _ => bail!(changed()),
    };
    looked(&change.path);
    place::write(ground.project, &change.path, after.as_ref(), still_ready)?;
    Ok(true)
}

fn stopped(done: &[PathBuf]) -> String {
    match done {
        [] => "nothing was taken".into(),
        done => {
            let names: Vec<_> = done.iter().map(|path| path.display().to_string()).collect();
            format!("stopped after taking {}", names.join(", "))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::core::git;

    /// A store that knows a file `a` as `old`, and a change of it to `new`.
    fn changed(dir: &Path) -> (Base, Change) {
        let work = dir.join("work");
        fs::create_dir(&work).unwrap();
        fs::write(work.join("a"), "old").unwrap();
        let base = Base::at(dir.join("store"), std::env::vars_os());
        fs::create_dir(dir.join("store")).unwrap();
        base.make(&git::ignored_by_person(&work, std::env::vars_os()))
            .unwrap();
        let before = base.first(&work, &["a".into()]).unwrap();
        fs::write(work.join("a"), "new").unwrap();
        let (now, _) = base.now(&work, &before).unwrap();
        let change = base.changes(&before, &now).unwrap().remove(0);
        (base, change)
    }

    #[test]
    fn a_file_saved_while_its_new_text_is_written_is_not_written_over() {
        let dir = tempfile::tempdir().unwrap();
        let (base, change) = changed(dir.path());
        let project = dir.path().join("project");
        fs::create_dir(&project).unwrap();
        fs::write(project.join("a"), "old").unwrap();
        let save = |path: &Path| fs::write(project.join(path), "mine").unwrap();
        let changes = [change];
        let error = take_noting(&project, &base, &changes, &save).unwrap_err();
        let error = format!("{error:#}");
        assert!(error.contains("nothing was taken"), "{error}");
        assert!(error.contains("a changed in the project just now"));
        assert_eq!(fs::read(project.join("a")).unwrap(), b"mine");

        let gone = [Change {
            after: None,
            ..changes[0].clone()
        }];
        fs::write(project.join("a"), "old").unwrap();
        assert!(take_noting(&project, &base, &gone, &save).is_err());
        assert_eq!(fs::read(project.join("a")).unwrap(), b"mine");

        fs::write(project.join("a"), "old").unwrap();
        take(&project, &base, &changes).unwrap();
        assert_eq!(fs::read(project.join("a")).unwrap(), b"new");
    }
}
