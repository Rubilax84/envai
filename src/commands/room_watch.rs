//! The agents of a room while it goes on: what they say is shown, and they
//! are stopped once it is over or called off, or once the one it waits for
//! ended or went silent.

use std::io::{self, Write};
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use rustix::process::Signal;

use super::room::Shown;
use super::room_signals::CalledOff;
use crate::core::bounded::signal_group;
use crate::core::room::entry::Member;
use crate::core::room::floor;
use crate::core::room::store::Room;
use crate::core::room::turns::State;

pub const LOOK_EVERY: Duration = Duration::from_millis(500);
/// How often agents that are to end are looked at.
const STEP: Duration = Duration::from_millis(50);
/// How long an agent told to end has to do so before it is killed.
const TO_LEAVE: Duration = Duration::from_secs(2);

/// Shows the room until it is summed up, or until it is called off or the
/// agent it waits for has ended without speaking or has been silent for `limit`.
pub fn follow(room: &Room, party: &mut Party, limit: Duration) -> Result<()> {
    let mut shown = Shown::default();
    let mut turn = Turn::default();
    loop {
        if shown.more(room)? {
            return Ok(());
        }
        if party.called_off.came() {
            bail!("the room was stopped. {}", go_on(room))
        }
        let state = floor::stands(room)?;
        if let Some(at) = state.awaited() {
            let name = &room.setup.members[at].name;
            if let Some(gone) = party.ended(name) {
                // It may have spoken just before it ended.
                if shown.more(room)? {
                    return Ok(());
                }
                bail!(
                    "{name} ended without speaking ({gone}); its output is in {}",
                    party.log_of(name).display()
                )
            }
            if turn.lasts(&state, Instant::now()) >= limit {
                bail!(
                    "{name} did not speak within {}; its output is in {}\n{}",
                    minutes(limit),
                    party.log_of(name).display(),
                    go_on(room)
                )
            }
        }
        thread::sleep(LOOK_EVERY);
    }
}

fn go_on(room: &Room) -> String {
    let name = &room.name;
    format!("What was said is kept. Go on with it: envai room start {name}")
}

pub fn minutes(limit: Duration) -> String {
    match limit.as_secs() / 60 {
        1 => "1 minute".into(),
        many => format!("{many} minutes"),
    }
}

/// Since when the room has waited where it stands. Counted here and not from
/// the log, so that a room gone on with later gives a whole turn.
#[derive(Default)]
struct Turn(Option<(State, Instant)>);

impl Turn {
    fn lasts(&mut self, state: &State, now: Instant) -> Duration {
        match &self.0 {
            Some((same, since)) if same == state => now.duration_since(*since),
            _ => {
                self.0 = Some((state.clone(), now));
                Duration::ZERO
            }
        }
    }
}

/// One member's agent. It leads a process group of its own, so that what it
/// started in that group is stopped with it.
struct Started {
    name: String,
    child: Child,
    log: PathBuf,
    ended: Option<ExitStatus>,
}

impl Started {
    /// How it ended, if it has. What it left running is killed the moment
    /// that is seen, and not later: the group's number may be another's then.
    fn ended(&mut self) -> Option<ExitStatus> {
        if self.ended.is_none() {
            self.ended = self.child.try_wait().ok().flatten();
            if self.ended.is_some() {
                signal_group(&self.child, Signal::KILL);
            }
        }
        self.ended
    }

    fn runs(&mut self) -> bool {
        self.ended().is_none()
    }

    fn kill(&mut self) {
        if self.runs() {
            signal_group(&self.child, Signal::KILL);
            self.ended = self.child.wait().ok();
        }
    }
}

/// The agents started for a room.
pub struct Party {
    started: Vec<Started>,
    called_off: CalledOff,
}

impl Party {
    /// With no agents yet, and over once `called_off` came.
    pub fn new(called_off: CalledOff) -> Self {
        Self {
            started: Vec::new(),
            called_off,
        }
    }

    pub fn start(&mut self, member: &Member, command: &mut Command, log: PathBuf) -> Result<()> {
        let child = command.process_group(0).spawn();
        let title = member.agent.agent().title();
        self.started.push(Started {
            name: member.name.clone(),
            child: child.with_context(|| format!("cannot start {title}"))?,
            log,
            ended: None,
        });
        Ok(())
    }

    pub fn names(&self) -> String {
        let names: Vec<&str> = self.started.iter().map(|it| it.name.as_str()).collect();
        names.join(", ")
    }

    /// How the member's agent ended, if it has.
    fn ended(&mut self, name: &str) -> Option<String> {
        let agent = self.started.iter_mut().find(|it| it.name == name)?;
        agent.ended().map(|status| status.to_string())
    }

    fn log_of(&self, name: &str) -> PathBuf {
        let found = self.started.iter().find(|it| it.name == name);
        found.map(|it| it.log.clone()).unwrap_or_default()
    }

