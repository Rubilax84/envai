//! Resolves which Claude profiles a recall may read, and the addresses of
//! their transcripts (`claude_scope` lists the transcripts themselves).
//! Account boundary: only Claude profiles whose `.claude.json` email equals
//! the calling profile's email are ever searched; a profile with an unknown
//! email is searched only when it is the calling profile itself. A terminal
//! whose `CLAUDE_CONFIG_DIR` names a directory speaks for that directory,
//! listed as a profile or not: nothing falls back to the folder's profile.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub use super::address::{Address, address_of, parse_show_address};
use super::entry::Entry;
use super::format::Format;
use crate::core::agent::AgentKind;
use crate::core::claude;
use crate::core::fsutil::expand_home;
use crate::core::paths::Paths;
use crate::core::profile::Profiles;
use crate::core::registry::Registry;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TranscriptRef {
    pub path: PathBuf,
    pub profile: PathBuf,
    pub modified: SystemTime,
    pub address: Address,
    pub format: Format,
}

impl TranscriptRef {
    pub fn read(&self) -> std::io::Result<Vec<Entry>> {
        self.format.read(&self.path)
    }
}

/// All known Claude profile homes (usual, `~/.claude-*`, registered, and envai-made).
pub fn claude_profile_homes(registry: &Registry, paths: &Paths) -> Vec<PathBuf> {
    Profiles::names(registry, paths)
        .list
        .into_iter()
        .filter(|p| p.agent == AgentKind::Claude)
        .map(|p| p.home)
        .collect()
}

/// The Claude profile homes in scope for this call.
pub fn scoped_profiles(
    registry: &Registry,
    paths: &Paths,
    cwd: &Path,
    claude_config_dir: Option<&Path>,
) -> Vec<PathBuf> {
    let claude_homes = claude_profile_homes(registry, paths);
    let claude_profiles: Vec<&PathBuf> = claude_homes.iter().collect();

    let caller = caller_profile(&claude_profiles, registry, paths, cwd, claude_config_dir);
    let Some(caller_email) = claude::account_email(&caller, &paths.home) else {
        return if caller.is_dir() {
            vec![caller]
        } else {
            Vec::new()
        };
    };

    let mut matched: Vec<PathBuf> = claude_profiles
        .into_iter()
        .filter(|home| {
            claude::account_email(home, &paths.home)
                .is_some_and(|email| email.eq_ignore_ascii_case(&caller_email))
        })
        .cloned()
        .collect();
    if !matched.contains(&caller) && caller.is_dir() {
        matched.push(caller);
    }
    matched
}

/// The Claude profile this call speaks for: the one the terminal names,
/// else the folder's.
pub fn caller_profile_of(
    registry: &Registry,
    paths: &Paths,
    cwd: &Path,
    claude_config_dir: Option<&Path>,
) -> PathBuf {
    let claude_homes = claude_profile_homes(registry, paths);
    let claude_profiles: Vec<&PathBuf> = claude_homes.iter().collect();
    caller_profile(&claude_profiles, registry, paths, cwd, claude_config_dir)
}

fn caller_profile(
    claude_profiles: &[&PathBuf],
    registry: &Registry,
    paths: &Paths,
    cwd: &Path,
    claude_config_dir: Option<&Path>,
) -> PathBuf {
    if let Some(dir) = claude_config_dir {
        return config_dir_profile(claude_profiles, dir, &paths.home);
    }
    match registry.place(AgentKind::Claude, cwd, paths) {
        Some(place) => place.profile,
        None => claude::usual_profile(&paths.home),
    }
}

/// The profile `CLAUDE_CONFIG_DIR` names: the known profile it is, else the
/// directory itself, which may hold another account or nothing at all, so
/// it is never taken for the folder's or the usual profile.
fn config_dir_profile(claude_profiles: &[&PathBuf], dir: &Path, home: &Path) -> PathBuf {
    let expanded = expand_home(&dir.to_string_lossy(), home);
    let canonical = fs::canonicalize(&expanded).unwrap_or_else(|_| expanded.clone());
    claude_profiles
        .iter()
        .find(|known| ***known == expanded || ***known == canonical)
        .map_or(canonical, |known| (*known).clone())
}
