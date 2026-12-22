//! Each profile's newest conversations, for the dashboard's table of
//! sessions: read away from the screen, from the ends of transcripts.

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::core::agent::AgentKind;
use crate::core::aside::Aside;
use crate::core::profile::Profile;
use crate::core::sessions::{Live, Session};
use crate::core::talks::{self, Reader, Talk};

/// A conversation begun in another window is listed within this.
const AGAIN: Duration = Duration::from_secs(10);

/// How many the table can show.
pub const MOST: usize = 6;

/// The profile's home, and its newest conversations.
pub type Recent = (PathBuf, Vec<Talk>);

/// A look at one profile. The reader goes to the worker with what it
/// remembers, and comes back with the answer.
struct Job {
    agent: AgentKind,
    home: PathBuf,
    running: Vec<Session>,
    reader: Box<dyn Reader>,
}

type Answer = (Recent, Box<dyn Reader>);

pub struct Watch {
    aside: Aside<Job, Answer>,
    readers: HashMap<PathBuf, Box<dyn Reader>>,
    asked: Option<Instant>,
    /// The sessions at work when it was asked.
    asked_with: BTreeSet<AtWork>,
}

/// A session at work, by all that tells it from another: the profile's home,
/// its id and its folder.
type AtWork = (PathBuf, String, PathBuf);

fn at_work(live: &Live) -> BTreeSet<AtWork> {
    let of = |(home, sessions): (&PathBuf, &Vec<Session>)| {
        let home = home.clone();
        let sessions = sessions.clone().into_iter();
        sessions.map(move |session| (home.clone(), session.id, session.folder))
    };
    live.iter().flat_map(of).collect()
}

impl Watch {
    pub fn start() -> Self {
        Self::working(|mut job| {
            // Codex's history screen is given what is found here.
            let most = match job.agent {
                AgentKind::Codex => talks::HISTORY,
                AgentKind::Claude | AgentKind::Antigravity => MOST,
            };
            let found = job.reader.recent(&job.home, most, &job.running);
            ((job.home, found), job.reader)
        })
    }

    fn working(work: impl Fn(Job) -> Answer + Send + 'static) -> Self {
        Self {
            readers: HashMap::new(),
            aside: Aside::start(work),
            asked: None,
            asked_with: BTreeSet::new(),
        }
    }

    /// An agent with no history is asked only what its windows at work talk of.
    pub fn ask(&mut self, profiles: &[Profile], live: &Live) {
        for profile in profiles {
            let running = live.get(&profile.home).cloned().unwrap_or_default();
            if running.is_empty() && !talks::has_history(profile.agent) {
                continue;
            }
            let reader = self.readers.remove(&profile.home);
            self.aside.give(Job {
                agent: profile.agent,
                home: profile.home.clone(),
                running,
                reader: reader.unwrap_or_else(|| talks::reader(profile.agent)),
            });
        }
        // Drop profiles that are no longer on the board.
        self.readers.clear();
        self.asked = Some(Instant::now());
        self.asked_with = at_work(live);
    }

    /// Also at once when another session is at work: it is to be named.
    pub fn is_due(&self, live: &Live) -> bool {
        let is_old = self.asked.is_none_or(|at| at.elapsed() >= AGAIN);
        self.aside.is_idle() && (is_old || self.asked_with != at_work(live))
    }

