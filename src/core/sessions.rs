//! The Claudes at work now. Each says so in its profile while it runs, and
//! takes it back at the end: one that fell leaves what it said behind.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::release::Version;
use super::text::{printable, text_or_nothing};
use super::utc;

const SAID_IN: &str = "sessions";
/// Nothing Claude says of itself is longer.
const MOST_BYTES: u64 = 64 * 1024;
/// `ps` tells a start to the second.
const PS_STEP: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    /// Empty for a Codex: which of its threads it is, it does not say.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub id: String,
    pub folder: PathBuf,
    /// When it began, in milliseconds of the Unix time.
    pub since: u64,
    pub status: Option<String>,
    /// What started it, when it is not a terminal.
    pub from: Option<&'static str>,
    /// The Claude it runs. It stays the same however the one on disk changes.
    pub version: Option<Version>,
    /// The Claude it would run if it were started again, when that is another.
    pub restarts_into: Option<Version>,
}

impl Session {
    /// The Claude a restart would run, when it is another one. An app that
    /// started it starts the Claude it carries, which envai cannot tell.
    pub fn restart_for<'a>(&self, next: Option<&'a Version>) -> Option<&'a Version> {
        if self.from.is_some() {
            return None;
        }
        let runs = self.version.as_ref()?;
        next.filter(|next| *next != runs)
    }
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
    #[serde(default, deserialize_with = "text_or_nothing")]
    version: Option<String>,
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

/// `next` is the Claude a profile's next start runs.
pub fn to_restart(mut live: Live, next: impl Fn(&Path) -> Option<Version>) -> Live {
    for (home, sessions) in &mut live {
        let next = next(home);
        for session in sessions {
            session.restarts_into = session.restart_for(next.as_ref()).cloned();
        }
    }
    live
}

/// The sessions nobody is at work in are not counted as work. The home
/// folder is where people work even when it lies in a passing place, as a
/// test's may.
pub fn at_work(mut live: Live, passing: &[PathBuf], home: &Path) -> Live {
    let home = home.canonicalize().unwrap_or_else(|_| home.to_path_buf());
    let passes = |folder: &Path| {
        let in_passing = passing.iter().any(|place| folder.starts_with(place));
        in_passing && !folder.starts_with(&home)
    };
    for sessions in live.values_mut() {
        sessions.retain(|session| !passes(&session.folder));
    }
    live.retain(|_, sessions| !sessions.is_empty());
    live
}

/// The number alone may be another process's by now. An older Claude does
/// not say when its process started: a process started after its session
/// is another one.
fn is_running(said: &Said, running: &BTreeMap<u32, String>) -> bool {
    let started = running.get(&said.pid);
    let same = |at: &String| match &said.proc_start {
        Some(said) => words(said) == *at,
        None => utc::parse_ps(at).is_some_and(|process| {
            let session = UNIX_EPOCH + Duration::from_millis(said.started_at);
            process <= session + PS_STEP
        }),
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
            version: said.version.and_then(|version| version.parse().ok()),
            restarts_into: None,
        }
    }
}

fn words(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
