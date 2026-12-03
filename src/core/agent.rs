//! The coding agents envai keeps profiles of. A profile belongs to one of
//! them; what an agent does its own way stands behind these traits, and the
//! rest of envai asks them rather than knowing any agent by name.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::claude::Claude;
use super::identity::{Identity, Logins};

/// The agents there are, as the registry names them.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum AgentKind {
    #[default]
    Claude,
}

impl AgentKind {
    pub const ALL: [AgentKind; 1] = [AgentKind::Claude];

    pub fn agent(self) -> &'static dyn Agent {
        match self {
            Self::Claude => &Claude,
        }
    }

    /// A list that knows only Claude reads as it did before there were others.
    pub fn is_claude(&self) -> bool {
        *self == Self::Claude
    }
}

/// Where an agent keeps a profile and how a person starts it.
pub trait Home: Sync {
    /// What a person types, and the program that starts.
    fn command(&self) -> &'static str;
    /// The variable that moves everything it keeps into a profile.
    fn home_var(&self) -> &'static str;
    /// The profile it takes when nothing is said.
    fn usual_profile(&self, home: &Path) -> PathBuf;
    /// How a profile made by hand is named in the home folder, before its
    /// own name.
    fn profile_prefix(&self) -> &'static str;
    /// A folder it has kept a profile in.
    fn is_profile(&self, dir: &Path) -> bool;
}

/// Who a profile is signed in as, read from what the agent wrote.
pub trait Account: Sync {
    fn identity(&self, profile: &Path, home: &Path, logins: &dyn Logins) -> Identity;
}

pub trait Agent: Home + Account {}

impl<T: Home + Account> Agent for T {}
