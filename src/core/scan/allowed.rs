//! Who may be sent some files, as the profiles whose word holds for them say
//! together (`judge_rules` asks them), and what that leaves of the computer's
//! own setting: never more than it asks.

use std::path::PathBuf;

use super::settings::Choice;
use crate::core::agent::AgentKind;

/// Ordered, to put the files of one answer together.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Allowed {
    /// No profile says anything: the computer's setting stands alone.
    Anybody,
    /// The model served on this computer.
    Local,
    /// This agent, signed in with this profile; or why with none.
    Agent(AgentKind, Result<PathBuf, String>),
    /// Nobody, and why.
    Nobody(String),
}

impl Allowed {
    /// Whether another judge may take the files the first would load as its own.
    pub fn takes_a_stand_in(&self) -> bool {
        *self == Self::Anybody
    }

    /// Why none is asked where the computer asks `set`: two that differ leave
    /// nobody, a local model included, for what answers at an address here
    /// may pass on what it is given.
    pub(super) fn clash(&self, set: Choice) -> Option<String> {
        let only = match self {
            Self::Anybody | Self::Nobody(_) => return None,
            Self::Local => Choice::Local,
            Self::Agent(AgentKind::Claude, _) => Choice::Claude,
            Self::Agent(AgentKind::Codex, _) => Choice::Codex,
            Self::Agent(AgentKind::Antigravity, _) => Choice::Antigravity,
        };
        let differ = set != Choice::Auto && set != only;
        differ.then(|| format!("only {only} may be sent the files here, and scan-judge is {set}"))
    }
}
