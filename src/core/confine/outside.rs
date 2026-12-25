//! What Claude starts beside itself, and whether anything holds it. The
//! sandbox is around its commands alone: MCP servers, hooks and the programs
//! its settings name run with all the rights of the person, walls or none.
//! It is told from the settings as they are at the start; what an
//! organisation sets from its server is not seen here.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::settings_files::{Read, read, with_the_project};
use crate::core::base::SETTINGS;
use crate::core::config::NestConfig;
use crate::core::nest::Nest;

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
    pub cwd: &'a Path,
    /// After those of the settings.
    pub args: &'a [OsString],
    /// The settings an administrator put on this computer.
    pub managed: &'a [PathBuf],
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
const LETS_SERVERS: &str = "allowedMcpServers";
/// Flags that bring settings or plugins, which are not read here.
const BRING_HELPERS: [&str; 3] = ["--settings", "--plugin-dir", "--plugin-url"];

pub fn rows(start: &Start) -> [Row; 4] {
    let files = start.settings();
    [
        commands(start),
        servers(start, &files),
        hooks(start),
        helpers(start, &files),
    ]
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
        Some(_) => match start.given(&BRING_SERVERS) {
            Some(flag) => loose(format!("{flag} may bring one")),
            // An agent's own file may name a server, which only a wholly
            // strict start shuts.
            None if !start.config.strict.is_whole() => {
                loose("allow-mcp is none, but an agent may bring its own".into())
            }
            None => match keys(files, lets_servers).as_slice() {
                [] => row(Process::Servers, Status::Off, "allow-mcp is none"),
                named => loose(named.join("; ")),
            },
        },
    }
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
    match start.managed.iter().find(|file| file.exists()) {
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
    let is_unread = |(_, read): &&(PathBuf, Read)| matches!(read, Read::Unreadable);
    if let Some((file, _)) = files.iter().find(is_unread) {
        return unknown(format!("{} cannot be read as settings", file.display()));
    }
    let named = keys(files, named_in);
    match named.is_empty() {
        true => row(Process::Helpers, Status::Off, "no settings name one"),
        false => row(Process::Helpers, Status::Loose, named.join("; ")),
    }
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
    match settings.get(LETS_SERVERS) {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(names)) if names.is_empty() => Vec::new(),
        Some(_) => vec![LETS_SERVERS],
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
    /// Every settings file it reads beside what envai hands it.
    fn settings(&self) -> Vec<(PathBuf, Read)> {
        let mut files = with_the_project(self.nest, self.cwd);
        files.push(self.nest.profile().join(SETTINGS));
        files.extend(self.config.base.iter().map(|base| base.join(SETTINGS)));
        let read = |file: PathBuf| {
            let read = read(&file);
            (file, read)
        };
        files.into_iter().map(read).collect()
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
