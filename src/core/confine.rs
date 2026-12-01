//! The walls of a confined profile: what is open, what stays shut inside
//! what is open, and what may not move them.

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::claude::shared_temp;
use super::config::NestConfig;
use super::isolation::escape;
use super::nest::{NEST_DIR, Nest};
use super::paths::Paths;

/// Toolchains and git settings most builds cannot do without.
const TOOLCHAINS: [&str; 13] = [
    ".gitconfig",
    ".config/git",
    ".local",
    ".nvm",
    ".volta",
    ".bun",
    ".npm",
    ".npmrc",
    ".cargo",
    ".rustup",
    ".pyenv",
    ".rbenv",
    "go",
];

/// The caches builds read, one by one: next to them lie the browsers'.
const CACHES: [&str; 13] = [
    "CocoaPods",
    "Homebrew",
    "Yarn",
    "deno",
    "go-build",
    "ms-playwright",
    "node-gyp",
    "org.swift.swiftpm",
    "pip",
    "pnpm",
    "pypoetry",
    "typescript",
    "uv",
];

/// Logins that lie among the toolchains.
const CREDENTIALS: [&str; 4] = [
    ".cargo/credentials",
    ".cargo/credentials.toml",
    ".config/git/credentials",
    ".local/share/keyrings",
];

/// What others start without the walls: git, editors, the next Claude. It
/// shuts these to commands itself, but only where the session is.
const STARTED: [&str; 11] = [
    ".claude/agents",
    ".claude/commands",
    ".claude/hooks",
    ".claude/settings.json",
    ".claude/settings.local.json",
    ".claude/skills",
    ".git/config",
    ".git/hooks",
    ".idea",
    ".mcp.json",
    ".vscode",
];

/// A profile of a folder inside, whoever's it is. Beside them lies what Claude
/// remembers, which its own tools write.
const PROFILES: [&str; 3] = [".envai/bin", ".envai/home", ".envai/settings"];

pub fn walls(nest: &Nest, config: &NestConfig, paths: &Paths) -> Value {
    let in_home = |names: &[&str]| -> Vec<PathBuf> {
        names.iter().map(|name| paths.home.join(name)).collect()
    };
    let mut shared: Vec<PathBuf> = config.base.iter().cloned().collect();
    let own = own(nest, config);
    let open = config.allow_read.iter();
    shared.extend(open.flat_map(|dir| besides(dir, &own)));
    let mut readable: Vec<PathBuf> = own.iter().map(|dir| dir.to_path_buf()).collect();
    readable.extend(config.base.iter().cloned());
    readable.extend(config.allow_read.iter().cloned());
    readable.extend(in_home(&TOOLCHAINS));
    let caches = paths.home.join("Library/Caches");
    readable.extend(CACHES.iter().map(|name| caches.join(name)));
    readable.push(passing(nest));
    let common = fs::metadata(&paths.home).map_or(Vec::new(), |home| shared_temp(home.uid()));
    let mut unreadable = vec![paths.home.clone()];
    unreadable.extend(in_home(&CREDENTIALS));
    unreadable.push(places("*"));
    unreadable.extend(common.iter().cloned());
    let mut unwritable = shared.clone();
    unwritable.extend(nest.guarded());
    unwritable.push(nest.profile());
    unwritable.extend(own.iter().flat_map(|dir| started_in(dir)));
    unwritable.extend(common);
    json!({
        "permissions": {
            "blockReadsOutsideWorkingDirectories": true,
            "blockWritesOutsideWorkingDirectories": true,
            "additionalDirectories": shared.iter().chain(&config.allow_edit).collect::<Vec<_>>(),
            "deny": unchangeable(nest, config, &shared),
        },
        "sandbox": {
            "enabled": true,
            "failIfUnavailable": true,
            "allowUnsandboxedCommands": false,
            "filesystem": {
                "denyRead": unreadable,
                "allowRead": readable,
                "allowWrite": config.allow_edit,
                "denyWrite": unwritable,
            },
        },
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

/// Not the links: what they lead to may lie anywhere.
fn folders_in(dir: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(dir).into_iter().flatten().flatten();
    let folders = entries.filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()));
    let mut folders: Vec<_> = folders.map(|entry| entry.path()).collect();
    folders.sort();
    folders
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
/// has hooks and plugins, which run outside the walls.
fn unchangeable(nest: &Nest, config: &NestConfig, shared: &[PathBuf]) -> Vec<String> {
    let profile = holds_profile(nest, config).then(|| nest.profile());
    let whole = shared.iter().chain(&profile).map(|dir| escape(dir));
    let inside = own(nest, config).into_iter().flat_map(|dir| {
        let dir = escape(dir);
        PROFILES.map(|name| format!("{dir}/**/{name}"))
    });
    whole
        .chain(inside)
        .map(|dir| format!("Edit(/{dir}/**)"))
        .collect()
}

/// A pattern stops a write and not the renaming of the folder around it, and
/// a name in full stops both. What is there is told by its name, here and one
/// folder down: a name of what is not would keep builds from removing theirs.
fn started_in(dir: &Path) -> Vec<PathBuf> {
    let names = || STARTED.iter().chain([&NEST_DIR]);
    let anywhere = names().map(|name| dir.join("**").join(name));
    let mut places = folders_in(dir);
    places.push(dir.into());
    let there = places.iter().flat_map(|place| {
        let there = names().filter(|name| is_begun(place, name));
        there.map(|name| place.join(name))
    });
    anywhere.chain(there).collect()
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
pub fn tighten(settings: &mut Value) {
    let Some(settings) = settings.as_object_mut() else {
        return;
    };
    if let Some(sandbox) = settings.get_mut("sandbox") {
        *sandbox = kept_of_sandbox(sandbox);
    }
    if let Some(permissions) = settings
        .get_mut("permissions")
        .and_then(Value::as_object_mut)
    {
        permissions.remove("additionalDirectories");
        if let Some(allow) = permissions.get_mut("allow").and_then(Value::as_array_mut) {
            allow.retain(|rule| !rule.as_str().is_some_and(opens_elsewhere));
        }
    }
}

const KEPT_OF_NETWORK: [&str; 3] = ["allowedDomains", "deniedDomains", "allowLocalBinding"];
const KEPT_OF_FILES: [&str; 2] = ["denyRead", "denyWrite"];

fn kept_of_sandbox(sandbox: &Value) -> Value {
    let part = |name: &str, keys: &[&str]| -> Map<String, Value> {
        let part = sandbox.get(name).and_then(Value::as_object);
        part.into_iter()
            .flatten()
            .filter(|(key, _)| keys.contains(&key.as_str()))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect()
    };
    let mut kept = Map::new();
    for (name, keys) in [
        ("network", &KEPT_OF_NETWORK[..]),
        ("filesystem", &KEPT_OF_FILES[..]),
    ] {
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
