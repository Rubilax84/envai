//! Each profile's usage: Claude's five hours and week as Anthropic counts
//! them, asked of the profile's own Claude Code, or estimated from its
//! transcripts (`core::limits`); Antigravity's asked of `agy`; Codex's read
//! from its local files. Side by side for a list, and away from the screen
//! for the dashboard, which asks again once an answer is stale or a reset it
//! shows has passed.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime};

use super::app::App;
use super::usage::side_by_side;
use crate::core::agent::AgentKind;
use crate::core::aside::Aside;
use crate::core::limits::{ASKED_AGAIN, AT_A_GLANCE, FRESH, Limits};
use crate::core::own_program::OwnProgram;
use crate::core::profile::Profile;
use crate::core::usage::{Subject, Usage, claude_windows};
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

/// What is asked to tell the usage of `profile`.
pub fn subject(app: &App, profile: &Profile) -> Subject {
    asked_of(app, &profile.home, OwnProgram::of(profile, &app.paths))
}

/// The same for the profile at `home`; one envai does not know runs the
/// agent's own command.
pub fn subject_at(app: &App, home: &Path) -> Subject {
    let profiles = app.profiles().ok();
    let known = profiles.as_ref().and_then(|profiles| profiles.at(home));
    match known {
        Some(profile) => subject(app, profile),
        None => asked_of(app, home, OwnProgram::OnPath),
    }
}

fn asked_of(app: &App, profile: &Path, program: OwnProgram) -> Subject {
    Subject {
        profile: profile.to_path_buf(),
        home: app.home().to_path_buf(),
        cache_dir: app.paths.cache_dir.clone(),
        program,
    }
}

/// One profile's windows now.
pub fn of(app: &App, profile: &Path) -> Option<Limits> {
    claude_windows(&subject_at(app, profile), SystemTime::now(), ASKED_AGAIN)
}

/// Every Claude profile's windows, for a list that is worth no wait: each is
/// asked only where what it told last is old for a glance.
pub fn every(app: &App, profiles: &[Profile]) -> BTreeMap<PathBuf, Limits> {
    let now = SystemTime::now();
    let subjects: Vec<_> = measured(profiles).map(|it| subject(app, it)).collect();
    let windows = side_by_side(&subjects, |subject| {
        claude_windows(subject, now, AT_A_GLANCE)
    });
    let homes = subjects.into_iter().map(|subject| subject.profile);
    homes
        .zip(windows)
        .filter_map(|(home, limits)| Some((home, limits?)))
        .collect()
}

