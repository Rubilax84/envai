//! The walls of a confined profile: what is open, what stays shut inside
//! what is open, and what may not move them.

use std::ffi::OsString;
use std::fmt;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

pub mod guarantees;
pub mod outside;
mod settings_files;
#[cfg(test)]
mod tests;
mod toolchains;
mod widened;

use super::claude::shared_temp;
use super::config::NestConfig;
use super::folders::folders_in;
use super::github::Login;
use super::isolation::{escape, merge, on_all_of};
use super::nest::{NEST_DIR, Nest};
use super::paths::Paths;
use super::recall::earlier;
pub use settings_files::{copied, forbidden_by_project, of_project};
pub(super) use toolchains::{CREDENTIALS, builds};
use widened::Widened;
pub use widened::open_to_tools;

/// What others start without the walls: git, editors, the next Claude. It
/// shuts these to commands itself, but only where the session is.
pub(super) const STARTED: [&str; 18] = [
    ".claude/agents",
    ".claude/commands",
    ".claude/hooks",
    ".claude/settings.json",
    ".claude/settings.local.json",
    ".claude/skills",
    ".git/commondir",
    ".git/config",
    ".git/config.worktree",
    ".git/hooks",
    ".git/modules/**/commondir",
    ".git/modules/**/config",
    ".git/modules/**/hooks",
    ".git/worktrees/*/commondir",
    ".git/worktrees/*/config.worktree",
    ".idea",
    ".mcp.json",
    ".vscode",
];

/// The sandbox shuts these to commands besides, where the session is.
pub(super) const SHUT_BY_SANDBOX: [&str; 14] = [
    ".bash_profile",
    ".bashrc",
    ".claude/launch.json",
    ".claude/loop.md",
    ".claude/output-styles",
    ".claude/scheduled_tasks.json",
    ".claude/workflows",
    ".git/worktrees",
    ".gitconfig",
    ".gitmodules",
    ".profile",
    ".ripgreprc",
    ".zprofile",
    ".zshrc",
];

/// What the next Claude starts unasked: hooks and servers.
const OF_SETTINGS: [&str; 3] = [
    ".claude/settings.json",
    ".claude/settings.local.json",
    ".mcp.json",
];

/// Of a worktree or a submodule it is a file, and says where git goes.
pub(super) const GIT: &str = ".git";

/// A profile of a folder inside, whoever's it is. Beside them lies what Claude
/// remembers, which its own tools write.
const PROFILES: [&str; 3] = [".envai/bin", ".envai/home", ".envai/settings"];

/// What does not hold around a start, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loose {
    pub what: &'static str,
    pub why: String,
}

impl fmt::Display for Loose {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}: {}", self.what, self.why)
    }
}

pub fn walls(nest: &Nest, config: &NestConfig, paths: &Paths) -> Value {
    let in_home = |names: &[&str]| -> Vec<PathBuf> {
        names.iter().map(|name| paths.home.join(name)).collect()
    };
    let mut shared: Vec<PathBuf> = config.base.iter().cloned().collect();
    let own = own(nest, config);
    let open = config.allow_read.iter();
    shared.extend(open.flat_map(|dir| besides(dir, &own)));
    shared.extend(earlier_of(nest, config, paths));
    let os = paths.places.os;
    let common = fs::metadata(&paths.home).map_or(Vec::new(), |home| shared_temp(os, home.uid()));
    let mut unreadable = vec![paths.home.clone()];
    unreadable.extend(in_home(&CREDENTIALS));
    unreadable.push(places("*"));
    unreadable.extend(common.iter().cloned());
    let mut unwritable = shared.clone();
    unwritable.extend(nest.guarded());
    unwritable.push(nest.profile());
    unwritable.extend(github_of(nest));
    unwritable.extend(own.iter().flat_map(|dir| started_in(dir)));
    let mut kept = own.clone();
    kept.push(&paths.home);
    unwritable.extend(common.iter().flat_map(|dir| around(dir, &kept)));
    let mut walls = json!({
        "permissions": {
            "blockReadsOutsideWorkingDirectories": true,
            "blockWritesOutsideWorkingDirectories": true,
            "additionalDirectories": shared.iter().chain(&config.allow_edit).collect::<Vec<_>>(),
            "deny": unchangeable(nest, config, &shared),
        },
        "sandbox": {
            "filesystem": {
                "denyRead": unreadable,
                "allowRead": readable(nest, config, paths),
                "denyWrite": unwritable,
            },
        },
    });
    merge(&mut walls, commands_held(config));
    if config.allow_mcp.is_some() {
        merge(&mut walls, json!({ "disableClaudeAiConnectors": true }));
    }
    if config.strict.is_whole() {
        merge(&mut walls, json!({ "disableAllHooks": true }));
    }
    if let Some(project) = nest.original() {
        merge(&mut walls, around_a_copy(nest.root(), project));
    }
    walls
}

