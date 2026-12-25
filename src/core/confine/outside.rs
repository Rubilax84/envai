//! What Claude starts beside itself, and whether anything holds it. The
//! sandbox is around its commands alone: MCP servers, hooks and the programs
//! its settings name run with all the rights of the person, walls or none.
//! It is told from the settings as they are at the start; what an
//! organisation sets from its server is not seen here.

use std::ffi::OsString;
use std::path::PathBuf;

use serde_json::Value;

use super::Loose;
use super::settings_files::{Read, read};
use crate::core::base::SETTINGS;
use crate::core::config::NestConfig;
use crate::core::nest::Nest;
use crate::core::scan::Managed;
use crate::core::servers::allowed;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Process {
    Commands,
    Servers,
    Hooks,
    /// The programs settings name: for a key, a token, a language server.
    Helpers,
}

impl Process {
    pub fn name(self) -> &'static str {
        match self {
            Process::Commands => "commands",
            Process::Servers => "MCP servers",
            Process::Hooks => "hooks",
            Process::Helpers => "helper programs",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// It runs inside the walls.
    Walled,
    /// There is none, or it is turned off.
    Off,
    /// It runs with nothing of envai's around it.
    Loose,
    /// It cannot be told, which is no better.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub process: Process,
    pub status: Status,
    pub why: String,
}

impl Row {
    pub fn is_held(&self) -> bool {
        matches!(self.status, Status::Walled | Status::Off)
    }
}

/// The start of Claude that is asked about.
pub struct Start<'a> {
    pub nest: &'a Nest,
    /// The folder's settings as the start reads them.
    pub config: &'a NestConfig,
    /// The settings files of the project it reads, `of_project`.
    pub project: &'a [PathBuf],
    /// After those of the settings.
    pub args: &'a [OsString],
    /// What an administrator put on this computer.
    pub managed: &'a Managed,
}

/// Settings that name a program Claude runs by itself. Not the status line
/// and the like, which go with the hooks.
const HELPERS: [&str; 7] = [
    "apiKeyHelper",
    "awsAuthRefresh",
    "awsCredentialExport",
    "customHeadersHelper",
    "gcpAuthRefresh",
    "otelHeadersHelper",
    "subagentStatusLine",
];
const PLUGINS: &str = "enabledPlugins";
/// Flags that bring a server along though none is allowed.
const BRING_SERVERS: [&str; 2] = ["--mcp-config", "--chrome"];
/// Flags that bring settings or plugins, which are not read here.
const BRING_HELPERS: [&str; 3] = ["--settings", "--plugin-dir", "--plugin-url"];

pub fn rows(start: &Start) -> [Row; 4] {
    let mut files = start.settings();
    let servers = servers(start, &files);
    files.extend(start.of_base());
    [
        commands(start),
        servers,
        hooks(start),
        helpers(start, &files),
    ]
}

/// What nothing holds, in words, for a start that is to have none of it.
pub fn loose(start: &Start) -> Vec<Loose> {
    let loose = rows(start).into_iter().filter(|row| !row.is_held());
    let loose = loose.map(|row| Loose {
        what: row.process.name(),
        why: row.why,
    });
    loose.collect()
}

fn row(process: Process, status: Status, why: impl Into<String>) -> Row {
    Row {
        process,
        status,
        why: why.into(),
    }
}

fn commands(start: &Start) -> Row {
    match start.config.holds_commands() {
        true => row(Process::Commands, Status::Walled, "in Claude's sandbox"),
        false => row(
            Process::Commands,
            Status::Loose,
            "confine and sandbox-commands are off",
        ),
    }
}

fn servers(start: &Start, files: &[(PathBuf, Read)]) -> Row {
    let loose = |why: String| row(Process::Servers, Status::Loose, why);
    match &start.config.allow_mcp {
        None => loose("allow-mcp is any".into()),
        Some(names) if !names.is_empty() => loose(format!("allow-mcp names {}", names.join(", "))),
        Some(_) => match (start.given(&BRING_SERVERS), unread(files)) {
            (Some(flag), _) => loose(format!("{flag} may bring one")),
            (None, Some(why)) => row(Process::Servers, Status::Unknown, why),
            (None, None) => match keys(files, lets_servers).as_slice() {
                [] => servers_of_managed(start),
                named => loose(named.join("; ")),
            },
        },
    }
}

/// With none allowed, those of an administrator are left: allow-mcp has no
/// say in them.
fn servers_of_managed(start: &Start) -> Row {
    let Managed { settings, servers } = start.managed;
    match there([servers].into_iter().chain(settings)) {
        Some(file) => row(
            Process::Servers,
            Status::Unknown,
            format!("{} may name some that start all the same", file.display()),
        ),
        None => row(Process::Servers, Status::Off, "allow-mcp is none"),
    }
}

