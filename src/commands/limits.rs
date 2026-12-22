//! Each profile's usage: Claude's five hours and week as Anthropic counts
//! them, asked with the profile's login, or estimated from its transcripts
//! (`core::limits`); Antigravity's asked of `agy`; Codex's read from its
//! local files. Side by side
//! for a list, and away from the screen for the dashboard, which asks again
//! once an answer is stale or a reset it shows has passed.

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
use crate::core::utc;

/// One profile's usage for the dashboard.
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
    asked: Option<Asked>,
}

/// When the last batch was sent: by the monotonic clock for its age, and in
/// seconds of the Unix time to set against the resets the answers name.
#[derive(Clone, Copy)]
struct Asked {
    at: Instant,
    unix: i64,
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
        self.asked = Some(Asked {
            at: Instant::now(),
            unix: utc::unix_seconds(SystemTime::now()),
        });
    }

    /// Never while an answer is still to come, so slow answers leave no queue.
    /// No sooner than an answer goes stale, unless a reset one of the
    /// `shown` answers names has passed by `now` (Unix seconds) since the
    /// last batch was sent. A reset already past when it was sent is waiting
    /// on that batch, so a slow answer never brings a batch per look.
    pub fn is_due<'a>(&self, shown: impl IntoIterator<Item = &'a Usage>, now: i64) -> bool {
        let Some(asked) = self.asked else {
            return true;
        };
        if !self.aside.is_idle() {
            return false;
        }
        asked.at.elapsed() >= FRESH
            || shown
                .into_iter()
                .any(|usage| usage.outdated_at(now) && !usage.outdated_at(asked.unix))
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

    fn reset_at(resets: i64) -> Usage {
        let window = limits::Window {
            resets: Some(resets),
            ..limits::Window::default()
        };
        Usage::Server {
            windows: Limits {
                five_hours: window,
                week: limits::Window::default(),
            },
        }
    }

    fn asked(watch: &mut Watch, ago: Duration, unix: i64) {
        watch.asked = Some(Asked {
            at: Instant::now() - ago,
            unix,
        });
    }

    #[test]
    fn a_passed_reset_brings_one_early_batch_even_while_its_answer_is_slow() {
        let mut watch = Watch::start();
        assert!(watch.is_due([], 1_000), "never asked: due");
        asked(&mut watch, Duration::ZERO, 1_000);
        let shown = [reset_at(1_005)];
        assert!(!watch.is_due(&shown, 1_004), "reset still ahead");
        // The provider is slow: the shown answer keeps naming 1_005 while
        // the dashboard looks every second for half a minute.
        let mut batches = 0;
        for now in 1_005..1_035 {
            if watch.is_due(&shown, now) {
                batches += 1;
                asked(&mut watch, Duration::ZERO, now);
            }
        }
        assert_eq!(batches, 1, "one batch for the reset, none per look");
    }

    #[test]
    fn while_an_answer_is_to_come_no_batch_is_due_however_late_it_is() {
        let (go, gone) = std::sync::mpsc::channel::<()>();
        let mut watch = Watch {
            aside: Aside::start(move |(_, home, _)| {
                let _ = gone.recv();
                (home, Usage::Unavailable)
            }),
            asked: None,
        };
        let job = (AgentKind::Codex, PathBuf::from("/c"), PathBuf::new());
        watch.aside.give(job);
        asked(&mut watch, FRESH * 3, 1_000);
        let shown = [reset_at(1_005)];
        assert!(
            !watch.is_due(&shown, 1_200),
            "stale and reset, yet waited for"
        );
        go.send(()).unwrap();
        while watch.done().is_empty() {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(watch.is_due(&shown, 1_200), "answered: due at once");
    }

    #[test]
    fn with_no_reset_passed_a_batch_is_sent_every_minute_still() {
        let mut watch = Watch::start();
        let shown = [reset_at(5_000), Usage::Unavailable];
        asked(&mut watch, Duration::from_secs(1), 1_000);
        assert!(!watch.is_due(&shown, 1_001), "a second ago");
        assert!(!watch.is_due([], 1_001), "nothing shown yet");
        asked(&mut watch, FRESH + Duration::from_secs(1), 1_000);
        assert!(watch.is_due(&shown, 1_061), "stale: due again");
    }
}
