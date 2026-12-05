//! What the dashboard is told from outside: the loop looks at the Mac and
//! the Claudes, and hands in what it found. Nothing here is asked for by a
//! key, so a new thing to look at changes only this and the loop.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::Glance;
use crate::core::agent::AgentKind;
use crate::core::profile::Profile;
use crate::core::release::Version;
use crate::core::sessions::{Live, Session};
use crate::ui::ending::Ending;

pub struct Seen {
    /// The envai that is out and not here.
    pub newer: Option<Version>,
    /// Another envai than this one, put on disk while it ran.
    pub installed: Option<Version>,
    /// The IDEs that start a Claude of their own and need not.
    pub ides: Vec<String>,
    /// The Claudes at work, and the time they were looked at.
    pub live: Live,
    /// When each profile's login runs out, where its Claude said.
    pub login_ends: BTreeMap<PathBuf, SystemTime>,
    pub now: SystemTime,
    pub codeglance: Glance,
    /// The agents whose own command this Mac lacks.
    pub missing: BTreeSet<AgentKind>,
}

impl Seen {
    /// Nothing is known until the loop looks.
    pub(super) fn new() -> Self {
        Self {
            newer: None,
            installed: None,
            ides: Vec::new(),
            live: Live::new(),
            login_ends: BTreeMap::new(),
            now: SystemTime::now(),
            codeglance: Glance::default(),
            missing: BTreeSet::new(),
        }
    }

    /// A Claude that no longer says when its login ends has none to end.
    pub fn learn(&mut self, home: PathBuf, ends: Option<SystemTime>) {
        match ends {
            Some(ends) => self.login_ends.insert(home, ends),
            None => self.login_ends.remove(&home),
        };
    }

    /// Only a login that is there runs out.
    pub(super) fn ending(&self, profile: &Profile) -> Option<Ending> {
        let ends = self.login_ends.get(&profile.home)?;
        profile
            .identity
            .signed_in()
            .then(|| Ending::of(*ends, self.now))
    }

    pub(super) fn running(&self, home: &Path) -> &[Session] {
        self.live.get(home).map_or(&[], Vec::as_slice)
    }

    pub(super) fn is_missing(&self, kind: AgentKind) -> bool {
        self.missing.contains(&kind)
    }
}
