//! What a person trusted of a plugin, kept with how it was used, so that an
//! update is asked of only for what is new in it. The new version is read in
//! whole as any other; what it says is then compared with what was kept.
//!
//! Trust goes on where nothing speaks against it: the files trusted are used
//! in the same way, and the plugin holds what it held, but for the number of
//! its version. No page of it is taken for harmless: a skill can send an agent
//! to any in plain words, over other pages too. Whatever cannot be told speaks
//! against it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::Result;
use serde::{Deserialize, Serialize};

use super::super::ties::{Ties, Uses};
use super::super::{Finding, marketplace, rules, store};
use super::versions::InPlugin;
use super::{contents, path_key};

const FILE: &str = "trusted-plugins.json";

/// By the folder of a plugin, which holds its versions.
#[derive(Debug, Clone, Default)]
pub struct Plugins(BTreeMap<String, Kept>);

/// One version of a plugin, as it was when files of it were trusted. Each
/// file is named by its path in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Kept {
    version: String,
    trusted: BTreeMap<String, Used>,
    /// The hash of every file, and where every link leads.
    all: BTreeMap<String, String>,
}

/// A trusted file: its bytes, and what used it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Used {
    sha256: String,
    by: BTreeSet<String>,
    ways: BTreeSet<String>,
}

/// What an update did to what was trusted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Update {
    /// The version that was trusted.
    pub since: String,
    /// Trusted there, with the same bytes and used by nothing new.
    pub same: BTreeSet<PathBuf>,
    /// The same bytes, and what uses them that did not.
    pub used: BTreeMap<PathBuf, BTreeSet<String>>,
    /// Changed, new or gone: any of it may tell an agent to use any file.
    pub changed: BTreeSet<PathBuf>,
    /// Not all of it could be compared.
    pub is_unsure: bool,
}

impl Update {
    /// Whether nothing speaks against going on with what was trusted.
    pub fn is_quiet(&self) -> bool {
        self.used.is_empty() && self.changed.is_empty() && !self.is_unsure
    }

    /// The same update, as another profile's scan saw it.
    pub fn append(&mut self, other: Self) {
        self.since = other.since;
        for (file, by) in other.used {
            self.used.entry(file).or_default().extend(by);
        }
        self.same.extend(other.same);
        self.same.retain(|file| !self.used.contains_key(file));
        self.changed.extend(other.changed);
        self.is_unsure |= other.is_unsure;
    }
}

/// What a plugin's version holds, taken before a person is asked of it.
pub struct Held(BTreeMap<PathBuf, BTreeMap<String, String>>);

impl Held {
    /// Of each version one of `files` is in.
    pub fn of<'a>(files: impl Iterator<Item = &'a Path>) -> Self {
        let roots: BTreeSet<&Path> = files
            .filter_map(|file| Some(InPlugin::of(file)?.root))
            .collect();
        let held = roots.into_iter();
        Self(
            held.filter_map(|at| Some((at.into(), contents::of(at)?)))
                .collect(),
        )
    }
}

impl Plugins {
    /// One that cannot be read keeps nothing, so nothing goes on.
    pub fn load(config_dir: &Path) -> Self {
        Self(store::load(config_dir, FILE))
    }

    /// Keeps how the `trusted` files of plugins were used, beside what was
    /// kept of the same version. The store is held by the caller.
    pub fn keep(
        config_dir: &Path,
        trusted: &[(PathBuf, String)],
        uses: &BTreeMap<PathBuf, Uses>,
        held: &Held,
    ) -> Result<()> {
        let mut plugins = Self::load(config_dir);
        for (file, sha256) in trusted {
            let Some(at) = InPlugin::of(file) else {
                continue;
            };
            let Some(all) = held.0.get(at.root) else {
                continue;
            };
            let kept = plugins.0.entry(key(at.root)).or_insert_with(|| Kept {
                version: String::new(),
                trusted: BTreeMap::new(),
                all: BTreeMap::new(),
            });
            if kept.version != at.version {
                kept.version = at.version.to_owned();
                kept.trusted.clear();
            }
            kept.all = all.clone();
            let used = uses.get(file).cloned().unwrap_or_default();
            let used = Used {
                sha256: sha256.clone(),
                by: used.by.iter().map(|by| named(by, at.root)).collect(),
                ways: used.ways.iter().map(ToString::to_string).collect(),
            };
            kept.trusted.insert(path_key(at.file).into_owned(), used);
        }
        store::save(config_dir, FILE, &plugins.0)
    }

