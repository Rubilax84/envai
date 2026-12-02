//! The envai on disk, which an upgrade in another terminal may have put in
//! the place of the one that runs.

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::release::Version;
use super::upgrade::version_of;

/// What tells one file from the next one put in its place.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Stamp {
    real: PathBuf,
    inode: u64,
    modified: SystemTime,
}

pub struct Installed {
    program: PathBuf,
    running: Version,
    seen: Option<Stamp>,
    other: Option<Version>,
}

impl Installed {
    /// `program` is the name it was started by, whatever it leads to.
    pub fn at(program: PathBuf, running: Version) -> Self {
        let seen = stamp_of(&program);
        Self {
            program,
            running,
            seen,
            other: None,
        }
    }

    /// Another envai than the one that runs, once one is there. A look costs
    /// a glance at the file; the program is asked only when it changed.
    pub fn look(&mut self) -> Option<&Version> {
        let now = stamp_of(&self.program)?;
        if self.seen.as_ref() != Some(&now) {
            let said = version_of(&now.real).ok().flatten();
            self.other = said.filter(|said| *said != self.running);
            self.seen = Some(now);
        }
        self.other.as_ref()
    }
}

fn stamp_of(program: &Path) -> Option<Stamp> {
    let real = program.canonicalize().ok()?;
    let meta = fs::metadata(&real).ok()?;
    Some(Stamp {
        inode: meta.ino(),
        modified: meta.modified().ok()?,
        real,
    })
}
