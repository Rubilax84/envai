//! Resolves which Claude profiles and transcript files a recall may read.
//! Account boundary: only Claude profiles whose `.claude.json` email equals
//! the calling profile's email are ever searched; a profile with an unknown
//! email is searched only when it is the calling profile itself.

use std::cmp::Reverse;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::{Result, bail};

use super::entry::Entry;
use super::format::Format;
use crate::core::agent::AgentKind;
use crate::core::claude;
use crate::core::fsutil::expand_home;
use crate::core::paths::Paths;
use crate::core::profile::Profiles;
use crate::core::registry::Registry;
use crate::core::talks;

const SHORT_CHARS: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address {
    pub session: String,
    pub agent: Option<String>,
}

impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.agent {
            Some(agent) => write!(f, "{}:{agent}", self.session),
            None => f.write_str(&self.session),
        }
    }
}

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

/// Parses `<session8>#<n>` or `<session8>:<agent8>#<n>` (1-based entry number).
pub fn parse_show_address(raw: &str) -> Result<(Address, usize)> {
    let Some((addr_part, num_part)) = raw.rsplit_once('#') else {
        bail!("invalid address '{raw}': expected <session>#<n> or <session>:<agent>#<n>");
    };
    let number: usize = num_part
        .parse()
        .ok()
        .filter(|&n| n >= 1)
        .ok_or_else(|| anyhow::anyhow!("invalid entry number in '{raw}'"))?;
    let (session, agent) = match addr_part.split_once(':') {
        Some((s, a)) if !s.is_empty() && !a.is_empty() && !a.contains(':') => {
            (s.to_owned(), Some(a.to_owned()))
        }
        None if !addr_part.is_empty() => (addr_part.to_owned(), None),
        _ => bail!("invalid address '{raw}': expected <session>#<n> or <session>:<agent>#<n>"),
    };
    Ok((Address { session, agent }, number))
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

/// The Claude profile this call speaks for: the one the terminal names when
/// it is known, else the folder's.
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
        let expanded = expand_home(&dir.to_string_lossy(), &paths.home);
        let canonical = fs::canonicalize(&expanded).unwrap_or_else(|_| expanded.clone());
        if let Some(found) = claude_profiles
            .iter()
            .find(|home| ***home == expanded || ***home == canonical)
        {
            return (*found).clone();
        }
    }
    match registry.place(AgentKind::Claude, cwd, paths) {
        Some(place) => place.profile,
        None => claude::usual_profile(&paths.home),
    }
}

/// Lists transcripts (including subagents) across `profiles`, newest first.
pub fn transcripts_in_scope(
    profiles: &[PathBuf],
    cwd: &Path,
    everywhere: bool,
) -> Vec<TranscriptRef> {
    let base_slug = talks::slug(cwd);
    let mut found = Vec::new();
    for profile in profiles {
        let Ok(projects) = fs::read_dir(profile.join(talks::KEPT_IN)) else {
            continue;
        };
        for entry in projects.flatten() {
            if !entry.file_type().is_ok_and(|k| k.is_dir()) {
                continue;
            }
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            if !everywhere && !in_folder(name, &base_slug) {
                continue;
            }
            for (path, modified) in talks::project_files(&entry.path(), true) {
                if let Some(address) = address_of(&path) {
                    found.push(TranscriptRef {
                        path,
                        profile: profile.clone(),
                        modified,
                        address,
                        format: Format::Claude,
                    });
                }
            }
        }
    }
    found.sort_by_key(|t| (Reverse(t.modified), t.path.clone()));
    found
}

/// "This folder": the folder itself, a folder under it, or a worktree
/// beside it (`<folder>-<name>`), compared by Claude's project slug.
pub(super) fn in_folder(folder_slug: &str, base_slug: &str) -> bool {
    folder_slug == base_slug
        || folder_slug
            .strip_prefix(base_slug)
            .is_some_and(|rest| rest.starts_with('-'))
}

pub fn address_of(path: &Path) -> Option<Address> {
    let stem = path.file_stem()?.to_str()?;
    let parent_name = path.parent()?.file_name()?.to_str()?;
    if parent_name == "subagents" {
        let agent_id = stem.strip_prefix("agent-")?;
        let session_id = path.parent()?.parent()?.file_name()?.to_str()?;
        return Some(Address {
            session: short(session_id),
            agent: Some(short(agent_id)),
        });
    }
    Some(Address {
        session: short(stem),
        agent: None,
    })
}

fn short(id: &str) -> String {
    id.chars().take(SHORT_CHARS).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_session_and_subagent_show_addresses() {
        assert_eq!(
            parse_show_address("1a2b3c4d#123").unwrap(),
            (
                Address {
                    session: "1a2b3c4d".into(),
                    agent: None,
                },
                123
            )
        );
        assert_eq!(
            parse_show_address("1a2b3c4d:a0b1c2d3#12").unwrap(),
            (
                Address {
                    session: "1a2b3c4d".into(),
                    agent: Some("a0b1c2d3".into()),
                },
                12
            )
        );
        assert!(parse_show_address("1a2b3c4d").is_err());
        assert!(parse_show_address("1a2b3c4d#0").is_err());
        assert!(parse_show_address("#1").is_err());
        assert!(parse_show_address("a:b:c#1").is_err());
    }

    #[test]
    fn addresses_main_and_subagent_transcript_paths() {
        let main = Path::new("/home/.claude/projects/-w-app/1a2b3c4ddeadbeef.jsonl");
        assert_eq!(address_of(main).unwrap().to_string(), "1a2b3c4d");
        let sub =
            Path::new("/h/.claude/projects/-w-app/1a2b3c4ddead/subagents/agent-a0b1c2d39999.jsonl");
        assert_eq!(address_of(sub).unwrap().to_string(), "1a2b3c4d:a0b1c2d3");
    }
}
