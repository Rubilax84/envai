//! The MCP servers a Claude takes along where the person named them. They
//! run outside its walls where it is confined.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::path::Path;

use anyhow::{Context, Result, bail};
use serde_json::{Map, Value, json};

use super::claude::account_file;
use super::config::NestConfig;
use super::fsutil::{private_dir, write_atomic};
use super::launch::short_hash;
use super::nest::Nest;
use super::paths::Paths;
use super::plain_file;

pub mod allowed;

const SERVERS: &str = "mcpServers";
const PROJECTS: &str = "projects";

pub fn checked(name: &str) -> Result<String> {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    if !name.chars().all(plain) {
        bail!("'{name}' is not the name of an MCP server")
    }
    Ok(name.into())
}

/// What Claude is told instead of looking for servers by itself.
#[derive(Debug, Default)]
pub struct Taken {
    pub args: Vec<String>,
    pub missing: Vec<String>,
    /// The only ones it may start, where that can be told.
    pub allowed: Option<Value>,
}

/// Claude goes by the name alone, and a project may have a server under any
/// name. So it is given the servers themselves, as the person added them to the
/// profile, and looks for no others. Those that `args` pass are the person's
/// own as well.
pub fn take(
    nest: &Nest,
    config: &NestConfig,
    paths: &Paths,
    cwd: &Path,
    args: &[OsString],
) -> Result<Taken> {
    let Some(named) = &config.allow_mcp else {
        return Ok(Taken::default());
    };
    let account = read(&nest.profile(), paths);
    let mut servers = Map::new();
    let mut taken = Taken {
        args: ["--no-chrome", "--strict-mcp-config"]
            .map(String::from)
            .into(),
        ..Default::default()
    };
    for name in named {
        match find(&account, name, cwd) {
            Some(server) => {
                servers.insert(name.clone(), server.clone());
            }
            None => taken.missing.push(name.clone()),
        }
    }
    taken.allowed = allowed::list(&servers, args, cwd);
    if !servers.is_empty() {
        let file = keep(nest, servers)?;
        taken.args.push(format!("--mcp-config={file}"));
    }
    Ok(taken)
}

/// The command of the server `name` the JSON settings `file` has for every
/// folder, empty where it names none.
pub fn command_in(file: &Path, name: &str) -> Option<String> {
    let settings: Value = serde_json::from_slice(&plain_file::bytes(file).ok()?).ok()?;
    let server = settings[SERVERS].get(name)?;
    Some(server["command"].as_str().unwrap_or_default().to_owned())
}

/// What can be named: the servers of the profile, in whatever folder.
pub fn known(profile: &Path, paths: &Paths) -> BTreeSet<String> {
    let account = read(profile, paths);
    let projects = account.get(PROJECTS).and_then(Value::as_object);
    let places = projects.into_iter().flat_map(Map::values).chain([&account]);
    let servers = places.filter_map(|place| place.get(SERVERS)?.as_object());
    servers.flat_map(Map::keys).cloned().collect()
}

/// Named for the folder or one above it, or else for the whole profile.
fn find<'a>(account: &'a Value, name: &str, cwd: &Path) -> Option<&'a Value> {
    let of = |place: &'a Value| place.get(SERVERS)?.get(name);
    let projects = account.get(PROJECTS);
    let mut above = cwd
        .ancestors()
        .filter_map(|dir| projects?.get(dir.to_str()?));
    above.find_map(of).or_else(|| of(account))
}

/// A server may be known by a token: the file is the profile's own, as the one
/// it was read from.
fn keep(nest: &Nest, servers: Map<String, Value>) -> Result<String> {
    let dir = nest.settings_dir();
    private_dir(&dir)?;
    let folder = short_hash(nest.root().as_os_str().as_encoded_bytes());
    let file = dir.join(format!("mcp-{folder}.json"));
    write_atomic(
        &file,
        &serde_json::to_vec_pretty(&json!({ SERVERS: servers }))?,
    )?;
    let file = file.to_str().context("the profile's path is not text")?;
    Ok(file.into())
}

fn read(profile: &Path, paths: &Paths) -> Value {
    let file = plain_file::bytes(&account_file(profile, &paths.home));
    let account = file
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok());
    account.unwrap_or_default()
}
