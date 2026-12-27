//! What a scan tells of the README of a plugin: a page for people, which no
//! agent reads by itself. Where a command shown in it is the only danger of
//! the plugin, the watch may leave the plugin in place, once it is known
//! that nothing sends an agent to that page. What speaks against it is
//! gathered here, from the bytes the scan still holds; every doubt counts.

mod globs;
mod pointed;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use serde_json::{Map, Value};

use super::rules::{Rule, Severity};

pub use pointed::{doubt as doubt_in, named_beside};

/// The rules on a command shown in a page, for a person to run. Not here:
/// what speaks to the model, what hides, what sends a secret away (its rule
/// reads prose too), and what could not be read.
const COMMANDS: [&str; 11] = [
    "fetch-run",
    "fetch-subshell",
    "fetch-then-run",
    "archive-run",
    "reverse-shell",
    "persistence",
    "poison-instructions",
    "destroy",
    "drives-agent",
    "untrusted-source",
    "protection-off",
];

/// The cautions on a command shown in a page: beside a danger of `COMMANDS`
/// they say nothing more.
const COMMAND_CAUTIONS: [&str; 7] = [
    "no-permission-checks",
    "remote-package",
    "unpinned-package",
    "drives-agent",
    "untrusted-source",
    "protection-off",
    "erases-remote",
];

/// The rules on what no page has a person do to install a tool: found
/// anywhere in a plugin, whichever its weight, they keep a start back.
const GRAVE: [&str; 3] = ["reverse-shell", "destroy", "untrusted-source"];

/// The same, but only as a danger: a page has a person take the mark off a
/// program it downloads, and none turn the check of programs off.
const GRAVE_AS_DANGER: &str = "protection-off";

/// What a plugin's manifest, or its entry in a marketplace, says of the
/// plugin that gives an agent nothing to read or run.
const ABOUT: [&str; 14] = [
    "$schema",
    "author",
    "category",
    "description",
    "displayName",
    "homepage",
    "keywords",
    "license",
    "name",
    "repository",
    "source",
    "strict",
    "tags",
    "version",
];

/// Why an agent may come to the README, or it cannot be told that none does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Doubt {
    /// Something in the plugin was not read, or not to its end.
    Unread,
    /// The README holds more than commands for a person.
    SaysMore,
    /// It is found by another name too.
    Linked,
    /// A file read names it by its path.
    Led,
    /// A file of the plugin imports or runs one outside the plugin, which
    /// was not looked at for the README.
    LeadsOut,
    /// The plugin's manifest gives the agent the folder the README is in.
    Manifest,
    /// A file of the plugin says its name.
    Named,
    /// A file of the plugin points at the pages of its folder, by a pattern
    /// or in words.
    Pointed,
    /// A file of the plugin is in a language that is not looked through.
    Foreign,
}

/// The READMEs with a command that is a danger, by the plugin's folder.
#[derive(Debug, Default)]
pub struct Readmes {
    doubts: BTreeMap<PathBuf, BTreeSet<Doubt>>,
    /// The plugins for whose README a start may not go on, though the watch
    /// may leave them where they are.
    kept_back: BTreeSet<PathBuf>,
    /// A scan stopped before all was read: nothing is known for sure.
    cut: bool,
}

impl Readmes {
    pub fn new(cut: bool) -> Self {
        Self {
            cut,
            ..Self::default()
        }
    }

    /// Notes that the README of the plugin at `root` was looked at.
    pub fn note(&mut self, root: &Path) -> &mut BTreeSet<Doubt> {
        self.doubts.entry(root.to_path_buf()).or_default()
    }

    /// Notes that no start goes on for the README of the plugin at `root`.
    pub fn keep_back(&mut self, root: &Path) {
        self.kept_back.insert(root.to_path_buf());
    }

    /// Whether that was noted of the plugin at the real path `root`.
    pub fn is_kept_back(&self, root: &Path) -> bool {
        self.kept_back.contains(root)
    }

