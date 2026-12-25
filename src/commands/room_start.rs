//! `envai room start`: each member's agent started the way envai starts it in
//! this folder (its profile, its checks), told to take part in the room, and
//! watched (`room_watch`) until the room ends or is called off.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs::{File, OpenOptions};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};

use super::app::App;
use super::room_limits::Called;
use super::room_server;
use super::room_signals::CalledOff;
use super::room_watch::{LOOK_EVERY, Party, follow, minutes};
use super::scan::{self, Passed};
use crate::core::agent::AgentKind;
use crate::core::fsutil::{PRIVATE_FILE, private_dir, tilde};
use crate::core::room::chain::Chain;
use crate::core::room::entry::{Kind, Member};
use crate::core::room::floor;
use crate::core::room::guest::MOST_WAIT;
use crate::core::room::guests::{self, Server};
use crate::core::room::reach::{Reach, Reads};
use crate::core::room::store::{Room, Rooms, seat_taken};
use crate::core::room::turns::{State, dropped, state};
use crate::core::scan::{Finding, last_said};
use crate::ui::scan::{self as said, in_readmes, rules_only};

/// How long the agents are given to end by themselves once all is said.
const WIND_DOWN: Duration = Duration::from_secs(30);
const LOGS: &str = "agents";
/// How long the agents of a run that was stopped may still hold their seats:
/// the server of each ends its wait before it sees that its agent is gone.
const SEATS_FREE: Duration = Duration::from_secs(MOST_WAIT.as_secs() + 10);

