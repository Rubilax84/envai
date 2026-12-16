//! When an agent asks the person before it acts outside its sandbox, said
//! the same for every agent; how each agent keeps the setting is its own
//! implementation of `AskPolicy`. Not `approval`, which is about an MCP
//! server's tools.

mod codex;

use std::fmt;

use anyhow::{Result, bail};

/// What a person says on the command line to take envai's line out.
pub const USUAL: &str = "usual";

/// The words of the command line.
pub const WORDS: [&str; 2] = [Policy::ASK, USUAL];

/// What envai can set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Policy {
    /// The agent asks the person before it acts outside its sandbox.
    Ask,
}

impl Policy {
    const ASK: &'static str = "ask";
}

impl fmt::Display for Policy {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ask => out.write_str(Self::ASK),
        }
    }
}

/// What a command-line word sets: none for `usual`, which is the agent's
/// own default.
pub fn parse(word: &str) -> Result<Option<Policy>> {
    match word {
        Policy::ASK => Ok(Some(Policy::Ask)),
        USUAL => Ok(None),
        _ => bail!("'{word}' is not one of: {}", WORDS.join(", ")),
    }
}

/// What a file says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Seen {
    /// Nothing of envai's: the agent's own default applies.
    Usual,
    Set(Policy),
    /// A value set by hand that is no policy of envai's, as it is written.
    Other(String),
}

impl fmt::Display for Seen {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Usual => out.write_str(USUAL),
            Self::Set(policy) => policy.fmt(out),
            Self::Other(value) => write!(out, "{value}, set by hand"),
        }
    }
}
