//! Which files are the manifests of plugins, and of which. A manifest is
//! known by the name it is found by: it, or the folder it is in, may be a
//! link, and the plugin is then the folder the link stands in. What no
//! manifest of a plugin says of itself may be said of it in a marketplace
//! whose folder is the plugin.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::fs;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};

use serde_json::Value;

/// What is written in a manifest, and whose agent reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    Claude,
    Codex,
    /// Claude's list of plugins, each with the parts of one.
    Marketplace,
    /// What such a list says of one plugin, taken out of it.
    Entry,
}

/// The folder each manifest is in, and its name.
const MANIFESTS: [(&str, &str, Sort); 3] = [
    (".claude-plugin", "plugin.json", Sort::Claude),
    (".claude-plugin", "marketplace.json", Sort::Marketplace),
    (".codex-plugin", "plugin.json", Sort::Codex),
];
/// The most plugins one manifest is read for: links may give it to many.
const SHARED: usize = 8;
/// The most versions of a plugin its entry is read for: more than are kept.
const VERSIONS: usize = 64;

/// A plugin by the real path of its folder, and what its manifest is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plugin {
    pub root: PathBuf,
    pub sort: Sort,
}

/// The manifests met, by their real paths, and the plugins of each.
#[derive(Debug, Default)]
pub struct Manifests {
    plugins: HashMap<PathBuf, Vec<Plugin>>,
}

/// Whether a folder of this name holds a plugin's manifest; in any case, as
/// a disk may not tell one from another.
pub fn holds(folder: &OsStr) -> bool {
    let mut folders = MANIFESTS.iter();
    folders.any(|(name, ..)| folder.eq_ignore_ascii_case(name))
}

/// The manifests of the plugins `file` may be a part of, in the folders
/// above it up to `within`: those there, or not known not to be.
pub fn above(file: &Path, within: &Path) -> Vec<PathBuf> {
    let folders = file.ancestors().skip(1);
    let folders = folders.take_while(|dir| dir.starts_with(within));
    let named = folders.flat_map(|dir| {
        let each = MANIFESTS.iter();
        each.map(move |(folder, name, _)| dir.join(folder).join(name))
    });
    let gone = |path: &PathBuf| {
        fs::metadata(path).is_err_and(|error| {
            matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory)
        })
    };
    named.filter(|path| !gone(path)).collect()
}

impl Manifests {
    /// Notes the manifests in `folder`, named by the plugin's folder it, or
    /// a link to it, stands in.
    pub fn note(&mut self, folder: &Path) {
        let root = folder.parent().and_then(|root| root.canonicalize().ok());
        let (Some(root), Some(name)) = (root, folder.file_name()) else {
            return;
        };
        for (of, file, sort) in MANIFESTS {
            if !name.eq_ignore_ascii_case(of) {
                continue;
            }
            let Ok(real) = folder.join(file).canonicalize() else {
                continue;
            };
            let plugin = Plugin {
                root: root.clone(),
                sort,
            };
            let plugins = self.plugins.entry(real).or_default();
            add(plugins, plugin);
        }
    }

    /// Notes that `entry` is what a marketplace says of the plugin whose
    /// version is in `root`.
    pub fn note_entry(&mut self, entry: &Path, root: PathBuf) {
        let plugins = self.plugins.entry(entry.to_path_buf()).or_default();
        let sort = Sort::Entry;
        add(plugins, Plugin { root, sort });
    }

    /// How many times a file is a plugin's manifest.
    pub fn count(&self) -> usize {
        self.plugins.values().map(Vec::len).sum()
    }

    /// The plugins the file at the real path `path` is the manifest of.
    pub fn of(&self, path: &Path) -> &[Plugin] {
        self.plugins.get(path).map_or(&[], Vec::as_slice)
    }
}

fn add(plugins: &mut Vec<Plugin>, plugin: Plugin) {
    // One more than is read says that there are more.
    if plugins.len() <= plugin.sort.most() && !plugins.contains(&plugin) {
        plugins.push(plugin);
    }
}

impl Sort {
    /// The most plugins a manifest of this sort is read for.
    pub fn most(self) -> usize {
        match self {
            Self::Entry => VERSIONS,
            Self::Claude | Self::Codex | Self::Marketplace => SHARED,
        }
    }

    /// What of the manifest says the parts of the plugin whose manifest it
    /// is: all of it, or, in a marketplace, the entries whose plugin is the
    /// marketplace's own folder.
    pub fn entries(self, manifest: &Value) -> Vec<&Value> {
        if self != Self::Marketplace {
            return vec![manifest];
        }
        let all = manifest.get("plugins").and_then(Value::as_array);
        let own = |entry: &&Value| {
            let source = entry.get("source").and_then(Value::as_str);
            source.is_some_and(is_here)
        };
        all.into_iter().flatten().filter(own).collect()
    }
}

/// Whether `source` names the folder it is read from.
fn is_here(source: &str) -> bool {
    let mut parts = Path::new(source).components().peekable();
    parts.peek().is_some() && parts.all(|part| part == Component::CurDir)
}

#[cfg(test)]
mod tests;
