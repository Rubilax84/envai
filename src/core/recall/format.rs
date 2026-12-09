//! Which agent wrote a transcript, and so which reader turns it into entries.
//! Everything past reading (ranking, caches, vectors, output) sees only
//! `Entry`; a new agent is a new variant and its own reader module.

use std::path::Path;

use super::address::{self, Address};
use super::codex_rollout;
use super::entry::Entry;
use super::transcript;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Claude,
    Codex,
}

impl Format {
    pub fn read(self, path: &Path) -> std::io::Result<Vec<Entry>> {
        match self {
            Format::Claude => transcript::read(path),
            Format::Codex => codex_rollout::read(path),
        }
    }

    /// `read` for `--show` alone: shell calls keep their command and the
    /// head of their output too; never cached or indexed.
    pub fn read_shown(self, path: &Path) -> std::io::Result<Vec<Entry>> {
        match self {
            Format::Claude => transcript::read_shown(path),
            Format::Codex => codex_rollout::read_shown(path),
        }
    }

    /// The address a transcript at `path` is listed under.
    pub fn address(self, path: &Path) -> Option<Address> {
        match self {
            Format::Claude => address::address_of(path),
            Format::Codex => codex_rollout::address_of(path),
        }
    }

    /// The whole ids the address of a transcript at `path` is cut from.
    pub fn ids(self, path: &Path) -> Option<Address> {
        match self {
            Format::Claude => address::claude_ids(path),
            Format::Codex => codex_rollout::session_id(path).map(|id| Address {
                session: id.to_owned(),
                agent: None,
            }),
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
        }
    }
}
