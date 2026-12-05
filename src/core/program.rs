//! The programs envai installs, takes away and looks up, as a person names
//! them: `claude@2.1.337`, `claude@stable`, `codex`, `agy`, `codeglance`.

use std::ffi::OsString;
use std::fmt;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use anyhow::{Error, Result, bail};

use super::agent::AgentKind;
use super::codeglance;
use super::programs::Getting;
use super::release::Channel;

pub const CLAUDE: &str = "claude";
/// Every name envai takes, in the order it lists them.
pub const NAMES: [&str; 4] = [CLAUDE, "codex", "agy", codeglance::NAME];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Program {
    /// Claude, kept in envai's store; a version or a line of them, where one
    /// was named.
    Claude(Option<Channel>),
    /// A program its own installer brings, always the newest.
    Tool(Tool),
}

/// A program its own installer puts on this Mac, where envai finds it after.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    /// An agent envai only starts.
    Agent(AgentKind),
    Codeglance,
}

impl Tool {
    /// Where it is: on `path` (the `PATH` variable), or where its installer
    /// puts it under `home`.
    pub fn found(self, path: Option<OsString>, home: &Path) -> Option<PathBuf> {
        match self {
            Self::Agent(kind) => kind.program(path, home),
            Self::Codeglance => codeglance::program(path, home),
        }
    }

    /// How it is installed on a Mac whose `PATH` is `path`.
    pub fn getting(self, path: Option<OsString>) -> Getting {
        match self {
            Self::Agent(kind) => kind.agent().getting(),
            Self::Codeglance => codeglance::getting(path),
        }
    }

    /// What a person calls it.
    pub fn title(self) -> &'static str {
        match self {
            Self::Agent(kind) => kind.agent().title(),
            Self::Codeglance => codeglance::NAME,
        }
    }
}

impl Program {
    /// The same name without a version, as `ls-remote` takes it.
    pub fn named(raw: &str) -> Result<Self> {
        if raw.contains('@') {
            bail!("name it without a version: {}", NAMES.join(", "))
        }
        raw.parse()
    }
}

impl FromStr for Program {
    type Err = Error;

    fn from_str(raw: &str) -> Result<Self> {
        let (name, version) = match raw.split_once('@') {
            Some((name, version)) => (name, Some(version)),
            None => (raw, None),
        };
        let program = match name {
            CLAUDE => return claude(version),
            codeglance::NAME => Self::Tool(Tool::Codeglance),
            other => match other.parse::<AgentKind>() {
                Ok(kind) if !kind.is_claude() => Self::Tool(Tool::Agent(kind)),
                _ => bail!(
                    "there is no program '{name}'. envai installs: {}",
                    NAMES.join(", ")
                ),
            },
        };
        if version.is_some() {
            bail!("{name} comes only as its newest: its installer does not take a version")
        }
        Ok(program)
    }
}

/// Claude at `version`: a version, stable or latest. Usual is the one plain
/// claude is, which envai does not install.
fn claude(version: Option<&str>) -> Result<Program> {
    match version.map(str::parse::<Channel>).transpose()? {
        Some(Channel::Usual) => {
            bail!("the usual Claude is the one plain claude is: envai does not install it")
        }
        channel => Ok(Program::Claude(channel)),
    }
}

impl fmt::Display for Program {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Claude(None) => f.write_str(CLAUDE),
            Self::Claude(Some(channel)) => write!(f, "{CLAUDE}@{channel}"),
            Self::Tool(tool) => tool.fmt(f),
        }
    }
}

impl fmt::Display for Tool {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Agent(kind) => f.write_str(kind.agent().command()),
            Self::Codeglance => f.write_str(codeglance::NAME),
        }
    }
}