    pub fn append(&mut self, mut other: Self) {
        self.cut |= other.cut;
        self.kept_back.append(&mut other.kept_back);
        for (root, doubts) in other.doubts {
            self.doubts.entry(root).or_default().extend(doubts);
        }
    }

    /// What speaks against leaving the plugin at the real path `root` in
    /// place for its README; none where that was not looked at.
    pub fn of(&self, root: &Path) -> Option<BTreeSet<Doubt>> {
        let mut doubts = self.doubts.get(root)?.clone();
        if self.cut {
            doubts.insert(Doubt::Unread);
        }
        Some(doubts)
    }
}

/// Whether a danger of this rule is a command shown in a page.
pub fn is_command(rule: &str) -> bool {
    COMMANDS.contains(&rule)
}

/// Whether what this rule finds keeps a start back.
pub fn is_grave(rule: &Rule) -> bool {
    GRAVE.contains(&rule.id) || (rule.id == GRAVE_AS_DANGER && rule.severity == Severity::Danger)
}

/// The same as `is_command`, of a caution.
pub fn is_command_caution(rule: &str) -> bool {
    COMMAND_CAUTIONS.contains(&rule)
}

/// The folder of the plugin whose README `file` is, by its real path: a
/// version of a plugin in the folder agents keep them in.
pub fn plugin_of(file: &Path) -> Option<&Path> {
    let root = file.parent()?;
    let cache = root.ancestors().nth(3)?;
    let name = file.file_name()?.to_str()?;
    (cache.ends_with("plugins/cache") && is_readme(name)).then_some(root)
}

/// `README`, `README.md` or `README.<language>.md`, in any letter case.
fn is_readme(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let mut parts = name.split('.');
    if parts.next() != Some("readme") {
        return false;
    }
    match parts.collect::<Vec<_>>()[..] {
        [] | ["md"] => true,
        [language, "md"] => is_language(language),
        _ => false,
    }
}

/// `de`, `zh-cn`, `pt_br`, `zh-hans`.
fn is_language(name: &str) -> bool {
    let (language, country) = match name.split_once(['-', '_']) {
        Some((language, country)) => (language, Some(country)),
        None => (name, None),
    };
    let is = |part: &str, most: usize| {
        (2..=most).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_lowercase())
    };
    is(language, 3) && country.is_none_or(|country| is(country, 4))
}

/// Whether a manifest gives an agent the plugin's own folder, or one that
/// is only known as it runs: its README would be a page there.
pub fn gives_root(manifest: &Value) -> bool {
    let Some(manifest) = manifest.as_object() else {
        return true;
    };
    let given = manifest.iter().filter(|(key, _)| !is_about(key));
    given.into_iter().any(|(_, value)| names_root(value))
}

/// Whether `entry` says of a plugin nothing that an agent reads or runs.
pub fn gives_nothing(entry: &Value) -> bool {
    given(entry).is_some_and(|given| given.is_empty())
}

/// What `entry` says of a plugin that an agent may read or run; none where
/// it is no entry.
pub fn given(entry: &Value) -> Option<Map<String, Value>> {
    let entry = entry.as_object()?.iter();
    let given = entry.filter(|(key, _)| !is_about(key));
    Some(
        given
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect(),
    )
}

fn is_about(key: &str) -> bool {
    ABOUT.contains(&key)
}

fn names_root(value: &Value) -> bool {
    match value {
        Value::String(path) => is_root(path),
        Value::Array(each) => each.iter().any(names_root),
        Value::Object(each) => each.values().any(names_root),
        Value::Null | Value::Bool(_) | Value::Number(_) => false,
    }
}

/// Whether `path` may lead to the folder it starts from: it names no folder
/// below, goes up, or is not known as written.
fn is_root(path: &str) -> bool {
    let unsure = path.contains(['*', '?', '[', '{', '\\', '%']) || path.trim() != path;
    let mut below = false;
    for part in Path::new(path).components() {
        match part {
            Component::Normal(_) => below = true,
            Component::ParentDir => return true,
            _ => {}
        }
    }
    unsure || !below
}

#[cfg(test)]
mod tests;
