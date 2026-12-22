//! `envai room start`: each member's agent started the way envai starts it in
//! this folder (its profile, its checks), told to take part in the room, and
//! watched (`room_watch`) until the room ends or is called off.

use std::ffi::OsString;
use std::fs::{File, OpenOptions};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};

use super::app::App;
use super::room_server;
use super::room_signals::CalledOff;
use super::room_watch::{LOOK_EVERY, Party, follow, minutes};
use super::scan;
use crate::core::agent::AgentKind;
use crate::core::fsutil::{PRIVATE_FILE, private_dir, tilde};
use crate::core::room::entry::Member;
use crate::core::room::guest::MOST_WAIT;
use crate::core::room::guests::{self, Server};
use crate::core::room::reach::{Reach, Reads};
use crate::core::room::store::{Room, Rooms, seat_taken};
use crate::core::room::turns::{dropped, state};

/// How long the agents are given to end by themselves once all is said.
const WIND_DOWN: Duration = Duration::from_secs(30);
const LOGS: &str = "agents";
/// How long the agents of a run that was stopped may still hold their seats:
/// the server of each ends its wait before it sees that its agent is gone.
const SEATS_FREE: Duration = Duration::from_secs(MOST_WAIT.as_secs() + 10);

pub fn run(app: &App, rooms: &Rooms, room: &Room) -> Result<()> {
    let limit = Duration::from_secs(u64::from(room.setup.turn_limit) * 60);
    let envai = std::env::current_exe().context("cannot tell where envai is")?;
    let entries = room.entries()?;
    if state(&room.setup, &entries).awaited().is_none() {
        bail!(
            "the room {name} is closed: read it with envai room show {name}",
            name = room.name
        )
    }
    let members: Vec<_> = room
        .setup
        .members
        .iter()
        .filter(|m| !dropped(&entries, &m.name))
        .collect();
    drop(entries);
    let server = Server::for_one_run(server_command(&envai, rooms.dir()));
    for &member in &members {
        room_server::check(app, member.agent, &envai)?;
    }
    // Before the scan below, which stops an agent whose server is gone.
    for &member in &members {
        room_server::connect(app, member.agent, &envai)?;
    }
    let reach = Reach::of(&app.cwd, app.home());
    for &member in &members {
        println!("{}", disclosed(member, &reach));
    }
    // Every check is made before any agent starts.
    let mut commands = Vec::new();
    for &member in &members {
        let guest = guests::of(member.agent);
        let args = guest.args(
            &guests::prompt(&room.name, &member.name, room.setup.turn_limit),
            &server,
            &reach,
        );
        commands.push((member, agent_command(app, &envai, member.agent, &args)?));
    }
    vacated(room, members, SEATS_FREE)?;
    let logs = room.dir.join(LOGS);
    private_dir(&logs)?;
    // Before the first agent, which nothing else would end.
    let mut party = Party::new(CalledOff::by_signal()?);
    for (member, mut command) in commands {
        let log = logs.join(format!("{}.log", member.name));
        with_output_in(&mut command, &log)?.current_dir(&app.cwd);
        party.start(member, &mut command, log)?;
    }
    println!(
        "Started {} in {}; each has {} for a turn; each agent's own output is in {}\n",
        party.names(),
        tilde(&app.cwd, app.home()),
        minutes(limit),
        tilde(&logs, app.home())
    );
    let ended = follow(room, &mut party, limit);
    party.end(match ended {
        Ok(()) => WIND_DOWN,
        Err(_) => Duration::ZERO,
    });
    ended
}

/// Waits until no member is in the room from an earlier run, for `most` in
/// all: an agent started sooner is refused its own seat and leaves. A seat
/// that cannot be opened is told of at once.
fn vacated<'a>(
    room: &Room,
    members: impl IntoIterator<Item = &'a Member>,
    most: Duration,
) -> Result<()> {
    let until = Instant::now() + most;
    let mut told = false;
    for member in members {
        // The seat is let go at once, for the agent to take.
        while room.seat_if_free(&member.name)?.is_none() {
            if Instant::now() >= until {
                return Err(seat_taken(&member.name));
            }
            if !told {
                println!("Waiting for the agents of an earlier run to leave the room");
                told = true;
            }
            thread::sleep(LOOK_EVERY);
        }
    }
    Ok(())
}

