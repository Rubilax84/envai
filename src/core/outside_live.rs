//! The agents envai only starts, at work now. Codex and Antigravity leave no
//! note of a running session: while one runs, its process works in its
//! folder and keeps files of its profile open. What each runs with nobody at
//! work in it, a daemon or a server, keeps them open too, and is told apart
//! by what it was asked to do.

use std::cell::OnceCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use super::codex_threads::{self, Window};
use super::sessions::{Live, Session};

/// How the processes of one agent are told: its program, and what it is
/// asked to do when nobody is at work in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Watched {
    pub program: &'static str,
    pub nobody_at_work: &'static [&'static str],
    /// What it is asked to do where it runs in the background and holds the
    /// conversations of the windows; None where a window's is never told.
    pub server: Option<&'static str>,
}
/// The folder a process works in, as `lsof` names that handle.
const WORKS_IN: &str = "cwd";

/// An agent's process and how long it has run, in seconds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Running {
    pub number: u32,
    pub lasted: u64,
}

/// Where a process works and what it holds open.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Opened {
    pub folder: Option<PathBuf>,
    pub files: Vec<PathBuf>,
}

/// What the system says of this user's processes of an agent.
pub trait Processes {
    fn running(&self, watched: &Watched) -> Vec<Running>;
    /// The numbers of the agent's servers.
    fn servers(&self, watched: &Watched) -> Vec<u32>;
    fn opened(&self, numbers: &[u32]) -> BTreeMap<u32, Opened>;
}

/// `ps` and `lsof`, of this user's processes alone. `ps` is asked once, the
/// first time an agent's processes are, and its answer serves every agent
/// after it.
#[derive(Default)]
pub struct System {
    listed: OnceCell<String>,
}

impl System {
    fn listed(&self) -> &str {
        self.listed.get_or_init(|| {
            let ps = quiet("/bin/ps")
                .args(["-xww", "-o", "pid=,etime=,args="])
                .output();
            ps.map_or(String::new(), |ps| {
                String::from_utf8_lossy(&ps.stdout).into_owned()
            })
        })
    }
}

impl Processes for System {
    fn running(&self, watched: &Watched) -> Vec<Running> {
        running(self.listed(), watched)
    }

    fn servers(&self, watched: &Watched) -> Vec<u32> {
        servers(self.listed(), watched)
    }

    fn opened(&self, numbers: &[u32]) -> BTreeMap<u32, Opened> {
        let list: Vec<_> = numbers.iter().map(u32::to_string).collect();
        let Some(program) = first_there(&LSOF) else {
            return BTreeMap::new();
        };
        let lsof = quiet(program)
            .args(["-n", "-P", "-w", "-Fpfn", "-p", &list.join(",")])
            .output();
        lsof.map_or(BTreeMap::new(), |lsof| {
            opened(&String::from_utf8_lossy(&lsof.stdout))
        })
    }
}

/// Where systems put `lsof`: macOS among its own tools, Debian and Fedora
/// with the rest. Where it is not installed nobody is seen at work.
pub const LSOF: [&str; 2] = ["/usr/sbin/lsof", "/usr/bin/lsof"];

/// The first of `places` that holds a file.
pub fn first_there<'a>(places: &[&'a str]) -> Option<&'a str> {
    places
        .iter()
        .copied()
        .find(|place| Path::new(place).is_file())
}

fn quiet(program: &str) -> Command {
    let mut command = Command::new(program);
    command
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stderr(Stdio::null());
    command
}

/// The sessions of the `watched` agent at work in these profiles; without
/// one, nothing is asked of the system. A process is told only where it
/// holds something of one of them: the deepest, as one profile may lie in
/// another's folder.
pub fn live(
    homes: &[PathBuf],
    watched: &Watched,
    processes: &dyn Processes,
    now: SystemTime,
) -> Live {
    if homes.is_empty() {
        return Live::new();
    }
    let running = processes.running(watched);
    if running.is_empty() {
        return Live::new();
    }
    let now = millis(now);
    let servers = processes.servers(watched);
    let windows = running.iter().map(|process| process.number);
    let numbers: Vec<_> = windows.chain(servers.iter().copied()).collect();
    let opened = processes.opened(&numbers);
    let real: Vec<_> = homes.iter().map(|home| (home, real(home))).collect();
    let mut found = BTreeMap::<(&PathBuf, &Path), Vec<Window>>::new();
    for process in &running {
        let Some(opened) = opened.get(&process.number) else {
            continue;
        };
        let (Some(folder), Some((home, root))) = (&opened.folder, whose(&real, &opened.files))
        else {
            continue;
        };
        let session = Session {
            id: String::new(),
            folder: folder.clone(),
            since: now.saturating_sub(process.lasted.saturating_mul(1000)),
            status: None,
            from: None,
            version: None,
            restarts_into: None,
        };
        let holds = codex_threads::held(root, &opened.files);
        let window = Window { session, holds };
        found.entry((home, root)).or_default().push(window);
    }
    let served: Vec<_> = servers.iter().filter_map(|it| opened.get(it)).collect();
    let told = |((home, root), mut windows): ((&PathBuf, &Path), Vec<Window>)| {
        if watched.server.is_some() {
            let held = served
                .iter()
                .flat_map(|it| codex_threads::held(root, &it.files));
            codex_threads::name(root, &mut windows, &held.collect());
        }
        let mut sessions: Vec<_> = windows.into_iter().map(|window| window.session).collect();
        sessions.sort_by_key(|session| session.since);
        (home.clone(), sessions)
    };
    found.into_iter().map(told).collect()
}

