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
    /// A link that leads out of the project.
    LinkOut,
    /// Not a file of the project: a part of `.git`, or above it.
    Outside,
}

/// The verdicts on `changes` taken together: a file may stand where the
/// project has a folder, or under what is a file there, only if what is in
/// its way goes with it.
pub fn verdicts(project: &Path, base: &Base, changes: &[&Change]) -> Result<Vec<Verdict>> {
    let blobs = base.blobs(changes.iter().copied())?;
    let each = changes.iter();
    let mut verdicts = each
        .map(|change| verdict(project, &blobs, change))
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

fn verdict(project: &Path, blobs: &Blobs, change: &Change) -> Result<Verdict> {
    if !place::is_inside(&change.path) {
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
        && place::leads_out(&change.path, Path::new(OsStr::from_bytes(blobs.of(after)?)))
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
    let (gone, put): (Vec<_>, Vec<_>) = changes.iter().partition(|one| one.after.is_none());
    let blobs = base.blobs(changes)?;
    let mut done: Vec<PathBuf> = Vec::new();
    for change in gone.into_iter().chain(put) {
        put_one(project, &blobs, change).with_context(|| stopped(&done))?;
        done.push(change.path.clone());
    }
    Ok(())
}

fn put_one(project: &Path, blobs: &Blobs, change: &Change) -> Result<()> {
    match verdict(project, blobs, change)? {
        Verdict::There => Ok(()),
        Verdict::Ready => {
            let content = |held: &Held| {
                Ok::<_, anyhow::Error>(Content {
                    kind: held.kind,
                    bytes: blobs.of(held)?.to_vec(),
                })
            };
            let after = change.after.as_ref().map(content).transpose()?;
            place::write(project, &change.path, after.as_ref())
        }
        Verdict::Differs | Verdict::Refused(_) => {
            bail!("{} changed in the project just now", change.path.display())
        }
    }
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