/// A look at one profile's usage, for the worker beside the screen.
struct Job {
    agent: AgentKind,
    subject: Subject,
    look: Look,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Look {
    /// What it told last, shown until it answers.
    Told,
    Now,
}

/// One profile's usage for the dashboard, read again only when its newest
/// transcript changed since `memo` last saw it; none where only what it told
/// last was looked for and there is nothing.
fn measure(memo: &Memo, job: Job, now: SystemTime) -> Option<Measured> {
    let Job {
        agent,
        subject,
        look,
    } = job;
    let adapter = agent.adapter();
    let usage = match look {
        Look::Told => adapter.usage_told?(&subject, now)?,
        Look::Now => {
            let stamp = (adapter.usage_stamp)(&subject.profile);
            memo.answer(&subject.profile, now, stamp, || {
                (adapter.usage)(&subject, now)
            })
        }
    };
    Some((subject.profile, usage))
}

pub struct Watch {
    aside: Aside<Job, Option<Measured>>,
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
        for (look, profile) in looks(profiles, self.asked.is_none()) {
            self.aside.give(Job {
                agent: profile.agent,
                subject: subject(app, profile),
                look,
            });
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
        self.aside.done().into_iter().flatten().collect()
    }
}

/// What to look at, in this order: at `first` what the slowest agents told
/// last, then the other agents, then the slowest. They are asked one after
/// another, so none waits for a slower one.
fn looks(profiles: &[Profile], first: bool) -> impl Iterator<Item = (Look, &Profile)> {
    let is_slow = |profile: &&Profile| profile.agent.adapter().usage_told.is_some();
    let (slow, quick): (Vec<_>, Vec<_>) = profiles.iter().partition(is_slow);
    let told = slow.clone().into_iter().filter(move |_| first);
    let told = told.map(|profile| (Look::Told, profile));
    told.chain(quick.into_iter().chain(slow).map(|it| (Look::Now, it)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::limits::{Window, kept_at};
    use crate::core::profile::Kind;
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

    /// A look at the profile at `home`, envai's cache beside it.
    fn job(agent: AgentKind, home: &Path, look: Look) -> Job {
        Job {
            agent,
            subject: Subject {
                profile: home.to_path_buf(),
                home: home.to_path_buf(),
                cache_dir: home.with_file_name("cache"),
                program: OwnProgram::OnPath,
            },
            look,
        }
    }

    #[test]
    fn what_claude_told_last_is_shown_first_where_there_is_any() {
        let dir = tempfile::tempdir().unwrap();
        let (home, memo) = (dir.path().join("claude"), Memo::default());
        let now = SystemTime::now();
        let told = |agent| measure(&memo, job(agent, &home, Look::Told), now);
        assert!(told(AgentKind::Claude).is_none(), "it never told any");
        assert!(told(AgentKind::Codex).is_none(), "it answers at once");
        let share = |reported| Window {
            reported: Some(reported),
            ..Window::default()
        };
        let windows = Limits {
            five_hours: share(12),
            week: share(34),
            observed: Some(utc::unix_seconds(now) - 600),
        };
        let kept = serde_json::json!({
            "version": 1, "at": 0, "files": {},
            "heard": {"asked": 0, "silent": false, "told": windows},
        });
        let file = kept_at(&dir.path().join("cache"), &home);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, kept.to_string()).unwrap();
        let (of, usage) = told(AgentKind::Claude).unwrap();
        assert_eq!((of, usage.claude_windows()), (home.clone(), Some(windows)));
        assert!(matches!(usage, Usage::Server { .. }));
    }

    fn profile(agent: AgentKind, name: &str) -> Profile {
        Profile {
            agent,
            name: name.into(),
            kind: Kind::Found,
            home: name.into(),
            identity: Default::default(),
            record: None,
            folders: BTreeMap::new(),
            is_default: false,
        }
    }

    #[test]
    fn claude_is_looked_at_last_and_what_it_told_first_only_at_the_start() {
        use AgentKind::{Antigravity, Claude, Codex};
        let profiles = [
            profile(Claude, "a"),
            profile(Codex, "b"),
            profile(Claude, "c"),
            profile(Antigravity, "d"),
        ];
        let order = |first| -> Vec<_> {
            looks(&profiles, first)
                .map(|(look, profile)| (look, profile.name.as_str()))
                .collect()
        };
        let now = [
            (Look::Now, "b"),
            (Look::Now, "d"),
            (Look::Now, "a"),
            (Look::Now, "c"),
        ];
        assert_eq!(order(false), now);
        let told = [(Look::Told, "a"), (Look::Told, "c")];
        assert_eq!(order(true), [&told[..], &now[..]].concat());
    }

    #[test]
    fn a_look_that_found_nothing_is_an_answer_and_no_usage() {
        let mut watch = Watch::start();
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("claude");
        watch.aside.give(job(AgentKind::Claude, &home, Look::Told));
        asked(&mut watch, FRESH, 1_000);
        assert!(!watch.is_due([], 1_000), "it is to come");
        let until = Instant::now() + Duration::from_secs(10);
        while !watch.is_due([], 1_000) && Instant::now() < until {
            assert!(watch.done().is_empty());
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(watch.is_due([], 1_000));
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
        let read = |now| measure(&memo, job(AgentKind::Codex, &home, Look::Now), now);
        let read = |now| percent(&read(now).unwrap().1);

        fs::write(&file, rollout(10, at)).unwrap();
        written(&file, at);
        assert_eq!(read(now), 10.0);

        fs::write(&file, rollout(20, at)).unwrap();
        written(&file, at);
        assert_eq!(read(now), 10.0, "same stamp: kept");

        written(&file, at + Duration::from_secs(5));
        assert_eq!(read(now), 20.0, "written: read again");

        fs::write(&file, rollout(30, at)).unwrap();
        written(&file, at + Duration::from_secs(5));
        let late = now + crate::core::usage_memo::KEPT_FOR;
        assert_eq!(read(late), 30.0, "old: read again");
    }

    fn reset_at(resets: i64) -> Usage {
        let window = Window {
            resets: Some(resets),
            ..Window::default()
        };
        Usage::Server {
            windows: Limits {
                five_hours: window,
                week: Window::default(),
                observed: None,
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
            aside: Aside::start(move |job: Job| {
                let _ = gone.recv();
                Some((job.subject.profile, Usage::Unavailable))
            }),
            asked: None,
        };
        watch
            .aside
            .give(job(AgentKind::Codex, Path::new("/c"), Look::Now));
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