/// A session tells when it began in milliseconds of the Unix time.
fn millis(time: SystemTime) -> u64 {
    let since = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
}

/// `lsof` names files by their real path.
fn real(home: &Path) -> PathBuf {
    home.canonicalize().unwrap_or_else(|_| home.to_path_buf())
}

fn whose<'a>(
    homes: &'a [(&PathBuf, PathBuf)],
    files: &[PathBuf],
) -> Option<(&'a PathBuf, &'a Path)> {
    homes
        .iter()
        .filter(|(_, real)| files.iter().any(|file| file.starts_with(real)))
        .max_by_key(|(_, real)| real.components().count())
        .map(|(home, root)| (*home, root.as_path()))
}

/// The processes of the `watched` agent somebody works in, from
/// `ps -o pid=,etime=,args=`. Only the program and what it was asked to do
/// are looked at: the rest may be what a person typed to it.
pub fn running(said: &str, watched: &Watched) -> Vec<Running> {
    processes(said, watched)
        .filter(|(_, asked)| !watched.nobody_at_work.contains(asked))
        .map(|(process, _)| process)
        .collect()
}

/// The servers of the `watched` agent, from the same list.
pub fn servers(said: &str, watched: &Watched) -> Vec<u32> {
    processes(said, watched)
        .filter(|(_, asked)| watched.server == Some(*asked))
        .map(|(process, _)| process.number)
        .collect()
}

/// Every process of the `watched` agent and what it was asked to do.
fn processes<'a>(said: &'a str, watched: &'a Watched) -> impl Iterator<Item = (Running, &'a str)> {
    said.lines().filter_map(|line| {
        let (number, rest) = line.trim_start().split_once(char::is_whitespace)?;
        let (etime, command) = rest.trim_start().split_once(char::is_whitespace)?;
        let number = number.parse().ok()?;
        let lasted = lasted(etime)?;
        let asked = asked_of(command.trim_start(), watched.program)?;
        Some((Running { number, lasted }, asked))
    })
}

/// What `command` asks `program` to do, where `command` starts it. `ps`
/// joins the words with spaces, and a program's path may hold some
/// (`Application Support`): its path is the shortest start of the line
/// that names `program`, before any word that begins a path or an option,
/// so `vim /tmp/codex` does not start codex.
fn asked_of<'a>(command: &'a str, program: &str) -> Option<&'a str> {
    let ends = command.match_indices(' ').map(|(at, _)| at);
    for end in ends.chain([command.len()]) {
        let path = &command[..end];
        if path.contains(" /") || path.contains(" -") {
            return None;
        }
        if Path::new(path)
            .file_name()
            .is_some_and(|name| name == program)
        {
            return Some(command[end..].split_whitespace().next().unwrap_or_default());
        }
    }
    None
}

/// Seconds from `ps`'s `[[days-]hours:]minutes:seconds`.
pub fn lasted(etime: &str) -> Option<u64> {
    let (days, clock) = match etime.split_once('-') {
        Some((days, clock)) => (days.parse::<u64>().ok()?, clock),
        None => (0, etime),
    };
    let parts: Vec<u64> = clock
        .split(':')
        .map(|part| part.parse().ok())
        .collect::<Option<_>>()?;
    let (hours, minutes, seconds) = match parts[..] {
        [minutes, seconds] => (0, minutes, seconds),
        [hours, minutes, seconds] => (hours, minutes, seconds),
        _ => return None,
    };
    Some(((days * 24 + hours) * 60 + minutes) * 60 + seconds)
}

/// What each process holds, from `lsof -Fpfn`: a `p` line opens a process,
/// an `f` line names a handle and the `n` line after it the file.
pub fn opened(said: &str) -> BTreeMap<u32, Opened> {
    let mut opened = BTreeMap::<u32, Opened>::new();
    let mut process = None;
    let mut handle = "";
    for line in said.lines() {
        let mut chars = line.chars();
        let kind = chars.next();
        let rest = chars.as_str();
        match kind {
            Some('p') => process = rest.parse().ok(),
            Some('f') => handle = rest,
            Some('n') => {
                let Some(number) = process else { continue };
                let held = opened.entry(number).or_default();
                match handle {
                    WORKS_IN => held.folder = Some(rest.into()),
                    _ => held.files.push(rest.into()),
                }
            }
            _ => {}
        }
    }
    opened
}
