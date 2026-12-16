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
use crate::core::usage_memo::Memo;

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

/// One profile's usage for the dashboard, read again only when its newest
/// transcript changed since `memo` last saw it.
fn measure(
    memo: &Memo,
    (agent, home, cache_dir): (AgentKind, PathBuf, PathBuf),
    now: SystemTime,
) -> Measured {
    let adapter = agent.adapter();
    let stamp = (adapter.usage_stamp)(&home);
    let usage = memo.answer(&home, now, stamp, || {
        (adapter.usage)(&home, &cache_dir, now)
    });
    (home, usage)
}

pub struct Watch {
    aside: Aside<(AgentKind, PathBuf, PathBuf), Measured>,
    asked: Option<Instant>,
}

impl Watch {
    pub fn start() -> Self {
        Self {
            aside: Aside::start({
                let memo = Memo::default();
                move |job| measure(&memo, job, SystemTime::now())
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{self, File};
    use std::time::Duration;

    fn rollout(percent: u32, now: SystemTime) -> String {
        let at = crate::core::utc::written(now);
        let resets = now
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_secs()
            + 3600;
        format!(
            "{{\"timestamp\":\"{at}Z\",\"type\":\"event_msg\",\"payload\":{{\"type\":\"token_count\",\"rate_limits\":{{\"primary\":{{\"used_percent\":{percent},\"window_minutes\":300,\"resets_at\":{resets}}}}}}}}}\n"
        )
    }

    fn percent(usage: &Usage) -> f64 {
        match usage {
            Usage::Reported { windows, .. } => windows[0].percent,
            other => panic!("{other:?}"),
        }
    }

    fn written(path: &Path, at: SystemTime) {
        File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(at)
            .unwrap();
    }

    #[test]
    fn a_codex_home_is_read_again_only_when_its_newest_rollout_changed() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("codex");
        let day = home.join("sessions/2026/12/05");
        fs::create_dir_all(&day).unwrap();
        let file = day.join("rollout-2026-12-05T10-00-00-a.jsonl");
        let (now, memo) = (SystemTime::now(), Memo::default());
        let at = now - Duration::from_secs(120);
        let job = || (AgentKind::Codex, home.clone(), dir.path().join("cache"));

        fs::write(&file, rollout(10, at)).unwrap();
        written(&file, at);
        assert_eq!(percent(&measure(&memo, job(), now).1), 10.0);

        fs::write(&file, rollout(20, at)).unwrap();
        written(&file, at);
        assert_eq!(
            percent(&measure(&memo, job(), now).1),
            10.0,
            "same stamp: kept"
        );

        written(&file, at + Duration::from_secs(5));
        assert_eq!(
            percent(&measure(&memo, job(), now).1),
            20.0,
            "written: read again"
        );

        fs::write(&file, rollout(30, at)).unwrap();
        written(&file, at + Duration::from_secs(5));
        let late = now + crate::core::usage_memo::KEPT_FOR;
        assert_eq!(
            percent(&measure(&memo, job(), late).1),
            30.0,
            "old: read again"
        );
    }
}
