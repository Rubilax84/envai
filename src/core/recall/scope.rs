//! Resolves which Claude profiles a recall may read, and the addresses of
//! their transcripts (`claude_scope` lists the transcripts themselves).
//! Account boundary: only Claude profiles whose `.claude.json` names the
//! calling profile's account, the same email in the same organization, are
//! ever searched; a profile whose email or organization is unknown is
//! searched only when it is the calling profile itself. A terminal
//! whose `CLAUDE_CONFIG_DIR` names a directory speaks for that directory,
//! listed as a profile or not: nothing falls back to the folder's profile.
//! Without one, a call speaks for the profile the folder uses (`envai
//! use`, or a Claude of the folder's own), else the default: an agent that
//! is not Claude needs no `CLAUDE_CONFIG_DIR` to search the folder's
//! account, and never reaches another.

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
use crate::core::registry::{Registry, Why};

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

    /// The entries `--show` prints (`Format::read_shown`).
    pub fn read_shown(&self) -> std::io::Result<Vec<Entry>> {
        self.format.read_shown(&self.path)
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

    let caller = caller(&claude_profiles, registry, paths, cwd, claude_config_dir).0;
    let Some(caller_account) = claude::account_key(&caller, &paths.home) else {
        return if caller.is_dir() {
            vec![caller]
        } else {
            Vec::new()
        };
    };

    let mut matched: Vec<PathBuf> = claude_profiles
        .into_iter()
        .filter(|home| claude::account_key(home, &paths.home).as_ref() == Some(&caller_account))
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
    caller_of(registry, paths, cwd, claude_config_dir).0
}

/// Why a call speaks for the Claude profile it speaks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallerWhy {
    /// `CLAUDE_CONFIG_DIR` names it.
    Terminal,
    /// This folder, or one above it, was told to use it or holds it.
    Folder,
    /// Nothing names one here: the person's default, or the usual one.
    Default,
}

impl CallerWhy {
    pub fn said(self) -> &'static str {
        match self {
            CallerWhy::Terminal => "named by CLAUDE_CONFIG_DIR",
            CallerWhy::Folder => "this folder's profile",
            CallerWhy::Default => "the default profile",
        }
    }
}

/// `caller_profile_of`, and why: `CLAUDE_CONFIG_DIR` first, then the
/// profile the folder uses, then the default.
pub fn caller_of(
    registry: &Registry,
    paths: &Paths,
    cwd: &Path,
    claude_config_dir: Option<&Path>,
) -> (PathBuf, CallerWhy) {
    let claude_homes = claude_profile_homes(registry, paths);
    let claude_profiles: Vec<&PathBuf> = claude_homes.iter().collect();
    caller(&claude_profiles, registry, paths, cwd, claude_config_dir)
}

fn caller(
    claude_profiles: &[&PathBuf],
    registry: &Registry,
    paths: &Paths,
    cwd: &Path,
    claude_config_dir: Option<&Path>,
) -> (PathBuf, CallerWhy) {
    if let Some(dir) = claude_config_dir {
        let profile = config_dir_profile(claude_profiles, dir, &paths.home);
        return (profile, CallerWhy::Terminal);
    }
    match registry.place(AgentKind::Claude, cwd, paths) {
        Some(place) if place.why == Why::Default => (place.profile, CallerWhy::Default),
        Some(place) => (place.profile, CallerWhy::Folder),
        None => (claude::usual_profile(&paths.home), CallerWhy::Default),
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
