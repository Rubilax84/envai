//! The coding agents envai keeps profiles of. A profile belongs to one of
//! them; what an agent does its own way stands behind these traits, and the
//! rest of envai asks them rather than knowing any agent by name.

use super::programs::{self, Getting};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::str::FromStr;

use anyhow::{Error, Result, bail};

use serde::{Deserialize, Serialize};

use super::claude::Claude;
use super::codex::Codex;
use super::gemini::Gemini;
use super::identity::{Identity, Logins};

/// The agents there are, as the registry names them.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum AgentKind {
    #[default]
    Claude,
    Codex,
    Gemini,
}

impl AgentKind {
    pub const ALL: [AgentKind; 3] = [AgentKind::Claude, AgentKind::Codex, AgentKind::Gemini];

    pub fn agent(self) -> &'static dyn Agent {
        match self {
            Self::Claude => &Claude,
            Self::Codex => &Codex,
            Self::Gemini => &Gemini,
        }
    }

    /// What envai does with an agent it only starts; Claude is managed.
    pub fn outside(self) -> Option<&'static dyn Outside> {
        match self {
            Self::Claude => None,
            Self::Codex => Some(&Codex),
            Self::Gemini => Some(&Gemini),
        }
    }

    /// Whether its own command is on `path` (the `PATH` variable).
    pub fn is_installed(self, path: Option<OsString>) -> bool {
        programs::find(self.agent().command(), path, &[]).is_some()
    }

    /// A list that knows only Claude reads as it did before there were others.
    pub fn is_claude(&self) -> bool {
        *self == Self::Claude
    }
}

impl FromStr for AgentKind {
    type Err = Error;

    fn from_str(name: &str) -> Result<Self, Error> {
        let found = Self::ALL
            .into_iter()
            .find(|kind| kind.agent().command() == name);
        match found {
            Some(kind) => Ok(kind),
            None => {
                let agents = Self::ALL.map(|kind| kind.agent().command()).join(", ");
                bail!("there is no agent '{name}'. Agents: {agents}")
            }
        }
    }
}

/// Where an agent keeps a profile and how a person starts it.
pub trait Home: Sync {
    /// What a person types, and the program that starts.
    fn command(&self) -> &'static str;
    /// What a person calls it.
    fn title(&self) -> &'static str;
    /// Whether envai installs it, walls it in and gives it a base, or only
    /// starts the one the person has in the profile they chose.
    fn is_managed(&self) -> bool;
    /// The variable that moves everything it keeps into a profile.
    fn home_var(&self) -> &'static str;
    /// The profile it takes when nothing is said.
    fn usual_profile(&self, home: &Path) -> PathBuf;
    /// How a profile made by hand is named in the home folder, before its
    /// own name.
    fn profile_prefix(&self) -> &'static str;
    /// A folder it has kept a profile in.
    fn is_profile(&self, dir: &Path) -> bool;
    /// What its own profile is called.
    fn usual_name(&self) -> &'static str;
    /// What of the prefix a profile made by hand keeps in its name, so that
    /// two agents' `-work` are told apart.
    fn kept_prefix(&self) -> &'static str;
    /// Whether its own profile is shown, as there is nothing in it yet.
    fn has_usual(&self, home: &Path) -> bool;
    /// What its logins are called in Keychain Access.
    fn keychain_name(&self) -> &'static str;
    /// The profile a terminal names by setting `home_var` to `named`.
    fn named_profile(&self, named: PathBuf, _home: &Path) -> PathBuf {
        named
    }
}

/// Who a profile is signed in as, read from what the agent wrote.
pub trait Account: Sync {
    fn identity(&self, profile: &Path, home: &Path, logins: &dyn Logins) -> Identity;
}

/// How an agent lists the MCP servers every folder of a profile gets, and
/// the words of its own command that add or remove one.
pub trait McpHost: Sync {
    /// Whether the profile has the server `name` for every folder.
    fn lists_server(&self, profile: &Path, home: &Path, name: &str) -> bool;
    /// What follows the agent's command to add `name`, started by `command`.
    fn add_server(&self, name: &str, command: &[String]) -> Vec<String>;
    fn remove_server(&self, name: &str) -> Vec<String>;
}

/// How a person gets the agent's own command where it is not installed.
pub trait Installable: Sync {
    fn getting(&self) -> Getting;
}

pub trait Agent: Home + Account + McpHost + Installable {}

/// An agent envai only starts: signing in and out is the agent's own, and
/// envai asks it rather than knowing how.
pub trait Outside: Home {
    /// The agent at work in `cwd`: in `profile`, or as it is without envai
    /// where there is none.
    fn started(&self, profile: Option<&Path>, cwd: &Path) -> Command;
    /// Signs the profile in, with the person at the terminal.
    fn sign_in(&self, profile: &Path, home: &Path) -> Result<bool>;
    /// What a person should know before signing in, where the agent
    /// does not say it.
    fn before_sign_in(&self) -> Option<&'static str> {
        None
    }
    fn sign_out(&self, profile: &Path, home: &Path) -> Result<()>;
    /// How the profile is signed in, never the login itself.
    fn how_signed_in(&self, profile: &Path, home: &Path) -> Result<Option<String>>;

    /// The agent in `profile`; the usual one is the agent as it is.
    fn at_work(&self, profile: &Path, home: &Path, cwd: &Path) -> Command {
        let moved = profile != self.usual_profile(home);
        self.started(moved.then_some(profile), cwd)
    }
}

impl<T: Home + Account + McpHost + Installable> Agent for T {}
