//! The list on the left: the profiles, then the agents that have none yet,
//! and which of them is selected. A key moves the selection; the loop hands
//! in a new list after each action, and the selection stays on its row.

use std::cell::Cell;

use super::Here;
use crate::core::agent::AgentKind;
use crate::core::groups::Groups;
use crate::core::profile::{Kind, Link, Profile};

pub struct Rows {
    pub profiles: Vec<Profile>,
    pub selected: usize,
    pub here: Here,
    /// The agents that may be installed or started from here when they have
    /// no profile yet.
    pub offered: Vec<AgentKind>,
    /// How far the details are scrolled. The screen holds it to what there is.
    pub(super) scroll: Cell<u16>,
}

/// One of the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Entry<'a> {
    Profile(&'a Profile),
    Absent(AgentKind),
}

impl Rows {
    /// On the profile that starts where the person is, if one does.
    pub(super) fn new(profiles: Vec<Profile>, here: Here) -> Self {
        let selected = profiles.iter().position(|p| here.starts(&p.home));
        let selected = selected.unwrap_or(0);
        Self {
            profiles,
            selected,
            here,
            offered: Vec::new(),
            scroll: Cell::new(0),
        }
    }

    /// Stays on the same profile, wherever it is in the list now, and on an
    /// absent agent until its first profile takes its place.
    pub fn reload(&mut self, profiles: Vec<Profile>, here: Here) {
        let was = self.current().map(|profile| profile.home.clone());
        let was_absent = self.absent_selected();
        let selected = self.selected;
        self.profiles = profiles;
        self.here = here;
        let found = self.profiles.iter().position(|p| match was_absent {
            Some(kind) => p.agent == kind,
            None => Some(&p.home) == was.as_ref(),
        });
        let absent = was_absent.and_then(|kind| self.absent().iter().position(|k| *k == kind));
        let absent = absent.map(|index| self.profiles.len() + index);
        let kept = selected.min(self.count().saturating_sub(1));
        self.select(found.or(absent).unwrap_or(kept));
    }

    pub(super) fn current(&self) -> Option<&Profile> {
        self.profiles.get(self.selected)
    }

    /// The selected profile's groups; none for a profile envai did not make.
    pub(super) fn groups(&self) -> Groups {
        let record = self.current().and_then(|profile| profile.record.as_ref());
        record.map_or(Groups::new(), |record| record.config.groups.clone())
    }

    pub(super) fn select(&mut self, index: usize) {
        if index != self.selected {
            self.scroll.set(0);
        }
        self.selected = index;
    }

    /// The offered agents envai only starts, of which no profile is listed.
    pub(super) fn absent(&self) -> Vec<AgentKind> {
        let listed = |kind: &AgentKind| self.profiles.iter().any(|p| p.agent == *kind);
        let outside = |kind: &AgentKind| kind.outside().is_some();
        let offered = self.offered.iter().copied();
        offered
            .filter(|kind| outside(kind) && !listed(kind))
            .collect()
    }

    /// The profiles, then the absent agents.
    pub(super) fn count(&self) -> usize {
        self.profiles.len() + self.absent().len()
    }

    /// What stands at this place of the list.
    pub(super) fn entry(&self, n: usize) -> Option<Entry<'_>> {
        match n.checked_sub(self.profiles.len()) {
            None => self.profiles.get(n).map(Entry::Profile),
            Some(past) => self.absent().get(past).copied().map(Entry::Absent),
        }
    }

    /// The absent agent the selection is on, if it is past the profiles.
    pub(super) fn absent_selected(&self) -> Option<AgentKind> {
        match self.entry(self.selected)? {
            Entry::Profile(_) => None,
            Entry::Absent(kind) => Some(kind),
        }
    }

    /// A profile with one folder of its own can be used in no other, and
    /// there it starts unasked.
    pub(super) fn can_be_used_here(&self) -> bool {
        self.current().is_some_and(|profile| {
            let own = profile.own_root();
            own.is_none_or(|root| root == self.here.dir && !self.here.starts(&profile.home))
        })
    }

    /// A profile of its own cannot be the one for everywhere else.
    pub(super) fn can_be_default(&self) -> bool {
        self.current()
            .is_some_and(|profile| profile.kind != Kind::Own && !profile.is_default)
    }

    /// The folder the person is in was told to use the selected profile.
    pub(super) fn is_told_here(&self) -> bool {
        let told = |profile: &Profile| profile.folders.get(&self.here.dir) == Some(&Link::Told);
        self.current().is_some_and(told)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::dashboard::skin::drawn::board;
    use crate::ui::dashboard::{Depth, SKINS};

    #[test]
    fn the_list_has_the_profiles_then_the_absent_agents_and_no_more() {
        let mut rows = board("never-started", SKINS[0], Depth::None).rows;
        let (own, absent) = (rows.profiles.len(), rows.absent());
        assert!(own > 0 && absent.len() > 1);
        let last = rows.profiles.last().unwrap();
        assert_eq!(rows.entry(own - 1), Some(Entry::Profile(last)));
        assert_eq!(rows.entry(own), Some(Entry::Absent(absent[0])));
        assert_eq!(rows.entry(own + 1), Some(Entry::Absent(absent[1])));
        assert_eq!(rows.entry(rows.count()), None);
        rows.selected = own - 1;
        assert_eq!(rows.absent_selected(), None);
        rows.selected = own + 1;
        assert_eq!(rows.absent_selected(), Some(absent[1]));
    }
}
