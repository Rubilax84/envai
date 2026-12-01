use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use serde_json::{Map, Value, json};

use super::base::Memory;
use super::config::NestConfig;
use super::nest::{NEST_DIR, Nest};
use super::paths::Paths;

const MEMORY_FILES: [&str; 2] = ["CLAUDE.md", "CLAUDE.local.md"];
const CLAUDE_DIR: &str = ".claude";

/// Toolchains and git settings most builds cannot do without.
const TOOLCHAINS: [&str; 14] = [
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
    "Library/Caches",
];

/// Where the base stands to what the isolation shuts out.
pub fn memory_of(base: &Path, nest: &Nest, config: &NestConfig, paths: &Paths) -> Result<Memory> {
    for dir in shut_dirs(nest, config.inherit, &paths.home) {
        if base == dir {
            return Ok(Memory::AlreadyRead);
        }
        if base.starts_with(&dir) {
            bail!(
                "the base {} is inside {}, which this folder does not read. \
                 Move the base elsewhere, or use {} itself as the base",
                base.display(),
                dir.display(),
                dir.display()
            )
        }
    }
    if base.components().any(|c| c.as_os_str() == NEST_DIR) {
        bail!("the base {} is inside a folder's .envai", base.display())
    }
    Ok(Memory::Link)
}

/// The settings that make the folder a nest. They go in last and win.
pub fn settings(nest: &Nest, config: &NestConfig, paths: &Paths) -> Value {
    let mut settings = json!({
        "claudeMdExcludes": excludes(nest, config, &paths.home),
        "permissions": { "deny": secrets(nest) },
    });
    if config.confine {
        merge(&mut settings, confinement(nest, config, paths));
    }
    settings
}

/// Claude reads CLAUDE.md of every folder above, and `~` is above every
/// project: without this the personal `~/.claude/CLAUDE.md` and rules reach
/// a profile that has nothing to do with them.
fn excludes(nest: &Nest, config: &NestConfig, home: &Path) -> Vec<String> {
    let root = nest.root();
    let base = config.base.as_deref();
    let mut globs = Vec::new();
    if !config.inherit {
        for dir in root.ancestors().skip(1) {
            globs.extend(MEMORY_FILES.map(|name| escape(&dir.join(name))));
        }
    }
    for dir in shut_dirs(nest, config.inherit, home) {
        if base != Some(dir.as_path()) {
            globs.push(format!("{}/**", escape(&dir)));
        }
    }
    globs
}

fn shut_dirs(nest: &Nest, inherit: bool, home: &Path) -> Vec<PathBuf> {
    let personal = home.join(CLAUDE_DIR);
    let mut dirs: Vec<PathBuf> = match inherit {
        true => Vec::new(),
        false => nest
            .root()
            .ancestors()
            .skip(1)
            .map(|dir| dir.join(CLAUDE_DIR))
            .collect(),
    };
    if !dirs.contains(&personal) {
        dirs.push(personal);
    }
    dirs.retain(|dir| *dir != nest.profile());
    dirs
}

fn secrets(nest: &Nest) -> Vec<String> {
    [".credentials.json", ".claude.json"]
        .iter()
        .map(|name| format!("Read(/{})", escape(&nest.profile().join(name))))
        .collect()
}

fn confinement(nest: &Nest, config: &NestConfig, paths: &Paths) -> Value {
    let shared: Vec<&PathBuf> = config.base.iter().chain(&config.allow_read).collect();
    let mut readable = vec![nest.root().to_path_buf()];
    readable.extend(shared.iter().map(|path| path.to_path_buf()));
    readable.extend(TOOLCHAINS.iter().map(|name| paths.home.join(name)));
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
                "denyRead": [paths.home],
                "allowRead": readable,
                "denyWrite": shared,
            },
        },
    })
}

/// Objects merge, lists gather, anything else is replaced by the later one.
pub fn merge(under: &mut Value, over: Value) {
    match (under, over) {
        (Value::Object(under), Value::Object(over)) => merge_objects(under, over),
        (Value::Array(under), Value::Array(over)) => {
            for item in over {
                if !under.contains(&item) {
                    under.push(item);
                }
            }
        }
        (under, over) => *under = over,
    }
}

fn merge_objects(under: &mut Map<String, Value>, over: Map<String, Value>) {
    for (key, value) in over {
        match under.get_mut(&key) {
            Some(existing) => merge(existing, value),
            None => {
                under.insert(key, value);
            }
        }
    }
}

/// A folder called `[draft] (2)` is a name here, not a pattern.
fn escape(path: &Path) -> String {
    let mut escaped = String::new();
    for c in path.to_string_lossy().chars() {
        if "*?[]{}()!+@\\".contains(c) {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    escaped
}
