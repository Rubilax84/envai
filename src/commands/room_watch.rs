//! The agents of a room while it goes on: what they say is shown, and they
//! are stopped once it is over, or once the one it waits for ended or went
//! silent.

use std::path::PathBuf;
use std::process::Child;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Result, bail};

use super::room::Shown;
use crate::core::room::entry::Member;
use crate::core::room::floor;
use crate::core::room::store::Room;
use crate::core::room::turns::State;

pub const LOOK_EVERY: Duration = Duration::from_millis(500);

/// Shows the room until it is summed up, or until the agent it waits for
/// has ended without speaking or has been silent for `limit`.
pub fn follow(room: &Room, party: &mut Party, limit: Duration) -> Result<()> {
    let mut shown = Shown::default();
    let mut turn = Turn::default();
    loop {
        if shown.more(room)? {
            return Ok(());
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
                    "{name} did not speak within {}; its output is in {}\n\
                     What was said is kept. Go on with it: envai room start {}",
                    minutes(limit),
                    party.log_of(name).display(),
                    room.name
                )
            }
        }
        thread::sleep(LOOK_EVERY);
    }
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

/// The agents started for a room.
#[derive(Default)]
pub struct Party {
    started: Vec<(String, Child, PathBuf)>,
}

impl Party {
    pub fn add(&mut self, member: &Member, child: Child, log: PathBuf) {
        self.started.push((member.name.clone(), child, log));
    }

    pub fn names(&self) -> String {
        let names: Vec<&str> = self
            .started
            .iter()
            .map(|(name, ..)| name.as_str())
            .collect();
        names.join(", ")
    }

    /// How the member's agent ended, if it has.
    fn ended(&mut self, name: &str) -> Option<String> {
        let (_, child, _) = self.started.iter_mut().find(|(n, ..)| n == name)?;
        child
            .try_wait()
            .ok()
            .flatten()
            .map(|status| status.to_string())
    }

    fn log_of(&self, name: &str) -> PathBuf {
        let found = self.started.iter().find(|(n, ..)| n == name);
        found.map(|(.., log)| log.clone()).unwrap_or_default()
    }

    /// Lets the agents end by themselves for `grace`, then ends the rest.
    pub fn end(&mut self, grace: Duration) {
        let until = Instant::now() + grace;
        for (name, child, _) in &mut self.started {
            loop {
                match child.try_wait() {
                    Ok(Some(_)) | Err(_) => break,
                    Ok(None) if Instant::now() >= until => {
                        eprintln!("envai: {name} was still running and was stopped");
                        let _ = child.kill();
                        let _ = child.wait();
                        break;
                    }
                    Ok(None) => thread::sleep(LOOK_EVERY),
                }
            }
        }
    }
}

/// No agent outlives the command that started it, whichever way it ends.
impl Drop for Party {
    fn drop(&mut self) {
        self.end(Duration::ZERO);
    }
}

#[cfg(test)]
mod tests {
    use std::process::{Command, Stdio};

    use super::*;
    use crate::core::agent::AgentKind;
    use crate::core::room::entry::Setup;
    use crate::core::room::store::Rooms;
    use crate::core::room::turns::Ending;

    #[test]
    fn a_dropped_party_leaves_no_agent_running() {
        let child = Command::new("sleep").arg("60").spawn().unwrap();
        let pid = child.id().to_string();
        let mut party = Party::default();
        let member = Member {
            name: "a".into(),
            agent: AgentKind::Codex,
        };
        party.add(&member, child, PathBuf::new());
        drop(party);
        let alive = Command::new("kill")
            .args(["-0", &pid])
            .stderr(Stdio::null())
            .status()
            .unwrap();
        assert!(!alive.success());
    }

    /// A room of two whose agents are both `program`.
    fn followed(program: &[&str], limit: Duration) -> (String, Duration) {
        let dir = tempfile::tempdir().unwrap();
        let member = |name: &str| Member {
            name: name.into(),
            agent: AgentKind::Codex,
        };
        let setup = Setup {
            topic: "t".into(),
            members: vec![member("a"), member("b")],
            rounds: 2,
        };
        let room = Rooms::at(dir.path().join("rooms"))
            .open_new("r", setup)
            .unwrap();
        let mut party = Party::default();
        for member in &room.setup.members {
            let child = Command::new(program[0]).args(&program[1..]).spawn();
            let log = format!("/logs/{}.log", member.name).into();
            party.add(member, child.unwrap(), log);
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