/// What a member can read and who is given it, told before it starts.
fn disclosed(member: &Member, reach: &Reach) -> String {
    let guest = guests::of(member.agent);
    let tilde = |path: &Path| tilde(path, &reach.home);
    let reads = match guest.reads(reach) {
        Reads::Within(dir) => format!("only {}", tilde(&dir)),
        Reads::WithinAtHome(dir) => format!("only {} of your home", tilde(&dir)),
        Reads::Anything => "any file you can".into(),
    };
    format!(
        "{} can read {reads}; what it reads goes to {}",
        member.name,
        guest.provider()
    )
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

/// `command` given nothing to read, and all it prints kept in `log`.
fn with_output_in<'a>(command: &'a mut Command, log: &Path) -> Result<&'a mut Command> {
    let out = log_file(log)?;
    let err = out.try_clone()?;
    Ok(command.stdin(Stdio::null()).stdout(out).stderr(err))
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::room::entry::Setup;

    fn room_of_two(dir: &Path) -> Room {
        let member = |name: &str| Member {
            name: name.into(),
            agent: AgentKind::Codex,
        };
        let setup = Setup {
            turn_limit: 5,
            topic: "t".into(),
            members: vec![member("a"), member("b")],
            rounds: 1,
        };
        Rooms::at(dir.join("rooms")).open_new("r", setup).unwrap()
    }

    #[test]
    fn agents_wait_for_the_seats_of_an_earlier_run() {
        let dir = tempfile::tempdir().unwrap();
        let room = room_of_two(dir.path());
        let seat = room.take_seat("b").unwrap();
        let leaves = thread::spawn(move || {
            thread::sleep(Duration::from_millis(300));
            drop(seat);
        });
        vacated(&room, &room.setup.members, Duration::from_secs(20)).unwrap();
        leaves.join().unwrap();
        // Left free for the agents.
        assert!(room.take_seat("a").is_ok() && room.take_seat("b").is_ok());
    }

    #[test]
    fn a_seat_that_stays_taken_stops_the_start() {
        let dir = tempfile::tempdir().unwrap();
        let room = room_of_two(dir.path());
        let _seat = room.take_seat("b").unwrap();
        let refused = vacated(&room, &room.setup.members, Duration::ZERO)
            .unwrap_err()
            .to_string();
        assert!(refused.contains("b is in the room already"), "{refused}");
    }

    #[test]
    fn a_seat_that_cannot_be_opened_is_not_waited_for() {
        let dir = tempfile::tempdir().unwrap();
        let room = room_of_two(dir.path());
        std::fs::create_dir_all(room.dir.join("seats/b")).unwrap();
        let asked = Instant::now();
        let refused = vacated(&room, &room.setup.members, Duration::from_secs(20)).unwrap_err();
        assert!(asked.elapsed() < Duration::from_secs(10), "it waited");
        let refused = format!("{refused:#}");
        assert!(
            refused.contains("cannot open") && refused.contains("seats/b"),
            "{refused}"
        );
    }

    #[test]
    fn what_a_member_reads_is_told_in_one_line() {
        let reach = Reach {
            folder: "/h/p/sub".into(),
            project: "/h/p".into(),
            home: "/h".into(),
        };
        let said = |agent| {
            let name = "M".into();
            disclosed(&Member { name, agent }, &reach)
        };
        assert_eq!(
            said(AgentKind::Claude),
            "M can read only ~/p/sub; what it reads goes to Anthropic"
        );
        assert_eq!(
            said(AgentKind::Codex),
            "M can read only ~/p of your home; what it reads goes to OpenAI"
        );
        assert_eq!(
            said(AgentKind::Antigravity),
            "M can read any file you can; what it reads goes to Google"
        );
    }

    #[test]
    fn the_server_is_told_its_folder() {
        let said = server_command(Path::new("/bin/envai"), Path::new("/r"));
        assert_eq!(said, ["/bin/envai", "room", "serve", "--dir", "/r"]);
    }
}
