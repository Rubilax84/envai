//! What was moved out of a profile and not told of at a start there yet: the
//! next one says so, once. Of what was moved its place is kept and a hash of
//! its id, no word of what was found in it. A start reads this one small
//! file and no more.

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::core::scan::{path_key, path_of, sha256, store};

const UNTOLD: &str = "watch-untold.json";
const LOCK: &str = "watch-untold.lock";
/// The most kept, the oldest going first.
const MOST: usize = 100;
/// How long a change waits for another to end: each is one small file read
/// and written. A start waits no longer than a person would not notice.
const WAIT: Duration = Duration::from_secs(5);
const WAIT_AT_START: Duration = Duration::from_millis(200);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Untold {
    /// The SHA-256 of the id it is in the quarantine by.
    moved: String,
    unit: String,
    profile: String,
}

/// What was moved under `id`, and each profile it is gone from.
pub struct Gone<'a> {
    pub id: &'a str,
    pub unit: &'a Path,
    pub profiles: Vec<&'a Path>,
}

fn load(config_dir: &Path) -> Vec<Untold> {
    store::load(config_dir, UNTOLD)
}

/// The store as `change` leaves it, nobody else changing it meanwhile.
fn update(config_dir: &Path, most: Duration, change: impl FnOnce(&mut Vec<Untold>)) -> Result<()> {
    let held = store::lock(config_dir, LOCK, most)?;
    let _held = held.context("another envai is changing what a start tells of")?;
    let before = load(config_dir);
    let mut all = before.clone();
    change(&mut all);
    let over = all.len().saturating_sub(MOST);
    all.drain(..over);
    match all == before {
        true => Ok(()),
        false => store::save(config_dir, UNTOLD, &all),
    }
}

/// Each of `gone` to be told of. One moved from the same place again takes
/// the place of the one before.
pub fn add(config_dir: &Path, gone: &[Gone]) -> Result<()> {
    let each = gone.iter().flat_map(|gone| {
        gone.profiles.iter().map(|profile| Untold {
            moved: sha256(gone.id.as_bytes()),
            unit: path_key(gone.unit).into_owned(),
            profile: path_key(profile).into_owned(),
        })
    });
    let new: Vec<Untold> = each.collect();
    if new.is_empty() {
        return Ok(());
    }
    update(config_dir, WAIT, |all| {
        let again = |it: &Untold| {
            let same = |new: &Untold| (&new.unit, &new.profile) == (&it.unit, &it.profile);
            new.iter().any(same)
        };
        all.retain(|it| !again(it));
        all.extend(new.iter().cloned());
    })
}

/// What was moved out of `profile` since it was last told of there; told of
/// from now on. Where that cannot be kept it is told of again: no harm.
pub fn take(config_dir: &Path, profile: &Path) -> Vec<PathBuf> {
    let all = load(config_dir);
    if all.is_empty() {
        return Vec::new();
    }
    let real = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.into());
    let here = real(profile);
    let is_here = |it: &Untold| path_of(&it.profile).is_some_and(|path| real(&path) == here);
    let told: Vec<Untold> = all.into_iter().filter(is_here).collect();
    if !told.is_empty() {
        let _ = update(config_dir, WAIT_AT_START, |all| {
            all.retain(|it| !told.contains(it));
        });
    }
    told.iter().filter_map(|it| path_of(&it.unit)).collect()
}

/// Nothing more is told of what was moved under `id`: it is no longer in the
/// quarantine.
pub fn left(config_dir: &Path, id: &str) -> Result<()> {
    let id = sha256(id.as_bytes());
    if !load(config_dir).iter().any(|it| it.moved == id) {
        return Ok(());
    }
    update(config_dir, WAIT, |all| all.retain(|it| it.moved != id))
}

#[cfg(test)]
mod tests;
