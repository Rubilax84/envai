//! Each Claude profile's five hours and week, worked out from its own
//! transcripts (`core::limits`): side by side for a list, and away from the
//! screen for the dashboard, which asks again once an answer is stale.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime};

use super::app::App;
use crate::core::agent::AgentKind;
use crate::core::aside::Aside;
use crate::core::limits::{self, FRESH, Limits};
use crate::core::profile::Profile;
use crate::core::usage::Usage;

/// One profile's local usage for the dashboard.
pub type Measured = (PathBuf, Usage);

/// The profiles whose account has these windows.
fn measured(profiles: &[Profile]) -> impl Iterator<Item = &Profile> {
    profiles
        .iter()
        .filter(|profile| profile.agent == AgentKind::Claude)
}

/// One profile's windows now.
pub fn of(app: &App, profile: &Path) -> Option<Limits> {
    limits::of(profile, &app.paths.cache_dir, SystemTime::now())
}

/// Every Claude profile's windows, read side by side: each reads its own
/// transcripts and keeps its own file.
pub fn every(app: &App, profiles: &[Profile]) -> BTreeMap<PathBuf, Limits> {
    std::thread::scope(|scope| {
        let asked: Vec<_> = measured(profiles)
            .map(|profile| scope.spawn(|| (profile.home.clone(), of(app, &profile.home))))
            .collect();
        asked
            .into_iter()
            .filter_map(|asked| asked.join().ok())
            .filter_map(|(home, limits)| Some((home, limits?)))
            .collect()
    })
}

pub struct Watch {
    aside: Aside<(AgentKind, PathBuf, PathBuf), Measured>,
    asked: Option<Instant>,
}

impl Watch {
    pub fn start() -> Self {
        Self {
            aside: Aside::start(|(agent, home, cache_dir): (AgentKind, PathBuf, PathBuf)| {
                let limits = (agent.adapter().usage)(&home, &cache_dir, SystemTime::now());
                (home, limits)
            }),
            asked: None,
        }
    }

    pub fn ask(&mut self, app: &App, profiles: &[Profile]) {
        for profile in profiles {
            let job = (
                profile.agent,
                profile.home.clone(),
                app.paths.cache_dir.clone(),
            );
            self.aside.give(job);
        }
        self.asked = Some(Instant::now());
    }

    /// No sooner than an answer goes stale.
    pub fn is_due(&self) -> bool {
        self.asked.is_none_or(|at| at.elapsed() >= FRESH)
    }

    pub fn done(&self) -> Vec<Measured> {
        self.aside.done()
    }
}
