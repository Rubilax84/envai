//! `envai room start`: each member's agent started the way envai starts it in
//! this folder (its profile, its checks), told to take part in the room, and
//! watched until the room is summed up or an agent it waits for is gone.

use std::ffi::OsString;
use std::fs::{File, OpenOptions};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};

use super::app::App;
use super::room::{Shown, awaited};
use super::room_server;
use super::scan;
use crate::core::agent::AgentKind;
use crate::core::fsutil::{PRIVATE_FILE, private_dir, tilde};
use crate::core::room::entry::Member;
use crate::core::room::guests::{self, Server};
use crate::core::room::store::{Room, Rooms};

const LOOK_EVERY: Duration = Duration::from_millis(500);
/// How long the agents are given to end by themselves once all is said.
const WIND_DOWN: Duration = Duration::from_secs(30);
const LOGS: &str = "agents";

pub fn run(app: &App, rooms: &Rooms, room: &Room) -> Result<()> {
    let envai = std::env::current_exe().context("cannot tell where envai is")?;
    if awaited(room)?.is_none() {
        bail!(
            "the room {name} is closed: read it with envai room show {name}",
            name = room.name
        )
    }
    let server = Server::for_one_run(server_command(&envai, rooms.dir()));
    for member in &room.setup.members {
        room_server::check(app, member.agent, &envai)?;
    }
    // Before the scan below, which stops an agent whose server is gone.
    for member in &room.setup.members {
        room_server::connect(app, member.agent, &envai)?;
    }
    // Every check is made before any agent starts.
    let mut commands = Vec::new();
    for member in &room.setup.members {
        let guest = guests::of(member.agent);
        let args = guest.args(&guests::prompt(&room.name, &member.name), &server);
        commands.push((member, agent_command(app, &envai, member.agent, &args)?));
    }
    let logs = room.dir.join(LOGS);
    private_dir(&logs)?;
    let mut party = Party::default();
    for (member, command) in commands {
        let log = logs.join(format!("{}.log", member.name));
        party.add(member, started(command, member.agent, &app.cwd, &log)?, log);
    }
    println!(
        "Started {} in {}; each agent's own output is in {}\n",
        party.names(),
        tilde(&app.cwd, app.home()),
        tilde(&logs, app.home())
    );
    let ended = follow(room, &mut party);
    party.end(match ended {
        Ok(()) => WIND_DOWN,
        Err(_) => Duration::ZERO,
    });
    ended
}

/// What starts the room's server for an agent that brings it along.
fn server_command(envai: &Path, rooms: &Path) -> Vec<String> {
    vec![
        envai.to_string_lossy().into_owned(),
        "room".into(),
        "serve".into(),
        "--dir".into(),
        rooms.to_string_lossy().into_owned(),
    ]
}

/// The agent as `claude`, `codex` or `agy` typed in this folder starts it:
/// through envai where the folder has a profile for it, else its own
/// program, once envai's scan finds no danger in what it would read.
fn agent_command(app: &App, envai: &Path, agent: AgentKind, args: &[String]) -> Result<Command> {
    if app.place_of(agent)?.is_some() || app.kept_by_terminal(agent)? {
        let mut command = Command::new(envai);
        command.args(["run", "--agent", agent.agent().command(), "--"]);
        command.args(args);
        return Ok(command);
    }
    let said: Vec<OsString> = args.iter().map(OsString::from).collect();
    scan::guard_unmanaged(app, agent, &said)?;
    let program = agent.program(std::env::var_os("PATH"), app.home());
    let program = program.with_context(|| format!("{} is not installed", agent.agent().title()))?;
    let mut command = Command::new(program);
    command.args(args);
    Ok(command)
}

fn started(mut command: Command, agent: AgentKind, cwd: &Path, log: &Path) -> Result<Child> {
    let out = log_file(log)?;
    let err = out.try_clone()?;
    command
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err)
        .spawn()
        .with_context(|| format!("cannot start {}", agent.agent().title()))
}

fn log_file(path: &Path) -> Result<File> {
    OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .mode(PRIVATE_FILE)
        .open(path)
        .with_context(|| format!("cannot write {}", path.display()))
}

/// Shows the room until it is summed up, or until the agent it waits for
/// has ended without speaking.
fn follow(room: &Room, party: &mut Party) -> Result<()> {
    let mut shown = Shown::default();
    loop {
        if shown.more(room)? {
            return Ok(());
        }
        if let Some(at) = awaited(room)?
            && let Some(gone) = party.ended(&room.setup.members[at].name)
        {
            // It may have spoken just before it ended.
            if shown.more(room)? {
                return Ok(());
            }
            bail!(
                "{} ended without speaking ({gone}); its output is in {}",
                room.setup.members[at].name,
                party.log_of(&room.setup.members[at].name).display()
            )
        }
        thread::sleep(LOOK_EVERY);
    }
}

/// The agents started for a room.
#[derive(Default)]
struct Party {
    started: Vec<(String, Child, PathBuf)>,
}

impl Party {
    fn add(&mut self, member: &Member, child: Child, log: PathBuf) {
        self.started.push((member.name.clone(), child, log));
    }

    fn names(&self) -> String {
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
    fn end(&mut self, grace: Duration) {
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
    use super::*;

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

    #[test]
    fn the_server_is_told_its_folder() {
        let said = server_command(Path::new("/bin/envai"), Path::new("/r"));
        assert_eq!(said, ["/bin/envai", "room", "serve", "--dir", "/r"]);
    }
}
