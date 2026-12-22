//! Which agent wrote a transcript, and so which reader turns it into entries.
//! Everything past reading (ranking, caches, vectors, output) sees only
//! `Entry`; a new agent is a new variant and its own reader module.

use std::path::{Path, PathBuf};

use super::address::{self, Address};
use super::antigravity_brain;
use super::codex_rollout;
use super::entry::Entry;
use super::head_cwd;
use super::transcript;
use crate::core::agent::AgentKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Format {
    Claude,
    Codex,
    Antigravity,
}

impl From<AgentKind> for Format {
    /// The transcripts an agent writes.
    fn from(agent: AgentKind) -> Self {
        agent.adapter().format
    }
}

impl Format {
    pub fn read(self, path: &Path) -> std::io::Result<Vec<Entry>> {
        match self {
            Format::Claude => transcript::read(path),
            Format::Codex => codex_rollout::read(path),
            Format::Antigravity => antigravity_brain::read(path),
        }
    }

    /// `read` for `--show` alone: shell calls keep their command and the
    /// head of their output too; never cached or indexed.
    pub fn read_shown(self, path: &Path) -> std::io::Result<Vec<Entry>> {
        match self {
            Format::Claude => transcript::read_shown(path),
            Format::Codex => codex_rollout::read_shown(path),
            Format::Antigravity => antigravity_brain::read_shown(path),
        }
    }

    /// The folder the session of the transcript at `path` ran in, as the
    /// transcript (or Antigravity's database beside it) records it: only
    /// the first lines that carry it are read. None where it cannot be read
    /// too, so what is remembered of it goes through `CwdBook`.
    pub fn cwd(self, path: &Path) -> Option<PathBuf> {
        let told = match self {
            Format::Claude => head_cwd::recorded_cwd(path),
            Format::Codex => codex_rollout::session_cwd(path),
            Format::Antigravity => antigravity_brain::session_cwd(path),
        };
        told.ok().flatten()
    }

    /// The address a transcript at `path` is listed under.
    pub fn address(self, path: &Path) -> Option<Address> {
        match self {
            Format::Claude => address::address_of(path),
            Format::Codex => codex_rollout::address_of(path),
            Format::Antigravity => antigravity_brain::address_of(path),
        }
    }

    /// The whole ids the address of a transcript at `path` is cut from.
    pub fn ids(self, path: &Path) -> Option<Address> {
        match self {
            Format::Claude => address::claude_ids(path),
            Format::Codex => codex_rollout::session_id(path).map(whole),
            Format::Antigravity => antigravity_brain::session_id(path).map(whole),
        }
    }

    /// Whether an address keeps the tail of an id rather than its head:
    /// a Codex id's head is a clock (`codex_rollout::address_of`).
    pub fn keeps_tail(self) -> bool {
        self == Format::Codex
    }

    /// Printed beside a hit's address; Claude, the usual case, says nothing.
    pub fn tag(self) -> &'static str {
        match self {
            Format::Claude => "",
            Format::Codex => " codex",
            Format::Antigravity => " antigravity",
        }
    }
}

/// A whole session id as an address.
fn whole(id: &str) -> Address {
    Address {
        session: id.to_owned(),
        agent: None,
    }
}
