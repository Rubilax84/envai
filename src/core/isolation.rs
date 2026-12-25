use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use serde_json::{Map, Value, json};

use super::base::Memory;
use super::claude;
use super::config::NestConfig;
use super::confine;
use super::nest::{NEST_DIR, Nest};
use super::paths::Paths;

const MEMORY_FILES: [&str; 2] = ["CLAUDE.md", "CLAUDE.local.md"];
const CLAUDE_DIR: &str = ".claude";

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
        "permissions": { "deny": shut_files(nest) },
    });
    if config.confine {
        merge(&mut settings, confine::walls(nest, config, paths));
    } else if config.sandbox_commands {
        merge(&mut settings, confine::commands_held(config));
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

/// In the home folder the usual profile lies where a project keeps its
/// settings, and its hooks would run in another profile. Only what belongs to
/// the profile is read there.
pub fn sources(cwd: &Path, paths: &Paths) -> Option<&'static str> {
    let usual = claude::usual_profile(&paths.home).canonicalize().ok()?;
    let project = cwd.join(CLAUDE_DIR).canonicalize().ok()?;
    (project == usual).then_some("user")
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

/// The login is not Claude's to read, and what envai starts it with is not
/// Claude's to change: settings are read anew while it runs.
fn shut_files(nest: &Nest) -> Vec<String> {
    let secrets = [".credentials.json", ".claude.json"]
        .map(|name| format!("Read(/{})", escape(&nest.profile().join(name))));
    let guarded = nest.guarded().map(|dir| on_all_of("Edit", &dir));
    secrets.into_iter().chain(guarded).collect()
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

/// The rule on all that `tool` may do in `dir`, named by its full path.
pub(super) fn on_all_of(tool: &str, dir: &Path) -> String {
    format!("{tool}(/{}/**)", escape(dir))
}

/// A folder called `[draft] (2)` is a name here, not a pattern.
pub(super) fn escape(path: &Path) -> String {
    let mut escaped = String::new();
    for c in path.to_string_lossy().chars() {
        if "*?[]{}()!+@\\".contains(c) {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    escaped
}
