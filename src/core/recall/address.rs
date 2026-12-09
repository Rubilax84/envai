//! A transcript's address, `<session>` or `<session>:<agent>` (before the
//! `#` of a `--show` address, `pick` reads what follows it): the
//! first `SHORT_CHARS` of the ids Claude Code names its files after, the
//! session's `<id>.jsonl` and a subagent's `<id>/subagents/agent-<agent
//! id>.jsonl` (Codex keeps the tail, `codex_rollout`). Those cut ids are
//! not unique: every compacting subagent is `agent-acompact-<hex>`, and
//! two sessions may share their first eight hex digits. `make_unique`
//! lengthens the addresses that collide in a list until they part, so an
//! address printed before still starts the one printed now, and
//! `Address::extends` finds it.

use std::collections::HashMap;
use std::fmt;
use std::hash::Hash;
use std::path::Path;

use anyhow::{Result, bail};

use super::pick::Pick;
use super::scope::TranscriptRef;

pub const SHORT_CHARS: usize = 8;

const SUBAGENTS_DIR: &str = "subagents";
const AGENT_PREFIX: &str = "agent-";
const EXPECTED: &str = "expected <session>#<n>, <session>#<first>-<last> or <session>#-<count>, \
                        after <session>:<agent> for a subagent";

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

impl Address {
    /// The whole ids, cut to `session` and `agent` characters from the head,
    /// or for the session from the tail.
    fn cut(&self, session: usize, agent: usize, tail: bool) -> Self {
        Self {
            session: cut(&self.session, session, tail),
            agent: self.agent.as_deref().map(|id| cut(id, agent, false)),
        }
    }

    /// Whether this address, as shown, is `wanted` or `wanted` lengthened at
    /// the end it is cut from: an address printed before a collision made
    /// it longer.
    pub fn extends(&self, wanted: &Address, tail: bool) -> bool {
        let session = match tail {
            true => self.session.ends_with(&wanted.session),
            false => self.session.starts_with(&wanted.session),
        };
        let agent = match (&self.agent, &wanted.agent) {
            (None, None) => true,
            (Some(shown), Some(wanted)) => shown.starts_with(wanted.as_str()),
            _ => false,
        };
        session && agent
    }
}

/// Parses `<session>#<pick>` or `<session>:<agent>#<pick>`, the pick being
/// one entry, a span or the last few (`Pick::parse`).
pub fn parse_show_address(raw: &str) -> Result<(Address, Pick)> {
    let Some((addr_part, pick)) = raw.rsplit_once('#') else {
        bail!("invalid address '{raw}': {EXPECTED}");
    };
    let Some(pick) = Pick::parse(pick) else {
        bail!("invalid entry number in '{raw}': {EXPECTED}");
    };
    let (session, agent) = match addr_part.split_once(':') {
        Some((s, a)) if !s.is_empty() && !a.is_empty() && !a.contains(':') => {
            (s.to_owned(), Some(a.to_owned()))
        }
        None if !addr_part.is_empty() => (addr_part.to_owned(), None),
        _ => bail!("invalid address '{raw}': {EXPECTED}"),
    };
    Ok((Address { session, agent }, pick))
}

/// The address of a Claude transcript: its ids cut to `SHORT_CHARS`.
pub fn address_of(path: &Path) -> Option<Address> {
    Some(claude_ids(path)?.cut(SHORT_CHARS, SHORT_CHARS, false))
}

/// The whole ids a Claude transcript is named after.
pub fn claude_ids(path: &Path) -> Option<Address> {
    let stem = path.file_stem()?.to_str()?;
    let parent = path.parent()?;
    if parent.file_name()?.to_str()? == SUBAGENTS_DIR {
        let agent = stem.strip_prefix(AGENT_PREFIX)?;
        let session = parent.parent()?.file_name()?.to_str()?;
        return Some(Address {
            session: session.to_owned(),
            agent: Some(agent.to_owned()),
        });
    }
    Some(Address {
        session: stem.to_owned(),
        agent: None,
    })
}

/// Lengthens the addresses more than one transcript of the list shares:
/// a session's part until it parts from the other sessions it is cut
/// alike with, a subagent's until it parts from its session's other
/// subagents. Transcripts of the very same ids (one session in two
/// profiles) keep their address; `--show` names them all when asked.
pub fn make_unique(transcripts: &mut [TranscriptRef]) {
    let ids: Vec<Option<Address>> = transcripts.iter().map(|t| t.format.ids(&t.path)).collect();
    let mut lengths = vec![(SHORT_CHARS, SHORT_CHARS); transcripts.len()];
    let sessions = shared(transcripts.iter().map(|t| Some(t.address.session.clone())));
    for members in sessions {
        for &at in &members {
            let (Some(mine), tail) = (&ids[at], transcripts[at].format.keeps_tail()) else {
                continue;
            };
            let others = members.iter().filter_map(|&other| ids[other].as_ref());
            lengths[at].0 = needed(&mine.session, others.map(|o| &o.session), tail);
        }
    }
    let agents = shared(
        transcripts
            .iter()
            .zip(&ids)
            .map(|(t, id)| Some((id.as_ref()?.session.clone(), t.address.agent.clone()?))),
    );
    for members in agents {
        for &at in &members {
            let Some(agent) = ids[at].as_ref().and_then(|mine| mine.agent.as_ref()) else {
                continue;
            };
            let others = members
                .iter()
                .filter_map(|&other| ids[other].as_ref()?.agent.as_ref());
            lengths[at].1 = needed(agent, others, false);
        }
    }
    for (at, transcript) in transcripts.iter_mut().enumerate() {
        if let (Some(mine), (session, agent)) = (&ids[at], lengths[at])
            && (session, agent) != (SHORT_CHARS, SHORT_CHARS)
        {
            transcript.address = mine.cut(session, agent, transcript.format.keeps_tail());
        }
    }
}

/// The places in a list that share their key with another, by key.
fn shared<K: Hash + Eq>(keys: impl Iterator<Item = Option<K>>) -> impl Iterator<Item = Vec<usize>> {
    let mut places: HashMap<K, Vec<usize>> = HashMap::new();
    for (at, key) in keys.enumerate() {
        if let Some(key) = key {
            places.entry(key).or_default().push(at);
        }
    }
    places.into_values().filter(|members| members.len() > 1)
}

/// How many characters of `mine` part it from every other id: one past the
/// longest run it shares with one, `SHORT_CHARS` at least.
fn needed<'a>(mine: &str, others: impl Iterator<Item = &'a String>, tail: bool) -> usize {
    others
        .filter(|other| other.as_str() != mine)
        .map(|other| shared_run(mine, other, tail) + 1)
        .max()
        .unwrap_or(0)
        .max(SHORT_CHARS)
}

fn shared_run(a: &str, b: &str, tail: bool) -> usize {
    match tail {
        true => a
            .chars()
            .rev()
            .zip(b.chars().rev())
            .take_while(|(x, y)| x == y)
            .count(),
        false => a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count(),
    }
}

fn cut(id: &str, len: usize, tail: bool) -> String {
    let count = id.chars().count();
    match tail {
        true => id.chars().skip(count.saturating_sub(len)).collect(),
        false => id.chars().take(len).collect(),
    }
}

#[cfg(test)]
mod tests;
