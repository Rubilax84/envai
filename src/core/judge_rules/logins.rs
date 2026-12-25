//! Which profile an agent named as the judge is signed in with for some
//! folders: its usual one may be another person's or another client's.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::{NOWHERE, real};
use crate::core::agent::AgentKind;
use crate::core::fsutil::tilde;
use crate::core::paths::Paths;
use crate::core::registry::Registry;
use crate::core::scan::escaped;

pub struct Logins<'a> {
    pub registry: &'a Registry,
    pub paths: &'a Paths,
    /// The profile of an agent that the terminal names, as direnv does.
    pub terminal: &'a dyn Fn(AgentKind) -> Option<PathBuf>,
    /// The folder of that terminal, where something starts in one.
    pub here: Option<&'a Path>,
}

impl Logins<'_> {
    /// The one profile `agent` has in all of `folders`; `reads` is the one
    /// it reads the files with by itself, where it does. Else why none.
    pub fn of<'f>(
        &self,
        agent: AgentKind,
        folders: impl Iterator<Item = &'f PathBuf>,
        reads: Option<&Path>,
    ) -> Result<PathBuf, String> {
        let title = agent.agent().title();
        // Each by its real place, as it was named: a login can be kept by that.
        let mut homes: BTreeMap<PathBuf, PathBuf> = BTreeMap::new();
        homes.extend(reads.map(|home| (real(home), home.into())));
        for dir in folders {
            match self.profile_in(agent, dir) {
                Some(home) => {
                    homes.entry(real(&home)).or_insert(home);
                }
                None if reads.is_some() => {}
                None => return Err(self.without(title, dir)),
            }
        }
        let mut homes = homes.into_values();
        match (homes.next(), homes.next()) {
            (Some(home), None) => Ok(home),
            (Some(_), Some(_)) => Err(format!(
                "{title} has two profiles for the files here, and one may be the wrong login"
            )),
            (None, _) => Err(format!("no folder says which profile {title} has there")),
        }
    }

    /// The profile somebody said `agent` has in `dir`; none for its usual one
    /// that nobody named, unless it can have no other. The terminal's is
    /// `here`, and goes before a default.
    fn profile_in(&self, agent: AgentKind, dir: &Path) -> Option<PathBuf> {
        if agent.agent().home_var().is_none() {
            return Some(agent.agent().usual_profile(&self.paths.home));
        }
        let place = self.registry.place(agent, dir, self.paths);
        if let Some(said) = place.as_ref().filter(|place| place.is_said()) {
            return Some(said.profile.clone());
        }
        let is_here = self.here == Some(dir);
        let named = is_here.then(|| (self.terminal)(agent)).flatten();
        named.or(place.map(|place| place.profile))
    }

    fn without(&self, title: &str, dir: &Path) -> String {
        match dir == Path::new(NOWHERE) {
            true => format!("{title} has no default profile: give it one with envai default"),
            false => format!(
                "{title} has no profile for {}: give it one with envai use",
                escaped(&tilde(dir, &self.paths.home))
            ),
        }
    }
}