    pub fn done(&mut self) -> Vec<Recent> {
        self.aside
            .done()
            .into_iter()
            .map(|(recent, reader)| {
                self.readers.insert(recent.0.clone(), reader);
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
        let watch = Watch::working(move |job| {
            let _ = gone.lock().unwrap().recv();
            ((job.home, Vec::new()), job.reader)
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
        assert!(watch.is_due(&Live::new()), "never asked: due");
        watch.ask(&[claude("/a"), claude("/b")], &Live::new());
        long_ago(&mut watch);
        assert!(!watch.is_due(&Live::new()), "both jobs unanswered");
        go.send(()).unwrap();
        assert_eq!(collect(&mut watch, 1), 1);
        assert!(!watch.is_due(&Live::new()), "one of two still outstanding");
        go.send(()).unwrap();
        assert_eq!(collect(&mut watch, 1), 1);
        assert!(
            watch.is_due(&Live::new()),
            "all answered and long ago: due again"
        );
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
            watch.ask(std::slice::from_ref(&profile), &Live::new());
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
        watch.ask(&[], &Live::new());
        assert!(watch.readers.is_empty());
    }

    fn runs(home: &str, id: &str, folder: &str) -> Live {
        let session = Session {
            id: id.into(),
            folder: folder.into(),
            since: 0,
            status: None,
            from: None,
            version: None,
            restarts_into: None,
        };
        Live::from([(home.into(), vec![session])])
    }

    fn at_once() -> Watch {
        Watch::working(|job| ((job.home, Vec::new()), job.reader))
    }

    #[test]
    fn answered_but_asked_a_moment_ago_is_not_due_and_an_idle_antigravity_is_no_job() {
        let mut watch = at_once();
        let mut codex = claude("/c");
        codex.agent = AgentKind::Codex;
        watch.ask(std::slice::from_ref(&codex), &Live::new());
        assert!(!watch.aside.is_idle());
        assert_eq!(collect(&mut watch, 1), 1);
        codex.agent = AgentKind::Antigravity;
        watch.ask(std::slice::from_ref(&codex), &Live::new());
        assert!(watch.aside.is_idle(), "nothing was given");
        assert!(!watch.is_due(&Live::new()), "asked a moment ago");
        long_ago(&mut watch);
        assert!(watch.is_due(&Live::new()));
        watch.ask(&[codex], &runs("/c", "", "/garden"));
        assert_eq!(collect(&mut watch, 1), 1, "one at work is");
    }

    #[test]
    fn another_session_at_work_makes_it_due_at_once() {
        let mut watch = at_once();
        let live = runs("/a", "one", "/garden");
        watch.ask(&[claude("/a")], &live);
        assert_eq!(collect(&mut watch, 1), 1);
        assert!(!watch.is_due(&live), "the same one");
        for other in [
            Live::new(),
            runs("/a", "two", "/garden"),
            runs("/a", "one", "/shed"),
            runs("/b", "one", "/garden"),
        ] {
            assert!(watch.is_due(&other), "{other:?}");
        }
    }

    #[test]
    fn a_running_claude_past_the_newest_is_named() {
        let tmp = tempfile::tempdir().unwrap();
        let project = tmp.path().join("projects/-garden");
        std::fs::create_dir_all(&project).unwrap();
        for n in 0..=MOST as u64 {
            let line = format!(
                r#"{{"type":"user","cwd":"/garden","message":{{"content":"Plant tree {n}"}}}}"#
            );
            let path = project.join(format!("t{n}.jsonl"));
            std::fs::write(&path, line).unwrap();
            let file = std::fs::File::options().write(true).open(path).unwrap();
            let when = std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(1000 + n);
            file.set_modified(when).unwrap();
        }
        let home = tmp.path().to_str().unwrap();
        let mut watch = Watch::start();
        watch.ask(&[claude(home)], &runs(home, "t0", "/garden"));
        for _ in 0..500 {
            if let Some((_, talks)) = watch.done().pop() {
                assert_eq!(talks.len(), MOST + 1);
                assert_eq!(talks[MOST].title, "Plant tree 0");
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("no answer")
    }

    #[test]
    fn codex_is_asked_for_its_whole_history() {
        let tmp = tempfile::tempdir().unwrap();
        let day = tmp.path().join("sessions/2026/01/02");
        std::fs::create_dir_all(&day).unwrap();
        for n in 0..=MOST {
            let meta = format!(
                r#"{{"type":"session_meta","payload":{{"id":"c{n}","source":"cli","cwd":"/garden"}}}}"#
            );
            std::fs::write(day.join(format!("rollout-c{n}.jsonl")), meta).unwrap();
        }
        let mut codex = claude(tmp.path().to_str().unwrap());
        codex.agent = AgentKind::Codex;
        let mut watch = Watch::start();
        watch.ask(&[codex], &Live::new());
        for _ in 0..500 {
            if let Some((_, talks)) = watch.done().pop() {
                return assert_eq!(talks.len(), MOST + 1);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("no answer")
    }
}
