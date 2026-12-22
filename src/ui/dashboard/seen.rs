//! What the dashboard is told from outside: the loop looks at the Mac and
//! the Claudes, and hands in what it found. Nothing here is asked for by a
//! key, so a new thing to look at changes only this and the loop.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::rooms_seen::RoomsSeen;
use super::{Glance, Shelf};
use crate::core::agent::AgentKind;
use crate::core::codeglance::week::Week;
use crate::core::limits::Limits;
use crate::core::profile::Profile;
use crate::core::release::Version;
use crate::core::sessions::{Live, Session};
use crate::core::talks::Talk;
use crate::ui::ending::Ending;

pub struct Seen {
    pub rooms: RoomsSeen,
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
    /// How many seconds the person's clock is before the universal time, once
    /// that is known.
    pub utc_offset: Option<i64>,
    pub codeglance: Glance,
    /// The newest codeglance out, as last learnt.
    pub codeglance_newest: Option<Version>,
    /// What each Claude profile's agents looked up through codeglance this week.
    pub weeks: BTreeMap<PathBuf, Week>,
    /// The agents whose own command this Mac lacks.
    pub missing: BTreeSet<AgentKind>,
    /// Each Claude profile's five hours and week, from its transcripts.
    pub limits: BTreeMap<PathBuf, Limits>,
    pub usage: BTreeMap<PathBuf, crate::core::usage::Usage>,
    /// Each profile's newest conversations, running or not: none listed where
    /// it has none, and no list where they are still looked for.
    pub recent: BTreeMap<PathBuf, Vec<Talk>>,
    /// The session this envai was started from, when a Claude started it.
    pub this_session: Option<String>,
    /// The watch and what it moved.
    pub quarantine: Shelf,
}

impl Seen {
    /// Nothing is known until the loop looks.
    pub(super) fn new() -> Self {
        Self {
            rooms: RoomsSeen::default(),
            newer: None,
            installed: None,
            ides: Vec::new(),
            live: Live::new(),
            login_ends: BTreeMap::new(),
            now: SystemTime::now(),
            utc_offset: None,
            codeglance: Glance::default(),
            codeglance_newest: None,
            weeks: BTreeMap::new(),
            missing: BTreeSet::new(),
            limits: BTreeMap::new(),
            usage: BTreeMap::new(),
            recent: BTreeMap::new(),
            this_session: None,
            quarantine: Shelf::default(),
        }
    }

    /// A Claude that no longer says when its login ends has none to end.
    pub fn learn(&mut self, home: PathBuf, ends: Option<SystemTime>) {
        match ends {
            Some(ends) => self.login_ends.insert(home, ends),
            None => self.login_ends.remove(&home),
        };
    }

    /// A week that could not be counted is said no more.
    pub fn count(&mut self, home: PathBuf, week: Option<Week>) {
        match week {
            Some(week) => self.weeks.insert(home, week),
            None => self.weeks.remove(&home),
        };
    }

    /// A profile that keeps no transcripts any more has no windows to say.
    pub fn measure(&mut self, home: PathBuf, limits: Option<Limits>) {
        match limits {
            Some(limits) => self.limits.insert(home, limits),
            None => self.limits.remove(&home),
        };
    }

    pub fn remember(&mut self, home: PathBuf, talks: Vec<Talk>) {
        self.recent.insert(home, talks);
    }

    /// The installed codeglance and the newer one out, where one is: nothing
    /// is offered for one not installed, or one that does not say its version.
    pub(super) fn codeglance_newer(&self) -> Option<(Version, Version)> {
        let installed = self.codeglance.version.clone()?;
        let newest = self.codeglance_newest.clone()?;
        (newest > installed).then_some((installed, newest))
    }

    /// The week of a profile whose agent has codeglance now.
    pub(super) fn week(&self, profile: &Profile) -> Option<&Week> {
        let on = self.codeglance.on.contains(&profile.home);
        self.weeks.get(&profile.home).filter(|_| on)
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