fn there<'a>(mut files: impl Iterator<Item = &'a PathBuf>) -> Option<&'a PathBuf> {
    files.find(|file| file.exists())
}

fn hooks(start: &Start) -> Row {
    if !start.config.strict.is_whole() {
        return row(
            Process::Hooks,
            Status::Loose,
            "only strict whole turns them off",
        );
    }
    // What an administrator sets, nothing envai says turns off.
    match there(start.managed.settings.iter()) {
        Some(file) => row(
            Process::Hooks,
            Status::Unknown,
            format!("{} may set some that stay on", file.display()),
        ),
        None => row(Process::Hooks, Status::Off, "strict is whole"),
    }
}

fn helpers(start: &Start, files: &[(PathBuf, Read)]) -> Row {
    let unknown = |why: String| row(Process::Helpers, Status::Unknown, why);
    if let Some(flag) = start.given(&BRING_HELPERS) {
        return unknown(format!("{flag} may name some"));
    }
    if let Some(why) = unread(files) {
        return unknown(why);
    }
    let named = keys(files, named_in);
    match named.is_empty() {
        true => row(Process::Helpers, Status::Off, "no settings name one"),
        false => row(Process::Helpers, Status::Loose, named.join("; ")),
    }
}

/// The first file that may say anything: it cannot be read.
fn unread(files: &[(PathBuf, Read)]) -> Option<String> {
    let is_unread = |(_, read): &&(PathBuf, Read)| matches!(read, Read::Unreadable);
    let (file, _) = files.iter().find(is_unread)?;
    Some(format!("{} cannot be read as settings", file.display()))
}

fn with_what_it_says(file: PathBuf) -> (PathBuf, Read) {
    let read = read(&file);
    (file, read)
}

/// What `of` finds in each file, with where it stands.
fn keys(files: &[(PathBuf, Read)], of: fn(&Value) -> Vec<&'static str>) -> Vec<String> {
    let mut found = Vec::new();
    for (file, read) in files {
        if let Read::Settings(settings) = read {
            let keys = of(settings).into_iter();
            found.extend(keys.map(|key| format!("{key} in {}", file.display())));
        }
    }
    found
}

/// Claude adds up the lists of servers it may start from all its settings.
fn lets_servers(settings: &Value) -> Vec<&'static str> {
    match settings.get(allowed::KEY) {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(names)) if names.is_empty() => Vec::new(),
        Some(_) => vec![allowed::KEY],
    }
}

/// The keys of `settings` that make Claude run a program, never what they
/// say: a token may stand in it.
fn named_in(settings: &Value) -> Vec<&'static str> {
    let is_set = |key: &&str| match settings.get(key) {
        None | Some(Value::Null) => false,
        Some(Value::String(text)) => !text.trim().is_empty(),
        Some(_) => true,
    };
    let mut named: Vec<_> = HELPERS.into_iter().filter(is_set).collect();
    // One may hold a language server.
    let plugins = settings.get(PLUGINS).and_then(Value::as_object);
    let is_on = |on: &Value| !matches!(on, Value::Null | Value::Bool(false));
    if plugins.is_some_and(|plugins| plugins.values().any(is_on)) {
        named.push(PLUGINS);
    }
    named
}

impl Start<'_> {
    /// The settings files Claude reads by itself.
    fn settings(&self) -> Vec<(PathBuf, Read)> {
        let mut files = self.project.to_vec();
        files.push(self.nest.profile().join(SETTINGS));
        files.into_iter().map(with_what_it_says).collect()
    }

    /// Those of the base, which envai hands to Claude.
    fn of_base(&self) -> Option<(PathBuf, Read)> {
        let base = self.config.base.as_ref()?;
        Some(with_what_it_says(base.join(SETTINGS)))
    }

    /// The first of `flags` it is started with.
    fn given(&self, flags: &[&'static str]) -> Option<&'static str> {
        let set = self.config.args.iter().map(|arg| arg.as_bytes());
        let typed = self.args.iter().map(|arg| arg.as_encoded_bytes());
        let all: Vec<&[u8]> = set.chain(typed).collect();
        let is_given = |flag: &&&str| all.iter().any(|arg| is_flag(arg, flag));
        flags.iter().find(is_given).copied()
    }
}

/// Whether `arg` is `flag`, alone or with its value (`--flag=value`).
pub(super) fn is_flag(arg: &[u8], flag: &str) -> bool {
    let rest = arg.strip_prefix(flag.as_bytes());
    rest.is_some_and(|rest| rest.is_empty() || rest.starts_with(b"="))
}

#[cfg(test)]
mod tests;
