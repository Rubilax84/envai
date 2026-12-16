//! Each Claude profile's newest conversations, for the dashboard's table of
//! sessions: read away from the screen, since each is the end of a file.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::core::agent::AgentKind;
use crate::core::aside::Aside;
use crate::core::profile::Profile;
use crate::core::talks::{self, Talk};

/// A conversation begun in another window is listed within this.
const AGAIN: Duration = Duration::from_secs(10);

/// How many the table can show.
pub const MOST: usize = 6;

/// The profile's home, and its newest conversations.
pub type Recent = (PathBuf, Vec<Talk>);

pub struct Watch {
    aside: Aside<PathBuf, Recent>,
    asked: Option<Instant>,
    /// Jobs given and not yet answered: while there are any, nothing more
    /// is asked, so a slow pass never leaves a queue behind it.
    outstanding: usize,
}

impl Watch {
    pub fn start() -> Self {
        Self::working(|home: PathBuf| {
            let found = talks::recent(&home, MOST);
            (home, found)
        })
    }

    fn working(work: impl Fn(PathBuf) -> Recent + Send + 'static) -> Self {
        Self {
            aside: Aside::start(work),
            asked: None,
            outstanding: 0,
        }
    }

    pub fn ask(&mut self, profiles: &[Profile]) {
        let claudes = profiles.iter().filter(|p| p.agent == AgentKind::Claude);
        for profile in claudes {
            self.aside.give(profile.home.clone());
            self.outstanding += 1;
        }
        self.asked = Some(Instant::now());
    }

    pub fn is_due(&self) -> bool {
        self.outstanding == 0 && self.asked.is_none_or(|at| at.elapsed() >= AGAIN)
    }

    pub fn done(&mut self) -> Vec<Recent> {
        let answers = self.aside.done();
        self.outstanding = self.outstanding.saturating_sub(answers.len());
        answers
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
        let watch = Watch::working(move |home| {
            let _ = gone.lock().unwrap().recv();
            (home, Vec::new())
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
    fn answered_but_asked_a_moment_ago_is_not_due_and_a_non_claude_profile_is_no_job() {
        let mut watch = Watch::working(|home| (home, Vec::new()));
        let mut codex = claude("/c");
        codex.agent = AgentKind::Codex;
        watch.ask(&[codex]);
        assert_eq!(watch.outstanding, 0, "nothing was given");
        assert!(!watch.is_due(), "asked a moment ago");
        long_ago(&mut watch);
        assert!(watch.is_due());
    }
}