/// What the walls open for reading of all they shut.
pub fn readable(nest: &Nest, config: &NestConfig, paths: &Paths) -> Vec<PathBuf> {
    let own = own(nest, config).into_iter().map(Path::to_path_buf);
    let mut readable: Vec<PathBuf> = own.collect();
    readable.extend(config.base.iter().cloned());
    readable.extend(config.allow_read.iter().cloned());
    readable.extend(earlier_of(nest, config, paths));
    readable.extend(builds(paths));
    readable.push(passing(nest));
    readable.extend(github_of(nest));
    readable
}

fn earlier_of(nest: &Nest, config: &NestConfig, paths: &Paths) -> Option<PathBuf> {
    let gives = config.gives_earlier();
    gives.then(|| earlier::place(paths, nest.root(), &nest.profile()))
}

fn github_of(nest: &Nest) -> Option<PathBuf> {
    Login::of(nest).map(|login| login.dir().to_path_buf())
}

/// Around a Claude in a copy of `project`: all of the copy is its to change,
/// whichever folder of it it starts in, and nothing of the project. The rules
/// keep its own tools from a project that lies in a folder they were given.
/// They would keep them from a copy that does not lie apart as well, so that
/// one goes without.
pub fn around_a_copy(copy: &Path, project: &Path) -> Value {
    let rules = match lies_apart(copy, project) {
        true => vec![on_all_of("Read", project), on_all_of("Edit", project)],
        false => Vec::new(),
    };
    json!({
        "permissions": { "additionalDirectories": [copy], "deny": rules },
        "sandbox": {
            "filesystem": {
                "allowWrite": [copy],
                "denyWrite": [project],
                "denyRead": [project],
            },
        },
    })
}

/// Whether the copy lies outside its project. That of a repository around the
/// folder of the copies does not.
pub fn lies_apart(copy: &Path, project: &Path) -> bool {
    !copy.starts_with(project)
}

/// The wall around commands alone: Claude runs them in its sandbox or not at
/// all, there they change what it may change, and reach the sites named.
/// What they read, and Claude's own tools, it does not hold.
pub fn commands_held(config: &NestConfig) -> Value {
    let mut held = json!({
        "sandbox": {
            "enabled": true,
            "failIfUnavailable": true,
            "allowUnsandboxedCommands": false,
            "filesystem": { "allowWrite": config.allow_edit },
        },
    });
    if let Some(sites) = &config.allow_net {
        merge(&mut held, only(sites));
    }
    held
}

/// What opens the wall around commands besides: settings envai does not
/// write, whose lists gather with it. Each in words. Where any site may be
/// reached, no way out to one opens more; a socket does.
pub fn opened(nest: &Nest, config: &NestConfig, cwd: &Path, args: &[OsString]) -> Vec<String> {
    let widened = Widened::of(nest, config, &of_project(nest, cwd), args);
    let of_network = config.allow_net.is_some().then_some(widened.network);
    let always = widened.files.into_iter().chain(widened.sockets);
    always.chain(of_network.into_iter().flatten()).collect()
}

/// Of the sites, commands reach these. Claude's own tools go past the sandbox,
/// to any site and to the search, and nothing but all of them can be shut.
fn only(sites: &[String]) -> Value {
    json!({
        "permissions": { "deny": REACHING_OUT },
        "sandbox": { "network": { "strictAllowlist": true, "allowedDomains": sites } },
    })
}

/// The folders Claude works in: the session's, and what it was given besides.
fn own<'a>(nest: &'a Nest, config: &'a NestConfig) -> Vec<&'a Path> {
    let given = config.allow_edit.iter().map(PathBuf::as_path);
    [nest.root()].into_iter().chain(given).collect()
}

