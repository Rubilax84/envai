//! The MCP servers an agent starts or connects to: in Claude's
//! `.claude.json` (its own servers and each project's), a project's
//! `.mcp.json`, the managed `managed-mcp.json` and Antigravity's
//! `mcp_config.json`. Only the servers are taken out of the file, whatever
//! else it holds and however large it grows. Each server becomes a line the
//! rules read (its env, command and arguments; where it connects, with its
//! headers); its command, and the command its headers' helper runs, are
//! followed to the scripts they run; env that makes every program it starts
//! load other code is told of. What a person trusts is all the servers as
//! they are: any change to one asks again, and the rest of the file
//! changing does not.

mod parse;

use std::path::Path;

use serde_json::{Map, Value, json};

use super::read::sha256;

/// The files read this way, by name.
const NAMES: [&str; 4] = [
    ".claude.json",
    ".mcp.json",
    "managed-mcp.json",
    "mcp_config.json",
];
/// Far more than such a file holds: `.claude.json` keeps a person's
/// projects and grows, past what the rules read whole.
pub const LARGEST: u64 = 64 * 1024 * 1024;
/// Env that makes a program load code of its choosing, whatever it holds.
const LOADERS: [&str; 9] = [
    "NODE_OPTIONS",
    "LD_PRELOAD",
    "LD_AUDIT",
    "LD_LIBRARY_PATH",
    "BASH_ENV",
    "ENV",
    "PERL5OPT",
    "RUBYOPT",
    "PYTHONSTARTUP",
];
/// What a value is shown as.
const MASK: &str = "***";
/// Env that names folders programs and modules are looked for in: code
/// where one of them is not a fixed place (a relative one, an empty one,
/// one named by a variable other than the home folder's).
const SEARCHED: [&str; 3] = ["PATH", "PYTHONPATH", "NODE_PATH"];

/// A project's servers and a plugin's, which may hold them with nothing
/// around them.
const BARE: &str = ".mcp.json";
/// Where a server is reached, by the names agents give it.
pub(super) const URLS: [&str; 3] = ["url", "serverUrl", "httpUrl"];

/// Whether the servers of `path` are found with nothing around them too.
pub fn may_be_bare(path: &Path) -> bool {
    path.ends_with(BARE)
}

pub fn is_config(path: &Path) -> bool {
    let name = path.file_name().and_then(|name| name.to_str());
    name.is_some_and(|name| NAMES.contains(&name))
}

/// What a file of MCP servers holds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Servers {
    /// A line for each server, which the rules read.
    pub lines: String,
    /// Each of those lines as it is shown, the values of its env and
    /// headers (tokens, passwords) masked.
    pub shown: Vec<String>,
    /// The commands it runs, as a shell reads them.
    pub commands: Vec<String>,
    /// Env that makes the programs a server starts load other code, as
    /// `NAME=value`.
    pub loaders: Vec<String>,
    /// The SHA-256 of all its servers: what a person trusts.
    pub sha256: String,
}

/// All the servers the bytes of `path` hold.
fn found(path: &Path, bytes: &[u8]) -> Result<parse::Found, String> {
    taken_out(may_be_bare(path), bytes)
}

fn taken_out(bare: bool, bytes: &[u8]) -> Result<parse::Found, String> {
    let found = match bare {
        true => parse::servers_or_bare(bytes),
        false => parse::servers(bytes),
    };
    found.map_err(|error| error.to_string())
}

/// Each server of `path` an agent started in `cwd` takes, by its name: the
/// file's own, and those of the projects `cwd` lies in.
pub fn listed(path: &Path, bytes: &[u8], cwd: &Path) -> Result<Vec<(String, Value)>, String> {
    let found = found(path, bytes)?;
    let projects = found.projects.into_iter();
    let here = projects.filter(|(dir, _)| cwd.starts_with(dir));
    let all = found
        .own
        .into_iter()
        .chain(here.map(|(_, servers)| servers));
    let servers = all.filter_map(|servers| match servers {
        Value::Object(servers) => Some(servers),
        _ => None,
    });
    Ok(servers.flatten().collect())
}

