//! `recall --session <id>`: one session's latest entries, the session found
//! by its id among the files of the profiles in scope. Claude names a
//! transcript `<project>/<session>.jsonl` and its subagents'
//! `<project>/<session>/subagents/agent-*.jsonl`; Codex names a rollout
//! `rollout-<time>-<session>.jsonl`; Antigravity keeps a conversation's
//! transcript under `brain/<session>/`. So the id is matched against names
//! only, and only the files of the one session found are ever opened.
//! The profiles and homes given are the whole scope, and within them the
//! folder, where one is given: a session anywhere else is not found, exactly
//! as one that does not exist.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::{Result, bail};

use super::address::{SHORT_CHARS, make_unique};
use super::antigravity_brain;
use super::antigravity_scope::transcript_files;
use super::codex_rollout;
use super::codex_scope::rollout_files;
use super::folder::ThisFolder;
use super::format::Format;
use super::scope::TranscriptRef;
use super::show::ShownEntry;
use crate::core::talks;

/// The shortest prefix of an id taken: shorter ones name too many.
pub const PREFIX_MIN: usize = 6;
/// The longest id taken; Claude's and Codex's are 36 characters.
const ID_MAX: usize = 64;
const TRANSCRIPT_ENDING: &str = ".jsonl";
const SUBAGENTS_DIR: &str = "subagents";
/// What a Codex session shows for its project: finding its folder would
/// mean opening its rollout.
const CODEX_PROJECT: &str = "codex";
/// What an Antigravity conversation shows for its project: its folder is
/// kept in a database of its own.
const ANTIGRAVITY_PROJECT: &str = "antigravity";

/// The homes of each agent one lookup may read: the whole scope.
#[derive(Debug, Default, Clone, Copy)]
pub struct Homes<'a> {
    pub claude: &'a [PathBuf],
    pub codex: &'a [PathBuf],
    pub antigravity: &'a [PathBuf],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub id: String,
    /// Claude's project folder name, or `codex`.
    pub project: String,
    /// When any of its files was last written.
    pub modified: SystemTime,
    /// The session's own transcript first, then its subagents'.
    pub transcripts: Vec<TranscriptRef>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lookup {
    Found(Session),
    /// Several sessions start with the prefix, the latest first.
    Ambiguous(Vec<Session>),
    Missing,
}

/// The session `raw` names, a whole id or a prefix of at least
/// `PREFIX_MIN` characters, among the `homes` of each agent; a Codex
/// session also by the end of its id, which recall shows as its address.
/// With `within`, only what ran in that folder is found, by the folder each
/// transcript records.
pub fn find(homes: Homes<'_>, raw: &str, within: Option<&ThisFolder>) -> Result<Lookup> {
    let wanted = checked(raw)?;
    let mut found = Found::default();
    // Sessions cut to the same address are gathered too, to part them.
    let near = &wanted[..wanted.len().min(SHORT_CHARS)];
    for profile in homes.claude {
        found.claude(profile, near);
    }
    for home in homes.codex {
        found.codex(home, wanted);
    }
    for home in homes.antigravity {
        found.antigravity(home, near);
    }
    Ok(found.lookup(wanted, within))
}

/// The newest `limit` entries of `session`, newest last, each under the
/// address of its own transcript, and how many there are in all.
pub fn last_entries(session: &Session, limit: usize) -> io::Result<(Vec<ShownEntry>, usize)> {
    let mut all = Vec::new();
    for transcript in &session.transcripts {
        all.extend(transcript.read()?.into_iter().map(|entry| ShownEntry {
            address: transcript.address.clone(),
            format: transcript.format,
            entry,
        }));
    }
    all.sort_by(|a, b| a.entry.time.cmp(&b.entry.time));
    let total = all.len();
    Ok((all.split_off(total.saturating_sub(limit)), total))
}

fn checked(raw: &str) -> Result<&str> {
    let plain = raw
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    if !plain || raw.len() > ID_MAX {
        bail!("a session id is at most {ID_MAX} letters, digits, `-` and `_`");
    }
    if raw.len() < PREFIX_MIN {
        bail!("give at least {PREFIX_MIN} characters of the session id");
    }
    Ok(raw)
}

