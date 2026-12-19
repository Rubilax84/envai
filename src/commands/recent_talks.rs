//! Each profile's newest conversations, for the dashboard's table of
//! sessions: read away from the screen, from the ends of transcripts.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::core::agent::AgentKind;
use crate::core::aside::Aside;
use crate::core::profile::Profile;
use crate::core::talks::{self, CodexHistory, Talk};

/// A conversation begun in another window is listed within this.
const AGAIN: Duration = Duration::from_secs(10);

/// How many the table can show.
pub const MOST: usize = 6;

/// The profile's home, and its newest conversations.
pub type Recent = (PathBuf, Vec<Talk>);

type Job = (AgentKind, PathBuf, CodexHistory);

pub struct Watch {
    aside: Aside<Job, (Recent, CodexHistory)>,
    /// Each profile's cache goes to the worker and returns with its answer.
    histories: HashMap<PathBuf, CodexHistory>,
    asked: Option<Instant>,
    /// Jobs given and not yet answered: while there are any, nothing more
    /// is asked, so a slow pass never leaves a queue behind it.
    outstanding: usize,
}

impl Watch {
    pub fn start() -> Self {
        Self::working(|(agent, home, mut history)| {
            let found = match agent {
                AgentKind::Claude => talks::recent(&home, MOST),
                AgentKind::Codex => history.recent(&home, talks::HISTORY),
                AgentKind::Antigravity => Vec::new(),
            };
            ((home, found), history)
        })
    }

    fn working(work: impl Fn(Job) -> (Recent, CodexHistory) + Send + 'static) -> Self {
        Self {
            histories: HashMap::new(),
            aside: Aside::start(work),
            asked: None,
            outstanding: 0,
        }
    }

    pub fn ask(&mut self, profiles: &[Profile]) {
        for profile in profiles.iter().filter(|p| talks::has_history(p.agent)) {
            let history = self.histories.remove(&profile.home).unwrap_or_default();
            self.aside
                .give((profile.agent, profile.home.clone(), history));
            self.outstanding += 1;
        }
        // Drop profiles that are no longer on the board.
        self.histories.clear();
        self.asked = Some(Instant::now());
    }

    pub fn is_due(&self) -> bool {
        self.outstanding == 0 && self.asked.is_none_or(|at| at.elapsed() >= AGAIN)
    }

    pub fn done(&mut self) -> Vec<Recent> {
        let answers = self.aside.done();
        self.outstanding = self.outstanding.saturating_sub(answers.len());
        answers
            .into_iter()
            .map(|(recent, history)| {
                self.histories.insert(recent.0.clone(), history);
                recent
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Sender, channel};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use super::*;
    use crate::core::identity::Identity;
    use crate::core::profile::Kind;

    fn claude(home: &str) -> Profile {
        Profile {
            name: home.into(),
            agent: AgentKind::Claude,
            kind: Kind::Found,
            home: home.into(),
            identity: Identity::default(),
            record: None,
            folders: Default::default(),
            is_default: false,
        }
    }

    /// A watch whose work waits for a go on the returned sender.
    fn held() -> (Watch, Sender<()>) {
        let (go, gone) = channel::<()>();
        let gone = Arc::new(Mutex::new(gone));
        let watch = Watch::working(move |(_, home, history)| {
            let _ = gone.lock().unwrap().recv();
            ((home, Vec::new()), history)
        });
        (watch, go)
    }

    fn long_ago(watch: &mut Watch) {
        watch.asked = Instant::now().checked_sub(AGAIN * 2);
    }

    fn collect(watch: &mut Watch, count: usize) -> usize {
        let mut seen = 0;
        for _ in 0..500 {
            seen += watch.done().len();
            if seen >= count {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        seen
    }

    #[test]
    fn nothing_is_asked_while_an_answer_is_outstanding_however_long_ago_it_was_asked() {
        let (mut watch, go) = held();
        assert!(watch.is_due(), "never asked: due");
        watch.ask(&[claude("/a"), claude("/b")]);
        long_ago(&mut watch);
        assert!(!watch.is_due(), "both jobs unanswered");
        go.send(()).unwrap();
        assert_eq!(collect(&mut watch, 1), 1);
        assert!(!watch.is_due(), "one of two still outstanding");
        go.send(()).unwrap();
        assert_eq!(collect(&mut watch, 1), 1);
        assert!(watch.is_due(), "all answered and long ago: due again");
    }

    #[test]
    fn the_watch_keeps_only_current_profiles_and_reuses_their_rollouts() {
        let tmp = tempfile::tempdir().unwrap();
        let mut profile = claude("fern");
        profile.agent = AgentKind::Codex;
        profile.home = tmp.path().to_owned();
        let day = profile.home.join("sessions/2026/01/01");
        std::fs::create_dir_all(&day).unwrap();
        let file = day.join("rollout-fern.jsonl");
        std::fs::write(
            &file,
            r#"{"type":"session_meta","payload":{"id":"fern","cwd":"/garden"}}
{"type":"event_msg","payload":{"type":"user_message","message":"Plant trees"}}"#,
        )
        .unwrap();
        let mut watch = Watch::start();
        let mut read = || {
            watch.ask(std::slice::from_ref(&profile));
            for _ in 0..500 {
                if let Some((_, talks)) = watch.done().pop() {
                    return talks;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            panic!("no answer")
        };
        assert_eq!(read()[0].title, "Plant trees");
        std::fs::write(&file, "").unwrap();
        assert_eq!(read()[0].title, "Plant trees");
        watch.ask(&[]);
        assert!(watch.histories.is_empty());
    }

    #[test]
    fn answered_but_asked_a_moment_ago_is_not_due_and_antigravity_is_no_job() {
        let mut watch = Watch::working(|(_, home, history)| ((home, Vec::new()), history));
        let mut codex = claude("/c");
        codex.agent = AgentKind::Codex;
        watch.ask(std::slice::from_ref(&codex));
        assert_eq!(watch.outstanding, 1);
        assert_eq!(collect(&mut watch, 1), 1);
        codex.agent = AgentKind::Antigravity;
        watch.ask(&[codex]);
        assert_eq!(watch.outstanding, 0, "nothing was given");
        assert!(!watch.is_due(), "asked a moment ago");
        long_ago(&mut watch);
        assert!(watch.is_due());
    }
}
