//! Which agent wrote a transcript, and so which reader turns it into entries.
//! Everything past reading (ranking, caches, vectors, output) sees only
//! `Entry`; a new agent is a new variant and its own reader module.

use std::path::Path;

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

    /// Printed beside a hit's address; Claude, the usual case, says nothing.
    pub fn tag(self) -> &'static str {
        match self {
            Format::Claude => "",
            Format::Codex => " codex",
        }
    }
}
