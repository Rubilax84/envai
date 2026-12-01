//! The walls of a confined profile: what is open, what stays shut inside
//! what is open, and what may not move them.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::config::NestConfig;
use super::nest::Nest;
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

pub fn walls(nest: &Nest, config: &NestConfig, paths: &Paths) -> Value {
    let in_home = |names: &[&str]| -> Vec<PathBuf> {
        names.iter().map(|name| paths.home.join(name)).collect()
    };
    let shared: Vec<PathBuf> = config
        .base
        .iter()
        .chain(&config.allow_read)
        .cloned()
        .collect();
    let mut readable = vec![nest.root().to_path_buf()];
    readable.extend(shared.iter().cloned());
    readable.extend(in_home(&TOOLCHAINS));
    let caches = paths.home.join("Library/Caches");
    readable.extend(CACHES.iter().map(|name| caches.join(name)));
    let mut unreadable = vec![paths.home.clone()];
    unreadable.extend(in_home(&CREDENTIALS));
    let mut unwritable = shared.clone();
    unwritable.extend(nest.guarded());
    json!({
        "permissions": {
            "blockReadsOutsideWorkingDirectories": true,
            "blockWritesOutsideWorkingDirectories": true,
            "additionalDirectories": shared,
        },
        "sandbox": {
            "enabled": true,
            "failIfUnavailable": true,
            "allowUnsandboxedCommands": false,
            "filesystem": {
                "denyRead": unreadable,
                "allowRead": readable,
                "denyWrite": unwritable,
            },
        },
    })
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