/// The sessions whose id starts with the one wanted, or with its address,
/// gathered file by file.
#[derive(Default)]
struct Found {
    sessions: Vec<Session>,
}

impl Found {
    /// `<projects>/<project>/<id>.jsonl` and `<id>/subagents/agent-*.jsonl`.
    fn claude(&mut self, profile: &Path, wanted: &str) {
        let Ok(projects) = fs::read_dir(profile.join(talks::KEPT_IN)) else {
            return;
        };
        for project in projects.flatten() {
            let (Some(name), Ok(items)) =
                (plain_name(&project.path()), fs::read_dir(project.path()))
            else {
                continue;
            };
            for item in items.flatten() {
                let (path, kind) = (item.path(), item.file_type());
                let Some(file) = plain_name(&path) else {
                    continue;
                };
                if kind.as_ref().is_ok_and(|kind| kind.is_file())
                    && let Some(id) = file.strip_suffix(TRANSCRIPT_ENDING)
                    && id.starts_with(wanted)
                {
                    self.add(id, &name, profile, &path, Format::Claude);
                } else if kind.is_ok_and(|kind| kind.is_dir()) && file.starts_with(wanted) {
                    for agent in subagents(&path) {
                        self.add(&file, &name, profile, &agent, Format::Claude);
                    }
                }
            }
        }
    }

    /// The newest rollouts of `home` whose id starts or ends with the one
    /// wanted: a hit's address is the id's random tail (`address_of`).
    fn codex(&mut self, home: &Path, wanted: &str) {
        for path in rollout_files(home) {
            if let Some(id) = codex_rollout::session_id(&path)
                && (id.starts_with(wanted) || id.ends_with(wanted))
            {
                let id = id.to_owned();
                self.add(&id, CODEX_PROJECT, home, &path, Format::Codex);
            }
        }
    }

    /// The transcripts of the newest conversations of `home` (as `--show`
    /// walks them) whose id starts with the one wanted.
    fn antigravity(&mut self, home: &Path, wanted: &str) {
        for path in transcript_files(home) {
            if let Some(id) = antigravity_brain::session_id(&path)
                && id.starts_with(wanted)
            {
                let id = id.to_owned();
                self.add(&id, ANTIGRAVITY_PROJECT, home, &path, Format::Antigravity);
            }
        }
    }

    fn add(&mut self, id: &str, project: &str, profile: &Path, path: &Path, format: Format) {
        let address = format.address(path);
        let (Some(address), Ok(modified)) =
            (address, fs::metadata(path).and_then(|m| m.modified()))
        else {
            return;
        };
        let transcript = TranscriptRef {
            path: path.to_path_buf(),
            profile: profile.to_path_buf(),
            modified,
            address,
            format,
        };
        match self.sessions.iter_mut().find(|session| session.id == id) {
            Some(session) => {
                session.modified = session.modified.max(modified);
                session.transcripts.push(transcript);
            }
            None => self.sessions.push(Session {
                id: id.to_owned(),
                project: project.to_owned(),
                modified,
                transcripts: vec![transcript],
            }),
        }
    }

    fn lookup(mut self, wanted: &str, within: Option<&ThisFolder>) -> Lookup {
        for session in &mut self.sessions {
            session
                .transcripts
                .sort_by_key(|t| (t.address.agent.is_some(), t.path.clone()));
        }
        self.part_addresses();
        self.sessions
            .retain(|s| s.id.starts_with(wanted) || s.id.ends_with(wanted));
        if let Some(folder) = within {
            self.keep_run_in(folder);
        }
        if let Some(exact) = self.sessions.iter().position(|s| s.id == wanted) {
            return Lookup::Found(self.sessions.swap_remove(exact));
        }
        match self.sessions.len() {
            0 => Lookup::Missing,
            1 => Lookup::Found(self.sessions.remove(0)),
            _ => {
                self.sessions
                    .sort_by_key(|s| (std::cmp::Reverse(s.modified), s.id.clone()));
                Lookup::Ambiguous(self.sessions)
            }
        }
    }
}