/// What a folder open for reading adds to the ones Claude works in. It may be
/// one of those, or hold some: shut for writing as a whole, it would shut
/// them too. The folders beside them stand for it then.
fn besides(open: &Path, own: &[&Path]) -> Vec<PathBuf> {
    if own.contains(&open) {
        return Vec::new();
    }
    if !own.iter().any(|dir| dir.starts_with(open)) {
        return vec![open.into()];
    }
    let inside = folders_in(open).into_iter();
    inside.flat_map(|dir| besides(&dir, own)).collect()
}

/// A place shut for writing that may hold one `kept` open, a folder Claude
/// works in or the home folder, whose own walls hold inside it (Claude's
/// temporary folder holds a test's home): by its real name, the folders
/// beside them stand for it then.
fn around(shut: &Path, kept: &[&Path]) -> Vec<PathBuf> {
    let real = shut.canonicalize().unwrap_or_else(|_| shut.to_path_buf());
    if !kept.iter().any(|dir| dir.starts_with(&real)) {
        return vec![shut.into()];
    }
    besides(&real, kept)
}

/// Around the home folder there are no walls: everything is inside.
pub fn can_hold(root: &Path, home: &Path) -> bool {
    !home.starts_with(root)
}

/// Under the system's own name of `/tmp`: the sandbox sees no other.
fn places(name: &str) -> PathBuf {
    let tmp = Path::new("/tmp");
    let tmp = tmp.canonicalize().unwrap_or_else(|_| tmp.to_path_buf());
    tmp.join(format!("envai-{name}"))
}

/// What Claude writes in passing goes to a place of the folder's own. Claude
/// takes one only if the whole path, its own part included, has 44 characters
/// at most: hence the short name.
pub fn passing(nest: &Nest) -> PathBuf {
    let mut hash = Sha256::new();
    for path in [nest.root(), &nest.profile()] {
        hash.update(path.as_os_str().as_encoded_bytes());
        hash.update([0]);
    }
    places(&hex::encode(hash.finalize())[..7])
}

/// The sandbox holds the commands; this holds the tools that edit files. They
/// may edit what they may read unless told, and a profile inside the folder
/// has hooks and plugins, which run outside the walls. So do those of git and
/// of the settings, and where nothing is asked nothing else stops a tool.
fn unchangeable(nest: &Nest, config: &NestConfig, shared: &[PathBuf]) -> Vec<String> {
    let profile = holds_profile(nest, config).then(|| nest.profile());
    let whole = shared.iter().chain(&profile);
    let inside = own(nest, config).into_iter().flat_map(|dir| {
        let of_git = STARTED.iter().filter(|name| name.starts_with(".git/"));
        let started = of_git.chain(&OF_SETTINGS).map(|name| name.to_string());
        let profiles = PROFILES.map(|name| format!("{name}/**"));
        let anywhere = profiles.into_iter().chain(started);
        let files = git_files(dir);
        let files: Vec<_> = files.iter().map(|file| escape(file)).collect();
        let dir = escape(dir);
        anywhere
            .map(move |name| format!("{dir}/**/{name}"))
            .chain(files)
    });
    whole
        .map(|dir| on_all_of("Edit", dir))
        .chain(inside.map(|path| format!("Edit(/{path})")))
        .collect()
}

/// A pattern stops a write and not the renaming of the folder around it, and
/// a name in full stops both. What is there is told by its name, here and one
/// folder down: a name of what is not would keep builds from removing theirs.
/// Builds remove neither the folder itself nor a repository in it. There the
/// folders of git and of Claude are told before they come, or one made under
/// another name could take theirs with all that is in it.
fn started_in(dir: &Path) -> Vec<PathBuf> {
    let names = || STARTED.iter().chain([&NEST_DIR]);
    let anywhere = names().map(|name| dir.join("**").join(name));
    let there = near(dir).into_iter().flat_map(|place| {
        let stays = place == dir || place.join(GIT).exists();
        let there = names().filter(|name| {
            let is_told = stays && name.contains('/') || is_begun(&place, name);
            is_told && !name.contains('*')
        });
        let there: Vec<_> = there.map(|name| place.join(name)).collect();
        there
    });
    anywhere.chain(there).chain(git_files(dir)).collect()
}

fn git_files(dir: &Path) -> Vec<PathBuf> {
    let files = near(dir).into_iter().map(|place| place.join(GIT));
    files.filter(|file| file.is_file()).collect()
}

