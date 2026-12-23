//! What a plugin's `.claude-plugin/plugin.json` names as its parts, where
//! they do not lie under their usual names: a folder of commands, a file of
//! hooks or of MCP servers called anything. Each is read as what it is
//! named to be. A path is taken only as Claude takes it, from the plugin's
//! own folder: an absolute one, or one that leads out of the plugin, by
//! `..` or through a link, is not followed.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::places::Place;
use super::walk;

/// The folder a plugin's manifest is in, and its name.
const FOLDER: &str = ".claude-plugin";
const NAME: &str = "plugin.json";
/// The keys that name parts of a plugin, each a path or a list of them,
/// and what the agent does with what is there.
const PARTS: [(&str, Part); 7] = [
    ("commands", Part::Commands),
    ("hooks", Part::Hooks),
    ("mcpServers", Part::Servers),
    ("skills", Part::Pages),
    ("agents", Part::Pages),
    ("outputStyles", Part::Pages),
    ("lspServers", Part::Pages),
];
/// The most paths taken from one manifest: far more than a plugin names.
pub const MOST: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Part {
    /// Pages whose on-load commands run, one or a folder of them.
    Commands,
    /// A file of settings whose commands run.
    Hooks,
    /// A file of MCP servers, which are started.
    Servers,
    /// What is read by its own name and kind wherever it lies.
    Pages,
}

/// How a file is read because a manifest names it, whatever its own name.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Named {
    pub commands: bool,
    pub hooks: bool,
    pub servers: bool,
}

/// What manifests name: real paths, each in its plugin.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Parts {
    named: HashSet<(Part, PathBuf)>,
    /// Those of them in a folder a walk does not go into, not read yet.
    unwalked: Vec<PathBuf>,
    /// The manifest names more than are taken from one.
    pub too_many: bool,
}

/// Whether `path` is a plugin's manifest; in any case, as a disk may not
/// tell one from another.
pub fn is_manifest(path: &Path) -> bool {
    let is = |found: Option<&OsStr>, name: &str| {
        found.is_some_and(|found| found.eq_ignore_ascii_case(name))
    };
    is(path.file_name(), NAME) && is(path.parent().and_then(Path::file_name), FOLDER)
}

/// What the manifest at the real path `path` names; nothing where it is
/// not JSON, as no agent loads such a plugin.
pub fn read(path: &Path, text: &str) -> Parts {
    let mut parts = Parts::default();
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let (Ok(manifest), Some(root)) = (
        serde_json::from_str::<Value>(text),
        path.parent().and_then(Path::parent),
    ) else {
        return parts;
    };
    let named = PARTS.iter().flat_map(|(key, part)| {
        let named = manifest.get(*key).into_iter().flat_map(paths);
        named.map(move |named| (*part, named))
    });
    for (n, (part, named)) in named.enumerate() {
        if n == MOST {
            parts.too_many = true;
            break;
        }
        if let Some(real) = within(root, named) {
            parts.take(part, real, root);
        }
    }
    parts
}

/// The paths a key names: one, or each of a list.
fn paths(value: &Value) -> Vec<&str> {
    match value {
        Value::String(path) => vec![path],
        Value::Array(all) => all.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    }
}

/// The real path of what a manifest names, where it is there and in the
/// plugin at the real path `root`.
fn within(root: &Path, named: &str) -> Option<PathBuf> {
    if Path::new(named).is_absolute() {
        return None;
    }
    let real = root.join(named).canonicalize().ok()?;
    real.starts_with(root).then_some(real)
}

impl Parts {
    fn take(&mut self, part: Part, real: PathBuf, root: &Path) {
        let below = real.strip_prefix(root).unwrap_or(&real);
        if below.iter().any(walk::skips) && !self.unwalked.contains(&real) {
            self.unwalked.push(real.clone());
        }
        if part != Part::Pages {
            self.named.insert((part, real));
        }
    }

    /// Adds what another manifest names.
    pub fn add(&mut self, other: Self) {
        self.named.extend(other.named);
        self.unwalked.extend(other.unwalked);
    }

    /// How `path` is read because it is named, or is a page in a folder of
    /// commands that is.
    pub fn of(&self, path: &Path) -> Named {
        if self.named.is_empty() {
            return Named::default();
        }
        let is = |part, path: &Path| self.named.contains(&(part, path.to_path_buf()));
        Named {
            commands: path.ancestors().any(|at| is(Part::Commands, at)),
            hooks: is(Part::Hooks, path),
            servers: is(Part::Servers, path),
        }
    }

    /// The parts a walk of their plugin did not come to, each once.
    pub fn unwalked(&mut self) -> Vec<Place> {
        let unwalked = std::mem::take(&mut self.unwalked);
        unwalked.into_iter().map(Place::Tree).collect()
    }
}

#[cfg(test)]
mod tests;
