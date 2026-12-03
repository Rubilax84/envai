//! The coding agents envai keeps profiles of. A profile belongs to one of
//! them; what an agent does its own way stands behind these traits, and the
//! rest of envai asks them rather than knowing any agent by name.

use std::path::{Path, PathBuf};
use std::str::FromStr;

use anyhow::{Error, bail};

use serde::{Deserialize, Serialize};

use super::claude::Claude;
use super::codex::Codex;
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
}

impl AgentKind {
    pub const ALL: [AgentKind; 2] = [AgentKind::Claude, AgentKind::Codex];

    pub fn agent(self) -> &'static dyn Agent {
        match self {
            Self::Claude => &Claude,
            Self::Codex => &Codex,
        }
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
            None => bail!("there is no agent '{name}'. Agents: claude, codex"),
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
}

/// Who a profile is signed in as, read from what the agent wrote.
pub trait Account: Sync {
    fn identity(&self, profile: &Path, home: &Path, logins: &dyn Logins) -> Identity;
}

pub trait Agent: Home + Account {}

impl<T: Home + Account> Agent for T {}