fn near(dir: &Path) -> Vec<PathBuf> {
    let mut places = folders_in(dir);
    places.push(dir.into());
    places
}

fn is_begun(place: &Path, name: &str) -> bool {
    let first = Path::new(name).components().next();
    first.is_some_and(|first| place.join(first).exists())
}

fn holds_profile(nest: &Nest, config: &NestConfig) -> bool {
    let profile = nest.profile();
    own(nest, config).iter().any(|dir| profile.starts_with(dir))
}

/// What Claude writes into its profile itself goes elsewhere when the profile
/// is shut: its memory beside it, its plans where Claude lets them be, which
/// is under the folder it was started in.
pub fn keep_notes(settings: &mut Value, nest: &Nest, config: &NestConfig) {
    let Some(settings) = settings
        .as_object_mut()
        .filter(|_| holds_profile(nest, config))
    else {
        return;
    };
    for (key, place) in [
        ("autoMemoryDirectory", json!(nest.dir().join("memory"))),
        ("plansDirectory", json!(".claude/plans")),
    ] {
        settings.entry(key).or_insert(place);
    }
}

/// Lists gather, so what the base and the caller say could open a door in the
/// walls. Of the sandbox they keep the sites it may reach and what is shut
/// besides; of the permissions, whatever opens no other folder.
pub fn tighten(settings: &mut Value, config: &NestConfig) {
    tighten_sandbox(settings, config);
    let Some(settings) = settings.as_object_mut() else {
        return;
    };
    if let Some(permissions) = settings
        .get_mut("permissions")
        .and_then(Value::as_object_mut)
    {
        permissions.remove("additionalDirectories");
        if let Some(allow) = permissions.get_mut("allow").and_then(Value::as_array_mut) {
            let opens = |rule: &str| {
                opens_elsewhere(rule) || config.allow_net.is_some() && reaches_out(rule)
            };
            allow.retain(|rule| !rule.as_str().is_some_and(opens));
        }
    }
}

/// The same for the sandbox alone: a command the settings let out of it, or
/// a folder they open there, would be a door as well.
pub fn tighten_sandbox(settings: &mut Value, config: &NestConfig) {
    if let Some(sandbox) = settings.get_mut("sandbox") {
        *sandbox = kept_of_sandbox(sandbox, config);
    }
}

const REACHING_OUT: [&str; 2] = ["WebFetch", "WebSearch"];
/// The last only where no sites were named.
const KEPT_OF_NETWORK: [&str; 3] = ["deniedDomains", "allowLocalBinding", "allowedDomains"];
const KEPT_OF_FILES: [&str; 2] = ["denyRead", "denyWrite"];

fn kept_of_sandbox(sandbox: &Value, config: &NestConfig) -> Value {
    let of_network = match config.allow_net {
        Some(_) => &KEPT_OF_NETWORK[..2],
        None => &KEPT_OF_NETWORK[..],
    };
    let part = |name: &str, keys: &[&str]| -> Map<String, Value> {
        let part = sandbox.get(name).and_then(Value::as_object);
        part.into_iter()
            .flatten()
            .filter(|(key, _)| keys.contains(&key.as_str()))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect()
    };
    let mut kept = Map::new();
    for (name, keys) in [("network", of_network), ("filesystem", &KEPT_OF_FILES[..])] {
        let part = part(name, keys);
        if !part.is_empty() {
            kept.insert(name.into(), part.into());
        }
    }
    Value::Object(kept)
}

const FILE_TOOLS: [&str; 7] = [
    "Edit",
    "Glob",
    "Grep",
    "MultiEdit",
    "NotebookEdit",
    "Read",
    "Write",
];

/// A site such a rule allows is one that commands may reach too.
fn reaches_out(rule: &str) -> bool {
    let tool = rule.split('(').next().unwrap_or_default();
    REACHING_OUT.contains(&tool.trim())
}

/// A file rule whose path leaves the folder: from the root, from home, or up.
fn opens_elsewhere(rule: &str) -> bool {
    let Some((tool, path)) = rule.split_once('(') else {
        return false;
    };
    let path = path.trim_end_matches(')').trim();
    let up = Path::new(path)
        .components()
        .any(|part| part.as_os_str() == "..");
    FILE_TOOLS.contains(&tool.trim()) && (path.starts_with(['/', '~']) || up)
}
