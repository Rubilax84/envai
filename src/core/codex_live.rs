//! The Codexes at work now. Codex leaves no note of a running session: while
//! it runs, its process works in its folder and keeps its profile's
//! databases open. Its daemon keeps them open too, and is nobody at work.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use super::sessions::{Live, Session};

const PROGRAM: &str = "codex";
/// What Codex runs without anybody at work in it: its daemon and servers,
/// and envai's own sign-ins.
const NOBODY_AT_WORK: [&str; 4] = ["app-server", "mcp-server", "login", "logout"];
/// The folder a process works in, as `lsof` names that handle.
const WORKS_IN: &str = "cwd";

/// A Codex process and how long it has run, in seconds.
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

/// What the system says of this user's Codex processes.
pub trait Codexes {
    fn running(&self) -> Vec<Running>;
    fn opened(&self, numbers: &[u32]) -> BTreeMap<u32, Opened>;
}

/// `ps` and `lsof`, of this user's processes alone.
pub struct System;

impl Codexes for System {
    fn running(&self) -> Vec<Running> {
        let ps = quiet("/bin/ps")
            .args(["-xww", "-o", "pid=,etime=,args="])
            .output();
        ps.map_or(Vec::new(), |ps| {
            running(&String::from_utf8_lossy(&ps.stdout))
        })
    }

    fn opened(&self, numbers: &[u32]) -> BTreeMap<u32, Opened> {
        let list: Vec<_> = numbers.iter().map(u32::to_string).collect();
        let lsof = quiet("/usr/sbin/lsof")
            .args(["-n", "-P", "-w", "-Fpfn", "-p", &list.join(",")])
            .output();
        lsof.map_or(BTreeMap::new(), |lsof| {
            opened(&String::from_utf8_lossy(&lsof.stdout))
        })
    }
}

fn quiet(program: &str) -> Command {
    let mut command = Command::new(program);
    command
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stderr(Stdio::null());
    command
}

/// The Codex sessions at work in these profiles; without one, nothing is
/// asked of the system. A process is told only where it holds something of
/// one of them: the deepest, as one profile may lie in another's folder.
pub fn live(homes: &[PathBuf], codexes: &dyn Codexes, now: SystemTime) -> Live {
    if homes.is_empty() {
        return Live::new();
    }
    let running = codexes.running();
    if running.is_empty() {
        return Live::new();
    }
    let now = millis(now);
    let numbers: Vec<_> = running.iter().map(|process| process.number).collect();
    let opened = codexes.opened(&numbers);
    let real: Vec<_> = homes.iter().map(|home| (home, real(home))).collect();
    let mut live = Live::new();
    for process in &running {
        let Some(opened) = opened.get(&process.number) else {
            continue;
        };
        let (Some(folder), Some(home)) = (&opened.folder, whose(&real, &opened.files)) else {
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
        live.entry(home.clone()).or_default().push(session);
    }
    for sessions in live.values_mut() {
        sessions.sort_by_key(|session| session.since);
    }
    live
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

fn whose<'a>(homes: &[(&'a PathBuf, PathBuf)], files: &[PathBuf]) -> Option<&'a PathBuf> {
    homes
        .iter()
        .filter(|(_, real)| files.iter().any(|file| file.starts_with(real)))
        .max_by_key(|(_, real)| real.components().count())
        .map(|(home, _)| *home)
}

/// The Codex processes somebody works in, from `ps -o pid=,etime=,args=`.
/// Only the program and what it was asked to do are looked at: the rest may
/// be what a person typed to it.
pub fn running(said: &str) -> Vec<Running> {
    let of = |line: &str| {
        let mut words = line.split_whitespace();
        let number = words.next()?.parse().ok()?;
        let lasted = lasted(words.next()?)?;
        let program = Path::new(words.next()?).file_name()?;
        let asked = words.next().unwrap_or_default();
        let at_work = program == PROGRAM && !NOBODY_AT_WORK.contains(&asked);
        at_work.then_some(Running { number, lasted })
    };
    said.lines().filter_map(of).collect()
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
