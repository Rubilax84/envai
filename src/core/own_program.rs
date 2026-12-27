//! The program a profile's agent runs: the command a person installed, or
//! the Claude envai brought for that profile alone. What a profile holds is
//! for its own Claude: a newer one could change it as its version asks.

use std::ffi::OsString;
use std::path::PathBuf;

use super::install::{self, Installed};
use super::nest::Nest;
use super::paths::Paths;
use super::profile::Profile;
use super::programs;

#[derive(Debug, Clone)]
pub enum OwnProgram {
    /// The agent's own command, where a terminal finds it.
    OnPath,
    /// The one envai installed for the profile.
    Brought(Box<(Nest, Installed)>),
}

impl OwnProgram {
    pub fn of(profile: &Profile, paths: &Paths) -> Self {
        let record = profile.record.as_ref();
        let installed = record.and_then(|record| record.installed.clone());
        match profile.nest(&paths.home, paths).zip(installed) {
            Some(brought) => Self::Brought(Box::new(brought)),
            None => Self::OnPath,
        }
    }

    /// Where it is, to start: `command` on `path` (the `PATH` variable), or
    /// the one envai brought while it is still the one that was installed
    /// and no commit could have put it, or its profile, there.
    pub fn to_start(&self, command: &str, path: Option<OsString>) -> Option<PathBuf> {
        match self {
            Self::OnPath => programs::find(command, path, &[]),
            Self::Brought(brought) => {
                let (nest, installed) = &**brought;
                nest.refuse_if_tracked().ok()?;
                install::verify(nest, installed).ok()?;
                Some(nest.binary())
            }
        }
    }
}