    /// Lets the agents end by themselves for `grace`, or until the room is
    /// called off, then ends the rest.
    pub fn end(&mut self, grace: Duration) {
        let until = Instant::now() + grace;
        while Instant::now() < until && !self.called_off.came() && self.any_runs() {
            thread::sleep(STEP);
        }
        let mut left: Vec<&mut Started> = self.started.iter_mut().collect();
        left.retain_mut(|it| it.runs());
        for agent in &left {
            signal_group(&agent.child, Signal::TERM);
            // Not `eprintln!`, which panics where the terminal is gone.
            let name = &agent.name;
            let _ = writeln!(
                io::stderr(),
                "envai: {name} was still running and was stopped"
            );
        }
        let until = Instant::now() + TO_LEAVE;
        while Instant::now() < until && left.iter_mut().any(|it| it.runs()) {
            thread::sleep(STEP);
        }
        for agent in left {
            agent.kill();
        }
    }

    fn any_runs(&mut self) -> bool {
        self.started.iter_mut().any(Started::runs)
    }
}

/// No agent outlives the command that started it: however the command
/// returns, and on any signal that can be caught (`room_signals`). Not where
/// envai itself is killed outright (SIGKILL, a power cut), and not what an
/// agent started in a process group of its own.
impl Drop for Party {
    fn drop(&mut self) {
        self.end(Duration::ZERO);
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::process::Stdio;

    use super::*;
    use crate::core::agent::AgentKind;
    use crate::core::room::entry::Setup;
    use crate::core::room::store::Rooms;
    use crate::core::room::turns::Ending;

    #[test]
    fn a_dropped_party_leaves_no_agent_running() {
        let mut party = party_of("a", &["sleep", "60"]);
        let pid = party.started[0].child.id().to_string();
        drop(party_of("gone", &["true"]));
        party.end(Duration::ZERO);
        assert!(!is_alive(&pid));
        drop(party);
        let party = party_of("a", &["sleep", "60"]);
        let pid = party.started[0].child.id().to_string();
        drop(party);
        assert!(!is_alive(&pid));
    }

    fn member(name: &str) -> Member {
        Member {
            name: name.into(),
            agent: AgentKind::Codex,
        }
    }

    fn command(program: &[&str]) -> Command {
        let mut command = Command::new(program[0]);
        command.args(&program[1..]);
        command
    }

    fn party_of(name: &str, program: &[&str]) -> Party {
        let mut party = Party::new(CalledOff::default());
        let started = party.start(&member(name), &mut command(program), PathBuf::new());
        started.unwrap();
        party
    }

    fn is_alive(pid: &str) -> bool {
        let mut kill = Command::new("kill");
        kill.args(["-0", pid]).stderr(Stdio::null());
        kill.status().unwrap().success()
    }

    /// What `file` says once something is in it.
    fn written(file: &Path) -> String {
        for _ in 0..400 {
            let text = std::fs::read_to_string(file).unwrap_or_default();
            if text.ends_with('\n') {
                return text.trim().to_owned();
            }
            thread::sleep(Duration::from_millis(25));
        }
        panic!("{} was not written", file.display())
    }

    /// Whether `pid` is gone, looked at for a while: one whose parent is
    /// gone is there until the system's first process has waited for it.
    fn goes(pid: &str) -> bool {
        (0..200).any(|_| {
            thread::sleep(Duration::from_millis(25));
            !is_alive(pid)
        })
    }

    #[test]
    fn what_an_agent_started_is_stopped_with_it_though_neither_heeds_a_request() {
        let dir = tempfile::tempdir().unwrap();
        let told = dir.path().join("pid");
        let script = format!(
            "trap '' TERM; sleep 60 & echo $! > '{}'; wait; sleep 60",
            told.display()
        );
        let mut party = party_of("a", &["/bin/sh", "-c", &script]);
        let below = written(&told);
        let agent = party.started[0].child.id().to_string();
        assert!(is_alive(&below));
        let asked = Instant::now();
        party.end(Duration::ZERO);
        assert!(asked.elapsed() >= TO_LEAVE, "it was given time to leave");
        assert!(!is_alive(&agent) && goes(&below));
    }

    #[test]
    fn what_an_agent_that_ended_by_itself_left_running_is_stopped_too() {
        let dir = tempfile::tempdir().unwrap();
        let told = dir.path().join("pid");
        let script = format!("sleep 60 & echo $! > '{}'", told.display());
        let leaves = || party_of("a", &["/bin/sh", "-c", &script]);
        let mut seen = leaves();
        let below = written(&told);
        while seen.ended("a").is_none() {
            thread::sleep(STEP);
        }
        assert!(goes(&below), "once it is seen to have ended");
        std::fs::remove_file(&told).unwrap();
        let mut unseen = leaves();
        let below = written(&told);
        thread::sleep(Duration::from_millis(300));
        assert!(is_alive(&below));
        unseen.end(Duration::ZERO);
        assert!(goes(&below));
    }

    #[test]
    fn agents_that_heed_a_request_to_leave_are_not_waited_for() {
        let mut party = party_of("a", &["sleep", "60"]);
        let asked = Instant::now();
        party.end(Duration::ZERO);
        assert!(asked.elapsed() < TO_LEAVE);
    }

    #[test]
    fn agents_are_let_end_by_themselves_unless_the_room_is_called_off() {
        let dir = tempfile::tempdir().unwrap();
        let done = dir.path().join("done");
        let script = format!("sleep 0.5; echo yes > '{}'", done.display());
        let mut party = party_of("a", &["/bin/sh", "-c", &script]);
        party.end(Duration::from_secs(60));
        assert_eq!(written(&done), "yes");

        let mut party = party_of("a", &["sleep", "60"]);
        party.called_off.call();
        let asked = Instant::now();
        party.end(Duration::from_secs(60));
        assert!(asked.elapsed() < Duration::from_secs(20));
    }

    #[test]
    fn an_agent_that_cannot_be_started_is_told_by_its_name() {
        let mut party = Party::new(CalledOff::default());
        let mut missing = command(&["/nowhere/codex"]);
        let error = party.start(&member("a"), &mut missing, PathBuf::new());
        let error = error.unwrap_err().to_string();
        assert!(error.contains("cannot start Codex"), "{error}");
        assert_eq!(party.names(), "");
    }

    /// A room of two whose agents are both `program`.
    fn followed(program: &[&str], limit: Duration) -> (String, Duration) {
        followed_until(program, limit, CalledOff::default())
    }

    fn followed_until(
        program: &[&str],
        limit: Duration,
        called_off: CalledOff,
    ) -> (String, Duration) {
        let dir = tempfile::tempdir().unwrap();
        let setup = Setup {
            topic: "t".into(),
            members: vec![member("a"), member("b")],
            rounds: 2,
        };
        let room = Rooms::at(dir.path().join("rooms"))
            .open_new("r", setup)
            .unwrap();
        let mut party = Party::new(called_off);
        for member in &room.setup.members {
            let log = format!("/logs/{}.log", member.name).into();
            let started = party.start(member, &mut command(program), log);
            started.unwrap();
        }
        let started = Instant::now();
        let failed = follow(&room, &mut party, limit).unwrap_err();
        (failed.to_string(), started.elapsed())
    }

    #[test]
    fn a_member_that_stays_silent_is_not_waited_for_past_the_limit() {
        let limit = Duration::from_millis(700);
        let (said, took) = followed(&["sleep", "60"], limit);
        assert!(said.starts_with("a did not speak within"), "{said}");
        assert!(said.contains("/logs/a.log"), "{said}");
        assert!(said.ends_with("envai room start r"), "{said}");
        assert!(took >= limit && took < Duration::from_secs(20), "{took:?}");
    }

    #[test]
    fn a_room_called_off_is_followed_no_further() {
        let called_off = CalledOff::default();
        let calls = called_off.clone();
        let caller = thread::spawn(move || {
            thread::sleep(Duration::from_millis(300));
            calls.call();
        });
        let limit = Duration::from_secs(60);
        let (said, took) = followed_until(&["sleep", "60"], limit, called_off);
        caller.join().unwrap();
        assert!(said.starts_with("the room was stopped"), "{said}");
        assert!(said.ends_with("envai room start r"), "{said}");
        assert!(took < Duration::from_secs(20), "{took:?}");
    }

    #[test]
    fn a_member_that_ended_is_told_as_ended_whatever_the_limit() {
        let (said, _) = followed(&["true"], Duration::from_secs(60));
        assert!(said.starts_with("a ended without speaking"), "{said}");
    }

    #[test]
    fn each_turn_and_the_summary_are_given_the_whole_time() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let speaks = |speaker, round| State::Turn { speaker, round };
        // By the member that spoke last: the same one, another turn.
        let summary = State::Closed {
            ending: Ending::Consensus,
            scribe: 0,
            summary_due: true,
        };
        let mut turn = Turn::default();
        assert_eq!(turn.lasts(&speaks(0, 1), at(0)), Duration::ZERO);
        assert_eq!(turn.lasts(&speaks(0, 1), at(9)), Duration::from_secs(9));
        assert_eq!(turn.lasts(&speaks(1, 1), at(10)), Duration::ZERO);
        assert_eq!(turn.lasts(&speaks(0, 2), at(15)), Duration::ZERO);
        assert_eq!(turn.lasts(&summary, at(20)), Duration::ZERO);
        assert_eq!(turn.lasts(&summary, at(23)), Duration::from_secs(3));
    }

    #[test]
    fn a_limit_is_told_in_minutes() {
        assert_eq!(minutes(Duration::from_secs(60)), "1 minute");
        assert_eq!(minutes(Duration::from_secs(600)), "10 minutes");
    }
}