impl Found {
    /// Leaves the transcripts that ran in `folder`, as a search of it would.
    fn keep_run_in(&mut self, folder: &ThisFolder) {
        self.sessions.retain_mut(|session| {
            let ran_here =
                |t: &TranscriptRef| folder.holds_transcript(t.format.cwd(&t.path).as_deref());
            session.transcripts.retain(ran_here);
            let last = session.transcripts.iter().map(|t| t.modified).max();
            session.modified = last.unwrap_or(session.modified);
            last.is_some()
        });
    }

    /// Every transcript gathered under an address none of the others has,
    /// as `recall --show` lists them.
    fn part_addresses(&mut self) {
        let mut all: Vec<TranscriptRef> = self
            .sessions
            .iter()
            .flat_map(|session| session.transcripts.iter().cloned())
            .collect();
        make_unique(&mut all);
        let gathered = self
            .sessions
            .iter_mut()
            .flat_map(|s| s.transcripts.iter_mut());
        for (transcript, parted) in gathered.zip(all) {
            transcript.address = parted.address;
        }
    }
}

/// `<session>/subagents/agent-*.jsonl`, files only: a link is not followed.
fn subagents(session_dir: &Path) -> Vec<PathBuf> {
    let Ok(items) = fs::read_dir(session_dir.join(SUBAGENTS_DIR)) else {
        return Vec::new();
    };
    items
        .flatten()
        .filter(|item| item.file_type().is_ok_and(|kind| kind.is_file()))
        .map(|item| item.path())
        .filter(|path| {
            plain_name(path)
                .is_some_and(|name| name.starts_with("agent-") && name.ends_with(TRANSCRIPT_ENDING))
        })
        .collect()
}

fn plain_name(path: &Path) -> Option<String> {
    path.file_name()?.to_str().map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_is_plain_at_least_six_and_at_most_sixty_four_characters() {
        for refused in ["abcde", "", "abc def", "../abcdef", "abcdef/x", "é12345"] {
            assert!(checked(refused).is_err(), "{refused:?}");
        }
        assert!(checked(&"a".repeat(ID_MAX + 1)).is_err());
        for taken in ["abcdef", "a_b-c9", "0b7d3c1e-5f2a-4c8e-9d61-3a4b5c6d7e8f"] {
            assert_eq!(checked(taken).unwrap(), taken);
        }
        assert!(checked(&"a".repeat(ID_MAX)).is_ok());
        assert!(
            checked("abcde")
                .unwrap_err()
                .to_string()
                .contains("at least 6")
        );
    }

    fn claude(profiles: &[PathBuf]) -> Homes<'_> {
        Homes {
            claude: profiles,
            ..Homes::default()
        }
    }

    #[test]
    fn a_whole_id_wins_over_a_longer_one_it_starts() {
        let home = tempfile::tempdir().unwrap();
        let project = home.path().join(talks::KEPT_IN).join("-w-app");
        fs::create_dir_all(&project).unwrap();
        for id in ["abcdefg", "abcdefg0", "abcdefg1", "0abcdefg"] {
            fs::write(project.join(format!("{id}.jsonl")), "").unwrap();
        }
        let inner = project.join("1abcdefg").join(SUBAGENTS_DIR);
        fs::create_dir_all(&inner).unwrap();
        fs::write(inner.join("agent-a1.jsonl"), "").unwrap();
        let profiles = vec![home.path().to_path_buf()];
        let Ok(Lookup::Found(found)) = find(claude(&profiles), "abcdefg", None) else {
            panic!("the whole id is one session");
        };
        assert_eq!(
            (found.id.as_str(), found.project.as_str()),
            ("abcdefg", "-w-app")
        );
        let Ok(Lookup::Ambiguous(many)) = find(claude(&profiles), "abcdef", None) else {
            panic!("a prefix of three");
        };
        let ids: Vec<&str> = many.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids.len(), 3, "an id that only holds the prefix: {ids:?}");
        assert!(matches!(
            find(claude(&profiles), "abcdefg1", None),
            Ok(Lookup::Found(_))
        ));
        assert!(matches!(
            find(claude(&profiles), "abcdeg", None),
            Ok(Lookup::Missing)
        ));
    }
}
