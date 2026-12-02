//! The Claudes at work now. Each says so in its profile while it runs, and
//! takes it back at the end: one that fell leaves what it said behind.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};

use super::text::printable;

const SAID_IN: &str = "sessions";
/// Nothing Claude says of itself is longer.
const MOST_BYTES: u64 = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub id: String,
    pub folder: PathBuf,
    /// When it began, in milliseconds of the Unix time.
    pub since: u64,
    pub status: Option<String>,
    /// What started it, when it is not a terminal.
    pub from: Option<&'static str>,
}

/// By the place of the profile.
pub type Live = BTreeMap<PathBuf, Vec<Session>>;

/// When the processes that run were started, by their numbers.
pub trait Processes {
    fn started(&self, numbers: &[u32]) -> BTreeMap<u32, String>;
}

pub struct Ps;

impl Processes for Ps {
    fn started(&self, numbers: &[u32]) -> BTreeMap<u32, String> {
        let list: Vec<_> = numbers.iter().map(u32::to_string).collect();
        let ps = Command::new("/bin/ps")
            .args(["-o", "pid=,lstart=", "-p", &list.join(",")])
            .env("TZ", "UTC")
            .env("LC_ALL", "C")
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output();
        let text = ps.map_or(Vec::new(), |ps| ps.stdout);
        let text = String::from_utf8_lossy(&text);
        let of = |line: &str| {
            let (number, started) = line.trim().split_once(' ')?;
            Some((number.parse().ok()?, words(started)))
        };
        text.lines().filter_map(of).collect()
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Said {
    pid: u32,
    session_id: String,
    cwd: PathBuf,
    started_at: u64,
    proc_start: Option<String>,
    status: Option<String>,
    entrypoint: Option<String>,
}

/// One look at the processes for all the profiles.
pub fn live<'a>(homes: impl Iterator<Item = &'a Path>, processes: &dyn Processes) -> Live {
    let said: Vec<_> = homes
        .flat_map(|home| said_in(home).into_iter().map(move |said| (home, said)))
        .collect();
    let numbers: Vec<_> = said.iter().map(|(_, said)| said.pid).collect();
    if numbers.is_empty() {
        return Live::new();
    }
    let running = processes.started(&numbers);
    let mut live = Live::new();
    for (home, said) in said {
        if is_running(&said, &running) {
            live.entry(home.into()).or_default().push(said.into());
        }
    }
    for sessions in live.values_mut() {
        sessions.sort_by_key(|session| session.since);
    }
    live
}

/// Where programs run Claude for a moment of their own, a summary or a check,
/// and nobody is at work. Claude names its folder by its real path.
pub fn passing_places() -> Vec<PathBuf> {
    let places = [std::env::temp_dir(), PathBuf::from("/tmp")];
    places
        .iter()
        .filter_map(|place| place.canonicalize().ok())
        .collect()
}

/// The sessions nobody is at work in are not counted as work.
pub fn at_work(mut live: Live, passing: &[PathBuf]) -> Live {
    for sessions in live.values_mut() {
        sessions.retain(|session| {
            !passing
                .iter()
                .any(|place| session.folder.starts_with(place))
        });
    }
    live.retain(|_, sessions| !sessions.is_empty());
    live
}

/// The number alone may be another process's by now.
fn is_running(said: &Said, running: &BTreeMap<u32, String>) -> bool {
    let started = running.get(&said.pid);
    let same = |at: &String| {
        said.proc_start
            .as_ref()
            .is_none_or(|said| words(said) == *at)
    };
    started.is_some_and(same)
}

fn said_in(home: &Path) -> Vec<Said> {
    let entries = fs::read_dir(home.join(SAID_IN)).into_iter().flatten();
    entries.flatten().filter_map(|entry| said(&entry)).collect()
}

/// Beside what a session says lies a key to it, which is never read.
fn said(entry: &fs::DirEntry) -> Option<Said> {
    let path = entry.path();
    let small = entry.metadata().ok()?;
    let named = path.extension().is_some_and(|ending| ending == "json");
    if !named || !small.is_file() || small.len() > MOST_BYTES {
        return None;
    }
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

impl From<Said> for Session {
    fn from(said: Said) -> Self {
        let from = match said.entrypoint.as_deref() {
            Some("claude-desktop") => Some("desktop app"),
            Some("claude-vscode") => Some("VS Code"),
            _ => None,
        };
        Self {
            id: said.session_id,
            folder: said.cwd,
            since: said.started_at,
            status: said.status.map(|status| printable(&status)),
            from,
        }
    }
}

fn words(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