pub fn run(app: &App, rooms: &Rooms, room: &Room) -> Result<()> {
    if room.setup.review.is_some() {
        // What it reviews has to be there for its members to read.
        Chain::of(rooms, &room.name)?;
    }
    let limit = Duration::from_secs(u64::from(room.setup.turn_limit) * 60);
    let envai = std::env::current_exe().context("cannot tell where envai is")?;
    let entries = room.entries()?;
    let stands = state(&room.setup, &entries);
    if stands.awaited().is_none() {
        bail!(
            "the room {name} is closed: read it with envai room show {name}",
            name = room.name
        )
    }
    let members = room.setup.members.iter();
    let members = members.filter(|m| !dropped(&entries, &m.name)).collect();
    drop(entries);
    let called = Called::of(app, room, &stands, members)?;
    // Every check is made before any agent starts or is dropped.
    let commands = checked_commands(app, rooms, room, &envai, &called.members)?;
    vacated(room, called.members, SEATS_FREE)?;
    let logs = room.dir.join(LOGS);
    private_dir(&logs)?;
    let mut ready = Vec::new();
    for (member, mut command) in commands {
        let log = logs.join(format!("{}.log", member.name));
        with_output_in(&mut command, &log)?.current_dir(&app.cwd);
        ready.push((member, command, log));
    }
    // Before the first agent, which nothing else would end.
    let mut party = Party::new(CalledOff::by_signal()?);
    leave_out(room, &stands, &called.spent)?;
    for (member, mut command, log) in ready {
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
    ended?;
    if room.entries()?.iter().any(|e| e.kind == Kind::Summary) {
        println!("\nRead the decision: envai room decision {}", room.name);
    }
    Ok(())
}

/// What starts the agent of each of `members`, once all that could stop one
/// of them was looked at.
fn checked_commands<'a>(
    app: &App,
    rooms: &Rooms,
    room: &Room,
    envai: &Path,
    members: &[&'a Member],
) -> Result<Vec<(&'a Member, Command)>> {
    let server = Server::for_one_run(server_command(envai, rooms.dir()));
    for member in members {
        room_server::check(app, member.agent, envai)?;
    }
    // Before the scan below, which stops an agent whose server is gone.
    for member in members {
        room_server::connect(app, member.agent, envai)?;
    }
    let reach = Reach::of(&app.cwd, app.home());
    for member in members {
        println!("{}", disclosed(member, &reach));
    }
    let mut commands = Vec::new();
    let mut passed = Vec::new();
    for &member in members {
        let prompt = guests::prompt(&room.name, &member.name, room.setup.turn_limit);
        let args = guests::of(member.agent).args(&prompt, &server, &reach);
        let (command, scanned) = agent_command(app, envai, member.agent, &args)?;
        commands.push((member, command));
        passed.extend(scanned.map(|scanned| (member.agent, scanned)));
    }
    if let Some(line) = scanned(app.home(), &app.paths.config_dir, &app.cwd, &passed) {
        eprintln!("{line}");
    }
    for line in kept_back(&passed) {
        eprintln!("{line}");
    }
    Ok(commands)
}

/// What the scan let pass for these agents, in one line: its cautions where
/// they are not those of the last start in `folder`, else the files that no
/// judge saw, the first time they are met; and where a README shows a
/// dangerous command, on a line of its own. A danger never comes here: it
/// stopped the start.
fn scanned(
    home: &Path,
    config_dir: &Path,
    folder: &Path,
    passed: &[(AgentKind, Passed)],
) -> Option<String> {
    let of_all = || passed.iter().map(|(_, passed)| passed);
    let found: Vec<&Finding> = of_all().flat_map(|passed| &passed.cautions).collect();
    if !last_said::is_news(config_dir, folder, &found) {
        let unjudged = of_all().map(|passed| passed.unjudged_new).sum();
        return rules_only(unjudged).map(|why| format!("scan: {why}"));
    }
    let mut agents: Vec<&str> = Vec::new();
    let mut commands: Vec<&str> = Vec::new();
    for (agent, passed) in passed {
        // Two members can be the same agent.
        let title = agent.agent().title();
        if !passed.cautions.is_empty() && !agents.contains(&title) {
            agents.push(title);
            commands.push(&passed.shown_by);
        }
    }
    let places: BTreeSet<_> = found
        .iter()
        .map(|finding| last_said::place(finding))
        .collect();
    let warnings = match places.len() {
        1 => "1 warning".into(),
        count => format!("{count} warnings"),
    };
    let show = match (commands.len(), places.len()) {
        (1, 1) => "shows it",
        (1, _) => "shows them",
        _ => "show them",
    };
    // The agents share files, so no number of them is right.
    let unjudged = match of_all().any(|passed| passed.unjudged > 0) {
        true => " (some files were checked by rules only)",
        false => "",
    };
    let (agents, commands) = (and(&agents), and(&commands));
    let said = format!("scan: {warnings} for {agents}, {commands} {show}{unjudged}");
    Some(match in_readmes(found, &agents, home) {
        Some(shown) => format!("{said}\nscan: {shown}"),
        None => said,
    })
}

/// Why no judge was sent what these agents read, where a profile keeps it
/// back: a line for each reason, with the agents it is of.
fn kept_back(passed: &[(AgentKind, Passed)]) -> Vec<String> {
    let mut reasons: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (agent, passed) in passed {
        let title = agent.agent().title();
        if let Some(why) = &passed.kept_back {
            let titles = reasons.entry(why).or_default();
            // Two members can be the same agent.
            if !titles.contains(&title) {
                titles.push(title);
            }
        }
    }
    let lines = reasons.iter();
    let lines = lines.map(|(why, titles)| format!("scan: {}", said::kept_back(&and(titles), why)));
    lines.collect()
}

/// `a, b and c`.
fn and(names: &[&str]) -> String {
    match names.split_last() {
        Some((last, before)) if !before.is_empty() => format!("{} and {last}", before.join(", ")),
        _ => names.concat(),
    }
}

/// Drops the members with no limit left, so that no turn waits for them. A
/// room that went on since it was looked at may need them after all.
fn leave_out(room: &Room, stands: &State, spent: &[(&Member, String)]) -> Result<()> {
    if spent.is_empty() {
        return Ok(());
    }
    let uncalled: Vec<_> = spent
        .iter()
        .map(|(member, why)| (member.name.as_str(), why.as_str()))
        .collect();
    if !floor::drop_uncalled(room, stands, &uncalled)? {
        bail!(
            "somebody spoke in the room {name} while it was being started, so nobody was started \
             or dropped. Start it again: envai room start {name}",
            name = room.name
        )
    }
    for (name, why) in uncalled {
        println!("{name} is not called: {why}");
    }
    Ok(())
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
/// program, once envai's scan finds no danger in what it would read; then
/// also what the scan let pass. `envai run` scans by itself and tells of it
/// in the agent's own log.
fn agent_command(
    app: &App,
    envai: &Path,
    agent: AgentKind,
    args: &[String],
) -> Result<(Command, Option<Passed>)> {
    if app.place_of(agent)?.is_some() || app.kept_by_terminal(agent)? {
        let mut command = Command::new(envai);
        command.args(["run", "--agent", agent.agent().command(), "--"]);
        command.args(args);
        return Ok((command, None));
    }
    let said: Vec<OsString> = args.iter().map(OsString::from).collect();
    let passed = scan::passed_unmanaged(app, agent, &said)?;
    let program = agent.program(std::env::var_os("PATH"), app.home());
    let program = program.with_context(|| format!("{} is not installed", agent.agent().title()))?;
    let mut command = Command::new(program);
    command.args(args);
    Ok((command, Some(passed)))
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
    use crate::core::scan::{README_COMMAND, UNOPENED};

    fn room_of_two(dir: &Path) -> Room {
        let member = |name: &str| Member {
            name: name.into(),
            agent: AgentKind::Codex,
        };
        let setup = Setup {
            turn_limit: 5,
            review: None,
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

    #[test]
    fn names_are_said_as_a_person_lists_them() {
        assert_eq!(and(&[]), "");
        assert_eq!(and(&["a"]), "a");
        assert_eq!(and(&["a", "b"]), "a and b");
        assert_eq!(and(&["a", "b", "c"]), "a, b and c");
    }

    fn passed(lines: &[usize], shown_by: &str, unjudged: usize, unjudged_new: usize) -> Passed {
        let found = |line: &usize| Finding {
            file: "/w/AGENTS.md".into(),
            line: *line,
            rule: &UNOPENED,
            excerpt: String::new(),
            sha256: None,
        };
        Passed {
            cautions: lines.iter().map(found).collect(),
            shown_by: shown_by.into(),
            unjudged,
            unjudged_new,
            kept_back: None,
        }
    }

    #[test]
    fn why_nobody_was_asked_is_said_once_for_the_agents_it_is_about() {
        let back = |agent, why: Option<&str>| {
            let kept_back = why.map(Into::into);
            let passed = passed(&[], "", 0, 0);
            (
                agent,
                Passed {
                    kept_back,
                    ..passed
                },
            )
        };
        let none = back(AgentKind::Claude, None);
        assert!(kept_back(&[none]).is_empty());
        let lines = kept_back(&[
            back(AgentKind::Codex, Some("it is off")),
            back(AgentKind::Claude, Some("they differ")),
            back(AgentKind::Codex, Some("it is off")),
            back(AgentKind::Antigravity, Some("it is off")),
        ]);
        assert_eq!(
            lines,
            [
                "scan: no judge is asked about the instructions of Codex and Antigravity: it is off",
                "scan: no judge is asked about the instructions of Claude: they differ",
            ]
        );
    }

    #[test]
    fn what_passed_is_said_in_one_line_for_the_agents_it_is_about() {
        let dir = tempfile::tempdir().unwrap();
        let said = |passed: Vec<(AgentKind, Passed)>| {
            scanned(Path::new("/h"), dir.path(), Path::new("/w"), &passed)
        };
        let (claude, codex) = (AgentKind::Claude, AgentKind::Codex);
        assert_eq!(said(vec![]), None);
        assert_eq!(said(vec![(claude, passed(&[], "", 0, 0))]), None);
        // Files no judge saw are told of once by themselves.
        let unseen = said(vec![
            (claude, passed(&[], "", 0, 2)),
            (codex, passed(&[], "", 0, 1)),
        ]);
        let unseen = unseen.unwrap();
        assert_eq!(
            unseen,
            "scan: checked by rules only: 3 files the judge did not see"
        );
        let one = said(vec![
            (claude, passed(&[1], "envai scan", 0, 0)),
            (claude, passed(&[1], "envai scan", 0, 0)),
            (codex, passed(&[], "", 0, 0)),
        ]);
        assert_eq!(
            one.unwrap(),
            "scan: 1 warning for Claude, envai scan shows it"
        );
        let two = said(vec![(claude, passed(&[1, 2], "envai scan", 1, 1))]);
        assert_eq!(
            two.unwrap(),
            "scan: 2 warnings for Claude, envai scan shows them \
             (some files were checked by rules only)"
        );
        // The same again, and files that are new.
        let same = |new| said(vec![(claude, passed(&[2, 1], "envai scan", 1, new))]);
        assert_eq!(same(0), None);
        assert!(same(1).unwrap().contains("1 file the judge did not see"));
        let both = said(vec![
            (claude, passed(&[1, 2], "envai scan", 0, 0)),
            (codex, passed(&[2, 3], "envai scan codex", 0, 0)),
        ]);
        assert_eq!(
            both.unwrap(),
            "scan: 3 warnings for Claude and Codex, envai scan and envai scan codex show them"
        );
        let mut shown = passed(&[4], "envai scan", 0, 0);
        shown.cautions[0].rule = &README_COMMAND;
        let shown = said(vec![(claude, shown)]).unwrap();
        let (first, second) = shown.split_once('\n').unwrap();
        assert_eq!(first, "scan: 1 warning for Claude, envai scan shows it");
        assert!(second.starts_with("scan: a README shows"), "{second}");
        assert!(second.ends_with(": /w/AGENTS.md:4"), "{second}");
    }
}