    /// Whether `by` used `file` when a person who was shown it trusted it.
    pub fn is_known_use(&self, file: &Path, by: &Path) -> bool {
        let used = InPlugin::of(file).and_then(|at| {
            let kept = self.0.get(&key(at.root))?;
            let kept = (kept.version == at.version).then_some(kept)?;
            kept.trusted.get(path_key(at.file).as_ref())
        });
        used.is_some_and(|used| used.by.contains(path_key(by).as_ref()))
    }

    /// What each plugin did, of which something is `found`, since another
    /// version of it was trusted.
    pub fn updates(&self, found: &[Finding], ties: &Ties) -> BTreeMap<PathBuf, Update> {
        let mut updates = BTreeMap::new();
        for at in found.iter().filter_map(|it| InPlugin::of(&it.file)) {
            let kept = self.0.get(&key(at.root));
            let kept = kept.filter(|kept| kept.version != at.version);
            if let Some(kept) = kept.filter(|_| !updates.contains_key(at.root)) {
                let update = kept.compared(at.root, found, ties);
                updates.insert(at.root.to_path_buf(), update);
            }
        }
        updates
    }
}

impl Kept {
    fn compared(&self, root: &Path, found: &[Finding], ties: &Ties) -> Update {
        let mut update = Update {
            since: self.version.clone(),
            is_unsure: found.iter().any(|it| leaves_unsure(it, root)) || !is_listed_plainly(root),
            ..Update::default()
        };
        let Some(all) = contents::of(root) else {
            update.is_unsure = true;
            return update;
        };
        let names: BTreeSet<&String> = all.keys().chain(self.all.keys()).collect();
        let differs = names
            .into_iter()
            .filter(|name| all.get(*name) != self.all.get(*name));
        let at = |name: &String| super::path_of(name).map(|name| root.join(name));
        update.changed = differs.filter_map(at).collect();
        for it in found.iter().filter(|it| it.file.starts_with(root)) {
            let Ok(name) = it.file.strip_prefix(root) else {
                continue;
            };
            let Some(was) = self.trusted.get(path_key(name).as_ref()) else {
                continue;
            };
            if it.sha256.as_ref() != Some(&was.sha256) {
                continue;
            }
            let now = ties.uses(&super::on_disk(&it.file));
            let by = now.by.iter().map(|by| self::named(by, root));
            let mut new: BTreeSet<String> = by.filter(|by| !was.by.contains(by)).collect();
            // By the same file, but in another way: by all that use it.
            if now.ways.iter().any(|way| !was.ways.contains(*way)) {
                new.extend(now.by.iter().map(|by| self::named(by, root)));
            }
            match new.is_empty() {
                true => update.same.insert(it.file.clone()),
                false => update.used.insert(it.file.clone(), new).is_none(),
            };
        }
        update
    }
}

/// The plugin a version at `root` is of.
fn key(root: &Path) -> String {
    path_key(root.parent().unwrap_or(root)).into_owned()
}

/// `path` by its place in the version at `root`, else as it is.
fn named(path: &Path, root: &Path) -> String {
    path_key(path.strip_prefix(root).unwrap_or(path)).into_owned()
}

/// Whether what was not read, or not to its end, may be of the plugin.
fn leaves_unsure(found: &Finding, root: &Path) -> bool {
    let everywhere = [&rules::STOPPED, &rules::TOO_DEEP, &rules::NOT_ALL_LISTED];
    let is_of_it = found.file.starts_with(root) || root.starts_with(&found.file);
    everywhere.iter().any(|rule| rule.id == found.rule.id) || is_of_it && found.sha256.is_none()
}

/// Whether the marketplace gives an agent nothing more of the plugin: a part
/// named there is in no file of it.
fn is_listed_plainly(root: &Path) -> bool {
    // <profile>/plugins/cache/<marketplace>/<plugin>/<version>
    let profile = root.ancestors().nth(5).map(Path::to_path_buf);
    profile.is_some_and(|profile| marketplace::gives_nothing(&[profile], root))
}

#[cfg(test)]
mod tests;