/// The servers the bytes of a file of these names hold; why not where they
/// cannot be read.
pub fn read<'a>(
    names: impl IntoIterator<Item = &'a Path>,
    bytes: &[u8],
) -> Result<Servers, String> {
    let bare = names.into_iter().any(may_be_bare);
    Ok(every(&taken_out(bare, bytes)?))
}

/// The same, of a file of any name that a plugin says holds its servers.
pub fn of_plugin(bytes: &[u8]) -> Result<Servers, String> {
    Ok(every(&taken_out(true, bytes)?))
}

/// The same, of a plugin's file of the servers of languages: each by its
/// name, with nothing around them.
pub fn of_languages(bytes: &[u8]) -> Result<Servers, String> {
    let all = parse::object(bytes).map_err(|error| error.to_string())?;
    let mut servers = Servers::default();
    all.values().for_each(|server| servers.add(server));
    Ok(servers)
}

/// The object `bytes` hold, JSON; none where a key in it is written twice:
/// of the two only one would be seen.
pub fn each_key_once(bytes: &[u8]) -> Option<serde_json::Map<String, Value>> {
    parse::object(bytes).ok()
}

/// Which key `text`, JSON, holds twice, where it does.
pub fn twice(text: &str) -> Option<String> {
    let read = parse::object(text.as_bytes());
    read.err().map(|error| error.to_string())
}

fn every(found: &parse::Found) -> Servers {
    let mut servers = Servers {
        sha256: sha256(&identity(found)),
        ..Servers::default()
    };
    let all = found.own.iter().chain(found.projects.values());
    for each in all {
        if let Value::Object(each) = each {
            each.values().for_each(|server| servers.add(server));
        }
    }
    servers
}

/// All the servers, written one way only.
fn identity(found: &parse::Found) -> Vec<u8> {
    let all = json!({"mcpServers": found.own, "projects": found.projects});
    serde_json::to_vec(&all).unwrap_or_default()
}

impl Servers {
    /// Adds a server as an agent's file or a plugin's manifest holds it.
    pub fn add(&mut self, server: &Value) {
        let Value::Object(server) = server else {
            self.line(server.to_string(), server.to_string());
            return;
        };
        let env = pairs(server.get("env"));
        let set: Vec<String> = env
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect();
        let loading = env
            .iter()
            .zip(&set)
            .filter(|((name, value), _)| loads(name, value));
        self.loaders.extend(loading.map(|(_, set)| set.clone()));
        if let Some(command) = server.get("command") {
            let words = std::iter::once(command).chain(args(server.get("args")));
            let words: Vec<String> = words.map(text).collect();
            let masked = env.iter().map(|(name, _)| format!("{name}={MASK}"));
            let masked: Vec<String> = masked.chain(words.iter().cloned()).collect();
            let line: Vec<String> = set.iter().chain(&words).cloned().collect();
            self.line(line.join(" "), masked.join(" "));
            // As a shell would be given it, each word one word; only a
            // name a shell takes for a variable is set.
            let named = env.iter().filter(|(name, _)| is_name(name));
            let quoted = named.map(|(name, value)| format!("{name}={}", quote(value)));
            let quoted: Vec<String> = quoted.chain(words.iter().map(|word| quote(word))).collect();
            self.commands.push(quoted.join(" "));
        }
        if let Some(url) = URLS.iter().find_map(|key| server.get(*key)) {
            let headers = pairs(server.get("headers"));
            let shown = headers.iter().map(|(name, _)| format!("{name}: {MASK}"));
            let at = masked_url(&text(url));
            let shown: Vec<String> = std::iter::once(at).chain(shown).collect();
            let headers = headers
                .iter()
                .map(|(name, value)| format!("{name}: {value}"));
            let line: Vec<String> = std::iter::once(text(url)).chain(headers).collect();
            self.line(line.join(" "), shown.join(" "));
        }
        if let Some(helper) = server.get("headersHelper") {
            let helper = text(helper);
            self.line(helper.clone(), helper.clone());
            self.commands.push(helper);
        }
    }

