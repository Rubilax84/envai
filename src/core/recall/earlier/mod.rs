//! What a walled Claude is given of the folder's earlier sessions. The walls
//! shut every transcript and recall's cache to it, so envai, which stands
//! outside, writes masked copies before it starts (`keep`, one `copy` a
//! session) into a place of the folder's own, open to the session for
//! reading and to nothing it runs for writing. Only where the person said so
//! (`allow-recall`): a session held without the walls may have told what one
//! inside them cannot read.

mod copy;
mod keep;

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use anyhow::Result;
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::events::STARTS;
use crate::core::paths::Paths;
pub use keep::{forget, keep};

/// In the recall cache folder: a folder for each place sessions start in.
pub(super) const DIR_NAME: &str = "earlier";
/// What a session's hooks are told by: where its copies are, or nothing
/// where it has walls and no copies. Not set without walls.
pub const VAR: &str = "ENVAI_EARLIER_SESSIONS";
/// How a copy is written; another way goes to another place.
const FORMAT: u8 = 1;

/// Where the copies for the sessions of `root` in `profile` are kept.
pub fn place(paths: &Paths, root: &Path, profile: &Path) -> PathBuf {
    let mut hash = Sha256::new();
    for path in [root, profile] {
        hash.update(path.as_os_str().as_encoded_bytes());
        hash.update([0]);
    }
    hash.update([FORMAT]);
    let name = hex::encode(&hash.finalize()[..8]);
    all(paths).join(name)
}

fn all(paths: &Paths) -> PathBuf {
    paths.recall_cache_dir().join(DIR_NAME)
}

/// The hook that tells a session where its copies are, for the settings of
/// one start: recall's own may not be on in the profile. Where it is, Claude
/// runs the same command once.
pub fn hook(program: &str) -> Result<Value> {
    Ok(serde_json::from_str(&STARTS.with("{}", program)?)?)
}

/// How far a session reaches earlier ones.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reach {
    /// No walls: `envai recall` answers.
    Live,
    /// Walls, and the copies here.
    Copies(PathBuf),
    /// Walls alone.
    Nothing,
}

impl Reach {
    /// By what `VAR` says. A project's settings can set a variable too: a
    /// place that is none of envai's copies is not passed on.
    pub fn of(said: Option<&OsStr>, paths: &Paths) -> Self {
        let Some(said) = said else {
            return Reach::Live;
        };
        let place = PathBuf::from(said);
        let ours = place.parent() == Some(&all(paths)) && place.is_dir();
        match ours {
            true => Reach::Copies(place),
            false => Reach::Nothing,
        }
    }
}

#[cfg(test)]
mod tests;