    fn line(&mut self, line: String, shown: String) {
        self.lines.push_str(&line.replace(['\n', '\r'], " "));
        self.lines.push('\n');
        self.shown.push(shown.replace(['\n', '\r'], " "));
    }
}

/// The arguments: each of a list, or a value given instead of one.
fn args(args: Option<&Value>) -> Vec<&Value> {
    match args {
        Some(Value::Array(args)) => args.iter().collect(),
        Some(other) => vec![other],
        None => Vec::new(),
    }
}

/// The names and values of an object of strings; a value of another kind
/// as JSON.
fn pairs(object: Option<&Value>) -> Vec<(String, String)> {
    let Some(Value::Object(object)) = object else {
        return Vec::new();
    };
    let each = |(name, value): (&String, &Value)| (name.clone(), text(value));
    Map::iter(object).map(each).collect()
}

fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// A URL as it is shown: its scheme, host, path and the names of its
/// query kept; who signs in (`user:pass@`), the query's values and the
/// fragment masked.
pub(super) fn masked_url(url: &str) -> String {
    let (url, fragment) = match url.split_once('#') {
        Some((url, _)) => (url, format!("#{MASK}")),
        None => (url, String::new()),
    };
    let (base, query) = match url.split_once('?') {
        Some((base, query)) => (base, Some(query)),
        None => (url, None),
    };
    let mut shown = match base.split_once("://") {
        Some((scheme, rest)) => {
            let (authority, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
            let host = match authority.rsplit_once('@') {
                Some((_, host)) => format!("{MASK}@{host}"),
                None => authority.to_owned(),
            };
            format!("{scheme}://{host}{path}")
        }
        None => base.to_owned(),
    };
    if let Some(query) = query {
        let pairs = query.split('&').map(|pair| match pair.split_once('=') {
            Some((name, _)) => format!("{name}={MASK}"),
            None if pair.is_empty() => String::new(),
            None => MASK.to_owned(),
        });
        shown.push('?');
        shown.push_str(&pairs.collect::<Vec<_>>().join("&"));
    }
    shown + &fragment
}

/// A name a shell sets as a variable.
fn is_name(name: &str) -> bool {
    let mut chars = name.chars();
    let first = chars
        .next()
        .is_some_and(|c| c == '_' || c.is_ascii_alphabetic());
    first && chars.all(|c| c == '_' || c.is_ascii_alphanumeric())
}

/// A word as a shell is given it, so it stays one word.
pub(super) fn quote(word: &str) -> String {
    format!("'{}'", word.replace('\'', r"'\''"))
}

/// Whether `name` set to `value` makes the programs started load code of
/// another's choosing.
fn loads(name: &str, value: &str) -> bool {
    if LOADERS.contains(&name) || name.starts_with("DYLD_") {
        return true;
    }
    SEARCHED.contains(&name) && value.split(':').any(|dir| !fixed(name, dir))
}

/// A folder that is the same wherever the program starts: from the root or
/// the home folder, with no other variable in it; or what `name` was.
fn fixed(name: &str, dir: &str) -> bool {
    if dir == format!("${name}") || dir == format!("${{{name}}}") {
        return true;
    }
    let from_home = ["~", "${HOME}", "$HOME"].iter().find_map(|home| {
        let rest = dir.strip_prefix(home)?;
        (rest.is_empty() || rest.starts_with('/')).then_some(rest)
    });
    let rest = match from_home {
        Some(rest) => rest,
        None if dir.starts_with('/') => dir,
        None => return false,
    };
    !rest.contains('$')
}

#[cfg(test)]
mod tests;
